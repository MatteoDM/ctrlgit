//! What a search of the whole history costs (the funnel of the graph's search box), and what
//! *Find* costs over the rows loaded. Built for the Linux kernel, works on any repository:
//!
//! `CTRLGIT_BENCH_REPO=<dir> [CTRLGIT_BENCH_QUERIES='usb|author:torvalds merge'] [CTRLGIT_BENCH_MAX_ROWS=<n>] cargo test --release -p ctrlgit-core --test bench_commit_search -- --ignored --nocapture`
//!
//! `CTRLGIT_BENCH_COMMITS=1` measures what a commit costs with the search on, and one amended: it
//! moves a branch `ctrlgit-bench` of the repository, which it deletes at the end: give it a clone.
//!
//! `CTRLGIT_BENCH_GIT=1` measures the search git reads too (a shallow clone, reads in process off).
//!
//! Like the other benchmarks it reads with no user or system git configuration. On Linux it says
//! the memory the process holds.

mod common;

use ctrlgit_core::history_search::{Hits, SearchAnswer, catch_up, search};
use ctrlgit_core::repo::{GraphView, assemble_repo_state};
use ctrlgit_core::{CommitSearchQuery, CtrlGitConfig, clear_git_command_log, get_git_command_log};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The memory held now but for the files mapped (the packs), in MB; 0 where the system does not say.
fn held_mb() -> usize {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("RssAnon:"))
        .and_then(|value| value.split_whitespace().next()?.parse::<usize>().ok())
        .unwrap_or(0)
        / 1024
}

/// How long a new commit takes to be looked at, and one that takes its place.
fn a_commit_and_another(
    root: &str,
    query: &CommitSearchQuery,
    (answer, found): (&SearchAnswer, &Hits),
) -> [Duration; 2] {
    let git = |args: &[&str]| {
        let out = common::git().args(args).current_dir(root).output();
        let out = out.expect("run git");
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let who = ["-c", "user.name=B", "-c", "user.email=b@example.invalid"];
    let view = || {
        let config = CtrlGitConfig::default();
        GraphView::of(&assemble_repo_state(root, 1000, None, None, &config).expect("read"))
    };
    let never = AtomicBool::new(false);
    let mut known = (answer.clone(), found.clone());
    let took = ["usb fix one", "usb fix two"].map(|message| {
        let make = ["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", message];
        let commit = git(&[&who[..], &make[..]].concat());
        git(&["update-ref", "refs/heads/ctrlgit-bench", &commit]);
        let view = view();
        let start = Instant::now();
        let caught = catch_up(root, query, (&known.0, &known.1), &view, 500, &never)
            .expect("catch up")
            .expect("not the whole history again");
        let took = start.elapsed();
        known = (caught.answer, caught.hits);
        took
    });
    git(&["update-ref", "-d", "refs/heads/ctrlgit-bench"]);
    took
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_commit_search() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository");
    };
    let root = repo.to_string_lossy().to_string();
    let queries = std::env::var("CTRLGIT_BENCH_QUERIES").unwrap_or_else(|_| {
        "usb|zzzqq|usb fix|author:torvalds usb|regex:^usb.*hub|a1b2c3d4".to_string()
    });
    let config = CtrlGitConfig::default();
    let start = Instant::now();
    let _ = assemble_repo_state(&root, 1000, None, None, &config).expect("read");
    eprintln!("the graph's first 1000 rows: {:.0?}", start.elapsed());
    let state = assemble_repo_state(&root, 1000, None, None, &config).expect("read");
    let view = GraphView::of(&state);
    let in_process: &[bool] = match std::env::var_os("CTRLGIT_BENCH_GIT") {
        Some(_) => &[true, false],
        None => &[true],
    };
    for &on in in_process {
        ctrlgit_core::git::inproc::set_enabled(on);
        for query in queries.split('|') {
            clear_git_command_log();
            let parsed = CommitSearchQuery::parse(query);
            let never = AtomicBool::new(false);
            let (mut first, mut found) = (None, Hits::default());
            let start = Instant::now();
            let answer = search(&root, &parsed, &view, 500, &never, &mut |news| {
                if !news.hits.is_empty() {
                    first.get_or_insert_with(|| start.elapsed());
                }
                found.append(&news.hits);
            })
            .expect("search");
            let whole = start.elapsed();
            let git = get_git_command_log().len();
            // What a commit costs with the search on: the history as it is, looked at again.
            let start = Instant::now();
            catch_up(&root, &parsed, (&answer, &found), &view, 500, &never)
                .expect("catch up")
                .expect("the same graph");
            let caught = start.elapsed();
            if std::env::var_os("CTRLGIT_BENCH_COMMITS").is_some() {
                let [new, amended] = a_commit_and_another(&root, &parsed, (&answer, &found));
                eprintln!(
                    "funnel {query:?}: a new commit {new:.1?}, one in its place {amended:.1?}"
                );
            }
            // Stopped at a few moments: how long until the search ends.
            let mut slowest = Duration::ZERO;
            for part in 1..=8 {
                let stop = AtomicBool::new(false);
                std::thread::scope(|scope| {
                    let ended =
                        scope.spawn(|| search(&root, &parsed, &view, 500, &stop, &mut |_| {}));
                    std::thread::sleep(whole * part / 10);
                    let asked = Instant::now();
                    stop.store(true, Ordering::Relaxed);
                    let _ = ended.join().expect("the search");
                    slowest = slowest.max(asked.elapsed());
                });
            }
            eprintln!(
                "funnel {query:?}, in process {on}: {:.2} s, {} found of {}, the first after {:.0?}, \
                 {git} git commands, {} MB held; caught up in {caught:.1?}; stopped in {slowest:.1?} \
                 at most",
                whole.as_secs_f64(),
                found.len(),
                answer.walked,
                first.unwrap_or_default(),
                held_mb(),
            );
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    let max: usize = std::env::var("CTRLGIT_BENCH_MAX_ROWS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300_000);
    let state = assemble_repo_state(&root, max, None, None, &config).expect("read");
    for query in queries.split('|') {
        let mut best = f64::MAX;
        let mut found = 0;
        for _ in 0..3 {
            let start = Instant::now();
            let parsed = CommitSearchQuery::parse(query);
            found = parsed.rows_found(&state.rows, &state.mailmap).len();
            best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "Find {query:?} in {} rows: {best:.1} ms, {found} found",
            state.rows.len()
        );
    }
}
