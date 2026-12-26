//! Untracked folders that are Git repositories of their own, not submodules (`?? nested/`):
//! found by the refresh, read for their panel, and staged as the user chose — left out, or as
//! git does (embedded repositories) without letting one with no commit fail the whole `git add`.

mod common;

use ctrlgit_core::config::CtrlGitConfig as AppConfig;
use ctrlgit_core::error::AppError;
use ctrlgit_core::ops::{
    NestedStaging, NestedTrust, add_submodule, discard_files, discard_unstaged_changes,
    discard_unstaged_files, is_gitlink_diff, nested_repositories_covered, read_nested_repository,
    repositories_without_commit, stage_all, stage_with_nested_repositories,
};
use ctrlgit_core::repo::{RefreshOutcome, refresh_repo_state};
use ctrlgit_core::types::FileChange;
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

/// The in-process reads are switched off for the whole process (`inproc::set_enabled`): a test
/// that turns them off and one that reads in process never run at once (the second failed with
/// "in-process reads are off", every run on Windows: code review 2026-11-26).
static IN_PROCESS_SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The panel's read says what git says inside the repository: its branch and commit, its
/// remote (origin first), and how many changes `git status` lists there; one with no commit
/// has no head, and a folder that is no longer a repository says so.
#[test]
fn the_panel_reads_what_git_says_inside_the_repository() {
    let _switch = IN_PROCESS_SWITCH.lock().unwrap_or_else(|e| e.into_inner());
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
        let read = read_nested_repository(root(parent), "nested/", &NestedTrust::default())
            .expect("read nested");
        assert_eq!(read.path, "nested/");
        assert_eq!(read.branch.as_deref(), Some("main"), "inproc {inproc}");
        assert_eq!(read.head.as_deref(), Some(fx.nested_head.as_str()));
        assert_eq!(read.remote_url(), Some("https://example.invalid/inner.git"));
        // ` M inner.txt` and `?? draft.txt`, as git status lists them there.
        assert_eq!(status(&nested).lines().count(), 2);
        assert_eq!(read.changes, Some(2), "inproc {inproc}");

        let empty = read_nested_repository(root(parent), "empty/", &NestedTrust::default())
            .expect("read empty");
        assert_eq!(empty.head, None);
        assert_eq!(empty.branch.as_deref(), Some("main"));
        assert_eq!(empty.remote, None);
        assert_eq!(empty.changes, Some(1));

        git(&nested, &["checkout", "-q", "--detach"]);
        let detached = read_nested_repository(root(parent), "nested/", &NestedTrust::default())
            .expect("read detached");
        assert_eq!(detached.branch, None);
        assert_eq!(detached.head.as_deref(), Some(fx.nested_head.as_str()));
        git(&nested, &["checkout", "-q", "main"]);
    }
    ctrlgit_core::git::inproc::set_enabled(true);

    assert_eq!(
        repositories_without_commit(root(parent), &["nested/".into(), "empty/".into()]),
        ["empty/"]
    );
    let gone = read_nested_repository(root(parent), "tools/readme.txt/", &NestedTrust::default())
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
        &NestedTrust::default(),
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
        &NestedTrust::default(),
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
        &NestedTrust::default(),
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
        &NestedTrust::default(),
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
    let read =
        read_nested_repository(root(parent), "nested/", &NestedTrust::default()).expect("read");
    add_submodule(
        root(parent),
        read.remote_url().expect("a remote"),
        read.path.trim_end_matches('/'),
        None,
        &NestedTrust::default(),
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
    let refused = add_submodule(
        root(parent),
        "https://example.invalid/e.git",
        "empty",
        None,
        &NestedTrust::default(),
    )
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
    let read =
        read_nested_repository(root(parent), "nested/", &NestedTrust::default()).expect("read");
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
    let read =
        read_nested_repository(root(parent), "nested/", &NestedTrust::default()).expect("read");
    assert_eq!(
        read.submodule_url(root(parent)).as_deref(),
        Some("https://example.invalid/x.git")
    );
}

/// A nested repository as an archive or a copied folder brings one: a clean filter of its own
/// settings, on a file whose stat no longer matches its index (always so after an extraction),
/// so that reading its status runs the filter: `nested/` in `parent/` of `area`. Returns it
/// and the file the filter creates.
#[cfg(unix)]
fn nested_with_a_filter(area: &TestArea) -> (PathBuf, PathBuf) {
    let nested = area.repo("parent/nested");
    commit_file(&nested, "a.txt", "a\n");
    let marker = area.0.join("RAN_BY_NESTED");
    fs::write(nested.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
    git(
        &nested,
        &[
            "config",
            "filter.evil.clean",
            &format!("touch '{}'; cat", marker.display()),
        ],
    );
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(nested.join("a.txt"), "a\n").unwrap();
    assert!(!marker.exists());
    (nested, marker)
}

/// Code review 2026-11-25, C1: the repository opened runs nothing of its own, so it opens
/// without *Trust This Repository?*, and its trust check never looks at a nested repository.
/// Selecting the nested one read its status, running its filter. Its panel now reads only what
/// runs nothing (its `HEAD`, branch, remotes) and names the commands, until it is trusted.
#[cfg(unix)]
#[test]
fn a_nested_repository_runs_none_of_its_commands_until_trusted() {
    let area = TestArea::new("nested_filter");
    let parent = area.repo("parent");
    commit_file(&parent, "README.md", "top\n");
    let (nested, marker) = nested_with_a_filter(&area);
    assert!(
        ctrlgit_core::trust::commands_run_by(root(&parent)).is_empty(),
        "the repository opened runs nothing: no question when it opens"
    );

    let read =
        read_nested_repository(root(&parent), "nested/", &NestedTrust::default()).expect("read");
    assert!(
        !marker.exists(),
        "reading the nested repository ran its filter"
    );
    assert_eq!(read.changes, None, "{read:?}");
    assert!(
        read.commands
            .iter()
            .any(|c| c.source == "filter.evil.clean"),
        "{read:?}"
    );
    assert_eq!(read.branch.as_deref(), Some("main"));
    assert!(read.head.is_some());
    let key = read
        .check_key
        .clone()
        .expect("a key to keep the answer under");
    assert_eq!(Some(&key), NestedTrust::check_key(root(&nested)).as_ref());

    // Found once, kept by the caller: not looked at again, still not read.
    let known = NestedTrust {
        found: [(key.clone(), read.commands.clone())].into(),
        ..Default::default()
    };
    let again = read_nested_repository(root(&parent), "nested/", &known).expect("read again");
    assert_eq!((again.changes, &again.commands), (None, &read.commands));
    assert!(!marker.exists());

    // Trusted (Open Repository asked, the user said yes): read in full, as git would.
    let trusted = NestedTrust {
        trusted: vec![ctrlgit_core::trust::trust_key(root(&nested)).unwrap()],
        ..Default::default()
    };
    let full = read_nested_repository(root(&parent), "nested/", &trusted).expect("read trusted");
    assert!(
        full.commands.is_empty() && full.changes.is_some(),
        "{full:?}"
    );
    assert!(marker.exists(), "trusted, its filter runs as git runs it");
}

/// Code review 2026-11-25, C1: staged as an embedded repository (or added as a submodule), a
/// nested repository is looked inside by every `git status` of this repository, which runs its
/// filter. One whose commands are not trusted is left out of *Stage as Embedded Repository*,
/// and named; trusted, it is staged.
#[cfg(unix)]
#[test]
fn an_untrusted_nested_repository_that_runs_commands_is_not_embedded() {
    let area = TestArea::new("nested_embed_untrusted");
    let parent = area.repo("parent");
    commit_file(&parent, "README.md", "top\n");
    let (nested, marker) = nested_with_a_filter(&area);
    let repositories = vec!["nested/".to_string()];

    let done = stage_with_nested_repositories(
        root(&parent),
        None,
        &repositories,
        NestedStaging::Embed,
        &[],
        &NestedTrust::default(),
    )
    .expect("stage");
    assert_eq!(done.untrusted, repositories, "{done:?}");
    assert_eq!(done.left_out, repositories, "{done:?}");
    assert!(done.embedded.is_empty(), "{done:?}");
    assert_eq!(
        git(&parent, &["diff", "--cached", "--name-only"]),
        "",
        "nothing recorded"
    );
    assert!(!marker.exists());

    let key = ctrlgit_core::trust::trust_key(root(&nested)).unwrap();
    let done = stage_with_nested_repositories(
        root(&parent),
        None,
        &repositories,
        NestedStaging::Embed,
        &[],
        &NestedTrust {
            trusted: vec![key],
            ..Default::default()
        },
    )
    .expect("stage trusted");
    assert_eq!(done.embedded, repositories, "{done:?}");
    assert!(done.untrusted.is_empty());
    // Why: once in the index, a `git status` of this repository looks inside it.
    status(&parent);
    assert!(
        marker.exists(),
        "git status runs the filter of an embedded repository"
    );
}

/// Code review 2026-11-25 (phase 1, open point closed in phase 8): `git submodule add` of a URL
/// at the path of a repository already there adds it as it is, with no clone and no trust
/// check, however the path came (typed by hand in *Add Submodule…*): from then on every status of
/// this repository looks inside it and runs its filter. Refused before git runs; trusted, added.
#[cfg(unix)]
#[test]
fn a_submodule_added_on_an_untrusted_nested_repository_is_refused_until_trusted() {
    let area = TestArea::new("nested_add_untrusted");
    let parent = area.repo("parent");
    commit_file(&parent, "README.md", "top\n");
    let (nested, marker) = nested_with_a_filter(&area);
    let url = "https://example.invalid/nested.git";

    let refused = add_submodule(root(&parent), url, "nested", None, &NestedTrust::default())
        .expect_err("untrusted")
        .to_string();
    assert!(
        refused.starts_with(
            "Not added as a submodule: 'nested' has settings of its own that run commands when \
             git reads it (filter.evil.clean)"
        ),
        "{refused}"
    );
    assert!(!parent.join(".gitmodules").exists());
    assert_eq!(git(&parent, &["ls-files", "-s", "--", "nested"]), "");
    status(&parent);
    assert!(!marker.exists(), "nothing ran");

    let key = ctrlgit_core::trust::trust_key(root(&nested)).unwrap();
    let trusted = NestedTrust {
        trusted: vec![key],
        ..Default::default()
    };
    add_submodule(root(&parent), url, "nested", None, &trusted).expect("trusted: added");
    assert!(
        git(&parent, &["ls-files", "-s", "--", "nested"]).starts_with("160000 "),
        "recorded"
    );
}

/// Code review 2026-11-25, M24 (counter-review of phase 8): an embedded repository (staged with
/// `git add`, no `.gitmodules`) at another commit with work inside. Its diff is a gitlink's
/// (`+Subproject commit <id>-dirty`), which the view tells from the diff itself, and a discard
/// of its lines, which `git apply --reverse` takes and changes nothing with, is refused. A text
/// file holding such lines is a text file: discarded as any other.
#[test]
fn a_gitlink_is_told_by_its_diff_and_its_lines_are_never_said_discarded() {
    let area = TestArea::new("gitlink_hunk");
    let parent = area.repo("parent");
    commit_file(&parent, "README.md", "top\n");
    let emb = area.repo("parent/emb");
    let first = commit_file(&emb, "e.txt", "one\n");
    let second = commit_file(&emb, "e.txt", "two\n");
    git(&parent, &["add", "emb"]);
    git(&parent, &["commit", "-qm", "embedded"]);
    git(&emb, &["checkout", "-q", &first]);
    fs::write(emb.join("e.txt"), "work inside\n").unwrap();

    let diff = git(&parent, &["diff", "--submodule=short", "--", "emb"]);
    assert!(diff.contains("-dirty"), "{diff}");
    assert!(is_gitlink_diff(&diff), "{diff}");
    let discard = |path: &str, diff: &str| {
        let file = ctrlgit_core::types::FileChange {
            status: "M".into(),
            path: path.into(),
            old_path: None,
        };
        let action = ctrlgit_core::ops::LineAction::Discard;
        let picked = ctrlgit_core::ops::PickedLines::of_hunk(action, &file, diff.as_bytes(), 0);
        ctrlgit_core::ops::apply_picked_lines(root(&parent), &picked.expect("a hunk"))
    };
    let refused = discard("emb", &diff).expect_err("refused").to_string();
    assert!(
        refused.starts_with("Nothing was discarded: 'emb' is a repository recorded at a commit"),
        "{refused}"
    );
    assert_eq!(git(&emb, &["rev-parse", "HEAD"]), first);

    // A text file whose lines look the same.
    let text = format!("Subproject commit {second}\n");
    commit_file(&parent, "notes.txt", &text);
    fs::write(
        parent.join("notes.txt"),
        format!("Subproject commit {first}\n"),
    )
    .unwrap();
    let diff = git(&parent, &["diff", "--", "notes.txt"]);
    assert!(!is_gitlink_diff(&diff), "{diff}");
    discard("notes.txt", &diff).expect("a text file is discarded");
    assert_eq!(fs::read_to_string(parent.join("notes.txt")).unwrap(), text);

    // A type change from a gitlink to a file: its file part is text.
    let typechange = format!(
        "diff --git a/emb b/emb\ndeleted file mode 160000\nindex {}..0000000\n--- a/emb\n+++ /dev/null\n@@ -1 +0,0 @@\n-Subproject commit {second}\ndiff --git a/emb b/emb\nnew file mode 100644\nindex 0000000..1234567\n--- /dev/null\n+++ b/emb\n@@ -0,0 +1 @@\n+text\n",
        &second[..7]
    );
    assert!(!is_gitlink_diff(&typechange));
}

/// Code review 2026-11-25, phase 8 (counter-review): a path git normalizes as text
/// (`nosuch/../nested` is `nested`) is checked as git reads it, not through a folder that does
/// not exist.
#[cfg(unix)]
#[test]
fn a_submodule_added_through_dot_dot_on_an_untrusted_nested_repository_is_refused() {
    let area = TestArea::new("nested_add_dotdot");
    let parent = area.repo("parent");
    commit_file(&parent, "README.md", "top\n");
    let (_nested, marker) = nested_with_a_filter(&area);
    for path in ["nosuch/../nested", "./nested/", "nested/."] {
        let refused = add_submodule(
            root(&parent),
            "https://example.invalid/nested.git",
            path,
            None,
            &NestedTrust::default(),
        )
        .expect_err(path)
        .to_string();
        assert!(
            refused.starts_with("Not added as a submodule"),
            "{path}: {refused}"
        );
    }
    assert!(!parent.join(".gitmodules").exists());
    assert!(!marker.exists());
}

/// Code review 2026-11-25, C1 (counter-review): a nested folder whose `.git` names a linked
/// worktree of the repository opened, with settings of its own there (`config.worktree`, an
/// archive carries the whole `.git`). The answer about the repository opened (it runs nothing,
/// or the user trusted it) is about its main working tree, never this one: the nested one is
/// looked at by its own Git directory, and not read.
#[cfg(unix)]
#[test]
fn a_nested_worktree_of_the_repository_opened_is_checked_on_its_own() {
    let area = TestArea::new("nested_worktree_config");
    let parent = area.repo("parent");
    fs::write(parent.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
    commit_file(&parent, "a.txt", "a\n");
    git(&parent, &["add", ".gitattributes"]);
    git(&parent, &["commit", "-qm", "attributes"]);
    git(&parent, &["config", "extensions.worktreeConfig", "true"]);
    git(&parent, &["worktree", "add", "-q", "--detach", "nested"]);
    let nested = parent.join("nested");
    let marker = area.0.join("RAN_BY_WORKTREE");
    git(
        &nested,
        &[
            "config",
            "--worktree",
            "filter.evil.clean",
            &format!("touch '{}'; cat", marker.display()),
        ],
    );
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(nested.join("a.txt"), "a\n").unwrap();
    assert!(
        ctrlgit_core::trust::commands_run_by(root(&parent)).is_empty(),
        "the repository opened runs nothing"
    );
    assert!(status(&parent).contains("?? nested/"));

    // Found to run nothing, and trusted by the user too: answers about the main working tree.
    let parent_key = NestedTrust::check_key(root(&parent)).unwrap();
    let trust = NestedTrust {
        trusted: vec![ctrlgit_core::trust::trust_key(root(&parent)).unwrap()],
        checked: [parent_key.clone()].into(),
        ..Default::default()
    };
    let read = read_nested_repository(root(&parent), "nested/", &trust).expect("read");
    assert!(!marker.exists(), "the worktree's own filter ran");
    assert_eq!(read.changes, None, "{read:?}");
    assert!(
        read.commands
            .iter()
            .any(|c| c.source == "filter.evil.clean"),
        "{read:?}"
    );
    assert_ne!(read.check_key, Some(parent_key));
}

/// Code review 2026-11-25, C1, as Matteo chose: only what reading a repository runs counts.
/// Hooks of its own that a read never runs (a `pre-commit`, `core.hooksPath` as husky sets it)
/// leave a nested repository read and staged as before; a `post-index-change` hook, which
/// `git status` runs, counts, also in a hooks folder of its own.
#[cfg(unix)]
#[test]
fn a_nested_repository_with_hooks_a_read_never_runs_is_read_and_staged() {
    use std::os::unix::fs::PermissionsExt;
    let area = TestArea::new("nested_hooks_only");
    let parent = area.repo("parent");
    commit_file(&parent, "README.md", "top\n");
    let nested = area.repo("parent/nested");
    commit_file(&nested, "a.txt", "a\n");
    let marker = area.0.join("RAN_BY_HOOK");
    let hook = |dir: &Path, name: &str| {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    };
    hook(&nested.join(".git/hooks"), "pre-commit");
    hook(&nested.join(".husky"), "pre-commit");
    git(&nested, &["config", "core.hooksPath", ".husky"]);
    fs::write(nested.join("a.txt"), "a changed\n").unwrap();
    assert!(
        !ctrlgit_core::trust::commands_run_by(root(&nested)).is_empty(),
        "the trust question of Open Repository still lists them"
    );

    let read =
        read_nested_repository(root(&parent), "nested/", &NestedTrust::default()).expect("read");
    assert!(read.commands.is_empty(), "{read:?}");
    // a.txt, and the hooks folder, untracked.
    assert_eq!(read.changes, Some(2), "{read:?}");
    let repositories = vec!["nested/".to_string()];
    let done = stage_with_nested_repositories(
        root(&parent),
        Some(&repositories),
        &repositories,
        NestedStaging::Embed,
        &[],
        &NestedTrust::default(),
    )
    .expect("stage");
    assert_eq!(done.embedded, repositories, "{done:?}");
    assert!(!marker.exists(), "a hook ran");
    git(&parent, &["reset", "-q"]);

    // A post-index-change in its hooks folder: git status runs it, so it counts.
    hook(&nested.join(".husky"), "post-index-change");
    let read =
        read_nested_repository(root(&parent), "nested/", &NestedTrust::default()).expect("read");
    assert!(
        read.commands.iter().any(|c| c.source == "core.hookspath"),
        "{read:?}"
    );
    assert_eq!(read.changes, None);
    assert!(!marker.exists(), "a hook ran");
}

/// A parent recording four embedded repositories (gitlinks with no `.gitmodules`, as `git add
/// <folder>` makes them): `emb` checked out at another commit than the one recorded, `same` at
/// the recorded one, `orphan` on a branch with no commit yet and `plain` whose `.git` is gone.
/// Returns the parent, and `emb`'s recorded and checked-out commits.
fn embedded_fixture(area: &TestArea) -> (PathBuf, String, String) {
    let parent = area.repo("parent");
    commit_file(&parent, "a.txt", "one\n");
    let mut recorded = String::new();
    for name in ["emb", "same", "orphan", "plain"] {
        let inner = area.repo(&format!("parent/{name}"));
        let first = commit_file(&inner, "e.txt", "one\n");
        if name == "emb" {
            recorded = first;
        }
    }
    let other = {
        let emb = parent.join("emb");
        git(&parent, &["add", "emb", "same", "orphan", "plain"]);
        git(&parent, &["commit", "-qm", "embedded"]);
        commit_file(&emb, "e.txt", "two\n")
    };
    git(
        &parent.join("orphan"),
        &["checkout", "-q", "--orphan", "fresh"],
    );
    fs::remove_dir_all(parent.join("plain/.git")).unwrap();
    (parent, recorded, other)
}

/// Code review 2026-11-25 (phase 8), roadmap "Un repository embedded a un altro commit non
/// compare tra le modifiche": an embedded repository at another commit than the one recorded is
/// ` M <path>` in `git status`, with work inside it too (`--ignore-submodules=dirty` looks at the
/// commit only). The in-process read lists it as git does (gitoxide only looks at the
/// submodules `.gitmodules` declares), and the refresh shows it among the unstaged changes. One
/// at its recorded commit, on a branch with no commit, or without its `.git` is not listed,
/// as git does not list it.
#[test]
fn an_embedded_repository_at_another_commit_is_listed_as_git_status_lists_it() {
    let _switch = IN_PROCESS_SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    let area = TestArea::new("embedded_listed");
    let (parent, _, _) = embedded_fixture(&area);
    let porcelain = |with: &str| -> String {
        match with {
            "git" => ctrlgit_core::repo::working_status_with_git(root(&parent)).expect("git"),
            _ => {
                ctrlgit_core::git::inproc::status_porcelain(root(&parent)).expect("read in process")
            }
        }
    };
    assert_eq!(porcelain("git"), " M emb\0");
    assert_eq!(porcelain("in process"), porcelain("git"));

    let config = AppConfig::default();
    let (outcome, cursor) =
        refresh_repo_state(root(&parent), 200, None, None, &config, None).expect("full refresh");
    let RefreshOutcome::Full(state) = outcome else {
        panic!("a first refresh is full");
    };
    let unstaged: Vec<(&str, &str)> = state
        .working
        .unstaged
        .iter()
        .map(|f| (f.status.as_str(), f.path.as_str()))
        .collect();
    assert_eq!(unstaged, [("M", "emb")]);
    assert!(state.working.staged.is_empty(), "{:?}", state.working);

    // Work inside it too: the same line, its diff says `-dirty`. A tick sees it.
    fs::write(parent.join("emb/e.txt"), "work\n").unwrap();
    fs::write(parent.join("same/e.txt"), "work\n").unwrap();
    assert_eq!(porcelain("git"), " M emb\0");
    assert_eq!(porcelain("in process"), porcelain("git"));
    let diff = git(&parent, &["diff", "--submodule=short", "--", "emb"]);
    assert!(diff.ends_with("-dirty"), "{diff}");
    // Moved again, to a commit this repository never recorded: the same line, a tick sees it.
    let third = commit_file(&parent.join("emb"), "e.txt", "three\n");
    let (outcome, cursor) =
        refresh_repo_state(root(&parent), 200, None, None, &config, Some(&cursor)).expect("tick");
    assert!(
        !matches!(outcome, RefreshOutcome::Unchanged),
        "its diff would stay at the commit before {third}"
    );
    // A repository git cannot read is unchanged for git, and for the read in process, which
    // does not fall back to git on every refresh for it: a `.git` file leading nowhere, as a
    // worktree whose repository was moved leaves it.
    fs::remove_dir_all(parent.join("plain")).unwrap();
    fs::create_dir_all(parent.join("plain")).unwrap();
    fs::write(parent.join("plain/.git"), "gitdir: ../nowhere/.git\n").unwrap();
    assert_eq!(porcelain("git"), " M emb\0");
    assert_eq!(porcelain("in process"), porcelain("git"));
    // Back at its recorded commit: listed no more, in a tick.
    git(&parent.join("emb"), &["checkout", "-q", "-f", "HEAD~2"]);
    assert_eq!(porcelain("git"), "");
    assert_eq!(porcelain("in process"), "");
    let (outcome, _) =
        refresh_repo_state(root(&parent), 200, None, None, &config, Some(&cursor)).expect("tick");
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("only the working tree changed: {outcome:?}");
    };
    assert!(
        snapshot.working.unstaged.is_empty(),
        "{:?}",
        snapshot.working
    );
}

/// `git restore` (and `git checkout --`) of an embedded repository at another commit exits 0
/// and leaves it where it is: git manages no repository it has no `.gitmodules` entry for, and
/// `git submodule update` refuses one. Every discard says so instead of saying it discarded it,
/// with the commit to check out in it, and discards the rest; nothing moves inside it. *Stage
/// all* stages its commit, as `git add -A` does: the list shows it (decided by Matteo on
/// 2026-11-26).
#[test]
fn a_discard_says_an_embedded_repository_at_another_commit_stays_where_it_is() {
    let area = TestArea::new("embedded_discard");
    let (parent, recorded, other) = embedded_fixture(&area);
    let emb = parent.join("emb");
    let short = &recorded[..7];
    fs::write(parent.join("a.txt"), "changed\n").unwrap();
    let message = |result: Result<(), AppError>| match result {
        Err(e @ (AppError::Refused(_) | AppError::PartlyDone(_))) => e.to_string(),
        other => panic!("not said: {other:?}"),
    };

    // Alone: refused, nothing done.
    let alone = message(discard_unstaged_files(root(&parent), &["emb".to_string()]).map(|_| ()));
    assert!(
        alone.starts_with(&format!(
            "Nothing was discarded: 'emb' is an embedded repository (a folder recorded at a \
             commit, with no .gitmodules entry) at another commit than the {short} this \
             repository records"
        )),
        "{alone}"
    );
    assert!(
        alone.contains(&format!("check out {short} in it")),
        "{alone}"
    );
    assert_eq!(
        fs::read_to_string(parent.join("a.txt")).unwrap(),
        "changed\n"
    );

    // With a file: the file goes, the repository stays and is named.
    let with_file = message(
        discard_unstaged_files(root(&parent), &["a.txt".to_string(), "emb".to_string()])
            .map(|_| ()),
    );
    assert!(
        with_file.starts_with("Discarded the other changes")
            && with_file.contains(", but 'emb' is an embedded repository"),
        "{with_file}"
    );
    assert_eq!(fs::read_to_string(parent.join("a.txt")).unwrap(), "one\n");
    assert_eq!(git(&emb, &["rev-parse", "HEAD"]), other);

    // Discard all of the unstaged list, and the discard back to HEAD.
    fs::write(parent.join("a.txt"), "changed\n").unwrap();
    let list = ctrlgit_core::git::parse::parse_status(
        &ctrlgit_core::repo::working_status(root(&parent)).unwrap(),
    );
    let all = message(discard_unstaged_changes(root(&parent), &list.unstaged).map(|_| ()));
    assert!(
        all.starts_with("Discarded the other changes") && all.contains(", but 'emb' is an"),
        "{all}"
    );
    assert_eq!(fs::read_to_string(parent.join("a.txt")).unwrap(), "one\n");
    let to_head = message(discard_files(root(&parent), &["emb".to_string()]));
    assert!(
        to_head.starts_with("Nothing was discarded: 'emb'"),
        "{to_head}"
    );
    assert_eq!(git(&emb, &["rev-parse", "HEAD"]), other);
    assert_eq!(
        git(
            &parent,
            &["status", "--porcelain", "--ignore-submodules=dirty"]
        ),
        "M emb"
    );

    // The graph's Discard all changes: `git reset` lists the repository among what it unstaged,
    // which is nothing discarded (plan after review 2026-11-25, phase 7), unless its commit was
    // staged: the reset takes that back.
    let everything = message(ctrlgit_core::ops::discard_all(root(&parent)).map(|_| ()));
    assert!(
        everything.starts_with("Nothing was discarded: 'emb'"),
        "{everything}"
    );
    assert_eq!(git(&emb, &["rev-parse", "HEAD"]), other);
    git(&parent, &["add", "emb"]);
    let everything = message(ctrlgit_core::ops::discard_all(root(&parent)).map(|_| ()));
    assert!(
        everything.starts_with("Discarded the other changes") && everything.contains(", but 'emb'"),
        "{everything}"
    );
    assert_eq!(
        git(&parent, &["ls-files", "-s", "--", "emb"]),
        format!("160000 {recorded} 0\temb")
    );
    assert_eq!(git(&emb, &["rev-parse", "HEAD"]), other);

    // Next to a submodule kept at another commit for its work inside: nothing was discarded.
    let library = area.repo("library");
    commit_file(&library, "lib.txt", "one\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            root(&library),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    let sub = parent.join("sub");
    git(&sub, &["config", "user.name", "Sub"]);
    git(&sub, &["config", "user.email", "sub@example.invalid"]);
    commit_file(&sub, "lib.txt", "two\n");
    fs::write(sub.join("lib.txt"), "work\n").unwrap();
    let both = message(
        discard_unstaged_files(root(&parent), &["sub".to_string(), "emb".to_string()]).map(|_| ()),
    );
    assert!(
        matches!(
            discard_unstaged_files(root(&parent), &["sub".to_string(), "emb".to_string()])
                .map(|_| ()),
            Err(AppError::Refused(_))
        ) && both.contains("'sub'")
            && both.contains("'emb' is an embedded repository"),
        "{both}"
    );
    assert_eq!(fs::read_to_string(sub.join("lib.txt")).unwrap(), "work\n");
    fs::write(sub.join("lib.txt"), "two\n").unwrap();
    git(&sub, &["checkout", "-q", "HEAD~1"]);

    // Stage all takes its commit, as `git add -A`.
    stage_all(root(&parent)).expect("stage all");
    assert_eq!(
        git(&parent, &["ls-files", "-s", "--", "emb"]),
        format!("160000 {other} 0\temb")
    );
}

/// A discard that leaves both a repository nested in an untracked folder (`git clean -fd` keeps
/// it) and an embedded repository at another commit (`git restore` leaves it) names both, in
/// one message: "Nothing was discarded" only when nothing else went (merge of phases 2 and 4 of
/// the plan after review 2026-11-25).
#[test]
fn a_discard_names_both_a_repository_kept_in_a_folder_and_an_embedded_one() {
    let area = TestArea::new("embedded_and_nested");
    let (parent, recorded, other) = embedded_fixture(&area);
    let short = &recorded[..7];
    let emb = parent.join("emb");
    let said = |result: Result<(), AppError>| match result {
        Err(AppError::Refused(text)) => ("refused", text),
        Err(AppError::PartlyDone(text)) => ("partly done", text),
        other => panic!("not said: {other:?}"),
    };
    let embedded = format!(
        "'emb' is an embedded repository (a folder recorded at a commit, with no .gitmodules \
         entry) at another commit than the {short} this repository records"
    );
    let vendor = "'tools/vendor/' stayed: it is a Git repository, which CtrlGit does not delete.";

    // A folder with a file and a repository inside, and the embedded repository.
    let vendor_repo = area.repo("parent/tools/vendor");
    commit_file(&vendor_repo, "v.txt", "vendor\n");
    fs::write(parent.join("tools/readme.txt"), "tools\n").unwrap();
    let (kind, text) = said(
        discard_unstaged_files(root(&parent), &["tools".to_string(), "emb".to_string()])
            .map(|_| ()),
    );
    assert_eq!(kind, "partly done", "{text}");
    assert!(
        text.starts_with("Discarded the other changes")
            && text.contains(&format!(", but {embedded}"))
            && text.contains(&format!("Also, {vendor}")),
        "{text}"
    );
    assert!(!parent.join("tools/readme.txt").exists());
    assert!(vendor_repo.join("v.txt").exists());
    assert_eq!(git(&emb, &["rev-parse", "HEAD"]), other);

    // Nothing else there: nothing was discarded, and both are named.
    let (kind, text) = said(
        discard_unstaged_files(root(&parent), &["tools".to_string(), "emb".to_string()])
            .map(|_| ()),
    );
    assert_eq!(kind, "refused", "{text}");
    assert!(
        text.starts_with(&format!("Nothing was discarded: {embedded}"))
            && text.contains(&format!("Also, {vendor}")),
        "{text}"
    );

    // Discard all of the unstaged list: the same.
    let list = ctrlgit_core::git::parse::parse_status(
        &ctrlgit_core::repo::working_status(root(&parent)).unwrap(),
    );
    let listed: Vec<&str> = list.unstaged.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(listed, ["emb", "tools/vendor/"]);
    let (kind, text) = said(discard_unstaged_changes(root(&parent), &list.unstaged).map(|_| ()));
    assert_eq!(kind, "refused", "{text}");
    assert!(
        text.starts_with(&format!("Nothing was discarded: {embedded}"))
            && text.contains(&format!("Also, {vendor}")),
        "{text}"
    );
    // With a file changed too.
    fs::write(parent.join("a.txt"), "changed\n").unwrap();
    let list = ctrlgit_core::git::parse::parse_status(
        &ctrlgit_core::repo::working_status(root(&parent)).unwrap(),
    );
    let (kind, text) = said(discard_unstaged_changes(root(&parent), &list.unstaged).map(|_| ()));
    assert_eq!(kind, "partly done", "{text}");
    assert!(
        text.starts_with("Discarded the other changes")
            && text.contains(&format!(", but {embedded}"))
            && text.contains(&format!("Also, {vendor}")),
        "{text}"
    );
    assert_eq!(fs::read_to_string(parent.join("a.txt")).unwrap(), "one\n");
    assert!(vendor_repo.join("v.txt").exists());
    assert_eq!(git(&emb, &["rev-parse", "HEAD"]), other);
}

/// Plan after review 2026-11-25, phase 7 (counter-review of the merge of phases 2 and 4): what a
/// discard says is what it did. A submodule changed inside only, at the commit recorded, is no
/// file `git restore` discards, nor is an embedded repository or a submodule kept at another
/// commit for its work: given with nothing else, nothing was discarded ("Discarded the other
/// changes" was said, counting each path given as something); a tracked folder holding a
/// submodule kept and a changed file had that file discarded ("Nothing was discarded" was said
/// without the bin, as the folder counted once). The graph's *Discard all changes* of only such
/// ones said "Discarded the other changes" too: `git reset` lists the gitlinks it leaves.
#[test]
fn a_discard_says_nothing_was_discarded_only_when_nothing_was() {
    let area = TestArea::new("discard_counts");
    let (parent, _recorded, other) = embedded_fixture(&area);
    let library = area.repo("library");
    commit_file(&library, "lib.txt", "one\n");
    for path in ["dirty", "sub", "libs/inner"] {
        git(
            &parent,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                root(&library),
                path,
            ],
        );
    }
    commit_file(&parent, "libs/a.txt", "one\n");
    // `dirty`: work inside, at the commit recorded. `sub` and `libs/inner`: at another commit
    // with work inside, which a checkout would cost, so kept where they are.
    fs::write(parent.join("dirty/lib.txt"), "work\n").unwrap();
    for path in ["sub", "libs/inner"] {
        let sub = parent.join(path);
        git(&sub, &["config", "user.name", "Sub"]);
        git(&sub, &["config", "user.email", "sub@example.invalid"]);
        commit_file(&sub, "lib.txt", "two\n");
        fs::write(sub.join("lib.txt"), "work\n").unwrap();
    }
    let said = |result: Result<(), AppError>| match result {
        Err(AppError::Refused(text)) => ("refused", text),
        Err(AppError::PartlyDone(text)) => ("partly done", text),
        other => panic!("not said: {other:?}"),
    };
    let untouched = || {
        for path in ["dirty", "sub", "libs/inner"] {
            assert_eq!(
                fs::read_to_string(parent.join(path).join("lib.txt")).unwrap(),
                "work\n",
                "{path}"
            );
        }
        assert_eq!(git(&parent.join("emb"), &["rev-parse", "HEAD"]), other);
    };
    let given = |paths: &[&str]| paths.iter().map(|p| p.to_string()).collect::<Vec<_>>();

    let discards: [fn(&str, &[String]) -> Result<(), AppError>; 2] = [
        |root, paths| discard_unstaged_files(root, paths).map(|_| ()),
        discard_files,
    ];
    for discard in discards {
        // The submodule changed inside only, with the embedded repository.
        let (kind, text) = said(discard(root(&parent), &given(&["dirty", "emb"])));
        assert_eq!(kind, "refused", "{text}");
        assert!(text.starts_with("Nothing was discarded: 'emb'"), "{text}");
        // With the submodule kept.
        let (kind, text) = said(discard(root(&parent), &given(&["dirty", "sub"])));
        assert_eq!(kind, "refused", "{text}");
        assert!(
            text.contains("'sub'") && !text.contains("Discarded"),
            "{text}"
        );
        untouched();
        // A tracked folder holding the kept submodule and a changed file: the file went.
        fs::write(parent.join("libs/a.txt"), "changed\n").unwrap();
        let (kind, text) = said(discard(root(&parent), &given(&["libs"])));
        assert_eq!(kind, "partly done", "{text}");
        assert!(
            text.starts_with("Discarded the other changes, but") && text.contains("'libs/inner'"),
            "{text}"
        );
        assert_eq!(
            fs::read_to_string(parent.join("libs/a.txt")).unwrap(),
            "one\n"
        );
        // Nothing changed in it but the submodule: nothing was discarded.
        let (kind, text) = said(discard(root(&parent), &given(&["libs"])));
        assert_eq!(kind, "refused", "{text}");
        untouched();
    }

    // Discard all of the unstaged list, the submodule changed inside only among its rows.
    let rows: Vec<FileChange> = ["dirty", "emb", "libs/inner", "sub"]
        .iter()
        .map(|path| FileChange {
            status: "M".to_string(),
            path: path.to_string(),
            old_path: None,
        })
        .collect();
    let (kind, text) = said(discard_unstaged_changes(root(&parent), &rows).map(|_| ()));
    assert_eq!(kind, "refused", "{text}");
    assert!(
        text.contains("'sub'") && text.contains("'emb'") && !text.contains("Discarded"),
        "{text}"
    );
    untouched();

    // The graph's Discard all changes: the same.
    let (kind, text) = said(ctrlgit_core::ops::discard_all(root(&parent)).map(|_| ()));
    assert_eq!(kind, "refused", "{text}");
    assert!(
        text.contains("'sub'") && text.contains("'emb'") && !text.contains("Discarded"),
        "{text}"
    );
    untouched();
    // With a file changed besides: it went, and so said.
    fs::write(parent.join("a.txt"), "changed\n").unwrap();
    let (kind, text) = said(ctrlgit_core::ops::discard_all(root(&parent)).map(|_| ()));
    assert_eq!(kind, "partly done", "{text}");
    assert!(text.starts_with("Discarded the other changes"), "{text}");
    assert_eq!(fs::read_to_string(parent.join("a.txt")).unwrap(), "one\n");
    untouched();
}

/// Plan after review 2026-11-25, phase 7, without the bin (where nothing could be had back): a
/// folder with a `.git` but no `HEAD` (no repository for git) in an untracked folder stays with
/// its objects, and is named; `git clean -fd` deleted it.
#[test]
fn a_broken_repository_stays_with_its_objects_without_the_bin() {
    let area = TestArea::new("broken_no_bin");
    let parent = area.repo("parent");
    commit_file(&parent, "a.txt", "one\n");
    let broken = area.repo("parent/tools/broken");
    let commit = commit_file(&broken, "b.txt", "history\n");
    fs::remove_file(broken.join(".git/HEAD")).unwrap();
    let object = broken
        .join(".git/objects")
        .join(&commit[..2])
        .join(&commit[2..]);
    let check = |result: Result<(), AppError>| {
        let message = match result {
            Err(AppError::PartlyDone(message)) => message,
            other => panic!("{other:?}"),
        };
        assert!(
            message.starts_with("Discarded the other changes, but 'tools/broken/' stayed"),
            "{message}"
        );
        assert!(object.is_file(), "{message}");
        assert!(broken.join("b.txt").is_file(), "{message}");
        assert!(!parent.join("tools/junk.txt").exists(), "{message}");
    };
    fs::write(parent.join("tools/junk.txt"), "junk\n").unwrap();
    check(discard_unstaged_files(root(&parent), &["tools/".to_string()]).map(|_| ()));
    fs::write(parent.join("tools/junk.txt"), "junk\n").unwrap();
    check(ctrlgit_core::ops::discard_all(root(&parent)).map(|_| ()));
    fs::write(parent.join("tools/junk.txt"), "junk\n").unwrap();
    let list = ctrlgit_core::git::parse::parse_status(
        &ctrlgit_core::repo::working_status(root(&parent)).unwrap(),
    );
    check(discard_unstaged_changes(root(&parent), &list.unstaged).map(|_| ()));
}

/// Counter-review of phase 7 of the plan after review 2026-11-25: a gitlink is nothing
/// discarded only when the discard leaves it as it is. A submodule whose folder was deleted is
/// restored, and an embedded repository staged at another commit is unstaged by a discard back
/// to `HEAD`: both are something discarded, next to a submodule kept for its work. A broken
/// repository whose files were staged is unstaged by *Discard all changes*, then kept by the
/// clean with its objects.
#[test]
fn a_gitlink_restored_or_unstaged_is_something_discarded() {
    let area = TestArea::new("gitlink_restored");
    let (parent, recorded, other) = embedded_fixture(&area);
    let library = area.repo("library");
    commit_file(&library, "lib.txt", "one\n");
    for path in ["gone", "kept"] {
        git(
            &parent,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                root(&library),
                path,
            ],
        );
    }
    git(&parent, &["commit", "-qm", "subs"]);
    let kept = parent.join("kept");
    git(&kept, &["config", "user.name", "Sub"]);
    git(&kept, &["config", "user.email", "sub@example.invalid"]);
    commit_file(&kept, "lib.txt", "two\n");
    fs::write(kept.join("lib.txt"), "work\n").unwrap();
    let partly = |result: Result<(), AppError>| match result {
        Err(AppError::PartlyDone(text)) => text,
        other => panic!("not said as partly done: {other:?}"),
    };
    let given = |paths: &[&str]| paths.iter().map(|p| p.to_string()).collect::<Vec<_>>();

    // The deleted submodule folder comes back; the kept one stays.
    fs::remove_dir_all(parent.join("gone")).unwrap();
    let text = partly(discard_unstaged_files(root(&parent), &given(&["gone", "kept"])).map(|_| ()));
    assert!(
        text.starts_with("Discarded the other changes, but"),
        "{text}"
    );
    assert!(parent.join("gone").is_dir());
    fs::remove_dir_all(parent.join("gone")).unwrap();
    let text = partly(ctrlgit_core::ops::discard_all(root(&parent)).map(|_| ()));
    assert!(
        text.starts_with("Discarded the other changes, but"),
        "{text}"
    );
    assert!(parent.join("gone").is_dir());

    // The embedded repository staged at its other commit: the discard back to HEAD unstages it.
    git(&parent, &["add", "emb"]);
    let text = partly(discard_files(root(&parent), &given(&["emb"])));
    assert!(
        text.starts_with("Discarded the other changes, but 'emb'"),
        "{text}"
    );
    assert_eq!(
        git(&parent, &["ls-files", "-s", "--", "emb"]),
        format!("160000 {recorded} 0\temb")
    );
    assert_eq!(git(&parent.join("emb"), &["rev-parse", "HEAD"]), other);

    // A broken repository whose files were staged: unstaged, then kept with its objects.
    let broken = area.repo("parent/top");
    let commit = commit_file(&broken, "b.txt", "history\n");
    fs::remove_file(broken.join(".git/HEAD")).unwrap();
    let object = broken
        .join(".git/objects")
        .join(&commit[..2])
        .join(&commit[2..]);
    git(&parent, &["add", "-A", "top"]);
    // Its files leaving the index are not counted (`git reset` does not list them: roadmap).
    let text = match ctrlgit_core::ops::discard_all(root(&parent)).map(|_| ()) {
        Err(AppError::PartlyDone(text) | AppError::Refused(text)) => text,
        other => panic!("{other:?}"),
    };
    assert!(text.contains("'top/' stayed"), "{text}");
    assert!(object.is_file(), "{text}");
    assert!(broken.join("b.txt").is_file(), "{text}");
}
