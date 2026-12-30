//! A repository whose references are in a reftable (`git init --ref-format=reftable`,
//! `git refs migrate`): git reads them, never the files, where nothing of them is. In process
//! gitoxide opened it and answered "there is none" (FORMATS-1, STASHSAVE-1, STASHAPPLY-2, REFS-6), and
//! its `HEAD` file always names the branch `.invalid` (FORMATS-9, UNDO-8). Each case is compared with
//! the same one in a repository that keeps them in files.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::ops::{self, WorkingTreeAction};
use ctrlgit_core::repo::{RefreshOutcome, assemble_repo_state, refresh_repo_state};
use ctrlgit_core::types::RepoState;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

const FORMATS: [&str; 2] = ["files", "reftable"];

struct Area(PathBuf);

impl Area {
    /// `None` with a git that has no reftable (before 2.45).
    fn new(name: &str) -> Option<Self> {
        let area = std::env::temp_dir().join(format!(
            "ctrlgit_reftable_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&area).expect("create a folder");
        let area = Self(ctrlgit_core::git::discover::canonical_path(&area).expect("its path"));
        let known = common::git()
            .args(["init", "-q", "--ref-format=reftable", "probe"])
            .current_dir(&area.0)
            .output()
            .expect("run git")
            .status
            .success();
        if !known {
            eprintln!("this git has no reftable");
            return None;
        }
        Some(area)
    }

    fn init(&self, name: &str, format: &str) -> PathBuf {
        let root = self.0.join(name);
        git(
            &self.0,
            &[
                "init",
                "-q",
                "-b",
                "main",
                &format!("--ref-format={format}"),
                name,
            ],
        );
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        git(&root, &["config", "maintenance.auto", "false"]);
        root
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let done = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

fn commit(root: &Path, file: &str, text: &str, message: &str) {
    fs::write(root.join(file), text).expect("write a file");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

fn at(root: &Path) -> &str {
    root.to_str().expect("a UTF-8 path")
}

fn state(root: &Path) -> RepoState {
    assemble_repo_state(at(root), 100, None, None, &CtrlGitConfig::default()).expect("the state")
}

#[test]
fn repo_refresh__a_reftable_repository_shows_what_git_has() {
    let Some(area) = Area::new("shown") else {
        return;
    };
    let _reads = common::in_process_reads();
    for format in FORMATS {
        let root = area.init(format, format);
        let new = state(&root);
        assert_eq!(new.unread, [], "{format}: before the first commit");
        assert!(new.rows.is_empty() && new.head.is_none(), "{format}");
        assert_eq!(new.branch.as_deref(), Some("main"), "{format}");
        commit(&root, "a.txt", "one\n", "first");
        git(&root, &["branch", "topic"]);
        git(&root, &["tag", "v1"]);
        commit(&root, "a.txt", "two\n", "second");
        fs::write(root.join("a.txt"), "three\n").unwrap();
        git(&root, &["stash", "push", "-q"]);
        let read = state(&root);
        assert_eq!(read.unread, [], "{format}");
        assert_eq!(read.rows.len(), 3, "{format}: two commits and the stash");
        assert_eq!(read.stashes.len(), 1, "{format}");
        assert_eq!(read.branches.len(), 2, "{format}");
        assert_eq!(read.tags.len(), 1, "{format}");
        assert_eq!(read.branch.as_deref(), Some("main"), "{format}");
        // The branch the worktree list of a linked one names, read from its own table.
        git(&root, &["worktree", "add", "-q", "../linked", "topic"]);
        let linked = area.0.join("linked");
        assert_eq!(state(&linked).branch.as_deref(), Some("topic"), "{format}");
        assert_eq!(
            ctrlgit_core::git::gitdir::read_head_branch(&linked).as_deref(),
            Some("topic"),
            "{format}"
        );
        git(&root, &["worktree", "remove", "--force", "../linked"]);
    }
}

/// What is done in a terminal shows on the next tick: no file of `refs/` tells it there.
#[test]
fn repo_refresh__a_commit_from_a_terminal_shows_in_a_reftable_repository() {
    let Some(area) = Area::new("tick") else {
        return;
    };
    let _reads = common::in_process_reads();
    for format in FORMATS {
        let root = area.init(format, format);
        commit(&root, "a.txt", "one\n", "first");
        let config = CtrlGitConfig::default();
        let refresh =
            |cursor| refresh_repo_state(at(&root), 100, None, None, &config, cursor).unwrap();
        let (_, cursor) = refresh(None);
        let (outcome, cursor) = refresh(Some(&cursor));
        assert!(matches!(outcome, RefreshOutcome::Unchanged), "{format}");
        git(&root, &["commit", "-q", "--allow-empty", "-m", "second"]);
        let (outcome, _) = refresh(Some(&cursor));
        let RefreshOutcome::Full(state) = outcome else {
            panic!("{format}: the commit is not seen: {outcome:?}");
        };
        assert_eq!(state.rows.len(), 2, "{format}");
    }
}

#[test]
fn stash_save__in_a_reftable_repository_is_done_and_listed() {
    let Some(area) = Area::new("stash") else {
        return;
    };
    let _reads = common::in_process_reads();
    for format in FORMATS {
        let root = area.init(format, format);
        commit(&root, "a.txt", "one\n", "first");
        fs::write(root.join("a.txt"), "mine\n").unwrap();
        ops::stash_push(at(&root), None, false, None).unwrap_or_else(|e| panic!("{format}: {e}"));
        assert_eq!(state(&root).stashes.len(), 1, "{format}");
        ops::stash_pop(at(&root), "stash@{0}").expect(format);
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "mine\n");
        assert_eq!(state(&root).stashes.len(), 0, "{format}");
    }
}

/// A remote branch is checked out as a local branch that follows it, not with `HEAD` on its commit;
/// and a branch beside a tag of its name is the one merged.
#[test]
fn branch_checkout__a_remote_branch_of_a_reftable_repository_makes_its_local_branch() {
    let Some(area) = Area::new("checkout") else {
        return;
    };
    let _reads = common::in_process_reads();
    for format in FORMATS {
        let remote = area.init(&format!("remote-{format}"), "files");
        commit(&remote, "a.txt", "one\n", "first");
        git(&remote, &["checkout", "-q", "-b", "feat"]);
        commit(&remote, "feat.txt", "new\n", "on feat");
        git(&remote, &["checkout", "-q", "main"]);
        let root = area.init(format, format);
        git(&root, &["remote", "add", "origin", at(&remote)]);
        git(&root, &["fetch", "-q", "origin"]);
        git(&root, &["reset", "-q", "--hard", "origin/main"]);
        ops::checkout(at(&root), "origin/feat").expect(format);
        assert_eq!(
            git(&root, &["branch", "--show-current"]),
            "feat",
            "{format}"
        );
        git(&root, &["checkout", "-q", "main"]);
        git(&root, &["tag", "feat", "main"]);
        ops::merge(at(&root), "feat").expect(format);
        assert!(
            root.join("feat.txt").exists(),
            "{format}: the tag was merged"
        );
    }
}

/// `CHERRY_PICK_HEAD` and `REVERT_HEAD` are in the table, not in a file: the operation stopped was not
/// seen, and *Undo* moved the branch under it (UNDO-8).
#[test]
fn undo_undo__refuses_during_a_revert_or_a_cherry_pick_in_a_reftable_repository() {
    let Some(area) = Area::new("operation") else {
        return;
    };
    let _reads = common::in_process_reads();
    for format in FORMATS {
        for operation in ["revert", "cherry-pick"] {
            let root = area.init(&format!("{format}-{operation}"), format);
            commit(&root, "a.txt", "one\n", "first");
            commit(&root, "a.txt", "two\n", "second");
            commit(&root, "a.txt", "three\n", "third");
            let config = CtrlGitConfig::default();
            let refresh =
                |cursor| refresh_repo_state(at(&root), 100, None, None, &config, cursor).unwrap();
            let (_, cursor) = refresh(None);
            let stopped = common::git()
                .args([operation, "HEAD~1"])
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(!stopped.status.success(), "{format}: stops at a conflict");
            let seen = match refresh(Some(&cursor)).0 {
                RefreshOutcome::Full(state) => state.operation,
                RefreshOutcome::Working(snapshot) => snapshot.operation,
                other => panic!("{format} {operation}: {other:?}"),
            };
            assert_eq!(seen.as_deref(), Some(operation), "{format}");
            fs::write(root.join("a.txt"), "resolved\n").unwrap();
            git(&root, &["add", "a.txt"]);
            let head = git(&root, &["rev-parse", "HEAD"]);
            let error = ops::undo(at(&root)).expect_err(format).to_string();
            assert!(error.contains(operation), "{format}: {error}");
            assert_eq!(git(&root, &["rev-parse", "HEAD"]), head, "{format}");
            git(&root, &[operation, "--abort"]);
            assert_eq!(state(&root).operation, None, "{format}: aborted");
        }
    }
}

/// A repository with the submodule `mod`, in `format`, whose `HEAD` is on a commit no branch has.
fn with_a_commit_on_no_branch(area: &Area, format: &str) -> (PathBuf, String) {
    let library = area.init(&format!("lib-{format}"), "files");
    commit(&library, "lib.txt", "one\n", "first");
    let root = area.init(&format!("top-{format}"), "files");
    commit(&root, "a.txt", "one\n", "first");
    git(
        &root,
        &[
            "submodule",
            "add",
            "-q",
            &format!("--ref-format={format}"),
            at(&library),
            "mod",
        ],
    );
    git(&root, &["commit", "-q", "-m", "a submodule"]);
    let sub = root.join("mod");
    git(&sub, &["config", "user.name", "Test"]);
    git(&sub, &["config", "user.email", "test@example.invalid"]);
    git(&sub, &["checkout", "-q", "--detach"]);
    commit(&sub, "mine.txt", "mine\n", "on no branch");
    let id = git(&sub, &["rev-parse", "HEAD"]);
    (root, id)
}

/// The submodule stays at its commit, as with references in files, and the dialog counts it
/// (FORMATS-9): it said the branch `.invalid` kept it.
#[test]
fn changes_discard_all__keeps_a_reftable_submodule_with_a_commit_on_no_branch() {
    let Some(area) = Area::new("submodule") else {
        return;
    };
    let _reads = common::in_process_reads();
    for format in FORMATS {
        let (root, id) = with_a_commit_on_no_branch(&area, format);
        let shown = ops::submodule_discard_preview(at(&root), "mod").expect(format);
        assert_eq!(shown.branch, None, "{format}");
        assert_eq!(shown.unreachable_commits, 1, "{format}");
        fs::write(root.join("a.txt"), "changed\n").unwrap();
        let shown =
            ops::working_tree_preview(at(&root), &WorkingTreeAction::DiscardAll).expect(format);
        let _ = ops::discard_all_asked(at(&root), &shown);
        assert_eq!(
            git(&root.join("mod"), &["rev-parse", "HEAD"]),
            id,
            "{format}: the submodule left the commit"
        );
        let state = state(&root);
        assert_eq!(state.submodules.len(), 1, "{format}");
        assert_eq!(state.submodules[0].head.as_deref(), Some(id.as_str()));
        assert_ne!(state.submodules[0].head_branch.as_deref(), Some(".invalid"));
    }
}

/// Half an index, from which git lists deletions that never were with exit code 0: said, whatever keeps
/// the references.
#[test]
fn repo_refresh__a_cut_index_of_a_reftable_repository_lists_no_false_deletion() {
    let Some(area) = Area::new("cut") else {
        return;
    };
    let _reads = common::in_process_reads();
    for format in FORMATS {
        let root = area.init(format, format);
        for n in 0..6 {
            fs::write(root.join(format!("f{n}.txt")), "text\n").unwrap();
        }
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "first"]);
        let index = fs::read(root.join(".git/index")).unwrap();
        // Where git stops with an error and where it does not depends on the cut.
        for cut in (40..index.len()).step_by(24) {
            fs::write(root.join(".git/index"), &index[..cut]).unwrap();
            let read = state(&root);
            assert!(read.working.staged.is_empty(), "{format}, {cut} bytes");
            let part = ctrlgit_core::types::RepoPart::Changes;
            let why = &read.unread(part).expect(format).why;
            assert!(why.contains("damaged"), "{format}, {cut} bytes: {why}");
        }
    }
}

/// The push names the submodule commits no remote has.
#[test]
fn submodule_push_first__a_reftable_repository_is_checked_too() {
    let Some(area) = Area::new("push") else {
        return;
    };
    let _reads = common::in_process_reads();
    for format in FORMATS {
        let library = area.init(&format!("lib-{format}"), "files");
        commit(&library, "lib.txt", "one\n", "first");
        let bare = area.0.join(format!("bare-{format}"));
        git(&area.0, &["init", "-q", "--bare", "-b", "main", at(&bare)]);
        let root = area.init(&format!("top-{format}"), format);
        git(&root, &["submodule", "add", "-q", at(&library), "mod"]);
        git(&root, &["commit", "-q", "-m", "first"]);
        git(&root, &["remote", "add", "origin", at(&bare)]);
        git(&root, &["push", "-q", "-u", "origin", "main"]);
        let sub = root.join("mod");
        git(&sub, &["config", "user.name", "Test"]);
        git(&sub, &["config", "user.email", "test@example.invalid"]);
        git(&sub, &["commit", "-q", "--allow-empty", "-m", "inside"]);
        git(&root, &["commit", "-q", "-a", "-m", "records it"]);
        let named = ops::unpushed_submodules(at(&root), None, None).expect(format);
        assert_eq!(named.len(), 1, "{format}");
    }
}
