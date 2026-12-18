//! Rewording the last commit while an operation is in progress (0.34 plan, decision D-B): only
//! at a rebase's `edit` stop of that commit, where git says "You can amend the commit now";
//! refused with the reason, and nothing changed, at every other stop. Before, CtrlGit amended
//! whatever HEAD was: at a rebase stopped on a conflict that is the commit before the step (here
//! a commit of `main`, rewritten inside the rebased branch), and during a revert the amend ended
//! the revert.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, run_interactive_rebase,
};
use ctrlgit_core::ops::{LastCommitReword, last_commit_reword, reword_commit};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// `base`; `main` changes `f` twice (`main1`, `main2`); `side` changes it from `base`.
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_reword_op_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create");
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            ("rerere.enabled", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.write_commit("f", "base\n", "base");
        repo.git(&["checkout", "-qb", "side"]);
        repo.write_commit("f", "side\n", "side");
        repo.git(&["checkout", "-q", "main"]);
        repo.write_commit("f", "main1\n", "main1");
        repo.write_commit("f", "main2\n", "main2");
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8")
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write_commit(&self, file: &str, content: &str, message: &str) {
        fs::write(self.0.join(file), content).expect("write");
        self.git(&["add", file]);
        self.git(&["commit", "-qm", message]);
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    /// `git` expected to stop (a conflict): its exit code is not checked.
    fn git_stops(&self, args: &[&str]) {
        let _ = common::git()
            .args(args)
            .current_dir(&self.0)
            .env("GIT_EDITOR", "true")
            .output()
            .expect("run git");
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    fn git_dir(&self) -> PathBuf {
        self.0.join(".git")
    }

    /// Rewording the last commit is refused with `why` in its message, and nothing moves.
    fn refuses(&self, why: &str) {
        let head = self.head();
        let message = self.git(&["log", "-1", "--format=%B"]);
        let refusal = last_commit_reword(self.root()).expect_err("refused");
        assert!(
            matches!(refusal, AppError::Refused(_)) && refusal.to_string().contains(why),
            "{refusal}"
        );
        let error = reword_commit(self.root(), &head, "new message").expect_err("refused");
        assert!(error.to_string().contains(why), "{error}");
        assert!(
            error.to_string().contains("nothing was reworded"),
            "{error}"
        );
        assert_eq!(self.head(), head, "HEAD did not move");
        assert_eq!(self.git(&["log", "-1", "--format=%B"]), message);
    }
}

#[test]
fn commit_reword__the_last_commit_at_a_rebase_s_edit_stop_is_reworded_and_kept_by_continue() {
    let repo = Repo::new("edit");
    let main1 = repo.git(&["rev-parse", "HEAD~1"]);
    let main2 = repo.head();
    let base = repo.git(&["rev-parse", "HEAD~2"]);
    let step = |hash: &str, action| PlanStep {
        hash: hash.to_string(),
        action,
        message: None,
        exec: None,
    };
    let outcome = run_interactive_rebase(
        repo.root(),
        &RebaseTarget::Branch { base: Some(base) },
        &[
            step(&main1, RebaseAction::Edit),
            step(&main2, RebaseAction::Pick),
        ],
    )
    .expect("stops to edit");
    assert!(
        matches!(outcome, RebaseOutcome::StoppedToEdit(_)),
        "{outcome:?}"
    );
    assert_eq!(
        last_commit_reword(repo.root()).expect("allowed"),
        LastCommitReword::AtEditStop
    );
    reword_commit(repo.root(), &repo.head(), "main1 first").expect("reworded");
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "main1 first");

    // An amend at the stop (git leaves `rebase-merge/amend` naming the commit before it) keeps
    // the commit the one being edited, as for git: reworded again, after a file amended in too.
    reword_commit(repo.root(), &repo.head(), "main1 second").expect("reworded again");
    fs::write(repo.path().join("added"), "added\n").expect("write");
    repo.git(&["add", "added"]);
    repo.git(&["commit", "-q", "--amend", "--no-edit"]);
    assert_eq!(
        last_commit_reword(repo.root()).expect("still allowed"),
        LastCommitReword::AtEditStop
    );
    reword_commit(repo.root(), &repo.head(), "main1 reworded").expect("reworded a third time");

    // Split (`reset HEAD^`): HEAD is the commit before, which the rebase did not stop at.
    let edited = repo.head();
    repo.git(&["reset", "-q", "HEAD^"]);
    repo.refuses("is not stopped at an 'edit'");
    repo.git(&["reset", "-q", &edited]);

    repo.git(&["-c", "core.editor=true", "rebase", "--continue"]);
    assert_eq!(
        repo.git(&["log", "--format=%s", "-3"]),
        "main2\nmain1 reworded\nbase"
    );
    assert_eq!(
        repo.git(&["show", "-s", "--format=%B", "HEAD~1"]).trim(),
        "main1 reworded"
    );
    assert!(repo.path().join("added").is_file());
}

#[test]
fn commit_reword__the_last_commit_is_refused_at_every_other_stop_and_nothing_moves() {
    // A rebase stopped on a conflict, resolved and staged: HEAD is `main2`, a commit of `main`.
    let repo = Repo::new("conflict");
    repo.git(&["checkout", "-q", "side"]);
    repo.git_stops(&["rebase", "main"]);
    assert!(repo.git_dir().join("rebase-merge").is_dir());
    fs::write(repo.path().join("f"), "resolved\n").expect("write");
    repo.git(&["add", "f"]);
    repo.refuses("is not stopped at an 'edit'");
    repo.git(&["rebase", "--abort"]);

    // A `break`: HEAD is a commit the rebase did not stop to edit.
    repo.git(&["checkout", "-q", "main"]);
    let output = common::git()
        .args(["rebase", "-i", "HEAD~1"])
        .current_dir(repo.path())
        .env(
            "GIT_SEQUENCE_EDITOR",
            // No `sed -i`: macOS's takes another argument.
            "add_break() { printf 'break\\n' | cat - \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"; }; add_break",
        )
        .output()
        .expect("run git");
    assert!(output.status.success(), "{output:?}");
    assert!(repo.git_dir().join("rebase-merge").is_dir());
    repo.refuses("is not stopped at an 'edit'");
    repo.git(&["rebase", "--abort"]);

    // A cherry-pick, a merge and a revert stopped on a conflict.
    repo.git_stops(&["cherry-pick", "side"]);
    assert!(repo.git_dir().join("CHERRY_PICK_HEAD").is_file());
    repo.refuses("A cherry-pick is in progress");
    repo.git(&["cherry-pick", "--abort"]);

    repo.git_stops(&["merge", "side"]);
    assert!(repo.git_dir().join("MERGE_HEAD").is_file());
    repo.refuses("A merge is in progress");
    repo.git(&["merge", "--abort"]);

    repo.git_stops(&["revert", "--no-edit", "HEAD~1"]);
    assert!(repo.git_dir().join("REVERT_HEAD").is_file());
    repo.refuses("A revert is in progress");
    assert!(
        repo.git_dir().join("REVERT_HEAD").is_file(),
        "the revert is still there"
    );
    repo.git(&["revert", "--abort"]);

    // A bisect.
    repo.git(&["bisect", "start", "HEAD", "HEAD~2"]);
    repo.refuses("A bisect is in progress");
    repo.git(&["bisect", "reset"]);

    // Nothing in progress: the message changes.
    assert_eq!(
        last_commit_reword(repo.root()).expect("allowed"),
        LastCommitReword::Plain
    );
    reword_commit(repo.root(), &repo.head(), "main2 reworded").expect("reworded");
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "main2 reworded");
}
