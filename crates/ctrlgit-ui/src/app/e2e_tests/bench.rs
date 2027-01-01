//! Benchmarks on large repositories (`#[ignore]`d; see the `performance` skill).

use super::*;

/// The way of a commit of the past, from a question to its place in the graph: typed in the funnel,
/// the first found, the end of the search, *Show in Graph* of the last one found (the oldest) until
/// it is drawn, and the way back. Beside it, what the search does to the window: its frames, and a
/// refresh with the funnel on.
/// `CTRLGIT_BENCH_REPO=/path [CTRLGIT_BENCH_QUERIES='Linux 3.4|…'] cargo test --release -p ctrlgit-ui --features heap-count --lib bench_search_history -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_search_history() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let queries = std::env::var("CTRLGIT_BENCH_QUERIES").unwrap_or_else(|_| "fix".into());
    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.into()), bench_config());
    let mut d = Driver::around(ctx, app);
    d.viewport = vec2(1600.0, 1000.0);
    d.tessellate = true;
    let ready = |app: &CtrlGitApp| !app.is_refreshing && !app.pending_full_refresh;
    let until = |d: &mut Driver, done: &dyn Fn(&CtrlGitApp) -> bool| {
        let (started, mut worst) = (std::time::Instant::now(), Duration::ZERO);
        loop {
            let frame = std::time::Instant::now();
            d.step(Vec::new());
            worst = worst.max(frame.elapsed());
            if done(&d.app) {
                return (started.elapsed(), worst);
            }
            assert!(started.elapsed() < Duration::from_secs(300), "too long");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    until(&mut d, &|app| {
        ready(app) && app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty())
    });
    for query in queries.split('|') {
        // Closed on a commit, the search leaves the funnel on for the next.
        d.app.graph_search_filter = false;
        d.app.graph_search_open = true;
        d.app.search_query = query.to_string();
        let live = live_mb();
        reset_peak_mb();
        let started = std::time::Instant::now();
        d.app.set_graph_search_filter(true);
        let shown = |app: &CtrlGitApp| {
            (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_shown())
        };
        let done = |app: &CtrlGitApp| {
            (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_done())
        };
        let (first, _) = until(&mut d, &shown);
        // What is staged meanwhile is not waited for.
        let refresh = std::time::Instant::now();
        d.app.refresh_state();
        until(&mut d, &ready);
        let refresh = refresh.elapsed();
        let (_, worst) = until(&mut d, &done);
        let whole = started.elapsed();
        eprintln!(
            "{query:?}: {live:.0} MB live before the search, {:.0} at most during it, {:.0} after",
            peak_mb(),
            live_mb()
        );
        let repo = d.app.repo_state.as_ref().expect("read");
        let count = repo.search.as_ref().map_or(0, |search| search.found);
        let Some(oldest) = repo.rows.last().map(|row| row.hash.clone()) else {
            eprintln!("{query:?}: none found in {whole:.2?}");
            d.app.set_graph_search_filter(false);
            until(&mut d, &ready);
            continue;
        };
        d.app.select_commit(oldest.clone());
        d.settle();
        let started = std::time::Instant::now();
        d.app.show_in_graph(oldest.clone());
        until(&mut d, &|app| {
            ready(app)
                && app.graph_jump.is_none()
                && app.reads_pending == 0
                && !super::super::found::shows_the_found(app.repo_state.as_ref().expect("read"))
                && app.graph_state.hash_to_idx.contains_key(&oldest)
        });
        let there = started.elapsed();
        let rows = d.app.repo_state.as_ref().expect("read").rows.len();
        let from = d.app.graph_place.from.is_some();
        let started = std::time::Instant::now();
        d.app.show_whole_graph();
        until(&mut d, &ready);
        eprintln!(
            "{query:?}: {count} found in {whole:.2?}, the first after {first:.0?}; a refresh meanwhile \
             {refresh:.0?}, worst frame {worst:.1?}; the oldest listed in the graph after {there:.2?} \
             ({rows} rows, from it down: {from}); back after {:.0?}",
            started.elapsed()
        );
    }
}

/// Frame times while moving around the graph of a large repository:
/// `CTRLGIT_BENCH_REPO=/path cargo test --release -p ctrlgit-ui --features heap-count --lib bench_graph -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_graph_navigation() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let ctx = egui::Context::default();
    let mut app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    // `CTRLGIT_BENCH_FIRST_PARENT=1`: the graph follows only first parents (`--first-parent`).
    if std::env::var_os("CTRLGIT_BENCH_FIRST_PARENT").is_some() {
        let root = app.repo_root.clone();
        app.config.graph_first_parent.insert(root);
        app.refresh_state();
    }
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    let started = std::time::Instant::now();
    let first_parent = d.app.first_parent_history();
    d.run_until("the history", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| !r.rows.is_empty() && r.first_parent == first_parent)
            && !app.is_refreshing
    });
    eprintln!(
        "open: {:.0?}, {} rows",
        started.elapsed(),
        d.app.repo_state.as_ref().unwrap().rows.len()
    );

    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let report = |what: &str, mut times: Vec<Duration>| {
        if times.is_empty() {
            eprintln!("{what}: no frames");
            return;
        }
        times.sort();
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("idle", idle);

    let over_graph = pos2(700.0, 500.0);
    d.step(vec![Event::PointerMoved(over_graph)]);
    let scroll: Vec<_> = (0..200)
        .map(|i| {
            let delta = if i < 150 { -120.0 } else { 120.0 };
            time(
                &mut d,
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, delta),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }],
            )
        })
        .collect();
    report("scrolling", scroll);

    // Walk down with the arrow key from the commit selected, waiting for each detail.
    let arrow_keys = |d: &mut Driver, count: usize| {
        let mut key_frames = Vec::new();
        let mut until_detail = Vec::new();
        for _ in 0..count {
            let started = std::time::Instant::now();
            for pressed in [true, false] {
                key_frames.push(time(
                    d,
                    vec![Event::Key {
                        key: Key::ArrowDown,
                        physical_key: Some(Key::ArrowDown),
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }],
                ));
            }
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while std::time::Instant::now() < deadline {
                let selected = d.app.selected_hashes.iter().next().cloned();
                if d.app
                    .commit_detail
                    .as_ref()
                    .is_some_and(|c| Some(&c.hash) == selected.as_ref())
                {
                    break;
                }
                key_frames.push(time(d, Vec::new()));
            }
            until_detail.push(started.elapsed());
        }
        (key_frames, until_detail)
    };

    // Select the first commit, then walk down with the arrow key, waiting for each detail.
    let first = d.app.repo_state.as_ref().unwrap().rows[0].hash.clone();
    d.app.select_commit(first);
    d.settle();
    let mut key_frames = Vec::new();
    let mut until_detail = Vec::new();
    for _ in 0..60 {
        let started = std::time::Instant::now();
        for pressed in [true, false] {
            key_frames.push(time(
                &mut d,
                vec![Event::Key {
                    key: Key::ArrowDown,
                    physical_key: Some(Key::ArrowDown),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            ));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            let selected = d.app.selected_hashes.iter().next().cloned();
            if d.app
                .commit_detail
                .as_ref()
                .is_some_and(|c| Some(&c.hash) == selected.as_ref())
            {
                break;
            }
            d.step(Vec::new());
        }
        until_detail.push(started.elapsed());
    }
    report("arrow key frames", key_frames);
    report("arrow key until details shown", until_detail);

    // `CTRLGIT_BENCH_SEARCH=<query>`: the graph search open on it (funnel off) while loading.
    let search = std::env::var("CTRLGIT_BENCH_SEARCH").ok();
    if let Some(query) = &search {
        d.app.graph_search_open = true;
        d.app.search_query = query.clone();
        d.settle();
        eprintln!(
            "graph search for {query:?}: {} hits in the first rows",
            d.app.graph_search_hits.len()
        );
    }

    // Scroll to the end of the graph until the whole history is loaded, a page at a time.
    reset_peak_mb();
    let started = std::time::Instant::now();
    let mut frames = Vec::new();
    // `CTRLGIT_BENCH_DEADLINE_SECS=<s>` gives the load to the end longer than ten minutes (the
    // whole Linux kernel);
    let deadline_secs: u64 = std::env::var("CTRLGIT_BENCH_DEADLINE_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(600);
    let deadline = std::time::Instant::now() + Duration::from_secs(deadline_secs);
    // `CTRLGIT_BENCH_MAX_ROWS=<n>` stops at that many rows so runs compare and do not swap;
    // `CTRLGIT_BENCH_CHECKPOINT=<n>` prints what the rows hold every n rows.
    let max_rows: usize = std::env::var("CTRLGIT_BENCH_MAX_ROWS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);
    let checkpoint: usize = std::env::var("CTRLGIT_BENCH_CHECKPOINT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut next_checkpoint = checkpoint;
    while d
        .app
        .repo_state
        .as_ref()
        .is_some_and(|r| r.has_more && r.rows.len() < max_rows)
        && std::time::Instant::now() < deadline
    {
        if checkpoint > 0 && d.app.repo_state.as_ref().unwrap().rows.len() >= next_checkpoint {
            next_checkpoint += checkpoint;
            let repo = d.app.repo_state.as_ref().unwrap();
            let n = repo.rows.len().max(1);
            // A row's own strings, and each author's name and email once: the rows of one
            // author share them (`Arc<str>`, two counts before the text).
            let mut names = HashSet::new();
            let strings: usize = repo
                .rows
                .iter()
                .map(|r| {
                    let mut shared = 0;
                    for name in [&r.author, &r.email] {
                        if names.insert(std::sync::Arc::as_ptr(name) as *const u8) {
                            shared += name.len() + 16;
                        }
                    }
                    r.hash.capacity()
                        + shared
                        + r.subject.capacity()
                        + r.description.capacity()
                        + r.parents.capacity() * std::mem::size_of::<String>()
                        + r.parents.iter().map(|p| p.capacity()).sum::<usize>()
                })
                .sum();
            let rows_struct = repo.rows.len() * std::mem::size_of::<ctrlgit_core::types::Row>();
            let layouts = &d.app.graph_state.layouts;
            let hash_idx = d.app.graph_state.hash_to_idx.capacity() * (24 + 8 + 1)
                + d.app
                    .graph_state
                    .hash_to_idx
                    .keys()
                    .map(|k| k.capacity())
                    .sum::<usize>();
            eprintln!(
                "CHECK rows {n} live {:.0} MB | rows strings {:.1} MB ({} B/row) Row structs {:.1} MB | lane layouts {:.1} MB for {} rows, {} kept whole, {} lanes | hash_to_idx ~{:.1} MB | {:.0?}",
                live_mb(),
                strings as f64 / 1048576.0,
                strings / n,
                rows_struct as f64 / 1048576.0,
                layouts.heap_bytes() as f64 / 1048576.0,
                layouts.len(),
                layouts.whole_rows(),
                d.app.graph_state.max_lanes,
                hash_idx as f64 / 1048576.0,
                started.elapsed(),
            );
        }
        frames.push(time(
            &mut d,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -1_000_000.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }],
        ));
    }
    eprintln!(
        "scroll to the end of the history: {:.0?}, {} rows, {:.1} MB live",
        started.elapsed(),
        d.app.repo_state.as_ref().unwrap().rows.len(),
        live_mb()
    );
    let slow: Vec<f64> = frames
        .iter()
        .filter(|f| f.as_millis() >= 100)
        .map(|f| f.as_secs_f64() * 1000.0)
        .collect();
    eprintln!(
        "frames of 100 ms or more while loading: {} ({:.0} ms in all), heap peak {:.1} MB, \
         {} full layouts and {} pages laid out on the UI thread",
        slow.len(),
        slow.iter().sum::<f64>(),
        peak_mb(),
        d.app.graph_state.full_layouts_here,
        d.app.graph_state.pages_laid_out_here
    );
    report("frames while loading to the end", frames);
    if let Some(query) = &search {
        // The hits kept over the pages are the ones a search of all the rows finds.
        d.step(Vec::new());
        let parsed = CommitSearchQuery::parse(query);
        let expected: Vec<String> = d
            .app
            .repo_state
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .filter(|row| row.hash != "WORKTREE")
            .filter(|row| {
                !parsed
                    .rows_found(std::slice::from_ref(*row), &Default::default())
                    .is_empty()
            })
            .map(|row| row.hash.clone())
            .collect();
        assert_eq!(d.app.graph_search_hits, expected, "the hits of every row");
        eprintln!("graph search after loading: {} hits", expected.len());
    }

    // Deep in the loaded history, away from its end (no page loads): scrolling three rows a
    // frame, and jumps between rows at 30% and 60% of it, as a scrollbar drag does. The view
    // is placed directly (`pending_scroll_y`): a wheel's delta is spread by egui over frames.
    let rows = d.app.repo_state.as_ref().unwrap().rows.len();
    let row_y = |row: usize| row as f32 * crate::graph::ROW_HEIGHT;
    d.app.graph_state.pending_scroll_y = Some(row_y(rows / 2));
    d.step(Vec::new());
    d.run_until("no page of commits loading", |app| {
        app.more_commits_epoch.is_none()
    });
    // A history read again when the last page came (`Reload`) is laid out before it answers:
    // the frames below measure the view, not that work on another thread.
    let refreshing = d.app.is_refreshing;
    d.run_until("no refresh running", |app| !app.is_refreshing);
    d.settle();
    eprintln!("a refresh was running after loading: {refreshing}");
    let deep_scroll: Vec<_> = (0..100)
        .map(|i| {
            d.app.graph_state.pending_scroll_y = Some(row_y(rows / 2 + 3 * i));
            time(&mut d, Vec::new())
        })
        .collect();
    report("scrolling deep in the history, 3 rows a frame", deep_scroll);
    let jumps: Vec<_> = (0..40)
        .map(|i| {
            let row = if i % 2 == 0 {
                rows * 3 / 10
            } else {
                rows * 6 / 10
            };
            d.app.graph_state.pending_scroll_y = Some(row_y(row + i));
            time(&mut d, Vec::new())
        })
        .collect();
    report("jumps between 30% and 60% of the history", jumps);

    // Deep in the history (80% of the rows): the arrow key walking down, each commit newly
    // selected shown in the details panel (whether it is on HEAD's branch), every frame timed
    // until its details are drawn.
    let deep = rows * 8 / 10;
    let deep_hash = d.app.repo_state.as_ref().unwrap().rows[deep].hash.clone();
    d.app.select_commit(deep_hash);
    d.settle();
    let (key_frames, until_detail) = arrow_keys(&mut d, 30);
    report("arrow key deep in the history, every frame", key_frames);
    report(
        "arrow key deep in the history, until details shown",
        until_detail,
    );

    // The context menu of the commit selected deep in the history, held open: what it offers
    // depends on whether the commit and HEAD are in each other's history.
    let selected = d.app.selected_hashes.iter().next().cloned().unwrap();
    let selected_row = d.app.graph_state.hash_to_idx[&selected];
    d.app.graph_state.pending_scroll_y = Some(row_y(selected_row.saturating_sub(5)));
    d.step(Vec::new());
    d.settle();
    // Found on an untimed frame that keeps what is drawn.
    d.tessellate = false;
    d.step(Vec::new());
    let subject = d.app.repo_state.as_ref().unwrap().rows[selected_row]
        .subject
        .clone();
    let short = selected[..7].to_string();
    let pos = d
        .commit_row(&short, &subject)
        .or_else(|| {
            // A longer abbreviation (`core.abbrev`), or the subject cut short.
            d.texts
                .iter()
                .rev()
                .find(|hit| {
                    hit.clip.contains(hit.center)
                        && hit.text.len() >= 7
                        && (selected.starts_with(&hit.text)
                            || subject.starts_with(hit.text.trim_end_matches('…')))
                })
                .map(|hit| hit.center)
        })
        .unwrap_or_else(|| panic!("the selected commit {short} {subject:?} in view"));
    d.tessellate = true;
    d.step(vec![Event::PointerMoved(pos)]);
    let mut opening: Vec<_> = [true, false]
        .into_iter()
        .map(|pressed| {
            time(
                &mut d,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            )
        })
        .collect();
    opening.extend((0..2).map(|_| time(&mut d, Vec::new())));
    let held: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    d.tessellate = false;
    d.step(Vec::new());
    assert!(
        d.has("\u{E182} Check Out Commit (Detached HEAD)"),
        "the commit's context menu open"
    );
    d.tessellate = true;
    report(
        "context menu deep in the history, its first frames",
        opening,
    );
    report("context menu deep in the history, held open", held);
    d.key(Key::Escape, Modifiers::NONE);
    d.settle();
    eprintln!("heap at the end: {:.1} MB live", live_mb());

    // What the view rebuilds is the layout: rows of windows spread over the whole history,
    // against the rows laid out again from the start, one at a time.
    let repo = d.app.repo_state.as_ref().unwrap();
    // The same inputs as the canvas's `update_cache`: the stashes not muted, the path filter.
    let stashes: std::collections::HashSet<String> = repo
        .stashes
        .iter()
        .filter(|s| !crate::branch_menu::is_stash_muted(repo, &s.r#ref, &s.hash))
        .map(|s| s.hash.clone())
        .collect();
    let laid_out = d.app.graph_state.layouts.len();
    let windows: Vec<usize> = (0..12).map(|i| i * laid_out / 12).collect();
    let mut expected = std::collections::HashMap::new();
    let mut index = 0;
    crate::graph::lanes::GraphLanes::lay_out_each(
        &repo.rows,
        repo.head.as_deref(),
        d.app.graph_state.last_has_wip,
        &stashes,
        crate::graph::lanes::LaneOptions {
            path_filtered: matches!(repo.filter, Some(ctrlgit_core::types::Filter::Path { .. })),
            first_parent: repo.first_parent,
            search_results: crate::graph::full_layout::search_results(repo),
        },
        |layout| {
            if windows.iter().any(|w| (*w..*w + 40).contains(&index)) {
                expected.insert(index, layout);
            }
            index += 1;
        },
    );
    assert_eq!(index, laid_out, "the rows laid out again");
    for start in windows {
        d.app.graph_state.layouts.prepare(start..start + 40);
        for row in start..(start + 40).min(laid_out) {
            assert_eq!(
                d.app.graph_state.layouts.get(row),
                expected.get(&row),
                "row {row} drawn as laid out"
            );
        }
    }
    eprintln!(
        "rows drawn as laid out: {} checked, {} kept whole",
        expected.len(),
        d.app.graph_state.layouts.whole_rows()
    );
}

/// Frame times and heap use of the Compare tab on a comparison with many changed files:
/// `CTRLGIT_BENCH_REPO=/path [CTRLGIT_BENCH_BASE=HEAD~1] cargo test --release -p ctrlgit-ui
/// --features heap-count --lib bench_compare -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_compare_navigation() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let base = std::env::var("CTRLGIT_BENCH_BASE").unwrap_or_else(|_| "HEAD~1".into());
    let repo = std::path::PathBuf::from(repo);
    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    d.settle();
    eprintln!("heap after open: {:.1} MB", live_mb());

    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };

    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("idle on the graph", idle);
    d.app.compare_base = base;
    d.app.compare_target = "HEAD".into();
    d.app.active_tab = AppTab::Compare;
    let started = std::time::Instant::now();
    d.run_until("the changed files", |app| {
        !app.compare_files_loading && !app.compare_files.is_empty()
    });
    eprintln!(
        "files listed: {:.0?}, {} files",
        started.elapsed(),
        d.app.compare_files.len()
    );
    d.run_until("the first diffs", |app| {
        app.compare_diff_pending.is_empty() && !app.compare_diff_cache.is_empty()
    });
    eprintln!(
        "first diffs shown: {:.0?}; heap {:.1} MB",
        started.elapsed(),
        live_mb()
    );

    let over_diffs = pos2(600.0, 500.0);
    d.step(vec![Event::PointerMoved(over_diffs)]);
    let scroll: Vec<_> = (0..300)
        .map(|i| time(&mut d, wheel(if i < 250 { -200.0 } else { 200.0 })))
        .collect();
    report("scrolling the diffs", scroll);

    // Jump to files spread over the list, as clicking them in the file list does.
    let count = d.app.compare_files.len();
    let mut jump_frames = Vec::new();
    let mut until_shown = Vec::new();
    for k in 0..40 {
        let file = d.app.compare_files[(k * 7919) % count].clone();
        let started = std::time::Instant::now();
        d.app.compare_jump_to(&file);
        jump_frames.push(time(&mut d, Vec::new()));
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < deadline
            && !d.app.compare_diff_cache.contains_key(&file.path)
        {
            d.step(Vec::new());
        }
        d.step(Vec::new());
        until_shown.push(started.elapsed());
    }
    report("frame after a jump", jump_frames);
    report("jump until its diff is shown", until_shown);
    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("idle after jumps", idle);
    eprintln!("heap after jumps: {:.1} MB", live_mb());

    // All the way down and back up, reading diffs as they come into view.
    let started = std::time::Instant::now();
    let mut peak = live_mb();
    let mut frames = Vec::new();
    for i in 0..600 {
        frames.push(time(&mut d, wheel(if i < 500 { -2500.0 } else { 2500.0 })));
        peak = peak.max(live_mb());
    }
    eprintln!(
        "scrolled through: {:.0?}, {} diffs in memory, heap {:.1} MB (peak {:.1} MB)",
        started.elapsed(),
        d.app.compare_diff_cache.len(),
        live_mb(),
        peak
    );
    report("scrolling through every file", frames);

    d.app.active_tab = AppTab::Graph;
    for _ in 0..30 {
        d.step(Vec::new());
    }
    std::thread::sleep(Duration::from_millis(200));
    d.settle();
    eprintln!("heap after leaving Compare: {:.1} MB", live_mb());
}

/// Timings of the reads behind opening and refreshing a large repository, and frame times of
/// the working changes and of a commit with many files:
/// `CTRLGIT_BENCH_REPO=/path cargo test --release -p ctrlgit-ui --features heap-count --lib bench_workflows -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_workflows() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let root = repo.to_string_lossy().to_string();
    let config = bench_config();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let median = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.1} ms, max {:.1} ms over {}",
            ms(times[times.len() / 2]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let timed = |f: &mut dyn FnMut()| {
        let started = std::time::Instant::now();
        f();
        started.elapsed()
    };

    let limit = config.initial_load_commits as usize;
    let mut cursor = None;
    let full: Vec<_> = (0..3)
        .map(|_| {
            timed(&mut || {
                let (_, next) =
                    ctrlgit_core::repo::refresh_repo_state(&root, limit, None, None, &config, None)
                        .expect("full refresh");
                cursor = Some(next);
            })
        })
        .collect();
    median("full refresh", full);
    let incremental: Vec<_> = (0..5)
        .map(|_| {
            timed(&mut || {
                ctrlgit_core::repo::refresh_repo_state(
                    &root,
                    limit,
                    None,
                    None,
                    &config,
                    cursor.as_ref(),
                )
                .expect("incremental refresh");
            })
        })
        .collect();
    median("incremental refresh (idle tick)", incremental);
    let status: Vec<_> = (0..5)
        .map(|_| {
            timed(&mut || {
                ctrlgit_core::repo::working_status(&root).expect("status");
            })
        })
        .collect();
    median("status", status);
    let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    let detail: Vec<_> = (0..3)
        .map(|_| {
            timed(&mut || {
                ctrlgit_core::repo::get_commit_detail(&root, &head).expect("detail");
            })
        })
        .collect();
    median("detail of HEAD (first is cold)", detail);
    let probes = |f: &mut dyn FnMut()| {
        let before = ctrlgit_core::git::inproc::config_probes();
        f();
        ctrlgit_core::git::inproc::config_probes() - before
    };
    eprintln!(
        "config probes: full refresh {}, idle tick {}, cached detail {}",
        probes(&mut || {
            ctrlgit_core::repo::refresh_repo_state(&root, limit, None, None, &config, None)
                .expect("full refresh");
        }),
        probes(&mut || {
            ctrlgit_core::repo::refresh_repo_state(
                &root,
                limit,
                None,
                None,
                &config,
                cursor.as_ref(),
            )
            .expect("incremental refresh");
        }),
        probes(&mut || {
            ctrlgit_core::repo::get_commit_detail(&root, &head).expect("detail");
        }),
    );

    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), config.clone());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    let started = std::time::Instant::now();
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    eprintln!("open: {:.0?}; heap {:.1} MB", started.elapsed(), live_mb());

    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };
    let over_inspector = pos2(1450.0, 600.0);

    for (what, tree) in [("tree", true), ("flat", false)] {
        d.app.config.files_tree_view = tree;
        open_working_changes(&mut d.app);
        d.settle();
        let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
        report(&format!("working changes ({what}), idle"), idle);
        d.step(vec![Event::PointerMoved(over_inspector)]);
        let scroll: Vec<_> = (0..200)
            .map(|i| time(&mut d, wheel(if i < 150 { -300.0 } else { 300.0 })))
            .collect();
        report(&format!("working changes ({what}), scrolling"), scroll);

        let started = std::time::Instant::now();
        d.app.select_commit(head.clone());
        d.run_until("the wide commit", |app| {
            app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
        });
        eprintln!("wide commit shown ({what}): {:.0?}", started.elapsed());
        let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
        report(&format!("wide commit ({what}), idle"), idle);
        d.step(vec![Event::PointerMoved(over_inspector)]);
        let scroll: Vec<_> = (0..200)
            .map(|i| time(&mut d, wheel(if i < 150 { -300.0 } else { 300.0 })))
            .collect();
        report(&format!("wide commit ({what}), scrolling"), scroll);
    }
    // One huge diff in the diff view, when the repository has a changed `huge.txt`.
    if repo.join("huge.txt").exists() {
        open_working_changes(&mut d.app);
        d.settle();
        let file = FileChange {
            status: "M".into(),
            path: "huge.txt".into(),
            old_path: None,
        };
        let started = std::time::Instant::now();
        d.app.inspector_state.selected_file = Some(file.clone());
        d.app.inspector_state.is_working_tree = true;
        d.app.inspector_state.is_staged = false;
        d.app.request_file_diff(DiffSource::Unstaged, &file, true);
        d.run_until("the huge diff", |app| {
            app.inspector_state
                .diff_content
                .as_ref()
                .is_some_and(|diff| diff.len() > 1_000_000)
        });
        eprintln!("huge diff shown: {:.0?}", started.elapsed());
        for mode in [DiffMode::Unified, DiffMode::SideBySide] {
            d.app.config.diff_style = diff_style_of(mode).into();
            d.settle();
            let idle: Vec<_> = (0..30).map(|_| time(&mut d, Vec::new())).collect();
            report(&format!("huge diff ({mode:?}), idle"), idle);
            d.step(vec![Event::PointerMoved(pos2(700.0, 500.0))]);
            let scroll: Vec<_> = (0..100).map(|_| time(&mut d, wheel(-3000.0))).collect();
            report(&format!("huge diff ({mode:?}), scrolling"), scroll);
        }
        // Ctrl+F: each key of the query searches the whole diff again.
        d.key(Key::F, Modifiers::CTRL);
        let typing: Vec<_> = "CHANGED text 9"
            .chars()
            .map(|c| time(&mut d, vec![Event::Text(c.to_string())]))
            .collect();
        assert!(
            d.app
                .inspector_state
                .diff_selection
                .view
                .find
                .query
                .ends_with("text 9"),
            "typed into the search"
        );
        report("huge diff, Ctrl+F typing", typing);
        d.key(Key::Escape, Modifiers::NONE);
    }
    eprintln!("heap at the end: {:.1} MB", live_mb());
}

/// Frame times of a diff of source code, with its syntax colours, in both modes, wrapped
/// and not: `CTRLGIT_BENCH_REPO=/path CTRLGIT_BENCH_FILE=src/main.rs cargo test --release -p
/// ctrlgit-ui --lib bench_code_diff -- --ignored --nocapture`. The file must have unstaged
/// changes.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO and CTRLGIT_BENCH_FILE"]
fn bench_code_diff() {
    let (Some(repo), Some(path)) = (
        std::env::var_os("CTRLGIT_BENCH_REPO"),
        std::env::var("CTRLGIT_BENCH_FILE").ok(),
    ) else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };
    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("idle on the graph", idle);

    open_working_changes(&mut d.app);
    d.settle();
    let file = FileChange {
        status: "M".into(),
        path: path.clone(),
        old_path: None,
    };
    d.app.inspector_state.selected_file = Some(file.clone());
    d.app.inspector_state.is_working_tree = true;
    d.app.inspector_state.is_staged = false;
    d.app.request_file_diff(DiffSource::Unstaged, &file, true);
    d.run_until("the diff", |app| {
        app.inspector_state
            .diff_content
            .as_ref()
            .is_some_and(|diff| !diff.is_empty())
    });
    for wrap in [false, true] {
        d.app.config.diff_word_wrap = wrap;
        for mode in [DiffMode::Unified, DiffMode::SideBySide] {
            d.app.config.diff_style = diff_style_of(mode).into();
            d.settle();
            // The colours arrive from the worker.
            for _ in 0..50 {
                std::thread::sleep(Duration::from_millis(10));
                d.step(Vec::new());
            }
            let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
            report(&format!("{path} ({mode:?}, wrap {wrap}), idle"), idle);
            d.step(vec![Event::PointerMoved(pos2(700.0, 500.0))]);
            let scroll: Vec<_> = (0..200)
                .map(|i| time(&mut d, wheel(if i < 150 { -400.0 } else { 400.0 })))
                .collect();
            report(
                &format!("{path} ({mode:?}, wrap {wrap}), scrolling"),
                scroll,
            );
            let hover: Vec<_> = (0..100)
                .map(|i| {
                    time(
                        &mut d,
                        vec![Event::PointerMoved(pos2(
                            300.0 + (i % 10) as f32 * 80.0,
                            200.0 + (i / 10) as f32 * 50.0,
                        ))],
                    )
                })
                .collect();
            report(
                &format!("{path} ({mode:?}, wrap {wrap}), pointer moving"),
                hover,
            );
        }
    }
    d.app.config.diff_word_wrap = false;

    // Clicking through the changed files: until each diff is read and drawn, and its first
    // frame (the layout is built then).
    let changed: Vec<String> = git_stdout(&repo, &["diff", "--name-only"])
        .lines()
        .map(str::to_string)
        .collect();
    for mode in [DiffMode::Unified, DiffMode::SideBySide] {
        d.app.config.diff_style = diff_style_of(mode).into();
        let (mut shown, mut first) = (Vec::new(), Vec::new());
        for change in changed.iter().take(40) {
            let file = FileChange {
                status: "M".into(),
                path: change.clone(),
                old_path: None,
            };
            let started = std::time::Instant::now();
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.request_file_diff(DiffSource::Unstaged, &file, true);
            let mut frame = Duration::ZERO;
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            while std::time::Instant::now() < deadline {
                frame = time(&mut d, Vec::new());
                if d.app.inspector_state.diff_content.is_some() && !d.app.diff_loading {
                    break;
                }
            }
            first.push(frame);
            shown.push(started.elapsed());
        }
        report(&format!("click a file until shown ({mode:?})"), shown);
        report(&format!("first frame of a diff ({mode:?})"), first);
    }

    // A comparison of many files of code, when CTRLGIT_BENCH_BASE names a commit.
    if let Ok(base) = std::env::var("CTRLGIT_BENCH_BASE") {
        d.app.compare_base = base;
        d.app.compare_target = "HEAD".into();
        d.app.active_tab = AppTab::Compare;
        d.run_until("the changed files", |app| {
            !app.compare_files_loading && !app.compare_files.is_empty()
        });
        d.run_until("the first diffs", |app| {
            app.compare_diff_pending.is_empty() && !app.compare_diff_cache.is_empty()
        });
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(10));
            d.step(Vec::new());
        }
        let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
        report("compare, idle", idle);
        d.step(vec![Event::PointerMoved(pos2(600.0, 500.0))]);
        let scroll: Vec<_> = (0..300)
            .map(|i| time(&mut d, wheel(if i < 250 { -300.0 } else { 300.0 })))
            .collect();
        report("compare, scrolling", scroll);
    }
    eprintln!("heap at the end: {:.1} MB", live_mb());
}

/// Clicks, frame times and git processes of the conflicts panel and the merge tool, on a
/// merge stopped at many conflicts (`scripts/bench_repos.py conflicts`):
/// `CTRLGIT_BENCH_REPO=/path cargo test --release -p ctrlgit-ui --features heap-count --lib bench_conflicts -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_conflicts() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo =
        canonical_path(&std::path::PathBuf::from(repo)).expect("canonicalize the repository");
    // Saving resolves files: every run starts from the merge stopped at all of its conflicts.
    git(&repo, &["reset", "-q", "--hard", "HEAD"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at conflicts");
    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    let started = std::time::Instant::now();
    d.run_until("the conflicts", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| !r.working.conflicts.is_empty())
            && !app.is_refreshing
    });
    eprintln!(
        "open: {:.0?}, {} conflicted files",
        started.elapsed(),
        d.app.repo_state.as_ref().unwrap().working.conflicts.len()
    );
    open_working_changes(&mut d.app);
    d.settle();

    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {}",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };
    // Finds the widget on an untimed frame with AccessKit on (the window builds its tree only for
    // a screen reader, and a long text costs a node per row), then times the click's frames.
    let click = |d: &mut Driver, label: &str, rightmost: bool| -> Duration {
        d.tessellate = false;
        d.ctx.enable_accesskit();
        d.step(Vec::new());
        d.ctx.disable_accesskit();
        d.tessellate = true;
        let mut matches: Vec<Pos2> = d.widget_matches(label).iter().map(|w| w.center).collect();
        matches.sort_by(|a, b| a.x.total_cmp(&b.x));
        let pos = if rightmost {
            matches.last().copied()
        } else {
            matches.first().copied()
        }
        .unwrap_or_else(|| panic!("no `{label}`: {:?}", d.visible_labels()));
        d.step(vec![Event::PointerMoved(pos)]);
        let started = std::time::Instant::now();
        for pressed in [true, false] {
            d.step(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        started.elapsed()
    };
    let conflict = |path: &str| FileChange {
        status: "C".into(),
        path: path.into(),
        old_path: None,
    };

    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("conflicts panel, idle", idle);

    let paths: Vec<String> = d
        .app
        .repo_state
        .as_ref()
        .unwrap()
        .working
        .conflicts
        .iter()
        .map(|f| f.path.clone())
        .collect();
    let small: Vec<&String> = paths.iter().filter(|p| !p.starts_with("large/")).collect();
    let mut opens = Vec::new();
    let (mut processes, mut probes) = (0, 0);
    for path in small.iter().take(10) {
        let before = last_git_command_id();
        let probes_before = ctrlgit_core::git::inproc::config_probes_on_this_thread();
        let started = std::time::Instant::now();
        d.app.open_conflict_file(conflict(path));
        probes = ctrlgit_core::git::inproc::config_probes_on_this_thread() - probes_before;
        d.step(Vec::new());
        opens.push(started.elapsed());
        processes = git_commands_since(&repo, before).len();
    }
    report("open a 200-line conflict until drawn", opens);
    eprintln!("git processes per open: {processes}, configuration probes: {probes}");

    let big = paths
        .iter()
        .find(|p| p.starts_with("large/"))
        .expect("the big conflicted file")
        .clone();
    let before = last_git_command_id();
    let started = std::time::Instant::now();
    d.app.open_conflict_file(conflict(&big));
    d.step(Vec::new());
    eprintln!(
        "open the 20 000-line, 500-conflict file until drawn: {:.1} ms, {} git processes",
        ms(started.elapsed()),
        git_commands_since(&repo, before).len()
    );
    d.settle();
    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("big conflict, idle", idle);
    let hover: Vec<_> = (0..60)
        .map(|i| {
            time(
                &mut d,
                vec![Event::PointerMoved(pos2(300.0 + i as f32 * 5.0, 300.0))],
            )
        })
        .collect();
    report("big conflict, pointer over the panes", hover);
    let scroll: Vec<_> = (0..100)
        .map(|i| time(&mut d, wheel(if i < 80 { -400.0 } else { 400.0 })))
        .collect();
    report("big conflict, scrolling the panes", scroll);
    d.step(vec![Event::PointerMoved(pos2(500.0, 800.0))]);
    let scroll: Vec<_> = (0..100)
        .map(|i| time(&mut d, wheel(if i < 80 { -400.0 } else { 400.0 })))
        .collect();
    report("big conflict, scrolling the output", scroll);
    // The scrolling left the first conflict out of view: back to it.
    let editor = d
        .app
        .inspector_state
        .conflict_editor
        .as_mut()
        .expect("the big file is open");
    editor.active_conflict = 1;
    editor.step_conflict(false);
    d.settle();
    let picks: Vec<_> = (0..10)
        .map(|i| {
            let pick = click(
                &mut d,
                &format!("{} conflict {}", if i % 2 == 0 { "B" } else { "A" }, i + 1),
                false,
            );
            pick + click(
                &mut d,
                "Next conflict, after the last the first (F7)",
                false,
            )
        })
        .collect();
    report(
        "big conflict, pick a side and go to the next one (4 frames)",
        picks,
    );
    let take_all = click(&mut d, "Take all of B", true);
    eprintln!("big conflict, take all of B: {:.1} ms", ms(take_all));
    let idle: Vec<_> = (0..30).map(|_| time(&mut d, Vec::new())).collect();
    report("big conflict, idle with every conflict resolved", idle);

    // Resolve small files one after the other, as Save opens the next conflicted file.
    d.app.open_conflict_file(conflict(small[0]));
    d.settle();
    let mut saves = Vec::new();
    let mut processes = 0;
    for _ in 0..5 {
        let path = d
            .app
            .inspector_state
            .conflict_editor
            .as_ref()
            .map(|e| e.path.clone());
        click(&mut d, "Take all of B", true);
        d.step(Vec::new());
        let before = last_git_command_id();
        let took = click(&mut d, "Save and mark resolved", false);
        let next = d
            .app
            .inspector_state
            .conflict_editor
            .as_ref()
            .map(|e| e.path.clone());
        assert_ne!(path, next, "Save opens the next conflict");
        saves.push(took);
        processes = git_commands_since(&repo, before).len();
        d.run_until("the refresh after saving", |app| !app.is_refreshing);
        d.step(Vec::new());
    }
    report("save and open the next conflict (2 frames)", saves);
    eprintln!("git processes per save: {processes}");
}

/// What resolving a conflict costs the window (0.34 plan, phase 6b; M3): *Save and mark
/// resolved*, *Mark resolved* of the file open in the merge tool, the external merge tool closing
/// on a resolved file, a conflict opened, and the operation panel with a large `rr-cache`. For
/// each, the longest frame from the click until everything it started is done (how long the
/// window stops), the time until the next conflict is open, and what the window's thread asked:
/// git processes and counted reads of the disk (`git::exec::take_window_thread_work`). The
/// repository is made in the folder `CTRLGIT_BENCH_REPO` names (emptied first):
/// `CTRLGIT_BENCH_REPO=/scratch/writes cargo test --release -p ctrlgit-ui --features heap-count --lib bench_conflict_writes -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_conflict_writes() {
    use ctrlgit_core::git::exec::take_window_thread_work;
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let _ = fs::remove_dir_all(&repo);
    fs::create_dir_all(&repo).expect("create the repository's folder");
    let repo = canonical_path(&repo).expect("canonicalize the repository");
    /// Clicks of each kind, and the resolutions recorded in `rr-cache` for the last one.
    const CLICKS: usize = 6;
    const RECORDED: usize = 2_000;
    let files = CLICKS * 4 + 4;
    let name = |i: usize| format!("file{i:03}.txt");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Bench"]);
    git(&repo, &["config", "user.email", "bench@example.com"]);
    let write_all = |what: &str| {
        for i in 0..files {
            let lines: String = (0..200)
                .map(|n| match n {
                    100 => format!("{what} {i}\n"),
                    _ => format!("common {n}\n"),
                })
                .collect();
            fs::write(repo.join(name(i)), lines).expect("write a file");
        }
    };
    write_all("base");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    write_all("incoming");
    git(&repo, &["commit", "-q", "-am", "incoming"]);
    git(&repo, &["checkout", "-q", "main"]);
    write_all("current");
    git(&repo, &["commit", "-q", "-am", "current"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at conflicts");

    let ctx = egui::Context::default();
    let mut config = bench_config();
    // A merge tool that closes at once: the file it finds is the resolution.
    config.merge_tool_command = "git log -1 --format=tformat:resolved --output=$MERGED".into();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), config);
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    let shown = |app: &CtrlGitApp| {
        app.inspector_state
            .conflict_editor
            .as_ref()
            .map(|editor| editor.path.clone())
    };
    let settled = |app: &CtrlGitApp| {
        app.local_jobs_pending == 0
            && app.reads_pending == 0
            && !app.is_refreshing
            && app.status_after_refresh.is_none()
    };
    d.run_until("the conflicts, the first one open", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| r.working.conflicts.len() == files)
            && shown(app).is_some()
            && settled(app)
    });
    d.settle();

    #[derive(Default)]
    struct Cost {
        stops: Vec<Duration>,
        opens: Vec<Duration>,
        git: usize,
        reads: usize,
    }
    // `act` (its frame timed with the others), then frames until `open` and everything is done.
    let measure = |d: &mut Driver,
                   cost: &mut Cost,
                   act: &mut dyn FnMut(&mut Driver),
                   open: &dyn Fn(&CtrlGitApp) -> bool| {
        take_window_thread_work();
        let started = std::time::Instant::now();
        act(d);
        d.step(Vec::new());
        let mut longest = started.elapsed();
        let mut opened = None;
        loop {
            if opened.is_none() && open(&d.app) {
                opened = Some(started.elapsed());
            }
            if opened.is_some() && settled(&d.app) {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "not done in 60 s"
            );
            let frame = std::time::Instant::now();
            d.step(Vec::new());
            longest = longest.max(frame.elapsed());
            std::thread::sleep(Duration::from_millis(1));
        }
        let work = take_window_thread_work();
        cost.stops.push(longest);
        cost.opens.push(opened.unwrap_or_default());
        cost.git = cost.git.max(work.git.len());
        cost.reads = cost.reads.max(work.disk_reads.len());
    };
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut cost: Cost| {
        cost.stops.sort();
        cost.opens.sort();
        let median = |times: &[Duration]| ms(times[times.len() / 2]);
        eprintln!(
            "{what}: the window stops {:.1} ms (max {:.1}), done on screen in {:.1} ms (max {:.1}); \
             on its thread at most {} git processes, {} reads",
            median(&cost.stops),
            ms(*cost.stops.last().unwrap()),
            median(&cost.opens),
            ms(*cost.opens.last().unwrap()),
            cost.git,
            cost.reads
        );
    };
    let resolved = |path: &str| {
        fs::write(repo.join(path), "resolved by hand\n").expect("resolve a file");
    };

    let mut cost = Cost::default();
    for _ in 0..CLICKS {
        let path = shown(&d.app).expect("a conflict open");
        let editor = d.app.inspector_state.conflict_editor.as_mut().unwrap();
        editor.proposal = "resolved in the Output\n".into();
        d.step(Vec::new());
        measure(
            &mut d,
            &mut cost,
            &mut |d| {
                d.step(vec![Event::Key {
                    key: Key::S,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                }]);
            },
            &|app| shown(app).is_some_and(|now| now != path),
        );
        assert_eq!(
            fs::read_to_string(repo.join(&path)).unwrap(),
            "resolved in the Output\n"
        );
    }
    report("Save and mark resolved", cost);

    let mut cost = Cost::default();
    for _ in 0..CLICKS {
        let path = shown(&d.app).expect("a conflict open");
        resolved(&path);
        measure(
            &mut d,
            &mut cost,
            &mut |d| d.app.mark_conflicts_resolved(vec![path.clone()], false),
            &|app| shown(app).is_some_and(|now| now != path),
        );
    }
    report("Mark resolved", cost);

    let mut cost = Cost::default();
    for _ in 0..CLICKS {
        let path = shown(&d.app).expect("a conflict open");
        measure(
            &mut d,
            &mut cost,
            &mut |d| d.app.launch_merge_tool(path.clone()),
            &|app| shown(app).is_some_and(|now| now != path),
        );
    }
    report("the external merge tool closed", cost);

    let conflicts: Vec<FileChange> = d.app.repo_state.as_ref().unwrap().working.conflicts.clone();
    let mut cost = Cost::default();
    for i in 0..CLICKS {
        let file = conflicts[(i + 1) % conflicts.len()].clone();
        let path = file.path.clone();
        measure(
            &mut d,
            &mut cost,
            &mut |d| d.app.open_conflict_file(file.clone()),
            &|app| shown(app).as_deref() == Some(path.as_str()),
        );
    }
    report("a conflict opened", cost);

    // The panel beside the graph, the merge tool closed: the rerere line is read again after
    // each file resolved.
    git(&repo, &["config", "rerere.enabled", "true"]);
    for i in 0..RECORDED {
        fs::create_dir_all(repo.join(format!(".git/rr-cache/{i:040x}"))).expect("a resolution");
    }
    d.app.close_conflict_editor();
    d.settle();
    let mut cost = Cost::default();
    for file in conflicts.iter().take(CLICKS) {
        resolved(&file.path);
        let before = d.app.repo_state.as_ref().unwrap().working.conflicts.len();
        measure(
            &mut d,
            &mut cost,
            &mut |d| {
                d.app
                    .mark_conflicts_resolved(vec![file.path.clone()], false)
            },
            &|app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.len() < before)
            },
        );
    }
    report(
        "Mark resolved beside the panel, 2 000 resolutions recorded",
        cost,
    );
}

/// What the refs sidebar adds to an idle frame of the graph, by its sections and with a filter:
/// each case is timed with the sidebar shown and hidden, alternating, so the difference is the
/// sidebar (its layout, its rows and their tessellation).
/// `CTRLGIT_BENCH_REPO=/path cargo test --release -p ctrlgit-ui --features heap-count --lib
/// bench_sidebar -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_sidebar() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    d.settle();
    {
        let repo = d.app.repo_state.as_ref().unwrap();
        eprintln!(
            "{} local branches, {} remote branches, {} tags",
            repo.branches.len(),
            repo.remote_branches.len(),
            repo.tags.len()
        );
    }

    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let median = |mut times: Vec<Duration>| {
        times.sort();
        times[times.len() / 2]
    };
    // A frame with the pointer over the graph, as when the mouse moves there.
    let over_graph = pos2(900.0, 500.0);
    let measure = |d: &mut Driver, what: &str| {
        let (mut shown, mut hidden) = (Vec::new(), Vec::new());
        for round in 0..20 {
            for show in [round % 2 == 0, round % 2 != 0] {
                d.app.config.show_sidebar = show;
                for _ in 0..3 {
                    d.step(vec![Event::PointerMoved(over_graph)]);
                }
                for _ in 0..10 {
                    let started = std::time::Instant::now();
                    d.step(vec![Event::PointerMoved(over_graph)]);
                    if show { &mut shown } else { &mut hidden }.push(started.elapsed());
                }
            }
        }
        let (shown, hidden) = (median(shown), median(hidden));
        eprintln!(
            "{what}: frame {:.2} ms with the sidebar, {:.2} ms without: sidebar {:.2} ms",
            ms(shown),
            ms(hidden),
            ms(shown.saturating_sub(hidden))
        );
    };

    measure(&mut d, "default sections (local and remote open)");
    d.app.sidebar_state.tags_open = true;
    measure(&mut d, "tags open too");
    d.app.sidebar_state.refs_filter = "a".into();
    measure(&mut d, "filter \"a\"");
    d.app.sidebar_state.refs_filter = "zzzz".into();
    measure(&mut d, "filter matching nothing");
    d.app.config.show_sidebar = true;
}

/// Frame times and heap of a long Markdown file, in its source (the file view as it was before
/// the preview) and in its preview:
/// `CTRLGIT_BENCH_REPO=/path CTRLGIT_BENCH_MD=CHANGELOG.md cargo test --release -p ctrlgit-ui
/// --features heap-count --lib bench_markdown -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO and CTRLGIT_BENCH_MD"]
fn bench_markdown() {
    let (Some(repo), Some(file)) = (
        std::env::var_os("CTRLGIT_BENCH_REPO"),
        std::env::var("CTRLGIT_BENCH_MD").ok(),
    ) else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    d.settle();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, delta),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    };
    let over_text = pos2(900.0, 500.0);
    let heap_before = live_mb();

    for preview in [false, true] {
        let what = if preview { "preview" } else { "source" };
        let started = std::time::Instant::now();
        if preview {
            d.app.open_markdown_preview(file.clone(), None);
            d.run_until("the preview to be read", |app| app.markdown.kept_docs() > 0);
        } else {
            d.app.editor_preview = false;
            d.app.open_editor_file(file.clone());
        }
        let mut first_frames = Vec::new();
        for _ in 0..3 {
            first_frames.push(time(&mut d, Vec::new()));
        }
        eprintln!(
            "{what}: open {:.0?} (first frames {:.1} / {:.1} / {:.1} ms), heap {:.1} MB",
            started.elapsed(),
            ms(first_frames[0]),
            ms(first_frames[1]),
            ms(first_frames[2]),
            live_mb()
        );
        let idle: Vec<_> = (0..60)
            .map(|_| time(&mut d, vec![Event::PointerMoved(over_text)]))
            .collect();
        report(&format!("{what} idle"), idle);
        let scroll: Vec<_> = (0..300)
            .map(|i| time(&mut d, vec![wheel(if i < 250 { -300.0 } else { 300.0 })]))
            .collect();
        report(&format!("{what} scrolling"), scroll);
        if preview {
            // Jumps to headings across the document, as its links and anchors do.
            let doc = d
                .app
                .markdown
                .doc(&d.ctx.clone(), &d.app.editor_file_content.clone().unwrap())
                .unwrap();
            let mut anchors: Vec<(usize, String)> =
                doc.anchors.iter().map(|(k, v)| (*v, k.clone())).collect();
            anchors.sort();
            let mut jumps = Vec::new();
            for step in 1..=10 {
                let (_, anchor) = &anchors[anchors.len() * step / 11];
                d.app.markdown.view.go_to_anchor(Some(anchor.clone()));
                jumps.push(time(&mut d, Vec::new()));
                jumps.push(time(&mut d, Vec::new()));
            }
            report("preview jumps to a heading (two frames each)", jumps);
            eprintln!(
                "preview: {} blocks, document heap {:.1} MB, layouts {:.1} MB",
                doc.blocks.len(),
                doc.heap_bytes() as f64 / 1048576.0,
                d.app.markdown.view.heap_bytes() as f64 / 1048576.0
            );
        }
    }
    d.app.editor_file_path = None;
    d.app.editor_file_content = None;
    for _ in 0..5 {
        d.step(Vec::new());
    }
    std::thread::sleep(Duration::from_millis(300));
    d.step(Vec::new());
    eprintln!(
        "heap: {:.1} MB before, {:.1} MB after closing the file",
        heap_before,
        live_mb()
    );
}
/// The bar of repository tabs drawn alone, with 3 tabs (all on the bar) and with 40 and 100 (most
/// of them in the menu), the tab shown in the middle: what a frame spends on it, against a frame
/// with nothing in it.
/// `cargo test --release -p ctrlgit-ui --lib bench_repo_tab_bar -- --ignored --nocapture`.
#[test]
#[ignore = "benchmark"]
fn bench_repo_tab_bar() {
    isolate_bench_config();
    let config_dir =
        std::env::temp_dir().join(format!("ctrlgit_bench_tabs_{}", std::process::id()));
    // SAFETY: before the app and its threads start; the benchmarks run one at a time.
    unsafe { std::env::set_var(ctrlgit_core::config::CONFIG_DIR_ENV, &config_dir) };
    let ctx = egui::Context::default();
    let mut app = CtrlGitApp::started(&ctx, None, bench_config());
    let mut frame = 0;
    let mut time_frames = |app: &mut CtrlGitApp, bar: bool| {
        let mut times = Vec::new();
        for i in 0..1200 {
            frame += 1;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0))),
                time: Some(frame as f64 / 60.0),
                ..Default::default()
            };
            let started = std::time::Instant::now();
            let _ = ctx.run_ui(input, |ui| {
                egui::Panel::top("repo_tabs_bar").show(ui, |ui| {
                    if bar {
                        let (mut open, mut close) = (None, None);
                        app.render_repo_tabs_bar(ui, &mut open, &mut close);
                        assert!(open.is_none() && close.is_none());
                    }
                });
            });
            if i >= 200 {
                times.push(started.elapsed());
            }
        }
        times.sort();
        let us = |d: Duration| d.as_secs_f64() * 1e6;
        (
            us(times[times.len() / 2]),
            us(times[times.len() * 9 / 10]),
            us(*times.last().unwrap()),
        )
    };
    let (median, p90, max) = time_frames(&mut app, false);
    eprintln!("empty frame: median {median:.0} µs, p90 {p90:.0} µs, max {max:.0} µs");
    for count in [3usize, 40, 100] {
        app.open_repo_tabs = (0..count)
            .map(|i| format!("/work/firmware-platform-library-{i:03}"))
            .collect();
        app.repo_root = app.open_repo_tabs[count / 2].clone();
        let (median, p90, max) = time_frames(&mut app, true);
        eprintln!(
            "{count} tabs: median {median:.0} µs, p90 {p90:.0} µs, max {max:.0} µs per frame"
        );
    }
    let _ = fs::remove_dir_all(&config_dir);
}

/// What a click on a conflict's side costs the window: *Use incoming version* on binary files
/// rewritten by hand (each goes to the bin first, then the next conflict opens), then
/// *Restart* of one file edited again. Prints, per click, the longest frame from the click until
/// the next conflict is open and the jobs and refresh are done (how long the window stops), that
/// whole time, and the git processes started meanwhile. The repository is made in the folder
/// `CTRLGIT_BENCH_REPO` names (emptied first):
/// `CTRLGIT_BENCH_REPO=/scratch/sides cargo test --release -p ctrlgit-ui --features heap-count --lib bench_conflict_sides -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_conflict_sides() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let _ = fs::remove_dir_all(&repo);
    fs::create_dir_all(&repo).expect("create the repository's folder");
    let repo = canonical_path(&repo).expect("canonicalize the repository");
    const FILES: usize = 8;
    let name = |i: usize| format!("blob{i}.bin");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Bench"]);
    git(&repo, &["config", "user.email", "bench@example.com"]);
    let write_all = |what: &str| {
        for i in 0..FILES {
            fs::write(repo.join(name(i)), format!("\0{what} {i}\n")).expect("write a file");
        }
    };
    write_all("base");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    write_all("incoming");
    git(&repo, &["commit", "-q", "-am", "incoming"]);
    git(&repo, &["checkout", "-q", "main"]);
    write_all("current");
    git(&repo, &["commit", "-q", "-am", "current"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at conflicts");
    // Rewritten by hand: none is a side, so each goes to the bin before the side is written.
    write_all("by hand");

    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    d.run_until("the conflicts", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| r.working.conflicts.len() == FILES)
            && !app.is_refreshing
    });
    open_working_changes(&mut d.app);
    d.app.open_conflict_file(FileChange {
        status: "C".into(),
        path: name(0),
        old_path: None,
    });
    d.settle();
    assert!(d.app.config.discard_to_trash, "the bin is on");

    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.1} ms, max {:.1} ms over {}",
            ms(times[times.len() / 2]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    // Frames until `done`, timed: the longest one, the time since `started` when `open` first
    // held (the next conflict on screen), and the time until `done`.
    let until = |d: &mut Driver,
                 started: std::time::Instant,
                 open: &dyn Fn(&CtrlGitApp) -> bool,
                 done: &dyn Fn(&CtrlGitApp) -> bool| {
        let mut longest = Duration::ZERO;
        let mut opened = None;
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            if opened.is_none() && open(&d.app) {
                opened = Some(started.elapsed());
            }
            if opened.is_some() && done(&d.app) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "not done in 30 s");
            let frame = std::time::Instant::now();
            d.step(Vec::new());
            longest = longest.max(frame.elapsed());
            std::thread::sleep(Duration::from_millis(1));
        }
        (longest, opened.unwrap_or_default(), started.elapsed())
    };
    let settled = |app: &CtrlGitApp| {
        app.local_jobs_pending == 0 && !app.is_refreshing && app.status_after_refresh.is_none()
    };

    let (mut stalls, mut opens, mut totals, mut processes) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..FILES {
        let editor = d
            .app
            .inspector_state
            .conflict_editor
            .as_ref()
            .expect("a conflict open");
        assert_eq!(editor.path, name(i));
        // The button found on an untimed frame, with AccessKit on (`bench_conflicts`).
        d.tessellate = false;
        d.ctx.enable_accesskit();
        d.step(Vec::new());
        d.ctx.disable_accesskit();
        d.tessellate = true;
        let label = d
            .visible_labels()
            .into_iter()
            .find(|label| label.starts_with("Use incoming version"))
            .unwrap_or_else(|| panic!("no side to use: {:?}", d.visible_labels()));
        let pos = d.target(&label).expect("the side's button");
        d.step(vec![Event::PointerMoved(pos)]);
        let before = last_git_command_id();
        let started = std::time::Instant::now();
        let mut longest = Duration::ZERO;
        for pressed in [true, false] {
            let frame = std::time::Instant::now();
            d.step(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
            longest = longest.max(frame.elapsed());
        }
        let last = i + 1 == FILES;
        let next = name(i + 1);
        let open = |app: &CtrlGitApp| {
            let editor = app
                .inspector_state
                .conflict_editor
                .as_ref()
                .map(|e| e.path.as_str());
            if last {
                editor.is_none()
            } else {
                editor == Some(next.as_str())
            }
        };
        let (frames, opened, total) = until(&mut d, started, &open, &settled);
        stalls.push(longest.max(frames));
        opens.push(opened);
        totals.push(total);
        let ran = git_commands_since(&repo, before);
        processes.push(ran.len());
        if i == 0 {
            eprintln!("git processes of the first click: {ran:#?}");
        }
    }
    let bin = ctrlgit_core::trash::bin_name();
    assert!(
        status_text(&d.app).contains(&format!("as it was is in the {bin}")),
        "{}",
        status_text(&d.app)
    );
    report(
        "Use incoming version, longest frame (the window stopped)",
        stalls,
    );
    report(
        "Use incoming version, until the next conflict is open",
        opens,
    );
    report(
        "Use incoming version, until the refresh after it is read",
        totals,
    );
    eprintln!("git processes per click: {processes:?}");

    // Restart one file edited again by hand: it goes to the bin, its markers come back.
    let (mut stalls, mut opens, mut totals, mut processes) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let root = d.app.repo_root.clone();
    for i in 0..FILES {
        fs::write(repo.join(name(i)), format!("\0edited again {i}\n")).expect("edit");
        // Closed first: the restart opens the first file in conflict, which is `blob0` from
        // the second round on, so "open" is the merge tool opened again.
        d.app.inspector_state.conflict_editor = None;
        d.app.inspector_state.selected_file = None;
        d.step(Vec::new());
        let before = last_git_command_id();
        let started = std::time::Instant::now();
        d.app.restart_conflicts(&root, Some(vec![name(i)]));
        let call = started.elapsed();
        let path = name(i);
        let open = |app: &CtrlGitApp| app.inspector_state.conflict_editor.is_some();
        let done = |app: &CtrlGitApp| {
            settled(app)
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.iter().any(|c| c.path == path))
        };
        let (frames, opened, total) = until(&mut d, started, &open, &done);
        stalls.push(call.max(frames));
        opens.push(opened);
        totals.push(total);
        let ran = git_commands_since(&repo, before);
        processes.push(ran.len());
        if i == 0 {
            eprintln!("git processes of the first restart: {ran:#?}");
        }
    }
    report(
        "Restart one file, longest frame (the window stopped)",
        stalls,
    );
    report("Restart one file, until its conflict is open", opens);
    report(
        "Restart one file, until the refresh after it is read",
        totals,
    );
    eprintln!("git processes per restart: {processes:?}");
}

/// What dragging a slider of Settings costs the window (`settings.save`, RS4): *Scroll Speed*
/// dragged over 60 frames, with a `config.json` of 15 recent repositories read at the start.
/// Prints how many times the settings were saved, the longest and the median frame of the drag
/// and of the frame that lets it go, and the whole drag:
/// `cargo test --release -p ctrlgit-ui --lib bench_settings_slider_drag -- --ignored --nocapture`.
#[test]
#[ignore = "benchmark"]
fn bench_settings_slider_drag() {
    isolate_bench_config();
    let config_dir =
        std::env::temp_dir().join(format!("ctrlgit_bench_slider_{}", std::process::id()));
    let _ = fs::remove_dir_all(&config_dir);
    fs::create_dir_all(&config_dir).unwrap();
    // SAFETY: before the app and its threads start; the benchmarks run one at a time.
    unsafe { std::env::set_var(ctrlgit_core::config::CONFIG_DIR_ENV, &config_dir) };
    let saved = CtrlGitConfig {
        recent_repos: (0..15)
            .map(|i| format!("/work/repository-{i:02}"))
            .collect(),
        trusted_repositories: (0..15)
            .map(|i| format!("/work/repository-{i:02}"))
            .collect(),
        ..bench_config()
    };
    fs::write(
        config_dir.join("config.json"),
        ctrlgit_core::config::export_config_to_string(&saved).unwrap(),
    )
    .unwrap();
    let config = ctrlgit_core::config::load_config();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let app = CtrlGitApp::started(&ctx, None, config);
    let mut d = Driver::around(ctx, app);
    d.app.active_tab = AppTab::Settings;
    d.app.settings_state.search_query = "trackpad".into();
    d.settle();
    d.settle();
    let slider = d
        .widgets
        .iter()
        .find(|w| w.label == "Scroll Speed" && w.role == Role::Slider)
        .map(|w| w.rect)
        .expect("the Scroll Speed slider");
    let from = pos2(slider.left() + 2.0, slider.center().y);
    let to = pos2(slider.right() - 2.0, slider.center().y);
    let saves = ctrlgit_core::config::saves_so_far();
    d.step(vec![Event::PointerMoved(from)]);
    let mut times = Vec::new();
    let started = std::time::Instant::now();
    let mut timed = |d: &mut Driver, events: Vec<Event>| {
        let frame = std::time::Instant::now();
        d.step(events);
        times.push(frame.elapsed());
    };
    timed(
        &mut d,
        vec![Event::PointerButton {
            pos: from,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
    );
    for i in 1..=60 {
        timed(
            &mut d,
            vec![Event::PointerMoved(from + (to - from) * (i as f32 / 60.0))],
        );
    }
    timed(
        &mut d,
        vec![Event::PointerButton {
            pos: to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let whole = started.elapsed();
    let release = *times.last().unwrap();
    let mut drag: Vec<Duration> = times[..times.len() - 1].to_vec();
    drag.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    eprintln!(
        "slider dragged over 60 frames: {} saves; drag frames median {:.2} ms, max {:.2} ms; \
         the release frame {:.2} ms; the whole drag {:.1} ms (scroll speed {})",
        ctrlgit_core::config::saves_so_far() - saves,
        ms(drag[drag.len() / 2]),
        ms(*drag.last().unwrap()),
        ms(release),
        ms(whole),
        d.app.config.scroll_speed,
    );
    let _ = fs::remove_dir_all(&config_dir);
}

/// What showing a file and its blame costs the window (0.34 plan, phase 6c; M3): a file of the
/// working tree opened (short, of 100 000 lines, of 45 MB, missing from the disk and so read from
/// `HEAD`), the blame of the 100 000 lines drawn and scrolled, and the Git LFS attributes of a
/// file in a repository of 100 000 files. For each opening, the longest frame until the text
/// shows (how long the window stops), the time until it shows, and what the window's thread asked:
/// git processes and counted reads of the disk (`git::exec::take_window_thread_work`). The
/// repository is made in the folder `CTRLGIT_BENCH_REPO` names (emptied first):
/// `CTRLGIT_BENCH_REPO=/scratch/views cargo test --release -p ctrlgit-ui --features heap-count --lib bench_file_views -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_file_views() {
    use ctrlgit_core::git::exec::take_window_thread_work;
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let _ = fs::remove_dir_all(&repo);
    fs::create_dir_all(&repo).expect("create the repository's folder");
    let repo = canonical_path(&repo).expect("canonicalize the repository");
    const LINES: usize = 100_000;
    const ROUNDS: usize = 7;
    let init = |dir: &Path| {
        git(dir, &["init", "-q", "-b", "main"]);
        git(dir, &["config", "user.name", "Bench"]);
        git(dir, &["config", "user.email", "bench@example.com"]);
        git(dir, &["config", "core.autocrlf", "false"]);
    };
    init(&repo);
    // Ten commits, each of a tenth of the long file's lines, spread over it.
    for commit in 0..10 {
        let lines: String = (0..LINES)
            .map(|n| {
                let written = if n % 10 <= commit { n % 10 } else { 0 };
                format!("    let value_{n} = compute({n}, \"{written}\"); // a line of code\n")
            })
            .collect();
        fs::write(repo.join("long.rs.txt"), lines).expect("write the long file");
        fs::write(repo.join("short.txt"), format!("a short file\n{commit}\n")).unwrap();
        fs::write(repo.join("gone.txt"), "line\n".repeat(2_000)).unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", &format!("commit {commit}")]);
    }
    fs::remove_file(repo.join("gone.txt")).expect("a file missing from the disk");
    fs::write(repo.join(".git/info/exclude"), "big.log\n").expect("exclude the large file");
    fs::write(
        repo.join("big.log"),
        "a line of a log, sixty-four bytes long with its line ending....\n".repeat(45 << 14),
    )
    .expect("write the 45 MB file");

    let ctx = egui::Context::default();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        scroll_bars: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        shapes: None,
        tessellate: true,
        clock: 0.0,
        copied: None,
        close_asked: false,
        cursor: egui::CursorIcon::Default,
    };
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    d.settle();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let median = |times: &mut Vec<Duration>| {
        times.sort();
        (ms(times[times.len() / 2]), ms(*times.last().unwrap()))
    };

    for path in ["short.txt", "long.rs.txt", "big.log", "gone.txt"] {
        let (mut stops, mut shown) = (Vec::new(), Vec::new());
        let (mut git, mut reads) = (0, 0);
        for _ in 0..ROUNDS {
            take_window_thread_work();
            let started = std::time::Instant::now();
            d.app.open_editor_file(path.to_string());
            d.step(Vec::new());
            let mut longest = started.elapsed();
            while d
                .app
                .editor_file_content
                .as_deref()
                .is_none_or(str::is_empty)
            {
                assert!(
                    started.elapsed() < Duration::from_secs(60),
                    "{path}: not read"
                );
                std::thread::sleep(Duration::from_millis(1));
                let frame = std::time::Instant::now();
                d.step(Vec::new());
                longest = longest.max(frame.elapsed());
            }
            // The frame that lays the text out.
            let frame = std::time::Instant::now();
            d.step(Vec::new());
            longest = longest.max(frame.elapsed());
            stops.push(longest);
            shown.push(started.elapsed());
            let work = take_window_thread_work();
            git = git.max(work.git.len());
            reads = reads.max(work.disk_reads.len());
            d.app.close_file_view();
            d.step(Vec::new());
            d.step(Vec::new());
        }
        let (stop, shown) = (median(&mut stops), median(&mut shown));
        eprintln!(
            "open {path}: the window stops {:.1} ms (max {:.1}), shown in {:.1} ms (max {:.1}); on \
             its thread at most {git} git processes, {reads} reads",
            stop.0, stop.1, shown.0, shown.1
        );
    }

    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let before = live_mb();
    d.app.open_editor_file("long.rs.txt".into());
    d.app.editor_blame_active = true;
    let started = std::time::Instant::now();
    d.app.open_editor_file("long.rs.txt".into());
    d.run_until("the blame", |app| app.editor_blame.result.is_some());
    let read = started.elapsed();
    let mut first: Vec<_> = (0..3).map(|_| time(&mut d, Vec::new())).collect();
    let first = median(&mut first);
    eprintln!(
        "blame of {LINES} lines: read in {:.0} ms, the first frames at most {:.1} ms, heap {:.1} MB",
        ms(read),
        first.1,
        live_mb() - before
    );
    let over_text = pos2(900.0, 500.0);
    let mut idle: Vec<_> = (0..30)
        .map(|_| time(&mut d, vec![Event::PointerMoved(over_text)]))
        .collect();
    let idle = median(&mut idle);
    let mut scroll: Vec<_> = (0..60)
        .map(|_| {
            time(
                &mut d,
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -3000.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }],
            )
        })
        .collect();
    let scroll = median(&mut scroll);
    eprintln!(
        "blame of {LINES} lines: an idle frame {:.2} ms (max {:.2}), a scrolling one {:.2} ms (max {:.2})",
        idle.0, idle.1, scroll.0, scroll.1
    );
    let mut close = vec![{
        let started = std::time::Instant::now();
        d.app.close_file_view();
        d.step(Vec::new());
        started.elapsed()
    }];
    eprintln!("the blame closed: {:.1} ms", median(&mut close).0);

    // The Git LFS menu: an index of 100 000 files, none of them on the disk.
    let lfs = repo.join(".git").join("bench-lfs");
    fs::create_dir_all(lfs.join("assets")).unwrap();
    init(&lfs);
    fs::write(lfs.join(".gitattributes"), "*.psd filter=lfs\n").unwrap();
    fs::write(lfs.join("assets/.gitattributes"), "*.bin filter=lfs\n").unwrap();
    fs::write(lfs.join("a.txt"), "a\n").unwrap();
    let blob = git_stdout(&lfs, &["hash-object", "-w", "a.txt"]);
    let entries: String = (0..LINES)
        .map(|n| format!("100644 {}\tassets/d{}/f{n}.bin\n", blob.trim(), n % 100))
        .collect();
    fs::write(lfs.join("entries"), entries).unwrap();
    let fed = Command::new("git")
        .args(["update-index", "--index-info"])
        .current_dir(&lfs)
        .stdin(fs::File::open(lfs.join("entries")).unwrap())
        .status()
        .expect("fill the index");
    assert!(fed.success());
    let root = lfs.to_string_lossy().into_owned();
    let (mut asks, mut known) = (Vec::new(), Vec::new());
    take_window_thread_work();
    for n in 0..ROUNDS {
        let started = std::time::Instant::now();
        let targets = [format!("assets/d0/f{}.bin", n * 100)];
        let mut stopped = std::time::Duration::ZERO;
        // A frame's two questions, asked again until they are answered, as frames do.
        loop {
            let asked = std::time::Instant::now();
            let state = crate::inspector::lfs_reads::local_state(&d.ctx, &root);
            let tracked = crate::inspector::lfs_reads::tracked(&d.ctx, &root, &targets);
            stopped = stopped.max(asked.elapsed());
            if state.is_some() && tracked.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        asks.push(stopped);
        known.push(started.elapsed());
    }
    let work = take_window_thread_work();
    let first = ms(asks.remove(0));
    let first_known = ms(known.remove(0));
    let (later, later_known) = (median(&mut asks), median(&mut known));
    eprintln!(
        "the Git LFS menu of a file, 100 000 files: the window stops {first:.1} ms the first time, \
         {:.1} ms (max {:.1}) the next; its entries are known in {first_known:.1} ms, then \
         {:.1} ms; on its thread {} git processes, {} reads",
        later.0,
        later.1,
        later_known.0,
        work.git.len(),
        work.disk_reads.len()
    );
}

/// The budgets of the quality page (QA15, QA16, QA18, QA19), the one benchmark that fails over
/// them: on the repository of 100 000 files (`scripts/bench_repos.py files <dir>`) and a
/// reference machine,
/// `CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-ui --lib bench_budgets -- --ignored --nocapture`.
/// QA17 (the status against git's) is `bench_status`'s. It writes 2 000 untracked files for the
/// list of changes, stages and unstages a changed file and discards a file of its own: the
/// repository is left as it was.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_budgets() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    if cfg!(debug_assertions) {
        panic!("the budgets are of a release build: --release");
    }
    isolate_bench_config();
    let repo = canonical_path(Path::new(&repo)).expect("the repository");
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let mut over: Vec<String> = Vec::new();
    let mut budget = |row: &str, what: &str, measured: f64, most: f64| {
        eprintln!("{row} {what}: {measured:.2} ms, budget {most} ms");
        if measured > most {
            over.push(format!("{row} {what}: {measured:.2} ms, over {most} ms"));
        }
    };
    // The frames of a list: the median and the longest.
    let of = |mut frames: Vec<Duration>| {
        frames.sort();
        (ms(frames[frames.len() / 2]), ms(*frames.last().unwrap()))
    };

    // The file this benchmark discards, tracked and changed by it alone.
    let mine = git_stdout(&repo, &["ls-files"])
        .lines()
        .last()
        .expect("a tracked file")
        .to_string();
    const MINE: &str = "changed by the benchmark\n";
    // Left changed by a run stopped halfway; a change of anyone else stays.
    assert!(
        git_stdout(&repo, &["diff", "--name-only", "--", &mine]).is_empty()
            || fs::read_to_string(repo.join(&mine)).is_ok_and(|text| text == MINE),
        "{mine} has changes this benchmark would discard"
    );
    git(&repo, &["checkout", "-q", "--", &mine]);
    let changed = git_stdout(&repo, &["diff", "--name-only"])
        .lines()
        .next()
        .expect("a changed file")
        .to_string();
    fs::write(repo.join(&mine), MINE).expect("change a file");
    let many = repo.join("bench-budgets-untracked");
    let _ = fs::remove_dir_all(&many);
    fs::create_dir_all(&many).expect("a folder of changes");
    for n in 0..2_000 {
        fs::write(many.join(format!("{n:04}.txt")), "x\n").expect("an untracked file");
    }

    let ctx = egui::Context::default();
    let started = std::time::Instant::now();
    let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
    let mut d = Driver::around(ctx, app);
    d.viewport = vec2(1600.0, 1000.0);
    d.tessellate = true;
    d.run_until("the graph", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty())
    });
    budget(
        "QA16",
        "opening until the graph is drawn",
        ms(started.elapsed()),
        3_000.0,
    );
    let idle = |app: &CtrlGitApp| !app.is_refreshing && app.local_jobs_pending == 0;
    d.run_until("the opening's reads", idle);
    open_working_changes(&mut d.app);
    d.settle();

    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };
    for (what, at) in [
        ("the graph", pos2(700.0, 500.0)),
        ("the sidebar", pos2(120.0, 500.0)),
        ("the changes", pos2(1_450.0, 600.0)),
    ] {
        let still: Vec<_> = (0..60)
            .map(|_| time(&mut d, vec![Event::PointerMoved(at)]))
            .collect();
        budget(
            "QA15",
            &format!("a frame with the pointer on {what}"),
            of(still).0,
            4.0,
        );
        let scrolled: Vec<_> = (0..200)
            .map(|i| time(&mut d, wheel(if i < 150 { -300.0 } else { 300.0 })))
            .collect();
        budget(
            "QA18",
            &format!("the longest frame scrolling {what}"),
            of(scrolled).1,
            50.0,
        );
    }

    // Each action: the longest frame from the click until its result shows, and how long that
    // takes. The second number is the job's and git's own: printed beside.
    let act = |d: &mut Driver,
               start: &mut dyn FnMut(&mut CtrlGitApp),
               done: &dyn Fn(&CtrlGitApp) -> bool| {
        let started = std::time::Instant::now();
        // What the click itself does is a part of the frame it is made in.
        start(&mut d.app);
        let mut longest = started.elapsed();
        loop {
            let frame = std::time::Instant::now();
            d.step(Vec::new());
            longest = longest.max(frame.elapsed());
            if done(&d.app) {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "the action never ended"
            );
            std::thread::sleep(Duration::from_micros(200));
        }
        (ms(longest), ms(started.elapsed()))
    };
    let listed = |path: String, staged: bool| {
        move |app: &CtrlGitApp| {
            app.repo_state.as_ref().is_some_and(|r| {
                let list = if staged {
                    &r.working.staged
                } else {
                    &r.working.unstaged
                };
                list.iter().any(|f| f.path == path)
            })
        }
    };
    let file = FileChange {
        status: "M".into(),
        path: mine.clone(),
        old_path: None,
    };
    let (stop, shown) = act(
        &mut d,
        &mut |app| {
            app.inspector_state.selected_file = Some(file.clone());
            app.inspector_state.is_working_tree = true;
            app.inspector_state.is_staged = false;
            app.request_file_diff(DiffSource::Unstaged, &file, true);
        },
        &|app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains("changed by the benchmark"))
        },
    );
    budget("QA19", "a diff, the window's longest stop", stop, 100.0);
    budget("QA19", "a diff, until it shows", shown, 100.0);
    d.settle();
    for staged in [true, false] {
        let what = if staged { "a stage" } else { "an unstage" };
        let (stop, shown) = act(
            &mut d,
            &mut |app| {
                let paths = vec![changed.clone()];
                if staged {
                    app.stage_paths(paths)
                } else {
                    app.unstage_paths(paths)
                }
            },
            &listed(changed.clone(), staged),
        );
        budget(
            "QA19",
            &format!("{what}, the window's longest stop"),
            stop,
            100.0,
        );
        eprintln!("     {what} shows in {shown:.1} ms");
        d.run_until("the refresh after it", idle);
        d.settle();
    }
    // Without its question, whose answer is the user's time, and without filling the bin.
    d.app.config.confirm_discard_files = false;
    d.app.config.discard_to_trash = false;
    let path = mine.clone();
    let still_changed = listed(mine.clone(), false);
    let (stop, shown) = act(
        &mut d,
        &mut |app| app.request_destructive(DestructiveAction::DiscardFiles(vec![path.clone()])),
        &|app| !still_changed(app),
    );
    budget("QA19", "a discard, the window's longest stop", stop, 100.0);
    eprintln!("     a discard shows in {shown:.1} ms");
    d.run_until("the refresh after it", idle);
    let _ = fs::remove_dir_all(&many);
    assert!(over.is_empty(), "over budget:\n{}", over.join("\n"));
}

/// QA66: a repository with hundreds of submodules (`scripts/bench_repos.py submodules <dir>`):
/// from the start of the app, through the look at what the repository and its submodules run, to
/// the graph on screen, with the git processes started. It fails over the 3 s of QA66:
/// `CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-ui --lib bench_open_submodules -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_open_submodules() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = canonical_path(Path::new(&repo)).expect("the repository");
    let mut times = Vec::new();
    for _ in 0..3 {
        let before = last_git_command_id();
        let ctx = egui::Context::default();
        let started = std::time::Instant::now();
        let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
        let mut d = Driver::around(ctx, app);
        d.viewport = vec2(1600.0, 1000.0);
        d.tessellate = true;
        d.run_until("the graph", |app| {
            app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty())
        });
        let took = started.elapsed();
        let submodules = d.app.repo_state.as_ref().map_or(0, |r| r.submodules.len());
        eprintln!(
            "opening until the graph is drawn, {submodules} submodules: {took:.2?}, {} git processes",
            last_git_command_id() - before
        );
        times.push(took);
    }
    times.sort();
    assert!(
        times[1] <= Duration::from_secs(3),
        "QA66: {:.2?}, over 3 s",
        times[1]
    );
}

/// What an action costs with the whole history loaded, or with the first page alone
/// (`CTRLGIT_BENCH_FIRST_PAGE=1`): the refresh after a stage, after a commit, and the first change of
/// a clean working tree, with the worst frame meanwhile. It commits: on a copy.
/// `CTRLGIT_BENCH_REPO=/copy cargo test --release -p ctrlgit-ui --features heap-count --lib bench_refresh_deep -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO, commits to it"]
fn bench_refresh_deep() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let git = |args: &[&str]| {
        let mut git = std::process::Command::new("git");
        git.arg("-C").arg(&repo);
        for setting in [
            "user.name=t",
            "user.email=t@example.invalid",
            "core.hooksPath=none",
            "gc.auto=0",
            "maintenance.auto=false",
        ] {
            git.args(["-c", setting]);
        }
        let out = git.args(args).output().expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    let first_page = std::env::var_os("CTRLGIT_BENCH_FIRST_PAGE").is_some();
    let file = repo.join("bench-refresh.txt");
    std::fs::write(&file, "0\n").expect("write");
    git(&["add", "bench-refresh.txt"]);
    git(&["commit", "-qm", "the file of the benchmark"]);
    std::fs::write(&file, "1\n").expect("write");
    let mut d = Driver::open_with_config(&repo, bench_config());
    let measure = |d: &mut Driver, what: &str, start: &dyn Fn(&mut Driver)| {
        reset_peak_mb();
        let (started, mut worst) = (std::time::Instant::now(), Duration::ZERO);
        // The files changed are listed before the row of the changes is in the graph.
        let changes_of = |d: &Driver| d.app.repo_state.as_ref().map(|repo| repo.changes);
        let (changes, mut listed) = (changes_of(d), None);
        start(d);
        let mut still = 0;
        while still < 2 {
            assert!(started.elapsed().as_secs() < 1800, "{what} never ended");
            let frame = std::time::Instant::now();
            d.step(Vec::new());
            worst = worst.max(frame.elapsed());
            if listed.is_none() && changes_of(d) != changes {
                listed = Some(started.elapsed());
            }
            let app = &d.app;
            let done = app.graph_state.lines_under_way.is_none()
                && app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty())
                && !app.is_refreshing
                && !app.pending_full_refresh
                && app.more_commits_epoch.is_none();
            if done {
                still += 1;
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        eprintln!(
            "{what}: {:.3} s, files {:.3} s, worst frame {:.1} ms, {:.0} MB live, peak {:.0} MB",
            started.elapsed().as_secs_f64(),
            listed.unwrap_or_default().as_secs_f64(),
            worst.as_secs_f64() * 1000.0,
            live_mb(),
            peak_mb()
        );
    };
    measure(&mut d, "the history", &|_| {});
    d.settle();
    let more = |d: &Driver| d.app.repo_state.as_ref().is_some_and(|repo| repo.has_more);
    while !first_page && more(&d) {
        measure(&mut d, "everything loaded", &|d| {
            d.app.load_more_commits(3_000_000)
        });
    }
    let rows = d.app.repo_state.as_ref().expect("read").rows.len();
    eprintln!("{rows} rows");
    for round in 0..3 {
        std::fs::write(&file, format!("{round} staged\n")).expect("write");
        git(&["add", "bench-refresh.txt"]);
        measure(&mut d, "after a stage", &|d| d.app.refresh_state());
        git(&["commit", "-qm", "a commit of the benchmark"]);
        measure(&mut d, "after a commit", &|d| d.app.refresh_state());
        let changes = d.app.repo_state.as_ref().expect("read").changes;
        assert_eq!(changes, 0, "a clean tree but for the benchmark's own file");
        std::fs::write(&file, format!("{round} edited\n")).expect("write");
        measure(&mut d, "the first change of a clean tree", &|d| {
            d.app.refresh_incremental()
        });
    }
    // Many commits selected at the end of the graph, and one more on top.
    let last: std::collections::HashSet<String> = {
        let rows = &d.app.repo_state.as_ref().expect("read").rows;
        let last = rows.len().saturating_sub(1_000);
        rows[last..].iter().map(|row| row.hash.clone()).collect()
    };
    d.app.selected_hashes = last;
    git(&["add", "bench-refresh.txt"]);
    git(&["commit", "-qm", "with many commits selected"]);
    measure(&mut d, "after a commit, 1 000 commits selected", &|d| {
        d.app.refresh_state()
    });
}
