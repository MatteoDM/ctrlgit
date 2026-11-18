//! Exploratory tests of the `core` reviewer (review of 2026-11-18): external diff tool, restore
//! and discard with the bin. Each failing test reproduces a finding, named after what should be
//! true.
#![cfg(unix)]

use ctrlgit_core::difftool::{DiffToolRange, run_diff_tool};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_flows_core_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary area");
        let root = ctrlgit_core::git::discover::canonical_path(&root).expect("canonical");
        Self(root)
    }

    fn repo(&self) -> PathBuf {
        let repo = self.0.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit Test"]);
        git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        repo
    }

    /// A diff tool that records `FILE <left>|<right>` for each pair it is given.
    fn recorder(&self, extra: &str) -> (String, PathBuf) {
        let tools = self.0.join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        let script = tools.join("record.sh");
        let calls = tools.join("calls.txt");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"FILE $(cat \"$1\")|$(cat \"$2\")\" >> '{}'\n{extra}\n",
                calls.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        (format!("\"{}\" $LOCAL $REMOTE", script.display()), calls)
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn calls(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let _ = std::fs::remove_file(path);
    text.lines().map(str::to_string).collect()
}

// Finding: the paths of `git difftool` are pathspecs with glob magic (no `:(literal)`), so the
// file `f[1].txt` also opens `f1.txt`.
#[test]
fn the_diff_tool_opens_only_the_file_asked_for() {
    let area = TestArea::new();
    let repo = area.repo();
    std::fs::write(repo.join("f[1].txt"), "a\n").unwrap();
    std::fs::write(repo.join("f1.txt"), "b\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    std::fs::write(repo.join("f[1].txt"), "a2\n").unwrap();
    std::fs::write(repo.join("f1.txt"), "b2\n").unwrap();
    let (command, log) = area.recorder("");
    run_diff_tool(
        repo.to_str().unwrap(),
        &command,
        &DiffToolRange::Unstaged,
        &["f[1].txt".to_string()],
        false,
    )
    .unwrap();
    assert_eq!(calls(&log), ["FILE a|a2"]);
}

// Finding: Compare's *Open in Diff Tool* passes only the new name of a renamed file, so git
// cannot pair it with its old name and the tool shows it added (empty left side).
#[test]
fn a_renamed_file_of_compare_opens_against_its_old_name() {
    let area = TestArea::new();
    let repo = area.repo();
    std::fs::write(repo.join("old.txt"), "l1\nl2\nl3\nl4\nl5\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    let base = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    git(&repo, &["mv", "old.txt", "new.txt"]);
    std::fs::write(repo.join("new.txt"), "l1\nl2\nl3\nl4\nl5\nl6\n").unwrap();
    git(&repo, &["commit", "-qam", "two"]);
    let target = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    let (command, log) = area.recorder("");
    // What `compare_in_diff_tool(Some(path))` passes (crates/ctrlgit-ui/src/app/external_tools.rs:121).
    run_diff_tool(
        repo.to_str().unwrap(),
        &command,
        &DiffToolRange::Between {
            from: Some(base),
            to: target,
        },
        &["new.txt".to_string()],
        false,
    )
    .unwrap();
    let got = calls(&log);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with("FILE l1"), "left side empty: {got:?}");
}

// Finding: Compare with the working tree on one side passes the sentinel "Working Tree" to git
// as a revision.
#[test]
fn compare_against_the_working_tree_opens_in_the_diff_tool() {
    let area = TestArea::new();
    let repo = area.repo();
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    let (command, log) = area.recorder("");
    // `compare_revs` as `start_compare` keeps it: the base resolved, the target the sentinel.
    let result = run_diff_tool(
        repo.to_str().unwrap(),
        &command,
        &DiffToolRange::Between {
            from: Some(head),
            to: ctrlgit_core::ops::WORKING_TREE.to_string(),
        },
        &["a.txt".to_string()],
        false,
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(calls(&log), ["FILE one|two"]);
}

// Finding: the tool's stdout/stderr are git's pipes; a tool that leaves a process behind (a
// launcher that starts the app's main instance) keeps them open and `run_diff_tool` waits for
// that process, not for git.
#[test]
fn the_diff_tool_returns_when_git_does() {
    let area = TestArea::new();
    let repo = area.repo();
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();
    let (command, _log) = area.recorder("sleep 8 &");
    let started = Instant::now();
    run_diff_tool(
        repo.to_str().unwrap(),
        &command,
        &DiffToolRange::Unstaged,
        &["a.txt".to_string()],
        false,
    )
    .unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "waited {:?} for a process the tool left behind",
        started.elapsed()
    );
}

// Finding: `uncommitted_paths` reads `git status --ignored=matching`, which names an ignored
// folder (`secrets/`), not the file asked about; the file's local content is then restored over
// without a question and without the bin.
#[test]
fn a_file_in_an_ignored_folder_counts_as_uncommitted() {
    let area = TestArea::new();
    let repo = area.repo();
    std::fs::create_dir_all(repo.join("secrets")).unwrap();
    std::fs::write(repo.join("secrets/key.pem"), "old\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    git(&repo, &["rm", "-q", "-r", "--cached", "secrets"]);
    std::fs::write(repo.join(".gitignore"), "secrets/\n").unwrap();
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["commit", "-qm", "two"]);
    std::fs::write(repo.join("secrets/key.pem"), "LOCAL ONLY\n").unwrap();
    let found = ctrlgit_core::ops::uncommitted_paths(
        repo.to_str().unwrap(),
        &["secrets/key.pem".to_string()],
    )
    .unwrap();
    assert_eq!(found, ["secrets/key.pem"]);
}

// Finding: an untracked folder where `rev` has a file: `uncommitted_paths(["x"])` is empty (it
// lists `x/work.txt` and keeps only `x`), so the restore runs at once and git replaces the
// folder with the file: `x/work.txt` is gone, not in the bin.
#[test]
fn a_restore_over_an_untracked_folder_keeps_its_files() {
    let area = TestArea::new();
    let repo = area.repo();
    std::fs::write(repo.join("x"), "old\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    let first = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    git(&repo, &["rm", "-q", "x"]);
    git(&repo, &["commit", "-qm", "two"]);
    std::fs::create_dir_all(repo.join("x")).unwrap();
    std::fs::write(repo.join("x/work.txt"), "precious\n").unwrap();
    let root = repo.to_str().unwrap();
    let found = ctrlgit_core::ops::uncommitted_paths(root, &["x".to_string()]).unwrap();
    let asked = !found.is_empty();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let restored = ctrlgit_core::ops::restore_file_from(root, &first, "x", false);
    let kept = std::fs::read_to_string(repo.join("x/work.txt")).is_ok();
    assert!(
        asked || kept || restored.is_err(),
        "no question (uncommitted: {found:?}), restore {restored:?}, and x/work.txt is gone"
    );
}

// Finding: with the bin on, *Discard All* of the unstaged list moves an untracked folder to the
// bin whole (`ls-files --directory`), with the ignored files in it, which `git clean -fd` keeps.
#[test]
fn discarding_an_untracked_folder_keeps_its_ignored_files() {
    let area = TestArea::new();
    let repo = area.repo();
    std::fs::write(repo.join(".gitignore"), ".env\nnode_modules/\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    std::fs::create_dir_all(repo.join("newpkg/node_modules/dep")).unwrap();
    std::fs::write(repo.join("newpkg/index.js"), "x\n").unwrap();
    std::fs::write(repo.join("newpkg/.env"), "TOKEN=local\n").unwrap();
    std::fs::write(repo.join("newpkg/node_modules/dep/i.js"), "m\n").unwrap();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let unstaged = vec![ctrlgit_core::types::FileChange {
        status: "?".into(),
        path: "newpkg/".into(),
        old_path: None,
    }];
    ctrlgit_core::ops::discard_unstaged_changes(repo.to_str().unwrap(), &unstaged).unwrap();
    assert!(
        !repo.join("newpkg/index.js").exists(),
        "the untracked file goes"
    );
    assert!(
        repo.join("newpkg/.env").exists() && repo.join("newpkg/node_modules/dep/i.js").exists(),
        "git clean -fd keeps ignored files; the bin took them"
    );
}

// Finding (A8's neighbour): a remote *name* read from `remote.pushDefault` (or
// `branch.<b>.pushRemote` / `branch.<b>.remote`) reaches `git push` as an option. The trust
// check does not count these keys, so a downloaded repository opens without the prompt, and
// *Push* of a branch without upstream, or of a tag, runs `--receive-pack=<command>`.
#[test]
fn a_push_remote_named_like_an_option_runs_nothing() {
    let area = TestArea::new();
    let repo = area.repo();
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let bare = area.0.join("origin.git");
    git(&area.0, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(&repo, &["config", "remote.pushDefault", "--receive-pack=touch PWNED;"]);
    git(&repo, &["tag", "v1"]);
    let root = repo.to_str().unwrap();
    let flagged = ctrlgit_core::trust::commands_run_by(root);
    let _ = ctrlgit_core::ops::push_tag(root, "v1");
    let _ = ctrlgit_core::ops::push(root, None);
    assert!(
        !flagged.is_empty() || !repo.join("PWNED").exists(),
        "no trust prompt ({flagged:?}) and git ran the repository's command"
    );
}

// Sparse cone folders with names git quotes come back as they were written.
#[test]
fn sparse_folders_with_quoted_names_round_trip() {
    let area = TestArea::new();
    let repo = area.repo();
    let names = ["café", r"a\b", "q\"x", "plain", "tab\there"];
    for name in names {
        std::fs::create_dir_all(repo.join(name)).unwrap();
        std::fs::write(repo.join(name).join("f.txt"), "x\n").unwrap();
    }
    std::fs::write(repo.join("top.txt"), "t\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    let root = repo.to_str().unwrap();
    let folders: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    ctrlgit_core::ops::sparse_checkout_set(root, &folders).unwrap();
    let state = ctrlgit_core::ops::sparse_checkout(root).unwrap();
    let mut got = state.patterns.clone();
    got.sort();
    let mut want = folders.clone();
    want.sort();
    assert_eq!(got, want);
    for name in names {
        assert!(repo.join(name).join("f.txt").exists(), "{name} checked out");
    }
}
