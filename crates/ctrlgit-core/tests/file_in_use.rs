//! A file git cannot replace: on Windows, one another program holds open without sharing its
//! deletion (Excel, Visual Studio, an antivirus reading it). Git for Windows asks "Should I try
//! again?" only when it has a terminal; CtrlGit runs it without one, so git answers no by itself
//! and goes on, as git on Linux does when the file's folder is read-only.
//!
//! `git checkout <branch>` then exits 0 halfway: HEAD is on the branch, the file still has the
//! old content, and the list of changes shows a modification that undoes the branch (review
//! 2026-11-20, W1). `git stash push` saves the stash, then fails to clean the files (W2). Every
//! checkout CtrlGit runs says so as an error that names the files, and a stash that was saved
//! says it was.
//!
//! The file in use is a read-only folder on Linux and macOS, and on Windows the file opened
//! with read sharing only, as those programs open it. Running as root (the Docker fallback)
//! a read-only folder does not stop anything, and the tests say they are skipped.

mod common;

use ctrlgit_core::ops;
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// A test's own folder in the temporary directory, empty; removed when dropped.
struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_file_in_use_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A repository in `area/repo`: `dir/b.txt` is "base" on `main` and "other" on `other`, which
/// also changes `a.txt`; `main` is checked out.
fn repo_with_other_branch(area: &Area) -> PathBuf {
    let repo = area.0.join("repo");
    std::fs::create_dir_all(repo.join("dir")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "T"),
        ("user.email", "t@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(&repo, &["config", key, value]);
    }
    std::fs::write(repo.join("a.txt"), "a\n2\n3\n").unwrap();
    std::fs::write(repo.join("dir/b.txt"), "base\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    git(&repo, &["checkout", "-q", "-b", "other"]);
    std::fs::write(repo.join("a.txt"), "a on other\n2\n3\n").unwrap();
    std::fs::write(repo.join("dir/b.txt"), "other\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "other"]);
    git(&repo, &["checkout", "-q", "main"]);
    ctrlgit_core::git::discover::canonical_path(&repo).unwrap()
}

/// `file` (relative to `repo`) cannot be replaced or deleted while this lives.
struct InUse {
    #[cfg(windows)]
    _file: std::fs::File,
    #[cfg(not(windows))]
    folder: PathBuf,
}

/// Makes `file` impossible to replace, or `None` where this system cannot (root ignores a
/// read-only folder).
fn hold(repo: &Path, file: &str) -> Option<InUse> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ only: git can read it (and stash it), not delete or replace it.
        const FILE_SHARE_READ: u32 = 1;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(repo.join(file))
            .expect("open the file without sharing its deletion");
        Some(InUse { _file: file })
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = repo.join(file).parent().unwrap().to_path_buf();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        let probe = folder.join(".probe");
        if std::fs::write(&probe, "").is_ok() {
            let _ = std::fs::remove_file(&probe);
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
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
        let _ = std::fs::set_permissions(&self.folder, std::fs::Permissions::from_mode(0o755));
    }
}

fn head(repo: &Path) -> String {
    git(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
        .trim()
        .to_string()
}

fn status(repo: &Path) -> String {
    git(repo, &["status", "--porcelain"])
}

fn read(repo: &Path, file: &str) -> String {
    std::fs::read_to_string(repo.join(file)).unwrap()
}

fn root(repo: &Path) -> &str {
    repo.to_str().unwrap()
}

/// The sentence every checkout ends with when `dir/b.txt` could not be updated.
fn assert_names_the_file(message: &str, whose: &str) {
    assert!(
        message.contains("'dir/b.txt' could not be updated: another program may have it open"),
        "{message}"
    );
    assert!(
        message.contains(&format!(
            "Close it, then use Discard on that file to bring the {whose} version."
        )),
        "{message}"
    );
}

#[test]
fn a_checkout_that_cannot_update_a_file_is_an_error_that_names_it() {
    let area = Area::new("checkout");
    let repo = repo_with_other_branch(&area);
    let Some(in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ops::checkout(root(&repo), "other")
        .expect_err("a checkout that left a file behind is not a success")
        .to_string();
    assert!(error.starts_with("Switched to 'other', but "), "{error}");
    assert_names_the_file(&error, "branch's");

    // What git did, and what it could not: HEAD moved, the file still has main's content.
    assert_eq!(head(&repo), "other");
    assert_eq!(read(&repo, "a.txt"), "a on other\n2\n3\n");
    assert_eq!(read(&repo, "dir/b.txt"), "base\n");
    assert_eq!(status(&repo), " M dir/b.txt\n");

    // The advice works: once the file is free, Discard brings the branch's version.
    drop(in_use);
    ops::discard_unstaged_files(root(&repo), &["dir/b.txt".to_string()]).unwrap();
    assert_eq!(read(&repo, "dir/b.txt"), "other\n");
    assert_eq!(status(&repo), "");
}

/// A file in use and a `post-checkout` hook that fails: git exits with the hook's code, and the
/// message still names the file, before the hook's words (review 2026-11-25: it was said as a
/// checkout done whose hook failed, the file left behind unsaid).
#[test]
fn a_checkout_with_a_file_in_use_and_a_failing_post_checkout_names_the_file() {
    let area = Area::new("checkout_hook");
    let repo = repo_with_other_branch(&area);
    let hook = repo.join(".git/hooks/post-checkout");
    std::fs::write(&hook, "#!/bin/sh\necho 'npm install failed' >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let Some(in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };
    let error = ops::checkout(root(&repo), "other")
        .expect_err("the hook failed and a file was left behind")
        .to_string();
    drop(in_use);
    assert!(
        error.starts_with("Switched to 'other', but the post-checkout hook failed."),
        "{error}"
    );
    assert_names_the_file(&error, "branch's");
    let (ours, words) = error
        .split_once(ops::POST_CHECKOUT_HOOK_SAID)
        .expect("the hook's words");
    assert!(ours.contains("'dir/b.txt' could not be updated"), "{error}");
    assert_eq!(words, "npm install failed.");
    assert!(ops::is_partly_done(&error));
    assert_eq!(head(&repo), "other");
}

#[test]
fn a_checkout_names_every_file_it_could_not_create_replace_or_delete() {
    let area = Area::new("several");
    let repo = repo_with_other_branch(&area);
    // On `other`, `dir/new.txt` is added and `dir/gone.txt` deleted as well.
    git(&repo, &["checkout", "-q", "other"]);
    std::fs::write(repo.join("dir/new.txt"), "new\n").unwrap();
    git(&repo, &["add", "dir/new.txt"]);
    git(&repo, &["commit", "-q", "-m", "new"]);
    git(&repo, &["checkout", "-q", "main"]);
    std::fs::write(repo.join("dir/gone.txt"), "gone\n").unwrap();
    git(&repo, &["add", "dir/gone.txt"]);
    git(&repo, &["commit", "-q", "-m", "gone"]);
    if cfg!(windows) {
        // A file open elsewhere is one file: Windows can still create and delete the others.
        return;
    }
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ops::checkout(root(&repo), "other").unwrap_err().to_string();
    assert!(
        error.contains(
            "'dir/gone.txt', 'dir/b.txt' and 'dir/new.txt' could not be updated: another program may have them open. Close them, then use Discard on those files to bring the branch's version."
        ),
        "{error}"
    );
    assert_eq!(head(&repo), "other");
}

#[test]
fn a_stash_that_cannot_clean_the_files_says_it_was_saved() {
    let area = Area::new("stash");
    let repo = repo_with_other_branch(&area);
    std::fs::write(repo.join("dir/b.txt"), "changed\n").unwrap();
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ops::stash_push_with_options(root(&repo), None, false, true, None)
        .expect_err("the files were not cleaned")
        .to_string();
    assert_eq!(
        error,
        "The stash was saved, but git could not clean 'dir/b.txt' (in use by another program). What was saved is whole only in the stash (stash@{0}): in the files it may be gone, or there in part. Do not drop the stash before you have applied it. All your changes were saved: to have them back, discard what is left in the files, then apply the stash."
    );
    // Saved once, and the change is still in the file.
    assert_eq!(git(&repo, &["stash", "list"]).lines().count(), 1);
    assert_eq!(
        git(&repo, &["show", "stash@{0}:dir/b.txt"]),
        "changed\n",
        "the stash has the change"
    );
    assert_eq!(read(&repo, "dir/b.txt"), "changed\n");
}

#[test]
fn a_stash_git_refuses_is_still_an_error_with_no_stash() {
    let area = Area::new("stash_refused");
    let repo = repo_with_other_branch(&area);
    let error = ops::stash_push_with_options(root(&repo), None, false, true, None)
        .expect_err("nothing to stash")
        .to_string();
    assert!(!error.contains("was saved"), "{error}");
    assert_eq!(git(&repo, &["stash", "list"]), "");
}

#[test]
fn a_new_branch_switched_to_with_a_file_in_use_is_an_error() {
    let area = Area::new("create_branch");
    let repo = repo_with_other_branch(&area);
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ops::create_branch(root(&repo), "topic", "other", true)
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("Created 'topic' and switched to it, but "),
        "{error}"
    );
    assert_names_the_file(&error, "branch's");
    assert_eq!(head(&repo), "topic");
    assert_eq!(read(&repo, "dir/b.txt"), "base\n");
}

#[test]
fn a_remote_branch_checked_out_with_a_file_in_use_is_an_error() {
    let area = Area::new("remote_branch");
    let repo = repo_with_other_branch(&area);
    // `origin/other` and no local `other`: checked out as a new local branch tracking it.
    let remote = area.0.join("remote.git");
    git(
        &area.0,
        &[
            "clone",
            "-q",
            "--bare",
            root(&repo),
            remote.to_str().unwrap(),
        ],
    );
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["fetch", "-q", "origin"]);
    git(&repo, &["branch", "-D", "other"]);
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ops::checkout(root(&repo), "origin/other")
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("Switched to 'other', but "), "{error}");
    assert_names_the_file(&error, "branch's");
    assert_eq!(head(&repo), "other");
    // Created once, tracking the remote branch: not created again without tracking.
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "other@{upstream}"]).trim(),
        "origin/other"
    );
}

#[test]
fn a_commit_checked_out_with_a_file_in_use_is_an_error_about_its_version() {
    let area = Area::new("detached");
    let repo = repo_with_other_branch(&area);
    let commit = git(&repo, &["rev-parse", "other"]).trim().to_string();
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ops::checkout(root(&repo), &commit).unwrap_err().to_string();
    assert!(
        error.starts_with(&format!("Switched to '{commit}', but ")),
        "{error}"
    );
    assert_names_the_file(&error, "commit's");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]).trim(), commit);
}

#[test]
fn reset_local_to_remote_stops_after_a_checkout_with_a_file_in_use() {
    let area = Area::new("reset_local");
    let repo = repo_with_other_branch(&area);
    let remote = area.0.join("remote.git");
    git(
        &area.0,
        &[
            "clone",
            "-q",
            "--bare",
            root(&repo),
            remote.to_str().unwrap(),
        ],
    );
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["fetch", "-q", "origin"]);
    // The local `other` has a commit the remote one lacks: Reset Local to Here drops it.
    git(&repo, &["checkout", "-q", "other"]);
    std::fs::write(repo.join("a.txt"), "only here\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "only here"]);
    let local_tip = git(&repo, &["rev-parse", "other"]);
    git(&repo, &["checkout", "-q", "main"]);
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ops::reset_branch_to_remote(root(&repo), "origin/other")
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("Switched to 'other', but "), "{error}");
    assert!(
        error.contains("'other' was not reset to 'origin/other'"),
        "{error}"
    );
    assert_names_the_file(&error, "branch's");
    // Not reset over a half-done checkout.
    assert_eq!(head(&repo), "other");
    assert_eq!(git(&repo, &["rev-parse", "other"]), local_tip);
}

#[test]
fn an_undone_checkout_with_a_file_in_use_is_an_error() {
    let area = Area::new("undo");
    let repo = repo_with_other_branch(&area);
    git(&repo, &["checkout", "-q", "other"]);
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ops::undo(root(&repo)).unwrap_err().to_string();
    assert!(
        error.starts_with("Switched back to 'main', but "),
        "{error}"
    );
    assert_names_the_file(&error, "branch's");
    assert_eq!(head(&repo), "main");
    assert_eq!(read(&repo, "dir/b.txt"), "other\n");
}

#[test]
fn an_autostashed_checkout_with_a_file_in_use_brings_the_changes_back_and_says_so() {
    let area = Area::new("autostash");
    let repo = repo_with_other_branch(&area);
    // A change git would refuse to overwrite, which merges with the branch's: the checkout
    // goes through a stash.
    std::fs::write(repo.join("a.txt"), "a\n2\nmine\n").unwrap();
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let r = root(&repo);
    let error = ops::checkout_with_autostash(r, "other", || ops::checkout(r, "other"))
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("Switched to 'other', but "), "{error}");
    assert_names_the_file(&error, "branch's");
    assert!(
        error.contains("Your uncommitted changes were stashed and applied again."),
        "{error}"
    );
    assert_eq!(head(&repo), "other");
    assert_eq!(read(&repo, "a.txt"), "a on other\n2\nmine\n");
    assert_eq!(git(&repo, &["stash", "list"]), "");
}

#[test]
fn an_autostash_that_cannot_clean_the_files_says_where_the_changes_are() {
    let area = Area::new("autostash_saved");
    let repo = repo_with_other_branch(&area);
    std::fs::write(repo.join("a.txt"), "a\n2\nmine\n").unwrap();
    std::fs::write(repo.join("dir/b.txt"), "mine too\n").unwrap();
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let r = root(&repo);
    let error = ops::checkout_with_autostash(r, "other", || ops::checkout(r, "other"))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(
            "The stash was saved, but git could not clean 'dir/b.txt' (in use by another program). What was saved is whole only in the stash (stash@{0}): in the files it may be gone, or there in part. Do not drop the stash before you have applied it. All your changes were saved: to have them back, discard what is left in the files, then apply the stash."
        ),
        "{error}"
    );
    assert_eq!(head(&repo), "main");
    assert_eq!(git(&repo, &["stash", "list"]).lines().count(), 1);
    assert_eq!(read(&repo, "dir/b.txt"), "mine too\n");
}

#[test]
fn a_bisect_step_with_a_file_in_use_is_an_error() {
    use ctrlgit_core::bisect::{BisectVerdict, bisect_mark, bisect_reset, bisect_start};
    let area = Area::new("bisect");
    let repo = repo_with_other_branch(&area);
    for n in 1..=4 {
        std::fs::write(repo.join("dir/b.txt"), format!("v{n}\n")).unwrap();
        git(&repo, &["commit", "-q", "-am", &format!("v{n}")]);
    }
    let r = root(&repo);
    let tested = || {
        git(&repo, &["rev-parse", "--short", "HEAD"])
            .trim()
            .to_string()
    };
    // What the message says to do: once the file is free, Discard brings the commit's version.
    let discard = || {
        ops::discard_unstaged_files(r, &["dir/b.txt".to_string()]).unwrap();
        assert_eq!(status(&repo), "");
    };

    let Some(in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };
    let error = bisect_start(r, "HEAD", Some("HEAD~4"))
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with(&format!("Checked out {} to test, but ", tested())),
        "{error}"
    );
    assert_names_the_file(&error, "commit's");
    assert_eq!(read(&repo, "dir/b.txt"), "v4\n");

    // Marked before discarding: the file left behind is a change git will not overwrite.
    let before = tested();
    let error = bisect_mark(r, BisectVerdict::Good, None)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("would be overwritten by checkout"),
        "{error}"
    );
    assert_eq!(tested(), before);
    drop(in_use);
    discard();

    let in_use = hold(&repo, "dir/b.txt").unwrap();
    let error = bisect_mark(r, BisectVerdict::Good, None)
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with(&format!("Checked out {} to test, but ", tested())),
        "{error}"
    );
    assert_ne!(tested(), before);
    assert_names_the_file(&error, "commit's");
    drop(in_use);
    discard();

    let _in_use = hold(&repo, "dir/b.txt").unwrap();
    let error = bisect_reset(r).unwrap_err().to_string();
    assert!(
        error.starts_with("Ended the bisect and switched back to 'main', but "),
        "{error}"
    );
    assert_names_the_file(&error, "branch's");
    assert_eq!(head(&repo), "main");
}

#[test]
fn a_pull_request_checked_out_with_a_file_in_use_is_an_error() {
    let area = Area::new("pull_request");
    let repo = repo_with_other_branch(&area);
    // GitHub keeps a pull request at `refs/pull/<n>/head`.
    let remote = area.0.join("remote.git");
    git(
        &area.0,
        &[
            "clone",
            "-q",
            "--bare",
            root(&repo),
            remote.to_str().unwrap(),
        ],
    );
    git(
        &remote,
        &["update-ref", "refs/pull/7/head", "refs/heads/other"],
    );
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    let Some(_in_use) = hold(&repo, "dir/b.txt") else {
        return;
    };

    let error = ctrlgit_core::checkout_pull_request_with_git(
        root(&repo),
        ctrlgit_core::ForgeProvider::GitHub,
        7,
        None,
        None,
    )
    .unwrap_err();
    assert!(error.starts_with("Switched to 'pr-7', but "), "{error}");
    assert_names_the_file(&error, "branch's");
    assert_eq!(head(&repo), "pr-7");
}

// Submodules: `git submodule update` checks each one out as `git checkout` does, and exits 0
// the same way when a file in one could not be updated (review 2026-11-20, W1).

/// A repository `area/<name>` whose `dir/b.txt` is "base", then "other" (`main` checked out at
/// "other"), configured for the tests.
fn sub_repo(area: &Area, name: &str) -> PathBuf {
    let repo = area.0.join(name);
    std::fs::create_dir_all(repo.join("dir")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    configure(&repo);
    std::fs::write(repo.join("dir/b.txt"), "base\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    std::fs::write(repo.join("dir/b.txt"), "other\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "other"]);
    repo
}

fn configure(repo: &Path) {
    for (key, value) in [
        ("user.name", "T"),
        ("user.email", "t@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
        ("protocol.file.allow", "always"),
    ] {
        git(repo, &["config", key, value]);
    }
}

/// A repository `area/repo` with the submodules `names` (each a [`sub_repo`]): `main` records
/// each at its "other" commit, while the submodule folder is checked out at "base", as after a
/// checkout that git did not follow into the submodules. Returns the repository and the
/// "other" commit.
fn repo_with_submodules(area: &Area, names: &[&str]) -> (PathBuf, String) {
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    configure(&repo);
    let mut other = String::new();
    for name in names {
        let sub = sub_repo(area, &format!("{name}-origin"));
        other = git(&sub, &["rev-parse", "HEAD"]).trim().to_string();
        let url = ctrlgit_core::git::discover::canonical_path(&sub)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        git(
            &repo,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                &url,
                name,
            ],
        );
        configure(&repo.join(name));
    }
    git(&repo, &["commit", "-q", "-m", "submodules"]);
    for name in names {
        git(&repo.join(name), &["checkout", "-q", "HEAD~1"]);
    }
    (
        ctrlgit_core::git::discover::canonical_path(&repo).unwrap(),
        other,
    )
}

fn sub_head(repo: &Path, sub: &str) -> String {
    git(&repo.join(sub), &["rev-parse", "HEAD"])
        .trim()
        .to_string()
}

#[test]
fn a_submodule_update_that_cannot_update_a_file_is_an_error_that_names_the_submodule() {
    let area = Area::new("submodule_update");
    let (repo, other) = repo_with_submodules(&area, &["s1"]);
    let Some(in_use) = hold(&repo, "s1/dir/b.txt") else {
        return;
    };

    let error = ops::update_submodules(root(&repo), None, false)
        .expect_err("an update that left a file behind is not a success")
        .to_string();
    assert_eq!(
        error,
        "Checked out submodule 's1', but 'dir/b.txt' in it could not be updated: another program may have it open. Close it, then open submodule 's1' and use Discard on that file to bring the commit's version."
    );
    assert!(ops::is_partly_done(&error));

    // The submodule is at the commit the repository records, its file as it was.
    assert_eq!(sub_head(&repo, "s1"), other);
    assert_eq!(read(&repo, "s1/dir/b.txt"), "base\n");
    assert_eq!(status(&repo.join("s1")), " M dir/b.txt\n");

    // The advice works: Discard in the submodule brings the commit's version.
    drop(in_use);
    ops::discard_unstaged_files(root(&repo.join("s1")), &["dir/b.txt".to_string()]).unwrap();
    assert_eq!(read(&repo, "s1/dir/b.txt"), "other\n");
    assert_eq!(status(&repo), "");
}

#[test]
fn a_submodule_update_after_a_checkout_with_a_file_in_use_says_in_one_of_them() {
    let area = Area::new("submodules_after_checkout");
    let (repo, _) = repo_with_submodules(&area, &["s1", "s2"]);
    let other = |name: &str| {
        git(
            &area.0.join(format!("{name}-origin")),
            &["rev-parse", "HEAD"],
        )
        .trim()
        .to_string()
    };
    let Some(_in_use) = hold(&repo, "s2/dir/b.txt") else {
        return;
    };

    // Two submodules updated: git does not say whose the file is.
    let error = ops::update_submodules_after_checkout(root(&repo), true)
        .expect_err("an update that left a file behind is not a success")
        .to_string();
    assert_eq!(
        error,
        "Checked out the submodules, but 'dir/b.txt' in one of them could not be updated: another program may have it open. Close it, then open the submodule that lists it as changed and use Discard on that file to bring the commit's version."
    );
    assert_eq!(sub_head(&repo, "s1"), other("s1"));
    assert_eq!(sub_head(&repo, "s2"), other("s2"));
    assert_eq!(read(&repo, "s1/dir/b.txt"), "other\n");
    assert_eq!(read(&repo, "s2/dir/b.txt"), "base\n");
}

#[test]
fn a_submodule_conflict_resolved_with_a_file_in_use_is_an_error_that_says_it_is_resolved() {
    let area = Area::new("submodule_conflict");
    let (repo, _) = repo_with_submodules(&area, &["s1"]);
    // Two branches move s1 to two commits of their own, both made on "base": a conflict.
    let sub = repo.join("s1");
    let mut commits = Vec::new();
    for side in ["ours", "theirs"] {
        git(&sub, &["checkout", "-q", "--detach", "HEAD~0"]);
        git(&sub, &["reset", "-q", "--hard", "main~1"]);
        std::fs::write(sub.join("dir/b.txt"), format!("{side}\n")).unwrap();
        git(&sub, &["commit", "-q", "-am", side]);
        commits.push(git(&sub, &["rev-parse", "HEAD"]).trim().to_string());
    }
    git(&repo, &["checkout", "-q", "-b", "theirs"]);
    git(
        &repo,
        &[
            "update-index",
            "--cacheinfo",
            &format!("160000,{},s1", commits[1]),
        ],
    );
    git(&repo, &["commit", "-q", "-m", "theirs"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(
        &repo,
        &[
            "update-index",
            "--cacheinfo",
            &format!("160000,{},s1", commits[0]),
        ],
    );
    git(&repo, &["commit", "-q", "-m", "ours"]);
    git(&sub, &["checkout", "-q", &commits[0]]);
    let merge = common::git()
        .args(["merge", "-q", "--no-edit", "theirs"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge conflicts on s1");
    assert!(git(&repo, &["ls-files", "--unmerged"]).contains("s1"));
    let Some(_in_use) = hold(&repo, "s1/dir/b.txt") else {
        return;
    };

    let error = ops::resolve_conflict_with_side(root(&repo), "s1", false)
        .expect_err("a resolution that left a file behind is not a success")
        .to_string();
    assert_eq!(
        error,
        "Checked out submodule 's1', but 'dir/b.txt' in it could not be updated: another program may have it open. Close it, then open submodule 's1' and use Discard on that file to bring the commit's version. The conflict of 's1' is resolved with that commit."
    );
    // Resolved with the incoming commit, which the submodule has; its file is as it was.
    assert_eq!(git(&repo, &["ls-files", "--unmerged"]), "");
    assert_eq!(sub_head(&repo, "s1"), commits[1]);
    assert_eq!(read(&repo, "s1/dir/b.txt"), "ours\n");
}

#[test]
fn a_checkout_with_submodule_recurse_names_the_submodule_it_could_not_update() {
    let area = Area::new("submodule_recurse");
    let (repo, other) = repo_with_submodules(&area, &["s1"]);
    // `main` at "base" too, `next` at "other": the submodule is at main's commit.
    let base = sub_head(&repo, "s1");
    git(&repo, &["checkout", "-q", "-b", "next"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(
        &repo,
        &["update-index", "--cacheinfo", &format!("160000,{base},s1")],
    );
    git(&repo, &["commit", "-q", "-m", "s1 at base"]);
    git(&repo, &["config", "submodule.recurse", "true"]);
    assert_eq!(status(&repo), "");
    let Some(in_use) = hold(&repo, "s1/dir/b.txt") else {
        return;
    };

    let error = ops::checkout(root(&repo), "next")
        .expect_err("a checkout that left a submodule behind is not a success")
        .to_string();
    // The submodule is named, not its file as if it were the repository's, and said as a
    // submodule: Discard Submodule Changes puts it at the branch's commit, Discard would not
    // (phase 6 of the review of 2026-11-20).
    assert_eq!(
        error,
        "Switched to 'next', but submodule 's1' could not be updated: another program may have a file in it open. Close it, then use Discard Submodule Changes in the submodule's sidebar menu to bring the branch's version."
    );
    assert_eq!(head(&repo), "next");
    assert_eq!(sub_head(&repo, "s1"), base);
    assert_ne!(base, other);

    // What the message says to do does it.
    drop(in_use);
    ops::discard_submodule_changes(
        root(&repo),
        "s1",
        &ops::submodule_discard_preview(root(&repo), "s1").unwrap(),
        false,
    )
    .expect("Discard Submodule Changes once the file is closed");
    assert_eq!(sub_head(&repo, "s1"), other);
    assert_eq!(status(&repo), "");
}

#[test]
fn a_submodule_discard_or_update_from_its_remote_with_a_file_in_use_is_an_error() {
    let area = Area::new("submodule_discard");
    let (repo, other) = repo_with_submodules(&area, &["s1"]);
    // Recorded at "base": Discard moves the submodule from "other" back to it, the update from
    // its remote to "other" again.
    let base = sub_head(&repo, "s1");
    git(&repo, &["add", "s1"]);
    git(&repo, &["commit", "-q", "-m", "s1 at base"]);
    git(&repo.join("s1"), &["checkout", "-q", &other]);
    let Some(in_use) = hold(&repo, "s1/dir/b.txt") else {
        return;
    };

    let error = ops::discard_submodule_changes(
        root(&repo),
        "s1",
        &ops::submodule_discard_preview(root(&repo), "s1").unwrap(),
        false,
    )
    .expect_err("a discard that left a file behind is not a success")
    .to_string();
    assert!(
        error.starts_with("Checked out submodule 's1', but 'dir/b.txt' in it could not be updated"),
        "{error}"
    );
    assert_eq!(sub_head(&repo, "s1"), base);
    assert_eq!(read(&repo, "s1/dir/b.txt"), "other\n");

    drop(in_use);
    git(&repo.join("s1"), &["checkout", "-q", "--", "dir/b.txt"]);
    let Some(_in_use) = hold(&repo, "s1/dir/b.txt") else {
        return;
    };
    let error = ops::update_submodule_from_remote(root(&repo), "s1", false)
        .expect_err("an update that left a file behind is not a success")
        .to_string();
    assert!(
        error.starts_with("Checked out submodule 's1', but 'dir/b.txt' in it could not be updated"),
        "{error}"
    );
    assert_eq!(sub_head(&repo, "s1"), other);
    assert_eq!(read(&repo, "s1/dir/b.txt"), "base\n");
}
