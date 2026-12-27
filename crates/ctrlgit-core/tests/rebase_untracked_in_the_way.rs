//! A rebase whose replayed commits track paths the working tree has as untracked files: the
//! folder the branch's first commits tracked and a later one ignored, still on disk with the
//! build's output. git stops at the first such commit ("untracked working tree files would be
//! overwritten by merge"), or, when the base ignores the folder too, overwrites the files and
//! deletes them at the commit that stopped tracking them. CtrlGit sets them aside in the Git
//! directory and puts them back once the rebase is over, so they stay where they were
//! (`ops::set_aside`).

mod common;

use ctrlgit_core::ops::{
    Replay, Restored, SET_ASIDE_DIR, abort_operation, continue_operation, has_set_aside, rebase,
    restore_set_aside, set_aside_for_replay, worktree_prune, worktree_remove,
};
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
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_rebase_in_the_way_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let repo = Self(root);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit Test"]);
        repo.git(&["config", "user.email", "ctrlgit-test@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.write("a.txt", "a\n");
        repo.commit_all("base");
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    fn commit_all(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn set_aside_dir(&self) -> PathBuf {
        self.0.join(".git").join(SET_ASIDE_DIR)
    }

    /// `feature`: commit A tracks `gen/f1` and `gen/f2`, B adds `b.txt`, C ignores `gen/` and
    /// stops tracking it (`git rm --cached`), D adds `d.txt`. `main` moves on with `m.txt`
    /// (and ignores `gen/` too when `main_ignores`). Checked out: `feature`, with the folder
    /// still on disk, `gen/f1` changed since and `gen/extra` new: the build's output.
    fn formerly_tracked_folder(main_ignores: bool) -> Self {
        let repo = Self::new();
        repo.git(&["switch", "-q", "-c", "feature"]);
        repo.write("gen/f1", "generated 1\n");
        repo.write("gen/f2", "generated 2\n");
        repo.commit_all("A: add gen");
        repo.write("b.txt", "b\n");
        repo.commit_all("B");
        repo.write(".gitignore", "gen/\n");
        repo.git(&["rm", "-r", "-q", "--cached", "gen"]);
        repo.commit_all("C: ignore gen");
        repo.write("d.txt", "d\n");
        repo.commit_all("D");
        repo.git(&["switch", "-q", "main"]);
        // The switch to main left the ignored folder where it was.
        repo.write("m.txt", "m\n");
        repo.git(&["add", "m.txt"]);
        if main_ignores {
            repo.write(".gitignore", "gen/\n");
            repo.git(&["add", ".gitignore"]);
        }
        repo.git(&["commit", "-q", "-m", "main moves on"]);
        repo.git(&["switch", "-q", "feature"]);
        repo.write("gen/f1", "MY BUILD OUTPUT\n");
        repo.write("gen/extra", "extra\n");
        repo
    }

    fn subjects(&self, range: &str) -> Vec<String> {
        self.git(&["log", "--format=%s", "--reverse", range])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn tracked(&self) -> String {
        self.git(&["ls-files"])
    }
}

fn assert_build_output_kept(repo: &Repo) {
    assert_eq!(repo.read("gen/f1").as_deref(), Some("MY BUILD OUTPUT\n"));
    assert_eq!(repo.read("gen/f2").as_deref(), Some("generated 2\n"));
    assert_eq!(repo.read("gen/extra").as_deref(), Some("extra\n"));
    assert!(!repo.set_aside_dir().exists(), "nothing left aside");
    assert!(!has_set_aside(repo.root()));
}

#[test]
fn a_folder_tracked_then_ignored_does_not_stop_the_rebase_and_stays_on_disk() {
    let repo = Repo::formerly_tracked_folder(false);
    rebase(repo.root(), "main", None).expect("the rebase gets through");
    assert_eq!(
        repo.subjects("main..feature"),
        ["A: add gen", "B", "C: ignore gen", "D"]
    );
    assert!(
        repo.git(&["merge-base", "--is-ancestor", "main", "feature"])
            .is_empty()
    );
    // The result is the one git gives with the folder deleted first: nothing of it tracked.
    assert!(!repo.tracked().contains("gen/"));
    assert!(repo.tracked().contains("m.txt"));
    assert_build_output_kept(&repo);
}

#[test]
fn a_base_that_ignores_the_folder_too_no_longer_loses_its_files() {
    // git alone overwrites the ignored files at A and deletes them at C, without a word.
    let repo = Repo::formerly_tracked_folder(true);
    rebase(repo.root(), "main", None).expect("the rebase gets through");
    assert!(!repo.tracked().contains("gen/"));
    assert_build_output_kept(&repo);
}

/// RESET-5 of the search for lost work: with a cherry-pick stopped because it was empty the working tree is
/// clean, git starts the rebase, and the folder was not set aside: its files were gone.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn rebase_onto__is_refused_while_an_empty_cherry_pick_is_stopped() {
    let repo = Repo::formerly_tracked_folder(true);
    for branch in ["main", "feature"] {
        repo.git(&["switch", "-q", branch]);
        repo.write("same.txt", "same\n");
        repo.git(&["add", "same.txt"]);
        repo.git(&["commit", "-q", "-m", "the same on both"]);
    }
    repo.write("gen/f1", "MY BUILD OUTPUT\n");
    repo.write("gen/f2", "generated 2\n");
    repo.write("gen/extra", "extra\n");
    let picked = common::git()
        .args(["cherry-pick", "main"])
        .current_dir(&repo.0)
        .output()
        .expect("start git");
    assert!(!picked.status.success(), "nothing to pick: it stops");
    let error = rebase(repo.root(), "main", None)
        .expect_err("refused")
        .to_string();
    assert!(error.contains("cherry-pick is in progress"), "{error}");
    assert_build_output_kept(&repo);
}

/// The menus name branches: `git rebase main` takes a tag `main` first ("refname 'main' is
/// ambiguous") and said "Current branch feature is up to date" with the tag on the old base.
#[test]
fn the_base_named_as_a_branch_is_the_branch_not_a_tag_of_its_name() {
    let repo = Repo::formerly_tracked_folder(false);
    repo.git(&["tag", "main", "refs/heads/main~1"]);
    rebase(repo.root(), "main", None).expect("the rebase gets through");
    assert_eq!(
        repo.subjects("refs/heads/main..feature"),
        ["A: add gen", "B", "C: ignore gen", "D"]
    );
    assert_eq!(
        repo.git(&["rev-parse", "refs/heads/feature~4"]),
        repo.git(&["rev-parse", "refs/heads/main"])
    );
    assert_build_output_kept(&repo);

    // A tag named in full or a commit, chosen on purpose, is still what the branch goes onto.
    let repo = Repo::formerly_tracked_folder(false);
    repo.git(&["tag", "main", "refs/heads/main"]);
    let again = repo.git(&[
        "commit-tree",
        "-p",
        "refs/heads/main",
        "-m",
        "main again",
        "refs/heads/main^{tree}",
    ]);
    repo.git(&["update-ref", "refs/heads/main", again.trim()]);
    rebase(repo.root(), "refs/tags/main", None).expect("onto the tag main, named in full");
    let tag = repo.git(&["rev-parse", "refs/tags/main"]);
    assert_eq!(repo.git(&["rev-parse", "refs/heads/feature~4"]), tag);
    assert_ne!(tag.trim(), again.trim());
    rebase(repo.root(), again.trim(), None).expect("onto a commit");
    assert_eq!(
        repo.git(&["rev-parse", "refs/heads/feature~4"]).trim(),
        again.trim()
    );
    assert_build_output_kept(&repo);
}

/// The branch rewritten, named with a tag of its name beside it: git checks the branch out (it
/// takes `<branch>` as a branch first), and the files its commits track on the way are read
/// from the branch too, not from the tag, or nothing was set aside and git stopped on them.
#[test]
fn the_branch_rewritten_is_the_branch_not_a_tag_of_its_name() {
    let repo = Repo::formerly_tracked_folder(false);
    repo.git(&["tag", "feature", "refs/heads/main"]);
    repo.git(&["switch", "-q", "main"]);
    rebase(repo.root(), "main", Some("feature")).expect("the rebase gets through");
    assert_eq!(repo.git(&["branch", "--show-current"]).trim(), "feature");
    assert_eq!(
        repo.subjects("refs/heads/main..refs/heads/feature"),
        ["A: add gen", "B", "C: ignore gen", "D"]
    );
    assert!(!repo.tracked().contains("gen/"));
    assert_build_output_kept(&repo);
}

/// The conflict preview of *Rebase onto* reads the branch its button rebases onto, not a tag of
/// its name; and with no tag beside it the branch is named to git as the user named it, so the
/// `pre-rebase` hook and the reflog read what `git rebase main` gives them.
#[test]
fn the_conflict_preview_reads_the_branch_and_an_unambiguous_name_is_kept() {
    let repo = Repo::new();
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.write("a.txt", "feature\n");
    repo.commit_all("feature edits a");
    repo.git(&["switch", "-q", "main"]);
    repo.write("a.txt", "main\n");
    repo.commit_all("main edits a");
    repo.git(&["switch", "-q", "feature"]);
    let preview = ctrlgit_core::ops::preview_rebase(repo.root(), "main", "HEAD").expect("preview");
    // A git older than 2.45 replays no trees: nothing to compare then.
    assert!(
        preview.stop.is_some() || preview.not_replayed,
        "{preview:?}"
    );
    repo.git(&["tag", "main", "refs/heads/main~1"]);
    let preview = ctrlgit_core::ops::preview_rebase(repo.root(), "main", "HEAD").expect("preview");
    assert!(
        preview.stop.is_some() || preview.not_replayed,
        "the tag main is the base: no conflict there, {preview:?}"
    );
    repo.git(&["tag", "-d", "main"]);

    let hook = repo.0.join(".git").join("hooks").join("pre-rebase");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(
        &hook,
        "#!/bin/sh\necho \"$1\" > .git/pre-rebase-args\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }
    rebase(repo.root(), "main", None).expect_err("the hook refuses the rebase");
    assert_eq!(
        fs::read_to_string(repo.0.join(".git").join("pre-rebase-args"))
            .unwrap()
            .trim(),
        "main"
    );
}

#[test]
fn files_stay_aside_while_the_rebase_stops_and_come_back_when_it_is_aborted() {
    let repo = Repo::formerly_tracked_folder(false);
    // A conflict at B: main changes b.txt too.
    repo.git(&["switch", "-q", "main"]);
    repo.write("b.txt", "main's b\n");
    repo.git(&["add", "b.txt"]);
    repo.git(&["commit", "-q", "-m", "main's b"]);
    repo.git(&["switch", "-q", "feature"]);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    assert!(rebase(repo.root(), "main", None).is_err(), "stops at B");
    assert!(
        has_set_aside(repo.root()),
        "aside while the rebase is in progress"
    );
    assert_eq!(restore_set_aside(repo.root()).unwrap(), Restored::default());
    assert!(
        has_set_aside(repo.root()),
        "not put back while it is in progress"
    );
    abort_operation(repo.root(), "rebase").expect("abort");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert_build_output_kept(&repo);
}

#[test]
fn files_come_back_when_the_rebase_is_continued_to_its_end() {
    let repo = Repo::formerly_tracked_folder(false);
    repo.git(&["switch", "-q", "main"]);
    repo.write("b.txt", "main's b\n");
    repo.git(&["add", "b.txt"]);
    repo.git(&["commit", "-q", "-m", "main's b"]);
    repo.git(&["switch", "-q", "feature"]);
    assert!(rebase(repo.root(), "main", None).is_err(), "stops at B");
    repo.write("b.txt", "resolved\n");
    repo.git(&["add", "b.txt"]);
    continue_operation(repo.root(), "rebase", None).expect("continue to the end");
    assert_eq!(repo.read("b.txt").as_deref(), Some("resolved\n"));
    assert!(!repo.tracked().contains("gen/"));
    assert_build_output_kept(&repo);
}

#[test]
fn a_rebase_ended_in_a_terminal_leaves_them_for_the_next_restore() {
    let repo = Repo::formerly_tracked_folder(false);
    repo.git(&["switch", "-q", "main"]);
    repo.write("b.txt", "main's b\n");
    repo.git(&["add", "b.txt"]);
    repo.git(&["commit", "-q", "-m", "main's b"]);
    repo.git(&["switch", "-q", "feature"]);
    assert!(rebase(repo.root(), "main", None).is_err());
    repo.git(&["rebase", "--abort"]);
    assert!(has_set_aside(repo.root()));
    assert_eq!(
        restore_set_aside(repo.root()).unwrap(),
        Restored {
            put_back: 2,
            kept: None
        }
    );
    assert_build_output_kept(&repo);
}

/// `path` cannot be moved while this lives: on Windows opened with read sharing only, as Excel,
/// Visual Studio or an antivirus open a file; elsewhere its folder is read-only.
struct InUse {
    #[cfg(windows)]
    _file: fs::File,
    #[cfg(not(windows))]
    folder: PathBuf,
}

/// `None` where this system cannot stop the move (root ignores a read-only folder).
fn hold(path: &Path) -> Option<InUse> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let file = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
            .expect("open the file without sharing its deletion");
        Some(InUse { _file: file })
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = path.parent().unwrap().to_path_buf();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        let probe = folder.join(".probe");
        if fs::write(&probe, "").is_ok() {
            let _ = fs::remove_file(&probe);
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
            eprintln!("skipped: a read-only folder does not stop this user (root)");
            return None;
        }
        Some(InUse { folder })
    }
}

#[cfg(not(windows))]
impl Drop for InUse {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o755));
    }
}

#[test]
fn a_file_in_the_way_another_program_holds_stops_the_rebase_before_it_starts() {
    // git would stop at A on the held file ("unable to unlink", or "would be overwritten"); a
    // Continue (or *File in Use*'s Retry) once it is closed wrote over an ignored one at A and
    // deleted it at B.
    for main_ignores in [true, false] {
        let repo = Repo::new();
        repo.git(&["switch", "-q", "-c", "feature"]);
        repo.write("gen/f1", "generated 1\n");
        repo.write("gen/held/f2", "generated 2\n");
        repo.commit_all("A: add gen");
        repo.write(".gitignore", "gen/\n");
        repo.git(&["rm", "-r", "-q", "--cached", "gen"]);
        repo.commit_all("B: ignore gen");
        repo.git(&["switch", "-q", "main"]);
        repo.write("m.txt", "m\n");
        repo.git(&["add", "m.txt"]);
        if main_ignores {
            repo.write(".gitignore", "gen/\n");
            repo.git(&["add", ".gitignore"]);
        }
        repo.git(&["commit", "-q", "-m", "main moves on"]);
        repo.git(&["switch", "-q", "feature"]);
        repo.write("gen/f1", "MY BUILD 1\n");
        repo.write("gen/held/f2", "MY BUILD 2\n");
        let tip = repo.git(&["rev-parse", "HEAD"]);
        let Some(held) = hold(&repo.0.join("gen/held/f2")) else {
            return;
        };
        let error = rebase(repo.root(), "main", None)
            .expect_err("refused before it starts")
            .to_string();
        drop(held);
        assert!(error.contains("Nothing was rebased"), "{error}");
        assert!(error.contains("'gen/held/f2'"), "{error}");
        assert!(!error.contains("'gen/f1'"), "moved, then put back: {error}");
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip, "nothing rebased");
        assert!(!repo.0.join(".git/rebase-merge").exists());
        assert_eq!(repo.read("gen/f1").as_deref(), Some("MY BUILD 1\n"));
        assert_eq!(repo.read("gen/held/f2").as_deref(), Some("MY BUILD 2\n"));
        assert!(!repo.set_aside_dir().exists(), "nothing left aside");
        // Closed, the rebase gets through and keeps both.
        rebase(repo.root(), "main", None).expect("the rebase gets through");
        assert_eq!(repo.read("gen/f1").as_deref(), Some("MY BUILD 1\n"));
        assert_eq!(repo.read("gen/held/f2").as_deref(), Some("MY BUILD 2\n"));
        assert!(!repo.set_aside_dir().exists());
    }
}

#[test]
fn a_held_file_stops_the_interactive_rebase_before_it_starts_too() {
    // *Drop Commit…* replays A, which tracks gen/f2.
    let repo = Repo::formerly_tracked_folder(false);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let b = repo.git(&["rev-parse", "HEAD~2"]).trim().to_string();
    let Some(held) = hold(&repo.0.join("gen/f2")) else {
        return;
    };
    let error = ctrlgit_core::interactive_rebase::drop_commits(repo.root(), &[b])
        .expect_err("refused before it starts")
        .to_string();
    drop(held);
    assert!(error.contains("Nothing was rebased"), "{error}");
    assert!(error.contains("'gen/f2'"), "{error}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip, "nothing dropped");
    assert!(!repo.0.join(".git/rebase-merge").exists());
    assert!(
        !repo.0.join(".git/ctrlgit-rebase").exists(),
        "work dir removed"
    );
    assert_build_output_kept(&repo);
}

/// A rebase of `feature` (which ignores nothing) onto `main`, which tracks `config.json`; the
/// working tree has its own untracked `config.json`, ignored when `ignored`.
fn base_tracks_a_file_of_the_working_tree(ignored: bool) -> Repo {
    let repo = Repo::new();
    repo.git(&["switch", "-q", "-c", "feature"]);
    if ignored {
        repo.write(".gitignore", "config.json\n");
        repo.commit_all("ignore config.json");
    } else {
        repo.write("f.txt", "f\n");
        repo.commit_all("f");
    }
    repo.git(&["switch", "-q", "main"]);
    repo.write("config.json", "TEMPLATE\n");
    repo.commit_all("main tracks config.json");
    repo.git(&["switch", "-q", "feature"]);
    repo.write("config.json", "MINE\n");
    repo
}

#[test]
fn a_file_the_result_tracks_is_left_to_git_refused_when_untracked() {
    // The result tracks it for good: not in the rebase's way only on its way. git refuses, as
    // a checkout would, and so does CtrlGit, with nothing moved.
    let repo = base_tracks_a_file_of_the_working_tree(false);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let error = rebase(repo.root(), "main", None).expect_err("git refuses");
    assert!(
        error.to_string().contains("would be overwritten"),
        "{error}"
    );
    let _ = abort_operation(repo.root(), "rebase");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert_eq!(repo.read("config.json").as_deref(), Some("MINE\n"));
    assert!(!repo.set_aside_dir().exists());
}

#[test]
fn a_file_the_result_tracks_is_left_to_git_overwritten_when_ignored() {
    // git takes an ignored file for expendable, at a rebase as at a checkout: CtrlGit does not
    // change what git does with a file the result tracks.
    let repo = base_tracks_a_file_of_the_working_tree(true);
    rebase(repo.root(), "main", None).expect("git gets through");
    assert_eq!(repo.read("config.json").as_deref(), Some("TEMPLATE\n"));
    assert!(!repo.set_aside_dir().exists());
}

#[test]
fn nothing_is_set_aside_while_another_operation_is_in_progress() {
    // A cherry-pick stopped on a conflict on `feature`, the folder on disk: the rebase git then
    // refuses must not take the files away to wait for the end of that other operation.
    let repo = Repo::formerly_tracked_folder(false);
    repo.git(&["switch", "-q", "main"]);
    repo.write("b.txt", "main's b\n");
    repo.git(&["add", "b.txt"]);
    repo.git(&["commit", "-q", "-m", "main's b"]);
    repo.git(&["switch", "-q", "feature"]);
    let picked = common::git()
        .args(["cherry-pick", "main"])
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(!picked.status.success(), "the pick stops on b.txt");
    assert!(
        rebase(repo.root(), "main", None).is_err(),
        "git refuses the rebase"
    );
    assert!(!repo.set_aside_dir().exists());
    assert_eq!(repo.read("gen/f1").as_deref(), Some("MY BUILD OUTPUT\n"));
    assert_eq!(repo.read("gen/f2").as_deref(), Some("generated 2\n"));
}

#[test]
fn a_dropped_commit_of_the_interactive_rebase_gets_through_too() {
    let repo = Repo::formerly_tracked_folder(false);
    let b = repo.git(&["rev-parse", "HEAD~2"]).trim().to_string();
    ctrlgit_core::interactive_rebase::drop_commits(repo.root(), &[b]).expect("drop B");
    assert_eq!(
        repo.subjects("main..feature"),
        ["A: add gen", "C: ignore gen", "D"]
    );
    assert_build_output_kept(&repo);
}

#[test]
fn a_nested_repository_in_the_way_is_never_moved() {
    // main tracks `lib/x`; on feature, `lib` is a repository of its own, untracked.
    let repo = Repo::new();
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.write("f.txt", "f\n");
    repo.commit_all("f");
    repo.git(&["switch", "-q", "main"]);
    repo.write("lib/x", "tracked x\n");
    repo.commit_all("main tracks lib/x");
    repo.git(&["switch", "-q", "feature"]);
    let nested = repo.0.join("lib");
    fs::create_dir_all(&nested).unwrap();
    let out = common::git()
        .args(["init", "-q"])
        .current_dir(&nested)
        .output()
        .unwrap();
    assert!(out.status.success());
    fs::write(nested.join("x"), "nested x\n").unwrap();
    let _ = rebase(repo.root(), "main", None);
    let _ = abort_operation(repo.root(), "rebase");
    assert_eq!(
        fs::read_to_string(nested.join("x")).ok().as_deref(),
        Some("nested x\n")
    );
    assert!(nested.join(".git").is_dir());
    assert!(!repo.set_aside_dir().exists());
}

#[test]
fn a_rebase_with_nothing_in_the_way_sets_nothing_aside() {
    let repo = Repo::formerly_tracked_folder(false);
    fs::remove_dir_all(repo.0.join("gen")).unwrap();
    rebase(repo.root(), "main", None).expect("rebase");
    assert!(!repo.set_aside_dir().exists());
    assert!(!Path::new(&repo.0.join("gen")).exists());
}

#[test]
fn a_file_made_in_its_place_before_the_restore_is_never_overwritten() {
    let repo = Repo::formerly_tracked_folder(false);
    repo.git(&["switch", "-q", "main"]);
    repo.write("b.txt", "main's b\n");
    repo.git(&["add", "b.txt"]);
    repo.git(&["commit", "-q", "-m", "main's b"]);
    repo.git(&["switch", "-q", "feature"]);
    assert!(rebase(repo.root(), "main", None).is_err(), "stops at B");
    // Aborted in a terminal, then a build writes the folder again before CtrlGit looks.
    repo.git(&["rebase", "--abort"]);
    repo.write("gen/f1", "NEW BUILD\n");
    let restored = restore_set_aside(repo.root()).unwrap();
    assert_eq!(restored.put_back, 1, "gen/f2");
    let message = restored.kept.expect("says what it kept");
    assert!(
        message.starts_with("1 untracked file(s) set aside"),
        "{message}"
    );
    assert!(
        message.contains("another file is in their place now"),
        "{message}"
    );
    assert!(message.contains("'gen/f1'"), "{message}");
    assert_eq!(repo.read("gen/f1").as_deref(), Some("NEW BUILD\n"));
    assert_eq!(repo.read("gen/f2").as_deref(), Some("generated 2\n"));
    let kept = fs::read_dir(repo.set_aside_dir())
        .unwrap()
        .flatten()
        .map(|run| run.path().join("files").join("gen/f1"))
        .find(|path| path.exists())
        .expect("the earlier copy is kept");
    assert_eq!(fs::read_to_string(kept).unwrap(), "MY BUILD OUTPUT\n");
    // Said once.
    assert!(!has_set_aside(repo.root()));
    assert_eq!(restore_set_aside(repo.root()).unwrap(), Restored::default());
}

#[test]
fn a_deletion_the_base_already_has_is_left_out_as_git_leaves_it_out() {
    // `feature` deletes `p.txt`; `main` makes the same deletion, then adds `p.txt` again. The
    // rebase skips feature's deletion as already applied: the result tracks `p.txt`, so the
    // untracked one in the working tree is git's to refuse, never set aside.
    let repo = Repo::new();
    repo.write("p.txt", "base\n");
    repo.commit_all("base tracks p");
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.git(&["rm", "-q", "p.txt"]);
    repo.git(&["commit", "-q", "-m", "feature deletes p"]);
    repo.write("c.txt", "c\n");
    repo.commit_all("C");
    repo.git(&["switch", "-q", "main"]);
    repo.git(&["rm", "-q", "p.txt"]);
    repo.git(&["commit", "-q", "-m", "main deletes p"]);
    repo.write("p.txt", "upstream\n");
    repo.commit_all("main adds p again");
    repo.git(&["switch", "-q", "feature"]);
    repo.write("p.txt", "MINE\n");
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let error = rebase(repo.root(), "main", None).expect_err("git refuses");
    assert!(
        error.to_string().contains("would be overwritten"),
        "{error}"
    );
    let _ = abort_operation(repo.root(), "rebase");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert_eq!(repo.read("p.txt").as_deref(), Some("MINE\n"));
    assert!(!repo.set_aside_dir().exists());
}

#[test]
fn signed_commits_shown_with_their_signature_are_read_all_the_same() {
    // `log.showSignature` puts gpg's words before each commit's first status: the deletion of
    // a commit whose only change it is must still be seen.
    let repo = Repo::new();
    let key = repo.0.join(".git").join("test_key");
    if !common::make_ssh_key(&key) {
        return;
    }
    let public = fs::read_to_string(key.with_extension("pub")).unwrap();
    let allowed = repo.0.join(".git").join("allowed_signers");
    fs::write(&allowed, format!("ctrlgit-test@example.invalid {public}")).unwrap();
    repo.git(&["config", "gpg.format", "ssh"]);
    repo.git(&["config", "user.signingkey", key.to_str().unwrap()]);
    repo.git(&[
        "config",
        "gpg.ssh.allowedSignersFile",
        allowed.to_str().unwrap(),
    ]);
    repo.git(&["config", "commit.gpgsign", "true"]);
    repo.git(&["config", "log.showSignature", "true"]);
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.write("gen/f1", "generated\n");
    repo.commit_all("A: add gen");
    // The deletion alone in its commit, the ignore in the next.
    repo.git(&["rm", "-q", "--cached", "gen/f1"]);
    repo.git(&["commit", "-q", "-m", "C: stop tracking gen/f1"]);
    repo.write(".gitignore", "gen/\n");
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "-q", "-m", "C2: ignore gen"]);
    repo.git(&["switch", "-q", "main"]);
    repo.write(".gitignore", "gen/\n");
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "-q", "-m", "main ignores gen"]);
    repo.git(&["switch", "-q", "feature"]);
    repo.write("gen/f1", "MY BUILD\n");
    rebase(repo.root(), "main", None).expect("the rebase gets through");
    assert_eq!(repo.read("gen/f1").as_deref(), Some("MY BUILD\n"));
    assert!(!repo.set_aside_dir().exists());
}

#[test]
fn a_path_only_deleted_on_the_way_is_left_where_it_is() {
    // The base tracked `config.json`; both branches stop tracking it, with different commits,
    // and conflict on `x.txt`. git never writes `config.json` during this rebase: the user's
    // ignored copy stays on disk while it is stopped, as with plain git.
    let repo = Repo::new();
    repo.write("config.json", "template\n");
    repo.write("x.txt", "base\n");
    repo.commit_all("base tracks config.json");
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.git(&["rm", "-q", "--cached", "config.json"]);
    repo.write(".gitignore", "config.json\n");
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "-q", "-m", "feature stops tracking config.json"]);
    repo.write("x.txt", "feature\n");
    repo.git(&["commit", "-q", "-am", "F"]);
    repo.git(&["switch", "-q", "main"]);
    repo.git(&["rm", "-q", "--cached", "config.json"]);
    repo.write(".gitignore", "config.json\n# main\n");
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "-q", "-m", "main stops tracking config.json"]);
    repo.write("x.txt", "main\n");
    repo.git(&["commit", "-q", "-am", "main's x"]);
    repo.git(&["switch", "-q", "feature"]);
    repo.write("config.json", "MY LOCAL CONFIG\n");
    assert!(
        rebase(repo.root(), "main", None).is_err(),
        "stops on a conflict"
    );
    assert_eq!(
        repo.read("config.json").as_deref(),
        Some("MY LOCAL CONFIG\n")
    );
    assert!(!repo.set_aside_dir().exists());
    let _ = abort_operation(repo.root(), "rebase");
    assert_eq!(
        repo.read("config.json").as_deref(),
        Some("MY LOCAL CONFIG\n")
    );
}

fn plan(
    repo: &Repo,
    range: &str,
    edit_last: bool,
) -> Vec<ctrlgit_core::interactive_rebase::PlanStep> {
    use ctrlgit_core::interactive_rebase::{PlanStep, RebaseAction};
    let hashes: Vec<String> = repo
        .git(&["rev-list", "--reverse", range])
        .lines()
        .map(str::to_string)
        .collect();
    let last = hashes.len() - 1;
    hashes
        .into_iter()
        .enumerate()
        .map(|(index, hash)| PlanStep {
            hash,
            action: if edit_last && index == last {
                RebaseAction::Edit
            } else {
                RebaseAction::Pick
            },
            message: None,
            exec: None,
        })
        .collect()
}

#[test]
fn the_picks_git_fast_forwards_over_leave_a_file_they_only_delete_alone() {
    // The base tracks `config.json`; c1 stops tracking it. A plan that keeps c1 and c2 and
    // edits c3: git fast-forwards over c1 and c2 and never writes `config.json`, so the user's
    // copy stays on disk at the stop, as with plain git.
    use ctrlgit_core::interactive_rebase::{RebaseOutcome, RebaseTarget, run_interactive_rebase};
    let repo = Repo::new();
    repo.write("config.json", "template\n");
    repo.commit_all("base tracks config.json");
    let base = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.git(&["rm", "-q", "--cached", "config.json"]);
    repo.write(".gitignore", "config.json\n");
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "-q", "-m", "c1: stop tracking config.json"]);
    repo.write("c2.txt", "c2\n");
    repo.commit_all("c2");
    repo.write("c3.txt", "c3\n");
    repo.commit_all("c3");
    repo.write("config.json", "MINE\n");
    let steps = plan(&repo, &format!("{base}..HEAD"), true);
    let target = RebaseTarget::Branch {
        base: Some(base.clone()),
    };
    let outcome = run_interactive_rebase(repo.root(), &target, &steps).expect("stops to edit");
    assert!(
        matches!(outcome, RebaseOutcome::StoppedToEdit(_)),
        "{outcome:?}"
    );
    assert_eq!(repo.read("config.json").as_deref(), Some("MINE\n"));
    assert!(!repo.set_aside_dir().exists());
    abort_operation(repo.root(), "rebase").expect("abort");
    assert_eq!(repo.read("config.json").as_deref(), Some("MINE\n"));
}

#[test]
fn a_root_commit_is_read_whatever_log_show_root_says() {
    // `rebase -i --root`: the root commit adds `p.txt`, the next stops tracking it, and the
    // user's ignored `p.txt` is on disk. git writes it at the root's pick and deletes it at the
    // next: it must be set aside and come back, `log.showRoot=false` or not.
    use ctrlgit_core::interactive_rebase::{RebaseTarget, run_interactive_rebase};
    let repo = Repo::new();
    repo.git(&["config", "log.showRoot", "false"]);
    // The first commit of `Repo::new` is the root: start again with one that tracks `p.txt`.
    repo.git(&["switch", "-q", "--orphan", "rooted"]);
    let _ = fs::remove_file(repo.0.join("a.txt"));
    repo.write("p.txt", "tracked\n");
    repo.git(&["add", "p.txt"]);
    repo.git(&["commit", "-q", "-m", "root adds p.txt"]);
    repo.git(&["rm", "-q", "--cached", "p.txt"]);
    repo.write(".gitignore", "p.txt\n");
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "-q", "-m", "stop tracking p.txt"]);
    repo.write("p.txt", "MINE\n");
    let steps = plan(&repo, "HEAD", false);
    let target = RebaseTarget::Branch { base: None };
    run_interactive_rebase(repo.root(), &target, &steps).expect("the rebase gets through");
    assert_eq!(repo.read("p.txt").as_deref(), Some("MINE\n"));
    assert!(!repo.set_aside_dir().exists());
}

#[test]
fn a_tracked_file_in_a_folder_that_kept_its_old_case_on_disk_is_never_set_aside() {
    // `feature` renames the folder `Docs` to `docs`, case only. An untracked file kept the
    // folder on disk across the switch, so on a case-insensitive file system (Windows, macOS)
    // the tracked `docs/guide.md` is at `Docs/guide.md`, the path the replayed commit deletes.
    // It is the tracked file, not one in the way: plain git rebases, and so must CtrlGit (it
    // once moved it out, and git refused with "You have unstaged changes"). On a case-sensitive
    // file system the two folders are apart and nothing is in the way either.
    let repo = Repo::new();
    // A user's `rebase.autoStash` would hide the refusal.
    repo.git(&["config", "rebase.autoStash", "false"]);
    repo.write("Docs/guide.md", "guide\n");
    repo.commit_all("main tracks Docs/guide.md");
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.git(&["mv", "Docs", "tmp-docs"]);
    repo.git(&["mv", "tmp-docs", "docs"]);
    repo.git(&["commit", "-q", "-m", "rename Docs to docs"]);
    repo.git(&["switch", "-q", "main"]);
    repo.write("m.txt", "m\n");
    repo.git(&["add", "m.txt"]);
    repo.git(&["commit", "-q", "-m", "main moves on"]);
    repo.write("Docs/notes.txt", "notes\n");
    repo.git(&["switch", "-q", "feature"]);
    // What `rebase(root, "main", None)` passes (`ops/replay.rs`).
    let replay = Replay {
        base: Some("main".to_string()),
        revisions: vec!["main...HEAD".to_string()],
        no_walk: false,
        skip_applied: true,
        fast_forward: usize::MAX,
    };
    let moved = set_aside_for_replay(repo.root(), &replay);
    let _ = restore_set_aside(repo.root());
    assert_eq!(moved.unwrap(), 0, "nothing in the way");
    rebase(repo.root(), "main", None).expect("the rebase gets through, as with plain git");
    assert_eq!(repo.subjects("main..feature"), ["rename Docs to docs"]);
    assert_eq!(repo.read("docs/guide.md").as_deref(), Some("guide\n"));
    assert_eq!(repo.read("Docs/notes.txt").as_deref(), Some("notes\n"));
    assert!(repo.git(&["status", "--porcelain", "-uno"]).is_empty());
    assert!(!repo.set_aside_dir().exists());
}

#[test]
fn a_dropped_commit_with_a_branch_on_it_ends_the_fast_forward() {
    // Plan: drop c2 (a branch on it), pick c1, edit c3. git's todo has the `update-ref` of the
    // dropped commit's branch before c1, which ends its fast-forward at the base: the base's
    // `config.json` is written, then c1 deletes it. The user's copy must come back.
    use ctrlgit_core::interactive_rebase::{
        PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, run_interactive_rebase,
    };
    let repo = Repo::new();
    repo.git(&["config", "rebase.updateRefs", "true"]);
    repo.write("config.json", "template\n");
    repo.commit_all("base tracks config.json");
    let base = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.git(&["rm", "-q", "--cached", "config.json"]);
    repo.write(".gitignore", "config.json\n");
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "-q", "-m", "c1: stop tracking config.json"]);
    let c1 = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    repo.write("c2.txt", "c2\n");
    repo.commit_all("c2");
    let c2 = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    repo.git(&["branch", "stacked"]);
    repo.write("c3.txt", "c3\n");
    repo.commit_all("c3");
    let c3 = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    repo.write("config.json", "MINE\n");
    let step = |hash: &str, action| PlanStep {
        hash: hash.to_string(),
        action,
        message: None,
        exec: None,
    };
    let steps = vec![
        step(&c2, RebaseAction::Drop),
        step(&c1, RebaseAction::Pick),
        step(&c3, RebaseAction::Edit),
    ];
    let target = RebaseTarget::Branch {
        base: Some(base.clone()),
    };
    let outcome = run_interactive_rebase(repo.root(), &target, &steps).expect("stops to edit");
    assert!(
        matches!(outcome, RebaseOutcome::StoppedToEdit(_)),
        "{outcome:?}"
    );
    abort_operation(repo.root(), "rebase").expect("abort");
    assert_eq!(repo.read("config.json").as_deref(), Some("MINE\n"));
    assert!(!repo.set_aside_dir().exists());
}

#[test]
fn a_file_apart_from_the_tracked_one_in_another_case_is_still_set_aside() {
    // `core.ignoreCase` on a case-sensitive file system (a repository copied from Windows or
    // macOS): `Docs/gen.o` is a file of its own beside the tracked `docs/gen.o`, in the way of
    // the commit that tracked it before the rename. git stops there; CtrlGit sets it aside, as
    // without the setting.
    let repo = Repo::new();
    let probe = repo.0.join("case-probe");
    fs::write(&probe, "").unwrap();
    let insensitive = repo.0.join("CASE-PROBE").exists();
    fs::remove_file(&probe).unwrap();
    if insensitive {
        eprintln!("case-insensitive file system: skipped");
        return;
    }
    repo.git(&["config", "core.ignorecase", "true"]);
    repo.git(&["config", "rebase.autoStash", "false"]);
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.write("Docs/gen.o", "tracked\n");
    repo.commit_all("add Docs/gen.o");
    repo.git(&["mv", "Docs", "tmp-docs"]);
    repo.git(&["mv", "tmp-docs", "docs"]);
    repo.git(&["commit", "-q", "-m", "rename Docs to docs"]);
    repo.git(&["switch", "-q", "main"]);
    repo.write("m.txt", "m\n");
    repo.git(&["add", "m.txt"]);
    repo.git(&["commit", "-q", "-m", "main moves on"]);
    repo.git(&["switch", "-q", "feature"]);
    repo.write("Docs/gen.o", "MINE\n");
    rebase(repo.root(), "main", None).expect("the rebase gets through");
    assert_eq!(
        repo.subjects("main..feature"),
        ["add Docs/gen.o", "rename Docs to docs"]
    );
    assert_eq!(repo.read("Docs/gen.o").as_deref(), Some("MINE\n"));
    assert_eq!(repo.read("docs/gen.o").as_deref(), Some("tracked\n"));
    assert!(!repo.set_aside_dir().exists());
}

/// `formerly_tracked_folder`, with `main` changing `b.txt` too: the rebase stops at B.
fn stops_at_b() -> Repo {
    let repo = Repo::formerly_tracked_folder(false);
    repo.git(&["switch", "-q", "main"]);
    repo.write("b.txt", "main's b\n");
    repo.git(&["add", "b.txt"]);
    repo.git(&["commit", "-q", "-m", "main's b"]);
    repo.git(&["switch", "-q", "feature"]);
    repo
}

#[test]
fn a_path_the_branch_tracks_now_is_said_so_not_taken_by_another_file() {
    let repo = stops_at_b();
    assert!(rebase(repo.root(), "main", None).is_err(), "stops at B");
    repo.git(&["rebase", "--abort"]);
    // The index tracks gen/f1 now, with no file on disk.
    let blob = repo.git(&["rev-parse", "HEAD:a.txt"]);
    let entry = format!("100644,{},gen/f1", blob.trim());
    repo.git(&["update-index", "--add", "--cacheinfo", &entry]);
    let restored = restore_set_aside(repo.root()).unwrap();
    assert_eq!(restored.put_back, 1, "gen/f2");
    let message = restored.kept.expect("says what it kept");
    assert!(
        message.contains("(the branch tracks their path now): 'gen/f1'"),
        "{message}"
    );
    assert!(!message.contains("another file"), "{message}");
}

/// A linked worktree of `stops_at_b`'s repository with `feature` checked out and the build's
/// output in `gen/`, removed with the test.
struct Worktree(PathBuf);

impl Drop for Worktree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Worktree {
    fn of(repo: &Repo) -> Self {
        repo.git(&["switch", "-q", "main"]);
        let path = PathBuf::from(format!("{}_wt", repo.root()));
        let _ = fs::remove_dir_all(&path);
        repo.git(&["worktree", "add", "-q", path.to_str().unwrap(), "feature"]);
        fs::create_dir_all(path.join("gen")).unwrap();
        fs::write(path.join("gen/f1"), "MY BUILD OUTPUT\n").unwrap();
        fs::write(path.join("gen/f2"), "generated 2\n").unwrap();
        Self(path)
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

#[test]
fn a_worktree_is_not_removed_with_the_files_its_rebase_set_aside() {
    let repo = stops_at_b();
    let wt = Worktree::of(&repo);
    assert!(rebase(wt.root(), "main", None).is_err(), "stops at B");
    assert!(has_set_aside(wt.root()));
    let error = worktree_remove(repo.root(), wt.root(), true)
        .expect_err("refused while the files wait in its Git directory")
        .to_string();
    assert!(error.contains("Nothing was removed"), "{error}");
    assert!(error.contains(SET_ASIDE_DIR), "{error}");
    assert!(wt.0.join(".git").exists(), "the worktree stays");
    abort_operation(wt.root(), "rebase").expect("abort");
    assert_eq!(
        fs::read_to_string(wt.0.join("gen/f1")).unwrap(),
        "MY BUILD OUTPUT\n"
    );
    // Back on disk, they are the working tree's: ignored, git removes them with it.
    worktree_remove(repo.root(), wt.root(), false).expect("removed once they are back");
    assert!(!wt.0.exists());
}

#[test]
fn a_worktree_whose_files_wait_after_a_terminal_abort_gets_them_back_first() {
    let repo = stops_at_b();
    let wt = Worktree::of(&repo);
    assert!(rebase(wt.root(), "main", None).is_err(), "stops at B");
    let out = common::git()
        .args(["rebase", "--abort"])
        .current_dir(&wt.0)
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(has_set_aside(wt.root()));
    worktree_remove(repo.root(), wt.root(), false).expect("put back, then removed by git");
    assert!(!wt.0.exists());
    // A copy a restore kept is refused, though.
    let repo = stops_at_b();
    let wt = Worktree::of(&repo);
    assert!(rebase(wt.root(), "main", None).is_err(), "stops at B");
    let out = common::git()
        .args(["rebase", "--abort"])
        .current_dir(&wt.0)
        .output()
        .unwrap();
    assert!(out.status.success());
    fs::create_dir_all(wt.0.join("gen")).unwrap();
    fs::write(wt.0.join("gen/f1"), "NEW BUILD\n").unwrap();
    let error = worktree_remove(repo.root(), wt.root(), true)
        .expect_err("refused: a kept copy is in its Git directory")
        .to_string();
    assert!(error.contains("Nothing was removed"), "{error}");
    assert_eq!(
        fs::read_to_string(wt.0.join("gen/f1")).unwrap(),
        "NEW BUILD\n"
    );
    assert_eq!(
        fs::read_to_string(wt.0.join("gen/f2")).unwrap(),
        "generated 2\n"
    );
}

#[test]
fn a_file_beside_a_deleted_tracked_one_in_another_case_is_still_set_aside() {
    // As above, with the tracked `docs/gen.o` deleted from the disk (an autostash brings it
    // back, and git then writes over `Docs/gen.o`): the file at `Docs/gen.o` is still another
    // one, set aside.
    let repo = Repo::new();
    let probe = repo.0.join("case-probe");
    fs::write(&probe, "").unwrap();
    let insensitive = repo.0.join("CASE-PROBE").exists();
    fs::remove_file(&probe).unwrap();
    if insensitive {
        eprintln!("case-insensitive file system: skipped");
        return;
    }
    repo.git(&["config", "core.ignorecase", "true"]);
    repo.git(&["switch", "-q", "-c", "feature"]);
    repo.write("Docs/gen.o", "tracked\n");
    repo.commit_all("add Docs/gen.o");
    repo.git(&["mv", "Docs", "tmp-docs"]);
    repo.git(&["mv", "tmp-docs", "docs"]);
    repo.git(&["commit", "-q", "-m", "rename Docs to docs"]);
    repo.git(&["switch", "-q", "main"]);
    repo.write("m.txt", "m\n");
    repo.git(&["add", "m.txt"]);
    repo.git(&["commit", "-q", "-m", "main moves on"]);
    repo.git(&["switch", "-q", "feature"]);
    repo.write("Docs/gen.o", "MINE\n");
    fs::remove_file(repo.0.join("docs/gen.o")).unwrap();
    let replay = Replay {
        base: Some("main".to_string()),
        revisions: vec!["main...HEAD".to_string()],
        no_walk: false,
        skip_applied: true,
        fast_forward: usize::MAX,
    };
    assert_eq!(set_aside_for_replay(repo.root(), &replay).unwrap(), 1);
    assert_eq!(repo.read("Docs/gen.o"), None);
    // While the tracked spelling is missing, a restore keeps it (it may be the tracked file);
    // once the autostash brings `docs/gen.o` back, it goes back beside it.
    repo.git(&["checkout", "--", "docs/gen.o"]);
    assert_eq!(restore_set_aside(repo.root()).unwrap().put_back, 1);
    assert_eq!(repo.read("Docs/gen.o").as_deref(), Some("MINE\n"));
}

#[test]
fn a_kept_copy_moved_out_by_hand_no_longer_holds_the_worktree() {
    let repo = stops_at_b();
    let wt = Worktree::of(&repo);
    assert!(rebase(wt.root(), "main", None).is_err(), "stops at B");
    let out = common::git()
        .args(["rebase", "--abort"])
        .current_dir(&wt.0)
        .output()
        .unwrap();
    assert!(out.status.success());
    fs::create_dir_all(wt.0.join("gen")).unwrap();
    fs::write(wt.0.join("gen/f1"), "NEW BUILD\n").unwrap();
    let kept = restore_set_aside(wt.root())
        .unwrap()
        .kept
        .expect("gen/f1 kept");
    // The user takes the copy the message names.
    let folder = kept
        .rsplit("Your copies are kept in ")
        .next()
        .unwrap()
        .trim_end_matches('.');
    fs::remove_file(Path::new(folder).join("gen/f1")).unwrap();
    worktree_remove(repo.root(), wt.root(), true).expect("nothing is left aside");
    assert!(!wt.0.exists());
}

/// A worktree of `stops_at_b` stopped at B, then its folder deleted by hand; `relative`: with
/// `worktree.useRelativePaths` (git 2.48 and later; older ones write the absolute path).
fn gone_worktree(relative: bool) -> (Repo, Worktree) {
    let repo = stops_at_b();
    if relative {
        repo.git(&["config", "worktree.useRelativePaths", "true"]);
    }
    let wt = Worktree::of(&repo);
    assert!(rebase(wt.root(), "main", None).is_err(), "stops at B");
    fs::remove_dir_all(&wt.0).unwrap();
    (repo, wt)
}

fn its_set_aside_folder(repo: &Repo) -> PathBuf {
    fs::read_dir(repo.0.join(".git/worktrees"))
        .unwrap()
        .flatten()
        .map(|entry| entry.path().join(SET_ASIDE_DIR))
        .find(|path| path.exists())
        .expect("still there")
}

#[test]
fn a_worktree_whose_folder_is_gone_is_not_removed_or_pruned_with_its_files() {
    for relative in [false, true] {
        let (repo, wt) = gone_worktree(relative);
        let error = worktree_remove(repo.root(), wt.root(), true)
            .expect_err("refused: the files set aside are the last copy")
            .to_string();
        assert!(error.contains("Nothing was removed"), "{error}");
        let error = worktree_prune(repo.root())
            .expect_err("refused for the same reason")
            .to_string();
        assert!(error.contains("Nothing was pruned"), "{error}");
        fs::remove_dir_all(its_set_aside_folder(&repo)).unwrap();
        worktree_prune(repo.root()).expect("pruned once they are moved out");
    }
}

#[cfg(unix)]
#[test]
fn a_gone_worktree_named_through_a_symbolic_link_is_found() {
    let (repo, wt) = gone_worktree(false);
    let link = PathBuf::from(format!("{}_link", repo.root()));
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(wt.0.parent().unwrap(), &link).unwrap();
    let through_link = link.join(wt.0.file_name().unwrap());
    let removed = worktree_remove(repo.root(), through_link.to_str().unwrap(), true);
    fs::remove_file(&link).unwrap();
    let error = removed
        .expect_err("refused: found by its real path")
        .to_string();
    assert!(error.contains("Nothing was removed"), "{error}");
    assert!(its_set_aside_folder(&repo).exists());
}

#[test]
fn a_locked_worktree_whose_folder_is_gone_does_not_hold_up_the_prune() {
    let (repo, wt) = gone_worktree(false);
    repo.git(&["worktree", "lock", wt.root()]);
    worktree_prune(repo.root()).expect("git never prunes a locked worktree");
    assert!(its_set_aside_folder(&repo).exists(), "its files stay");
}

#[test]
fn what_a_file_manager_leaves_in_the_set_aside_folder_holds_nothing_up() {
    let (repo, wt) = gone_worktree(false);
    let aside = its_set_aside_folder(&repo);
    let runs: Vec<PathBuf> = fs::read_dir(&aside)
        .unwrap()
        .flatten()
        .map(|run| run.path())
        .collect();
    for run in &runs {
        fs::remove_dir_all(run.join("files")).unwrap();
        fs::create_dir_all(run.join("files/gen")).unwrap();
        fs::write(run.join("files/gen/.DS_Store"), "finder").unwrap();
    }
    fs::write(aside.join(".DS_Store"), "finder").unwrap();
    fs::write(aside.join("Thumbs.db"), "explorer").unwrap();
    worktree_remove(repo.root(), wt.root(), true).expect("nothing of the user's is left aside");
    assert!(!aside.exists());
}

#[test]
fn an_interactive_rebase_onto_another_branch_sets_them_aside_too() {
    use ctrlgit_core::interactive_rebase::{
        PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, onto_rebase_plan,
        run_interactive_rebase,
    };
    let repo = Repo::formerly_tracked_folder(false);
    let plan = onto_rebase_plan(repo.root(), "feature", "main").expect("plan");
    let steps: Vec<PlanStep> = plan
        .commits
        .iter()
        .map(|commit| PlanStep {
            hash: commit.hash.clone(),
            action: RebaseAction::Pick,
            message: None,
            exec: None,
        })
        .collect();
    let target = RebaseTarget::Onto {
        branch: "feature".into(),
        onto: "main".into(),
        tip: plan.tip.clone(),
    };
    let outcome =
        run_interactive_rebase(repo.root(), &target, &steps).expect("the rebase gets through");
    assert!(
        matches!(outcome, RebaseOutcome::Finished { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        repo.subjects("main..feature"),
        ["A: add gen", "B", "C: ignore gen", "D"]
    );
    assert!(!repo.tracked().contains("gen/"));
    assert!(repo.tracked().contains("m.txt"));
    assert_build_output_kept(&repo);
}

/// The folder the files go in can't be written (made by root, a full disk): the rebase does not
/// start, as git would delete the ignored files on its way (RESET-10 of the data loss hunt).
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
#[cfg(unix)]
#[test]
fn rebase_onto__a_set_aside_folder_that_cannot_be_written_stops_it_before_it_starts() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::formerly_tracked_folder(true);
    let folder = repo.set_aside_dir();
    // A copy an earlier rebase kept, so the folder is there and stays.
    fs::create_dir_all(folder.join("1/files/gen")).unwrap();
    fs::write(folder.join("1/files/gen/x"), "kept\n").unwrap();
    fs::write(folder.join("1/kept"), "gen/x").unwrap();
    let mode = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    if fs::create_dir(folder.join("probe")).is_ok() {
        mode(0o755);
        eprintln!("run as root: every folder can be written");
        return;
    }
    let before = repo.git(&["rev-parse", "HEAD"]);
    let result = rebase(repo.root(), "main", None);
    mode(0o755);
    let said = result.expect_err("refused").to_string();
    assert!(
        said.starts_with("Nothing was rebased: 'gen/f1'") && said.contains("ctrlgit-set-aside"),
        "{said}"
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    assert_eq!(repo.read("gen/f1").as_deref(), Some("MY BUILD OUTPUT\n"));
    // Once it can be written, the rebase goes through and the files are back.
    rebase(repo.root(), "main", None).expect("rebase");
    assert_eq!(repo.read("gen/f1").as_deref(), Some("MY BUILD OUTPUT\n"));
}

/// An ignored file whose name is not UTF-8 in the rebase's way: found nowhere on disk by the name
/// read, it was left to git, which deleted it without a word.
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
#[cfg(target_os = "linux")]
#[test]
fn rebase_onto__a_file_in_the_way_with_a_name_not_utf8_stops_it_before_it_starts() {
    use std::os::unix::ffi::OsStrExt;
    let repo = Repo::new();
    repo.git(&["switch", "-q", "-c", "feature"]);
    let odd = repo
        .0
        .join(std::ffi::OsStr::from_bytes(b"gen/citt\xe0.txt"));
    repo.write("gen/f1", "generated\n");
    fs::write(&odd, "generated\n").unwrap();
    repo.commit_all("add gen");
    repo.write(".gitignore", "gen/\n");
    repo.git(&["rm", "-r", "-q", "--cached", "gen"]);
    repo.commit_all("ignore gen");
    repo.git(&["switch", "-q", "main"]);
    repo.write("m.txt", "m\n");
    repo.write(".gitignore", "gen/\n");
    repo.git(&["add", "m.txt", ".gitignore"]);
    repo.git(&["commit", "-q", "-m", "main moves on"]);
    repo.git(&["switch", "-q", "feature"]);
    fs::write(&odd, "MINE\n").unwrap();
    let said = rebase(repo.root(), "main", None)
        .expect_err("refused")
        .to_string();
    assert!(
        said.starts_with("Nothing was rebased: 'gen/citt\u{FFFD}.txt'"),
        "{said}"
    );
    assert_eq!(fs::read_to_string(&odd).unwrap(), "MINE\n");
    // Once it is out of the way, the rebase goes through.
    fs::rename(&odd, repo.0.join("gen/citta.txt")).unwrap();
    rebase(repo.root(), "main", None).expect("rebase");
}
