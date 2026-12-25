//! A Hard Reset through the working tree's guard (`ops::hard_reset`, phase 2a of
//! `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`): `git reset --hard <commit>` throws away
//! the work of the tracked files and writes over what stands where the commit has its files.
//! One test per thing it throws away (in the bin first, with the bin on) and per refusal (nothing
//! touched), each checked against what Git 2.56 does; the preview names what goes, and the
//! asked reset refuses what its question did not name. Tests never reach the system's bin: a
//! folder of their own ([`ctrlgit_core::trash::stand_in_folder`]).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{
    KeptWhy, WorkingTreeAction, WorkingTreePreview, hard_reset, hard_reset_asked,
    hard_reset_unasked, reset, working_tree_preview,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin's switch and its stand-in folder are one for the process: the tests take turns.
static BIN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

/// A repository of its own, with the bin as the test asks and empty, the tests' turn held.
struct Repo {
    root: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Repo {
    fn new(bin: bool) -> Self {
        let turn = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_hard_reset_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the repository");
        let root = ctrlgit_core::git::discover::canonical_path(&dir).expect("canonical");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit Tests"]);
        git(&root, &["config", "user.email", "tests@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        git(&root, &["config", "maintenance.auto", "false"]);
        git(&root, &["config", "gc.auto", "0"]);
        Self { root, _turn: turn }
    }

    fn path(&self) -> &Path {
        &self.root
    }

    fn root(&self) -> &str {
        self.root.to_str().expect("UTF-8")
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.root, args)
    }

    fn write(&self, path: &str, content: &str) {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().expect("a parent")).expect("create folders");
        fs::write(file, content).expect("write a file");
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }

    fn exists(&self, path: &str) -> bool {
        fs::symlink_metadata(self.root.join(path)).is_ok()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
        self.head()
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }

    /// Every file under the folder (its `.git` aside, but the `.git` of a repository in it), with
    /// its content, and `git status`: what a refusal must leave as it is.
    fn state(&self) -> (BTreeMap<String, Vec<u8>>, String, String) {
        let mut files = BTreeMap::new();
        let mut pending = vec![self.root.clone()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir).expect("read a folder").flatten() {
                let path = entry.path();
                if path == self.root.join(".git") {
                    continue;
                }
                let name = path
                    .strip_prefix(&self.root)
                    .expect("under the root")
                    .to_string_lossy()
                    .replace('\\', "/");
                if entry.file_type().expect("a type").is_dir() {
                    files.insert(format!("{name}/"), Vec::new());
                    pending.push(path);
                } else {
                    files.insert(name, fs::read(&path).unwrap_or_default());
                }
            }
        }
        let status = self.git(&["status", "--porcelain=v1", "--untracked-files=all"]);
        (files, status, self.head())
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        ctrlgit_core::trash::set_discard_to_trash(false);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    // No automatic maintenance after a fixture's commit: `git maintenance run --auto --detach`
    // outlives the commit, and its `.git/objects/maintenance.lock` in a nested repository came
    // after a test's first look at the files and failed the comparison (macOS runners, phase 1d
    // of the 0.34 plan); the trace of every git process showed only the fixture's commit and
    // its maintenance in the nested repository, never a command of CtrlGit.
    let output = common::git()
        .args(["-c", "maintenance.auto=false"])
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        root.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// What the tests' bin holds, by the name each item had (`<n>-<name>` in a numbered folder): a
/// file's content, or a folder's files under `<name>/`.
fn bin() -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for operation in fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .into_iter()
        .flatten()
        .flatten()
    {
        for item in fs::read_dir(operation.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = item.file_name().to_string_lossy().into_owned();
            let name = file
                .split_once('-')
                .map_or(file.clone(), |(_, rest)| rest.to_string());
            let mut pending = vec![(item.path(), name)];
            while let Some((path, name)) = pending.pop() {
                if path.is_dir() {
                    for inner in fs::read_dir(&path).into_iter().flatten().flatten() {
                        pending.push((
                            inner.path(),
                            format!("{name}/{}", inner.file_name().to_string_lossy()),
                        ));
                    }
                } else {
                    found.insert(name, fs::read_to_string(&path).unwrap_or_default());
                }
            }
        }
    }
    found
}

fn preview(repo: &Repo, commit: &str) -> WorkingTreePreview {
    working_tree_preview(
        repo.root(),
        &WorkingTreeAction::HardReset {
            commit: commit.to_string(),
        },
    )
    .expect("the preview")
}

fn refusal(result: ctrlgit_core::AppResult<ctrlgit_core::ops::Discarded>) -> String {
    match result {
        Err(AppError::Refused(why)) => why,
        other => panic!("refused expected, got {other:?}"),
    }
}

/// Each of git's own cases, with the bin on: the staged and unstaged changes, a file staged as
/// new, one added with `git add -N`, a changed file `HEAD` has and the commit lacks, go to the bin
/// and the reset makes the working tree the commit's; what a commit holds does not go there.
#[test]
fn a_hard_reset_bins_the_work_of_the_tracked_files_and_nothing_a_commit_holds() {
    let repo = Repo::new(true);
    repo.write("unstaged.txt", "committed\n");
    repo.write("staged.txt", "committed\n");
    repo.write("both.txt", "committed\n");
    repo.write("same.txt", "committed\n");
    let target = repo.commit("target");
    repo.write("head-only-changed.txt", "in head\n");
    repo.write("head-only-clean.txt", "in head\n");
    repo.write("same.txt", "second\n");
    repo.commit("head");

    repo.write("unstaged.txt", "unstaged work\n");
    repo.write("staged.txt", "staged work\n");
    repo.git(&["add", "staged.txt"]);
    repo.write("both.txt", "staged\n");
    repo.git(&["add", "both.txt"]);
    repo.write("both.txt", "staged then edited\n");
    repo.write("new-staged.txt", "new\n");
    repo.git(&["add", "new-staged.txt"]);
    repo.write("intent.txt", "intent\n");
    repo.git(&["add", "-N", "intent.txt"]);
    repo.write("head-only-changed.txt", "in head, changed\n");

    let shown = preview(&repo, &target);
    assert_eq!(shown.refusal, None);
    assert_eq!(
        shown.lost,
        [
            "both.txt",
            "head-only-changed.txt",
            "intent.txt",
            "new-staged.txt",
            "staged.txt",
            "unstaged.txt"
        ],
        "only the work no commit holds: {shown:#?}"
    );
    assert_eq!(shown.to_trash, shown.lost);
    assert!(bin().is_empty(), "the preview moves nothing");

    let done = hard_reset(repo.root(), &target).expect("the reset");
    assert!(done.binned);
    assert_eq!(repo.head(), target);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    for file in ["unstaged.txt", "staged.txt", "both.txt", "same.txt"] {
        assert_eq!(repo.read(file).as_deref(), Some("committed\n"), "{file}");
    }
    for gone in [
        "new-staged.txt",
        "intent.txt",
        "head-only-changed.txt",
        "head-only-clean.txt",
    ] {
        assert!(!repo.exists(gone), "{gone}");
    }
    let binned = bin();
    assert_eq!(binned["unstaged.txt"], "unstaged work\n");
    assert_eq!(binned["staged.txt"], "staged work\n");
    assert_eq!(binned["both.txt"], "staged then edited\n");
    assert_eq!(binned["new-staged.txt"], "new\n");
    assert_eq!(binned["intent.txt"], "intent\n");
    assert_eq!(binned["head-only-changed.txt"], "in head, changed\n");
    assert!(
        !binned.contains_key("head-only-clean.txt") && !binned.contains_key("same.txt"),
        "what HEAD holds stays in HEAD, not in the bin: {binned:?}"
    );
}

/// While the merge is stopped the reset, which would end it, is refused (decision D32). A file in
/// conflict with no operation in progress goes to the bin.
#[test]
fn a_hard_reset_bins_a_file_in_conflict_but_never_ends_a_merge() {
    let repo = Repo::new(true);
    repo.write("f.txt", "base\n");
    let base = repo.commit("base");
    repo.git(&["checkout", "-q", "-b", "other"]);
    repo.write("f.txt", "theirs\n");
    repo.commit("theirs");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("f.txt", "ours\n");
    let ours = repo.commit("ours");
    let merge = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(repo.path())
        .output()
        .expect("run git merge");
    assert!(!merge.status.success(), "a conflict");
    let in_conflict = repo.read("f.txt").expect("the file");
    repo.write("f.txt", &format!("{in_conflict}half resolved\n"));

    let refused = hard_reset(repo.root(), &ours).expect_err("a merge is stopped");
    assert_eq!(
        refused.to_string(),
        "Nothing was reset: a merge is in progress: Continue or Abort it first, then reset."
    );
    assert!(repo.path().join(".git/MERGE_HEAD").exists());
    repo.git(&["merge", "--quit"]);
    assert_eq!(preview(&repo, &ours).lost, ["f.txt"]);
    hard_reset(repo.root(), &ours).expect("the reset");
    assert_eq!(repo.read("f.txt").as_deref(), Some("ours\n"));
    assert!(bin()["f.txt"].ends_with("half resolved\n"));
    let _ = base;
}

/// Git writes over the local changes of a file marked Assume Unchanged when the commit has the
/// index's version of it (Git 2.56: `ie_match_stat` with the mark ignored): to the bin first.
#[test]
fn a_hard_reset_bins_the_changes_of_an_assume_unchanged_file_the_commit_keeps() {
    let repo = Repo::new(true);
    repo.write("config.txt", "committed\n");
    let target = repo.commit("target");
    repo.write("other.txt", "other\n");
    repo.commit("head");
    repo.git(&["update-index", "--assume-unchanged", "config.txt"]);
    repo.write("config.txt", "local settings\n");
    assert_eq!(
        repo.git(&["status", "--porcelain"]),
        "",
        "no status shows it"
    );

    assert_eq!(preview(&repo, &target).lost, ["config.txt"]);
    hard_reset(repo.root(), &target).expect("the reset");
    assert_eq!(repo.read("config.txt").as_deref(), Some("committed\n"));
    assert_eq!(bin()["config.txt"], "local settings\n");
}

/// An untracked file and an ignored one where the commit has a file: git writes over them.
#[test]
fn a_hard_reset_bins_untracked_and_ignored_files_where_the_commit_has_a_file() {
    let repo = Repo::new(true);
    repo.write(".gitignore", "*.log\n");
    repo.write("notes.txt", "committed notes\n");
    repo.write("run.log", "committed log\n");
    repo.git(&["add", "-A"]);
    repo.git(&["add", "-f", "run.log"]);
    repo.git(&["commit", "-qm", "target"]);
    let target = repo.head();
    repo.git(&["rm", "-q", "--cached", "notes.txt", "run.log"]);
    repo.git(&["commit", "-qm", "head"]);
    repo.write("notes.txt", "my notes\n");
    repo.write("run.log", "my log\n");
    repo.write("elsewhere.txt", "untracked, in no one's way\n");
    repo.write("elsewhere.log", "ignored, in no one's way\n");

    let shown = preview(&repo, &target);
    assert_eq!(shown.lost, ["notes.txt", "run.log"]);
    hard_reset(repo.root(), &target).expect("the reset");
    assert_eq!(repo.read("notes.txt").as_deref(), Some("committed notes\n"));
    assert_eq!(repo.read("run.log").as_deref(), Some("committed log\n"));
    let binned = bin();
    assert_eq!(binned["notes.txt"], "my notes\n");
    assert_eq!(binned["run.log"], "my log\n");
    assert_eq!(
        repo.read("elsewhere.txt").as_deref(),
        Some("untracked, in no one's way\n"),
        "an untracked file nothing writes over stays, as git leaves it"
    );
    assert!(repo.exists("elsewhere.log"));
    assert_eq!(binned.len(), 2, "{binned:?}");
}

/// What stands where the commit writes a file: a folder where it has a file goes with all it
/// holds (an untracked one; a tracked one with untracked and ignored files in it), a file where
/// it has a folder goes; all to the bin first, named as put aside.
#[test]
fn a_hard_reset_bins_what_stands_where_the_commit_writes_its_files() {
    let repo = Repo::new(true);
    repo.write(".gitignore", "*.log\n");
    repo.write("was-file", "committed file\n");
    repo.write("tracked-folder", "committed file too\n");
    repo.write("was-folder/inside.txt", "committed inside\n");
    let target = repo.commit("target");
    repo.git(&["rm", "-q", "-r", "--cached", "was-file", "was-folder"]);
    fs::remove_file(repo.path().join("was-file")).expect("delete");
    fs::remove_dir_all(repo.path().join("was-folder")).expect("delete");
    repo.git(&["rm", "-q", "tracked-folder"]);
    repo.write("tracked-folder/kept.txt", "tracked in a folder\n");
    repo.commit("head");
    repo.write("was-file/deep/mine.txt", "mine\n");
    repo.write("was-file/mine.log", "ignored mine\n");
    repo.write("tracked-folder/untracked.txt", "untracked\n");
    repo.write("tracked-folder/ignored.log", "ignored\n");
    repo.write("was-folder", "a file where a folder goes\n");

    let shown = preview(&repo, &target);
    assert_eq!(shown.refusal, None, "{shown:#?}");
    assert_eq!(
        shown.aside,
        ["tracked-folder/", "was-file/", "was-folder"],
        "{shown:#?}"
    );
    for path in [
        "was-file/deep/mine.txt",
        "was-file/mine.log",
        "tracked-folder/untracked.txt",
        "tracked-folder/ignored.log",
        "was-folder",
    ] {
        assert!(shown.loses(path), "{path}: {shown:#?}");
    }
    hard_reset(repo.root(), &target).expect("the reset");
    assert_eq!(repo.read("was-file").as_deref(), Some("committed file\n"));
    assert_eq!(
        repo.read("tracked-folder").as_deref(),
        Some("committed file too\n")
    );
    assert_eq!(
        repo.read("was-folder/inside.txt").as_deref(),
        Some("committed inside\n")
    );
    let binned = bin();
    assert_eq!(binned["was-file/deep/mine.txt"], "mine\n");
    assert_eq!(binned["was-file/mine.log"], "ignored mine\n");
    assert_eq!(binned["tracked-folder/untracked.txt"], "untracked\n");
    assert_eq!(binned["tracked-folder/ignored.log"], "ignored\n");
    assert_eq!(binned["was-folder"], "a file where a folder goes\n");
}

/// With the bin off what goes is gone, as with git, and named by the preview; nothing in the bin.
#[test]
fn with_the_bin_off_a_hard_reset_throws_away_what_its_preview_names() {
    let repo = Repo::new(false);
    repo.write("f.txt", "committed\n");
    let target = repo.commit("target");
    repo.git(&["rm", "-q", "--cached", "f.txt"]);
    repo.commit("head");
    repo.write("f.txt", "untracked where the commit has a file\n");
    repo.write("g.txt", "new\n");
    repo.git(&["add", "g.txt"]);
    repo.write("d/x", "committed d/x is no more\n");

    let shown = preview(&repo, &target);
    assert_eq!(shown.lost, ["f.txt", "g.txt"]);
    assert!(shown.to_trash.is_empty() && shown.aside.is_empty());
    let done = hard_reset(repo.root(), &target).expect("the reset");
    assert!(!done.binned);
    assert_eq!(repo.read("f.txt").as_deref(), Some("committed\n"));
    assert!(!repo.exists("g.txt"));
    assert!(
        repo.exists("d/x"),
        "an untracked file in no one's way stays"
    );
    assert!(bin().is_empty());
}

/// A repository where the commit has a file, which git deletes with its history (a sound one,
/// one whose `.git` is broken, a bare one), or one git would write the commit's files into: the
/// reset is refused before anything is touched, with the bin on or off.
#[test]
fn a_hard_reset_is_refused_by_a_repository_in_its_way() {
    for bin_on in [true, false] {
        for (kind, folder) in [
            ("sound", "lib"),
            ("broken", "lib"),
            ("bare", "lib"),
            ("written into", "vendor"),
        ] {
            let repo = Repo::new(bin_on);
            repo.write("lib", "the commit's file\n");
            repo.write("vendor/x.txt", "the commit's x\n");
            repo.write("keep.txt", "committed\n");
            let target = repo.commit("target");
            repo.git(&["rm", "-q", "lib"]);
            repo.git(&["rm", "-q", "-r", "vendor"]);
            repo.commit("head");
            let dir = repo.path().join(folder);
            match kind {
                "sound" | "written into" => {
                    fs::create_dir_all(&dir).expect("a folder");
                    git(&dir, &["init", "-q", "-b", "main"]);
                    fs::write(dir.join("x.txt"), "its own x\n").expect("a file");
                    git(&dir, &["add", "x.txt"]);
                    git(
                        &dir,
                        &[
                            "-c",
                            "user.name=T",
                            "-c",
                            "user.email=t@example.invalid",
                            "commit",
                            "-qm",
                            "its history",
                        ],
                    );
                }
                "broken" => {
                    fs::create_dir_all(dir.join(".git/objects/aa")).expect("objects");
                    fs::write(dir.join(".git/objects/aa/object"), "an object").expect("object");
                    fs::write(dir.join("work.txt"), "work\n").expect("a file");
                }
                _ => {
                    git(repo.path(), &["init", "-q", "--bare", folder]);
                }
            }
            repo.write("keep.txt", "changed\n");
            let before = repo.state();

            let shown = preview(&repo, &target);
            let why = shown.refusal.clone().unwrap_or_default();
            assert!(
                why.starts_with("Nothing was reset:") && why.contains(&format!("'{folder}/'")),
                "{kind}, bin {bin_on}: {shown:#?}"
            );
            assert!(
                why.contains("CtrlGit does not delete repositories"),
                "{why}"
            );
            let refused = refusal(hard_reset(repo.root(), &target));
            assert_eq!(refused, why);
            assert_eq!(
                repo.state(),
                before,
                "{kind}, bin {bin_on}: nothing touched"
            );
            assert!(bin().is_empty());
        }
    }
}

/// A file `HEAD` and the commit both have, replaced by a repository at its very path (` T lib`,
/// `git diff` `:100644 160000`): `git reset --hard` deletes the repository with its history to
/// write the file (Git 2.56). Refused, to `HEAD` and to an older commit, with the bin on or off
/// (found by phase 5 of the restructuring's leftovers: the reset went on).
#[test]
fn a_hard_reset_is_refused_by_a_repository_where_head_has_the_file() {
    for bin_on in [true, false] {
        for to_head in [true, false] {
            let repo = Repo::new(bin_on);
            repo.write("lib", "the committed file\n");
            repo.write("keep.txt", "committed\n");
            let older = repo.commit("older");
            repo.write("keep.txt", "committed again\n");
            let head = repo.commit("head");
            fs::remove_file(repo.path().join("lib")).expect("rm lib");
            let dir = repo.path().join("lib");
            fs::create_dir_all(&dir).expect("a folder");
            git(&dir, &["init", "-q", "-b", "main"]);
            fs::write(dir.join("x.txt"), "its own x\n").expect("a file");
            git(&dir, &["add", "x.txt"]);
            git(
                &dir,
                &[
                    "-c",
                    "user.name=T",
                    "-c",
                    "user.email=t@example.invalid",
                    "commit",
                    "-qm",
                    "its history",
                ],
            );
            assert!(repo.git(&["status", "--porcelain=v1"]).contains(" T lib"));
            repo.write("keep.txt", "changed\n");
            let before = repo.state();
            let commit = if to_head { head.clone() } else { older };
            let what = format!("to HEAD {to_head}, bin {bin_on}");

            let shown = preview(&repo, &commit);
            let why = shown.refusal.clone().unwrap_or_default();
            assert!(
                why.starts_with("Nothing was reset:") && why.contains("'lib/'"),
                "{what}: {shown:#?}"
            );
            assert_eq!(refusal(hard_reset(repo.root(), &commit)), why, "{what}");
            assert_eq!(repo.state(), before, "{what}: nothing touched");
            assert!(bin().is_empty(), "{what}");
            assert_eq!(repo.head(), head, "{what}");
        }
    }
}

/// A submodule (or an embedded repository) where the commit has a file: git would delete its
/// working tree, the repository of an embedded one with it.
#[test]
fn a_hard_reset_is_refused_by_a_submodule_where_the_commit_has_a_file() {
    let repo = Repo::new(true);
    repo.write("em", "the commit's file\n");
    let target = repo.commit("target");
    repo.git(&["rm", "-q", "em"]);
    let em = repo.path().join("em");
    fs::create_dir_all(&em).expect("a folder");
    git(&em, &["init", "-q", "-b", "main"]);
    fs::write(em.join("e.txt"), "e\n").expect("a file");
    git(&em, &["add", "e.txt"]);
    git(
        &em,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "e",
        ],
    );
    repo.git(&["-c", "advice.addEmbeddedRepo=false", "add", "em"]);
    repo.git(&["commit", "-qm", "head"]);
    let before = repo.state();

    let why = refusal(hard_reset(repo.root(), &target));
    assert!(why.contains("'em/'"), "{why}");
    assert_eq!(repo.state(), before);
}

/// A file marked Skip Worktree or Assume Unchanged with local changes that the commit changes or
/// lacks: git refuses ("Entry … not uptodate. Cannot merge."); CtrlGit refuses first and says
/// why, with nothing touched. One the commit leaves as it is (Skip Worktree) stays, named kept.
#[test]
fn a_hard_reset_is_refused_by_a_marked_file_with_changes_the_commit_changes() {
    for (mark, commit_lacks_it) in [
        ("--skip-worktree", false),
        ("--skip-worktree", true),
        ("--assume-unchanged", false),
        ("--assume-unchanged", true),
    ] {
        let repo = Repo::new(true);
        if !commit_lacks_it {
            repo.write("settings.txt", "the commit's\n");
        }
        repo.write("other.txt", "committed\n");
        let target = repo.commit("target");
        repo.write("settings.txt", "head's\n");
        repo.commit("head");
        repo.git(&["update-index", mark, "settings.txt"]);
        repo.write("settings.txt", "local\n");
        repo.write("other.txt", "changed\n");
        let before = repo.state();

        let why = refusal(hard_reset(repo.root(), &target));
        assert!(
            why.starts_with("Nothing was reset:")
                && why.contains("'settings.txt'")
                && why.contains("Locally Ignored Files"),
            "{mark}: {why}"
        );
        assert_eq!(preview(&repo, &target).refusal.as_deref(), Some(&*why));
        assert_eq!(repo.state(), before, "{mark}: nothing touched");
        assert!(bin().is_empty());
    }

    // The commit has the index's version: git leaves a Skip Worktree file as it is.
    let repo = Repo::new(true);
    repo.write("settings.txt", "committed\n");
    let target = repo.commit("target");
    repo.write("other.txt", "head's\n");
    repo.commit("head");
    repo.git(&["update-index", "--skip-worktree", "settings.txt"]);
    repo.write("settings.txt", "local\n");
    let shown = preview(&repo, &target);
    assert_eq!(shown.kept_for(KeptWhy::SkipWorktree), ["settings.txt"]);
    assert!(!shown.loses("settings.txt"));
    hard_reset(repo.root(), &target).expect("the reset");
    assert_eq!(repo.read("settings.txt").as_deref(), Some("local\n"));
}

/// A marked file only touched (same content, other time stamps) that the commit changes: git
/// refuses on its stat data, which CtrlGit can't read as git does. git's own check runs before
/// the bin takes the other files: refused, nothing in the bin, nothing touched.
#[test]
fn a_touched_marked_file_the_commit_changes_is_refused_before_the_bin_takes_anything() {
    let repo = Repo::new(true);
    repo.write("settings.txt", "the commit's\n");
    let target = repo.commit("target");
    repo.write("settings.txt", "head's\n");
    repo.commit("head");
    repo.git(&["update-index", "--skip-worktree", "settings.txt"]);
    // Rewritten with the same bytes a while later: the time stamps are not the index's.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    repo.write("settings.txt", "head's\n");
    repo.write("work.txt", "new work\n");
    repo.git(&["add", "work.txt"]);
    let before = repo.state();

    let why = refusal(hard_reset(repo.root(), &target));
    assert!(
        why.contains("'settings.txt'") && why.contains("not uptodate"),
        "{why}"
    );
    assert!(bin().is_empty(), "git's check runs before the bin");
    assert_eq!(repo.state(), before);
}

/// The work inside a submodule stays, `submodule.recurse` on or not: the reset runs with it off.
#[test]
fn a_hard_reset_leaves_the_work_inside_a_submodule() {
    let repo = Repo::new(true);
    let source = repo.path().with_extension("source");
    fs::create_dir_all(&source).expect("a folder");
    git(&source, &["init", "-q", "-b", "main"]);
    fs::write(source.join("lib.txt"), "lib\n").expect("a file");
    git(&source, &["add", "lib.txt"]);
    git(
        &source,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "lib",
        ],
    );
    repo.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        source.to_str().expect("UTF-8"),
        "sub",
    ]);
    let target = repo.commit("target");
    repo.write("other.txt", "head's\n");
    repo.commit("head");
    repo.git(&["config", "submodule.recurse", "true"]);
    repo.write("sub/lib.txt", "work inside the submodule\n");

    let shown = preview(&repo, &target);
    assert!(!shown.loses("sub/lib.txt"), "{shown:#?}");
    hard_reset(repo.root(), &target).expect("the reset");
    assert_eq!(
        repo.read("sub/lib.txt").as_deref(),
        Some("work inside the submodule\n")
    );
    assert_eq!(repo.head(), target);
    let _ = fs::remove_dir_all(&source);
}

/// The asked reset reads again before its first command and refuses, with nothing touched, what
/// its question did not name: a change made since. With an empty preview (the confirmation
/// turned off) it runs only when it loses nothing.
#[test]
fn the_asked_hard_reset_refuses_what_its_question_did_not_name() {
    let repo = Repo::new(true);
    repo.write("a.txt", "committed\n");
    repo.write("b.txt", "committed\n");
    let target = repo.commit("target");
    repo.write("c.txt", "head's\n");
    repo.commit("head");
    repo.write("a.txt", "work on a\n");
    let shown = preview(&repo, &target);
    // `c.txt` is HEAD's, which the commit lacks: HEAD holds it, nothing is lost.
    assert_eq!(shown.lost, ["a.txt"]);
    repo.write("b.txt", "work on b, saved after the question\n");
    let before = repo.state();

    let why = refusal(hard_reset_asked(repo.root(), &target, &shown));
    assert!(
        why.starts_with("Nothing was reset: the working tree changed since the question")
            && why.contains("'b.txt'"),
        "{why}"
    );
    assert_eq!(repo.state(), before);
    assert!(bin().is_empty());

    // Nothing asked: refused while anything would go.
    let nothing = WorkingTreePreview::default();
    refusal(hard_reset_asked(repo.root(), &target, &nothing));
    assert_eq!(repo.state(), before);
    repo.git(&["checkout", "-q", "--", "a.txt", "b.txt"]);
    let done = hard_reset_asked(repo.root(), &target, &nothing).expect("nothing to lose");
    assert!(!done.binned);
    assert_eq!(repo.head(), target);

    // As asked: what the question named goes to the bin.
    repo.write("a.txt", "work again\n");
    let shown = preview(&repo, "HEAD");
    hard_reset_asked(repo.root(), "HEAD", &shown).expect("as asked");
    assert_eq!(bin()["a.txt"], "work again\n");
}

/// With the confirmation turned off (phase 2b, Matteo 2026-12-05) nothing is asked and nothing
/// is thrown away unasked: refused, with nothing touched, naming what would go and how to go on;
/// a reset that loses nothing runs. A refusal of the guard stays the guard's.
#[test]
fn the_unasked_hard_reset_refuses_to_throw_work_away_and_says_how_to_go_on() {
    let repo = Repo::new(true);
    repo.write("a.txt", "committed\n");
    let target = repo.commit("target");
    repo.write("c.txt", "head's\n");
    repo.commit("head");
    repo.write("a.txt", "work on a\n");
    let before = repo.state();

    let why = refusal(hard_reset_unasked(repo.root(), &target));
    assert!(
        why.starts_with("Nothing was reset: it would throw away 'a.txt', which no commit holds")
            && why.contains("the Hard Reset confirmation is off")
            && why.contains("Commit it, or stash it with the untracked files included, first")
            && why.contains("Settings → Confirmations → Hard Reset"),
        "{why}"
    );
    assert_eq!(repo.state(), before);
    assert!(bin().is_empty());

    // `c.txt` is HEAD's: nothing uncommitted goes, the reset runs.
    repo.git(&["checkout", "-q", "--", "a.txt"]);
    let done = hard_reset_unasked(repo.root(), &target).expect("nothing to lose");
    assert!(!done.binned);
    assert_eq!(repo.head(), target);
    assert!(!repo.exists("c.txt"));
    assert!(bin().is_empty());

    let why = refusal(hard_reset_unasked(repo.root(), "no-such-branch"));
    assert!(why.contains("'no-such-branch' is not a commit"), "{why}");
}

/// A version only the staging area holds, its file deleted from the disk (`git add f; rm f`), is
/// thrown away by the reset and the bin has nothing to take: the preview names it apart
/// (`lost_staged`, not in `lost`), the reset without a question refuses it, and an asked reset
/// whose question did not name it stops (counter-review of phase 2b).
#[test]
fn a_staged_version_with_no_file_on_disk_is_named_and_not_lost_unasked() {
    let repo = Repo::new(true);
    repo.write("a.txt", "committed\n");
    let head = repo.commit("head");
    repo.write("a.txt", "staged work\n");
    repo.write("n.txt", "staged as new\n");
    repo.git(&["add", "a.txt", "n.txt"]);
    fs::remove_file(repo.path().join("a.txt")).expect("delete a.txt");
    fs::remove_file(repo.path().join("n.txt")).expect("delete n.txt");
    let shown = preview(&repo, "HEAD");
    assert!(shown.lost.is_empty(), "{shown:?}");
    assert_eq!(shown.lost_staged, ["a.txt", "n.txt"]);
    let before = repo.state();

    let why = refusal(hard_reset_unasked(repo.root(), "HEAD"));
    assert!(why.contains("'a.txt', 'n.txt'"), "{why}");
    assert_eq!(repo.state(), before);

    let why = refusal(hard_reset_asked(
        repo.root(),
        "HEAD",
        &WorkingTreePreview::default(),
    ));
    assert!(
        why.contains("changed since the question") && why.contains("'a.txt'"),
        "{why}"
    );
    assert_eq!(repo.state(), before);

    hard_reset_asked(repo.root(), "HEAD", &shown).expect("as asked");
    assert_eq!(repo.head(), head);
    assert_eq!(repo.read("a.txt").as_deref(), Some("committed\n"));
    assert!(!repo.exists("n.txt"));
    assert!(bin().is_empty(), "nothing on disk to take");
}

/// Release review of 2026-12-06, I1: a version only the staging area holds whose file on disk is
/// back to `HEAD`'s content (`git add f`, then `f` edited back) is thrown away by the reset, and
/// no diff against `HEAD` sees it: the preview named nothing and the reset without a question
/// ran. It is named apart (`lost_staged`), refused unasked, and stops an asked reset whose
/// question did not name it. A reset to a commit that has that very version writes it back:
/// nothing to name.
#[test]
fn a_staged_version_whose_file_is_back_at_head_is_named_and_not_lost_unasked() {
    let repo = Repo::new(true);
    repo.write("a.txt", "staged work\n");
    let holds_it = repo.commit("holds the staged version");
    repo.write("a.txt", "committed\n");
    let target = repo.commit("target");
    repo.write("b.txt", "head\n");
    let head = repo.commit("head");
    repo.write("a.txt", "staged work\n");
    repo.git(&["add", "a.txt"]);
    repo.write("a.txt", "committed\n");

    for to in ["HEAD", target.as_str()] {
        let shown = preview(&repo, to);
        assert!(shown.lost.is_empty(), "{to}: {shown:?}");
        assert_eq!(shown.lost_staged, ["a.txt"], "{to}");
    }
    let shown = preview(&repo, &holds_it);
    assert!(shown.lost_staged.is_empty(), "{shown:?}");
    let before = repo.state();

    let why = refusal(hard_reset_unasked(repo.root(), "HEAD"));
    assert!(
        why.starts_with("Nothing was reset: it would throw away 'a.txt'"),
        "{why}"
    );
    assert_eq!(repo.state(), before);

    let why = refusal(hard_reset_asked(
        repo.root(),
        "HEAD",
        &WorkingTreePreview::default(),
    ));
    assert!(
        why.contains("changed since the question") && why.contains("'a.txt'"),
        "{why}"
    );
    assert_eq!(repo.state(), before);

    let shown = preview(&repo, "HEAD");
    hard_reset_asked(repo.root(), "HEAD", &shown).expect("as asked");
    assert_eq!(repo.head(), head);
    assert_eq!(repo.read("a.txt").as_deref(), Some("committed\n"));
    assert_eq!(repo.git(&["show", ":a.txt"]), "committed\n");
    assert!(bin().is_empty(), "nothing on disk to take");
}

/// The counter-review of the release review's I1 (06/12/2026): a staged version whose file was
/// edited again after `git add` is thrown away too, while the bin takes only what is on disk, and
/// the question said the file went to the bin "as it is now" and nothing of its staged version;
/// so with `diff.autoRefreshIndex=false`, where `git diff HEAD` lists a file back at `HEAD`'s
/// content as changed. Both are named apart (`lost_staged`, besides `lost`); a question that named
/// the file for its content on disk only no longer covers its staged version once the disk
/// changes.
#[test]
fn a_staged_version_no_file_on_disk_holds_is_named() {
    let repo = Repo::new(true);
    repo.write("a.txt", "one\n");
    repo.write("c.txt", "c committed\n");
    repo.write("d.txt", "d committed\n");
    repo.commit("head");
    repo.write("a.txt", "staged\n");
    repo.write("c.txt", "c staged\n");
    repo.write("d.txt", "d staged\n");
    repo.git(&["add", "a.txt", "c.txt", "d.txt"]);
    repo.write("a.txt", "third\n");
    repo.write("c.txt", "c committed\n");

    let shown = preview(&repo, "HEAD");
    assert_eq!(shown.lost, ["a.txt", "d.txt"], "{shown:?}");
    assert_eq!(shown.lost_staged, ["a.txt", "c.txt"], "{shown:?}");
    repo.git(&["config", "diff.autoRefreshIndex", "false"]);
    let unrefreshed = preview(&repo, "HEAD");
    assert_eq!(
        unrefreshed.lost_staged,
        ["a.txt", "c.txt"],
        "{unrefreshed:?}"
    );
    repo.git(&["config", "--unset", "diff.autoRefreshIndex"]);
    let before = repo.state();
    let why = refusal(hard_reset_unasked(repo.root(), "HEAD"));
    assert!(why.contains("'a.txt', 'c.txt', 'd.txt'"), "{why}");
    assert_eq!(repo.state(), before);

    // `d.txt` named for its content on disk, which was its staged version; edited since.
    repo.write("d.txt", "d third\n");
    let why = refusal(hard_reset_asked(repo.root(), "HEAD", &shown));
    assert!(
        why.contains("changed since the question") && why.contains("'d.txt'"),
        "{why}"
    );
    assert_eq!(repo.git(&["show", ":d.txt"]), "d staged\n");
}

/// The same counter-review: an entry of `git add -N` holds nothing. Deleted, it is not named and
/// does not stop the reset without a question (it was named lost, and refused).
#[test]
fn a_deleted_intent_to_add_entry_is_not_named_lost() {
    let ita = Repo::new(true);
    ita.write("a.txt", "one\n");
    let head = ita.commit("head");
    ita.write("n.txt", "new\n");
    ita.git(&["add", "-N", "n.txt"]);
    fs::remove_file(ita.path().join("n.txt")).expect("delete n.txt");
    let shown = preview(&ita, "HEAD");
    assert!(
        shown.lost.is_empty() && shown.lost_staged.is_empty(),
        "{shown:?}"
    );
    hard_reset_unasked(ita.root(), "HEAD").expect("nothing to lose");
    assert_eq!(ita.head(), head);
    assert!(ita.git(&["ls-files", "n.txt"]).is_empty());
}

/// A Hard Reset needs a commit: a name git does not know is refused, and so is one written like
/// an option.
#[test]
fn a_hard_reset_to_no_commit_is_refused() {
    let repo = Repo::new(false);
    repo.write("a.txt", "committed\n");
    repo.commit("one");
    let why = refusal(hard_reset(repo.root(), "no-such-branch"));
    assert!(why.contains("'no-such-branch' is not a commit"), "{why}");
    assert!(hard_reset(repo.root(), "--hard").is_err());
}

/// The reset of the other modes never throws a file away: `ops::reset` refuses `hard`, which
/// goes through the guard.
#[test]
fn ops_reset_refuses_a_hard_reset() {
    let repo = Repo::new(false);
    repo.write("a.txt", "committed\n");
    let first = repo.commit("one");
    repo.write("a.txt", "second\n");
    repo.commit("two");
    repo.write("a.txt", "work\n");
    let error = reset(repo.root(), &first, "hard").expect_err("refused");
    assert!(error.to_string().contains("hard_reset"), "{error}");
    assert_eq!(repo.read("a.txt").as_deref(), Some("work\n"));
    reset(repo.root(), &first, "mixed").expect("a mixed reset");
    assert_eq!(repo.head(), first);
    assert_eq!(repo.read("a.txt").as_deref(), Some("work\n"));
}

/// The reads a Hard Reset makes are few and do not grow with the files: a handful of git
/// processes, whatever the size of the working tree. With in-process reads off (the setting, or
/// `CTRLGIT_NO_INPROC`), the commit and `HEAD` are each one `git rev-parse` more, read twice. One of
/// them is git's own check of the commit, before the bin takes the changes (RESET-8).
#[test]
fn a_hard_reset_runs_a_handful_of_git_commands() {
    let repo = Repo::new(true);
    for n in 0..40 {
        repo.write(&format!("d{}/f{n}.txt", n % 4), "committed\n");
    }
    let target = repo.commit("target");
    for n in 0..40 {
        repo.write(&format!("d{}/f{n}.txt", n % 4), "changed\n");
    }
    let before = ctrlgit_core::get_git_command_log()
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(0);
    hard_reset(repo.root(), &target).expect("the reset");
    let commands: Vec<String> = ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > before && Path::new(&entry.repo_path) == repo.path())
        .map(|entry| entry.command)
        .collect();
    let at_most = if ctrlgit_core::git::inproc::enabled() {
        9
    } else {
        11
    };
    assert!(
        commands.len() <= at_most,
        "at most {at_most} git commands expected (in-process reads {}), {} run: {commands:#?}",
        if at_most == 9 { "on" } else { "off" },
        commands.len()
    );
    assert!(
        commands
            .iter()
            .any(|command| command.contains("submodule.recurse=false")
                && command.contains("reset --hard")),
        "{commands:#?}"
    );
    assert_eq!(bin().len(), 40);
}

/// Every test of this file again with in-process reads off (`CTRLGIT_NO_INPROC`, global to the
/// process), in a child: the commit and `HEAD` are then read by git, the fallback of the reads
/// the guard makes in process (release review of 2026-12-06, minor 6).
#[test]
fn every_test_also_without_in_process_reads() {
    if std::env::var_os("CTRLGIT_NO_INPROC").is_some() {
        return;
    }
    let child = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--skip", "every_test_also_without_in_process_reads"])
        .env("CTRLGIT_NO_INPROC", "1")
        .output()
        .expect("run the tests in a child");
    let out = String::from_utf8_lossy(&child.stdout);
    assert!(
        child.status.success() && out.contains("test result: ok") && !out.contains(" 0 passed"),
        "{out}{}",
        String::from_utf8_lossy(&child.stderr)
    );
}

/// A folder where the commit has a file named with a `:` at the top, which git reads as pathspec
/// magic unless told the names are literal: put aside and binned, never deleted unnamed
/// (counter-review of phase 2a). Linux and macOS: Windows has no such name.
#[cfg(unix)]
#[test]
fn a_folder_where_a_top_level_colon_file_goes_is_binned() {
    let repo = Repo::new(true);
    repo.write(":x", "committed\n");
    repo.write("o.txt", "o\n");
    let head = repo.commit("c");
    fs::remove_file(repo.path().join(":x")).expect("delete");
    repo.write(":x/mine.txt", "precious\n");

    let shown = preview(&repo, &head);
    assert_eq!(shown.aside, [":x/"], "{shown:#?}");
    assert!(shown.loses(":x/mine.txt"));
    hard_reset(repo.root(), &head).expect("the reset");
    assert_eq!(repo.read(":x").as_deref(), Some("committed\n"));
    assert_eq!(bin()[":x/mine.txt"], "precious\n");
}

/// A link marked Assume Unchanged, unchanged, that the commit changes: git writes the commit's
/// link, as it does without the mark; not refused for a change it does not have.
#[cfg(unix)]
#[test]
fn an_unchanged_marked_link_the_commit_changes_does_not_refuse_the_reset() {
    let repo = Repo::new(true);
    std::os::unix::fs::symlink("target1", repo.path().join("link")).expect("a link");
    let target = repo.commit("target");
    fs::remove_file(repo.path().join("link")).expect("delete");
    std::os::unix::fs::symlink("target2", repo.path().join("link")).expect("a link");
    repo.commit("head");
    // The index's time stamps settle, as git's own refresh does after a while.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    repo.git(&["update-index", "--refresh"]);
    repo.git(&["update-index", "--assume-unchanged", "link"]);

    hard_reset(repo.root(), &target).expect("the reset");
    assert_eq!(
        fs::read_link(repo.path().join("link")).expect("a link"),
        Path::new("target1")
    );
}

/// A `.git` made in a tracked folder: a reset that only puts that folder's files back as the
/// index has them leaves it, as git does; one that writes the commit's files into it is refused.
#[test]
fn a_git_made_in_a_tracked_folder_refuses_only_a_reset_that_writes_into_it() {
    let repo = Repo::new(true);
    repo.write("tools/a.txt", "a\n");
    let first = repo.commit("first");
    repo.write("tools/a.txt", "a, second\n");
    let head = repo.commit("second");
    git(&repo.path().join("tools"), &["init", "-q", "-b", "main"]);
    repo.write("tools/a.txt", "work\n");

    hard_reset(repo.root(), &head).expect("back to HEAD: nothing written into it");
    assert_eq!(repo.read("tools/a.txt").as_deref(), Some("a, second\n"));
    assert_eq!(bin()["a.txt"], "work\n");
    assert!(repo.exists("tools/.git"));

    let why = refusal(hard_reset(repo.root(), &first));
    assert!(why.contains("'tools/'"), "{why}");
}

/// Before the first commit of a branch (`checkout --orphan`), a file of the index with the
/// commit's content is no work to lose: only the changed one goes to the bin.
#[test]
fn on_an_unborn_branch_only_what_differs_from_the_commit_is_binned() {
    let repo = Repo::new(true);
    repo.write("same.txt", "committed\n");
    repo.write("edited.txt", "committed\n");
    let commit = repo.commit("c");
    repo.git(&["checkout", "-q", "--orphan", "fresh"]);
    repo.write("edited.txt", "edited on the orphan\n");

    assert_eq!(preview(&repo, &commit).lost, ["edited.txt"]);
    hard_reset(repo.root(), &commit).expect("the reset");
    assert_eq!(repo.head(), commit);
    let binned = bin();
    assert_eq!(binned["edited.txt"], "edited on the orphan\n");
    assert!(!binned.contains_key("same.txt"), "{binned:?}");
}

/// RESET-8: a commit git refuses to write here (a name of NTFS's for `.git`) took the changes to the
/// bin first, and then failed.
#[test]
fn reset_hard__a_commit_git_refuses_is_refused_before_the_bin() {
    let repo = Repo::new(true);
    repo.write("a.txt", "a1\n");
    repo.commit("base");
    let blob = repo.git(&["hash-object", "-w", "a.txt"]);
    let entry = format!("100644,{},git~1", blob.trim());
    let unprotected = ["-c", "core.protectNTFS=false"];
    let run = |args: &[&str]| repo.git(&[&unprotected[..], args].concat());
    run(&["update-index", "--add", "--cacheinfo", &entry]);
    run(&["commit", "-qm", "odd"]);
    let odd = repo.head();
    run(&["reset", "-q", "--hard", "HEAD~1"]);
    repo.write("a.txt", "work\n");
    let before = repo.state();

    let shown = preview(&repo, &odd);
    let why = refusal(hard_reset_asked(repo.root(), &odd, &shown));

    assert!(why.starts_with("Nothing was reset"), "{why}");
    assert_eq!(repo.state(), before);
    assert!(bin().is_empty(), "{:?}", bin());
}

/// A file another program holds open on Windows, without sharing its deletion (an office
/// document, a log a server writes): neither the bin nor git can move or replace it. The bin took
/// the files before it one by one and stopped there, or git wrote part of the commit's files and
/// died on it, and the working tree was left between two states (QA8; the release review of
/// 2026-12-06, minor 8, path W5). Decided (D-E): the reset looks for such files among what it
/// moves to the bin and what git writes or deletes, and refuses before anything, naming them.
/// Each case with the bin on and off: the held file is one the bin takes (changed), or one only
/// git writes (unchanged, the commit has another version of it); the bin takes `a-other.txt`
/// first, as it took the files before the held one.
#[cfg(windows)]
#[test]
fn reset_hard__a_file_held_open_refuses_before_anything_is_touched() {
    use std::os::windows::fs::OpenOptionsExt;
    for (bin_on, held) in [
        (true, "x-changed.txt"),
        (true, "x-written.txt"),
        (false, "x-written.txt"),
    ] {
        let repo = Repo::new(bin_on);
        repo.write("x-changed.txt", "one\n");
        repo.write("x-written.txt", "one\n");
        repo.write("a-other.txt", "one\n");
        let target = repo.commit("target");
        repo.write("x-changed.txt", "two\n");
        repo.write("x-written.txt", "two\n");
        repo.write("a-other.txt", "two\n");
        repo.commit("head");
        repo.write("x-changed.txt", "work\n");
        repo.write("a-other.txt", "work\n");
        // FILE_SHARE_READ only: it can be read, not renamed, deleted or replaced.
        const FILE_SHARE_READ: u32 = 1;
        let open = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(repo.path().join(held))
            .expect("open the file without sharing its deletion");
        let before = repo.state();
        let shown = preview(&repo, &target);
        let why = refusal(hard_reset_asked(repo.root(), &target, &shown));
        assert!(
            why.starts_with("Nothing was reset") && why.contains(&format!("'{held}'")),
            "bin {bin_on}, {held}: {why}"
        );
        assert_eq!(
            repo.state(),
            before,
            "bin {bin_on}, {held}: nothing touched"
        );
        assert!(bin().is_empty(), "bin {bin_on}, {held}: {:?}", bin());
        // Once the program lets go of it, the reset runs.
        drop(open);
        let shown = preview(&repo, &target);
        hard_reset_asked(repo.root(), &target, &shown).expect("the reset");
        assert_eq!(repo.head(), target);
        assert_eq!(repo.read(held).as_deref(), Some("one\n"));
    }
}
