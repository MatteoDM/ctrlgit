//! Review of `ops/working_tree_guard.rs` before 0.25.0 (review "gateguard", 2026-11-27): each
//! test asserts what must hold; a failing test is a finding of the report.

mod common;

use ctrlgit_core::AppError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin switch is global: the tests that turn it on run one at a time.
static BIN: Mutex<()> = Mutex::new(());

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
            "ctrlgit_gateguard_{name}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A repository whose committed file `a` the user replaced with a folder `a/` holding their own
/// file and a repository of their own with a commit (`git status` lists only ` D a`).
fn file_become_folder(dir: &Path) -> PathBuf {
    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    let repo = dir.join("repo");
    init(&repo);
    commit_file(&repo, "a", "committed file\n");
    commit_file(&repo, "other.txt", "other\n");
    fs::remove_file(repo.join("a")).unwrap();
    write(&repo, "a/notes.txt", "my notes, never committed\n");
    let nested = repo.join("a/nested");
    init(&nested);
    commit_file(&nested, "n.txt", "history\n");
    repo
}

fn assert_folder_kept(repo: &Path, action: &str, result: &ctrlgit_core::AppResult<()>) {
    eprintln!(
        "{action}: notes on disk {}, in the bin {}, nested .git {}, a is {:?}",
        repo.join("a/notes.txt").is_file(),
        walk_names(&ctrlgit_core::trash::stand_in_folder())
            .iter()
            .any(|name| name.ends_with("notes.txt")),
        repo.join("a/nested/.git").is_dir(),
        fs::symlink_metadata(repo.join("a")).map(|m| m.file_type())
    );
    let bin_has_notes = walk_names(&ctrlgit_core::trash::stand_in_folder())
        .iter()
        .any(|name| name.ends_with("notes.txt"));
    assert!(
        repo.join("a/nested/.git").is_dir(),
        "{action}: the repository 'a/nested' (its history) was deleted; result {result:?}"
    );
    assert!(
        repo.join("a/notes.txt").is_file() || bin_has_notes,
        "{action}: 'a/notes.txt' was deleted and is not in the bin; result {result:?}"
    );
}

fn walk_names(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            names.push(entry.path().to_string_lossy().into_owned());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    names
}

/// Finding 1: a discard of the row ` D a` (a file that is a folder now) runs `git restore` of
/// `a`, whose `checkout_entry` removes the folder with everything in it (`remove_subtree`): a
/// repository's history and untracked files, none of them in the bin.
#[test]
fn gateguard_file_become_folder_discard_files() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("f2d_files");
        let repo = file_become_folder(&area.0);
        let result = ctrlgit_core::ops::discard_files(repo.to_str().unwrap(), &["a".to_string()]);
        assert_folder_kept(&repo, &format!("discard_files bin={bin}"), &result);
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

#[test]
fn gateguard_file_become_folder_discard_unstaged_files() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("f2d_unstaged");
    let repo = file_become_folder(&area.0);
    let result = ctrlgit_core::ops::discard_unstaged_files(repo.to_str().unwrap(), &["a".into()])
        .map(|_| ());
    ctrlgit_core::trash::set_discard_to_trash(false);
    assert_folder_kept(&repo, "discard_unstaged_files bin=true", &result);
}

#[test]
fn gateguard_file_become_folder_discard_all() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("f2d_all");
    let repo = file_become_folder(&area.0);
    let result = ctrlgit_core::ops::discard_all(repo.to_str().unwrap()).map(|_| ());
    ctrlgit_core::trash::set_discard_to_trash(false);
    assert_folder_kept(&repo, "discard_all bin=true", &result);
}

#[test]
fn gateguard_file_become_folder_restore_from_head() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("f2d_restore");
    let repo = file_become_folder(&area.0);
    let result = ctrlgit_core::ops::restore_file_from(repo.to_str().unwrap(), "HEAD", "a", false)
        .map(|_| ());
    ctrlgit_core::trash::set_discard_to_trash(false);
    assert_folder_kept(&repo, "restore_file_from bin=true", &result);
}

/// Finding 2: a committed folder `d/` the user replaced with a file `d` (listed `?? d`); a
/// discard of the row ` D d/x` deletes the file `d`, which the bin never took.
#[test]
fn gateguard_folder_become_file_bin_on() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("d2f");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "d/x", "committed\n");
    fs::remove_dir_all(repo.join("d")).unwrap();
    write(&repo, "d", "my notes in a file named d\n");
    let result = ctrlgit_core::ops::discard_files(repo.to_str().unwrap(), &["d/x".to_string()]);
    ctrlgit_core::trash::set_discard_to_trash(false);
    let in_bin = walk_names(&ctrlgit_core::trash::stand_in_folder())
        .iter()
        .any(|name| name.ends_with("-d"));
    assert!(
        repo.join("d").is_file() || in_bin,
        "the untracked file 'd' was deleted, not in the bin: {result:?}"
    );
}

/// Finding 3: with the bin on, a discard whose git command fails after the bin took the files
/// (another git holds `index.lock`) says only git's error: the file is gone from the working
/// tree, in the bin, and the message does not say so.
#[test]
fn gateguard_bin_then_git_fails_message() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("lock");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "committed\n");
    write(&repo, "f.txt", "an hour of work\n");
    fs::write(repo.join(".git/index.lock"), "").unwrap();
    let result = ctrlgit_core::ops::discard_files(repo.to_str().unwrap(), &["f.txt".to_string()]);
    ctrlgit_core::trash::set_discard_to_trash(false);
    let bin = ctrlgit_core::trash::bin_name();
    let message = format!("{result:?}");
    let on_disk = repo.join("f.txt").is_file();
    assert!(
        on_disk || message.contains(bin),
        "f.txt left the working tree (in the bin) and the error does not say so: {message}"
    );
}

/// Finding 4: a bare repository whose `HEAD` is missing (copied half, or lost) in an untracked
/// folder: `git clean -fd` deletes it with all its objects, while a non-bare repository in the
/// same state (a `.git` with no `HEAD`) is kept.
#[test]
fn gateguard_bare_repository_without_head() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("bare_nohead");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "committed\n");
    fs::create_dir_all(repo.join("backup")).unwrap();
    git(&repo.join("backup"), &["init", "-q", "--bare", "proj.git"]);
    git(&repo, &["push", "-q", "backup/proj.git", "main"]);
    fs::remove_file(repo.join("backup/proj.git/HEAD")).unwrap();
    let result = ctrlgit_core::ops::discard_all(repo.to_str().unwrap()).map(|_| ());
    assert!(
        repo.join("backup/proj.git/objects").is_dir(),
        "the bare repository's objects were deleted: {result:?}"
    );
}

fn checkout_other(root: &str) -> ctrlgit_core::AppResult<((), Option<String>)> {
    ctrlgit_core::ops::checkout_with_autostash(root, "other", || {
        let out = common::git()
            .args(["checkout", "-q", "other"])
            .current_dir(root)
            .output()
            .map_err(|e| AppError::General(e.to_string()))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(AppError::GitError(
                String::from_utf8_lossy(&out.stderr).to_string(),
            ))
        }
    })
}

/// A repository on `main` with a branch `other` that changes `f.txt`, changed here too: a
/// checkout of `other` goes through the autostash.
fn with_other_branch(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "base\n");
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit_file(&repo, "f.txt", "other\n");
    git(&repo, &["checkout", "-q", "main"]);
    write(&repo, "f.txt", "mine\n");
    repo
}

/// Finding 1 through the autostash: the stash's `git reset --hard` removes the folder that
/// replaced a committed file, with the repository in it.
#[test]
fn gateguard_file_become_folder_autostash() {
    let area = Area::new("f2d_autostash");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "a", "committed file\n");
    commit_file(&repo, "f.txt", "base\n");
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit_file(&repo, "f.txt", "other\n");
    git(&repo, &["checkout", "-q", "main"]);
    write(&repo, "f.txt", "mine\n");
    fs::remove_file(repo.join("a")).unwrap();
    let nested = repo.join("a/nested");
    init(&nested);
    commit_file(&nested, "n.txt", "history\n");
    write(&repo, "a/notes.txt", "my notes\n");
    let result = checkout_other(repo.to_str().unwrap()).map(|_| ());
    assert!(
        repo.join("a/nested/.git").is_dir() || stash_holds(&repo, "a/nested"),
        "autostash: the repository 'a/nested' was deleted: {result:?}"
    );
}

fn stash_holds(repo: &Path, _path: &str) -> bool {
    // The history of a nested repository is never in a stash.
    let _ = repo;
    false
}

/// A valid nested repository in an untracked folder through the autostash.
#[test]
fn gateguard_nested_repository_autostash() {
    let area = Area::new("nested_autostash");
    let repo = with_other_branch(&area.0);
    let nested = repo.join("tools/nested");
    init(&nested);
    commit_file(&nested, "n.txt", "history\n");
    write(&repo, "tools/nested/unsaved.txt", "unsaved\n");
    write(&repo, "tools/loose.txt", "loose\n");
    let result = checkout_other(repo.to_str().unwrap()).map(|_| ());
    assert!(
        repo.join("tools/nested/.git").is_dir() && repo.join("tools/nested/unsaved.txt").is_file(),
        "autostash: the nested repository lost something: {result:?}"
    );
}

/// The same with the `refs/` folder gone (a copy that drops empty folders after `git gc`
/// packed every ref): the bare repository's history goes with the clean.
#[test]
fn gateguard_bare_repository_without_refs_folder() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("bare_norefs");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "committed\n");
    fs::create_dir_all(repo.join("backup")).unwrap();
    git(&repo.join("backup"), &["init", "-q", "--bare", "proj.git"]);
    git(&repo, &["push", "-q", "backup/proj.git", "main"]);
    git(&repo.join("backup/proj.git"), &["gc", "-q"]);
    fs::remove_dir_all(repo.join("backup/proj.git/refs")).unwrap();
    // git itself still reads the history (packed-refs), once `refs/` is back.
    let result = ctrlgit_core::ops::discard_all(repo.to_str().unwrap()).map(|_| ());
    assert!(
        repo.join("backup/proj.git/packed-refs").is_file(),
        "the bare repository (refs packed, refs/ dropped) was deleted: {result:?}"
    );
}

/// A file in conflict discarded from the unstaged list with the bin on: the bin takes it, then
/// `git restore --worktree` refuses an unmerged path.
#[test]
fn gateguard_conflicted_file_discard_unstaged_files_bin_on() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let area = Area::new("conflict");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "c.txt", "base\n");
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit_file(&repo, "c.txt", "theirs\n");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "c.txt", "ours\n");
    let _ = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(&repo)
        .output();
    write(&repo, "c.txt", "my resolution, half done\n");
    ctrlgit_core::trash::set_discard_to_trash(true);
    let result =
        ctrlgit_core::ops::discard_unstaged_files(repo.to_str().unwrap(), &["c.txt".into()])
            .map(|_| ());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let message = format!("{result:?}");
    let bin = ctrlgit_core::trash::bin_name();
    assert!(
        repo.join("c.txt").is_file() || message.contains(bin),
        "c.txt left the working tree and the message does not say where: {message}"
    );
}

/// A `.gitignore` that is a link, in an untracked folder: git does not read it (Git 2.32 and
/// later), so `git clean -fd` deletes the folder it would ignore; the guard's in-process ignore
/// stack must not take that folder for ignored, or a broken repository in it is not kept.
#[cfg(unix)]
#[test]
fn gateguard_linked_gitignore_hides_broken_repository() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("linked_ignore");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "committed\n");
    fs::write(area.0.join("shared-ignore"), "cache/\n").unwrap();
    fs::create_dir_all(repo.join("vendor")).unwrap();
    std::os::unix::fs::symlink("../../shared-ignore", repo.join("vendor/.gitignore")).unwrap();
    write(&repo, "vendor/lib.js", "untracked\n");
    let broken = repo.join("vendor/cache/dep/.git");
    fs::create_dir_all(broken.join("objects/aa")).unwrap();
    fs::create_dir_all(broken.join("refs")).unwrap();
    fs::write(broken.join("objects/aa/object"), "an object").unwrap();
    let result = ctrlgit_core::ops::discard_all(repo.to_str().unwrap()).map(|_| ());
    assert!(
        broken.join("objects/aa/object").is_file(),
        "the broken repository behind a linked .gitignore was deleted: {result:?}"
    );
}

/// A discard of files whose untracked name is not UTF-8 refuses it only at the clean, after the
/// tracked files were already restored: the message names the odd file and says nothing of the
/// files discarded.
#[cfg(target_os = "linux")]
#[test]
fn gateguard_not_utf8_name_refused_after_restore() {
    use std::os::unix::ffi::OsStrExt;
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("not_utf8");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "committed\n");
    write(&repo, "f.txt", "an hour of work\n");
    fs::write(repo.join(std::ffi::OsStr::from_bytes(b"odd\xff.txt")), "x").unwrap();
    let odd = "odd\u{FFFD}.txt".to_string();
    let result = ctrlgit_core::ops::discard_files(repo.to_str().unwrap(), &["f.txt".into(), odd]);
    let restored = fs::read_to_string(repo.join("f.txt")).unwrap() == "committed\n";
    eprintln!("restored {restored}, result {result:?}");
    assert!(
        !restored || !matches!(result, Err(AppError::GitError(_)) | Err(AppError::General(_))),
        "f.txt was discarded, but the discard failed as if nothing was: {result:?}"
    );
}

/// A bare repository committed as files (libgit2's `tests/resources/testrepo.git/`, a test
/// fixture): every file of it is tracked, and a discard of a change to one of them is no clean.
/// The guard takes the folder for a repository `git clean` would delete and leaves the file.
#[test]
fn gateguard_committed_bare_fixture_not_discarded() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("fixture");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "committed\n");
    let fixture = repo.join("tests/resources/testrepo.git");
    fs::create_dir_all(&fixture).unwrap();
    git(&fixture, &["init", "-q", "--bare"]);
    fs::write(fixture.join("refs/heads/keep"), "").unwrap();
    fs::write(fixture.join("objects/keep"), "").unwrap();
    git(&repo, &["add", "tests"]);
    git(&repo, &["commit", "-qm", "fixture"]);
    fs::write(fixture.join("description"), "edited by a test run\n").unwrap();
    let result = ctrlgit_core::ops::discard_files(
        repo.to_str().unwrap(),
        &["tests/resources/testrepo.git/description".to_string()],
    );
    let content = fs::read_to_string(fixture.join("description")).unwrap();
    assert!(
        content != "edited by a test run\n",
        "the tracked file was not discarded: {result:?}"
    );
}

/// Finding 2 through *Restore from revision*: the folder `d/` of the revision is a file `d` of
/// the user's now; restoring `d/x` deletes it, and the list of what the restore replaces
/// (`uncommitted_paths`, shown before) does not name it.
#[test]
fn gateguard_folder_become_file_restore_from() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("d2f_restore");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "d/x", "committed\n");
    fs::remove_dir_all(repo.join("d")).unwrap();
    write(&repo, "d", "my notes in a file named d\n");
    let root = repo.to_str().unwrap();
    let asked = ctrlgit_core::ops::uncommitted_paths(root, &["d/x".to_string()]).unwrap();
    let result = ctrlgit_core::ops::restore_file_from(root, "HEAD", "d/x", false).map(|_| ());
    assert!(
        repo.join("d").is_file() || asked.iter().any(|p| p == "d"),
        "'d' was deleted, and the confirmation's list {asked:?} did not name it: {result:?}"
    );
}

/// A file marked *Assume Unchanged* whose name is not UTF-8, with local changes: its exclusion
/// is written from the name read with a replacement character, which matches nothing, so the
/// restore of the whole tree overwrites it (C4 again).
#[cfg(target_os = "linux")]
#[test]
fn gateguard_assume_unchanged_not_utf8_overwritten() {
    use std::os::unix::ffi::OsStrExt;
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("assumed_odd");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "committed\n");
    let odd = repo.join("cfg").join(std::ffi::OsStr::from_bytes(b"local\xff.conf"));
    fs::create_dir_all(repo.join("cfg")).unwrap();
    fs::write(&odd, "committed\n").unwrap();
    git(&repo, &["add", "cfg"]);
    git(&repo, &["commit", "-qm", "cfg"]);
    let out = common::git()
        .args(["update-index", "--assume-unchanged", "--"])
        .arg(&odd)
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(out.status.success());
    fs::write(&odd, "my local settings\n").unwrap();
    write(&repo, "f.txt", "changed\n");
    let result = ctrlgit_core::ops::discard_all(repo.to_str().unwrap()).map(|_| ());
    assert_eq!(
        fs::read_to_string(&odd).unwrap(),
        "my local settings\n",
        "the Assume Unchanged file with a name not UTF-8 was overwritten: {result:?}"
    );
}

/// A tracked folder that also holds a `.git` (a `git init` run in it by mistake): `covers_others`
/// takes it for a gitlink with nothing under it, so the restore of the folder runs without the
/// exclusions, and a file marked *Assume Unchanged* in it is overwritten (C4).
#[test]
fn gateguard_tracked_folder_with_dot_git_overwrites_assumed() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("tracked_dotgit");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "lib/a.txt", "committed\n");
    commit_file(&repo, "lib/local.cfg", "committed\n");
    ctrlgit_core::ops::set_assume_unchanged(
        repo.to_str().unwrap(),
        &["lib/local.cfg".to_string()],
        true,
    )
    .unwrap();
    git(&repo.join("lib"), &["init", "-q"]);
    write(&repo, "lib/local.cfg", "my local settings\n");
    write(&repo, "lib/a.txt", "changed\n");
    let result = ctrlgit_core::ops::discard_unstaged_files(repo.to_str().unwrap(), &["lib".into()])
        .map(|_| ());
    assert_eq!(
        fs::read_to_string(repo.join("lib/local.cfg")).unwrap(),
        "my local settings\n",
        "the Assume Unchanged file was overwritten: {result:?}"
    );
}

#[allow(dead_code)]
fn refused(result: &ctrlgit_core::AppResult<()>) -> bool {
    matches!(result, Err(AppError::Refused(_)))
}
