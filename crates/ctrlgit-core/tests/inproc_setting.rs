//! With in-process reads turned off (the setting, or `CTRLGIT_NO_INPROC`), every read goes
//! through `git`, cached results included: nothing gitoxide produced is shown. The setting is
//! global to the process, so these checks live in their own test binary.

use ctrlgit_core::git::inproc;
use ctrlgit_core::git::parse::detect_submodules;
use ctrlgit_core::ops::{cached_file_diff, get_compare_file_diff, get_file_diff};
use ctrlgit_core::prefetch::{PrefetchTask, prefetch};
use ctrlgit_core::repo::{cached_commit_detail, get_commit_detail};
use ctrlgit_core::{DiffSource, clear_git_command_log, get_git_command_log};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn git(dir: &PathBuf, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Whether a `git` command whose line contains every one of `words` ran since the log was
/// last cleared.
fn ran(words: &[&str]) -> bool {
    get_git_command_log()
        .iter()
        .any(|entry| words.iter().all(|word| entry.command.contains(word)))
}

#[test]
fn turning_in_process_reads_off_sends_every_read_and_cache_through_git() {
    let dir = std::env::temp_dir().join(format!("ctrlgit_inproc_setting_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit-test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(&dir, &["config", key, value]);
    }
    fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "first"]);
    fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    fs::write(
        dir.join(".gitmodules"),
        "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib.git\n",
    )
    .unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "second"]);
    let root = dir.to_str().unwrap();
    let hash = git(&dir, &["rev-parse", "HEAD"]);
    let parent = git(&dir, &["rev-parse", "HEAD~1"]);
    let source = DiffSource::Commit {
        hash: hash.clone(),
        parent: Some(parent.clone()),
    };

    // In process: read with gitoxide and cached.
    inproc::set_enabled(true);
    clear_git_command_log();
    let detail = get_commit_detail(root, &hash).unwrap().unwrap();
    let diff = get_file_diff(root, &source, "a.txt", "M").unwrap();
    get_compare_file_diff(root, &parent, &hash, "a.txt").unwrap();
    assert!(
        !ran(&["show"]) && !ran(&["diff"]),
        "{:?}",
        get_git_command_log()
    );
    assert!(cached_commit_detail(root, &hash).is_some());
    assert!(cached_file_diff(root, &source, "a.txt").is_some());

    // Off: the gitoxide results are not served, git runs, and its results are cached apart.
    inproc::set_enabled(false);
    assert!(cached_commit_detail(root, &hash).is_none());
    assert!(cached_file_diff(root, &source, "a.txt").is_none());
    clear_git_command_log();
    assert_eq!(
        get_commit_detail(root, &hash).unwrap().unwrap().files.len(),
        detail.files.len()
    );
    assert_eq!(get_file_diff(root, &source, "a.txt", "M").unwrap(), diff);
    get_compare_file_diff(root, &parent, &hash, "a.txt").unwrap();
    assert!(ran(&["show", &hash]), "{:?}", get_git_command_log());
    assert!(ran(&["diff", "-U5", "a.txt"]));
    assert!(ran(&["diff", "-U5", &parent, &hash, "a.txt"]));
    assert!(cached_file_diff(root, &source, "a.txt").is_some());

    // Prefetch does nothing, and submodules are read with git.
    clear_git_command_log();
    let other = DiffSource::Commit {
        hash: parent.clone(),
        parent: None,
    };
    prefetch(
        root,
        vec![PrefetchTask::FileDiff {
            source: other.clone(),
            path: "a.txt".into(),
        }],
    );
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(cached_file_diff(root, &other, "a.txt").is_none());
    let submodules = detect_submodules(root);
    assert_eq!(submodules.len(), 1);
    assert!(ran(&["config", "--file", ".gitmodules"]));
    assert!(ran(&["ls-tree"]));

    inproc::set_enabled(true);
    let _ = fs::remove_dir_all(&dir);
}
