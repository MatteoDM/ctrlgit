//! A merge git refuses resets the working tree, and takes what it does not save (Git 2.38 on): it
//! is refused before git starts, and a merge git makes is never refused.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::error::AppError;
use ctrlgit_core::ops::{self, PullMode, PullOptions};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn empty() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_refused_merges_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }

    /// `main` and `other`, each with a commit the other lacks: `other` changes `a.txt`, adds
    /// `new.txt` and `folder/new.txt`, deletes `gone.txt`.
    fn new() -> Self {
        let repo = Self::empty();
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.write(".gitignore", "*.log\n");
        for name in [
            "a.txt",
            "b.txt",
            "conf.toml",
            "doc",
            "dir/x.txt",
            "gone.txt",
        ] {
            repo.write(name, "committed\n");
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "-q", "-m", "base"]);
        repo.git(&["checkout", "-q", "-b", "other"]);
        repo.write("a.txt", "committed\nof other\n");
        repo.write("new.txt", "of other\n");
        repo.write("folder/new.txt", "of other\n");
        repo.git(&["add", "."]);
        repo.git(&["rm", "-q", "gone.txt"]);
        repo.git(&["commit", "-q", "-m", "other"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.write("m.txt", "of main\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-q", "-m", "main"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let (ok, out) = self.try_git(args);
        assert!(ok, "git {args:?}: {out}");
        out
    }

    fn try_git(&self, args: &[&str]) -> (bool, String) {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        let said = [out.stdout, out.stderr].concat();
        (
            out.status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        )
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    fn assumed(&self) {
        self.git(&["update-index", "--assume-unchanged", "conf.toml"]);
        self.write("conf.toml", "password\n");
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    /// The commands CtrlGit ran here.
    fn commands(&self) -> Vec<String> {
        ctrlgit_core::get_git_command_log()
            .iter()
            .filter(|entry| entry.repo_path == self.root())
            .map(|entry| entry.command.clone())
            .collect()
    }

    /// Everything on disk but `.git`, with its content.
    fn files(&self) -> Vec<(String, String)> {
        fn walk(top: &Path, at: &Path, files: &mut Vec<(String, String)>) {
            for entry in fs::read_dir(at).unwrap() {
                let path = entry.unwrap().path();
                if path.file_name().unwrap() == ".git" {
                    continue;
                }
                if path.is_dir() {
                    walk(top, &path, files);
                } else {
                    let name = path.strip_prefix(top).unwrap().to_string_lossy();
                    let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
                    files.push((name.into_owned(), text));
                }
            }
        }
        let mut files = Vec::new();
        walk(&self.0, &self.0, &mut files);
        files.sort();
        files
    }

    /// The merge is refused before git, for `because`, and nothing on disk changes.
    fn refused(&self, because: &str) {
        let (before, head) = (self.files(), self.head());
        let refusal = ops::merge(self.root(), "other").unwrap_err();
        assert!(matches!(refusal, AppError::Refused(_)), "{refusal}");
        let said = refusal.to_string();
        assert!(said.contains("Nothing was merged: "), "{said}");
        assert!(said.contains(because), "{said}");
        assert_eq!(self.files(), before);
        assert_eq!(self.head(), head);
        assert!(
            !self.commands().iter().any(|run| run.contains("git merge ")),
            "git was not started: {:?}",
            self.commands()
        );
    }
}

/// The first git that resets the working tree when it refuses a merge; an older one is left to
/// say its refusal itself.
fn resets() -> bool {
    ops::git_version(".").is_some_and(|version| version >= (2, 38, 0))
}

#[test]
fn merge_into_current__a_refused_one_keeps_the_changes_of_an_assume_unchanged_file() {
    if !resets() {
        return;
    }
    let repo = Repo::new();
    repo.assumed();
    repo.write("b.txt", "staged\n");
    repo.git(&["add", "b.txt"]);
    repo.refused("'b.txt' is staged");

    let repo = Repo::new();
    repo.assumed();
    repo.write("a.txt", "mine\n");
    repo.refused("'a.txt' is changed here");

    // The merge writes the marked file itself: "commit or stash" alone cannot be done.
    let repo = Repo::new();
    repo.assumed();
    repo.git(&["update-index", "--assume-unchanged", "a.txt"]);
    repo.write("a.txt", "mine\n");
    repo.refused("'a.txt' is changed here, which Assume Unchanged hides");

    let repo = Repo::new();
    repo.assumed();
    repo.write("new.txt", "mine\n");
    repo.write("folder", "mine\n");
    repo.refused("'folder', 'new.txt' are not tracked");

    // With git's autostash too, which leaves the untracked files where they are.
    let repo = Repo::new();
    repo.assumed();
    repo.git(&["config", "merge.autoStash", "true"]);
    repo.write("a.txt", "mine\n");
    repo.write("new.txt", "mine\n");
    repo.refused("'new.txt' is not tracked");
}

#[test]
fn merge_into_current__a_refused_one_keeps_what_stands_where_a_tracked_file_or_folder_was() {
    if !resets() {
        return;
    }
    for folder in [true, false] {
        let repo = Repo::new();
        if folder {
            fs::remove_file(repo.0.join("doc")).unwrap();
            repo.write("doc/notes.txt", "mine\n");
            repo.write("doc/run.log", "ignored\n");
        } else {
            fs::remove_dir_all(repo.0.join("dir")).unwrap();
            repo.write("dir", "mine\n");
        }
        repo.write("a.txt", "mine\n");
        repo.refused("'a.txt' is changed here");
    }
}

#[test]
fn merge_into_current__a_refused_one_keeps_the_changes_out_of_the_sparse_checkout() {
    if !resets() {
        return;
    }
    let repo = Repo::new();
    ops::sparse_checkout_set(repo.root(), &["nothing".to_string()]).unwrap();
    repo.write("dir/x.txt", "mine\n");
    repo.write("a.txt", "mine\n");
    repo.git(&["add", "a.txt"]);
    repo.refused("'a.txt' is staged");
}

/// git can't put back what it saved when `apply.whitespace` makes a space at the end of a line an
/// error: every change went.
#[test]
fn merge_into_current__a_refused_one_keeps_every_change_with_apply_whitespace_error() {
    if !resets() {
        return;
    }
    let repo = Repo::new();
    repo.git(&["config", "apply.whitespace", "error"]);
    repo.write("b.txt", "a space at the end \n");
    repo.git(&["add", "b.txt"]);
    repo.write("doc", "mine\n");
    repo.refused("'b.txt' is staged");
}

/// A pull that merges runs the same merge, once it has fetched.
#[test]
fn sync_pull__a_merge_git_refuses_keeps_the_changes_of_an_assume_unchanged_file() {
    if !resets() {
        return;
    }
    for (autostash, name) in [(false, "a.txt"), (true, "new.txt")] {
        let repo = Repo::new();
        let remote = Repo::empty();
        remote.git(&["init", "-q", "--bare", "-b", "main"]);
        repo.git(&["remote", "add", "origin", remote.root()]);
        repo.git(&["push", "-q", "origin", "other:main"]);
        repo.git(&["config", "branch.main.remote", "origin"]);
        repo.git(&["config", "branch.main.merge", "refs/heads/main"]);
        repo.assumed();
        repo.write(name, "mine\n");
        let options = PullOptions {
            autostash,
            prune: false,
        };
        let before = repo.files();
        let said = ops::pull(repo.root(), PullMode::Merge, options)
            .unwrap_err()
            .to_string();
        assert!(said.contains("Fetched, and nothing was pulled"), "{said}");
        assert!(said.contains(&format!("'{name}'")), "{said}");
        assert_eq!(repo.files(), before);
        // Out of the way, the same pull merges, and the file marked stays as it is.
        repo.git(&["clean", "-qfd"]);
        repo.git(&["checkout", "-q", "--", "a.txt"]);
        ops::pull(repo.root(), PullMode::Merge, options).unwrap();
        assert_eq!(repo.read("conf.toml").unwrap(), "password\n");
        assert_eq!(repo.read("new.txt").unwrap(), "of other\n");
    }
}

/// `pull.ff=false`: a merge commit also where the branch could go forward.
#[test]
fn sync_pull__a_merge_commit_asked_for_by_pull_ff_is_looked_at_too() {
    if !resets() {
        return;
    }
    let repo = Repo::new();
    let remote = Repo::empty();
    remote.git(&["init", "-q", "--bare", "-b", "main"]);
    repo.git(&["remote", "add", "origin", remote.root()]);
    repo.git(&["push", "-q", "origin", "other:main"]);
    repo.git(&["config", "branch.main.remote", "origin"]);
    repo.git(&["config", "branch.main.merge", "refs/heads/main"]);
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    repo.git(&["config", "pull.ff", "false"]);
    repo.assumed();
    repo.write("b.txt", "mine\n");
    repo.git(&["add", "b.txt"]);
    let options = PullOptions::default();
    let said = ops::pull(repo.root(), PullMode::GitConfig, options).unwrap_err();
    assert!(said.to_string().contains("'b.txt' is staged"), "{said}");
    assert_eq!(repo.read("conf.toml").unwrap(), "password\n");
    // Going forward, git takes what is staged along: nothing is refused.
    repo.git(&["config", "pull.ff", "true"]);
    ops::pull(repo.root(), PullMode::GitConfig, options).unwrap();
    assert_eq!(repo.read("conf.toml").unwrap(), "password\n");
    assert_eq!(repo.read("b.txt").unwrap(), "mine\n");
}

/// Where nothing would be lost, a merge runs as it did: one git command, whatever is changed.
#[test]
fn merge_into_current__starts_no_other_git_where_nothing_is_at_risk() {
    let repo = Repo::new();
    repo.write("b.txt", "changed\n");
    repo.write("untracked.txt", "mine\n");
    repo.write("ignored.log", "mine\n");
    // Marked, and as committed.
    repo.git(&["update-index", "--assume-unchanged", "conf.toml"]);
    ops::merge(repo.root(), "other").unwrap();
    let run: Vec<String> = repo
        .commands()
        .into_iter()
        .filter(|run| !run.contains("--version"))
        .collect();
    assert_eq!(run.len(), 1, "{run:?}");
    assert!(run[0].contains("merge"), "{run:?}");
    assert_eq!(repo.read("b.txt").unwrap(), "changed\n");
}

/// For each state of the files, with and without an autostash and the options a branch may have:
/// CtrlGit refuses the merge exactly when git refuses it, and otherwise leaves what git leaves.
#[test]
fn merge_into_current__is_refused_only_where_git_refuses_it() {
    type State = (&'static str, fn(&Repo));
    let states: &[State] = &[
        ("nothing else", |_| ()),
        ("a file staged", |r| {
            r.write("b.txt", "mine\n");
            r.git(&["add", "b.txt"]);
        }),
        ("a file staged as the merge has it", |r| {
            r.write("a.txt", "committed\nof other\n");
            r.git(&["add", "a.txt"]);
        }),
        ("another file changed", |r| r.write("b.txt", "mine\n")),
        ("a file it changes", |r| r.write("a.txt", "mine\n")),
        ("a file it deletes", |r| r.write("gone.txt", "mine\n")),
        ("a file it deletes, deleted", |r| {
            fs::remove_file(r.0.join("gone.txt")).unwrap();
        }),
        ("a file it changes, only touched", |r| {
            let file = fs::File::options()
                .write(true)
                .open(r.0.join("a.txt"))
                .unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000))
                .unwrap();
        }),
        ("untracked elsewhere", |r| r.write("mine.txt", "mine\n")),
        ("untracked where it adds", |r| r.write("new.txt", "mine\n")),
        ("a folder where it adds", |r| r.write("new.txt/x", "mine\n")),
        ("a file where it adds a folder", |r| {
            r.write("folder", "m\n")
        }),
        ("ignored where it adds", |r| {
            fs::write(r.0.join(".git/info/exclude"), "new.txt\n").unwrap();
            r.write("new.txt", "mine\n");
        }),
        ("the marked file is one it changes", |r| {
            r.git(&["update-index", "--assume-unchanged", "a.txt"]);
            r.write("a.txt", "mine\n");
        }),
        ("the marked file it changes is deleted", |r| {
            r.git(&["update-index", "--assume-unchanged", "a.txt"]);
            fs::remove_file(r.0.join("a.txt")).unwrap();
        }),
        ("a folder where a file was", |r| {
            fs::remove_file(r.0.join("doc")).unwrap();
            r.write("doc/notes.txt", "mine\n");
        }),
    ];
    let options: &[(&str, &str)] = &[
        ("", ""),
        ("merge.autoStash", "true"),
        ("branch.main.mergeOptions", "-s ours"),
        ("branch.main.mergeOptions", "--no-ff -Xtheirs"),
        ("branch.main.mergeOptions", "--ff-only"),
        ("fast-forward", ""),
    ];
    let mut refused = 0;
    // Two repositories a case: elsewhere, where git starts slowly, one in four.
    let step = if cfg!(target_os = "linux") { 1 } else { 4 };
    for (row, (state, make)) in states.iter().enumerate() {
        for (column, (key, value)) in options.iter().enumerate() {
            if (row + column) % step != 0 {
                continue;
            }
            let made = || {
                let repo = Repo::new();
                if *key == "fast-forward" {
                    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
                } else if !key.is_empty() {
                    repo.git(&["config", key, value]);
                }
                repo.assumed();
                make(&repo);
                repo
            };
            let (by_git, by_us) = (made(), made());
            let (before, what) = (by_us.files(), format!("{state}, {key} {value}"));
            let (merged, said) = by_git.try_git(&["merge", "--no-edit", "other"]);
            let ours = ops::merge(by_us.root(), "other");
            assert_eq!(ours.is_ok(), merged, "{what}: {ours:?}\ngit: {said}");
            if merged {
                assert_eq!(by_us.files(), by_git.files(), "{what}");
                let tree = ["rev-parse", "HEAD^{tree}"];
                assert_eq!(by_us.git(&tree), by_git.git(&tree), "{what}");
            } else {
                refused += 1;
                assert_eq!(by_us.files(), before, "{what}: {ours:?}");
            }
        }
    }
    assert!(refused > 20 / step, "{refused}");

    // A branch with no commit yet: git takes the other's files, or refuses, and resets nothing.
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "--orphan", "new"]);
    repo.git(&["rm", "-rfq", "."]);
    repo.write("doc/notes.txt", "mine\n");
    ops::merge(repo.root(), "main").unwrap_err();
    assert_eq!(repo.read("doc/notes.txt").unwrap(), "mine\n");
    fs::remove_dir_all(repo.0.join("doc")).unwrap();
    ops::merge(repo.root(), "main").unwrap();
    assert_eq!(repo.read("doc").unwrap(), "committed\n");
}
