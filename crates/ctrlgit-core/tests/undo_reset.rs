//! Undo and Redo of a reset (`undo.undo`, `undo.redo`; RS1, 0.34 phase 1). The reflog says only
//! `reset: moving to <rev>`, not the mode: Undo reads it from the files the reset changed (P,
//! between the commit before and `HEAD`). The index has P as the commit before had it: a
//! `--soft` reset, undone with `reset --soft`. Else the working tree has it: a `--mixed` reset
//! whose files nobody touched since, undone with `reset --soft` and P's index entries put back.
//! Else the reset wrote the files (`--hard`, `--keep`): `reset --keep`, which puts them back, and
//! when git refuses (a file changed since), Undo refuses and nothing moves. It never falls back to
//! `--mixed`, which left the files of a hard reset and still said *Undid the reset*. Redo does the
//! same move again, as Undo recorded it. Each case checked against Git 2.56 by hand first.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{hard_reset, redo, reset, undo};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A repository with `a.txt` (`a`) committed as `base`, then `second`, which changes `a.txt` to
/// `a2` and adds `b.txt`; HEAD on `second`.
struct Repo {
    path: PathBuf,
    base: String,
    second: String,
}

impl Repo {
    fn new(name: &str) -> Self {
        Self::with_object_format(name, "sha1")
    }

    /// A repository whose objects are named with `format` (`sha1`, `sha256`).
    fn with_object_format(name: &str, format: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_undo_reset_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create the repository");
        let format = format!("--object-format={format}");
        git(&path, &["init", "-q", "-b", "main", &format]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "ctrlgit-test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(&path, &["config", key, value]);
        }
        let mut repo = Self {
            path,
            base: String::new(),
            second: String::new(),
        };
        repo.write("a.txt", "a\n");
        repo.base = repo.commit("base");
        repo.write("a.txt", "a2\n");
        repo.write("b.txt", "b\n");
        repo.second = repo.commit("second");
        repo
    }

    fn root(&self) -> &str {
        self.path.to_str().expect("UTF-8")
    }

    fn write(&self, path: &str, content: &str) {
        fs::write(self.path.join(path), content).expect("write");
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.path.join(path)).ok()
    }

    fn commit(&self, message: &str) -> String {
        git(&self.path, &["add", "-A"]);
        git(&self.path, &["commit", "-qm", message]);
        self.head()
    }

    fn head(&self) -> String {
        git(&self.path, &["rev-parse", "HEAD"])
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.path, args)
    }

    /// `git status --porcelain`, one line per file.
    fn status(&self) -> Vec<String> {
        self.git(&["status", "--porcelain"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// What the index holds for `path`, `None` when it has no entry.
    fn staged(&self, path: &str) -> Option<String> {
        let output = common::git()
            .args(["show", &format!(":{path}")])
            .current_dir(&self.path)
            .output()
            .expect("git show");
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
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

/// RS1: a hard reset, then a change to a file it wrote. `reset --keep` refuses; Undo used to fall
/// back to `--mixed`, which moved the branch and left the files of `base` (`b.txt` gone, `a.txt`
/// with `base`'s content and the change) as changes undoing `second`, and said *Undid the reset*.
/// Now it refuses with git's reason and moves nothing.
#[test]
fn undo_undo__a_hard_reset_with_a_file_changed_since_is_refused_and_nothing_moves() {
    let repo = Repo::new("hard_changed");
    hard_reset(repo.root(), &repo.base).expect("hard reset");
    repo.write("a.txt", "a\nmine\n");
    let before = repo.status();

    let error = undo(repo.root()).expect_err("Undo cannot put the files back");
    let message = error.to_string();
    assert!(
        message.contains("commit or stash them first") && message.contains("a.txt"),
        "says why and names the file: {message}"
    );
    assert_eq!(repo.head(), repo.base, "the branch did not move");
    assert_eq!(repo.read("a.txt").as_deref(), Some("a\nmine\n"));
    assert_eq!(repo.read("b.txt"), None);
    assert_eq!(repo.status(), before, "nothing changed");
}

/// A hard reset nobody touched since: `reset --keep` puts the branch and the files back, and a
/// file changed elsewhere stays as it is.
#[test]
fn undo_undo__a_hard_reset_puts_the_files_back_and_keeps_other_changes() {
    let repo = Repo::new("hard_clean");
    repo.write("c.txt", "c\n");
    repo.commit("third");
    let third = repo.head();
    hard_reset(repo.root(), &repo.base).expect("hard reset");
    repo.write("other.txt", "untracked\n");

    assert_eq!(undo(repo.root()).expect("undo"), "Undid the reset");
    assert_eq!(repo.head(), third);
    assert_eq!(repo.read("a.txt").as_deref(), Some("a2\n"));
    assert_eq!(repo.read("b.txt").as_deref(), Some("b\n"));
    assert_eq!(repo.status(), vec!["?? other.txt".to_string()]);
}

/// A soft reset: the index has the files of `second`. Undo moves only `HEAD` back
/// (`reset --soft`): a file staged since stays staged, a change since stays.
#[test]
fn undo_undo__a_soft_reset_is_undone_keeping_the_index_and_the_files() {
    let repo = Repo::new("soft");
    reset(repo.root(), &repo.base, "soft").expect("soft reset");
    repo.write("c.txt", "c staged\n");
    repo.git(&["add", "c.txt"]);
    repo.write("c.txt", "c staged\nand more\n");
    repo.write("a.txt", "a2\nmine\n");

    assert_eq!(undo(repo.root()).expect("undo"), "Undid the reset");
    assert_eq!(repo.head(), repo.second);
    assert_eq!(repo.staged("c.txt").as_deref(), Some("c staged\n"));
    assert_eq!(repo.read("c.txt").as_deref(), Some("c staged\nand more\n"));
    assert_eq!(repo.read("a.txt").as_deref(), Some("a2\nmine\n"));
    assert_eq!(repo.staged("a.txt").as_deref(), Some("a2\n"));
}

/// A mixed reset (`git reset HEAD~1`) whose files nobody touched: the working tree has
/// `second`'s files. Undo puts `HEAD` and their index entries back and leaves the files; a part
/// of another file staged since stays staged (`--mixed` unstaged it, and lost that version).
#[test]
fn undo_undo__a_mixed_reset_is_undone_keeping_what_was_staged_since() {
    let repo = Repo::new("mixed");
    reset(repo.root(), &repo.base, "mixed").expect("mixed reset");
    repo.write("c.txt", "c staged\n");
    repo.git(&["add", "c.txt"]);
    repo.write("c.txt", "c staged\nand more\n");

    assert_eq!(undo(repo.root()).expect("undo"), "Undid the reset");
    assert_eq!(repo.head(), repo.second);
    assert_eq!(repo.staged("a.txt").as_deref(), Some("a2\n"));
    assert_eq!(repo.staged("b.txt").as_deref(), Some("b\n"));
    assert_eq!(
        repo.staged("c.txt").as_deref(),
        Some("c staged\n"),
        "the version staged since is kept"
    );
    assert_eq!(
        repo.status(),
        vec!["AM c.txt".to_string()],
        "a.txt and b.txt are as `second` has them"
    );
}

/// A mixed reset, then a change to one of its files: Undo cannot tell it from a hard reset and
/// refuses, moving nothing.
#[test]
fn undo_undo__a_mixed_reset_with_a_file_changed_since_is_refused() {
    let repo = Repo::new("mixed_changed");
    reset(repo.root(), &repo.base, "mixed").expect("mixed reset");
    repo.write("a.txt", "a2\nmine\n");
    let before = repo.status();

    undo(repo.root()).expect_err("refused");
    assert_eq!(repo.head(), repo.base);
    assert_eq!(repo.status(), before);
    assert_eq!(repo.read("a.txt").as_deref(), Some("a2\nmine\n"));
}

/// A reset run in a terminal writes the same reflog entry as CtrlGit's: undone by the same rule
/// (Matteo, 2026-12-16), as `git reset HEAD@{1}` would.
#[test]
fn undo_undo__a_reset_run_in_a_terminal_is_undone_by_the_same_rule() {
    let repo = Repo::new("terminal");
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    assert_eq!(undo(repo.root()).expect("undo"), "Undid the reset");
    assert_eq!(repo.head(), repo.second);
    assert!(repo.status().is_empty());

    repo.git(&["reset", "-q", "HEAD~1"]);
    assert_eq!(undo(repo.root()).expect("undo"), "Undid the reset");
    assert_eq!(repo.head(), repo.second);
    assert!(repo.status().is_empty());
}

/// Redo of an undone mixed reset is a mixed reset again: the files stay as they are. It was a
/// `reset --keep`, which wrote `base`'s files over them (`b.txt` deleted).
#[test]
fn undo_redo__an_undone_mixed_reset_is_redone_leaving_the_files() {
    let repo = Repo::new("redo_mixed");
    reset(repo.root(), &repo.base, "mixed").expect("mixed reset");
    let after_the_reset = repo.status();
    undo(repo.root()).expect("undo");

    redo(repo.root()).expect("redo");
    assert_eq!(repo.head(), repo.base);
    assert_eq!(repo.read("a.txt").as_deref(), Some("a2\n"));
    assert_eq!(repo.read("b.txt").as_deref(), Some("b\n"));
    assert_eq!(repo.status(), after_the_reset, "as the reset left it");
}

/// Redo of an undone soft reset is a soft reset again: the index keeps `second`'s files.
#[test]
fn undo_redo__an_undone_soft_reset_is_redone_keeping_the_index() {
    let repo = Repo::new("redo_soft");
    reset(repo.root(), &repo.base, "soft").expect("soft reset");
    let after_the_reset = repo.status();
    undo(repo.root()).expect("undo");

    redo(repo.root()).expect("redo");
    assert_eq!(repo.head(), repo.base);
    assert_eq!(repo.status(), after_the_reset, "as the reset left it");
}

/// Redo of an undone hard reset over a file changed since: `reset --keep` refuses, and Redo
/// refuses with it, never falling back to `--mixed`.
#[test]
fn undo_redo__an_undone_hard_reset_over_a_changed_file_is_refused() {
    let repo = Repo::new("redo_hard");
    hard_reset(repo.root(), &repo.base).expect("hard reset");
    undo(repo.root()).expect("undo");
    repo.write("a.txt", "a2\nmine\n");
    let before = repo.status();

    redo(repo.root()).expect_err("refused");
    assert_eq!(repo.head(), repo.second);
    assert_eq!(repo.status(), before);
    assert_eq!(repo.read("b.txt").as_deref(), Some("b\n"));
}

/// A mixed reset, then a file in conflict with no operation in progress (what a stash applied in
/// conflict leaves: stages in the index, no `MERGE_HEAD`). Undo put the reset's index entries
/// back, then `reset --soft` failed with git's *in the middle of a merge*, leaving the index
/// half moved. Now it refuses first and nothing changes.
#[test]
fn undo_undo__files_in_conflict_refuse_it_before_anything_moves() {
    let repo = Repo::new("conflict");
    reset(repo.root(), &repo.base, "mixed").expect("mixed reset");
    let blob = |content: &str| {
        let output = common::git()
            .args(["hash-object", "-w", "--stdin"])
            .current_dir(&repo.path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child
                    .stdin
                    .take()
                    .expect("stdin")
                    .write_all(content.as_bytes())?;
                child.wait_with_output()
            })
            .expect("hash-object");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    let stages = format!(
        "100644 {} 1\tc.txt\n100644 {} 2\tc.txt\n100644 {} 3\tc.txt\n",
        blob("c\n"),
        blob("c ours\n"),
        blob("c theirs\n")
    );
    let mut child = common::git()
        .args(["update-index", "--index-info"])
        .current_dir(&repo.path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("update-index");
    {
        use std::io::Write;
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(stages.as_bytes())
            .expect("write the stages");
    }
    assert!(child.wait().expect("update-index").success());
    repo.write(
        "c.txt",
        "<<<<<<< ours\nc ours\n=======\nc theirs\n>>>>>>> theirs\n",
    );
    let before = repo.status();

    let message = undo(repo.root()).expect_err("refused").to_string();
    assert!(message.contains("in conflict"), "says why: {message}");
    assert_eq!(repo.head(), repo.base, "the branch did not move");
    assert_eq!(
        repo.staged("a.txt").as_deref(),
        Some("a\n"),
        "the index did not move"
    );
    assert_eq!(repo.status(), before, "nothing changed");
}

/// A mixed reset over a commit that moved an embedded repository's commit, with
/// `diff.ignoreSubmodules=all`: the `git diff` of the two commits followed it and left the gitlink
/// out, so Undo put the branch back with the old commit staged, which the next commit recorded
/// unasked (counter-review of 0.34 phase 1). Read with `--ignore-submodules=none`, it goes back
/// with the rest.
#[test]
fn undo_undo__a_mixed_reset_over_a_moved_submodule_commit_puts_it_back_whatever_the_configuration()
{
    let repo = Repo::new("gitlink");
    let sub = repo.path.join("sub");
    fs::create_dir_all(&sub).expect("sub");
    let in_sub = |args: &[&str]| {
        let mut all = vec![
            "-c",
            "user.name=Sub",
            "-c",
            "user.email=sub@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ];
        all.extend_from_slice(args);
        git(&sub, &all)
    };
    in_sub(&["init", "-q", "-b", "main"]);
    fs::write(sub.join("s.txt"), "one\n").expect("write");
    in_sub(&["add", "s.txt"]);
    in_sub(&["commit", "-qm", "one"]);
    repo.git(&["add", "sub"]);
    repo.git(&["commit", "-qm", "sub at one"]);
    fs::write(sub.join("s.txt"), "two\n").expect("write");
    in_sub(&["commit", "-qam", "two"]);
    let two = in_sub(&["rev-parse", "HEAD"]);
    repo.git(&["add", "sub"]);
    repo.git(&["commit", "-qm", "sub at two"]);
    let moved = repo.head();
    repo.git(&["config", "diff.ignoreSubmodules", "all"]);
    repo.git(&["reset", "-q", "HEAD~1"]);

    assert_eq!(undo(repo.root()).expect("undo"), "Undid the reset");
    assert_eq!(repo.head(), moved);
    assert!(
        repo.git(&["ls-files", "-s", "sub"]).contains(&two),
        "the index records the commit the reset took away"
    );
    assert_eq!(
        repo.git(&["status", "--porcelain", "--ignore-submodules=none"]),
        "",
        "nothing left to commit"
    );
}

/// A mixed reset over a commit that added a link (and a file): the reset left both untracked,
/// as they were, and Undo puts the branch and their index entries back. A link was counted as
/// changed, the reset was taken for a hard one and `reset --keep` refused it, saying changes
/// were in the way (review of 0.34, I9). A hard reset over the same commit is still one: Undo
/// puts the link back.
#[cfg(unix)]
#[test]
fn undo_undo__a_mixed_reset_over_a_commit_that_added_a_link_is_undone() {
    // A repository of SHA-256 as well: its link's id is worked out by git (counter-review of
    // the 0.34 phase 9b).
    for (mode, format) in [("mixed", "sha1"), ("hard", "sha1"), ("mixed", "sha256")] {
        let repo = Repo::with_object_format(&format!("link_{mode}_{format}"), format);
        std::os::unix::fs::symlink("a.txt", repo.path.join("to-a")).expect("link");
        repo.write("c.txt", "c\n");
        let third = repo.commit("a link");
        repo.git(&["reset", "-q", &format!("--{mode}"), "HEAD~1"]);

        assert_eq!(undo(repo.root()).expect(mode), "Undid the reset", "{mode}");
        assert_eq!(repo.head(), third, "{mode}");
        assert!(repo.status().is_empty(), "{mode}: {:?}", repo.status());
        assert_eq!(
            fs::read_link(repo.path.join("to-a")).expect("the link"),
            Path::new("a.txt"),
            "{mode}"
        );
    }
}

/// A mixed reset over a commit that added an embedded repository (and a file): its folder stays
/// at the commit recorded, and Undo puts the branch and the gitlink back (review of 0.34, I9).
/// After a hard reset the file is put back as well.
#[test]
fn undo_undo__a_mixed_reset_over_a_commit_that_added_a_submodule_is_undone() {
    for mode in ["mixed", "hard"] {
        let repo = Repo::new(&format!("added_sub_{mode}"));
        let sub = repo.path.join("sub");
        fs::create_dir_all(&sub).expect("sub");
        let in_sub = |args: &[&str]| {
            let mut all = vec![
                "-c",
                "user.name=Sub",
                "-c",
                "user.email=sub@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend_from_slice(args);
            git(&sub, &all)
        };
        in_sub(&["init", "-q", "-b", "main"]);
        fs::write(sub.join("s.txt"), "one\n").expect("write");
        in_sub(&["add", "s.txt"]);
        in_sub(&["commit", "-qm", "one"]);
        let one = in_sub(&["rev-parse", "HEAD"]);
        repo.write("a.txt", "a3\n");
        let added = repo.commit("a submodule");
        repo.git(&["reset", "-q", &format!("--{mode}"), "HEAD~1"]);

        assert_eq!(undo(repo.root()).expect(mode), "Undid the reset", "{mode}");
        assert_eq!(repo.head(), added, "{mode}");
        assert!(
            repo.git(&["ls-files", "-s", "sub"]).contains(&one),
            "{mode}: the index records the submodule's commit"
        );
        assert_eq!(repo.read("a.txt").as_deref(), Some("a3\n"), "{mode}");
        assert_eq!(
            repo.git(&["status", "--porcelain", "--ignore-submodules=none"]),
            "",
            "{mode}: nothing left to commit"
        );
    }
}

/// A mixed reset over a commit that added a link, the link pointed elsewhere since: not as the
/// commit had it, so Undo refuses as for a file changed since, and nothing moves.
#[cfg(unix)]
#[test]
fn undo_undo__a_mixed_reset_with_a_link_changed_since_is_refused() {
    let repo = Repo::new("link_changed");
    std::os::unix::fs::symlink("a.txt", repo.path.join("to-a")).expect("link");
    repo.write("c.txt", "c\n");
    repo.commit("a link");
    let second = repo.second.clone();
    repo.git(&["reset", "-q", "HEAD~1"]);
    fs::remove_file(repo.path.join("to-a")).expect("remove the link");
    std::os::unix::fs::symlink("b.txt", repo.path.join("to-a")).expect("link again");
    let before = repo.status();

    undo(repo.root()).expect_err("refused");
    assert_eq!(repo.head(), second);
    assert_eq!(repo.status(), before);
    assert_eq!(
        fs::read_link(repo.path.join("to-a")).unwrap(),
        Path::new("b.txt")
    );
}
