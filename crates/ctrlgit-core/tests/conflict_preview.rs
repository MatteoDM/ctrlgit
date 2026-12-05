//! What a merge or a rebase would leave in conflict, read with `git merge-tree --write-tree`
//! and never touching the working tree, the index or a branch.

mod common;

use ctrlgit_core::ops::{
    MERGE_TREE_GIT, MERGE_TREE_TREES_GIT, conflict_preview_unavailable, git_version, preview_merge,
    preview_rebase,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_preview_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit"]);
        repo.git(&["config", "user.email", "ctrlgit@example.invalid"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.write("a.txt", "a\n");
        repo.write("sp ace.txt", "one\n");
        repo.write("b.txt", "b\n");
        repo.commit("base");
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
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn write(&self, file: &str, content: &str) {
        fs::write(self.0.join(file), content).unwrap();
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// What a preview must leave as it was: HEAD, every branch, the index and the files.
    fn state(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}",
            self.git(&["rev-parse", "HEAD"]),
            self.git(&["for-each-ref", "--format=%(refname) %(objectname)"]),
            self.git(&["status", "--porcelain=v1", "--untracked-files=all"]),
            fs::read_to_string(self.0.join("a.txt")).unwrap()
        )
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn has(repo: &Repo, needed: (u32, u32)) -> bool {
    git_version(repo.root()).is_some_and(|(major, minor, _)| (major, minor) >= needed)
}

#[test]
fn a_merge_preview_lists_the_conflicts_and_touches_nothing() {
    let repo = Repo::new("merge");
    if !has(&repo, MERGE_TREE_GIT) {
        return;
    }
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("a.txt", "side\n");
    repo.write("sp ace.txt", "side\n");
    repo.commit("side");
    repo.git(&["checkout", "-q", "-b", "clean", "main"]);
    repo.write("b.txt", "clean\n");
    repo.commit("clean");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("a.txt", "main\n");
    repo.write("sp ace.txt", "main\n");
    repo.commit("main");
    // An uncommitted change and a staged one stay as they are.
    repo.write("b.txt", "staged\n");
    repo.git(&["add", "b.txt"]);
    repo.write("new.txt", "untracked\n");
    let before = repo.state();

    let preview = preview_merge(repo.root(), "main", "side").expect("preview a conflict");
    assert_eq!(preview.conflicts, ["a.txt", "sp ace.txt"]);
    let preview = preview_merge(repo.root(), "main", "clean").expect("preview a clean merge");
    assert!(preview.conflicts.is_empty());
    assert_eq!(repo.state(), before, "nothing changed");
    assert!(preview_merge(repo.root(), "main", "--abort").is_err());
    assert!(preview_merge(repo.root(), "main", "nowhere").is_err());
}

/// The preview of *Merge 'b' into 'a'* reads the branch the button merges, not a tag of its name
/// (`git merge-tree a b` takes the tag first, as `git merge b` does).
#[test]
fn a_merge_preview_reads_the_branch_not_a_tag_of_its_name() {
    let repo = Repo::new("merge_tag");
    if !has(&repo, MERGE_TREE_GIT) {
        return;
    }
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("a.txt", "side\n");
    repo.commit("side");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("a.txt", "main\n");
    repo.commit("main");
    repo.git(&["tag", "side", &base]);
    let preview = preview_merge(repo.root(), "HEAD", "side").expect("preview");
    assert_eq!(
        preview.conflicts,
        ["a.txt"],
        "the tag side would merge cleanly"
    );
    // Named in full, the tag is the tag.
    let preview = preview_merge(repo.root(), "HEAD", "refs/tags/side").expect("preview");
    assert!(preview.conflicts.is_empty());
}

#[test]
fn a_rebase_preview_says_which_commit_stops_on_which_files() {
    let repo = Repo::new("rebase");
    if !has(&repo, MERGE_TREE_TREES_GIT) {
        return;
    }
    repo.git(&["checkout", "-q", "-b", "topic"]);
    repo.write("b.txt", "topic one\n");
    repo.commit("one");
    repo.write("a.txt", "topic two\n");
    let two = repo.commit("two");
    repo.write("b.txt", "topic three\n");
    repo.commit("three");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("a.txt", "main\n");
    repo.commit("main");
    let before = repo.state();

    let preview = preview_rebase(repo.root(), "main", "topic").expect("preview");
    assert_eq!(preview.commits, 3);
    assert_eq!(preview.checked, 2, "replayed up to the conflict");
    let stop = preview.stop.expect("the second commit conflicts");
    assert_eq!(stop.index, 2);
    assert_eq!(stop.hash, two);
    assert_eq!(stop.subject, "two");
    assert_eq!(stop.conflicts, ["a.txt"]);
    assert_eq!(repo.state(), before, "nothing changed");

    // A commit main already has (cherry-picked) is left out, as git rebase leaves it.
    repo.git(&["cherry-pick", "topic~2"]);
    let preview = preview_rebase(repo.root(), "main", "topic").expect("preview");
    assert_eq!(preview.commits, 2);
    assert_eq!(preview.stop.expect("still two").index, 1);

    // Onto a branch that has it all: nothing to replay.
    let preview = preview_rebase(repo.root(), "topic", "main~2").expect("preview");
    assert_eq!(preview.commits, 0);
    assert!(preview.stop.is_none());
}

#[test]
fn an_old_git_is_said_before_the_preview_runs() {
    assert_eq!(
        conflict_preview_unavailable(None),
        None,
        "unknown: let git say"
    );
    assert_eq!(conflict_preview_unavailable(Some((2, 38, 0))), None);
    assert_eq!(
        conflict_preview_unavailable(Some((2, 34, 1))).as_deref(),
        Some(
            "Previewing conflicts needs Git 2.38 or newer (git merge-tree --write-tree); this is 2.34"
        )
    );
}
