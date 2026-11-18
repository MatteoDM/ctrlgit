//! Exploratory tests of the 2026-11-18 review (reviewer `gitsem`): git semantics of the actions
//! new or changed since `a5881d7`. A failing test here reproduces a finding.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_flows_gitsem_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let root = ctrlgit_core::git::discover::canonical_path(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "T"]);
        git(&root, &["config", "user.email", "t@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        Self(root)
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }
    fn write(&self, path: &str, content: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Finding: *Discard all* of the Unstaged list bins an untracked folder whole
/// (`ls-files --directory`), with the ignored files inside it that `git clean -fd` keeps: they
/// leave the working tree although git would not have touched them.
#[test]
fn discard_all_unstaged_leaves_the_ignored_files_of_an_untracked_folder_as_git_clean_does() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = Repo::new();
    repo.write(".gitignore", "node_modules/\n.env\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo.write("newpkg-gs1/index.js", "new\n");
    repo.write("newpkg-gs1/.env", "SECRET=1\n");
    repo.write("newpkg-gs1/node_modules/x/m.js", "dep\n");

    let unstaged = vec![ctrlgit_core::types::FileChange {
        status: "?".into(),
        path: "newpkg-gs1/index.js".into(),
        old_path: None,
    }];
    ctrlgit_core::ops::discard_unstaged_changes(repo.root(), &unstaged)
        .expect("discard all of the unstaged list");

    // `git clean -fd` removes index.js and keeps the ignored files.
    assert!(!repo.path().join("newpkg-gs1/index.js").exists());
    assert!(
        repo.path().join("newpkg-gs1/.env").exists(),
        "git clean -fd keeps an ignored file of an untracked folder"
    );
    assert!(
        repo.path().join("newpkg-gs1/node_modules/x/m.js").exists(),
        "git clean -fd keeps an ignored folder of an untracked folder"
    );
}

/// Same through the graph's *Discard all changes...* (`ops::discard_all`).
#[test]
fn discard_all_leaves_the_ignored_files_of_an_untracked_folder_as_git_clean_does() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = Repo::new();
    repo.write(".gitignore", "node_modules/\n.env\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo.write("newpkg-gs2/index.js", "new\n");
    repo.write("newpkg-gs2/.env", "SECRET=1\n");

    ctrlgit_core::ops::discard_all(repo.root()).expect("discard all");

    assert!(!repo.path().join("newpkg-gs2/index.js").exists());
    assert!(
        repo.path().join("newpkg-gs2/.env").exists(),
        "git clean -fd keeps an ignored file of an untracked folder"
    );
}

/// Finding: with `diff.tool` a terminal tool and `diff.guitool` a windowed one (the usual
/// set-up for a terminal and a GUI), `git difftool --gui` (or `difftool.guiDefault`) opens the
/// GUI tool; CtrlGit refuses, saying git's tool runs in a terminal.
#[test]
fn the_diff_tool_follows_diff_guitool_as_git_difftool_gui_does() {
    let repo = Repo::new();
    git(repo.path(), &["config", "diff.tool", "vimdiff"]);
    git(repo.path(), &["config", "diff.guitool", "mygui"]);
    git(repo.path(), &["config", "difftool.mygui.cmd", "true"]);
    let tool = ctrlgit_core::difftool::resolve_diff_tool(repo.root(), "");
    assert!(
        tool.is_ok(),
        "git difftool --gui would open 'mygui': {tool:?}"
    );
}

/// Finding: *Open in Diff Tool* in Compare against the Working Tree passes the label
/// "Working Tree" to `git difftool` as a revision.
#[test]
fn a_comparison_with_the_working_tree_is_not_given_to_git_as_a_revision() {
    let repo = Repo::new();
    repo.write("a.txt", "one\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "one"]);
    let head = git(repo.path(), &["rev-parse", "HEAD"]).trim().to_string();
    let tool = ctrlgit_core::difftool::DiffTool::Git {
        tool: "x".into(),
        key: "diff.tool",
    };
    let args = ctrlgit_core::difftool::diff_tool_arguments(
        &tool,
        &ctrlgit_core::difftool::DiffToolRange::Between {
            from: Some(head),
            to: ctrlgit_core::ops::WORKING_TREE.to_string(),
        },
        &["a.txt".to_string()],
        false,
    )
    .unwrap();
    assert!(
        !args
            .iter()
            .any(|arg| arg == ctrlgit_core::ops::WORKING_TREE),
        "{args:?}"
    );
}

/// Checked: the folders of a cone with `"`, `\` and a non-ASCII name go to
/// git and come back as they are (third review M11, M35).
#[cfg(unix)]
#[test]
fn cone_folders_with_odd_names_round_trip_through_git() {
    let repo = Repo::new();
    let names = ["a\"b", "c\\d", "café"];
    for name in names {
        repo.write(&format!("{name}/f.txt"), "x\n");
    }
    repo.write("other/f.txt", "x\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    let folders: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    ctrlgit_core::ops::sparse_checkout_set(repo.root(), &folders).expect("set");
    for name in names {
        assert!(repo.path().join(name).join("f.txt").exists(), "{name}");
    }
    assert!(!repo.path().join("other").exists());
    let state = ctrlgit_core::ops::sparse_checkout(repo.root()).expect("read");
    let mut got = state.patterns.clone();
    got.sort();
    let mut want = folders.clone();
    want.sort();
    assert_eq!(got, want);
}
