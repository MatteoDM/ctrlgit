//! What watching a repository costs (`watcher::start_watcher`): how long the watch takes to start
//! with thousands of loose refs, and how many refreshes, with the git processes they start, the
//! same bursts of changes cause. Each refresh is the one the window makes when the watcher speaks
//! (`refresh_repo_state` with the last cursor). It builds its own repository, with
//! `CTRLGIT_BENCH_REF_FOLDERS` folders of ten branches each (500 by default):
//!
//! `cargo test --release -p ctrlgit-core --test bench_watcher -- --ignored --nocapture`

mod common;

use crossbeam_channel::Receiver;
use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::git::exec::{clear_git_command_log, get_git_command_log_summary};
use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
use ctrlgit_core::watcher::start_watcher;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const RUNS: usize = 15;
/// More than the watcher's debounce and its least time between two answers.
const QUIET: Duration = Duration::from_millis(2500);

fn git(dir: &Path, args: &[&str]) -> bool {
    git_reading(dir, args, "")
}

/// Runs git with `input`; says a failure instead of stopping, since the watcher must not cause one.
fn git_reading(dir: &Path, args: &[&str], input: &str) -> bool {
    let mut child = common::git()
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let output = child.wait_with_output().unwrap();
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        eprintln!("FAILED git {args:?}: {}", said.trim());
    }
    output.status.success()
}

fn update_refs(dir: &Path, verb: &str, count: usize, to: &str) -> bool {
    let lines: String = (0..count)
        .map(|n| format!("{verb} refs/remotes/origin/burst/{}/b{n}{to}\n", n % 50))
        .collect();
    git_reading(dir, &["update-ref", "--stdin"], &lines)
}

/// The repository, removed also when the benchmark stops halfway.
struct Repo(std::path::PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Says the burst is over, also when it panics: the refreshes would wait for it forever.
struct Over<'a>(&'a AtomicBool);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Default, Debug)]
struct Caused {
    refreshes: usize,
    whole: usize,
    git_processes: usize,
}

/// Refreshes whenever the watcher speaks, until `done` and nothing more is said.
fn refresh_when_told(
    root: &str,
    said: &Receiver<String>,
    cursor: &mut RefreshCursor,
    done: &AtomicBool,
) -> Caused {
    let config = CtrlGitConfig::default();
    let mut caused = Caused::default();
    loop {
        let over = done.load(Ordering::Relaxed);
        if said.recv_timeout(QUIET).is_err() {
            if over {
                return caused;
            }
            continue;
        }
        clear_git_command_log();
        let (outcome, next) =
            refresh_repo_state(root, 300, None, None, &config, Some(cursor)).expect("refresh");
        *cursor = next;
        caused.refreshes += 1;
        caused.whole += usize::from(matches!(outcome, RefreshOutcome::Full(_)));
        caused.git_processes += get_git_command_log_summary().0;
    }
}

#[test]
#[ignore = "a benchmark: builds a repository with thousands of loose refs"]
fn bench_watcher() {
    let folders: usize = std::env::var("CTRLGIT_BENCH_REF_FOLDERS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(500);
    let made =
        Repo(std::env::temp_dir().join(format!("ctrlgit_bench_watcher_{}", std::process::id())));
    let repo = made.0.clone();
    std::fs::create_dir_all(&repo).unwrap();
    assert!(git(&repo, &["init", "-q", "-b", "main"]));
    for (key, value) in [
        ("user.name", "Bench"),
        ("user.email", "bench@example.invalid"),
        ("maintenance.auto", "false"),
    ] {
        assert!(git(&repo, &["config", key, value]));
    }
    assert!(git(
        &repo,
        &["commit", "-q", "--allow-empty", "-m", "first"]
    ));
    let id = std::fs::read_to_string(repo.join(".git/refs/heads/main")).unwrap();
    for folder in 0..folders {
        let dir = repo.join(format!(".git/refs/heads/team{folder}"));
        std::fs::create_dir_all(&dir).unwrap();
        for branch in 0..10 {
            std::fs::write(dir.join(format!("b{branch}")), &id).unwrap();
        }
    }
    let to = format!(" {}", id.trim());
    let root = repo.to_string_lossy().to_string();

    let mut starts: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            let handle = start_watcher(&root, crossbeam_channel::unbounded().0).unwrap();
            let elapsed = started.elapsed();
            drop(handle);
            elapsed
        })
        .collect();
    starts.sort();
    eprintln!(
        "start with {} loose refs in {folders} folders: {:.2?} median, {:.2?} to {:.2?}",
        folders * 10,
        starts[RUNS / 2],
        starts[0],
        starts[RUNS - 1]
    );

    let mut failures = 0;
    // What git itself takes, with nobody watching and watched, in turn.
    let mut takes = |watched: bool| {
        let handle =
            watched.then(|| start_watcher(&root, crossbeam_channel::unbounded().0).unwrap());
        let started = Instant::now();
        failures += usize::from(!update_refs(&repo, "create", 1000, &to));
        failures += usize::from(!update_refs(&repo, "delete", 1000, ""));
        let elapsed = started.elapsed();
        drop(handle);
        elapsed
    };
    let mut pairs: Vec<[Duration; 2]> = (0..5).map(|_| [takes(false), takes(true)]).collect();
    let mut median = |side: usize| {
        pairs.sort_by_key(|pair| pair[side]);
        pairs[pairs.len() / 2][side]
    };
    eprintln!(
        "git writing and deleting 1000 refs: {:.1?} not watched, {:.1?} watched",
        median(0),
        median(1)
    );

    type Burst<'a> = (&'a str, Box<dyn Fn() -> usize + Sync + 'a>);
    let bursts: [Burst; 4] = [
        (
            "a fetch of 2000 new refs",
            Box::new(|| usize::from(!update_refs(&repo, "create", 2000, &to))),
        ),
        (
            "their pruning",
            Box::new(|| usize::from(!update_refs(&repo, "delete", 2000, ""))),
        ),
        (
            "20 commits, each with a branch in a new folder",
            Box::new(|| {
                (0..20)
                    .map(|n| {
                        let branch = format!("new{n}/fix");
                        usize::from(!git(
                            &repo,
                            &["commit", "-q", "--allow-empty", "-m", "next"],
                        )) + usize::from(!git(&repo, &["branch", &branch]))
                    })
                    .sum()
            }),
        ),
        (
            "every ref packed, their folders removed",
            Box::new(|| usize::from(!git(&repo, &["pack-refs", "--all"]))),
        ),
    ];
    let config = CtrlGitConfig::default();
    let (tx, said) = crossbeam_channel::unbounded();
    let handle = start_watcher(&root, tx).unwrap();
    let (_, mut cursor) = refresh_repo_state(&root, 300, None, None, &config, None).unwrap();
    for (name, burst) in &bursts {
        let done = AtomicBool::new(false);
        let mut took = Duration::ZERO;
        let caused = std::thread::scope(|scope| {
            let refreshes = scope.spawn(|| refresh_when_told(&root, &said, &mut cursor, &done));
            let over = Over(&done);
            let started = Instant::now();
            failures += burst();
            took = started.elapsed();
            drop(over);
            refreshes.join().unwrap()
        });
        eprintln!("{name} ({took:.1?}): {caused:?}");
    }
    drop(handle);
    eprintln!("git commands failed: {failures}");
    assert_eq!(failures, 0, "git failed while its folder was watched");
}
