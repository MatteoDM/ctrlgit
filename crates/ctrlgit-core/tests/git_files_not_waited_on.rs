//! The files a refresh reads in the `.git` of an embedded repository or a submodule are read as
//! git reads them: only when they are regular files, and never waited on. A `.git` that is a FIFO
//! held the in-process status (review 2026-11-26, M5) and the refresh's thread forever; `git
//! status` answers at once. Each read runs on a thread that must answer within 20 seconds, so a
//! read that waits fails its test instead of hanging the suite.
#![cfg(unix)]

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::repo::refresh_repo_state;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "ctrlgit_git_files_not_waited_on_{name}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::canonicalize(root).unwrap()
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(root).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn init(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "T"]);
    git(dir, &["config", "user.email", "t@example.invalid"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
}

fn mkfifo(path: &Path) {
    let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
}

/// Runs `f` on a thread: its answer, or `None` when it has not answered within 20 seconds.
fn answers_within_20_seconds<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(20)).ok()
}

/// Lets a read left waiting on the FIFO `path` go (a writer opens it and closes), whatever the
/// test found; never waits itself.
fn free(path: &Path) {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = fs::OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path);
}

/// An embedded repository (a gitlink no `.gitmodules` declares) whose `.git` is now a FIFO:
/// `git status` answers at once, and says nothing of it (a `.git` that is not a regular file is
/// no repository, `read_gitfile_gently`); the in-process status answers too, and the same.
#[test]
fn status_with_an_embedded_repository_whose_git_is_a_fifo_answers() {
    let area = scratch("embedded_fifo");
    let top = area.join("top");
    init(&top);
    fs::write(top.join("a.txt"), "a\n").unwrap();
    let emb = top.join("emb");
    init(&emb);
    fs::write(emb.join("x.txt"), "x\n").unwrap();
    git(&emb, &["add", "."]);
    git(&emb, &["commit", "-qm", "x"]);
    git(&top, &["add", "a.txt", "emb"]);
    git(&top, &["commit", "-qm", "top"]);
    // The embedded repository's `.git` moved away, a FIFO in its place.
    fs::rename(emb.join(".git"), area.join("emb.git")).unwrap();
    mkfifo(&emb.join(".git"));

    let by_git = answers_within_20_seconds({
        let top = top.clone();
        move || git(&top, &["status", "--porcelain"])
    })
    .expect("git status answers");

    ctrlgit_core::git::inproc::set_enabled(true);
    let root = top.to_string_lossy().into_owned();
    let inproc = answers_within_20_seconds(move || {
        ctrlgit_core::git::inproc::status_porcelain(&root).map_err(|e| e.to_string())
    });
    free(&emb.join(".git"));
    let inproc = inproc.expect("the in-process status waited on the FIFO");
    assert_eq!(by_git, "", "git lists nothing");
    assert_eq!(inproc.as_deref(), Ok(""), "git said {by_git:?}");
    let _ = fs::remove_dir_all(area);
}

/// A submodule whose `.git` file became a FIFO: the refresh reads the history of every
/// submodule at each tick (`submodule_digest`), and a full one reads them all. It answers, as
/// `git status` does.
#[test]
fn a_refresh_with_a_submodule_whose_git_is_a_fifo_answers() {
    let area = scratch("submodule_fifo");
    let library = area.join("library");
    init(&library);
    fs::write(library.join("l.txt"), "l\n").unwrap();
    git(&library, &["add", "."]);
    git(&library, &["commit", "-qm", "l"]);
    let top = area.join("top");
    init(&top);
    git(
        &top,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.to_str().unwrap(),
            "lib",
        ],
    );
    git(&top, &["commit", "-qm", "sub"]);
    let dot_git = top.join("lib/.git");
    assert!(fs::metadata(&dot_git).unwrap().is_file(), "a `.git` file");
    fs::remove_file(&dot_git).unwrap();
    mkfifo(&dot_git);
    answers_within_20_seconds({
        let top = top.clone();
        move || git(&top, &["status", "--porcelain"])
    })
    .expect("git status answers");

    ctrlgit_core::git::inproc::set_enabled(true);
    let root = top.to_string_lossy().into_owned();
    let refreshed = answers_within_20_seconds(move || {
        let config = AppConfig::default();
        let (_, cursor) =
            refresh_repo_state(&root, 50, None, None, &config, None).map_err(|e| e.to_string())?;
        // An incremental tick, which reads the submodules' history too.
        refresh_repo_state(&root, 50, None, None, &config, Some(&cursor))
            .map(|_| ())
            .map_err(|e| e.to_string())
    });
    free(&dot_git);
    refreshed
        .expect("the refresh waited on the FIFO")
        .expect("the refresh answers");
    let _ = fs::remove_dir_all(area);
}

/// The regular files under `folder`, by their path in it, but for the objects and the sample hooks.
fn state_files_in(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut left = vec![PathBuf::new()];
    while let Some(at) = left.pop() {
        for entry in fs::read_dir(folder.join(&at)).unwrap().flatten() {
            let name = at.join(entry.file_name());
            let kind = entry.file_type().unwrap();
            let shown = name.to_str().unwrap().to_string();
            if kind.is_dir() {
                if !["objects", "hooks"].contains(&shown.as_str()) {
                    left.push(name);
                }
            } else if kind.is_file() {
                found.push(shown);
            }
        }
    }
    found.sort();
    found
}

/// Whatever file of the Git folder is a FIFO while an operation is stopped, the opening, the refresh and what the panel of the
/// operation reads answer.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_refresh__no_file_of_a_stopped_operation_is_waited_on() {
    let area = scratch("operations");
    let stopped = |name: &str, start: &dyn Fn(&Path)| {
        let me = area.join(name);
        init(&me);
        let commit = |text: &str, said: &str| {
            fs::write(me.join("a.txt"), text).unwrap();
            git(&me, &["add", "a.txt"]);
            git(&me, &["commit", "-qm", said]);
        };
        commit("0\n", "zero");
        git(&me, &["checkout", "-qb", "side"]);
        commit("1\n", "one");
        commit("2\n", "two");
        git(&me, &["checkout", "-q", "main"]);
        commit("3\n", "three");
        start(&me);
        me
    };
    let fails = |dir: &Path, args: &[&str]| {
        let mut git = common::git();
        git.current_dir(dir).args(args).env("GIT_EDITOR", "true");
        assert!(
            !git.output().unwrap().status.success(),
            "git {args:?} stops"
        );
    };
    let patches = area.join("patches");
    let operations = [
        stopped("merge", &|me| fails(me, &["merge", "side"])),
        stopped("rebase", &|me| fails(me, &["rebase", "side"])),
        stopped("rebase_apply", &|me| {
            fails(me, &["rebase", "--apply", "side"]);
        }),
        stopped("cherry_pick", &|me| {
            fails(me, &["cherry-pick", "side~1", "side"]);
        }),
        stopped("revert", &|me| fails(me, &["revert", "HEAD~1", "HEAD"])),
        stopped("am", &|me| {
            let to = patches.to_str().unwrap();
            git(me, &["format-patch", "-q", "main~1..side", "-o", to]);
            let mut args = vec!["am".to_string()];
            args.extend(state_files_in(&patches).iter().map(|p| format!("{to}/{p}")));
            fails(me, &args.iter().map(String::as_str).collect::<Vec<_>>());
        }),
        stopped("bisect", &|me| {
            git(me, &["bisect", "start", "side", "side~2", "--", "a.txt"]);
        }),
    ];
    ctrlgit_core::git::inproc::set_enabled(true);
    let mut waited = Vec::new();
    for me in &operations {
        let git_dir = me.join(".git");
        for name in state_files_in(&git_dir) {
            let (file, aside) = (git_dir.join(&name), area.join("aside"));
            fs::rename(&file, &aside).unwrap();
            mkfifo(&file);
            let root = me.to_string_lossy().into_owned();
            let answered = answers_within_20_seconds(move || {
                let config = AppConfig::default();
                let cursor = refresh_repo_state(&root, 50, None, None, &config, None)
                    .ok()
                    .map(|(_, cursor)| cursor);
                let _ = refresh_repo_state(&root, 50, None, None, &config, cursor.as_ref());
                ctrlgit_core::ops::operation_step(&root);
                ctrlgit_core::ops::get_merge_side_labels(&root);
                ctrlgit_core::bisect::step_off(&root);
                ctrlgit_core::trust::commands_run_by(&root);
            });
            if answered.is_none() {
                waited.push(format!("{}: {name}", me.file_name().unwrap().display()));
            }
            // More than one read may wait on it.
            for _ in 0..200 {
                if answered.is_some() {
                    break;
                }
                free(&file);
                std::thread::sleep(Duration::from_millis(5));
            }
            fs::remove_file(&file).unwrap();
            fs::rename(&aside, &file).unwrap();
        }
    }
    assert!(waited.is_empty(), "waited on {waited:#?}");
    let _ = fs::remove_dir_all(area);
}

/// The same for the files git reads of a linked worktree and of a submodule, and for those that are there
/// only in some repositories: the opening says which one it is.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_refresh__no_file_of_a_worktree_or_a_submodule_is_waited_on() {
    let area = scratch("inside");
    let library = area.join("library");
    init(&library);
    fs::write(library.join("l.txt"), "l\n").unwrap();
    git(&library, &["add", "."]);
    git(&library, &["commit", "-qm", "l"]);
    let me = area.join("me");
    init(&me);
    let from = library.to_str().unwrap();
    let local = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
    git(&me, &[&local[..], &[from, "libs/one"]].concat());
    git(&me, &["commit", "-qm", "sub"]);
    let linked = area.join("linked");
    let to = linked.to_str().unwrap();
    git(&me, &["worktree", "add", "-q", "-b", "side", to]);
    let git_dir = me.join(".git");
    ctrlgit_core::git::inproc::set_enabled(true);
    for (opened, name) in [
        (&me, "info/grafts"),
        (&me, "commondir"),
        (&me, "worktrees/linked/HEAD"),
        (&me, "worktrees/linked/gitdir"),
        (&me, "worktrees/linked/commondir"),
        (&me, "modules/libs/one/HEAD"),
        (&me, "modules/libs/one/packed-refs"),
        (&me, "modules/libs/one/index"),
        (&linked, "HEAD"),
    ] {
        let (file, aside) = (git_dir.join(name), area.join("aside"));
        let there = fs::rename(&file, &aside).is_ok();
        mkfifo(&file);
        let root = opened.to_string_lossy().into_owned();
        let said = answers_within_20_seconds(move || {
            let config = AppConfig::default();
            refresh_repo_state(&root, 50, None, None, &config, None)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        free(&file);
        fs::remove_file(&file).unwrap();
        if there {
            fs::rename(&aside, &file).unwrap();
        }
        let said = said.unwrap_or_else(|| panic!("waited on {name}"));
        let said = said.expect_err(name);
        assert!(said.contains("is not a regular file"), "{name}: {said}");
    }
    // Nor one the settings name.
    let named = me.join("named");
    mkfifo(&named);
    for (key, value) in [
        ("core.excludesFile", "named"),
        ("core.attributesFile", "named"),
        ("core.excludesFile", ":(optional)named"),
    ] {
        git(&me, &["config", key, value]);
        let root = me.to_string_lossy().into_owned();
        let said = answers_within_20_seconds(move || {
            let config = AppConfig::default();
            refresh_repo_state(&root, 50, None, None, &config, None).is_err()
        });
        free(&named);
        assert_eq!(said, Some(true), "{key}");
        git(&me, &["config", "--unset", key]);
    }
    fs::remove_file(&named).unwrap();
    let config = AppConfig::default();
    let read = refresh_repo_state(me.to_str().unwrap(), 50, None, None, &config, None);
    assert!(read.is_ok(), "{:?}", read.err());
    let _ = fs::remove_dir_all(area);
}

/// The null device in the place of a file is an empty one, as for git.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_refresh__an_exclude_file_that_is_the_null_device_is_read() {
    let area = scratch("null");
    let me = area.join("me");
    init(&me);
    fs::write(me.join("a.txt"), "a\n").unwrap();
    let exclude = me.join(".git/info/exclude");
    let _ = fs::remove_file(&exclude);
    fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("/dev/null", &exclude).unwrap();
    let config = AppConfig::default();
    let read = refresh_repo_state(me.to_str().unwrap(), 50, None, None, &config, None);
    assert!(read.is_ok(), "{:?}", read.err());
    let _ = fs::remove_dir_all(area);
}

/// The same for the logs of references a refresh reads: the stash's and the branch's.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_refresh__no_log_of_a_reference_is_waited_on() {
    let area = scratch("logs");
    let me = area.join("me");
    init(&me);
    fs::write(me.join("a.txt"), "a\n").unwrap();
    git(&me, &["add", "."]);
    git(&me, &["commit", "-qm", "a"]);
    fs::write(me.join("a.txt"), "b\n").unwrap();
    git(&me, &["stash", "-q"]);
    ctrlgit_core::git::inproc::set_enabled(true);
    let logs = me.join(".git/logs");
    let files = state_files_in(&logs);
    assert_eq!(files, ["HEAD", "refs/heads/main", "refs/stash"]);
    for name in files {
        let (file, aside) = (logs.join(&name), area.join("aside"));
        fs::rename(&file, &aside).unwrap();
        mkfifo(&file);
        let root = me.to_string_lossy().into_owned();
        let said = answers_within_20_seconds(move || {
            refresh_repo_state(&root, 50, None, None, &AppConfig::default(), None)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        free(&file);
        fs::remove_file(&file).unwrap();
        fs::rename(&aside, &file).unwrap();
        let said = said.unwrap_or_else(|| panic!("waited on {name}"));
        let said = said.expect_err(&name);
        assert!(said.contains("is not a regular file"), "{name}: {said}");
    }
    let _ = fs::remove_dir_all(area);
}

/// The same with the references in a reftable, a linked worktree's too: its list and its tables.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_refresh__no_file_of_a_reftable_is_waited_on() {
    let area = scratch("reftable");
    let format = "--ref-format=reftable";
    let made = common::git()
        .args(["init", "-q", format, "me"])
        .current_dir(&area)
        .output()
        .unwrap();
    if !made.status.success() {
        eprintln!("this git has no reftable");
        return;
    }
    let me = area.join("me");
    // Not `init`: a second `git init` takes it back to references in files.
    git(&me, &["config", "user.name", "T"]);
    git(&me, &["config", "user.email", "t@example.invalid"]);
    git(&me, &["config", "commit.gpgsign", "false"]);
    fs::write(me.join("a.txt"), "a\n").unwrap();
    git(&me, &["add", "."]);
    git(&me, &["commit", "-qm", "a"]);
    ctrlgit_core::git::inproc::set_enabled(true);
    let refreshed = |root: &Path| {
        let root = root.to_string_lossy().into_owned();
        answers_within_20_seconds(move || {
            refresh_repo_state(&root, 50, None, None, &AppConfig::default(), None)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    };
    let linked = area.join("linked");
    let to = linked.to_str().unwrap();
    git(&me, &["worktree", "add", "-q", "--detach", to]);
    let folder = me.join(".git");
    let mut files = state_files_in(&folder);
    files.retain(|name| name.contains("reftable/"));
    let of_the_linked = files.iter().filter(|name| name.starts_with("worktrees"));
    assert!(of_the_linked.count() > 1, "lists and tables: {files:?}");
    assert!(files.len() > 3, "lists and tables: {files:?}");
    for name in files {
        let (file, aside) = (folder.join(&name), area.join("aside"));
        fs::rename(&file, &aside).unwrap();
        mkfifo(&file);
        let said = refreshed(&me);
        for _ in 0..200 {
            if said.is_some() {
                break;
            }
            free(&file);
            std::thread::sleep(Duration::from_millis(5));
        }
        fs::remove_file(&file).unwrap();
        fs::rename(&aside, &file).unwrap();
        let said = said.unwrap_or_else(|| panic!("waited on {name}"));
        let said = said.expect_err(&name);
        assert!(said.contains("is not a regular file"), "{name}: {said}");
    }
    assert_eq!(refreshed(&me), Some(Ok(())));
    let _ = fs::remove_dir_all(area);
}
