//! What a repository with submodules costs to look at, to fetch and to refresh: a parent with
//! `CTRLGIT_BENCH_SUBMODULES` submodules (20 by default), of which `CTRLGIT_BENCH_CHANGED` (5) have
//! a new commit, and `CTRLGIT_BENCH_FILES` files (1 000). The remotes are folders, so the times
//! are the processes' and the disk's; every git process counts, those git starts included. With
//! `CTRLGIT_BENCH_TRUSTED=other` the user trusts another repository, with `this` the parent.
//!
//! `cargo test --release -p ctrlgit-core --test bench_fetch_submodules -- --ignored --nocapture`

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::repo::{RefreshCursor, refresh_repo_state};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(["-c", "user.name=B", "-c", "user.email=b@e.invalid"])
        .args(["-c", "core.autocrlf=false", "-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_TRACE2_EVENT")
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn count(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn url(path: &Path) -> String {
    let path = path.to_str().unwrap().replace('\\', "/");
    format!(
        "file://{}{path}",
        if path.starts_with('/') { "" } else { "/" }
    )
}

/// How long `run` takes, in ms, and the git processes it starts.
fn measured(trace: &Path, run: impl FnOnce()) -> (f64, usize) {
    let _ = std::fs::remove_file(trace);
    // SAFETY: this binary has one test.
    unsafe { std::env::set_var("GIT_TRACE2_EVENT", trace) };
    let started = Instant::now();
    run();
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    unsafe { std::env::remove_var("GIT_TRACE2_EVENT") };
    let processes = std::fs::read_to_string(trace)
        .unwrap_or_default()
        .matches("\"event\":\"start\"")
        .count();
    (ms, processes)
}

fn say(what: &str, mut runs: Vec<(f64, usize)>) {
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (median, processes) = runs[runs.len() / 2];
    println!(
        "{what}: {median:.1} ms (from {:.1} to {:.1}), {processes} git processes",
        runs[0].0,
        runs[runs.len() - 1].0
    );
}

fn commit(dir: &Path, file: &str, text: &str) -> String {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-qm", text]);
    git(dir, &["rev-parse", "HEAD"])
}

#[test]
#[ignore = "a benchmark"]
fn bench_fetch_submodules() {
    let (subs, changed, files, runs) = (
        count("CTRLGIT_BENCH_SUBMODULES", 20),
        count("CTRLGIT_BENCH_CHANGED", 5),
        count("CTRLGIT_BENCH_FILES", 1_000),
        count("CTRLGIT_BENCH_RUNS", 7),
    );
    let area = std::env::temp_dir().join(format!("ctrlgit_bench_fetch_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    std::fs::create_dir_all(&area).unwrap();
    let area = ctrlgit_core::git::discover::canonical_path(&area).unwrap();
    // SAFETY: as in `measured`.
    let global = area.join("global");
    std::fs::write(&global, "[protocol \"file\"]\n\tallow = always\n").unwrap();
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &global);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    let bare = |name: &str| {
        let work = area.join(name);
        git(&area, &["init", "-q", work.to_str().unwrap()]);
        let up = area.join(format!("{name}.git"));
        git(&area, &["init", "-q", "--bare", up.to_str().unwrap()]);
        git(&work, &["remote", "add", "origin", &url(&up)]);
        (work, up)
    };
    let (up, up_bare) = bare("up");
    for i in 0..files {
        let dir = up.join(format!("d{}", i / 100));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("f{i}.txt")), format!("{i}\n")).unwrap();
    }
    git(&up, &["add", "."]);
    git(&up, &["commit", "-qm", "files"]);
    let libraries: Vec<PathBuf> = (0..subs)
        .map(|i| {
            let (work, bare) = bare(&format!("lib{i}"));
            commit(&work, "lib.txt", "one");
            git(&work, &["push", "-q", "origin", "main"]);
            git(
                &up,
                &[
                    "submodule",
                    "--quiet",
                    "add",
                    &url(&bare),
                    &format!("sub/{i}"),
                ],
            );
            work
        })
        .collect();
    if subs > 0 {
        git(&up, &["commit", "-qm", "submodules"]);
    }
    git(&up, &["push", "-q", "origin", "main"]);
    let repo = area.join("repo");
    git(
        &area,
        &[
            "clone",
            "-q",
            "--recurse-submodules",
            &url(&up_bare),
            repo.to_str().unwrap(),
        ],
    );
    let root = repo.to_str().unwrap();
    let trace = area.join("trace");
    let config = AppConfig::default();
    let trusted = std::env::var("CTRLGIT_BENCH_TRUSTED").unwrap_or_else(|_| "none".to_string());
    let key = |repo: &Path| ctrlgit_core::trust::trust_key(repo.to_str().unwrap()).unwrap();
    match trusted.as_str() {
        "none" => {}
        "this" => ctrlgit_core::trust_nested::set_trusted(&[key(&repo)]),
        _ => ctrlgit_core::trust_nested::set_trusted(&[key(&up)]),
    }
    println!(
        "{subs} submodules, {changed} changed, {files} files, {runs} runs, trusted: {trusted}"
    );
    let looks = 1_000;
    let started = Instant::now();
    for _ in 0..looks {
        std::hint::black_box(ctrlgit_core::trust_nested::is_free(&repo));
    }
    println!(
        "whether the repository is trusted: {:.1} us",
        started.elapsed().as_secs_f64() * 1e6 / f64::from(looks)
    );

    let mut check = Vec::new();
    for _ in 0..runs {
        check.push(measured(&trace, || {
            assert!(ctrlgit_core::trust::commands_run_by(root).is_empty());
        }));
    }
    say("trust check", check);
    // The search for nested repositories, on its thread since the check, is waited for.
    let mut first = Vec::new();
    for _ in 0..runs {
        first.push(measured(&trace, || {
            assert!(ctrlgit_core::trust::commands_run_by(root).is_empty());
            let _ = ctrlgit_core::ops::checkout(root, "main").expect("checkout");
        }));
    }
    say("trust check, then a checkout", first);
    let (mut nothing, mut new) = (Vec::new(), Vec::new());
    for run in 0..runs {
        nothing.push(measured(&trace, || {
            let _ = ctrlgit_core::ops::fetch(root, false).expect("fetch");
        }));
        for (i, library) in libraries.iter().enumerate().take(changed) {
            let id = commit(library, "lib.txt", &format!("run {run}"));
            git(library, &["push", "-q", "origin", "main"]);
            git(
                &up,
                &[
                    "update-index",
                    "--cacheinfo",
                    &format!("160000,{id},sub/{i}"),
                ],
            );
        }
        commit(&up, "d0/f0.txt", &format!("run {run}"));
        git(&up, &["push", "-q", "origin", "main"]);
        new.push(measured(&trace, || {
            let _ = ctrlgit_core::ops::fetch(root, false).expect("fetch");
        }));
    }
    say("fetch, nothing new", nothing);
    say("fetch, new commits", new);

    let refresh = |cursor: Option<&RefreshCursor>| -> RefreshCursor {
        refresh_repo_state(root, 200, None, None, &config, cursor)
            .unwrap()
            .1
    };
    let mut cursor = refresh(None);
    let (mut full, mut idle, mut staged) = (Vec::new(), Vec::new(), Vec::new());
    for run in 0..runs {
        full.push(measured(&trace, || drop(refresh(None))));
        idle.push(measured(&trace, || drop(refresh(Some(&cursor)))));
        std::fs::write(repo.join("new.txt"), format!("{run}")).unwrap();
        git(&repo, &["add", "new.txt"]);
        staged.push(measured(&trace, || cursor = refresh(Some(&cursor))));
    }
    say("refresh, full", full);
    say("refresh, nothing changed", idle);
    say("refresh, the index changed", staged);
    let (mut there, mut back) = (Vec::new(), Vec::new());
    git(&repo, &["reset", "-q", "--hard"]);
    git(&repo, &["branch", "-f", "other", "origin/main"]);
    for _ in 0..runs {
        there.push(measured(&trace, || {
            drop(ctrlgit_core::ops::checkout(root, "other").unwrap())
        }));
        back.push(measured(&trace, || {
            drop(ctrlgit_core::ops::checkout(root, "main").unwrap())
        }));
    }
    say("checkout", there.into_iter().chain(back).collect());
    let _ = std::fs::remove_dir_all(&area);
}
