//! Exploratory tests of reviewer area4 (review 2026-11-26): conflicts, symbolic links and
//! working-tree reads.
#![cfg(unix)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn scratch(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("ctrlgit_flows_area4_{name}_{}", std::process::id()));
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
}

fn mkfifo(path: &Path) {
    let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
}

/// Runs `f` on a thread and says whether it answered within `limit`.
fn answers_within<T: Send + 'static>(
    limit: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(limit).ok()
}

/// An embedded repository (a gitlink no `.gitmodules` declares) whose `.git` is now a FIFO:
/// `git status` answers at once (it reads a `.git` only when it is a regular file), the
/// in-process status must too. `undeclared_gitlinks_moved` → `git_reads_what_gix_does_not`
/// reads `.git` with `read_to_string`, which waits for a writer forever.
#[test]
fn area4_status_with_an_embedded_repository_whose_git_is_a_fifo_answers() {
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

    let by_git = answers_within(Duration::from_secs(20), {
        let top = top.clone();
        move || git(&top, &["status", "--porcelain"])
    });
    assert!(by_git.is_some(), "git status answers");

    ctrlgit_core::git::inproc::set_enabled(true);
    let root = top.to_string_lossy().into_owned();
    let inproc = answers_within(Duration::from_secs(20), move || {
        ctrlgit_core::git::inproc::status_porcelain(&root)
    });
    // Free a reader left waiting, whatever happened.
    let fifo = emb.join(".git");
    std::thread::spawn(move || {
        let _ = fs::OpenOptions::new().write(true).open(fifo);
    });
    assert!(
        inproc.is_some(),
        "the in-process status waited on the FIFO (git said {by_git:?})"
    );
}

/// Where the wait of the test above is: gix's own open of the folder answers (it refuses a
/// `.git` that is not a file or a folder), so the read that waits is CtrlGit's.
#[test]
fn area4_gix_open_of_a_folder_whose_git_is_a_fifo_answers() {
    let area = scratch("gix_fifo");
    let emb = area.join("emb");
    init(&emb);
    fs::rename(emb.join(".git"), area.join("emb.git")).unwrap();
    mkfifo(&emb.join(".git"));
    let folder = emb.clone();
    let opened = answers_within(Duration::from_secs(20), move || {
        gix::open_opts(&folder, gix::open::Options::isolated())
            .map(|_| ())
            .map_err(|e| e.to_string())
    });
    let fifo = emb.join(".git");
    std::thread::spawn(move || {
        let _ = fs::OpenOptions::new().write(true).open(fifo);
    });
    assert!(opened.is_some(), "gix's open waited");
    eprintln!("gix: {opened:?}");
}
