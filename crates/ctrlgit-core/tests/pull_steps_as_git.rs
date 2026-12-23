//! A pull runs as the steps of `git pull` in a repository with a nested one that runs commands of
//! its own (`ops::pull_steps`): here each of them is compared with `git pull` itself on a copy of the same
//! repository, for every mode, the settings that change what it does, and each shape of history.
//! Compared: whether it succeeds, the commits, the index and the files, the reflog, the stash, and
//! the merge or rebase left in progress.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{PullMode, PullOptions, pull, pull_args, pull_from};
use ctrlgit_core::trust::commands_run_by;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn run(dir: &Path, args: &[&str]) -> (bool, String) {
    let output = common::git()
        .current_dir(dir)
        .env(
            "GIT_CONFIG_GLOBAL",
            std::env::var_os("GIT_CONFIG_GLOBAL").unwrap(),
        )
        .args(args)
        .output()
        .expect("run git");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let (done, said) = run(dir, args);
    assert!(done, "git {args:?} in {}", dir.display());
    said
}

fn commit(repo: &Path, file: &str, text: &str) {
    std::fs::write(repo.join(file), text).unwrap();
    git(repo, &["add", file]);
    git(repo, &["commit", "-qm", text.trim()]);
}

const LINES: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";

/// A clone `repo` of `up.git` in `dir`, whose history has the shape `shape`: what it lacks is not
/// fetched yet.
fn history(dir: &Path, shape: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let (up, repo) = (dir.join("up"), dir.join("repo"));
    git(dir, &["init", "-q", "--bare", "up.git"]);
    git(dir, &["init", "-q", "up"]);
    git(&up, &["remote", "add", "origin", "../up.git"]);
    std::fs::write(up.join("other.txt"), LINES).unwrap();
    git(&up, &["add", "other.txt"]);
    commit(&up, "file.txt", LINES);
    if shape == "rewritten" {
        commit(&up, "gone.txt", "a commit the remote drops");
    }
    git(&up, &["push", "-q", "-u", "origin", "main"]);
    git(dir, &["clone", "-q", "up.git", "repo"]);
    // The same address for both copies, one the trust check has nothing to say about.
    let up_git = dir.join("up.git").to_str().unwrap().replace('\\', "/");
    let slash = if up_git.starts_with('/') { "" } else { "/" };
    let url = format!("file://{slash}{up_git}");
    git(&repo, &["remote", "set-url", "origin", &url]);
    if matches!(
        shape,
        "diverged" | "rewritten" | "ahead" | "conflict" | "merged"
    ) {
        commit(&repo, "mine.txt", "mine");
    }
    if shape == "conflict" {
        commit(&repo, "file.txt", &LINES.replace("one", "one of mine"));
    }
    if shape == "merged" {
        git(&repo, &["checkout", "-q", "-b", "side", "HEAD~1"]);
        commit(&repo, "side.txt", "side");
        git(&repo, &["checkout", "-q", "main"]);
        git(&repo, &["merge", "-q", "--no-ff", "-m", "a merge", "side"]);
    }
    if shape == "rewritten" {
        git(&up, &["reset", "-q", "--hard", "HEAD~1"]);
    }
    if shape != "ahead" && shape != "same" {
        commit(&up, "file.txt", &LINES.replace("one", "one of theirs"));
        commit(&up, "theirs.txt", "theirs");
        git(&up, &["push", "-q", "-f", "origin", "main"]);
    }
    git(&up, &["push", "-q", "origin", "main:refs/heads/more"]);
}

fn change(repo: &Path, what: &str) {
    match what {
        "clean" => {}
        // A file the remote does not touch.
        "other" => std::fs::write(repo.join("other.txt"), "changed\n").unwrap(),
        "staged" => {
            std::fs::write(repo.join("other.txt"), "changed\n").unwrap();
            git(repo, &["add", "other.txt"]);
        }
        // The line the remote changes: the autostash conflicts as it is put back.
        "same line" => {
            std::fs::write(repo.join("file.txt"), LINES.replace("one", "one, changed")).unwrap();
        }
        other => panic!("{other}"),
    }
}

/// What a pull left in `repo`.
fn left(repo: &Path) -> Vec<(String, String)> {
    let mut left = Vec::new();
    for args in [
        &["rev-parse", "HEAD"][..],
        &["symbolic-ref", "-q", "HEAD"],
        &["status", "--porcelain=v1", "--untracked-files=all"],
        &["ls-files", "--stage"],
        &["diff", "HEAD"],
        &["reflog", "--format=%H %gs"],
        &["stash", "list", "--format=%H %gs"],
        &["log", "--format=%H %P %s", "-6"],
    ] {
        left.push((args.join(" "), run(repo, args).1));
    }
    for file in [
        "MERGE_HEAD",
        "MERGE_MSG",
        "MERGE_AUTOSTASH",
        "rebase-merge/autostash",
        "rebase-merge/git-rebase-todo",
        "rebase-merge/onto",
    ] {
        let text = std::fs::read(repo.join(".git").join(file)).unwrap_or_default();
        left.push((
            file.to_string(),
            String::from_utf8_lossy(&text).into_owned(),
        ));
    }
    left
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

struct Case {
    shape: &'static str,
    settings: &'static [(&'static str, &'static str)],
    mode: PullMode,
    changed: &'static str,
    from: bool,
    autostash: bool,
}

const SETTINGS: &[&[(&str, &str)]] = &[
    &[],
    &[("pull.rebase", "true")],
    &[("pull.rebase", "merges")],
    &[("pull.ff", "only")],
    &[("pull.ff", "false")],
    &[("pull.rebase", "true"), ("pull.ff", "only")],
    &[("branch.main.rebase", "true"), ("pull.rebase", "false")],
    &[("merge.ff", "false")],
];

fn cases() -> Vec<Case> {
    let modes = [
        PullMode::GitConfig,
        PullMode::Merge,
        PullMode::Rebase,
        PullMode::FastForwardOnly,
    ];
    let mut cases = Vec::new();
    for shape in [
        "behind",
        "diverged",
        "rewritten",
        "ahead",
        "same",
        "conflict",
        "merged",
    ] {
        for mode in modes {
            for settings in SETTINGS {
                cases.push(Case {
                    shape,
                    settings,
                    mode,
                    changed: "other",
                    from: false,
                    autostash: true,
                });
            }
            for changed in ["clean", "staged", "same line"] {
                cases.push(Case {
                    shape,
                    settings: &[],
                    mode,
                    changed,
                    from: false,
                    autostash: true,
                });
            }
            cases.push(Case {
                shape,
                settings: &[],
                mode,
                changed: "other",
                from: true,
                autostash: true,
            });
            for settings in SETTINGS {
                cases.push(Case {
                    shape,
                    settings,
                    mode,
                    changed: "other",
                    from: false,
                    autostash: false,
                });
            }
            for changed in ["clean", "staged"] {
                cases.push(Case {
                    shape,
                    settings: &[],
                    mode,
                    changed,
                    from: false,
                    autostash: false,
                });
            }
        }
    }
    cases
}

#[test]
fn sync_pull__the_steps_of_a_pull_leave_what_git_pull_leaves() {
    let area = std::env::temp_dir().join(format!("ctrlgit_pull_steps_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    std::fs::create_dir_all(&area).unwrap();
    let area = ctrlgit_core::git::discover::canonical_path(&area).unwrap();
    let global = area.join("global");
    std::fs::write(
        &global,
        "[user]\n\tname = T\n\temail = t@example.invalid\n[init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n[gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n",
    )
    .unwrap();
    // The same dates give the same commits. SAFETY: this binary has one test.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &global);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_AUTHOR_DATE", "2026-12-23T10:00:00Z");
        std::env::set_var("GIT_COMMITTER_DATE", "2026-12-23T10:00:00Z");
    }
    let mut cases = cases();
    if cfg!(windows) {
        // What git does is the same on every system; each pull takes ten times as long there.
        let mut at = 0;
        cases.retain(|_| {
            at += 1;
            at % 13 == 0
        });
    }
    let shapes: std::collections::BTreeSet<&str> = cases.iter().map(|case| case.shape).collect();
    for shape in shapes {
        history(&area.join(shape), shape);
    }
    let next = AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Some((at, case)) = {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    cases.get(at).map(|case| (at, case))
                } {
                    if let Some(difference) = compared(&area, at, case) {
                        wrong.lock().unwrap().push(difference);
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(
        wrong.is_empty(),
        "{} of {} differ:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
    let _ = std::fs::remove_dir_all(&area);
}

/// How the pull of `case` differs from git's, if it does.
fn compared(area: &Path, at: usize, case: &Case) -> Option<String> {
    let base = area.join(case.shape);
    let place = |who: &str| -> PathBuf {
        let repo = base.join(format!("{at}-{who}")).join("repo");
        copy_folder(&base.join("repo"), &repo);
        // The copy has other times: read again, as git would find it.
        git(&repo, &["update-index", "-q", "--refresh"]);
        for (key, value) in case.settings {
            git(&repo, &["config", key, value]);
        }
        change(&repo, case.changed);
        // A nested repository with a hook of its own, which no commit has as a submodule: the
        // pull of CtrlGit runs in steps then.
        git(&repo, &["init", "-q", "tool"]);
        std::fs::write(repo.join("tool/.git/hooks/pre-push"), "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let hook = repo.join("tool/.git/hooks/pre-push");
            std::fs::set_permissions(hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        repo
    };
    let (theirs, ours) = (place("git"), place("ctrlgit"));
    let options = PullOptions {
        autostash: case.autostash,
        prune: false,
    };
    let mut args = pull_args(theirs.to_str().unwrap(), case.mode, options);
    if case.from {
        args.extend(["origin".to_string(), "refs/heads/more".to_string()]);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (theirs_done, _) = run(&theirs, &args);
    let root = ours.to_str().unwrap();
    assert!(commands_run_by(root).is_empty());
    let result = if case.from {
        pull_from(root, case.mode, options, "origin", "more")
    } else {
        pull(root, case.mode, options)
    };
    let what = format!(
        "{} {:?} {:?} {} from {} autostash {}",
        case.shape, case.mode, case.settings, case.changed, case.from, case.autostash
    );
    let mut different = Vec::new();
    if theirs_done != result.is_ok() {
        different.push(format!("git {theirs_done}, CtrlGit {result:?}"));
    }
    for ((name, theirs), (_, ours)) in left(&theirs).into_iter().zip(left(&ours)) {
        if theirs != ours {
            different.push(format!(
                "{name}:\n    git      {theirs:?}\n    CtrlGit  {ours:?}"
            ));
        }
    }
    let _ = std::fs::remove_dir_all(theirs.parent().unwrap());
    let _ = std::fs::remove_dir_all(ours.parent().unwrap());
    (!different.is_empty()).then(|| format!("{what}\n  {}", different.join("\n  ")))
}
