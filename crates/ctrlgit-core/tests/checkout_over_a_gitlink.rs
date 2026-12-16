//! A checkout to a commit that has a file where `HEAD` has a gitlink (0.34 phase 1b, the release
//! review of 2026-12-07, minor 3). git deletes the gitlink's folder to write the file, with the
//! repository in it, its `.git` and its uncommitted work, and says only *Switched to branch*
//! (`git checkout`, `git switch`, `--recurse-submodules` alike; a real submodule keeps its history
//! in `.git/modules`, not its work). CtrlGit refuses before git runs, as the *Hard Reset* does, and
//! names the repository (Matteo, 2026-12-16). Where the commit has a folder or nothing at that
//! path, git leaves the repository ("unable to rmdir"), and the checkout runs.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{checkout, create_branch, reset_branch_to_remote, undo};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_checkout_gitlink_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&path).unwrap())
    }

    /// A repository with one commit holding `base.txt`.
    fn repo(&self) -> PathBuf {
        let repo = self.0.join("repo");
        init(&repo);
        write(&repo, "base.txt", "base\n");
        git(&repo, &["add", "base.txt"]);
        git(&repo, &["commit", "-qm", "base"]);
        repo
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn init(repo: &Path) {
    fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
    git(repo, &["config", "core.autocrlf", "false"]);
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A repository of its own at `path` in `repo`, with `x.txt` committed.
fn embedded(repo: &Path, path: &str) {
    let nested = repo.join(path);
    init(&nested);
    write(&nested, "x.txt", "committed\n");
    git(&nested, &["add", "x.txt"]);
    git(&nested, &["commit", "-qm", "inside"]);
}

/// `old` has a file `a`; `main` (checked out) has the repository at `a` as a gitlink, with an
/// uncommitted change and an untracked file in it.
fn file_then_gitlink(area: &Area) -> PathBuf {
    let repo = area.repo();
    write(&repo, "a", "a file\n");
    git(&repo, &["add", "a"]);
    git(&repo, &["commit", "-qm", "a is a file"]);
    git(&repo, &["branch", "old"]);
    git(&repo, &["rm", "-q", "a"]);
    embedded(&repo, "a");
    git(&repo, &["add", "a"]);
    git(&repo, &["commit", "-qm", "a is a repository"]);
    write(&repo, "a/x.txt", "work\n");
    write(&repo, "a/new.txt", "untracked\n");
    repo
}

/// The repository at `a` with its history and its work, and `HEAD` on `main`.
fn assert_kept(repo: &Path) {
    assert!(repo.join("a/.git").is_dir(), "a/.git went");
    assert_eq!(fs::read_to_string(repo.join("a/x.txt")).unwrap(), "work\n");
    assert_eq!(
        fs::read_to_string(repo.join("a/new.txt")).unwrap(),
        "untracked\n"
    );
    assert_eq!(git(repo, &["branch", "--show-current"]).trim(), "main");
}

fn refusal(result: Result<impl std::fmt::Debug, AppError>) -> String {
    match result {
        Err(AppError::Refused(message)) => message,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn branch_checkout__refuses_a_branch_with_a_file_where_a_repository_is() {
    let area = Area::new("file");
    let repo = file_then_gitlink(&area);
    let message = refusal(checkout(s(&repo), "old"));
    assert!(message.contains("'a/'"), "{message}");
    assert!(message.contains("Git repository"), "{message}");
    assert!(message.contains("Deinitialize"), "{message}");
    assert_kept(&repo);
}

#[test]
fn branch_checkout__refuses_a_file_above_a_repository_deeper_in() {
    let area = Area::new("deep");
    let repo = area.repo();
    write(&repo, "d", "a file\n");
    git(&repo, &["add", "d"]);
    git(&repo, &["commit", "-qm", "d is a file"]);
    git(&repo, &["branch", "old"]);
    git(&repo, &["rm", "-q", "d"]);
    write(&repo, "d/k.txt", "tracked\n");
    embedded(&repo, "d/sub");
    git(&repo, &["add", "d"]);
    git(&repo, &["commit", "-qm", "d holds a repository"]);
    write(&repo, "d/sub/x.txt", "work\n");
    let message = refusal(checkout(s(&repo), "old"));
    assert!(message.contains("'d/sub/'"), "{message}");
    assert!(repo.join("d/sub/.git").is_dir());
    assert_eq!(
        fs::read_to_string(repo.join("d/sub/x.txt")).unwrap(),
        "work\n"
    );
}

#[test]
fn branch_checkout__refuses_a_submodule_whose_history_is_in_the_git_directory() {
    let area = Area::new("submodule");
    let upstream = area.0.join("up");
    init(&upstream);
    write(&upstream, "x.txt", "committed\n");
    git(&upstream, &["add", "x.txt"]);
    git(&upstream, &["commit", "-qm", "up"]);
    let repo = area.repo();
    write(&repo, "a", "a file\n");
    git(&repo, &["add", "a"]);
    git(&repo, &["commit", "-qm", "a is a file"]);
    git(&repo, &["branch", "old"]);
    git(&repo, &["rm", "-q", "a"]);
    git(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            s(&upstream),
            "a",
        ],
    );
    git(&repo, &["commit", "-qm", "a is a submodule"]);
    write(&repo, "a/x.txt", "work\n");
    let message = refusal(checkout(s(&repo), "old"));
    assert!(message.contains("'a/'"), "{message}");
    assert_eq!(fs::read_to_string(repo.join("a/x.txt")).unwrap(), "work\n");
}

#[test]
fn branch_checkout__runs_where_the_branch_has_a_folder_or_nothing() {
    let area = Area::new("folder");
    let repo = area.repo();
    git(&repo, &["branch", "nothing"]);
    write(&repo, "a/y.txt", "in a folder\n");
    git(&repo, &["add", "a"]);
    git(&repo, &["commit", "-qm", "a is a folder"]);
    git(&repo, &["branch", "folder"]);
    git(&repo, &["rm", "-rq", "a"]);
    embedded(&repo, "a");
    git(&repo, &["add", "a"]);
    git(&repo, &["commit", "-qm", "a is a repository"]);
    write(&repo, "a/x.txt", "work\n");
    checkout(s(&repo), "nothing").expect("git leaves the repository");
    assert_eq!(fs::read_to_string(repo.join("a/x.txt")).unwrap(), "work\n");
    git(&repo, &["checkout", "-q", "main"]);
    checkout(s(&repo), "folder").expect("git leaves the repository");
    assert!(repo.join("a/.git").is_dir());
}

#[test]
fn branch_create__refuses_to_check_out_a_new_branch_where_a_repository_is_in_the_way() {
    let area = Area::new("create");
    let repo = file_then_gitlink(&area);
    let message = refusal(create_branch(s(&repo), "again", "old", true));
    assert!(message.contains("'a/'"), "{message}");
    assert_kept(&repo);
    assert!(
        common::git()
            .args(["rev-parse", "--verify", "-q", "refs/heads/again"])
            .current_dir(&repo)
            .output()
            .unwrap()
            .stdout
            .is_empty(),
        "the branch was made"
    );
}

#[test]
fn undo_undo__refuses_to_check_out_back_where_a_repository_is_in_the_way() {
    let area = Area::new("undo");
    let repo = file_then_gitlink(&area);
    // Move the repository aside, go to `old` and back to `main` with CtrlGit, then put it back:
    // Undo of that checkout goes to `old`, where `a` is a file.
    fs::rename(repo.join("a"), area.0.join("aside")).unwrap();
    checkout(s(&repo), "old").unwrap();
    checkout(s(&repo), "main").unwrap();
    fs::remove_dir_all(repo.join("a")).ok();
    fs::rename(area.0.join("aside"), repo.join("a")).unwrap();
    let message = refusal(undo(s(&repo)));
    assert!(message.contains("'a/'"), "{message}");
    assert_kept(&repo);
}

/// `git checkout <name>` takes the branch of that name before a tag of it, where `rev-parse` takes
/// the tag (counter-review of phase 1b): the branch is what is read, or a tag with nothing at `a`
/// would let the branch's file delete the repository.
#[test]
fn branch_checkout__reads_the_branch_not_a_tag_of_its_name() {
    let area = Area::new("tag");
    let repo = file_then_gitlink(&area);
    let first = git(&repo, &["rev-list", "--max-parents=0", "HEAD"]);
    git(&repo, &["tag", "old", first.trim()]);
    let message = refusal(checkout(s(&repo), "old"));
    assert!(message.contains("'a/'"), "{message}");
    assert_kept(&repo);
}

/// *Reset Local to Here* runs `git reset --keep`, which deletes the repository as a checkout does
/// (counter-review of phase 1b): refused before it, with the branch where it was.
#[test]
fn branch_reset_local_to_remote__refuses_a_remote_branch_with_a_file_where_a_repository_is() {
    let area = Area::new("reset_local");
    let repo = file_then_gitlink(&area);
    let before = git(&repo, &["rev-parse", "HEAD"]);
    let old = git(&repo, &["rev-parse", "old"]);
    git(
        &repo,
        &["update-ref", "refs/remotes/origin/main", old.trim()],
    );
    let message = refusal(reset_branch_to_remote(s(&repo), "origin/main"));
    assert!(message.contains("'a/'"), "{message}");
    assert!(
        message.contains("where 'origin/main' has a file"),
        "{message}"
    );
    assert_kept(&repo);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), before);
}
