//! Small losses of phase 5 of 0.36: a renamed file stashed alone (STASHSAVE-6 of the search for lost work),
//! and a `.gitignore` the sparse checkout left out (RESTOREFILE-10).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("ctrlgit_small_{}_{id}", std::process::id()));
        std::fs::create_dir_all(&root).expect("create the repository");
        let repo = Self(ctrlgit_core::git::discover::canonical_path(&root).expect("canonical"));
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "ctrlgit@example.invalid"),
            ("core.autocrlf", "false"),
            ("maintenance.auto", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("a UTF-8 path")
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("start git");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn write(&self, file: &str, contents: &str) {
        let file = self.0.join(file);
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("create the folder");
        std::fs::write(file, contents).expect("write");
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.0.join(file)).ok()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A renamed file is one row of the list: stashed, the old file is back, and the stash brings the rename
/// back.
#[test]
fn stash_save_files__a_renamed_file_leaves_the_old_one_as_committed() {
    let repo = Repo::new();
    let text: String = (0..30).map(|line| format!("line {line}\n")).collect();
    repo.write("dir/old.txt", &text);
    repo.write("other.txt", "other\n");
    repo.commit("one");
    repo.git(&["mv", "dir/old.txt", "new.txt"]);
    let changed = format!("{text}more\n");
    repo.write("new.txt", &changed);
    repo.write("other.txt", "changed\n");
    let status = repo.git(&["status", "--porcelain"]);

    let chosen = ["new.txt".to_string()];
    ops::stash_push_with_options(repo.root(), Some(&chosen), false, true, None).expect("stashed");
    assert_eq!(
        repo.git(&["status", "--porcelain"]),
        "M other.txt",
        "trimmed"
    );
    assert_eq!(repo.read("dir/old.txt").as_deref(), Some(text.as_str()));
    assert_eq!(repo.read("new.txt"), None);
    assert_eq!(repo.git(&["stash", "list"]).lines().count(), 1);

    repo.git(&["stash", "pop", "-q"]);
    assert_eq!(repo.read("new.txt").as_deref(), Some(changed.as_str()));
    assert_eq!(repo.read("dir/old.txt"), None);
    repo.git(&["add", "dir", "new.txt"]);
    assert_eq!(
        repo.git(&["status", "--porcelain"]),
        status.replace("RM", "R ")
    );
}

/// A file made at the old name since the rename is not written over, and a rename not chosen stays.
#[test]
fn stash_save_files__what_is_at_the_old_name_now_stays() {
    let repo = Repo::new();
    let text: String = (0..30).map(|line| format!("line {line}\n")).collect();
    repo.write("a.txt", &text);
    repo.write("b.txt", &text.replace("line", "row"));
    repo.commit("one");
    repo.git(&["mv", "a.txt", "a2.txt"]);
    repo.git(&["mv", "b.txt", "b2.txt"]);
    repo.write("a.txt", "a new file\n");
    let chosen = ["a2.txt".to_string()];
    ops::stash_push_with_options(repo.root(), Some(&chosen), false, true, None).expect("stashed");
    assert_eq!(repo.read("a.txt").as_deref(), Some("a new file\n"));
    assert!(repo.read("b2.txt").is_some() && repo.read("b.txt").is_none());
    // The next commit does not delete it.
    let staged = ["diff", "--cached", "--name-only", "--no-renames"];
    assert_eq!(repo.git(&staged), "b.txt\nb2.txt");
}

/// So with a file where the old name's folder goes, and with a folder where the old file goes.
#[test]
fn stash_save_files__what_is_where_the_old_name_goes_stays() {
    let text: String = (0..30).map(|line| format!("line {line}\n")).collect();
    for (old, new, mine) in [("d/x", "e", "d"), ("a", "a/b", "a/c")] {
        let repo = Repo::new();
        repo.write(old, &text);
        repo.write("other", "other\n");
        repo.commit("one");
        repo.git(&["mv", old, "between"]);
        std::fs::create_dir_all(repo.0.join(new).parent().expect("a folder")).expect("its folder");
        repo.git(&["mv", "between", new]);
        let _ = std::fs::remove_dir(repo.0.join("d"));
        repo.write(mine, "mine\n");
        let chosen = [new.to_string()];
        ops::stash_push_with_options(repo.root(), Some(&chosen), false, true, None)
            .unwrap_or_else(|error| panic!("{old} to {new}: {error}"));
        assert_eq!(repo.read(mine).as_deref(), Some("mine\n"), "{old} to {new}");
        assert_eq!(
            repo.git(&["diff", "--cached", "--name-only"]),
            "",
            "{old} to {new}"
        );
    }
}

/// Patterns written by hand can leave the files at the top out of the disk: the `.gitignore` is not a new
/// one then. One deleted by hand is.
#[test]
fn changes_add_to_gitignore__keeps_the_lines_of_one_the_sparse_checkout_left_out() {
    let repo = Repo::new();
    repo.write(".gitignore", "*.key\n");
    repo.write("src/a", "a\n");
    repo.commit("one");
    repo.git(&["config", "core.sparseCheckout", "true"]);
    repo.git(&["config", "core.sparseCheckoutCone", "false"]);
    repo.write(".git/info/sparse-checkout", "/src/\n");
    repo.git(&["read-tree", "-mu", "HEAD"]);
    assert_eq!(repo.read(".gitignore"), None, "left out");
    ops::add_to_gitignore(repo.root(), "*.log").expect("added");
    assert_eq!(repo.read(".gitignore").as_deref(), Some("*.key\n*.log\n"));

    let repo = Repo::new();
    repo.write(".gitignore", "*.key\n");
    repo.commit("one");
    std::fs::remove_file(repo.0.join(".gitignore")).unwrap();
    ops::add_to_gitignore(repo.root(), "*.log").expect("added");
    assert_eq!(repo.read(".gitignore").as_deref(), Some("*.log\n"));
}
