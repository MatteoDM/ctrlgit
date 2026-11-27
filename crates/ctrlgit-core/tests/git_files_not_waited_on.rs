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
