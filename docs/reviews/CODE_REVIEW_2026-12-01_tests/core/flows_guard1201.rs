//! Exploratory tests of the code review of 2026-12-01 (area 2: the working-tree guard, the
//! discard preview and the actions that lose work). Not part of the suite: they will move to
//! `docs/reviews/CODE_REVIEW_2026-12-01_tests/`. A test named `finding_*` asserts what happens
//! today (the defect), a test named `held_*` asserts what the code promises and passes.

mod common;

use ctrlgit_core::ops::{WorkingTreeAction, WorkingTreePreview, working_tree_preview};
use ctrlgit_core::types::FileChange;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static BIN: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    BIN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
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

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("parent")).expect("create folders");
    fs::write(file, content).expect("write file");
}

fn init(repo: &Path) {
    fs::create_dir_all(repo).expect("create the repository");
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
}

fn commit_file(repo: &Path, path: &str, content: &str) {
    write(repo, path, content);
    git(repo, &["add", "--", path]);
    git(repo, &["commit", "-qm", path]);
}

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_guard1201_{name}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    }
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("read a folder").flatten() {
            let path = entry.path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if name == ".git" {
                continue;
            }
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap();
                files.insert(name, target.to_string_lossy().as_bytes().to_vec());
            } else {
                files.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn preview_of(root: &Path, action: &WorkingTreeAction) -> WorkingTreePreview {
    working_tree_preview(root.to_str().unwrap(), action).expect("the preview")
}

fn binned_contents() -> Vec<Vec<u8>> {
    let folder = ctrlgit_core::trash::stand_in_folder();
    if !folder.exists() {
        return Vec::new();
    }
    snapshot(&folder).into_values().collect()
}

/// A submodule checked out at the commit before the recorded one, whose HEAD has the tracked
/// folder `a/` (with the user's ignored `a/junk.log` in it) where the recorded commit has the
/// file `a`: the parent's `parent/`, the submodule `parent/sub`.
fn submodule_with_ignored_in_a_folder_replaced(area: &Path) -> PathBuf {
    let source = area.join("source");
    init(&source);
    commit_file(&source, ".gitignore", "*.log\n");
    commit_file(&source, "a/1.txt", "tracked in the folder\n");
    git(&source, &["rm", "-q", "-r", "a"]);
    write(&source, "a", "the recorded commit's file a\n");
    git(&source, &["add", "a"]);
    git(&source, &["commit", "-qm", "a is a file"]);
    let parent = area.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    let sub = parent.join("sub");
    git(&sub, &["checkout", "-q", "HEAD~1"]);
    write(&sub, "a/junk.log", "the user's log, ignored\n");
    parent
}

/// Finding: with the bin off, the preview of *Discard Submodule Changes* names the paths the
/// two commits differ in (`sub/a`, `sub/a/1.txt`), not the ignored files of a folder where the
/// recorded commit has a file: `loses("sub/a/junk.log")` is false, and git deletes it. With the
/// bin on the same file is named (class 2 fix), so the preview's promise depends on the bin.
#[test]
fn finding_discard_submodule_bin_off_does_not_name_ignored_files_of_a_folder_replaced() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("sub_bin_off");
    let parent = submodule_with_ignored_in_a_folder_replaced(&area.0);
    let root = parent.to_str().unwrap();
    let preview = preview_of(
        &parent,
        &WorkingTreeAction::DiscardSubmodule {
            path: "sub".to_string(),
            remove_untracked: false,
        },
    );
    let named = preview.loses("sub/a/junk.log");
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
    let done = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false);
    eprintln!("preview: {preview:#?}\nresult: {done:?}");
    let gone = !parent.join("sub/a/junk.log").exists();
    assert!(gone, "git kept it: {done:?}");
    assert!(
        !named,
        "the bin-off preview names it now (fixed): {preview:#?}"
    );
}

/// What the dialog of *Discard Submodule Changes* renders from (`SubmoduleDiscardPreview`):
/// nothing in it names the ignored file the discard puts in the bin, though the CHANGELOG says
/// "The question now names them as going to the bin".
#[test]
fn finding_the_submodule_dialogs_preview_has_no_word_of_the_ignored_file_binned() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("sub_dialog");
    let parent = submodule_with_ignored_in_a_folder_replaced(&area.0);
    let root = parent.to_str().unwrap();
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
    let rendered = format!("{shown:?}");
    assert!(
        !rendered.contains("junk.log"),
        "the dialog's preview names it now: {rendered}"
    );
    assert!(
        shown.changed.is_empty() && shown.untracked.is_empty(),
        "{shown:?}"
    );
    let done = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false)
        .expect("the discard");
    assert!(done.binned, "{done:?}");
    assert!(
        binned_contents().contains(&b"the user's log, ignored\n".to_vec()),
        "not in the bin"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 10 seen from the discards: the `?? f` row of a staged deletion still on disk,
/// discarded from the unstaged list, deletes the file and leaves the staged deletion, as Client K
/// does for an untracked file; the preview names it.
#[test]
fn held_discarding_the_untracked_row_of_a_staged_deletion() {
    let _bin = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("class10_discard");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "kept.txt", "kept\n");
        commit_file(&repo, "e2.txt", "committed\n");
        git(&repo, &["rm", "-q", "--cached", "e2.txt"]);
        write(&repo, "e2.txt", "the user's own now\n");
        let root = repo.to_str().unwrap();
        let rows = ctrlgit_core::repo::working_status(root).expect("the app's list");
        assert!(rows.contains("?? e2.txt"), "{rows:?}");
        let paths = vec!["e2.txt".to_string()];
        let preview = preview_of(
            &repo,
            &WorkingTreeAction::DiscardUnstagedFiles(paths.clone()),
        );
        assert!(preview.loses("e2.txt"), "{preview:#?}");
        let done = ctrlgit_core::ops::discard_unstaged_files_asked(root, &paths, &preview);
        assert!(done.is_ok(), "{done:?}");
        assert!(!repo.join("e2.txt").exists());
        let status = git(&repo, &["status", "--porcelain"]);
        assert_eq!(status, "D  e2.txt\n", "bin {bin}");
        if bin {
            assert!(binned_contents().contains(&b"the user's own now\n".to_vec()));
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 11 seen from the discards: the untracked files the app now lists beside two files marked
/// Skip Worktree, discarded from the list (*Discard All* of the unstaged list, which cleans `.`),
/// go and are named; the files marked stay; the in-memory index copy never reaches the disk.
#[test]
fn held_discard_all_unstaged_beside_skip_worktree_files() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("class11_discard");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "top.txt", "top\n");
    commit_file(&repo, "c/s1.txt", "committed\n");
    commit_file(&repo, "c/s2.txt", "committed\n");
    git(
        &repo,
        &["update-index", "--skip-worktree", "c/s1.txt", "c/s2.txt"],
    );
    write(&repo, "c/s1.txt", "local, hidden by the mark\n");
    write(&repo, "c/new.txt", "untracked beside them\n");
    write(&repo, "c/deep/new2.txt", "untracked under them\n");
    let root = repo.to_str().unwrap();
    let index_before = fs::read(repo.join(".git/index")).unwrap();
    let rows = ctrlgit_core::repo::working_status(root).expect("the app's list");
    assert_eq!(
        fs::read(repo.join(".git/index")).unwrap(),
        index_before,
        "the status wrote the index"
    );
    assert!(rows.contains("?? c/new.txt"), "{rows:?}");
    let unstaged: Vec<FileChange> = ["c/new.txt", "c/deep/new2.txt"]
        .iter()
        .map(|path| FileChange {
            path: path.to_string(),
            status: "?".to_string(),
            old_path: None,
        })
        .collect();
    let preview = preview_of(
        &repo,
        &WorkingTreeAction::DiscardUnstagedChanges(unstaged.clone()),
    );
    assert!(preview.loses("c/new.txt") && preview.loses("c/deep/new2.txt"));
    assert!(!preview.loses("c/s1.txt"), "{preview:#?}");
    ctrlgit_core::ops::discard_unstaged_changes_asked(root, &unstaged, &preview)
        .expect("the discard");
    assert!(!repo.join("c/new.txt").exists());
    assert_eq!(
        fs::read_to_string(repo.join("c/s1.txt")).unwrap(),
        "local, hidden by the mark\n"
    );
}

/// The re-read after the question compares names read with `�` for bytes that are not UTF-8:
/// a second such file saved after the question, in an untracked folder that goes whole, reads
/// like the one the question named, and *Discard all changes* (bin off) deletes it unnamed.
#[cfg(target_os = "linux")]
#[test]
fn finding_a_second_non_utf8_name_saved_after_the_question_passes_the_check() {
    use std::os::unix::ffi::OsStrExt;
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("non_utf8_race");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "top.txt", "top\n");
    write(&repo, "dir/a.txt", "untracked\n");
    let first = repo
        .join("dir")
        .join(std::ffi::OsStr::from_bytes(b"\xff.txt"));
    fs::write(&first, "the first, named\n").unwrap();
    let root = repo.to_str().unwrap();
    let shown = preview_of(&repo, &WorkingTreeAction::DiscardAll);
    eprintln!("shown: {:?}", shown.lost);
    // Saved after the question.
    let second = repo
        .join("dir")
        .join(std::ffi::OsStr::from_bytes(b"\xfe.txt"));
    fs::write(&second, "the second, saved after the question\n").unwrap();
    let now = preview_of(&repo, &WorkingTreeAction::DiscardAll);
    assert_eq!(now.lost, shown.lost, "the re-read tells them apart");
    let done = ctrlgit_core::ops::discard_all_asked(root, &shown);
    eprintln!("result: {done:?}");
    assert!(done.is_ok(), "{done:?}");
    assert!(!second.exists(), "the second file stayed");
}

/// Held: a file saved, after the question, in an untracked folder the question named file by
/// file stops the discard (*the working tree changed since the question*), with the bin on and
/// off, for the list's *Discard* of the rows under the folder.
#[test]
fn held_a_file_saved_after_the_question_stops_the_discard() {
    let _bin = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("saved_after");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "top.txt", "top\n");
        write(&repo, "dir/a.txt", "untracked\n");
        write(&repo, "dir/b/c.txt", "untracked\n");
        let root = repo.to_str().unwrap();
        let rows = vec!["dir/a.txt".to_string(), "dir/b/c.txt".to_string()];
        let shown = preview_of(
            &repo,
            &WorkingTreeAction::DiscardUnstagedFiles(rows.clone()),
        );
        write(&repo, "dir/b/new.txt", "saved after the question\n");
        let done = ctrlgit_core::ops::discard_unstaged_files_asked(root, &rows, &shown);
        eprintln!("bin {bin}: {done:?}");
        assert!(repo.join("dir/b/new.txt").exists(), "bin {bin}: gone");
        // Given file by file, the clean never reaches the new file: the discard goes on.
        assert!(done.is_ok(), "bin {bin}: {done:?}");
        assert!(!repo.join("dir/a.txt").exists(), "bin {bin}: not discarded");
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Finding: the class 7 fix (`skip_worktree_given`) puts a file marked *Skip Worktree* in the
/// bin before `git restore --source=<rev> --staged --worktree`; but when `<rev>` has the file as
/// the index has it, git keeps the mark and refuses the path (*did not match any file(s) known to
/// git*, class 4). The file is then in the bin and missing from the folder, and nothing was
/// restored: before the fix it stayed where it was.
#[test]
fn finding_a_restore_bins_a_skip_worktree_file_git_then_refuses() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("restore_sw_refused");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "x.txt", "committed\n");
    commit_file(&repo, "other.txt", "other\n");
    git(&repo, &["update-index", "--skip-worktree", "x.txt"]);
    write(&repo, "x.txt", "local work, marked Skip Worktree\n");
    let root = repo.to_str().unwrap();
    let paths = vec!["x.txt".to_string()];
    let preview = preview_of(
        &repo,
        &WorkingTreeAction::Restore {
            rev: "HEAD".to_string(),
            paths: paths.clone(),
            remove_if_absent: false,
        },
    );
    eprintln!("preview: {preview:#?}");
    let done = ctrlgit_core::ops::restore_files_from(root, "HEAD", &paths, false);
    eprintln!("result: {done:?}");
    assert!(done.is_err(), "{done:?}");
    assert!(
        !repo.join("x.txt").exists(),
        "the file stayed: the bin did not take it"
    );
    assert!(
        binned_contents().contains(&b"local work, marked Skip Worktree\n".to_vec()),
        "not in the bin"
    );
    // The index still has it, marked: no list of changes shows the file missing.
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert!(git(&repo, &["ls-files", "-v"]).contains("S x.txt"));
    // And the single-file restore of the file history the same way.
    ctrlgit_core::trash::set_discard_to_trash(false);
}
