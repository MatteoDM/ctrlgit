//! Untracked folders that are Git repositories of their own, not submodules (`?? nested/`):
//! found by the refresh, read for their panel, and staged as the user chose — left out, or as
//! git does (embedded repositories) without letting one with no commit fail the whole `git add`.

mod common;

use ctrlgit_core::config::CtrlGitConfig as AppConfig;
use ctrlgit_core::ops::{
    NestedStaging, add_submodule, nested_repositories_covered, read_nested_repository,
    repositories_without_commit, stage_with_nested_repositories,
};
use ctrlgit_core::repo::{RefreshOutcome, refresh_repo_state};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_nested_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create test area");
        Self(root)
    }

    fn repo(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(&path).expect("create repository directory");
        git(&path, &["init", "-q", "-b", "main"]);
        git(&path, &["config", "user.name", "CtrlGit Nested"]);
        git(&path, &["config", "user.email", "nested@example.invalid"]);
        git(&path, &["config", "commit.gpgsign", "false"]);
        git(&path, &["config", "core.autocrlf", "false"]);
        path
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_result(root: &Path, args: &[&str]) -> std::process::Output {
    common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git")
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = git_result(root, args);
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn root(path: &Path) -> &str {
    path.to_str().expect("UTF-8 temp path")
}

fn commit_file(repo: &Path, path: &str, content: &str) -> String {
    let file = repo.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).expect("write file");
    git(repo, &["add", "--", path]);
    git(repo, &["commit", "-qm", path]);
    git(repo, &["rev-parse", "HEAD"])
}

fn status(repo: &Path) -> String {
    git(repo, &["status", "--porcelain", "-uall"])
}

/// A parent with a change of its own and three repositories of their own: `nested/` with a
/// commit, `empty/` with none, and `tools/deep/` inside an untracked folder that also holds a
/// plain file.
struct Fixture {
    _area: TestArea,
    parent: PathBuf,
    nested_head: String,
}

fn fixture(name: &str) -> Fixture {
    let area = TestArea::new(name);
    let parent = area.repo("parent");
    commit_file(&parent, "a.txt", "one\n");
    fs::write(parent.join("a.txt"), "one\ntwo\n").unwrap();
    let nested = area.repo("parent/nested");
    let nested_head = commit_file(&nested, "inner.txt", "inner\n");
    fs::write(nested.join("inner.txt"), "inner changed\n").unwrap();
    fs::write(nested.join("draft.txt"), "draft\n").unwrap();
    let empty = area.repo("parent/empty");
    fs::write(empty.join("todo.txt"), "todo\n").unwrap();
    let deep = area.repo("parent/tools/deep");
    commit_file(&deep, "deep.txt", "deep\n");
    fs::write(parent.join("tools/readme.txt"), "tools\n").unwrap();
    Fixture {
        _area: area,
        parent,
        nested_head,
    }
}

/// git lists each repository as one untracked folder and never looks inside; the refresh
/// marks those folders as repositories, in a full read and in a tick, and a folder that stops
/// being one (its `.git` removed) is listed file by file and no longer marked.
#[test]
fn the_refresh_marks_the_untracked_folders_that_are_repositories() {
    let fx = fixture("marks");
    let parent = &fx.parent;
    let listed = status(parent);
    for line in [
        "?? nested/",
        "?? empty/",
        "?? tools/deep/",
        "?? tools/readme.txt",
    ] {
        assert!(listed.lines().any(|l| l == line), "{listed}");
    }
    assert!(
        !listed.contains("inner.txt"),
        "git does not look inside: {listed}"
    );

    let config = AppConfig::default();
    let (outcome, cursor) =
        refresh_repo_state(root(parent), 200, None, None, &config, None).expect("full refresh");
    let RefreshOutcome::Full(state) = outcome else {
        panic!("a first refresh is full");
    };
    let mut marked = state.working.nested_repositories.clone();
    marked.sort();
    assert_eq!(marked, ["empty/", "nested/", "tools/deep/"]);
    assert!(state.working.is_nested_repository("nested/"));
    assert!(!state.working.is_nested_repository("tools/readme.txt"));

    // A tick sees one appear, and one stop being a repository.
    let later = parent.join("later");
    fs::create_dir_all(&later).unwrap();
    git(&later, &["init", "-q", "-b", "main"]);
    fs::remove_dir_all(parent.join("empty/.git")).unwrap();
    let (outcome, _) =
        refresh_repo_state(root(parent), 200, None, None, &config, Some(&cursor)).expect("tick");
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("only the working tree changed: {outcome:?}");
    };
    let mut marked = snapshot.working.nested_repositories.clone();
    marked.sort();
    assert_eq!(marked, ["later/", "nested/", "tools/deep/"]);
    assert!(
        snapshot
            .working
            .unstaged
            .iter()
            .any(|file| file.path == "empty/todo.txt"),
        "a plain folder is listed file by file"
    );
}

/// The panel's read says what git says inside the repository: its branch and commit, its
/// remote (origin first), and how many changes `git status` lists there; one with no commit
/// has no head, and a folder that is no longer a repository says so.
#[test]
fn the_panel_reads_what_git_says_inside_the_repository() {
    let fx = fixture("read");
    let parent = &fx.parent;
    let nested = parent.join("nested");
    git(
        &nested,
        &[
            "remote",
            "add",
            "backup",
            "https://example.invalid/backup.git",
        ],
    );
    git(
        &nested,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/inner.git",
        ],
    );
    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        let read = read_nested_repository(root(parent), "nested/").expect("read nested");
        assert_eq!(read.path, "nested/");
        assert_eq!(read.branch.as_deref(), Some("main"), "inproc {inproc}");
        assert_eq!(read.head.as_deref(), Some(fx.nested_head.as_str()));
        assert_eq!(read.remote_url(), Some("https://example.invalid/inner.git"));
        // ` M inner.txt` and `?? draft.txt`, as git status lists them there.
        assert_eq!(status(&nested).lines().count(), 2);
        assert_eq!(read.changes, Some(2), "inproc {inproc}");

        let empty = read_nested_repository(root(parent), "empty/").expect("read empty");
        assert_eq!(empty.head, None);
        assert_eq!(empty.branch.as_deref(), Some("main"));
        assert_eq!(empty.remote, None);
        assert_eq!(empty.changes, Some(1));

        git(&nested, &["checkout", "-q", "--detach"]);
        let detached = read_nested_repository(root(parent), "nested/").expect("read detached");
        assert_eq!(detached.branch, None);
        assert_eq!(detached.head.as_deref(), Some(fx.nested_head.as_str()));
        git(&nested, &["checkout", "-q", "main"]);
    }
    ctrlgit_core::git::inproc::set_enabled(true);

    assert_eq!(
        repositories_without_commit(root(parent), &["nested/".into(), "empty/".into()]),
        ["empty/"]
    );
    let gone = read_nested_repository(root(parent), "tools/readme.txt/")
        .expect_err("not a repository")
        .to_string();
    assert!(gone.contains("is no longer a Git repository"), "{gone}");
}

/// What a Stage covers: the folder itself, or a folder holding it, or everything.
#[test]
fn a_stage_covers_the_repositories_inside_the_folders_given() {
    let repositories: Vec<String> = ["nested/", "tools/deep/"].map(String::from).to_vec();
    let covered = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        nested_repositories_covered(&paths, &repositories)
    };
    assert_eq!(covered(&["nested/"]), ["nested/"]);
    assert_eq!(covered(&["nested"]), ["nested/"]);
    assert_eq!(covered(&["tools/"]), ["tools/deep/"]);
    assert_eq!(covered(&["."]), ["nested/", "tools/deep/"]);
    assert!(covered(&["a.txt", "tools/readme.txt", "nest"]).is_empty());
}

/// git's own `git add -A` fails for every file when one nested repository has no commit, and
/// records the others as embedded repositories. *Stage the Rest* stages everything else and
/// leaves the repositories untracked; *Stage as Embedded Repository* records the ones with a
/// commit as git does (a gitlink at their HEAD) and leaves the one without, instead of failing.
#[test]
fn staging_leaves_the_repositories_out_or_embeds_them_without_failing_on_one_with_no_commit() {
    let fx = fixture("stage");
    let parent = &fx.parent;
    let repositories: Vec<String> = ["empty/", "nested/", "tools/deep/"]
        .map(String::from)
        .to_vec();

    // What git does on its own: nothing staged at all.
    let add_all = git_result(parent, &["add", "-A"]);
    assert!(!add_all.status.success());
    assert!(
        String::from_utf8_lossy(&add_all.stderr).contains("does not have a commit checked out"),
        "{}",
        String::from_utf8_lossy(&add_all.stderr)
    );
    assert_eq!(git(parent, &["diff", "--cached", "--name-only"]), "");

    // Stage All, leaving them out.
    let done = stage_with_nested_repositories(
        root(parent),
        None,
        &repositories,
        NestedStaging::LeaveOut,
        &[],
    )
    .expect("stage the rest");
    assert_eq!(done.left_out, repositories);
    assert!(done.embedded.is_empty());
    let after = status(parent);
    for line in [
        "M  a.txt",
        "A  tools/readme.txt",
        "?? empty/",
        "?? nested/",
        "?? tools/deep/",
    ] {
        assert!(after.lines().any(|l| l == line), "{after}");
    }
    git(parent, &["reset", "-q"]);

    // Stage All, as git does: the two with a commit embedded, the empty one left and named.
    let done = stage_with_nested_repositories(
        root(parent),
        None,
        &repositories,
        NestedStaging::Embed,
        &[],
    )
    .expect("stage embedded");
    assert_eq!(done.embedded, ["nested/", "tools/deep/"]);
    assert_eq!(done.left_out, ["empty/"]);
    assert_eq!(done.without_commit, ["empty/"]);
    let index = git(parent, &["ls-files", "-s", "--", "nested", "tools/deep"]);
    assert!(
        index.contains(&format!("160000 {} 0\tnested", fx.nested_head)),
        "{index}"
    );
    assert!(
        index.contains("160000 ") && index.contains("\ttools/deep"),
        "{index}"
    );
    assert!(status(parent).lines().any(|l| l == "?? empty/"));
    git(parent, &["reset", "-q"]);

    // A folder holding one, given by itself: its other files staged, the repository left.
    let done = stage_with_nested_repositories(
        root(parent),
        Some(&["tools/".to_string()]),
        &["tools/deep/".to_string()],
        NestedStaging::LeaveOut,
        &[],
    )
    .expect("stage the folder");
    assert_eq!(done.left_out, ["tools/deep/"]);
    assert_eq!(
        git(parent, &["diff", "--cached", "--name-only"]),
        "tools/readme.txt"
    );
    git(parent, &["reset", "-q"]);

    // The repository alone, left out: nothing to give git, nothing fails.
    stage_with_nested_repositories(
        root(parent),
        Some(&["empty/".to_string()]),
        &["empty/".to_string()],
        NestedStaging::Embed,
        &[],
    )
    .expect("an empty repository alone stages nothing");
    assert_eq!(git(parent, &["diff", "--cached", "--name-only"]), "");
}

/// *Add as Submodule…* of a nested repository runs `git submodule add <its remote> <folder>`:
/// git adds the repository already there (no clone), recording its commit and the URL.
#[test]
fn adding_a_nested_repository_as_a_submodule_keeps_it_where_it_is() {
    let fx = fixture("submodule");
    let parent = &fx.parent;
    let nested = parent.join("nested");
    git(
        &nested,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/inner.git",
        ],
    );
    let read = read_nested_repository(root(parent), "nested/").expect("read");
    add_submodule(
        root(parent),
        read.remote_url().expect("a remote"),
        read.path.trim_end_matches('/'),
        None,
    )
    .expect("add as submodule");
    let gitmodules = fs::read_to_string(parent.join(".gitmodules")).expect(".gitmodules");
    assert!(
        gitmodules.contains("path = nested")
            && gitmodules.contains("url = https://example.invalid/inner.git"),
        "{gitmodules}"
    );
    assert_eq!(
        git(parent, &["ls-files", "-s", "--", "nested"]),
        format!("160000 {} 0\tnested", fx.nested_head)
    );
    // Its work stays where it was.
    assert_eq!(
        fs::read_to_string(nested.join("inner.txt")).unwrap(),
        "inner changed\n"
    );
    assert!(nested.join("draft.txt").exists());

    // One with no commit: git refuses, as the dialog says before.
    let refused = add_submodule(root(parent), "https://example.invalid/e.git", "empty", None)
        .expect_err("no commit")
        .to_string();
    assert!(
        refused.contains("does not have a commit checked out"),
        "{refused}"
    );
}

/// With `status.showUntrackedFiles=no` the list shows no nested repository, but `git add -A`
/// still meets one with no commit and fails for every file: Stage All leaves it out, names it,
/// and stages the rest. Staging a folder holding one does the same.
#[test]
fn a_repository_with_no_commit_the_list_hides_does_not_fail_stage_all() {
    let fx = fixture("hidden");
    let parent = &fx.parent;
    git(parent, &["config", "status.showUntrackedFiles", "no"]);
    assert!(
        !git_result(parent, &["add", "-A"]).status.success(),
        "git alone fails"
    );

    let refused =
        ctrlgit_core::ops::stage_all_keeping(root(parent), &[]).expect("stage all, leaving it");
    assert_eq!(refused, ["empty/"]);
    let staged = git(parent, &["diff", "--cached", "--name-only"]);
    assert!(staged.lines().any(|l| l == "a.txt"), "{staged}");
    assert!(!staged.contains("empty"), "{staged}");
    git(parent, &["reset", "-q"]);

    // Staging the repository with no commit alone: nothing to do, nothing fails.
    let refused =
        ctrlgit_core::ops::stage_files_keeping(root(parent), &["empty/".to_string()], &[])
            .expect("nothing to stage");
    assert_eq!(refused, ["empty/"]);
    // A folder holding one, with a file next to it.
    fs::create_dir_all(parent.join("box")).unwrap();
    fs::write(parent.join("box/note.txt"), "note\n").unwrap();
    git(&parent.join("box"), &["init", "-q", "-b", "main", "inner"]);
    let refused = ctrlgit_core::ops::stage_files_keeping(root(parent), &["box/".to_string()], &[])
        .expect("stage the folder");
    assert_eq!(refused, ["box/inner/"]);
    assert_eq!(
        git(parent, &["diff", "--cached", "--name-only"]),
        "box/note.txt"
    );
}

/// A remote given as a relative path is relative to the nested repository; `.gitmodules` would
/// read it relative to this repository's remote, so *Add as Submodule…* gets it absolute.
#[test]
fn a_relative_remote_is_made_absolute_for_the_submodule() {
    let fx = fixture("relative");
    let parent = &fx.parent;
    let nested = parent.join("nested");
    let upstream = parent.parent().unwrap().join("up.git");
    git(
        parent.parent().unwrap(),
        &["init", "-q", "--bare", upstream.to_str().unwrap()],
    );
    git(&nested, &["remote", "add", "origin", "../../up.git"]);
    let read = read_nested_repository(root(parent), "nested/").expect("read");
    assert_eq!(read.remote_url(), Some("../../up.git"));
    let url = read.submodule_url(root(parent)).expect("a url");
    assert_eq!(
        std::path::PathBuf::from(&url),
        ctrlgit_core::git::discover::canonical_path(&upstream).unwrap()
    );
    git(
        &nested,
        &[
            "remote",
            "set-url",
            "origin",
            "https://example.invalid/x.git",
        ],
    );
    let read = read_nested_repository(root(parent), "nested/").expect("read");
    assert_eq!(
        read.submodule_url(root(parent)).as_deref(),
        Some("https://example.invalid/x.git")
    );
}
