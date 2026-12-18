//! Where the in-process status read's time goes on a large repository: the index, HEAD against
//! the index, the tracked files against the disk, gitoxide's own walk for untracked files (on one
//! thread, which `git::untracked_walk` replaces), the folders listed on one thread and on several,
//! against `git status` with the user's configuration (phase 1 of the 0.32 plan):
//!
//! `CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-core --test bench_status_parts -- --ignored --nocapture`

mod common;

use ctrlgit_core::git::inproc;
use std::time::{Duration, Instant};

const RUNS: usize = 15;

fn time(name: &str, mut read: impl FnMut() -> usize) {
    let n = read();
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            std::hint::black_box(read());
            started.elapsed()
        })
        .collect();
    times.sort();
    println!(
        "{name:<48} median {:>7.1} ms  min {:>7.1} ms  ({n} items)",
        times[RUNS / 2].as_secs_f64() * 1e3,
        times[0].as_secs_f64() * 1e3
    );
}

fn open(root: &str) -> gix::Repository {
    gix::open(root).expect("open")
}

fn status(root: &str, untracked: gix::status::UntrackedFiles, head: bool) -> usize {
    let repo = open(root);
    let platform = repo
        .status(gix::progress::Discard)
        .expect("status")
        .untracked_files(untracked)
        .index_worktree_rewrites(None)
        .index_worktree_submodules(gix::status::Submodule::Given {
            ignore: gix::submodule::config::Ignore::Dirty,
            check_dirty: false,
        })
        .tree_index_track_renames(gix::status::tree_index::TrackRenames::Disabled);
    if head {
        platform.into_iter(None).expect("iter").count()
    } else {
        platform
            .into_index_worktree_iter(None)
            .expect("iter")
            .count()
    }
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_status_parts() {
    use gix::status::UntrackedFiles::{Files, None as NoUntracked};
    let repo = std::env::var("CTRLGIT_BENCH_REPO").expect("set CTRLGIT_BENCH_REPO");
    let root = repo.as_str();
    println!("threads: {:?}", std::thread::available_parallelism());
    time("inproc::status_porcelain (the refresh's read)", || {
        inproc::status_porcelain(root).expect("status").len()
    });
    time("git status (user configuration)", || {
        ctrlgit_core::repo::working_status_with_git(root)
            .expect("git")
            .len()
    });
    time("open + index", || {
        open(root).index_or_empty().expect("index").entries().len()
    });
    time("HEAD tree against the index", || {
        let repo = open(root);
        let index = repo.index_or_empty().expect("index");
        let tree = repo.head_tree_id_or_empty().expect("tree");
        let mut n = 0;
        repo.tree_index_status(
            &tree,
            &index,
            None,
            gix::status::tree_index::TrackRenames::Disabled,
            |_, _, _| {
                n += 1;
                Ok(std::ops::ControlFlow::Continue(()))
            },
        )
        .expect("tree-index");
        n
    });
    time("gitoxide's walk for untracked files alone", || {
        let repo = open(root);
        let index = repo.index_or_empty().expect("index");
        let options = repo
            .dirwalk_options()
            .expect("options")
            .emit_untracked(gix::dir::walk::EmissionMode::Matching);
        let mut collect = gix::dir::walk::delegate::Collect::default();
        repo.dirwalk(
            &index,
            None::<&str>,
            &Default::default(),
            options,
            &mut collect,
        )
        .expect("walk");
        collect.unorded_entries.len()
    });
    fn walk(dir: &std::path::Path, n: &mut usize) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let entry = entry.expect("entry");
            *n += 1;
            if entry.file_type().expect("type").is_dir() && entry.file_name() != ".git" {
                walk(&entry.path(), n);
            }
        }
    }
    time("std read_dir walk, one thread", || {
        let mut n = 0;
        walk(std::path::Path::new(root), &mut n);
        n
    });
    time("std read_dir walk, a thread per top folder", || {
        let tops: Vec<_> = std::fs::read_dir(root)
            .expect("root")
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name() != ".git")
            .map(|e| e.path())
            .collect();
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        std::thread::scope(|s| {
            let chunks: Vec<_> = tops.chunks(tops.len().div_ceil(threads)).collect();
            let handles: Vec<_> = chunks
                .into_iter()
                .map(|chunk| {
                    s.spawn(move || {
                        let mut n = 0;
                        for dir in chunk {
                            walk(dir, &mut n);
                        }
                        n
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).sum()
        })
    });
    time("tracked files only", || status(root, NoUntracked, false));
    time("tracked files and gitoxide's walk", || {
        status(root, Files, false)
    });
    time("all, as gitoxide's status reads it", || {
        status(root, Files, true)
    });
}
