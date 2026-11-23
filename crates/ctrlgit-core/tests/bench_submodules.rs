//! What reading the submodules' own working trees adds to the idle refresh tick
//! (`ctrlgit.submodules.showStatusBadges`, read every `ctrlgit.submodules.statusIntervalSeconds`): a parent with `CTRLGIT_BENCH_SUBMODULES` submodules
//! (6 by default) of `CTRLGIT_BENCH_SUB_FILES` files each (5 000), or the repository at
//! `CTRLGIT_BENCH_REPO`, refreshed with the setting on and off:
//!
//! `cargo test --release -p ctrlgit-core --test bench_submodules -- --ignored --nocapture`

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const RUNS: usize = 15;

fn git(dir: &Path, args: &[&str]) {
    let out = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn env_number(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// A parent with `count` submodules, each a clone of one library of `files` files.
fn synthetic(count: usize, files: usize) -> PathBuf {
    let area = std::env::temp_dir().join(format!(
        "ctrlgit_bench_submodules_{count}x{files}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&area);
    let library = area.join("library");
    std::fs::create_dir_all(&library).unwrap();
    git(&library, &["init", "-q", "-b", "main"]);
    for i in 0..files {
        let dir = library.join(format!("d{}", i / 100));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("f{i}.txt")), format!("{i}\n")).unwrap();
    }
    git(&library, &["add", "."]);
    git(
        &library,
        &[
            "-c",
            "user.name=B",
            "-c",
            "user.email=b@e.invalid",
            "commit",
            "-qm",
            "files",
        ],
    );
    let parent = area.join("parent");
    std::fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    std::fs::write(parent.join("root.txt"), "root\n").unwrap();
    git(&parent, &["add", "."]);
    for i in 0..count {
        git(
            &parent,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                library.to_str().unwrap(),
                &format!("deps/lib{i}"),
            ],
        );
    }
    git(
        &parent,
        &[
            "-c",
            "user.name=B",
            "-c",
            "user.email=b@e.invalid",
            "commit",
            "-qm",
            "subs",
        ],
    );
    parent
}

fn idle_tick(root: &str, config: &AppConfig, read_submodules: bool) -> (Duration, f64) {
    let cursor = |cursor: Option<&RefreshCursor>| {
        refresh_repo_state(root, 200, None, None, config, cursor)
            .expect("refresh")
            .1
    };
    let cursor = cursor(None);
    let cursor = || {
        let mut cursor = cursor.clone();
        if read_submodules {
            cursor.read_submodules_next_time();
        }
        cursor
    };
    // Warm: the first tick opens the repositories and fills the OS cache.
    let _ = refresh_repo_state(root, 200, None, None, config, Some(&cursor()));
    clear_git_command_log();
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let cursor = cursor();
            let started = Instant::now();
            let (outcome, _) =
                refresh_repo_state(root, 200, None, None, config, Some(&cursor)).unwrap();
            let took = started.elapsed();
            assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");
            took
        })
        .collect();
    times.sort();
    let processes = get_git_command_log().len() as f64 / RUNS as f64;
    (times[RUNS / 2], processes)
}

#[test]
#[ignore = "a benchmark"]
fn bench_submodule_status_on_the_idle_tick() {
    let (root, synthetic_area) = match std::env::var_os("CTRLGIT_BENCH_REPO") {
        Some(repo) => (PathBuf::from(repo), None),
        None => {
            let count = env_number("CTRLGIT_BENCH_SUBMODULES", 6);
            let files = env_number("CTRLGIT_BENCH_SUB_FILES", 5000);
            eprintln!("{count} submodules of {files} files");
            let parent = synthetic(count, files);
            (parent.clone(), parent.parent().map(Path::to_path_buf))
        }
    };
    let root = root.to_string_lossy().to_string();
    let on = AppConfig::default();
    let off = AppConfig {
        submodules_show_status_badges: false,
        ..AppConfig::default()
    };
    let (reading, processes_reading) = idle_tick(&root, &on, true);
    let (between, processes_between) = idle_tick(&root, &on, false);
    let (without, processes_off) = idle_tick(&root, &off, false);
    eprintln!(
        "idle tick: {reading:.1?} when it reads the submodules (every \
         ctrlgit.submodules.statusIntervalSeconds, or the window back; {processes_reading:.1} git \
         processes), {between:.1?} between two reads ({processes_between:.1}), {without:.1?} with \
         the status off ({processes_off:.1})"
    );
    if let Some(area) = synthetic_area {
        let _ = std::fs::remove_dir_all(area);
    }
}

/// What reading the submodules costs a full refresh (every git action, `F5`, a change of
/// HEAD, refs or the configuration), working trees left out: the `.gitmodules`, the parent's
/// configuration (the URLs compared with `.gitmodules` among it), the gitlinks, and each
/// submodule's `HEAD`, operation and remotes. `CTRLGIT_BENCH_SUBMODULES` submodules (50 here) of
/// `CTRLGIT_BENCH_SUB_FILES` files (10).
#[test]
#[ignore = "a benchmark"]
fn bench_reading_the_submodules_on_a_full_refresh() {
    let count = env_number("CTRLGIT_BENCH_SUBMODULES", 50);
    let files = env_number("CTRLGIT_BENCH_SUB_FILES", 10);
    let parent = synthetic(count, files);
    let root = parent.to_string_lossy().to_string();
    let working = ctrlgit_core::types::WorkingState::default();
    let read = || ctrlgit_core::git::parse::read_submodules(&root, &working, false, None);
    // Warm: the first read opens the repositories and fills the OS cache.
    assert_eq!(read().len(), count);
    clear_git_command_log();
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            let submodules = read();
            let took = started.elapsed();
            assert_eq!(submodules.len(), count);
            took
        })
        .collect();
    times.sort();
    let processes = get_git_command_log().len() as f64 / RUNS as f64;
    eprintln!(
        "{count} submodules read for a full refresh: {:.2?} (median of {RUNS}, {:.2?} to {:.2?}), \
         {processes:.1} git processes",
        times[RUNS / 2],
        times[0],
        times[RUNS - 1]
    );
    if let Some(area) = parent.parent() {
        let _ = std::fs::remove_dir_all(area);
    }
}
