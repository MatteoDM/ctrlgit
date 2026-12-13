//! A rebase step git put back on its todo list (`operation.continue-operation`): before 2.56 git
//! reschedules a pick whose commit a hook refused, with its changes staged, and CtrlGit's continue
//! makes it the stop git 2.56 makes of it. Never a step git did not reschedule that way: a pick of
//! the same commit after a conflict stop, or a pick git could not start (counter-review of 0.32
//! phase 7). Run with every git of `scripts/test-guard-with-git.sh`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use std::path::{Path, PathBuf};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_rescheduled_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.write("f", "base\n");
        repo.git(&["add", "f"]);
        repo.git(&["commit", "-q", "-m", "base"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.0.join(path), text).unwrap();
    }

    /// `git <args>`; a failure is returned, not a panic (a rebase that stops).
    fn try_git(&self, args: &[&str]) -> Result<String, String> {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("start git");
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if output.status.success() {
            Ok(text)
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }

    fn git(&self, args: &[&str]) -> String {
        self.try_git(args)
            .unwrap_or_else(|error| panic!("git {args:?}: {error}"))
    }

    /// `git rebase -i main` with `todo` as its todo list.
    fn rebase_with_todo(&self, todo: &str) -> Result<String, String> {
        let file = self.0.join(".git").join("ctrlgit-test-todo");
        std::fs::write(&file, todo).unwrap();
        let editor = format!("cp '{}'", file.display().to_string().replace('\\', "/"));
        self.try_git(&[
            "-c",
            &format!("sequence.editor={editor}"),
            "rebase",
            "-i",
            "main",
        ])
    }

    fn hook(&self, name: &str, body: &str) {
        let path = self.0.join(".git/hooks").join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn todo(&self) -> String {
        std::fs::read_to_string(Path::new(&self.0).join(".git/rebase-merge/git-rebase-todo"))
            .unwrap_or_default()
    }

    fn in_rebase(&self) -> bool {
        self.0.join(".git/rebase-merge").exists()
    }
}

/// `pick A` twice, the first stopped by a conflict and resolved: continuing goes on to the second
/// pick, as git does (a commit hook in the repository, as when a hook refused a step).
#[test]
fn operation_continue_operation__keeps_a_second_pick_of_the_commit_stopped_on() {
    let repo = Repo::new("dup");
    repo.git(&["switch", "-q", "-c", "topic"]);
    repo.write("f", "topic\n");
    repo.git(&["commit", "-q", "-am", "A"]);
    repo.git(&["switch", "-q", "main"]);
    repo.write("f", "main\n");
    repo.git(&["commit", "-q", "-am", "M"]);
    repo.git(&["switch", "-q", "topic"]);
    let a = repo.git(&["rev-parse", "topic"]);
    repo.hook("prepare-commit-msg", "exit 0");
    repo.rebase_with_todo(&format!("pick {a} A\npick {a} A\n"))
        .expect_err("the first pick conflicts");
    repo.write("f", "resolved\n");
    repo.git(&["add", "f"]);

    let _ = ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None);

    // The second pick ran: it conflicts again with the resolution, and the rebase waits there.
    assert!(
        repo.in_rebase(),
        "the second pick was taken off the todo list"
    );
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "A");
    assert!(
        repo.git(&["diff", "--name-only", "--diff-filter=U"])
            .contains('f'),
        "the second pick of A stops on its conflict"
    );
}

/// A pick git could not start (an untracked file where the commit adds one) is put back on the
/// todo list with nothing of its own staged: what the user staged is never committed under its
/// message in its place, and the commit is not lost.
#[test]
fn operation_continue_operation__never_takes_a_pick_git_could_not_start_for_one_a_hook_refused() {
    // The user moves their file away and stages a fix of their own; or stages their own file.
    for stage_their_own in [false, true] {
        let repo = Repo::new(if stage_their_own {
            "own_file"
        } else {
            "untracked"
        });
        repo.git(&["switch", "-q", "-c", "topic"]);
        repo.write("u", "theirs\n");
        repo.git(&["add", "u"]);
        repo.git(&["commit", "-q", "-m", "A"]);
        repo.git(&["switch", "-q", "main"]);
        repo.write("g", "main\n");
        repo.git(&["add", "g"]);
        repo.git(&["commit", "-q", "-m", "M"]);
        repo.git(&["switch", "-q", "topic"]);
        let a = repo.git(&["rev-parse", "topic"]);
        repo.hook("prepare-commit-msg", "exit 0");
        repo.rebase_with_todo(&format!("exec echo mine > u\npick {a} A\n"))
            .expect_err("the untracked file stops the pick");
        if stage_their_own {
            repo.git(&["add", "u"]);
        } else {
            std::fs::rename(repo.0.join("u"), repo.0.join("u.mine")).unwrap();
            repo.write("f", "fixed\n");
            repo.git(&["add", "f"]);
        }

        let _ = ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None);

        let a_kept = repo
            .try_git(&["show", "HEAD:u"])
            .is_ok_and(|u| u == "theirs")
            || (repo.in_rebase()
                && (repo.todo().contains(&a[..7])
                    // Git 2.39 commits what is staged and picks A again, which stops on `u`.
                    || repo.try_git(&["rev-parse", "-q", "--verify", "REBASE_HEAD"])
                        .is_ok_and(|stopped| stopped == a)));
        assert!(
            a_kept,
            "their own staged: {stage_their_own}: A's change was lost; todo: {:?}",
            repo.todo()
        );
    }
}

/// `topic` with A (adds `a`) and B (adds `b`) on `base`, `main` one commit ahead (adds `m`); on
/// `topic`, with `prepare-commit-msg` running `hook`, rebased onto `main` by CtrlGit: the hook
/// stops a step.
fn stopped_by_a_hook(name: &str, hook: &str) -> Repo {
    let repo = Repo::new(name);
    repo.git(&["switch", "-q", "-c", "topic"]);
    for file in ["a", "b"] {
        repo.write(file, &format!("{file}\n"));
        repo.git(&["add", file]);
        repo.git(&["commit", "-q", "-m", &file.to_uppercase()]);
    }
    repo.git(&["switch", "-q", "main"]);
    repo.write("m", "m\n");
    repo.git(&["add", "m"]);
    repo.git(&["commit", "-q", "-m", "M"]);
    repo.git(&["switch", "-q", "topic"]);
    repo.hook("prepare-commit-msg", hook);
    ctrlgit_core::ops::rebase(repo.root(), "main", None).expect_err("the hook stops the rebase");
    assert!(repo.in_rebase());
    repo
}

impl Repo {
    /// The subjects from the tip of `topic` down to `main`'s commit.
    fn subjects(&self) -> String {
        self.git(&["log", "--format=%s", "main~1..HEAD"])
            .replace('\n', " ")
    }

    fn no_hook(&self) {
        std::fs::remove_file(self.0.join(".git/hooks/prepare-commit-msg")).unwrap();
    }
}

/// A step a hook refused, then `git rebase --continue` in a terminal, which git refuses too
/// ("you have staged changes"; git 2.43–2.55 count the step twice in `end` from then on): once the
/// hook is gone, Continue commits the step and finishes the rebase.
#[test]
fn operation_continue_operation__finishes_a_step_after_a_failed_continue_in_a_terminal() {
    let repo = stopped_by_a_hook("terminal", "exit 1");
    let _ = repo.try_git(&["-c", "core.editor=true", "rebase", "--continue"]);
    repo.no_hook();

    let result = ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None);

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.in_rebase(), "todo: {:?}", repo.todo());
    assert_eq!(repo.subjects(), "B A M");
}

/// A step the hook refuses at every Continue, then accepts: each refusal leaves the step where
/// it was, and the last Continue commits it once.
#[test]
fn operation_continue_operation__finishes_a_step_a_hook_refused_twice() {
    let repo = stopped_by_a_hook("twice", "exit 1");
    for _ in 0..2 {
        ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None)
            .expect_err("the hook refuses again");
        assert!(repo.in_rebase());
    }
    repo.no_hook();

    let result = ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None);

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.in_rebase(), "todo: {:?}", repo.todo());
    assert_eq!(repo.subjects(), "B A M");
}

/// The hook refuses A until the file A adds is fixed: the user fixes and stages it, and Continue
/// commits A with the fix (not git's "you have staged changes", nor A picked again over it).
#[test]
fn operation_continue_operation__commits_the_fix_staged_on_a_file_the_step_adds() {
    let repo = stopped_by_a_hook("fixed", "grep -q fixed a 2>/dev/null || exit 1");
    repo.write("a", "a fixed\n");
    repo.git(&["add", "a"]);

    let result = ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None);

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.in_rebase(), "todo: {:?}", repo.todo());
    assert_eq!(repo.subjects(), "B A M");
    assert_eq!(repo.git(&["show", "HEAD~1:a"]), "a fixed");
}

/// Skip on the step a hook refused goes on with the next commit, with every git: before 2.56 git
/// put the step back on the todo list, and `git rebase --skip` alone picked it again; 2.56 does
/// not, and then nothing else is taken off the todo list.
#[test]
fn operation_skip__goes_on_with_the_commit_after_the_one_a_hook_refused() {
    let repo = stopped_by_a_hook("skip", "grep -q '^A$' \"$1\" && exit 1; exit 0");

    let result = ctrlgit_core::ops::skip_operation(repo.root(), "rebase");

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.in_rebase(), "todo: {:?}", repo.todo());
    assert_eq!(repo.subjects(), "B M");
}

/// `pick A` twice, the first stopped by a conflict and skipped: the second pick still runs (a
/// commit hook in the repository, as when a hook refused a step).
#[test]
fn operation_skip__keeps_a_second_pick_of_the_commit_skipped() {
    let repo = Repo::new("skip_dup");
    repo.git(&["switch", "-q", "-c", "topic"]);
    repo.write("f", "topic\n");
    repo.git(&["commit", "-q", "-am", "A"]);
    repo.git(&["switch", "-q", "main"]);
    repo.write("f", "main\n");
    repo.git(&["commit", "-q", "-am", "M"]);
    repo.git(&["switch", "-q", "topic"]);
    let a = repo.git(&["rev-parse", "topic"]);
    repo.hook("prepare-commit-msg", "exit 0");
    repo.rebase_with_todo(&format!("pick {a} A\npick {a} A\n"))
        .expect_err("the first pick conflicts");

    let _ = ctrlgit_core::ops::skip_operation(repo.root(), "rebase");

    // The second pick ran: it conflicts as the first did, and the rebase waits there.
    assert!(
        repo.in_rebase(),
        "the second pick was taken off the todo list"
    );
    assert!(
        repo.git(&["diff", "--name-only", "--diff-filter=U"])
            .contains('f'),
        "the second pick of A stops on its conflict"
    );
}

/// `pick A` twice, the first refused by a hook and skipped: the second pick still runs, with every
/// git (2.56 stops on the first pick without putting it back, and the second one is next).
#[test]
fn operation_skip__keeps_a_second_pick_of_the_commit_a_hook_refused() {
    let repo = Repo::new("skip_dup_hook");
    repo.git(&["switch", "-q", "-c", "topic"]);
    repo.write("a", "a\n");
    repo.git(&["add", "a"]);
    repo.git(&["commit", "-q", "-m", "A"]);
    repo.git(&["switch", "-q", "main"]);
    repo.write("m", "m\n");
    repo.git(&["add", "m"]);
    repo.git(&["commit", "-q", "-m", "M"]);
    repo.git(&["switch", "-q", "topic"]);
    let a = repo.git(&["rev-parse", "topic"]);
    // Refuses the first commit only.
    repo.hook(
        "prepare-commit-msg",
        "[ -f .git/refused ] && exit 0\ntouch .git/refused\nexit 1",
    );
    repo.rebase_with_todo(&format!("pick {a} A\npick {a} A\n"))
        .expect_err("the hook refuses the first pick");

    let result = ctrlgit_core::ops::skip_operation(repo.root(), "rebase");

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.in_rebase(), "todo: {:?}", repo.todo());
    assert_eq!(repo.subjects(), "A M", "the second pick of A was lost");
}

/// The hook refuses B, the second commit (git 2.39 then also adds the step before it to `done`
/// once more): Skip goes on without B.
#[test]
fn operation_skip__goes_on_after_a_second_commit_a_hook_refused() {
    let repo = stopped_by_a_hook("skip_second", "grep -q '^B$' \"$1\" && exit 1; exit 0");

    let result = ctrlgit_core::ops::skip_operation(repo.root(), "rebase");

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.in_rebase(), "todo: {:?}", repo.todo());
    assert_eq!(repo.subjects(), "A M");
}

/// The hook refuses B until the file B adds is fixed: the fix staged, Continue commits B with it.
#[test]
fn operation_continue_operation__commits_the_fix_staged_on_a_file_a_second_step_adds() {
    let repo = stopped_by_a_hook(
        "fixed_second",
        "grep -q '^B$' \"$1\" || exit 0\ngrep -q fixed b 2>/dev/null || exit 1",
    );
    repo.write("b", "b fixed\n");
    repo.git(&["add", "b"]);

    let result = ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None);

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.in_rebase(), "todo: {:?}", repo.todo());
    assert_eq!(repo.subjects(), "B A M");
    assert_eq!(repo.git(&["show", "HEAD:b"]), "b fixed");
}

/// An interactive rebase of A, B and C whose hook refuses B: once the hook is gone, Continue
/// commits B and finishes the rebase (not git's "The previous cherry-pick is now empty").
#[test]
fn operation_continue_operation__finishes_a_second_step_a_hook_refused_in_an_interactive_rebase() {
    let repo = Repo::new("interactive_second");
    repo.git(&["switch", "-q", "-c", "topic"]);
    let mut todo = String::new();
    for file in ["a", "b", "c"] {
        repo.write(file, &format!("{file}\n"));
        repo.git(&["add", file]);
        let subject = file.to_uppercase();
        repo.git(&["commit", "-q", "-m", &subject]);
        todo.push_str(&format!(
            "pick {} {subject}\n",
            repo.git(&["rev-parse", "HEAD"])
        ));
    }
    repo.git(&["switch", "-q", "main"]);
    repo.write("m", "m\n");
    repo.git(&["add", "m"]);
    repo.git(&["commit", "-q", "-m", "M"]);
    repo.git(&["switch", "-q", "topic"]);
    repo.hook(
        "prepare-commit-msg",
        "grep -q '^B$' \"$1\" && exit 1; exit 0",
    );
    repo.rebase_with_todo(&todo)
        .expect_err("the hook refuses B");
    repo.no_hook();

    let result = ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None);

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.in_rebase(), "todo: {:?}", repo.todo());
    assert_eq!(repo.subjects(), "C B A M");
}
