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
