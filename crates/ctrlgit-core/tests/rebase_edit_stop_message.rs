//! The message typed in the panel at an `edit` stop of a rebase (`operation.continue-operation`).
//! At an `edit` git has already made the commit; `git rebase --continue` uses
//! `rebase-merge/message` only when something is staged, so with nothing staged a message changed
//! in the panel was lost, and the commit kept its old one (found 2026-12-06 with the fix of I2;
//! `docs/ROADMAP.md`). Continue now amends the message first, as `git commit --amend` at the stop
//! would (git says "You can amend the commit now"), keeping the author and the tree.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, run_interactive_rebase,
};
use ctrlgit_core::ops::{continue_operation, continue_operation_without_hooks, operation_detail};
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
    /// `root`, then `feature` by another author at a fixed date, then `later`; stopped to edit
    /// `feature` by CtrlGit's interactive rebase.
    fn stopped_at_feature(name: &str) -> Self {
        Self::stopped_at(name, "feature", &[])
    }

    /// [`Repo::stopped_at_feature`] with `subject` for `feature` and `settings` given to the
    /// repository before its commits.
    fn stopped_at(name: &str, subject: &str, settings: &[(&str, &str)]) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_edit_stop_{name}_{}_{nanos}_{}",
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
        ] {
            repo.git(&["config", key, value]);
        }
        for (key, value) in settings {
            repo.git(&["config", key, value]);
        }
        repo.commit("a.txt", "root");
        fs::write(repo.0.join("b.txt"), "b\n").expect("write");
        repo.git(&["add", "b.txt"]);
        repo.git(&[
            "-c",
            "user.name=Ada",
            "-c",
            "user.email=ada@example.invalid",
            "commit",
            "-qm",
            subject,
            "--date=2001-02-03T04:05:06Z",
        ]);
        let feature = repo.git(&["rev-parse", "HEAD"]);
        repo.commit("c.txt", "later");
        let later = repo.git(&["rev-parse", "HEAD"]);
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
                step(&feature, RebaseAction::Edit),
                step(&later, RebaseAction::Pick),
            ],
        )
        .expect("stops to edit");
        assert!(
            matches!(outcome, RebaseOutcome::StoppedToEdit(_)),
            "{outcome:?}"
        );
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8")
    }

    fn commit(&self, file: &str, message: &str) {
        fs::write(self.0.join(file), format!("{file}\n")).expect("write");
        self.git(&["add", file]);
        self.git(&["commit", "-qm", message]);
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.0, args)
    }

    fn in_progress(&self) -> Option<String> {
        ctrlgit_core::git::gitdir::detect_operation(&self.0)
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Nothing staged at the `edit` stop and the message changed in the panel: the commit takes it,
/// keeps its author, date and tree, and the rebase goes on.
#[test]
fn operation_continue_operation__a_message_changed_at_an_edit_stop_with_nothing_staged_is_kept() {
    let repo = Repo::stopped_at_feature("changed");
    let detail = operation_detail(repo.root(), "rebase").expect("the panel's detail");
    assert_eq!(detail.message.as_deref().map(str::trim), Some("feature"));
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);

    continue_operation(repo.root(), "rebase", Some("feature, reworded\n\n#12 kept"))
        .expect("continue");
    assert_eq!(repo.in_progress(), None);
    assert_eq!(
        repo.git(&["log", "-1", "--format=%B", "HEAD~1"]),
        "feature, reworded\n\n#12 kept"
    );
    assert_eq!(repo.git(&["log", "-1", "--format=%s", "HEAD"]), "later");
    assert_eq!(
        repo.git(&["log", "-1", "--format=%an <%ae> %at", "HEAD~1"]),
        "Ada <ada@example.invalid> 981173106"
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD~1^{tree}"]), tree);
}

/// The message left as it was: nothing is amended, the commit keeps its id.
#[test]
fn operation_continue_operation__an_edit_stop_with_its_message_unchanged_keeps_the_commit() {
    let repo = Repo::stopped_at_feature("unchanged");
    let stopped = repo.git(&["rev-parse", "HEAD"]);
    continue_operation(repo.root(), "rebase", Some("feature")).expect("continue");
    assert_eq!(repo.in_progress(), None);
    assert_eq!(repo.git(&["rev-parse", "HEAD~1"]), stopped);
}

/// The message left as it was, with settings that change what `git log` prints: a log in
/// another encoding (`i18n.logOutputEncoding`) and the signature's check before the message
/// (`log.showSignature`, a signed commit). Read as git printed it, the message differed from
/// itself, and the commit nobody touched was written again, its id new and its signature lost
/// (review of the 0.34, minor 8).
#[test]
fn operation_continue_operation__an_edit_stop_with_its_message_unchanged_keeps_the_commit_whatever_the_log_prints()
 {
    let latin = Repo::stopped_at(
        "latin",
        "fonctionnalité",
        &[("i18n.logOutputEncoding", "ISO-8859-1")],
    );
    let stopped = latin.git(&["rev-parse", "HEAD"]);
    continue_operation(latin.root(), "rebase", Some("fonctionnalité")).expect("continue");
    assert_eq!(latin.in_progress(), None);
    assert_eq!(
        latin.git(&["rev-parse", "HEAD~1"]),
        stopped,
        "the commit kept"
    );

    let keys = std::env::temp_dir().join(format!(
        "ctrlgit_edit_stop_key_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&keys).expect("create");
    let key = keys.join("key");
    if !common::make_ssh_key(&key) {
        let _ = fs::remove_dir_all(&keys);
        return;
    }
    let public = fs::read_to_string(keys.join("key.pub")).expect("the public key");
    let allowed = keys.join("allowed");
    fs::write(&allowed, format!("test@example.invalid {public}")).expect("write");
    let (key, allowed) = (key.to_string_lossy(), allowed.to_string_lossy());
    let signed = Repo::stopped_at(
        "signed",
        "feature",
        &[
            ("gpg.format", "ssh"),
            ("user.signingkey", key.as_ref()),
            ("gpg.ssh.allowedSignersFile", allowed.as_ref()),
            ("commit.gpgsign", "true"),
            ("log.showSignature", "true"),
        ],
    );
    let stopped = signed.git(&["rev-parse", "HEAD"]);
    assert!(
        signed
            .git(&["cat-file", "commit", "HEAD"])
            .contains("gpgsig"),
        "signed"
    );
    continue_operation(signed.root(), "rebase", Some("feature")).expect("continue");
    assert_eq!(signed.in_progress(), None);
    assert_eq!(
        signed.git(&["rev-parse", "HEAD~1"]),
        stopped,
        "the commit kept"
    );
    let _ = fs::remove_dir_all(&keys);
}

/// Changes not staged at the stop: git refuses to continue. The commit used to be renamed first,
/// so the message edited again after the refusal was lost (HEAD was no longer the commit the
/// `edit` made). Now nothing is amended until git can go on.
#[test]
fn operation_continue_operation__changes_not_staged_at_an_edit_stop_leave_the_commit_until_git_goes_on()
 {
    let repo = Repo::stopped_at_feature("unstaged");
    let stopped = repo.git(&["rev-parse", "HEAD"]);
    fs::write(repo.0.join("b.txt"), "b\nnot staged\n").expect("write");

    continue_operation(repo.root(), "rebase", Some("feature, reworded"))
        .expect_err("git refuses changes not staged");
    assert_eq!(repo.in_progress().as_deref(), Some("rebase"));
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), stopped, "not renamed yet");

    repo.git(&["checkout", "--", "b.txt"]);
    continue_operation(repo.root(), "rebase", Some("feature, reworded again")).expect("continue");
    assert_eq!(repo.in_progress(), None);
    assert_eq!(
        repo.git(&["log", "-1", "--format=%B", "HEAD~1"]),
        "feature, reworded again"
    );
}

/// A `prepare-commit-msg` hook that refuses the message changed at the stop (the one hook a rebase
/// continued and CtrlGit's rewords run) stops the continue as git's own continue says it, the
/// stop as it was; *Continue without hooks* then takes it.
#[test]
fn operation_continue_operation__a_hook_that_refuses_a_message_changed_at_an_edit_stop_leaves_the_stop()
 {
    let repo = Repo::stopped_at_feature("hook");
    let stopped = repo.git(&["rev-parse", "HEAD"]);
    let hook = repo.0.join(".git").join("hooks").join("prepare-commit-msg");
    let script = "#!/bin/sh\necho 'no issue id' >&2\nexit 1\n";
    #[cfg(unix)]
    common::write_executable(&hook, script);
    #[cfg(not(unix))]
    fs::write(&hook, script).expect("write the hook");

    let message = continue_operation(repo.root(), "rebase", Some("feature, reworded"))
        .expect_err("the hook refuses it")
        .to_string();
    assert!(
        message.contains("could not commit staged changes"),
        "told as git's continue tells it, which the hook's note knows: {message}"
    );
    assert_eq!(repo.in_progress().as_deref(), Some("rebase"));
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), stopped);

    continue_operation_without_hooks(repo.root(), "rebase", Some("feature, reworded"))
        .expect("continue without hooks");
    assert_eq!(repo.in_progress(), None);
    assert_eq!(
        repo.git(&["log", "-1", "--format=%B", "HEAD~1"]),
        "feature, reworded"
    );
}
