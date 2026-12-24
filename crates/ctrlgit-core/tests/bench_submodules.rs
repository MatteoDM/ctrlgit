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

/// What a refresh tick costs while a file is being edited (the status changes at each tick, so
/// the tick builds a working snapshot) in a parent whose `CTRLGIT_BENCH_SUBMODULES` submodules
/// (6) of `CTRLGIT_BENCH_SUB_FILES` files (100) are all at another commit than the one recorded
/// (a ` M` gitlink row each, whose history the tick fingerprints) and that holds
/// `CTRLGIT_BENCH_NESTED` untracked nested repositories (20), each asked whether it has a commit
/// yet. The submodules' own working trees are not read (status badges off), so what is timed is
/// the parent's status and the reads of the `.git` of each gitlink and nested repository.
#[test]
#[ignore = "a benchmark"]
fn bench_a_changing_tick_with_moved_submodules_and_nested_repositories() {
    let count = env_number("CTRLGIT_BENCH_SUBMODULES", 6);
    let files = env_number("CTRLGIT_BENCH_SUB_FILES", 100);
    let nested = env_number("CTRLGIT_BENCH_NESTED", 20);
    let parent = synthetic(count, files);
    let commit = |dir: &Path, message: &str| {
        git(
            dir,
            &[
                "-c",
                "user.name=B",
                "-c",
                "user.email=b@e.invalid",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                message,
            ],
        )
    };
    for i in 0..count {
        commit(&parent.join(format!("deps/lib{i}")), "moved");
    }
    for i in 0..nested {
        let dir = parent.join(format!("nested{i}"));
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("n.txt"), "n\n").unwrap();
        git(&dir, &["add", "."]);
        commit(&dir, "nested");
    }
    let root = parent.to_string_lossy().to_string();
    let config = AppConfig {
        submodules_show_status_badges: false,
        ..AppConfig::default()
    };
    let edit = |i: usize| std::fs::write(parent.join("root.txt"), "x".repeat(i + 1)).unwrap();
    edit(0);
    let mut cursor = refresh_repo_state(&root, 200, None, None, &config, None)
        .expect("refresh")
        .1;
    // Warm: the first ticks open the repositories and fill the OS cache.
    for i in 1..4 {
        edit(i);
        cursor = refresh_repo_state(&root, 200, None, None, &config, Some(&cursor))
            .unwrap()
            .1;
    }
    clear_git_command_log();
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|i| {
            edit(i + 4);
            let started = Instant::now();
            let (outcome, next) =
                refresh_repo_state(&root, 200, None, None, &config, Some(&cursor)).unwrap();
            let took = started.elapsed();
            match &outcome {
                RefreshOutcome::Working(snapshot) => {
                    let moved = snapshot
                        .working
                        .unstaged
                        .iter()
                        .filter(|file| file.path.starts_with("deps/lib"))
                        .count();
                    assert_eq!(moved, count, "{:?}", snapshot.working.unstaged);
                    assert_eq!(snapshot.working.nested_repositories.len(), nested);
                }
                other => panic!("{other:?}"),
            }
            cursor = next;
            took
        })
        .collect();
    times.sort();
    let processes = get_git_command_log().len() as f64 / RUNS as f64;
    eprintln!(
        "changing tick, {count} moved submodules and {nested} nested repositories: {:.2?} \
         (median of {RUNS}, {:.2?} to {:.2?}), {processes:.1} git processes",
        times[RUNS / 2],
        times[0],
        times[RUNS - 1]
    );
    if let Some(area) = parent.parent() {
        let _ = std::fs::remove_dir_all(area);
    }
}

/// What stands between a click on a repository with hundreds of submodules and its graph: the
/// trust check, then the first full refresh, each with its git processes; then the refresh
/// tick, idle and after an edit. On `CTRLGIT_BENCH_REPO`
/// (`scripts/bench_repos.py submodules <dir>`: 600 submodules, each a commit ahead).
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_opening_a_repository_with_submodules() {
    let root = std::env::var("CTRLGIT_BENCH_REPO").expect("CTRLGIT_BENCH_REPO");
    let config = AppConfig::default();
    let timed = |what: &str, run: &mut dyn FnMut()| {
        let before = last_command();
        let started = Instant::now();
        run();
        let took = started.elapsed();
        eprintln!(
            "{what}: {took:.1?}, {} git processes",
            last_command() - before
        );
    };
    for round in ["cold", "again"] {
        timed(&format!("trust check, {round}"), &mut || {
            assert_eq!(ctrlgit_core::trust::commands_run_by(&root), Vec::new());
        });
    }
    let mut cursor = None;
    for round in ["cold", "again"] {
        timed(&format!("full refresh, {round}"), &mut || {
            let (outcome, next) =
                refresh_repo_state(&root, 1000, None, None, &config, None).expect("refresh");
            let RefreshOutcome::Full(state) = outcome else {
                panic!("not a full refresh");
            };
            assert!(!state.submodules.is_empty());
            assert!(
                state.submodules.iter().all(|s| s.ahead == Some(1)),
                "{:?}",
                state.submodules[0]
            );
            cursor = Some(next);
        });
    }
    let mut cursor = cursor.expect("a cursor");
    let readme = Path::new(&root).join("readme.txt");
    let content = std::fs::read(&readme).expect("read readme.txt");
    for edited in [false, true] {
        let before = last_command();
        let mut times: Vec<Duration> = (0..RUNS)
            .map(|i| {
                if edited {
                    std::fs::write(&readme, "x".repeat(i + 1)).unwrap();
                }
                let started = Instant::now();
                cursor = refresh_repo_state(&root, 1000, None, None, &config, Some(&cursor))
                    .expect("refresh")
                    .1;
                started.elapsed()
            })
            .collect();
        times.sort();
        eprintln!(
            "refresh tick, {}: {:.1?} (median of {RUNS}, {:.1?} to {:.1?}), {} git processes",
            if edited {
                "a file edited"
            } else {
                "nothing changed"
            },
            times[RUNS / 2],
            times[0],
            times[RUNS - 1],
            last_command() - before
        );
    }
    std::fs::write(&readme, content).expect("restore readme.txt");
}

/// The id of the last git command logged: the log itself keeps only the latest ones.
fn last_command() -> u64 {
    get_git_command_log()
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(0)
}

/// *Update* of every submodule, each at its commit already: what CtrlGit looks at first, the time
/// of the git it runs taken away. `CTRLGIT_BENCH_SUBMODULES` of them (600), with one file.
#[test]
#[ignore = "a benchmark"]
fn bench_update_of_submodules_at_their_commit() {
    let count = env_number("CTRLGIT_BENCH_SUBMODULES", 600);
    let parent = synthetic(count, 1);
    let root = parent.to_str().unwrap();
    for recursive in [false, true] {
        let update = || {
            clear_git_command_log();
            let started = Instant::now();
            ctrlgit_core::ops::update_submodules(root, None, recursive).unwrap();
            let took = started.elapsed();
            let git: u64 = get_git_command_log().iter().map(|c| c.duration_ms).sum();
            (took.saturating_sub(Duration::from_millis(git)), git)
        };
        update();
        let mut times: Vec<(Duration, u64)> = (0..RUNS).map(|_| update()).collect();
        let processes = get_git_command_log().len();
        times.sort();
        let looked = times[RUNS / 2].0;
        times.sort_by_key(|(_, git)| *git);
        println!(
            "{count} submodules, recursive {recursive}: {looked:?} besides git, {} ms of git, {processes} git",
            times[RUNS / 2].1
        );
    }
    let _ = std::fs::remove_dir_all(parent.parent().unwrap());
}
