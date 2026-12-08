//! The working tree's guard with a repository extension (`extensions.*`) CtrlGit does not know
//! (criterion 2 of the 1.0, `docs/reviews/PROPOSTA_CRITERI_1_0.md`): its question adds a line
//! saying the list of what goes may be incomplete, and never refuses; the user decides.
//!
//! What git does, checked with Git 2.35.8 and 2.56.0 (`read_repository_format` in `setup.c`):
//! at `core.repositoryFormatVersion` 1 an extension git does not know refuses every command
//! ("unknown repository extension found"); at version 0 git ignores it. So the line is said
//! only at version 1, where a git that knows the extension may store or read the repository in
//! a way CtrlGit does not foresee. No released git knows an extension CtrlGit does not, so the
//! tests stand for one with `extensions.noop-v1` (known to git since 2.28) taken out of what
//! CtrlGit knows ([`as_if_unknown`]). Tests never reach the system's bin: a folder of their own.

mod common;

use ctrlgit_core::git::extensions::as_if_unknown;
use ctrlgit_core::ops::{WorkingTreeAction, hard_reset_asked, working_tree_preview};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin's switch and its stand-in folder are one for the process: the tests take turns.
static BIN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

/// A repository with one commit (`a`, `b`) and the bin on, the tests' turn held.
struct Repo {
    root: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Repo {
    fn new() -> Self {
        let turn = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        ctrlgit_core::trash::set_discard_to_trash(true);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_unknown_extensions_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the repository");
        let root = ctrlgit_core::git::discover::canonical_path(&dir).expect("canonical");
        let repo = Self { root, _turn: turn };
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Tests"),
            ("user.email", "tests@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
            ("maintenance.auto", "false"),
            ("gc.auto", "0"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.write("a", "committed a\n");
        repo.write("b", "committed b\n");
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "first"]);
        repo
    }

    fn root(&self) -> &str {
        self.root.to_str().expect("UTF-8")
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.root)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn write(&self, path: &str, content: &str) {
        fs::write(self.root.join(path), content).expect("write a file");
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }

    /// Sets `key` in the repository's own configuration without git, which may refuse to run
    /// once it is there.
    fn set_config(&self, section: &str, key: &str, value: &str) {
        let config = self.root.join(".git").join("config");
        let mut text = fs::read_to_string(&config).expect("read the configuration");
        text.push_str(&format!("[{section}]\n\t{key} = {value}\n"));
        fs::write(&config, text).expect("write the configuration");
    }

    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fs::read_dir(&self.root)
            .expect("read the folder")
            .flatten()
            .filter(|entry| entry.file_name() != ".git")
            .map(|entry| {
                (
                    entry.file_name().to_string_lossy().into_owned(),
                    fs::read(entry.path()).unwrap_or_default(),
                )
            })
            .collect()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        ctrlgit_core::trash::set_discard_to_trash(false);
    }
}

fn bin_is_empty() -> bool {
    fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(true)
}

/// Some work no commit holds: `a` changed, `new` untracked.
fn work(repo: &Repo) {
    repo.write("a", "work on a\n");
    repo.write("new", "untracked\n");
}

const INCOMPLETE: &str = "what it says may be incomplete";

/// An extension git knows and CtrlGit does not, at version 1: the questions of *Discard All*
/// and of the Hard Reset name what goes as always, add the line, and are not refused; the reset
/// confirmed with that question runs.
#[test]
fn an_extension_ctrlgit_does_not_know_adds_a_line_to_the_question_and_refuses_nothing() {
    let repo = Repo::new();
    repo.git(&["config", "core.repositoryformatversion", "1"]);
    repo.git(&["config", "extensions.noop-v1", "true"]);
    work(&repo);
    let head = repo.git(&["rev-parse", "HEAD"]).trim().to_string();

    // Known to CtrlGit: no line.
    let known = working_tree_preview(repo.root(), &WorkingTreeAction::DiscardAll).expect("read");
    assert!(known.unknown_extensions.is_empty(), "{known:?}");
    assert!(
        !known.note().unwrap_or_default().contains(INCOMPLETE),
        "{known:?}"
    );

    as_if_unknown("noop-v1", || {
        // `git reset --hard` leaves untracked files: only *Discard All* deletes `new`.
        for (action, lost) in [
            (WorkingTreeAction::DiscardAll, vec!["a", "new"]),
            (
                WorkingTreeAction::HardReset {
                    commit: head.clone(),
                },
                vec!["a"],
            ),
        ] {
            let preview = working_tree_preview(repo.root(), &action).expect("read");
            assert_eq!(preview.refusal, None, "{action:?}: never refused");
            assert_eq!(
                preview.unknown_extensions,
                vec!["extensions.noop-v1".to_string()],
                "{action:?}"
            );
            assert_eq!(preview.lost, lost, "{action:?}");
            let note = preview.note().expect("a note");
            assert!(
                note.contains("'extensions.noop-v1'") && note.contains(INCOMPLETE),
                "{note}"
            );
        }
        // The stash's and the autostash's questions read the same line.
        let stash = ctrlgit_core::ops::stash_preview(repo.root(), false, "Nothing was stashed")
            .expect("read");
        assert_eq!(
            stash.unknown_extensions,
            vec!["extensions.noop-v1".to_string()]
        );
        let autostash =
            ctrlgit_core::ops::git_autostash_preview(repo.root(), None, "Nothing was pulled")
                .expect("read");
        assert_eq!(
            autostash.unknown_extensions,
            vec!["extensions.noop-v1".to_string()]
        );
        // A linked worktree: git reads the extensions from the common Git directory.
        let linked = repo.root.with_extension("linked");
        repo.git(&[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().expect("UTF-8"),
        ]);
        let in_linked = working_tree_preview(
            linked.to_str().expect("UTF-8"),
            &WorkingTreeAction::DiscardAll,
        )
        .expect("read");
        assert_eq!(
            in_linked.unknown_extensions,
            vec!["extensions.noop-v1".to_string()]
        );
        let _ = fs::remove_dir_all(&linked);
        repo.git(&["worktree", "prune"]);
        let shown = working_tree_preview(
            repo.root(),
            &WorkingTreeAction::HardReset {
                commit: head.clone(),
            },
        )
        .expect("read");
        hard_reset_asked(repo.root(), &head, &shown).expect("the user decided: it runs");
    });
    assert_eq!(repo.read("a").as_deref(), Some("committed a\n"));
    assert_eq!(repo.read("new").as_deref(), Some("untracked\n"));
    assert!(!bin_is_empty(), "what went is in the bin");
}

/// At version 0 git ignores an extension it does not know (since git 2.28 a new extension is
/// read only at version 1): what the guard foresees is what git does, and the question says
/// nothing more.
#[test]
fn an_unknown_extension_at_version_0_is_ignored_as_git_ignores_it() {
    let repo = Repo::new();
    repo.git(&["config", "core.repositoryformatversion", "0"]);
    repo.set_config("extensions", "ctrlgitNeverHeardOf", "true");
    work(&repo);
    // git runs: it ignores the extension.
    assert!(repo.git(&["status", "--porcelain"]).contains(" M a"));
    let preview = working_tree_preview(repo.root(), &WorkingTreeAction::DiscardAll).expect("read");
    assert!(preview.unknown_extensions.is_empty(), "{preview:?}");
    assert_eq!(preview.lost, vec!["a".to_string(), "new".to_string()]);
}

/// At version 1 an extension git does not know either refuses every git command: the question
/// can't be read, and the actions fail with nothing touched, nothing in the bin.
#[test]
fn an_extension_git_does_not_know_stops_git_and_nothing_is_touched() {
    let repo = Repo::new();
    work(&repo);
    let head = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    let before = repo.files();
    repo.git(&["config", "core.repositoryformatversion", "1"]);
    repo.set_config("extensions", "ctrlgitNeverHeardOf", "true");
    let mut status = common::git();
    status.args(["status"]).current_dir(&repo.root);
    let refused = status.output().expect("run git");
    assert!(
        !refused.status.success()
            && String::from_utf8_lossy(&refused.stderr).contains("unknown repository extension"),
        "git refuses: {}",
        String::from_utf8_lossy(&refused.stderr)
    );

    for action in [
        WorkingTreeAction::DiscardAll,
        WorkingTreeAction::HardReset {
            commit: head.clone(),
        },
    ] {
        match working_tree_preview(repo.root(), &action) {
            Err(_) => {}
            Ok(preview) => assert!(preview.refusal.is_some(), "{action:?}: {preview:?}"),
        }
    }
    assert!(ctrlgit_core::ops::discard_all(repo.root()).is_err());
    assert!(ctrlgit_core::ops::hard_reset(repo.root(), &head).is_err());
    assert_eq!(repo.files(), before, "nothing touched");
    assert!(bin_is_empty(), "nothing in the bin");
}

/// The extensions git 2.56 knows go as before: no line.
#[test]
fn the_extensions_git_knows_add_no_line() {
    let repo = Repo::new();
    repo.git(&["config", "core.repositoryformatversion", "1"]);
    for (key, value) in [
        ("extensions.worktreeConfig", "true"),
        ("extensions.noop-v1", "true"),
        ("extensions.preciousObjects", "true"),
        ("extensions.noop", "true"),
    ] {
        repo.git(&["config", key, value]);
    }
    work(&repo);
    let preview = working_tree_preview(repo.root(), &WorkingTreeAction::DiscardAll).expect("read");
    assert!(preview.unknown_extensions.is_empty(), "{preview:?}");
    assert!(
        !preview.note().unwrap_or_default().contains(INCOMPLETE),
        "{preview:?}"
    );
}
