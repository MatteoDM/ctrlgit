//! A merge or a rebase git had done, and was stopped in as it put the uncommitted changes back: *Continue*
//! ends it with no other commit, and the changes are in the files once, or in the list of stashes.

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::git::gitdir::detect_operation;
use ctrlgit_core::ops;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// `both.txt` as the commit makes it, and with the user's change of its last line merged in.
const THEIRS: &str = "THEIRS\n2\n3\n4\n5\n6\n7\n8\n";
const MERGED: &str = "THEIRS\n2\n3\n4\n5\n6\n7\nMINE\n";
const MINE: &str = "1\n2\n3\n4\n5\n6\n7\nMINE\n";

/// Whether git can say what applying a stash over other commits makes (2.40): before it, a file both
/// changed leaves the stash in the list, and is not looked at here.
fn merges_trees() -> bool {
    let output = common::git().arg("version").output().unwrap();
    let version = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut numbers = version
        .split_whitespace()
        .nth(2)
        .unwrap()
        .split('.')
        .map(|number| number.parse::<u32>().unwrap_or(0));
    (numbers.next(), numbers.next()) >= (Some(2), Some(40))
}

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// `topic`, checked out, with two commits, and `main` with one that changes `both.txt`.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_ended_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "test@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.write("both.txt", "1\n2\n3\n4\n5\n6\n7\n8\n");
        repo.write("mine.txt", "one\n");
        repo.write("gone.txt", "one\n");
        repo.commit("base");
        repo.git(&["checkout", "-q", "-b", "topic"]);
        for name in ["first", "second"] {
            repo.write(&format!("{name}.txt"), "x\n");
            repo.commit(name);
        }
        repo.git(&["checkout", "-q", "main"]);
        repo.write("both.txt", THEIRS);
        repo.commit("main moves");
        repo.git(&["checkout", "-q", "topic"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_string()
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_else(|error| format!("<{error}>"))
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    /// The user's changes, as git's autostash holds them, taken out of the files.
    fn set_aside(&self) -> String {
        if merges_trees() {
            self.write("both.txt", MINE);
        }
        self.write("mine.txt", "MINE\n");
        self.write("new.txt", "MINE\n");
        fs::remove_file(self.0.join("gone.txt")).unwrap();
        self.git(&["add", "new.txt"]);
        let id = self.git(&["stash", "create"]);
        self.git(&["reset", "-q", "--hard"]);
        id
    }

    /// `topic` merged with `main`, git stopped before it had cleaned up.
    fn merge_made(&self) -> String {
        let id = self.set_aside();
        self.git(&["merge", "-q", "--no-ff", "-m", "merged", "main"]);
        self.git(&["update-ref", "MERGE_AUTOSTASH", &id]);
        let theirs = self.git(&["rev-parse", "main"]);
        fs::write(self.0.join(".git/MERGE_HEAD"), format!("{theirs}\n")).unwrap();
        fs::write(self.0.join(".git/MERGE_MSG"), "merged\n").unwrap();
        id
    }

    /// `topic` rebased onto `main`, git stopped as its `post-rewrite` hook ran.
    fn rebase_made(&self, args: &[&str]) -> String {
        let id = self.set_aside();
        let hook = self.0.join(".git/hooks/post-rewrite");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        let script = "#!/bin/sh\ncp -r .git/rebase-merge .git/kept\n";
        #[cfg(unix)]
        common::write_executable(&hook, script);
        #[cfg(not(unix))]
        fs::write(&hook, script).unwrap();
        self.git(&[&["rebase", "-q", "--force-rebase"], args, &["main"]].concat());
        fs::remove_file(&hook).unwrap();
        let (kept, folder) = (self.0.join(".git/kept"), self.0.join(".git/rebase-merge"));
        fs::rename(kept, &folder).unwrap();
        fs::write(folder.join("autostash"), format!("{id}\n")).unwrap();
        id
    }

    fn go_on(&self) -> Result<(), AppError> {
        let kind = detect_operation(&self.0).expect("in progress");
        let detail = ops::operation_detail(self.root(), &kind).unwrap();
        assert!(detail.done, "{detail:?}");
        ops::continue_operation(self.root(), &kind, Some("a message of the panel's"))
    }

    /// Once, as git leaves them: only the new file staged, and no stash.
    fn mine_are_back(&self) {
        assert_eq!(detect_operation(&self.0), None);
        let (both, status) = match merges_trees() {
            true => (MERGED, " M both.txt\n"),
            false => (THEIRS, ""),
        };
        assert_eq!(self.read("both.txt"), both);
        assert_eq!(self.read("mine.txt"), "MINE\n");
        assert_eq!(
            self.git(&["status", "--porcelain"]),
            format!("{status} D gone.txt\n M mine.txt\nA  new.txt")
        );
        assert_eq!(self.git(&["stash", "list"]), "");
    }

    /// `apply` as git's own apply of the autostash leaves the files.
    fn applied(&self, id: &str) {
        self.git(&["stash", "apply", "-q", id]);
    }
}

/// With the changes not back yet, back, and back with git stopped before it had taken them off the index:
/// a second merge commit had them in it.
#[test]
fn operation_continue__a_merge_git_had_made_ends_with_no_other_commit() {
    for state in ["not back", "back", "staged"] {
        let repo = Repo::new("merge");
        let id = repo.merge_made();
        let merged = repo.git(&["rev-parse", "HEAD"]);
        if state != "not back" {
            repo.applied(&id);
        }
        if state == "staged" {
            repo.git(&["add", "-A"]);
        }
        repo.go_on().unwrap();
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), merged, "{state}");
        repo.mine_are_back();
    }
}

/// Part of them back, and a file changed since: nothing is put back twice, nor over the user's.
#[test]
fn operation_continue__a_merge_git_had_made_keeps_changes_half_back_in_the_stash() {
    for since in [false, true] {
        let repo = Repo::new("half");
        let id = repo.merge_made();
        let merged = repo.git(&["rev-parse", "HEAD"]);
        if since {
            repo.applied(&id);
            repo.write("mine.txt", "MINE\nand more\n");
        } else {
            repo.write("mine.txt", "MI");
        }
        let error = repo.go_on().unwrap_err();
        let AppError::PartlyDone(said) = &error else {
            panic!("{error:?}");
        };
        assert!(
            said.starts_with("Git had already done this merge"),
            "{said}"
        );
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), merged);
        assert_eq!(repo.git(&["stash", "list", "--format=%H"]), id);
        assert_eq!(detect_operation(&repo.0), None);
        let mine = if since { "MINE\nand more\n" } else { "MI" };
        assert_eq!(repo.read("mine.txt"), mine);
    }
}

/// git's own *Abort* leaves the merge too, and took the changes already back out of the files.
#[test]
fn operation_abort__a_merge_git_had_made_stays_and_the_changes_too() {
    let repo = Repo::new("abort");
    let id = repo.merge_made();
    repo.applied(&id);
    let merged = repo.git(&["rev-parse", "HEAD"]);
    let error = ops::abort_operation(repo.root(), "merge").unwrap_err();
    assert!(error.to_string().contains("which stays"), "{error}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), merged);
    repo.mine_are_back();
}

/// A merge in progress is none of these.
#[test]
fn operation_continue__a_merge_not_made_is_committed_as_ever() {
    let repo = Repo::new("not_made");
    repo.git(&["merge", "-q", "--no-ff", "--no-commit", "main"]);
    let detail = ops::operation_detail(repo.root(), "merge").unwrap();
    assert!(!detail.done);
    ops::continue_operation(repo.root(), "merge", Some("mine")).unwrap();
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "mine");
    assert_eq!(repo.git(&["rev-list", "--merges", "--count", "HEAD"]), "1");
}

/// git's `--continue` failed on it for good, and only *Abort* was left, which undid it.
#[test]
fn operation_continue__a_rebase_git_had_done_is_ended() {
    for detached in [false, true] {
        let repo = Repo::new("rebase");
        let id = repo.rebase_made(&[]);
        let tip = repo.git(&["rev-parse", "topic"]);
        if detached {
            // The branch moved, `HEAD` not yet on it: of a drop of CtrlGit's, which Undo knows by its name.
            repo.git(&["checkout", "-q", "--detach"]);
            let end = "ctrlgit-drop (finish): refs/heads/topic onto x";
            let start = fs::read_to_string(repo.0.join(".git/rebase-merge/orig-head")).unwrap();
            repo.git(&["update-ref", "refs/heads/topic", start.trim()]);
            repo.git(&["update-ref", "-m", end, "refs/heads/topic", &tip]);
        } else {
            repo.applied(&id);
        }
        repo.go_on().unwrap();
        if detached {
            // Undo passes over what the apply of the stash writes after it.
            let last = repo.git(&["log", "-g", "-3", "--format=%gs", "HEAD"]);
            let end = "ctrlgit-drop (finish): returning to refs/heads/topic";
            assert!(last.lines().any(|line| line == end), "{last}");
        }
        assert_eq!(repo.git(&["branch", "--show-current"]), "topic");
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
        repo.mine_are_back();
    }
}

/// The stacked branches are what git moves last.
#[test]
fn operation_continue__a_rebase_git_had_done_moves_the_stacked_branches() {
    let repo = Repo::new("stacked");
    repo.git(&["branch", "below", "topic~1"]);
    repo.git(&["branch", "moved", "topic~1"]);
    let before = repo.git(&["rev-parse", "below"]);
    repo.rebase_made(&["--update-refs"]);
    repo.git(&["update-ref", "refs/heads/below", &before]);
    // One the user moved since stays.
    repo.git(&["update-ref", "refs/heads/moved", "main"]);

    repo.go_on().unwrap();
    assert_eq!(
        repo.git(&["rev-parse", "below"]),
        repo.git(&["rev-parse", "topic~1"])
    );
    assert_eq!(
        repo.git(&["rev-parse", "moved"]),
        repo.git(&["rev-parse", "main"])
    );
    repo.mine_are_back();
}

/// The last step fails, and the user looks at the branch, which has not moved.
#[test]
fn operation_continue__a_rebase_stopped_at_its_last_step_is_not_done() {
    let repo = Repo::new("last_step");
    let output = common::git()
        .args(["rebase", "-q", "-i", "main"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak '$a\\\nexec false'")
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let done = || ops::operation_detail(repo.root(), "rebase").unwrap().done;
    assert!(!done());
    let head = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "topic"]);
    assert!(!done());
    repo.git(&["checkout", "-q", "--detach", &head]);
    ops::continue_operation(repo.root(), "rebase", None).unwrap();
    assert_eq!(repo.git(&["rev-parse", "topic"]), head);
}

/// With no branch checked out, stopped as git applied the last commit: `HEAD` is the one before.
#[test]
fn operation_continue__a_rebase_stopped_in_its_last_commit_is_not_done_without_a_branch() {
    let repo = Repo::new("last_commit");
    repo.git(&["checkout", "-q", "--detach"]);
    let output = common::git()
        .args(["rebase", "-q", "-i", "main"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak '1a\\\nbreak'")
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    // Killed in the step after the `break`.
    let folder = repo.0.join(".git/rebase-merge");
    let todo = fs::read_to_string(folder.join("git-rebase-todo")).unwrap();
    let last = todo.lines().find(|line| !line.starts_with('#')).unwrap();
    let done = fs::read_to_string(folder.join("done")).unwrap();
    let first = done.lines().next().unwrap();
    fs::write(folder.join("done"), format!("{first}\n{last}\n")).unwrap();
    fs::write(folder.join("git-rebase-todo"), "").unwrap();
    fs::write(folder.join("end"), "2\n").unwrap();

    let detail = ops::operation_detail(repo.root(), "rebase").unwrap();
    assert!(!detail.done, "{detail:?}");
    ops::continue_operation(repo.root(), "rebase", None).unwrap();
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "second");
}

/// git failed before it took the changes out: they are where they were, the staged version of one too.
#[test]
fn sync_pull__one_that_changed_nothing_leaves_what_is_staged() {
    let repo = Repo::new("staged");
    repo.write("mine.txt", "STAGED\n");
    repo.git(&["add", "mine.txt"]);
    repo.write("mine.txt", "STAGED\nand more\n");
    let id = repo.git(&["stash", "create"]);
    repo.git(&["update-ref", "MERGE_AUTOSTASH", &id]);
    // What a pull that fails there leaves: put in the list, then looked at.
    let theirs = repo.git(&["rev-parse", "topic~1"]);
    // As if `topic` were the merge: its parents are what is looked at.
    let merge = repo.git(&[
        "commit-tree",
        "topic^{tree}",
        "-p",
        "topic",
        "-p",
        &theirs,
        "-m",
        "merged",
    ]);
    repo.git(&["update-ref", "refs/heads/topic", &merge]);
    fs::write(repo.0.join(".git/MERGE_HEAD"), format!("{theirs}\n")).unwrap();

    repo.go_on().unwrap();
    assert_eq!(repo.git(&["status", "--porcelain"]), "MM mine.txt");
    assert_eq!(repo.git(&["show", ":mine.txt"]), "STAGED");
    assert_eq!(repo.git(&["stash", "list"]), "");
}

/// `MERGE_HEAD` has the id of the tag, the merge the commit of it; and an octopus is merged too.
#[test]
fn operation_continue__a_merge_of_a_tag_or_of_two_branches_is_known_when_made() {
    let repo = Repo::new("tag");
    repo.git(&["tag", "-a", "-m", "v1", "v1", "main"]);
    repo.git(&["merge", "-q", "--no-ff", "-m", "merged", "v1"]);
    let merged = repo.git(&["rev-parse", "HEAD"]);
    let tag = repo.git(&["rev-parse", "v1"]);
    fs::write(repo.0.join(".git/MERGE_HEAD"), format!("{tag}\n")).unwrap();
    repo.go_on().unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), merged);

    let repo = Repo::new("octopus");
    repo.git(&["checkout", "-q", "-b", "base", "topic~2"]);
    repo.git(&["merge", "-q", "--no-ff", "-m", "both", "topic", "main"]);
    let merged = repo.git(&["rev-parse", "HEAD"]);
    let sides = repo.git(&["rev-parse", "topic", "main"]);
    fs::write(repo.0.join(".git/MERGE_HEAD"), format!("{sides}\n")).unwrap();
    repo.go_on().unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), merged);
}
