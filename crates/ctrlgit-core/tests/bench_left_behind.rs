//! What saying the commits left costs the actions of every day, and how long the questions that name what
//! goes take to read: a checkout between branches, one that leaves commits, an update of submodules that
//! moves none and one that moves them all, the removal of a worktree, its question. Builds its own
//! repositories in the temporary folder (`CTRLGIT_BENCH_FILES`, 20 000 by default, `CTRLGIT_BENCH_SUBMODULES`,
//! 60); with `CTRLGIT_BENCH_REPO`, a clone with a long history you can lose, the questions read that one too:
//!
//! `cargo test --release -p ctrlgit-core --test bench_left_behind -- --ignored --nocapture`

mod common;

use ctrlgit_core::bisect::{BisectVerdict, bisect_mark, bisect_reset, bisect_start};
use ctrlgit_core::ops;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commands() -> u64 {
    let log = ctrlgit_core::git::exec::get_git_command_log();
    log.iter().map(|entry| entry.id).max().unwrap_or(0)
}

/// Runs `setup`, then `run` timed, nine times: the median, and the git processes of the last.
fn time(what: &str, mut setup: impl FnMut(), mut run: impl FnMut()) {
    let mut times = Vec::new();
    let mut ran = 0;
    for _ in 0..9 {
        setup();
        let before = commands();
        let started = Instant::now();
        run();
        times.push(started.elapsed());
        ran = commands() - before;
    }
    times.sort();
    println!(
        "{what}: {:.1} ms, {ran} git",
        times[4].as_secs_f64() * 1000.0
    );
}

fn of(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn repository(area: &Path, name: &str, files: usize) -> PathBuf {
    let repo = area.join(name);
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "Bench"),
        ("user.email", "bench@example.invalid"),
        ("core.autocrlf", "false"),
        ("maintenance.auto", "false"),
        ("gc.auto", "0"),
    ] {
        git(&repo, &["config", key, value]);
    }
    for n in 0..files {
        let folder = repo.join(format!("d{}", n / 100));
        if n % 100 == 0 {
            std::fs::create_dir_all(&folder).unwrap();
        }
        std::fs::write(folder.join(format!("f{n}.txt")), format!("{n}\n")).unwrap();
    }
    std::fs::write(repo.join(".gitignore"), "node_modules/\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "files"]);
    for n in 0..8 {
        commit(&repo, n);
    }
    repo
}

fn commit(repo: &Path, n: usize) {
    std::fs::write(repo.join("n.txt"), format!("{n}")).unwrap();
    git(repo, &["add", "n.txt"]);
    git(repo, &["commit", "-qm", &format!("commit {n}")]);
}

#[test]
#[ignore = "a benchmark"]
fn bench_left_behind() {
    let area = std::env::temp_dir().join(format!("ctrlgit_bench_left_{}", std::process::id()));
    std::fs::create_dir_all(&area).unwrap();
    let area = ctrlgit_core::git::discover::canonical_path(&area).unwrap();
    let repo = repository(&area, "repo", of("CTRLGIT_BENCH_FILES", 20_000));
    let root = repo.to_str().unwrap();
    git(&repo, &["branch", "other", "HEAD~3"]);
    time(
        "checkout between branches",
        || drop(git(&repo, &["checkout", "-q", "main"])),
        || drop(ops::checkout(root, "other").unwrap()),
    );
    git(&repo, &["checkout", "-q", "--detach", "main"]);
    commit(&repo, 100);
    let left = git(&repo, &["rev-parse", "HEAD"]);
    time(
        "checkout that leaves a commit",
        || drop(git(&repo, &["checkout", "-q", &left])),
        || drop(ops::checkout(root, "main").unwrap()),
    );
    let good = git(&repo, &["rev-parse", "main~7"]);
    time(
        "bisect: an answer",
        || drop(bisect_start(root, "main", Some(&good)).unwrap()),
        || {
            drop(bisect_mark(root, BisectVerdict::Good, None).unwrap());
            drop(git(&repo, &["bisect", "reset"]));
        },
    );
    time(
        "bisect: the end",
        || drop(bisect_start(root, "main", Some(&good)).unwrap()),
        || drop(bisect_reset(root).unwrap()),
    );

    let library = repository(&area, "library", 10);
    let project = repository(&area, "project", 10);
    let count = of("CTRLGIT_BENCH_SUBMODULES", 60);
    for n in 0..count {
        let path = format!("lib{n}");
        git(
            &project,
            &["submodule", "add", "-q", library.to_str().unwrap(), &path],
        );
    }
    git(&project, &["commit", "-qm", "libraries"]);
    git(&project, &["submodule", "update", "-q", "--checkout"]);
    let project_root = project.to_str().unwrap();
    time(
        "update of submodules, none moves",
        || (),
        || drop(ops::update_submodules(project_root, None, true).unwrap()),
    );
    time(
        "update of submodules, all move",
        || {
            for n in 0..count {
                let lib = project.join(format!("lib{n}"));
                git(&lib, &["checkout", "-q", "--detach", "HEAD~1"]);
            }
        },
        || drop(ops::update_submodules(project_root, None, true).unwrap()),
    );

    let side = area.join("side");
    let side_root = side.to_str().unwrap();
    let add = || {
        if !side.exists() {
            git(&repo, &["worktree", "add", "-q", "--detach", side_root]);
            for n in 0..200 {
                let folder = side.join(format!("node_modules/p{n}"));
                std::fs::create_dir_all(&folder).unwrap();
                for f in 0..50 {
                    std::fs::write(folder.join(format!("{f}.js")), "x").unwrap();
                }
            }
        }
    };
    time("removal of a worktree, with no question", add, || {
        ops::worktree_remove(root, side_root, false).unwrap();
    });
    // new: from here on, not in the base.
    add();
    time("the question of a worktree", add, || {
        drop(ops::worktree_loss(root, side_root));
    });
    let shown = ops::worktree_loss(root, side_root);
    time("removal of a worktree, as its question showed", add, || {
        ops::worktree_remove_asked(root, side_root, false, &shown).unwrap();
    });
    if let Ok(long) = std::env::var("CTRLGIT_BENCH_REPO") {
        for tag in git(Path::new(&long), &["tag", "--sort=creatordate"])
            .lines()
            .step_by(200)
            .take(4)
        {
            let started = Instant::now();
            let left = ops::commits_only_in(&long, &[format!("refs/tags/{tag}")]).unwrap();
            let took = started.elapsed();
            println!("{long}, the question of {tag}: {took:?}, {}", left.count);
        }
    }
    // end
    std::fs::remove_dir_all(&area).unwrap();
}
