//! Submodule management against real git: the state the sidebar shows (uncommitted work inside,
//! commits ahead and behind the recorded one, not checked out, recorded commit not fetched),
//! how a refresh notices it, and the actions of the submodule's menu and *Edit Submodule*
//! (discard, URL, branch, path, delete), plus removing a worktree with its branch.
//! The bin is left off here (`trash::set_discard_to_trash` is global): the discard reuses
//! `discard_all`'s, whose files going to the bin `tests/discard_to_trash.rs` checks.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::git::parse::{
    SubmoduleLook, detect_submodules, read_submodules, submodule_worktree_status,
};
use ctrlgit_core::ops::{
    SubmoduleWorkLost, delete_submodule, discard_all, discard_files, discard_submodule_changes,
    discard_unstaged_changes, discard_unstaged_files, move_submodule, remove_worktree_and_branch,
    set_submodule_branch, set_submodule_url, submodule_discard_preview, submodule_uncommitted,
    update_submodule_from_remote, update_submodules, worktree_add,
};
use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
use ctrlgit_core::types::{RepoState, Submodule, WorkingState};
use ctrlgit_core::{GitCommandLogEntry, get_git_command_log};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

/// Lets git clone and fetch local submodules (`protocol.file.allow`) for every git of this test
/// binary: a submodule's clone doesn't read the superproject's configuration, so only the
/// environment reaches it.
fn allow_local_submodules() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: every test calls this before it starts any process, and `call_once` holds the
    // others until the variables are set; nothing reads the environment meanwhile.
    ONCE.call_once(|| unsafe {
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    });
}

impl TestArea {
    fn new(name: &str) -> Self {
        allow_local_submodules();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_submodules_{name}_{}_{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create temporary area");
        Self(root)
    }

    fn repo(&self, name: &str) -> PathBuf {
        let repo = self.0.join(name);
        std::fs::create_dir_all(&repo).expect("create repository directory");
        git(&repo, &["init", "-q", "-b", "main"]);
        configure(&repo);
        repo
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn configure(repo: &Path) {
    git(repo, &["config", "user.name", "CtrlGit Test"]);
    git(repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "protocol.file.allow", "always"]);
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn commit_file(repo: &Path, path: &str, content: &str, message: &str) {
    std::fs::write(repo.join(path), content).expect("write file");
    git(repo, &["add", path]);
    git(repo, &["commit", "-qm", message]);
}

fn head(repo: &Path) -> String {
    git(repo, &["rev-parse", "HEAD"]).trim().to_string()
}

fn root(path: &Path) -> &str {
    path.to_str().expect("UTF-8 temp path")
}

/// A library with two commits on `main` and a parent recording its first one at `deps/lib`.
struct Fixture {
    area: TestArea,
    source: PathBuf,
    parent: PathBuf,
    first: String,
    second: String,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let area = TestArea::new(name);
        let source = area.repo("source");
        commit_file(&source, "lib.txt", "v1\n", "lib v1");
        let first = head(&source);
        commit_file(&source, "lib.txt", "v2\n", "lib v2");
        let second = head(&source);
        let parent = area.repo("parent");
        commit_file(&parent, "root.txt", "root\n", "root");
        git(
            &parent,
            &["submodule", "add", "-q", root(&source), "deps/lib"],
        );
        let sub = parent.join("deps/lib");
        configure(&sub);
        git(&sub, &["checkout", "-q", &first]);
        git(&parent, &["add", "deps/lib"]);
        git(&parent, &["commit", "-qm", "add submodule at v1"]);
        Self {
            area,
            source,
            parent,
            first,
            second,
        }
    }

    fn sub(&self) -> PathBuf {
        self.parent.join("deps/lib")
    }

    fn state(&self) -> Submodule {
        only(detect_submodules(root(&self.parent)))
    }
}

fn only(mut submodules: Vec<Submodule>) -> Submodule {
    assert_eq!(submodules.len(), 1, "{submodules:?}");
    submodules.remove(0)
}

fn refresh(repo: &Path, cursor: Option<&RefreshCursor>) -> (RefreshOutcome, RefreshCursor) {
    refresh_repo_state(root(repo), 200, None, None, &AppConfig::default(), cursor)
        .expect("refresh repository")
}

fn full_state(repo: &Path) -> (RepoState, RefreshCursor) {
    match refresh(repo, None) {
        (RefreshOutcome::Full(state), cursor) => (*state, cursor),
        (other, _) => panic!("a refresh without cursor must be full, got {other:?}"),
    }
}

fn commands_under(repo: &Path, after: u64) -> Vec<GitCommandLogEntry> {
    get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > after && Path::new(&entry.repo_path).starts_with(repo))
        .collect()
}

/// The highest id logged so far. Not the last entry: an id is taken before its entry goes into
/// the log, so under load a command of another test can land after one of this test with a
/// lower id, and this test's finished command would look new.
fn last_command_id() -> u64 {
    get_git_command_log()
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(0)
}

#[test]
fn a_submodule_at_its_recorded_commit_with_nothing_inside_is_clean() {
    let f = Fixture::new("clean");
    let s = f.state();
    assert!(s.initialized);
    assert_eq!(s.recorded.as_deref(), Some(f.first.as_str()));
    assert_eq!(s.head, s.recorded);
    assert_eq!((s.ahead, s.behind), (Some(0), Some(0)));
    assert_eq!((s.changes, s.untracked), (Some(0), Some(0)));
    assert!(!s.is_dirty() && !s.is_moved() && !s.recorded_missing);
}

#[test]
fn uncommitted_work_inside_a_submodule_is_counted_without_moving_it() {
    let f = Fixture::new("dirty");
    let sub = f.sub();
    std::fs::write(sub.join("lib.txt"), "edited\n").unwrap();
    // Staged and then edited again: one file, counted once.
    std::fs::write(sub.join("staged.txt"), "a\n").unwrap();
    git(&sub, &["add", "staged.txt"]);
    std::fs::write(sub.join("staged.txt"), "b\n").unwrap();
    std::fs::create_dir_all(sub.join("notes")).unwrap();
    std::fs::write(sub.join("notes/todo.txt"), "x\n").unwrap();
    std::fs::write(sub.join("scratch.txt"), "y\n").unwrap();

    let s = f.state();
    assert_eq!(s.changes, Some(2), "lib.txt and staged.txt: {s:?}");
    assert_eq!(s.untracked, Some(2), "as `git status -uall` lists them");
    assert_eq!((s.ahead, s.behind), (Some(0), Some(0)));
    assert!(s.is_dirty());
    assert!(!s.is_moved(), "its HEAD is still the recorded commit");
}

#[test]
fn commits_ahead_behind_and_both_are_counted_against_the_recorded_commit() {
    let f = Fixture::new("ahead_behind");
    let sub = f.sub();

    git(&sub, &["checkout", "-q", &f.second]);
    let s = f.state();
    assert_eq!((s.ahead, s.behind), (Some(1), Some(0)));
    assert!(s.is_moved() && !s.is_dirty());

    // Recorded at the second, checked out at the first: one behind.
    git(&f.parent, &["add", "deps/lib"]);
    git(&f.parent, &["commit", "-qm", "lib v2"]);
    git(&sub, &["checkout", "-q", &f.first]);
    let s = f.state();
    assert_eq!((s.ahead, s.behind), (Some(0), Some(1)));

    // A commit of its own on top of the first: one ahead and one behind.
    commit_file(&sub, "local.txt", "local\n", "local work");
    let s = f.state();
    assert_eq!((s.ahead, s.behind), (Some(1), Some(1)));
    assert_eq!(s.head.as_deref(), Some(head(&sub).as_str()));
}

#[test]
fn a_staged_pointer_is_what_the_submodule_goes_back_to() {
    let f = Fixture::new("staged_pointer");
    let sub = f.sub();
    git(&sub, &["checkout", "-q", &f.second]);
    git(&f.parent, &["add", "deps/lib"]);
    let s = f.state();
    assert_eq!(s.staged.as_deref(), Some(f.second.as_str()));
    assert_eq!(s.target(), Some(f.second.as_str()));
    assert_eq!(
        (s.ahead, s.behind),
        (Some(1), Some(0)),
        "against HEAD's commit"
    );
    assert!(!s.is_moved(), "checked out where the index says");

    std::fs::write(sub.join("lib.txt"), "edited\n").unwrap();
    discard_submodule_changes(
        root(&f.parent),
        "deps/lib",
        &submodule_discard_preview(root(&f.parent), "deps/lib").unwrap(),
        true,
    )
    .expect("discard");
    assert_eq!(head(&sub), f.second, "kept at the staged pointer");
    let status = git(&f.parent, &["diff", "--cached", "--name-only"]);
    assert_eq!(status.trim(), "deps/lib", "the parent's staging is kept");
}

#[test]
fn the_ignore_setting_of_a_submodule_is_followed_as_git_status_does() {
    let f = Fixture::new("ignore");
    let sub = f.sub();
    std::fs::write(sub.join("lib.txt"), "edited\n").unwrap();
    std::fs::write(sub.join("new.txt"), "new\n").unwrap();

    git(
        &f.parent,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.deps/lib.ignore",
            "untracked",
        ],
    );
    let s = f.state();
    assert_eq!(s.ignore.as_deref(), Some("untracked"));
    assert_eq!((s.changes, s.untracked), (Some(1), None));

    // The parent's own configuration wins over `.gitmodules`.
    git(&f.parent, &["config", "submodule.deps/lib.ignore", "dirty"]);
    let s = f.state();
    assert_eq!(s.ignore.as_deref(), Some("dirty"));
    assert_eq!((s.changes, s.untracked), (None, None));
    assert!(!s.is_dirty());

    git(&f.parent, &["config", "submodule.deps/lib.ignore", "none"]);
    let s = f.state();
    assert_eq!((s.changes, s.untracked), (Some(1), Some(1)));
}

#[test]
fn without_looking_inside_nothing_is_read_in_the_submodule() {
    let f = Fixture::new("no_look");
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let before = last_command_id();
    let s = only(read_submodules(
        root(&f.parent),
        &WorkingState::default(),
        false,
        None,
    ));
    assert_eq!((s.changes, s.untracked), (None, None));
    assert!(
        commands_under(&f.sub(), before).is_empty(),
        "no git ran inside the submodule"
    );
}

#[test]
fn the_status_of_a_submodule_read_in_process_is_what_git_prints() {
    let f = Fixture::new("inproc_status");
    let sub = f.sub();
    std::fs::write(sub.join("lib.txt"), "edited\n").unwrap();
    std::fs::write(sub.join("new.txt"), "new\n").unwrap();
    let in_process = submodule_worktree_status(root(&f.parent), "deps/lib", SubmoduleLook::All)
        .expect("status read");
    let by_git = git(
        &sub,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
        ],
    );
    let sorted = |text: &str| {
        let mut entries: Vec<String> = text
            .split('\0')
            .filter(|e| !e.is_empty())
            .map(str::to_string)
            .collect();
        entries.sort();
        entries
    };
    assert_eq!(sorted(&in_process), sorted(&by_git));
}

#[test]
fn a_refresh_notices_an_edit_inside_a_submodule_and_its_undo_without_git_processes() {
    let f = Fixture::new("refresh");
    let (state, cursor) = full_state(&f.parent);
    assert!(!state.submodules[0].is_dirty());
    // What the window coming back asks: read them on the next refresh.
    let due = |cursor: &RefreshCursor| {
        let mut cursor = cursor.clone();
        cursor.read_submodules_next_time();
        cursor
    };

    // Idle and due: the submodule's working tree is read in process, no git started anywhere.
    let before = last_command_id();
    let (outcome, cursor) = refresh(&f.parent, Some(&due(&cursor)));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");
    let commands = commands_under(&f.area.0, before);
    assert!(commands.is_empty(), "idle refresh ran {commands:?}");

    // Within the interval (5 s by default) a tick doesn't read it.
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let (outcome, cursor) = refresh(&f.parent, Some(&cursor));
    assert!(
        matches!(outcome, RefreshOutcome::Unchanged),
        "not read before its time: {outcome:?}"
    );

    let (outcome, cursor) = refresh(&f.parent, Some(&due(&cursor)));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("an edit inside a submodule is a working-tree change, got {outcome:?}");
    };
    let s = only(snapshot.submodules.expect("the submodules are read again"));
    assert_eq!(s.changes, Some(1));

    // Edited again: still one changed file, nothing new to show.
    std::fs::write(f.sub().join("lib.txt"), "edited twice\n").unwrap();
    let (outcome, cursor) = refresh(&f.parent, Some(&due(&cursor)));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");

    git(&f.sub(), &["checkout", "--", "lib.txt"]);
    let (outcome, _) = refresh(&f.parent, Some(&due(&cursor)));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("the edit undone is noticed, got {outcome:?}");
    };
    assert_eq!(only(snapshot.submodules.unwrap()).changes, Some(0));
}

#[test]
fn the_interval_of_the_submodules_status_is_followed() {
    let f = Fixture::new("interval");
    let config = AppConfig {
        submodules_status_interval_seconds: 5,
        ..AppConfig::default()
    };
    let tick = |cursor: Option<&RefreshCursor>| {
        refresh_repo_state(root(&f.parent), 200, None, None, &config, cursor).unwrap()
    };
    let (_, cursor) = tick(None);
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let (outcome, cursor) = tick(Some(&cursor));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");
    std::thread::sleep(std::time::Duration::from_millis(5100));
    let (outcome, _) = tick(Some(&cursor));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("read once the interval passed, got {outcome:?}");
    };
    assert_eq!(only(snapshot.submodules.unwrap()).changes, Some(1));
}

#[test]
fn with_the_setting_off_a_refresh_never_looks_inside() {
    let f = Fixture::new("setting_off");
    let config = AppConfig {
        submodules_show_status_badges: false,
        ..AppConfig::default()
    };
    let (outcome, cursor) =
        refresh_repo_state(root(&f.parent), 200, None, None, &config, None).unwrap();
    let RefreshOutcome::Full(state) = outcome else {
        panic!("full")
    };
    assert_eq!(state.submodules[0].changes, None);
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let before = last_command_id();
    let (outcome, _) =
        refresh_repo_state(root(&f.parent), 200, None, None, &config, Some(&cursor)).unwrap();
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");
    assert!(commands_under(&f.sub(), before).is_empty());
}

#[test]
fn a_submodule_not_checked_out_is_said_so_and_initialized_on_request() {
    let f = Fixture::new("uninitialized");
    let clone = f.area.0.join("clone");
    git(&f.area.0, &["clone", "-q", root(&f.parent), "clone"]);
    configure(&clone);
    let s = only(detect_submodules(root(&clone)));
    assert!(!s.initialized);
    assert_eq!(s.head, None);
    assert_eq!((s.changes, s.untracked), (None, None));
    assert!(!s.is_dirty() && !s.is_moved());

    update_submodules(root(&clone), Some(&["deps/lib".to_string()]), true).expect("init");
    let s = only(detect_submodules(root(&clone)));
    assert!(s.initialized);
    assert_eq!(s.head.as_deref(), Some(f.first.as_str()));
}

#[test]
fn a_recorded_commit_not_fetched_yet_is_reported_as_missing() {
    let f = Fixture::new("missing");
    let clone = f.area.0.join("clone");
    git(
        &f.area.0,
        &[
            "-c",
            "protocol.file.allow=always",
            "clone",
            "-q",
            "--recurse-submodules",
            root(&f.parent),
            "clone",
        ],
    );
    configure(&clone);
    // A commit made in the parent's submodule only, never pushed to the library.
    let sub = f.sub();
    commit_file(&sub, "only-here.txt", "x\n", "unpublished");
    git(&f.parent, &["add", "deps/lib"]);
    git(
        &f.parent,
        &["commit", "-qm", "record an unpublished commit"],
    );
    git(&clone, &["pull", "-q", "--no-recurse-submodules"]);

    let s = only(detect_submodules(root(&clone)));
    assert!(s.recorded_missing, "{s:?}");
    assert_eq!((s.ahead, s.behind), (None, None));
    assert!(s.is_moved());
}

#[test]
fn discard_puts_the_submodule_back_and_says_first_what_it_throws_away() {
    let f = Fixture::new("discard");
    let sub = f.sub();
    git(&sub, &["checkout", "-q", "--detach"]);
    commit_file(&sub, "orphan.txt", "o\n", "on no branch");
    std::fs::write(sub.join("lib.txt"), "edited\n").unwrap();
    std::fs::write(sub.join("keep.txt"), "untracked\n").unwrap();

    let preview = submodule_discard_preview(root(&f.parent), "deps/lib").expect("preview");
    assert_eq!(preview.refusal, None);
    assert_eq!(preview.changed, vec!["lib.txt".to_string()]);
    assert_eq!(preview.untracked, vec!["keep.txt".to_string()]);
    assert_eq!(preview.target.as_deref(), Some(f.first.as_str()));
    assert!(preview.moves_head());
    assert_eq!(preview.branch, None);
    assert_eq!(preview.unreachable_commits, 1, "the commit on no branch");

    discard_submodule_changes(
        root(&f.parent),
        "deps/lib",
        &submodule_discard_preview(root(&f.parent), "deps/lib").unwrap(),
        false,
    )
    .expect("discard");
    assert_eq!(head(&sub), f.first);
    assert_eq!(
        std::fs::read_to_string(sub.join("lib.txt")).unwrap(),
        "v1\n"
    );
    assert!(sub.join("keep.txt").exists(), "untracked kept unless asked");
    let s = f.state();
    assert!(!s.is_moved());
    assert_eq!((s.changes, s.untracked), (Some(0), Some(1)));
    let status = git(
        &f.parent,
        &["status", "--porcelain", "--ignore-submodules=untracked"],
    );
    assert!(
        status.trim().is_empty(),
        "only the untracked file is left: {status}"
    );

    discard_submodule_changes(
        root(&f.parent),
        "deps/lib",
        &submodule_discard_preview(root(&f.parent), "deps/lib").unwrap(),
        true,
    )
    .expect("discard untracked");
    assert!(!sub.join("keep.txt").exists());
    let status = git(&f.parent, &["status", "--porcelain"]);
    assert!(status.trim().is_empty(), "nothing left: {status}");
    let status = git(&f.parent, &["status", "--porcelain"]);
    assert!(status.trim().is_empty(), "nothing left: {status}");
}

#[test]
fn discard_on_a_branch_leaves_the_branch_where_it_is() {
    let f = Fixture::new("discard_branch");
    let sub = f.sub();
    git(&sub, &["checkout", "-q", "-B", "work"]);
    commit_file(&sub, "work.txt", "w\n", "work");
    let work = head(&sub);
    let preview = submodule_discard_preview(root(&f.parent), "deps/lib").unwrap();
    assert_eq!(preview.branch.as_deref(), Some("work"));
    assert_eq!(preview.unreachable_commits, 0, "the branch keeps them");
    discard_submodule_changes(
        root(&f.parent),
        "deps/lib",
        &submodule_discard_preview(root(&f.parent), "deps/lib").unwrap(),
        false,
    )
    .unwrap();
    assert_eq!(head(&sub), f.first);
    assert_eq!(git(&sub, &["rev-parse", "work"]).trim(), work);
}

#[test]
fn discard_is_refused_while_an_operation_runs_inside_the_submodule() {
    let f = Fixture::new("discard_operation");
    let sub = f.sub();
    git(&sub, &["checkout", "-q", "-b", "side"]);
    commit_file(&sub, "lib.txt", "side\n", "side");
    let side = head(&sub);
    git(&sub, &["checkout", "-q", "-B", "other", &f.first]);
    commit_file(&sub, "lib.txt", "other\n", "other");
    let output = common::git()
        .args(["cherry-pick", &side])
        .current_dir(&sub)
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "the cherry-pick stops on a conflict"
    );

    let preview = submodule_discard_preview(root(&f.parent), "deps/lib").unwrap();
    let refusal = preview.refusal.expect("refused");
    assert!(refusal.contains("cherry-pick"), "{refusal}");
    let err = discard_submodule_changes(
        root(&f.parent),
        "deps/lib",
        &submodule_discard_preview(root(&f.parent), "deps/lib").unwrap(),
        true,
    )
    .unwrap_err();
    assert!(err.to_string().contains("cherry-pick"), "{err}");
    assert!(sub.join(".git").exists());
    assert!(
        git(&sub, &["status", "--porcelain"]).contains("lib.txt"),
        "nothing was touched"
    );
}

/// `git status --porcelain` of the parent, without the untracked files.
fn tracked_status(f: &Fixture) -> String {
    git(
        &f.parent,
        &["status", "--porcelain", "--untracked-files=no"],
    )
}

/// The unstaged list as `discard_unstaged_changes` gets it.
fn unstaged_list(f: &Fixture) -> Vec<ctrlgit_core::types::FileChange> {
    let status = ctrlgit_core::repo::working_status(root(&f.parent)).expect("status");
    ctrlgit_core::git::parse::parse_status(&status).unstaged
}

/// Case 42 (docs/reviews/GIT_SEMANTICS_AUDIT.md): `git restore` and `git checkout -- <path>`
/// leave a submodule at another commit and exit 0; every Discard puts it back at the commit the
/// index records, as other git clients do.
#[test]
fn every_discard_puts_a_submodule_at_another_commit_back_at_the_recorded_one() {
    let f = Fixture::new("discard_moved");
    let sub = f.sub();
    let moved = |f: &Fixture| git(&f.sub(), &["checkout", "-q", &f.second]);

    // git alone does nothing.
    moved(&f);
    git(&f.parent, &["restore", "--worktree", "--", "deps/lib"]);
    git(&f.parent, &["checkout", "--", "."]);
    assert_eq!(head(&sub), f.second, "git leaves it");
    assert_eq!(tracked_status(&f), " M deps/lib\n");

    // Discard of the file in the unstaged list.
    discard_unstaged_files(root(&f.parent), &["deps/lib".to_string()]).expect("discard");
    assert_eq!(head(&sub), f.first);
    assert_eq!(tracked_status(&f), "");

    // Discard all of the unstaged list, with a file of the parent.
    moved(&f);
    std::fs::write(f.parent.join("root.txt"), "edited\n").unwrap();
    let list = unstaged_list(&f);
    assert_eq!(list.len(), 2, "{list:?}");
    discard_unstaged_changes(root(&f.parent), &list).expect("discard all of the list");
    assert_eq!(head(&sub), f.first);
    assert_eq!(tracked_status(&f), "");
    assert_eq!(
        std::fs::read_to_string(f.parent.join("root.txt")).unwrap(),
        "root\n"
    );

    // The graph's Discard all changes.
    moved(&f);
    std::fs::write(f.parent.join("root.txt"), "edited\n").unwrap();
    discard_all(root(&f.parent)).expect("discard all");
    assert_eq!(head(&sub), f.first);
    assert_eq!(tracked_status(&f), "");

    // What is staged stays staged: the unstaged discard goes back to the staged pointer...
    moved(&f);
    git(&f.parent, &["add", "deps/lib"]);
    git(&sub, &["checkout", "-q", &f.first]);
    assert_eq!(tracked_status(&f), "MM deps/lib\n");
    discard_unstaged_files(root(&f.parent), &["deps/lib".to_string()]).expect("discard");
    assert_eq!(head(&sub), f.second, "back at the staged commit");
    assert_eq!(tracked_status(&f), "M  deps/lib\n");
    // ... and the discard of staged and unstaged changes to the one HEAD records.
    discard_files(root(&f.parent), &["deps/lib".to_string()]).expect("discard staged too");
    assert_eq!(head(&sub), f.first);
    assert_eq!(tracked_status(&f), "");
}

/// With `submodule.recurse=true` (often advised), `git restore -- .` and `git checkout -- .`
/// force every submodule back to its recorded commit and throw away the uncommitted work inside
/// it, with nothing in the bin. Every discard of the parent keeps that work, as the confirmation
/// says.
#[test]
fn a_discard_keeps_the_work_inside_submodules_with_submodule_recurse_set() {
    let f = Fixture::new("discard_recurse");
    let sub = f.sub();
    git(&f.parent, &["config", "submodule.recurse", "true"]);
    let inside = |f: &Fixture| std::fs::read_to_string(f.sub().join("lib.txt")).unwrap();
    let edit = |f: &Fixture| {
        std::fs::write(f.sub().join("lib.txt"), "mine\n").unwrap();
        std::fs::write(f.parent.join("root.txt"), "edited\n").unwrap();
    };
    let root_txt = |f: &Fixture| std::fs::read_to_string(f.parent.join("root.txt")).unwrap();

    // git alone throws it away.
    edit(&f);
    git(&f.parent, &["restore", "--worktree", "--", "."]);
    assert_eq!(
        inside(&f),
        "v1\n",
        "git with submodule.recurse resets the submodule"
    );

    // Discard all of the unstaged list.
    edit(&f);
    let list = unstaged_list(&f);
    discard_unstaged_changes(root(&f.parent), &list).expect("discard all of the list");
    assert_eq!(root_txt(&f), "root\n");
    assert_eq!(inside(&f), "mine\n", "Discard All");

    // Discard of a file, unstaged and staged.
    edit(&f);
    discard_unstaged_files(root(&f.parent), &["root.txt".to_string()]).expect("discard");
    assert_eq!(root_txt(&f), "root\n");
    assert_eq!(inside(&f), "mine\n", "Discard of the unstaged file");
    edit(&f);
    git(&f.parent, &["add", "root.txt"]);
    discard_files(root(&f.parent), &["root.txt".to_string()]).expect("discard staged");
    assert_eq!(root_txt(&f), "root\n");
    assert_eq!(inside(&f), "mine\n", "Discard of the staged file");

    // The graph's Discard all changes.
    edit(&f);
    discard_all(root(&f.parent)).expect("discard all");
    assert_eq!(root_txt(&f), "root\n");
    assert_eq!(inside(&f), "mine\n", "Discard all changes");
    assert_eq!(head(&sub), f.first);
}

#[test]
fn a_discard_keeps_a_submodule_with_uncommitted_changes_where_it_is_and_says_why() {
    let f = Fixture::new("discard_moved_dirty");
    let sub = f.sub();
    git(&sub, &["checkout", "-q", &f.second]);
    std::fs::write(sub.join("lib.txt"), "mine\n").unwrap();
    std::fs::write(f.parent.join("root.txt"), "edited\n").unwrap();

    // With a file of the parent: the file goes, the submodule stays, the message says both.
    let err = discard_unstaged_files(
        root(&f.parent),
        &["root.txt".to_string(), "deps/lib".to_string()],
    )
    .unwrap_err();
    assert!(
        matches!(err, ctrlgit_core::AppError::PartlyDone(_)),
        "{err:?}"
    );
    assert_eq!(
        err.to_string(),
        "Discarded the other changes, but could not put submodule 'deps/lib' back at the commit \
         this repository records: it has uncommitted changes in 1 file. Discard Submodule \
         Changes in its sidebar menu shows what it holds and puts it back."
    );
    assert_eq!(
        std::fs::read_to_string(f.parent.join("root.txt")).unwrap(),
        "root\n"
    );
    assert_eq!(head(&sub), f.second, "the submodule stays");
    assert_eq!(
        std::fs::read_to_string(sub.join("lib.txt")).unwrap(),
        "mine\n"
    );

    // Alone: refused, nothing else to say done.
    let err = discard_unstaged_files(root(&f.parent), &["deps/lib".to_string()]).unwrap_err();
    assert!(matches!(err, ctrlgit_core::AppError::Refused(_)), "{err:?}");
    assert!(
        err.to_string()
            .starts_with("Could not put submodule 'deps/lib' back at the commit"),
        "{err}"
    );
    // Discard all changes too: nothing else to discard, so nothing is said discarded (plan
    // after review 2026-11-25, phase 7: `git reset` lists the gitlink, which counted).
    let err = discard_all(root(&f.parent)).unwrap_err();
    assert!(matches!(err, ctrlgit_core::AppError::Refused(_)), "{err:?}");
    assert!(
        err.to_string()
            .starts_with("Could not put submodule 'deps/lib' back at the commit"),
        "{err}"
    );
    // With a file changed besides, it says the file went.
    std::fs::write(f.parent.join("root.txt"), "edited\n").unwrap();
    let err = discard_all(root(&f.parent)).unwrap_err();
    assert!(
        err.to_string().starts_with(
            "Discarded the other changes, but could not put submodule 'deps/lib' back"
        ),
        "{err}"
    );
    assert_eq!(head(&sub), f.second);
    assert_eq!(
        std::fs::read_to_string(sub.join("lib.txt")).unwrap(),
        "mine\n"
    );

    // An untracked file of its own is no reason: git keeps it (and would refuse to overwrite
    // one).
    git(&sub, &["checkout", "--", "lib.txt"]);
    std::fs::write(sub.join("notes.txt"), "kept\n").unwrap();
    discard_unstaged_files(root(&f.parent), &["deps/lib".to_string()]).expect("discard");
    assert_eq!(head(&sub), f.first);
    assert_eq!(
        std::fs::read_to_string(sub.join("notes.txt")).unwrap(),
        "kept\n"
    );
}

#[test]
fn a_discard_keeps_a_submodule_with_a_commit_no_branch_has_and_says_why() {
    let f = Fixture::new("discard_moved_orphan");
    let sub = f.sub();
    git(&sub, &["checkout", "-q", "--detach"]);
    commit_file(&sub, "orphan.txt", "o\n", "on no branch");
    let orphan = head(&sub);

    let err = discard_unstaged_files(root(&f.parent), &["deps/lib".to_string()]).unwrap_err();
    assert_eq!(
        err.to_string(),
        "Could not put submodule 'deps/lib' back at the commit this repository records: it has \
         1 commit on no branch, which only its reflog would keep. Discard Submodule Changes in \
         its sidebar menu shows what it holds and puts it back."
    );
    assert_eq!(head(&sub), orphan, "nothing moved");

    // On a branch the commits stay reachable: the submodule goes back, the branch stays.
    git(&sub, &["checkout", "-q", "-B", "work"]);
    discard_unstaged_files(root(&f.parent), &["deps/lib".to_string()]).expect("discard");
    assert_eq!(head(&sub), f.first);
    assert_eq!(git(&sub, &["rev-parse", "work"]).trim(), orphan);
}

#[test]
fn a_discard_leaves_a_submodule_the_ignore_setting_hides_and_costs_nothing_without_one() {
    let f = Fixture::new("discard_moved_ignored");
    let sub = f.sub();
    // A file of the parent: no git command about the submodule (`--no-recurse-submodules`, which
    // every discard passes, is not one).
    std::fs::write(f.parent.join("root.txt"), "edited\n").unwrap();
    let before = last_command_id();
    discard_unstaged_files(root(&f.parent), &["root.txt".to_string()]).expect("discard");
    let commands = commands_under(&f.parent, before);
    assert!(
        commands.iter().all(|c| {
            let command = c.command.replace("--no-recurse-submodules", "");
            !command.contains("submodule") && !command.contains("deps/lib")
        }),
        "{:?}",
        commands.iter().map(|c| &c.command).collect::<Vec<_>>()
    );

    // `submodule.<name>.ignore=all`: git status does not list it, Discard all leaves it.
    git(&f.parent, &["config", "submodule.deps/lib.ignore", "all"]);
    git(&sub, &["checkout", "-q", &f.second]);
    discard_all(root(&f.parent)).expect("discard all");
    assert_eq!(head(&sub), f.second);
}

#[test]
fn a_new_url_and_branch_are_written_and_followed() {
    let f = Fixture::new("url_branch");
    // A copy of the library with a branch of its own.
    let mirror = f.area.0.join("mirror");
    git(&f.area.0, &["clone", "-q", root(&f.source), "mirror"]);
    configure(&mirror);
    git(&mirror, &["checkout", "-q", "-b", "stable"]);
    commit_file(&mirror, "stable.txt", "s\n", "stable");
    let stable = head(&mirror);

    set_submodule_url(root(&f.parent), "deps/lib", "deps/lib", root(&mirror)).expect("set url");
    let s = f.state();
    assert_eq!(s.url, root(&mirror));
    assert_eq!(
        git(&f.sub(), &["remote", "get-url", "origin"]).trim(),
        root(&mirror),
        "the submodule's remote follows"
    );
    assert_eq!(
        git(&f.parent, &["config", "--get", "submodule.deps/lib.url"]).trim(),
        root(&mirror),
        "the parent's own configuration follows"
    );
    assert_eq!(
        git(
            &f.parent,
            &[
                "config",
                "-f",
                ".gitmodules",
                "--get",
                "submodule.deps/lib.url"
            ]
        )
        .trim(),
        root(&mirror),
        ".gitmodules, to commit"
    );
    // The new URL works: a fetch in the submodule reaches the mirror's branch.
    git(&f.sub(), &["fetch", "-q", "origin"]);
    assert_eq!(
        git(&f.sub(), &["rev-parse", "origin/stable"]).trim(),
        stable,
        "fetched from the new URL"
    );
    assert!(git(&f.parent, &["status", "--porcelain"]).contains(".gitmodules"));

    set_submodule_branch(root(&f.parent), "deps/lib", Some("stable")).expect("set branch");
    assert_eq!(f.state().branch.as_deref(), Some("stable"));
    update_submodule_from_remote(root(&f.parent), "deps/lib", true).expect("update --remote");
    assert_eq!(head(&f.sub()), stable);
    let s = f.state();
    assert_eq!(s.ahead, Some(2), "v2 and stable, over the recorded v1");

    set_submodule_branch(root(&f.parent), "deps/lib", None).expect("default branch");
    assert_eq!(f.state().branch, None);
    assert!(set_submodule_url(root(&f.parent), "deps/lib", "deps/lib", "  ").is_err());
}

/// A submodule moved with `git mv` keeps its name (`deps/lib`) at another path: its URL and
/// branch go into its own section of `.gitmodules`, never into a new one named after the path
/// (git before 2.43 takes the path for the name in `set-url` and `set-branch`), and the URL is
/// followed by the parent's configuration and the submodule's remote. Run with every git of
/// `scripts/test-guard-with-git.sh`.
#[test]
fn submodule_edit__writes_the_section_of_a_moved_submodule() {
    let f = Fixture::new("edit_moved");
    let mirror = f.area.0.join("mirror");
    git(&f.area.0, &["clone", "-q", root(&f.source), "mirror"]);
    git(&f.parent, &["mv", "--", "deps/lib", "third_party"]);
    git(&f.parent, &["commit", "-qm", "moved"]);
    let parent = root(&f.parent);
    let s = f.state();
    assert_eq!(
        (s.name.as_str(), s.path.as_str()),
        ("deps/lib", "third_party")
    );
    let sections = || {
        git(
            &f.parent,
            &["config", "-f", ".gitmodules", "--name-only", "--list"],
        )
    };

    set_submodule_url(parent, "third_party", "deps/lib", root(&mirror)).expect("set url");
    set_submodule_branch(parent, "deps/lib", Some("stable")).expect("set branch");

    assert!(
        sections()
            .lines()
            .all(|key| key.starts_with("submodule.deps/lib.")),
        "one section, the submodule's: {}",
        sections()
    );
    let s = f.state();
    assert_eq!(s.url, root(&mirror));
    assert_eq!(s.branch.as_deref(), Some("stable"));
    assert_eq!(
        git(&f.parent, &["config", "--get", "submodule.deps/lib.url"]).trim(),
        root(&mirror),
        "the parent's own configuration follows"
    );
    assert_eq!(
        git(
            &f.parent.join("third_party"),
            &["remote", "get-url", "origin"]
        )
        .trim(),
        root(&mirror),
        "the submodule's remote follows"
    );

    // The remote's default branch, twice: nothing to unset the second time is no error.
    for _ in 0..2 {
        set_submodule_branch(parent, "deps/lib", None).expect("default branch");
        assert_eq!(f.state().branch, None);
    }
    assert!(
        sections()
            .lines()
            .all(|key| key.starts_with("submodule.deps/lib.")),
        "{}",
        sections()
    );
}

#[test]
fn a_submodule_moves_to_a_new_folder_and_keeps_working() {
    let f = Fixture::new("move");
    move_submodule(root(&f.parent), "deps/lib", "third_party/libs/lib").expect("move");
    let s = only(detect_submodules(root(&f.parent)));
    assert_eq!(s.path, "third_party/libs/lib");
    assert_eq!(s.name, "deps/lib", "git keeps its name");
    assert!(s.initialized);
    assert_eq!(s.head.as_deref(), Some(f.first.as_str()));
    assert!(!f.parent.join("deps/lib").exists());
    git(&f.parent.join("third_party/libs/lib"), &["status"]);

    let err = move_submodule(root(&f.parent), "third_party/libs/lib", "root.txt").unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert!(move_submodule(root(&f.parent), "third_party/libs/lib", "../out").is_err());
}

#[test]
fn delete_removes_the_submodule_and_its_clone_only_when_asked() {
    let f = Fixture::new("delete");
    let modules = f.parent.join(".git/modules/deps/lib");
    assert!(modules.is_dir());
    std::fs::write(f.sub().join("lib.txt"), "dirty\n").unwrap();

    delete_submodule(root(&f.parent), "deps/lib", "deps/lib", false).expect("delete");
    assert!(!f.parent.join("deps/lib").exists());
    assert!(detect_submodules(root(&f.parent)).is_empty());
    let staged = git(&f.parent, &["diff", "--cached", "--name-status"]);
    assert!(staged.contains("D\tdeps/lib"), "{staged}");
    assert!(staged.contains(".gitmodules"), "{staged}");
    assert!(modules.is_dir(), "git keeps the clone");
    git(&f.parent, &["commit", "-qm", "remove lib"]);

    // Back, and deleted with its clone: adding it again needs no --force.
    git(
        &f.parent,
        &[
            "submodule",
            "add",
            "--force",
            "-q",
            root(&f.source),
            "deps/lib",
        ],
    );
    git(&f.parent, &["commit", "-qm", "lib again"]);
    delete_submodule(root(&f.parent), "deps/lib", "deps/lib", true).expect("delete all");
    assert!(!modules.exists(), "the clone went too");
    git(&f.parent, &["commit", "-qm", "remove lib again"]);
    git(
        &f.parent,
        &["submodule", "add", "-q", root(&f.source), "deps/lib"],
    );
}

/// Code review 2026-11-25, C3: the clone deleted was `.git/modules` joined with the name in
/// `.gitmodules`, a file of the repository, checked only for `..` and empty parts. Through a
/// link in `.git/modules` (an archive can carry one) a folder outside the repository was
/// deleted. Now refused before anything is done: the submodule is still there too.
#[cfg(unix)]
#[test]
fn deleting_a_submodules_clone_never_deletes_outside_its_modules_folder() {
    let area = TestArea::new("delete_clone_link");
    let victim = area.0.join("victim").join("important");
    std::fs::create_dir_all(&victim).unwrap();
    std::fs::write(victim.join("thesis.txt"), "years of work\n").unwrap();
    let top = area.repo("top");
    std::fs::write(top.join("README.md"), "top\n").unwrap();
    std::fs::write(
        top.join(".gitmodules"),
        "[submodule \"link/important\"]\n\tpath = lib\n\turl = https://example.invalid/lib.git\n",
    )
    .unwrap();
    git(&top, &["add", "README.md", ".gitmodules"]);
    git(&top, &["commit", "-qm", "top"]);
    let commit = head(&top);
    git(
        &top,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{commit},lib"),
        ],
    );
    git(&top, &["commit", "-qm", "lib"]);
    std::fs::create_dir_all(top.join(".git/modules")).unwrap();
    std::os::unix::fs::symlink(area.0.join("victim"), top.join(".git/modules/link")).unwrap();
    let subs = read_submodules(root(&top), &WorkingState::default(), false, None);
    let sub = subs.iter().find(|sub| sub.path == "lib").expect("listed");
    assert_eq!(sub.name, "link/important");

    let refused = ctrlgit_core::ops::submodule_clone_dir(root(&top), &sub.name)
        .expect_err("a clone reached through a link");
    assert!(refused.to_string().contains("link"), "{refused}");
    let result = delete_submodule(root(&top), &sub.path, &sub.name, true);
    assert!(
        victim.join("thesis.txt").exists(),
        "Delete Submodule removed '{}', outside the repository ({result:?})",
        victim.display()
    );
    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        git(&top, &["ls-files", "--stage", "--", "lib"])
            .split_whitespace()
            .next(),
        Some("160000"),
        "refused before anything was done"
    );
}

/// Code review 2026-11-25, C3: on Windows a name such as `C:\Users\Public` or `D:/x` passes
/// git's check of submodule names, and `Path::join` with a drive replaces the base. A name that
/// is not a plain relative path (a root, a drive, `:`, `\`, `.`, `..`, an empty part) has its
/// clone refused everywhere, before the submodule is touched.
#[test]
fn a_submodule_named_with_a_root_or_a_drive_has_its_clone_refused() {
    let f = Fixture::new("delete_clone_names");
    for name in [
        "C:\\Users\\Public",
        "D:/x",
        "/etc",
        "\\\\host\\share",
        "deps/../..",
        "deps//lib",
        "./deps",
        "deps/lib/",
        "",
    ] {
        let refused = ctrlgit_core::ops::submodule_clone_dir(root(&f.parent), name);
        assert!(refused.is_err(), "{name:?}: {refused:?}");
        assert!(
            delete_submodule(root(&f.parent), "deps/lib", name, true).is_err(),
            "{name:?}"
        );
        assert!(f.sub().join(".git").exists(), "{name:?}: nothing was done");
    }
    assert_eq!(
        ctrlgit_core::ops::submodule_clone_dir(root(&f.parent), "deps/lib")
            .expect("a plain name")
            .map(|dir| dir.canonicalize().unwrap()),
        Some(
            f.parent
                .join(".git/modules/deps/lib")
                .canonicalize()
                .unwrap()
        )
    );
}

/// Code review 2026-11-25, A1: *Delete Submodule…* with its clone, run from a linked worktree,
/// deleted the clone of the main checkout (`$GIT_COMMON_DIR/modules/<name>`), with its commits,
/// and left the worktree's own (`.git/worktrees/<wt>/modules/<name>`, where git puts it).
#[test]
fn deleting_a_submodule_with_its_clone_in_a_worktree_keeps_the_main_checkouts_clone() {
    let f = Fixture::new("delete_clone_worktree");
    // A commit only the main checkout's clone has.
    commit_file(&f.sub(), "only-here.txt", "precious\n", "only here");
    let precious = head(&f.sub());
    let wt = f.area.0.join("wt");
    git(&f.parent, &["worktree", "add", "-q", "-b", "wt", root(&wt)]);
    git(&wt, &["submodule", "update", "--init", "-q"]);
    let wt_clone = f.parent.join(".git/worktrees/wt/modules/deps/lib");
    assert!(wt_clone.is_dir(), "git puts the worktree's clone there");
    // What the dialog names.
    assert_eq!(
        ctrlgit_core::ops::submodule_clone_dir(root(&wt), "deps/lib")
            .expect("found")
            .map(|dir| dir.canonicalize().unwrap()),
        Some(wt_clone.canonicalize().unwrap())
    );

    delete_submodule(root(&wt), "deps/lib", "deps/lib", true).expect("delete");

    assert!(
        f.parent.join(".git/modules/deps/lib").is_dir(),
        "the main checkout's clone was deleted by a Delete Submodule run in the worktree"
    );
    git(&f.sub(), &["cat-file", "-e", &precious]);
    assert!(
        !wt_clone.exists(),
        "the worktree's own clone, the one asked for, is still there"
    );
}

#[test]
fn a_submodule_never_checked_out_is_deleted_too() {
    let f = Fixture::new("delete_uninit");
    let clone = f.area.0.join("clone");
    git(&f.area.0, &["clone", "-q", root(&f.parent), "clone"]);
    configure(&clone);
    delete_submodule(root(&clone), "deps/lib", "deps/lib", true).expect("delete");
    assert!(detect_submodules(root(&clone)).is_empty());
}

#[test]
fn a_worktree_goes_with_its_branch_and_its_remote_branch_only_when_merged() {
    let area = TestArea::new("worktree_branch");
    let remote = area.0.join("origin.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "a");
    git(&repo, &["remote", "add", "origin", root(&remote)]);
    git(&repo, &["push", "-q", "-u", "origin", "main"]);

    // Merged: everything goes.
    let merged = area.0.join("wt-merged");
    worktree_add(root(&repo), root(&merged), "main", Some("merged")).expect("add");
    git(&repo, &["push", "-q", "-u", "origin", "merged"]);
    let done = remove_worktree_and_branch(
        root(&repo),
        root(&merged),
        false,
        Some("merged"),
        Some(("origin", "merged")),
        None,
    )
    .expect("remove all");
    assert!(done.contains("origin/merged"), "{done}");
    assert!(!merged.exists());
    assert!(
        git(&repo, &["branch", "--list", "merged"])
            .trim()
            .is_empty()
    );
    assert!(
        git(&repo, &["ls-remote", "origin", "merged"])
            .trim()
            .is_empty()
    );

    // Pushed but merged nowhere else: `git branch -d` takes it (its upstream has it), but its
    // remote branch, then the only one with its commits, is kept.
    let pushed = area.0.join("wt-pushed");
    worktree_add(root(&repo), root(&pushed), "main", Some("pushed")).expect("add");
    configure(&pushed);
    commit_file(&pushed, "p.txt", "p\n", "pushed work");
    git(&repo, &["push", "-q", "-u", "origin", "pushed"]);
    let err = remove_worktree_and_branch(
        root(&repo),
        root(&pushed),
        false,
        Some("pushed"),
        Some(("origin", "pushed")),
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("Could not delete 'origin/pushed' on the remote"),
        "{err}"
    );
    assert!(!pushed.exists());
    assert!(
        !git(&repo, &["ls-remote", "origin", "pushed"])
            .trim()
            .is_empty(),
        "its commits are still on the remote"
    );

    // Not merged and not pushed: the worktree goes, the branch stays.
    let topic = area.0.join("wt-topic");
    worktree_add(root(&repo), root(&topic), "main", Some("topic")).expect("add");
    configure(&topic);
    commit_file(&topic, "t.txt", "t\n", "topic work");
    let err =
        remove_worktree_and_branch(root(&repo), root(&topic), false, Some("topic"), None, None)
            .unwrap_err()
            .to_string();
    assert!(err.contains("Could not delete branch 'topic'"), "{err}");
    assert!(!topic.exists());
    assert!(!git(&repo, &["branch", "--list", "topic"]).trim().is_empty());

    // With uncommitted work and no force: nothing at all happens.
    let busy = area.0.join("wt-busy");
    worktree_add(root(&repo), root(&busy), "main", Some("busy")).expect("add");
    std::fs::write(busy.join("a.txt"), "changed\n").unwrap();
    assert!(
        remove_worktree_and_branch(root(&repo), root(&busy), false, Some("busy"), None, None)
            .is_err()
    );
    assert!(busy.exists());
    assert!(!git(&repo, &["branch", "--list", "busy"]).trim().is_empty());
    remove_worktree_and_branch(root(&repo), root(&busy), true, Some("busy"), None, None)
        .expect("forced");
    assert!(!busy.exists());
}

/// Code review 2026-11-21, 3: the remote branch is kept when its commits are on no other
/// branch, and that is about the remote branch's commits, not the local one's. A colleague's
/// commits pushed there, fetched or not yet, were deleted with it when the local branch was
/// merged into main.
#[test]
fn a_remote_branch_with_commits_of_its_own_is_never_deleted_with_the_worktree() {
    let area = TestArea::new("worktree_remote_ahead");
    let remote = area.0.join("origin.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "a");
    git(&repo, &["remote", "add", "origin", root(&remote)]);
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    // A colleague's clone, which pushes to the branches after us.
    git(&area.0, &["clone", "-q", root(&remote), "colleague"]);
    let colleague = area.0.join("colleague");
    configure(&colleague);

    for (branch, fetched) in [("shared", true), ("stale", false)] {
        // Our branch is main's commit (merged); pushed, then the colleague adds a commit to it.
        let worktree = area.0.join(format!("wt-{branch}"));
        worktree_add(root(&repo), root(&worktree), "main", Some(branch)).expect("add");
        git(&repo, &["push", "-q", "-u", "origin", branch]);
        git(&colleague, &["fetch", "-q", "origin"]);
        git(
            &colleague,
            &["checkout", "-q", "-b", branch, &format!("origin/{branch}")],
        );
        commit_file(
            &colleague,
            &format!("{branch}.txt"),
            "theirs\n",
            "their work",
        );
        git(&colleague, &["push", "-q", "origin", branch]);
        let theirs = head(&colleague);
        if fetched {
            git(&repo, &["fetch", "-q", "origin"]);
        }

        let err = remove_worktree_and_branch(
            root(&repo),
            root(&worktree),
            false,
            Some(branch),
            Some(("origin", branch)),
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains(&format!("Could not delete 'origin/{branch}' on the remote")),
            "{branch}: {err}"
        );
        if !fetched {
            // Refused by the lease: the server has a commit never fetched here.
            assert!(err.contains("pushed since it was last fetched"), "{err}");
        }
        assert!(!worktree.exists(), "{branch}");
        assert!(
            git(&repo, &["ls-remote", "origin", branch]).starts_with(&theirs),
            "{branch}: the colleague's commit is still on the remote"
        );
    }
}

/// The paths `git status` (its defaults: dirty submodules listed) prints as changed, and the
/// unstaged ones of a state.
fn git_status_paths(repo: &Path) -> Vec<String> {
    let mut paths: Vec<String> = git(repo, &["status", "--porcelain=v1", "-z"])
        .split('\0')
        .filter(|entry| entry.len() > 3)
        .map(|entry| entry[3..].trim_end_matches('/').to_string())
        .collect();
    paths.sort();
    paths
}

fn unstaged_paths(state: &WorkingState) -> Vec<String> {
    let mut paths: Vec<String> = state
        .unstaged
        .iter()
        .map(|file| file.path.trim_end_matches('/').to_string())
        .collect();
    paths.sort();
    paths
}

#[test]
fn a_submodule_with_work_inside_is_listed_among_the_unstaged_changes_as_git_status_does() {
    let f = Fixture::new("work_inside_listed");
    let (state, _) = full_state(&f.parent);
    assert!(state.working.unstaged.is_empty(), "{:?}", state.working);
    assert!(state.working.work_inside_submodules.is_empty());

    // A changed file inside: ` M deps/lib`, "modified content".
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let (state, _) = full_state(&f.parent);
    assert_eq!(unstaged_paths(&state.working), vec!["deps/lib"]);
    assert_eq!(unstaged_paths(&state.working), git_status_paths(&f.parent));
    assert_eq!(state.working.unstaged[0].status, "M");
    assert_eq!(state.working.work_inside_submodules, vec!["deps/lib"]);
    assert_eq!(state.changes, 1, "counted with the changes");
    assert_eq!(
        state.submodules[0].work_inside_words(),
        Some("modified content")
    );
    assert!(state.working.staged.is_empty());

    // Untracked files only: listed too, "untracked content".
    git(&f.sub(), &["checkout", "--", "lib.txt"]);
    std::fs::write(f.sub().join("new.txt"), "new\n").unwrap();
    let (state, _) = full_state(&f.parent);
    assert_eq!(unstaged_paths(&state.working), git_status_paths(&f.parent));
    assert_eq!(state.working.work_inside_submodules, vec!["deps/lib"]);
    assert_eq!(
        state.submodules[0].work_inside_words(),
        Some("untracked content")
    );

    // `submodule.<name>.ignore = untracked`: git leaves it out, and so does the list.
    git(
        &f.parent,
        &["config", "submodule.deps/lib.ignore", "untracked"],
    );
    let (state, _) = full_state(&f.parent);
    assert!(git_status_paths(&f.parent).is_empty());
    assert!(state.working.unstaged.is_empty(), "{:?}", state.working);
    git(
        &f.parent,
        &["config", "--unset", "submodule.deps/lib.ignore"],
    );

    // At another commit and changed inside: listed once, as the commit git can stage.
    std::fs::remove_file(f.sub().join("new.txt")).unwrap();
    git(&f.sub(), &["checkout", "-q", &f.second]);
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let (state, _) = full_state(&f.parent);
    assert_eq!(unstaged_paths(&state.working), vec!["deps/lib"]);
    assert!(state.working.work_inside_submodules.is_empty());
    assert!(state.submodules[0].is_moved() && state.submodules[0].is_dirty());

    // Staged at its new commit, still changed inside: in both lists, as git's `MM`.
    git(&f.parent, &["add", "deps/lib"]);
    let (state, _) = full_state(&f.parent);
    assert_eq!(state.working.staged.len(), 1);
    assert_eq!(unstaged_paths(&state.working), vec!["deps/lib"]);
    assert_eq!(state.working.work_inside_submodules, vec!["deps/lib"]);
}

#[test]
fn a_refresh_lists_a_submodule_with_work_inside_and_takes_it_away_without_git_processes() {
    let f = Fixture::new("work_inside_refresh");
    let (_, cursor) = full_state(&f.parent);
    let due = |cursor: &RefreshCursor| {
        let mut cursor = cursor.clone();
        cursor.read_submodules_next_time();
        cursor
    };
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let (outcome, cursor) = refresh(&f.parent, Some(&due(&cursor)));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("an edit inside a submodule is a working-tree change, got {outcome:?}");
    };
    assert_eq!(unstaged_paths(&snapshot.working), vec!["deps/lib"]);
    assert_eq!(snapshot.working.work_inside_submodules, vec!["deps/lib"]);
    assert_eq!(snapshot.changes, 1);

    // Nothing else moved: the next ticks find it unchanged, and start no git.
    let before = last_command_id();
    let (outcome, cursor) = refresh(&f.parent, Some(&due(&cursor)));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");
    let (outcome, _) = refresh(&f.parent, Some(&cursor));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");
    if ctrlgit_core::git::inproc::enabled() {
        let commands = commands_under(&f.area.0, before);
        assert!(commands.is_empty(), "idle refresh ran {commands:?}");
    }

    // A full refresh after it (a git action) agrees, and the tick after that too.
    let (state, cursor) = full_state(&f.parent);
    assert_eq!(state.working.work_inside_submodules, vec!["deps/lib"]);
    let (outcome, cursor) = refresh(&f.parent, Some(&cursor));
    assert!(
        matches!(outcome, RefreshOutcome::Unchanged),
        "the list added to doesn't look like a change: {outcome:?}"
    );

    git(&f.sub(), &["checkout", "--", "lib.txt"]);
    let (outcome, _) = refresh(&f.parent, Some(&due(&cursor)));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("the edit undone is noticed, got {outcome:?}");
    };
    assert!(
        snapshot.working.unstaged.is_empty(),
        "{:?}",
        snapshot.working
    );
    assert!(snapshot.working.work_inside_submodules.is_empty());
}

/// `outer` recording `middle` at `mid`, which records `inner` at `inner`, all checked out.
struct Nested {
    area: TestArea,
    outer: PathBuf,
}

impl Nested {
    fn new(name: &str) -> Self {
        let area = TestArea::new(name);
        let inner = area.repo("inner");
        commit_file(&inner, "f.txt", "inner\n", "inner");
        let middle = area.repo("middle");
        commit_file(&middle, "m.txt", "middle\n", "middle");
        git(&middle, &["submodule", "add", "-q", root(&inner), "inner"]);
        git(&middle, &["commit", "-qm", "add inner"]);
        let outer = area.repo("outer");
        commit_file(&outer, "o.txt", "outer\n", "outer");
        git(&outer, &["submodule", "add", "-q", root(&middle), "mid"]);
        git(
            &outer,
            &["submodule", "update", "--init", "--recursive", "-q"],
        );
        git(&outer, &["commit", "-qm", "add mid"]);
        configure(&outer.join("mid"));
        configure(&outer.join("mid/inner"));
        Self { area, outer }
    }

    fn inner(&self) -> PathBuf {
        self.outer.join("mid/inner")
    }
}

#[test]
fn work_inside_a_nested_submodule_lists_the_submodule_holding_it() {
    let n = Nested::new("nested_listed");
    let (state, cursor) = full_state(&n.outer);
    assert!(state.working.unstaged.is_empty(), "{:?}", state.working);

    // A changed file two levels down: git says `mid (modified content)`.
    std::fs::write(n.inner().join("f.txt"), "edited\n").unwrap();
    let (state, _) = full_state(&n.outer);
    assert_eq!(unstaged_paths(&state.working), git_status_paths(&n.outer));
    assert_eq!(state.working.work_inside_submodules, vec!["mid"]);
    let mid = only(state.submodules.clone());
    assert_eq!((mid.changes, mid.untracked), (Some(1), Some(0)));
    assert_eq!(mid.work_inside_words(), Some("modified content"));

    // The refresh tick sees it too, read in process.
    let mut due = cursor.clone();
    due.read_submodules_next_time();
    let (outcome, _) = refresh(&n.outer, Some(&due));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("an edit in a nested submodule is a working-tree change, got {outcome:?}");
    };
    assert_eq!(snapshot.working.work_inside_submodules, vec!["mid"]);

    // Untracked files only, down there: `mid (untracked content)`.
    git(&n.inner(), &["checkout", "--", "f.txt"]);
    std::fs::write(n.inner().join("new.txt"), "new\n").unwrap();
    let (state, _) = full_state(&n.outer);
    assert_eq!(unstaged_paths(&state.working), git_status_paths(&n.outer));
    assert_eq!(
        only(state.submodules).work_inside_words(),
        Some("untracked content")
    );

    // `ignore = untracked` on the outer submodule reaches down: nothing listed, as git.
    git(&n.outer, &["config", "submodule.mid.ignore", "untracked"]);
    let (state, _) = full_state(&n.outer);
    assert!(git_status_paths(&n.outer).is_empty());
    assert!(state.working.unstaged.is_empty(), "{:?}", state.working);
    drop(n.area);
}

#[test]
fn discard_submodule_changes_shows_and_discards_the_work_of_nested_submodules() {
    let n = Nested::new("nested_discard");
    std::fs::write(n.inner().join("f.txt"), "edited\n").unwrap();
    std::fs::write(n.inner().join("new.txt"), "new\n").unwrap();
    std::fs::write(n.outer.join("mid/m.txt"), "edited\n").unwrap();

    let preview = submodule_discard_preview(root(&n.outer), "mid").unwrap();
    assert!(preview.refusal.is_none(), "{preview:?}");
    let mut changed = preview.changed.clone();
    changed.sort();
    assert_eq!(changed, vec!["inner/f.txt", "m.txt"]);
    assert_eq!(preview.untracked, vec!["inner/new.txt"]);
    assert_eq!(preview.nested, vec!["inner"]);
    assert!(!preview.is_empty());

    // Untracked files kept unless asked: the changed ones go, at every level.
    discard_submodule_changes(
        root(&n.outer),
        "mid",
        &submodule_discard_preview(root(&n.outer), "mid").unwrap(),
        false,
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(n.inner().join("f.txt")).unwrap(),
        "inner\n"
    );
    assert_eq!(
        std::fs::read_to_string(n.outer.join("mid/m.txt")).unwrap(),
        "middle\n"
    );
    assert!(n.inner().join("new.txt").exists());

    discard_submodule_changes(
        root(&n.outer),
        "mid",
        &submodule_discard_preview(root(&n.outer), "mid").unwrap(),
        true,
    )
    .unwrap();
    assert!(!n.inner().join("new.txt").exists());
    assert!(git_status_paths(&n.outer).is_empty());
    let (state, _) = full_state(&n.outer);
    assert!(state.working.unstaged.is_empty(), "{:?}", state.working);
}

#[test]
fn a_submodule_staged_at_a_new_commit_with_work_inside_keeps_the_refresh_quiet() {
    let f = Fixture::new("work_inside_staged_quiet");
    git(&f.sub(), &["checkout", "-q", &f.second]);
    git(&f.parent, &["add", "deps/lib"]);
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let (state, cursor) = full_state(&f.parent);
    assert_eq!(state.working.staged.len(), 1);
    assert_eq!(state.working.work_inside_submodules, vec!["deps/lib"]);
    // The tick after a full refresh finds nothing new: no submodule read again.
    let before = last_command_id();
    let (outcome, _) = refresh(&f.parent, Some(&cursor));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");
    let commands = commands_under(&f.area.0, before);
    assert!(commands.is_empty(), "the tick ran {commands:?}");
}

#[test]
fn work_inside_is_listed_only_where_git_status_looks() {
    let f = Fixture::new("work_inside_where_git_looks");
    std::fs::write(f.sub().join("new.txt"), "new\n").unwrap();
    let listed = |f: &Fixture| full_state(&f.parent).0.working.work_inside_submodules;
    assert_eq!(listed(&f), vec!["deps/lib"]);

    // `ignore` in `.gitmodules`: `dirty` and `all` hide it.
    for ignore in ["dirty", "all"] {
        git(
            &f.parent,
            &[
                "config",
                "-f",
                ".gitmodules",
                "submodule.deps/lib.ignore",
                ignore,
            ],
        );
        assert!(git_status_paths(&f.parent).iter().all(|p| p != "deps/lib"));
        assert!(listed(&f).is_empty(), "ignore = {ignore}");
    }
    git(
        &f.parent,
        &[
            "config",
            "-f",
            ".gitmodules",
            "--unset",
            "submodule.deps/lib.ignore",
        ],
    );
    git(&f.parent, &["checkout", "--", ".gitmodules"]);

    // `diff.ignoreSubmodules`, the default of a submodule without its own `ignore`.
    git(&f.parent, &["config", "diff.ignoreSubmodules", "untracked"]);
    assert!(git_status_paths(&f.parent).is_empty());
    assert!(listed(&f).is_empty());
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    assert_eq!(git_status_paths(&f.parent), vec!["deps/lib"]);
    assert_eq!(listed(&f), vec!["deps/lib"]);
    git(&f.parent, &["config", "--unset", "diff.ignoreSubmodules"]);
    git(&f.sub(), &["checkout", "--", "lib.txt"]);

    // The parent hiding untracked files: git doesn't count them inside submodules either.
    git(&f.parent, &["config", "status.showUntrackedFiles", "no"]);
    assert!(git_status_paths(&f.parent).is_empty());
    assert!(listed(&f).is_empty());
    git(
        &f.parent,
        &["config", "--unset", "status.showUntrackedFiles"],
    );
    assert_eq!(listed(&f), vec!["deps/lib"]);

    // Taken out of the index (`git rm --cached`): a deletion and an untracked folder, as git.
    git(&f.parent, &["rm", "-q", "--cached", "deps/lib"]);
    let (state, _) = full_state(&f.parent);
    assert!(state.working.work_inside_submodules.is_empty());
    assert!(
        !state
            .working
            .unstaged
            .iter()
            .any(|file| file.path == "deps/lib"),
        "{:?}",
        state.working
    );
}

#[test]
fn with_the_setting_off_a_submodule_with_work_inside_leaves_the_list() {
    let f = Fixture::new("work_inside_setting_off");
    std::fs::write(f.sub().join("lib.txt"), "edited\n").unwrap();
    let (state, cursor) = full_state(&f.parent);
    assert_eq!(state.working.work_inside_submodules, vec!["deps/lib"]);
    let off = AppConfig {
        submodules_show_status_badges: false,
        ..AppConfig::default()
    };
    let (outcome, _) =
        refresh_repo_state(root(&f.parent), 200, None, None, &off, Some(&cursor)).unwrap();
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("turning the setting off is a change, got {outcome:?}");
    };
    assert!(snapshot.working.work_inside_submodules.is_empty());
    assert!(
        snapshot.working.unstaged.is_empty(),
        "{:?}",
        snapshot.working
    );
}

#[test]
fn nested_submodules_count_as_git_says_and_their_commits_are_left_to_them() {
    let n = Nested::new("nested_words_and_moved");
    // Changed and untracked down there: both, as `git status` says.
    std::fs::write(n.inner().join("f.txt"), "edited\n").unwrap();
    std::fs::write(n.inner().join("new.txt"), "new\n").unwrap();
    let (state, _) = full_state(&n.outer);
    assert_eq!(
        only(state.submodules).work_inside_words(),
        Some("modified content, untracked content")
    );
    git(&n.inner(), &["checkout", "--", "f.txt"]);
    std::fs::remove_file(n.inner().join("new.txt")).unwrap();

    // The nested one at another commit: a change of `mid` the discard of `mid` can't undo
    // (only a discard inside `mid` puts it back), said before and after.
    configure(&n.inner());
    commit_file(&n.inner(), "f.txt", "ahead\n", "ahead");
    let (state, _) = full_state(&n.outer);
    assert_eq!(state.working.work_inside_submodules, vec!["mid"]);
    let preview = submodule_discard_preview(root(&n.outer), "mid").unwrap();
    assert_eq!(preview.nested_moved, vec!["inner"]);
    assert!(
        preview.changed.is_empty() && preview.is_empty(),
        "{preview:?}"
    );
    std::fs::write(n.outer.join("mid/m.txt"), "edited\n").unwrap();
    let error = discard_submodule_changes(
        root(&n.outer),
        "mid",
        &submodule_discard_preview(root(&n.outer), "mid").unwrap(),
        false,
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Nested submodule 'inner' is at another commit"),
        "{error}"
    );
    assert_eq!(
        std::fs::read_to_string(n.outer.join("mid/m.txt")).unwrap(),
        "middle\n",
        "the rest is discarded"
    );
}

#[test]
fn a_nested_submodule_path_leaving_the_submodule_is_never_followed() {
    let n = Nested::new("nested_outside_path");
    let mid = n.outer.join("mid");
    // A third party's `.gitmodules` naming the repository holding it, and a folder that is a
    // repository but not a gitlink of the index (untracked content for git, never a submodule).
    let gitmodules = std::fs::read_to_string(mid.join(".gitmodules")).unwrap();
    std::fs::write(
        mid.join(".gitmodules"),
        format!(
            "{gitmodules}[submodule \"up\"]\n\tpath = ../..\n\turl = ../up\n\
             [submodule \"stray\"]\n\tpath = stray\n\turl = ../stray\n"
        ),
    )
    .unwrap();
    git(&mid, &["init", "-q", "stray"]);
    std::fs::write(mid.join("stray/s.txt"), "s\n").unwrap();
    git(&mid, &["add", ".gitmodules"]);
    git(&mid, &["commit", "-qm", "odd gitmodules"]);
    git(&n.outer, &["add", "mid"]);
    git(&n.outer, &["commit", "-qm", "record mid"]);
    // The outer repository has work of its own: nothing of it counts as the submodule's.
    std::fs::write(n.outer.join("o.txt"), "edited\n").unwrap();

    let (state, _) = full_state(&n.outer);
    let s = only(state.submodules);
    assert_eq!((s.changes, s.untracked), (Some(0), Some(1)), "{s:?}");
    assert_eq!(s.work_inside_words(), Some("untracked content"));
    assert_eq!(git_status_paths(&n.outer), vec!["mid", "o.txt"]);
    let preview = submodule_discard_preview(root(&n.outer), "mid").unwrap();
    assert!(preview.nested.is_empty(), "{preview:?}");
    // A repository of its own, which `git clean -fd` keeps: named as left, not as deleted.
    assert!(preview.untracked.is_empty(), "{preview:?}");
    assert_eq!(preview.kept_repositories, vec!["stray"]);
    assert!(
        preview
            .changed
            .iter()
            .chain(&preview.untracked)
            .all(|p| !p.starts_with("..")),
        "{preview:?}"
    );
    let result = discard_submodule_changes(
        root(&n.outer),
        "mid",
        &submodule_discard_preview(root(&n.outer), "mid").unwrap(),
        true,
    );
    assert!(
        matches!(&result, Err(ctrlgit_core::AppError::PartlyDone(note)) if note.contains("'stray'")),
        "{result:?}"
    );
    assert!(mid.join("stray/s.txt").exists());
    assert_eq!(
        std::fs::read_to_string(n.outer.join("o.txt")).unwrap(),
        "edited\n",
        "the outer repository is untouched"
    );
}

#[test]
fn a_submodule_at_another_commit_that_ignore_all_hides_is_left_out_as_git_status_does() {
    let f = Fixture::new("ignore_all_hidden");
    git(&f.sub(), &["checkout", "-q", &f.second]);
    let unstaged = |f: &Fixture| unstaged_paths(&full_state(&f.parent).0.working);
    assert_eq!(unstaged(&f), vec!["deps/lib"]);

    // Its own `ignore = all`, in `.git/config` or `.gitmodules`: git lists nothing.
    git(&f.parent, &["config", "submodule.deps/lib.ignore", "all"]);
    assert!(git_status_paths(&f.parent).is_empty());
    let (state, cursor) = full_state(&f.parent);
    assert!(state.working.unstaged.is_empty(), "{:?}", state.working);
    assert_eq!(state.changes, 0);
    let (outcome, _) = refresh(&f.parent, Some(&cursor));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");

    // Its new commit staged still shows, as in git.
    git(&f.parent, &["add", "deps/lib"]);
    let (state, _) = full_state(&f.parent);
    assert_eq!(state.working.staged.len(), 1);
    assert!(state.working.unstaged.is_empty(), "{:?}", state.working);
    git(&f.parent, &["reset", "-q"]);
    git(
        &f.parent,
        &["config", "--unset", "submodule.deps/lib.ignore"],
    );

    git(
        &f.parent,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.deps/lib.ignore",
            "all",
        ],
    );
    assert_eq!(git_status_paths(&f.parent), vec![".gitmodules"]);
    assert_eq!(unstaged(&f), vec![".gitmodules"]);
    git(&f.parent, &["checkout", "--", ".gitmodules"]);

    // `diff.ignoreSubmodules = all`, unless the submodule says otherwise.
    git(&f.parent, &["config", "diff.ignoreSubmodules", "all"]);
    assert!(git_status_paths(&f.parent).is_empty());
    assert!(unstaged(&f).is_empty());
    // A discard of everything leaves it where it is, as git's diff does not list it.
    discard_all(root(&f.parent)).expect("discard all");
    assert_eq!(head(&f.sub()), f.second);
    git(&f.parent, &["config", "submodule.deps/lib.ignore", "none"]);
    assert_eq!(git_status_paths(&f.parent), vec!["deps/lib"]);
    assert_eq!(unstaged(&f), vec!["deps/lib"]);
}

#[test]
fn stage_leaves_out_a_submodule_ignore_all_hides() {
    let f = Fixture::new("ignore_all_stage");
    git(&f.sub(), &["checkout", "-q", &f.second]);
    git(&f.parent, &["config", "submodule.deps/lib.ignore", "all"]);
    std::fs::write(f.parent.join("root.txt"), "edited\n").unwrap();
    std::fs::write(f.parent.join("deps/other.txt"), "other\n").unwrap();
    let (state, _) = full_state(&f.parent);
    assert_eq!(state.working.hidden_submodules, vec!["deps/lib"]);
    let staged = |f: &Fixture| {
        let mut paths: Vec<String> = git(&f.parent, &["diff", "--cached", "--name-only"])
            .lines()
            .map(str::to_string)
            .collect();
        paths.sort();
        paths
    };

    // A folder covering it: its other files go, its new commit stays unstaged.
    ctrlgit_core::ops::stage_files_keeping(
        root(&f.parent),
        &["deps".to_string()],
        &state.working.hidden_submodules,
    )
    .unwrap();
    assert_eq!(staged(&f), vec!["deps/other.txt"]);
    // Stage All likewise (`git add -A` alone would stage `deps/lib`).
    ctrlgit_core::ops::stage_all_keeping(root(&f.parent), &state.working.hidden_submodules)
        .unwrap();
    assert_eq!(staged(&f), vec!["deps/other.txt", "root.txt"]);
}

#[test]
fn ignore_all_is_read_as_git_reads_it() {
    let f = Fixture::new("ignore_all_as_git");
    git(&f.sub(), &["checkout", "-q", &f.second]);
    let (_, cursor) = full_state(&f.parent);

    // `.gitmodules` gaining `ignore = all`: a tick takes the row away, the next one is quiet.
    git(
        &f.parent,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.deps/lib.ignore",
            "all",
        ],
    );
    let (outcome, cursor) = refresh(&f.parent, Some(&cursor));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!(".gitmodules changed, got {outcome:?}");
    };
    assert_eq!(unstaged_paths(&snapshot.working), vec![".gitmodules"]);
    let (outcome, _) = refresh(&f.parent, Some(&cursor));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");

    // `All` is no value for git (it warns and lists the submodule): listed.
    git(
        &f.parent,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.deps/lib.ignore",
            "All",
        ],
    );
    let (state, _) = full_state(&f.parent);
    assert_eq!(
        unstaged_paths(&state.working),
        vec![".gitmodules", "deps/lib"]
    );
    git(&f.parent, &["checkout", "--", ".gitmodules"]);
}

#[test]
fn a_path_gitmodules_still_declares_but_that_is_a_file_now_is_listed() {
    let f = Fixture::new("ignore_all_stale_entry");
    git(&f.parent, &["rm", "-q", "--cached", "deps/lib"]);
    std::fs::remove_dir_all(f.sub()).unwrap();
    std::fs::write(f.sub(), "a file\n").unwrap();
    // `.gitmodules` still declaring it (git rm may have taken its section out), `ignore = all`.
    for (key, value) in [
        ("path", "deps/lib"),
        ("url", "../source"),
        ("ignore", "all"),
    ] {
        let key = format!("submodule.deps/lib.{key}");
        git(&f.parent, &["config", "-f", ".gitmodules", &key, value]);
    }
    git(&f.parent, &["add", ".gitmodules", "deps/lib"]);
    git(&f.parent, &["commit", "-qm", "a file in its place"]);
    std::fs::write(f.sub(), "edited\n").unwrap();
    assert_eq!(git_status_paths(&f.parent), vec!["deps/lib"]);
    let (state, _) = full_state(&f.parent);
    assert_eq!(unstaged_paths(&state.working), vec!["deps/lib"]);
    assert!(state.working.hidden_submodules.is_empty());
}

#[test]
fn a_nested_submodule_follows_its_own_repository_ignore_settings() {
    let n = Nested::new("nested_ignore_all");
    let mid = n.outer.join("mid");
    configure(&n.inner());
    commit_file(&n.inner(), "f.txt", "ahead\n", "ahead");
    let listed = |n: &Nested| full_state(&n.outer).0.working.work_inside_submodules;
    assert_eq!(listed(&n), vec!["mid"]);

    // `diff.ignoreSubmodules = all` in the middle repository: git sees nothing, up to the top.
    git(&mid, &["config", "diff.ignoreSubmodules", "all"]);
    assert!(git_status_paths(&n.outer).is_empty());
    assert!(listed(&n).is_empty());
    git(&mid, &["config", "--unset", "diff.ignoreSubmodules"]);

    // Its own `ignore = all` with a commit staged there: the staged commit still counts.
    git(&mid, &["config", "submodule.inner.ignore", "all"]);
    assert!(git_status_paths(&n.outer).is_empty());
    assert!(listed(&n).is_empty());
    git(&mid, &["add", "inner"]);
    commit_file(&n.inner(), "f.txt", "further\n", "further");
    assert_eq!(git_status_paths(&n.outer), vec!["mid"]);
    assert_eq!(listed(&n), vec!["mid"]);
}

fn gitmodules_url(repo: &Path, value: &str) {
    git(
        repo,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.deps/lib.url",
            value,
        ],
    );
}

fn config_get(repo: &Path, key: &str) -> String {
    git(repo, &["config", "--get", key]).trim().to_string()
}

/// Sync URL of a submodule whose path reads as a pattern (`lib[1]`) syncs that one only, not
/// `lib1` too: the path goes to git as a literal pathspec.
#[test]
fn sync_url_takes_the_path_literally() {
    let f = Fixture::new("sync_literal");
    for path in ["lib[1]", "lib1"] {
        git(
            &f.parent,
            &["submodule", "add", "-q", root(&f.source), path],
        );
    }
    git(&f.parent, &["commit", "-qm", "two more"]);
    for name in ["lib[1]", "lib1"] {
        let key = format!("submodule.{name}.url");
        git(
            &f.parent,
            &[
                "config",
                "-f",
                ".gitmodules",
                &key,
                "https://example.invalid/new.git",
            ],
        );
    }
    ctrlgit_core::ops::sync_submodules(root(&f.parent), Some(&["lib[1]".to_string()]), false)
        .expect("sync");
    assert_eq!(
        config_get(&f.parent, "submodule.lib[1].url"),
        "https://example.invalid/new.git"
    );
    assert_eq!(config_get(&f.parent, "submodule.lib1.url"), root(&f.source));
}

#[test]
fn a_url_a_pull_changes_in_gitmodules_is_said_until_sync_copies_it() {
    let f = Fixture::new("url_drift_pull");
    assert_eq!(f.state().url_drift, None, "as added: nothing differs");
    // A clone of the parent with its submodule, which then pulls a new URL.
    let work = f.area.0.join("work");
    git(
        &f.area.0,
        &[
            "clone",
            "-q",
            "--recurse-submodules",
            root(&f.parent),
            "work",
        ],
    );
    configure(&work);
    assert_eq!(only(detect_submodules(root(&work))).url_drift, None);
    let moved = f.area.0.join("moved");
    git(
        &f.area.0,
        &["clone", "-q", "--bare", root(&f.source), "moved"],
    );
    gitmodules_url(&f.parent, root(&moved));
    git(&f.parent, &["commit", "-qam", "the library moved"]);
    git(&work, &["pull", "-q", "--no-rebase"]);

    let old = root(&f.source).to_string();
    let s = only(detect_submodules(root(&work)));
    let drift = s.url_drift.expect("the URLs differ after the pull");
    assert_eq!(drift.declared, root(&moved));
    assert_eq!(drift.configured.as_deref(), Some(old.as_str()));
    assert_eq!(drift.remote, Some(("origin".to_string(), old.clone())));
    // What git itself still uses, as said.
    assert_eq!(config_get(&work, "submodule.deps/lib.url"), old);
    assert_eq!(config_get(&work.join("deps/lib"), "remote.origin.url"), old);

    // `git submodule init` keeps the old one, as git does; sync copies the new one.
    git(&work, &["submodule", "init", "-q"]);
    assert!(only(detect_submodules(root(&work))).url_drift.is_some());
    ctrlgit_core::ops::sync_submodules(root(&work), Some(&["deps/lib".to_string()]), false)
        .expect("sync");
    assert_eq!(only(detect_submodules(root(&work))).url_drift, None);
    assert_eq!(config_get(&work, "submodule.deps/lib.url"), root(&moved));

    // A refresh after the sync (the configuration changed) reads it again.
    let (state, _) = full_state(&work);
    assert_eq!(only(state.submodules).url_drift, None);
}

#[test]
fn only_the_side_that_differs_is_said_and_a_submodule_not_initialized_never_is() {
    let f = Fixture::new("url_drift_sides");
    // The submodule's remote pointed elsewhere by hand: the parent's URL still matches.
    git(
        &f.sub(),
        &[
            "remote",
            "set-url",
            "origin",
            "https://example.invalid/fork.git",
        ],
    );
    let drift = f.state().url_drift.expect("the submodule's remote differs");
    assert_eq!(drift.configured, None);
    assert_eq!(
        drift.remote,
        Some((
            "origin".to_string(),
            "https://example.invalid/fork.git".to_string()
        ))
    );
    // Another remote of the submodule with the URL: git (2.51 and later) syncs that one, and
    // fetches the submodule's commits from it.
    git(&f.sub(), &["remote", "add", "upstream", root(&f.source)]);
    assert_eq!(f.state().url_drift, None);
    git(&f.sub(), &["remote", "remove", "upstream"]);

    // Only the parent's configuration differs (edited by hand, a local mirror).
    git(&f.sub(), &["remote", "set-url", "origin", root(&f.source)]);
    git(
        &f.parent,
        &[
            "config",
            "submodule.deps/lib.url",
            "https://example.invalid/mirror.git",
        ],
    );
    let drift = f.state().url_drift.expect("the parent's URL differs");
    assert_eq!(
        drift.configured.as_deref(),
        Some("https://example.invalid/mirror.git")
    );
    assert_eq!(drift.remote, None);

    // Inactive: `git submodule sync` leaves it, so nothing is said of it either.
    git(&f.parent, &["config", "submodule.deps/lib.active", "false"]);
    git(&f.parent, &["submodule", "sync", "-q"]);
    assert_eq!(
        config_get(&f.parent, "submodule.deps/lib.url"),
        "https://example.invalid/mirror.git",
        "git did not sync it"
    );
    assert_eq!(f.state().url_drift, None);
    git(
        &f.parent,
        &["config", "--unset", "submodule.deps/lib.active"],
    );
    git(&f.parent, &["config", "submodule.active", "other"]);
    assert_eq!(f.state().url_drift, None, "left out of submodule.active");
    git(&f.parent, &["config", "--add", "submodule.active", "deps"]);
    assert!(f.state().url_drift.is_some(), "in submodule.active");
    git(&f.parent, &["config", "--unset-all", "submodule.active"]);

    // Not initialized (no URL in the parent's configuration): `init` will copy it, nothing to say.
    git(&f.parent, &["submodule", "deinit", "-q", "-f", "deps/lib"]);
    gitmodules_url(&f.parent, "https://example.invalid/elsewhere.git");
    let s = f.state();
    assert!(!s.initialized);
    assert_eq!(s.url_drift, None);
}

/// A relative `.gitmodules` URL is taken as `git submodule sync` takes it, whatever the parent's
/// remote looks like: after a sync nothing differs, and after a change of `.gitmodules` the URL
/// said is the one git then writes.
#[test]
fn a_relative_url_is_resolved_as_git_submodule_sync_resolves_it() {
    let f = Fixture::new("url_drift_relative");
    let sub = f.sub();
    let setups: &[(&str, &[(&str, &str)])] = &[
        (
            "an ssh URL",
            &[("origin", "ssh://host.invalid/org/app.git")],
        ),
        (
            "an scp-like URL",
            &[("origin", "user@host.invalid:org/app")],
        ),
        (
            "a trailing slash",
            &[("origin", "https://host.invalid/a/b/")],
        ),
        ("a relative path", &[("origin", "../up/app")]),
        ("a file URL", &[("origin", "file:///srv/git/app.git")]),
        (
            "one remote not named origin",
            &[("upstream", "https://host.invalid/u/app")],
        ),
        (
            "origin among several",
            &[
                ("fork", "https://host.invalid/f/app"),
                ("origin", "https://host.invalid/o/app"),
            ],
        ),
        (
            "the remote the branch follows",
            &[
                ("fork", "https://host.invalid/f/app"),
                ("origin", "https://host.invalid/o/app"),
            ],
        ),
        ("no remote: the parent's folder", &[]),
    ];
    // A parent with one remote not named `origin`: git 2.51 and later resolve against it (the
    // `repo_default_remote` CtrlGit ports), an older git against `origin`, which is not there,
    // so the sync writes another URL than CtrlGit says (docs/ROADMAP.md).
    let resolves_against_the_only_remote =
        ctrlgit_core::ops::git_version(f.parent.to_str().expect("UTF-8"))
            .is_some_and(|(major, minor, _)| (major, minor) >= (2, 51));
    for (what, remotes) in setups {
        if *what == "one remote not named origin" && !resolves_against_the_only_remote {
            continue;
        }
        for name in git(&f.parent, &["remote"]).lines() {
            git(&f.parent, &["remote", "remove", name]);
        }
        for (name, url) in *remotes {
            git(&f.parent, &["remote", "add", name, url]);
        }
        if what.contains("branch follows") {
            git(&f.parent, &["config", "branch.main.remote", "fork"]);
        }
        for (url, then) in [("../lib.git", "../../other/lib"), ("./libs/lib", "../lib/")] {
            gitmodules_url(&f.parent, url);
            git(&f.parent, &["submodule", "sync", "-q"]);
            assert_eq!(
                f.state().url_drift,
                None,
                "{what}, {url}: synced, so nothing differs"
            );
            gitmodules_url(&f.parent, then);
            let drift = f
                .state()
                .url_drift
                .unwrap_or_else(|| panic!("{what}, {then}: .gitmodules changed"));
            let (before_parent, before_own) = (
                config_get(&f.parent, "submodule.deps/lib.url"),
                config_get(&sub, "remote.origin.url"),
            );
            assert_eq!(
                drift.configured.as_deref(),
                Some(before_parent.as_str()),
                "{what}"
            );
            assert_eq!(
                drift.remote,
                Some(("origin".to_string(), before_own)),
                "{what}"
            );
            git(&f.parent, &["submodule", "sync", "-q"]);
            assert_eq!(
                drift.declared,
                config_get(&f.parent, "submodule.deps/lib.url"),
                "{what}, {then}: the URL said is the one git writes"
            );
            assert_eq!(f.state().url_drift, None, "{what}, {then}: synced");
        }
    }
}

/// `git submodule add <url> "Third Party/x"` names the submodule after its path, space included:
/// it is listed, with its work inside, and its URL compared, as any other.
#[test]
fn a_submodule_named_with_a_space_is_listed_as_any_other() {
    let f = Fixture::new("spaced_name");
    git(
        &f.parent,
        &["submodule", "add", "-q", root(&f.source), "Third Party/x"],
    );
    // The clone takes Git for Windows' system `core.autocrlf=true`, as `deps/lib` would.
    configure(&f.parent.join("Third Party/x"));
    git(&f.parent, &["commit", "-qm", "add Third Party/x"]);
    let spaced = |submodules: Vec<Submodule>| {
        submodules
            .into_iter()
            .find(|s| s.path == "Third Party/x")
            .unwrap_or_else(|| panic!("Third Party/x not listed"))
    };
    let s = spaced(detect_submodules(root(&f.parent)));
    assert_eq!(s.name, "Third Party/x");
    assert_eq!(s.url, root(&f.source));
    assert!(s.initialized && s.url_drift.is_none());

    std::fs::write(f.parent.join("Third Party/x/lib.txt"), "edited\n").unwrap();
    let (state, _) = full_state(&f.parent);
    assert!(
        state
            .working
            .work_inside_submodules
            .contains(&"Third Party/x".to_string()),
        "{:?}",
        state.working
    );
    git(
        &f.parent,
        &[
            "config",
            "submodule.Third Party/x.url",
            "https://example.invalid/old.git",
        ],
    );
    let drift = spaced(detect_submodules(root(&f.parent)))
        .url_drift
        .expect("its URL differs");
    assert_eq!(
        drift.configured.as_deref(),
        Some("https://example.invalid/old.git")
    );

    // Its changes are discarded as any other's.
    let preview = submodule_discard_preview(root(&f.parent), "Third Party/x").expect("preview");
    assert_eq!(preview.changed, vec!["lib.txt".to_string()], "{preview:?}");
    discard_submodule_changes(
        root(&f.parent),
        "Third Party/x",
        &submodule_discard_preview(root(&f.parent), "Third Party/x").unwrap(),
        false,
    )
    .expect("discard");
    assert_eq!(
        std::fs::read_to_string(f.parent.join("Third Party/x/lib.txt")).unwrap(),
        "v2\n"
    );
}

/// A library with one commit and a parent recording it at each of `subs`, checked out.
fn parent_with(area: &TestArea, subs: &[&str]) -> PathBuf {
    let lib = area.repo("lib");
    commit_file(&lib, "f.txt", "v1\n", "lib v1");
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    for sub in subs {
        git(&parent, &["submodule", "add", "-q", root(&lib), sub]);
        configure(&parent.join(sub));
    }
    git(&parent, &["commit", "-qm", "subs"]);
    parent
}

/// `mid` with `inner` nested at `inner`, in a parent, all checked out.
fn parent_with_nested(area: &TestArea) -> PathBuf {
    let inner = area.repo("inner");
    commit_file(&inner, "i.txt", "i\n", "inner");
    let mid = area.repo("mid");
    commit_file(&mid, "m.txt", "m\n", "mid");
    git(&mid, &["submodule", "add", "-q", root(&inner), "inner"]);
    git(&mid, &["commit", "-qm", "inner"]);
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    git(&parent, &["submodule", "add", "-q", root(&mid), "mid"]);
    git(&parent, &["commit", "-qm", "mid"]);
    git(
        &parent,
        &["submodule", "update", "--init", "--recursive", "-q"],
    );
    parent
}

/// Code review 2026-11-25, A2: *Delete Submodule…* of `lib[1]` ran `deinit -f` and `rm -f`
/// with the path as a pattern, which also matches `lib1`: its uncommitted work was deleted and
/// it was taken out of the index too.
#[test]
fn deleting_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches() {
    let area = TestArea::new("glob_delete");
    let parent = parent_with(&area, &["lib[1]", "lib1"]);
    std::fs::write(parent.join("lib1/f.txt"), "uncommitted work\n").unwrap();

    delete_submodule(root(&parent), "lib[1]", "lib[1]", false).expect("delete");

    assert_eq!(
        std::fs::read_to_string(parent.join("lib1/f.txt")).unwrap_or_default(),
        "uncommitted work\n",
        "lib1's uncommitted work is gone after deleting lib[1]"
    );
    let staged = git(&parent, &["diff", "--cached", "--name-status"]);
    assert!(!staged.contains("lib1"), "lib1 was removed too: {staged}");
    assert!(staged.contains("lib[1]"), "lib[1] is removed: {staged}");
    assert!(!parent.join("lib[1]/f.txt").exists());
}

/// Code review 2026-11-25, A2: *Discard Submodule Changes…* of `lib[1]` ran `submodule update
/// --checkout -- lib[1]` as a pattern: `lib1`, at another commit with a commit on no branch, was
/// moved too, without the check that keeps such a commit; so did a discard of files.
#[test]
fn discarding_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches() {
    let area = TestArea::new("glob_discard");
    let parent = parent_with(&area, &["lib[1]", "lib1"]);
    let recorded = head(&parent.join("lib[1]"));
    for sub in ["lib[1]", "lib1"] {
        let dir = parent.join(sub);
        git(&dir, &["checkout", "-q", "--detach"]);
        commit_file(&dir, "new.txt", sub, "on no branch");
    }
    let lib1_head = head(&parent.join("lib1"));

    let shown = submodule_discard_preview(root(&parent), "lib[1]").unwrap();
    discard_submodule_changes(root(&parent), "lib[1]", &shown, false).expect("discard");
    assert_eq!(head(&parent.join("lib[1]")), recorded);
    assert_eq!(
        head(&parent.join("lib1")),
        lib1_head,
        "lib1 was moved by a discard of lib[1]: its commit is on no branch now"
    );

    // A discard of files puts back the one named only, as literally.
    let dir = parent.join("lib[1]");
    git(&dir, &["checkout", "-q", "--detach", "HEAD@{1}"]);
    git(&dir, &["branch", "-q", "keep"]);
    discard_files(root(&parent), &["lib[1]".to_string()]).expect("discard the file");
    assert_eq!(head(&parent.join("lib[1]")), recorded);
    assert_eq!(head(&parent.join("lib1")), lib1_head, "lib1 moved");
}

/// Code review 2026-11-25, A3: with `status.showUntrackedFiles=no` in the submodule, *Delete
/// Submodule…* said nothing was lost, and `git submodule deinit -f` deleted the untracked file
/// with the folder (git's own check, without `-f`, reads them with `-u` and refuses).
#[test]
fn deleting_a_submodule_counts_the_untracked_files_its_own_setting_hides() {
    let area = TestArea::new("delete_hidden_untracked");
    let parent = parent_with(&area, &["sub"]);
    let sub = parent.join("sub");
    git(&sub, &["config", "status.showUntrackedFiles", "no"]);
    std::fs::write(sub.join("notes.txt"), "mine\n").unwrap();
    assert_eq!(
        submodule_uncommitted(root(&parent), "sub").unwrap(),
        SubmoduleWorkLost {
            untracked: 1,
            named: vec!["notes.txt".to_string()],
            ..Default::default()
        },
        "the confirmation does not say notes.txt is lost"
    );
    let preview = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert_eq!(preview.untracked, vec!["notes.txt".to_string()]);
}

/// Code review 2026-11-25, A4: the submodule hides its untracked files
/// (`status.showUntrackedFiles=no`) and its nested submodule has one: the confirmation listed
/// the nested one only, and "Also delete" ran `git clean -fd` in both, which also deleted
/// `notes.txt`, listed nowhere. Every untracked file is listed now, and only those listed go:
/// the ignored file, which `git clean -fd` keeps too, stays.
#[test]
fn discarding_untracked_files_deletes_only_the_ones_listed() {
    let area = TestArea::new("discard_hidden_untracked");
    let parent = parent_with_nested(&area);
    let sub = parent.join("mid");
    git(&sub, &["config", "status.showUntrackedFiles", "no"]);
    std::fs::write(sub.join("notes.txt"), "mine\n").unwrap();
    std::fs::create_dir_all(sub.join("drafts/old")).unwrap();
    std::fs::write(sub.join("drafts/old/a.txt"), "a\n").unwrap();
    std::fs::write(sub.join("inner/scratch.txt"), "x").unwrap();
    // A file the index adds: listed among the changed ones, its committed version is none.
    std::fs::write(sub.join("added.txt"), "new\n").unwrap();
    git(&sub, &["add", "added.txt"]);
    let exclude = git(&sub, &["rev-parse", "--git-path", "info/exclude"]);
    std::fs::write(sub.join(exclude.trim()), "*.log\n").unwrap();
    std::fs::write(sub.join("build.log"), "ignored\n").unwrap();
    let before = [
        "notes.txt",
        "drafts/old/a.txt",
        "inner/scratch.txt",
        "build.log",
    ];

    let shown = submodule_discard_preview(root(&parent), "mid").unwrap();
    let mut listed = shown.untracked.clone();
    listed.sort();
    assert_eq!(
        listed,
        ["drafts/old/a.txt", "inner/scratch.txt", "notes.txt"],
        "every untracked file is listed, whatever the setting hides"
    );
    discard_submodule_changes(root(&parent), "mid", &shown, true).expect("discard");
    for file in before {
        assert_eq!(
            sub.join(file).exists(),
            !shown.untracked.iter().any(|listed| listed == file),
            "{file}: deleted exactly when listed"
        );
    }
    assert!(
        !sub.join("drafts").exists(),
        "the folder left empty goes as git clean -fd takes it"
    );
    assert!(shown.changed.contains(&"added.txt".to_string()));
    assert!(!sub.join("added.txt").exists(), "the added file goes too");
    assert_eq!(git(&sub, &["status", "--porcelain"]), "");
}

/// Code review 2026-11-25, M23: the discard does what the confirmation showed or nothing. A
/// commit made in the submodule after the preview was read, or a file changed since, refuses it
/// and touches nothing; the preview read again is done.
#[test]
fn a_discard_refuses_what_its_confirmation_did_not_show() {
    let area = TestArea::new("discard_as_shown");
    let parent = parent_with(&area, &["sub"]);
    let sub = parent.join("sub");
    let recorded = head(&sub);
    std::fs::write(sub.join("f.txt"), "edited\n").unwrap();
    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert!(!shown.moves_head());

    // A commit meanwhile: its HEAD would move, which the dialog never said.
    commit_file(&sub, "other.txt", "work\n", "work committed meanwhile");
    let committed = head(&sub);
    std::fs::write(sub.join("f.txt"), "edited\n").unwrap();
    let error = discard_submodule_changes(root(&parent), "sub", &shown, false).unwrap_err();
    assert!(error.to_string().contains("has changed since"), "{error}");
    assert_eq!(head(&sub), committed, "the commit is kept");
    assert_eq!(
        std::fs::read_to_string(sub.join("f.txt")).unwrap(),
        "edited\n"
    );

    // Another file changed since: refused as well.
    git(&sub, &["reset", "-q", "--hard", &recorded]);
    std::fs::write(sub.join("f.txt"), "edited\n").unwrap();
    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    std::fs::write(sub.join("later.txt"), "new\n").unwrap();
    git(&sub, &["add", "later.txt"]);
    discard_submodule_changes(root(&parent), "sub", &shown, false).unwrap_err();
    assert!(sub.join("later.txt").exists());

    // An untracked file added since: refused only when untracked files are deleted.
    git(&sub, &["rm", "-q", "--cached", "later.txt"]);
    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    std::fs::write(sub.join("newer.txt"), "new\n").unwrap();
    discard_submodule_changes(root(&parent), "sub", &shown, true).unwrap_err();
    assert!(sub.join("later.txt").exists() && sub.join("newer.txt").exists());
    discard_submodule_changes(root(&parent), "sub", &shown, false).expect("as shown");
    assert_eq!(std::fs::read_to_string(sub.join("f.txt")).unwrap(), "v1\n");
    assert!(sub.join("later.txt").exists() && sub.join("newer.txt").exists());
}

/// Code review 2026-11-25, B16: a nested submodule whose folder was deleted inside the
/// submodule (` D inner`) was called "at another commit", and the discard, which puts it back
/// as any deleted file, ended saying so.
#[test]
fn a_deleted_nested_submodule_is_not_called_at_another_commit() {
    let area = TestArea::new("nested_deleted");
    let inner = area.repo("inner");
    commit_file(&inner, "i.txt", "i\n", "inner");
    let mid = area.repo("mid");
    commit_file(&mid, "m.txt", "m\n", "mid");
    git(&mid, &["submodule", "add", "-q", root(&inner), "inner"]);
    git(&mid, &["commit", "-qm", "inner"]);
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    git(&parent, &["submodule", "add", "-q", root(&mid), "mid"]);
    git(&parent, &["commit", "-qm", "mid"]);
    let sub = parent.join("mid");
    // A clone `submodule add` made: without it, Git for Windows' `core.autocrlf` (its system
    // settings, which the discard reads) would put `m.txt` back as `m\r\n`.
    configure(&sub);
    // Not checked out: its folder is empty, and deleted it is ` D inner` in `mid`.
    std::fs::remove_dir(sub.join("inner")).unwrap();
    std::fs::write(sub.join("m.txt"), "changed\n").unwrap();

    let shown = submodule_discard_preview(root(&parent), "mid").unwrap();
    assert!(
        shown.nested_moved.is_empty(),
        "a deleted nested submodule is called 'at another commit': {shown:?}"
    );
    assert!(shown.changed.contains(&"inner".to_string()), "{shown:?}");
    discard_submodule_changes(root(&parent), "mid", &shown, false)
        .expect("the discard is done in full");
    assert!(sub.join("inner").is_dir(), "its folder is back");
    assert_eq!(git(&sub, &["status", "--porcelain"]), "");
}

/// The settings of the submodule named `name` in the configuration file `args` names
/// (`--local`, or `--file .gitmodules`), as `git config --list` gives them.
fn settings_of(repo: &Path, args: &[&str], name: &str) -> Vec<String> {
    let mut list = vec!["config"];
    list.extend(args);
    list.extend(["--name-only", "--list"]);
    git(repo, &list)
        .lines()
        .filter(|key| key.starts_with(&format!("submodule.{name}.")))
        .map(str::to_string)
        .collect()
}

/// Code review 2026-11-25, phase 3: *Delete Submodule…* of `lib[1]` left its section in
/// `.gitmodules` and its settings in `.git/config`: `git rm` and `git submodule deinit` take
/// them out with `git config --remove-section`, which finds no section for a name with `]`.
/// They go one by one now, and `.gitmodules` is staged as `git rm` stages it; the neighbour's
/// stay.
#[test]
fn deleting_a_submodule_named_with_a_bracket_takes_its_settings_out() {
    let area = TestArea::new("delete_bracket_settings");
    let parent = parent_with(&area, &["lib[1]", "x]y", "lib1"]);
    for name in ["lib[1]", "x]y"] {
        delete_submodule(root(&parent), name, name, false).expect("delete");
        assert_eq!(
            settings_of(&parent, &["--file", ".gitmodules"], name),
            Vec::<String>::new(),
            "{name} is left in .gitmodules"
        );
        assert_eq!(
            settings_of(&parent, &["--local"], name),
            Vec::<String>::new(),
            "{name} is left in .git/config"
        );
    }
    let staged = git(&parent, &["show", ":.gitmodules"]);
    assert!(
        !staged.contains("lib[1]") && !staged.contains("x]y"),
        "{staged}"
    );
    assert!(staged.contains("lib1"), "{staged}");
    assert_eq!(
        git(&parent, &["diff", "--name-only", "--", ".gitmodules"]),
        ""
    );
    assert_eq!(settings_of(&parent, &["--local"], "lib1").len(), 2);
}

/// Code review 2026-11-25, phase 1: the settings `git submodule init` writes in `.git/config`
/// for a submodule never checked out went only with its clone, which such a submodule has not
/// (the box is not offered): they stayed. They go with the submodule now, as `deinit` takes
/// those of one checked out.
#[test]
fn deleting_a_submodule_never_checked_out_takes_its_settings_out() {
    let f = Fixture::new("delete_uninit_settings");
    let clone = f.area.0.join("clone");
    git(&f.area.0, &["clone", "-q", root(&f.parent), "clone"]);
    configure(&clone);
    git(&clone, &["submodule", "init", "-q"]);
    assert!(!settings_of(&clone, &["--local"], "deps/lib").is_empty());

    delete_submodule(root(&clone), "deps/lib", "deps/lib", false).expect("delete");

    assert_eq!(
        settings_of(&clone, &["--local"], "deps/lib"),
        Vec::<String>::new()
    );
    assert!(detect_submodules(root(&clone)).is_empty());
}

/// A parent made with `extensions.submodulePathConfig` (git 2.52 and later), its submodule
/// `lib/a` cloned where git encodes its name (`.git/modules/lib%2fa`); `None` with an older git.
fn parent_with_clone_paths(area: &TestArea) -> Option<PathBuf> {
    let lib = area.repo("lib");
    commit_file(&lib, "f.txt", "v1\n", "lib v1");
    let parent = area.0.join("parent");
    git(
        &area.0,
        &[
            "-c",
            "init.defaultSubmodulePathConfig=true",
            "init",
            "-q",
            "-b",
            "main",
            "parent",
        ],
    );
    configure(&parent);
    if git(
        &parent,
        &[
            "config",
            "--get",
            "--default",
            "",
            "extensions.submodulePathConfig",
        ],
    )
    .trim()
        != "true"
    {
        eprintln!("git older than 2.52: no submodule.<name>.gitdir to follow");
        return None;
    }
    commit_file(&parent, "root.txt", "root\n", "root");
    git(&parent, &["submodule", "add", "-q", root(&lib), "lib/a"]);
    git(&parent, &["commit", "-qm", "lib"]);
    Some(parent)
}

/// Code review 2026-11-25, phase 1: with `extensions.submodulePathConfig` git keeps a clone
/// where `submodule.<name>.gitdir` says (`.git/modules/lib%2fa`), not at `modules/<name>`: the
/// dialog said "no clone" and the clone stayed. It is followed now, and only inside the
/// `modules` folder of the Git directory.
#[test]
fn deleting_a_submodule_follows_the_clone_folder_git_records() {
    let area = TestArea::new("delete_clone_gitdir");
    let Some(parent) = parent_with_clone_paths(&area) else {
        return;
    };
    let clone = parent.join(".git/modules/lib%2fa");
    assert!(clone.is_dir(), "git puts the clone there");
    assert_eq!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "lib/a")
            .expect("found")
            .map(|dir| dir.canonicalize().unwrap()),
        Some(clone.canonicalize().unwrap()),
        "the dialog says it has no clone"
    );

    // One recorded outside the modules folder is never deleted.
    let outside = area.0.join("elsewhere");
    std::fs::create_dir_all(outside.join("objects")).unwrap();
    git(
        &parent,
        &["config", "submodule.lib/a.gitdir", root(&outside)],
    );
    let refused = ctrlgit_core::ops::submodule_clone_dir(root(&parent), "lib/a").unwrap_err();
    assert!(refused.to_string().contains("modules folder"), "{refused}");
    assert!(delete_submodule(root(&parent), "lib/a", "lib/a", true).is_err());
    assert!(outside.join("objects").is_dir());
    git(
        &parent,
        &["config", "submodule.lib/a.gitdir", ".git/modules/lib%2fa"],
    );

    delete_submodule(root(&parent), "lib/a", "lib/a", true).expect("delete");
    assert!(!clone.exists(), "the clone stays");
    assert!(!parent.join("lib/a").exists());
}

/// Code review 2026-11-21, point 8: *Move Submodule* made the folders above the new path, then
/// `git mv` refused: they stayed, empty. Only the ones made go, and only while empty.
#[test]
fn a_move_git_refuses_leaves_no_folder_it_made() {
    let f = Fixture::new("move_refused");
    std::fs::create_dir_all(f.parent.join("keep")).unwrap();
    // Not tracked: `git mv` refuses it.
    std::fs::create_dir_all(f.parent.join("loose")).unwrap();
    for to in ["new/deep/lib", "keep/a/b/lib"] {
        assert!(
            move_submodule(root(&f.parent), "loose", to).is_err(),
            "{to}"
        );
    }
    assert!(!f.parent.join("new").exists(), "new/deep is left empty");
    assert!(
        f.parent.join("keep").is_dir(),
        "a folder made before is kept"
    );
    assert!(!f.parent.join("keep/a").exists(), "keep/a/b is left empty");
    move_submodule(root(&f.parent), "deps/lib", "new/deep/lib").expect("move");
    assert!(f.parent.join("new/deep/lib/.git").exists());
}

/// Roadmap (minor points of 24/11): the submodule hides its untracked files
/// (`status.showUntrackedFiles=no`), which hides the untracked content of its nested submodules
/// from its `git status` too, so from the parent's. CtrlGit said "untracked content" there.
#[test]
fn a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too() {
    let area = TestArea::new("nested_untracked_hidden");
    let parent = parent_with_nested(&area);
    let sub = parent.join("mid");
    git(&sub, &["config", "status.showUntrackedFiles", "no"]);
    std::fs::write(sub.join("inner/new.txt"), "x").unwrap();

    assert_eq!(
        git(&parent, &["status", "--porcelain"]),
        "",
        "git says clean"
    );
    let ours = submodule_worktree_status(root(&parent), "mid", SubmoduleLook::All).unwrap();
    assert!(
        !ours.contains("inner"),
        "CtrlGit counts untracked content git does not: {ours:?}"
    );
    let tick = ctrlgit_core::git::parse::submodule_worktree_statuses(
        root(&parent),
        &[("mid".to_string(), SubmoduleLook::All)],
    );
    assert!(
        !tick
            .get("mid")
            .is_some_and(|status| status.contains("inner")),
        "the refresh tick counts it: {tick:?}"
    );
    // A tracked change there is still said, as git says it.
    std::fs::write(sub.join("inner/i.txt"), "changed\n").unwrap();
    let ours = submodule_worktree_status(root(&parent), "mid", SubmoduleLook::All).unwrap();
    assert!(ours.contains(" M inner"), "{ours:?}");
}

/// A repository of its own with one commit at `dir`.
fn repository_at(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    configure(dir);
    commit_file(dir, "own.txt", "own\n", "its own");
}

/// Roadmap (minor points of 24/11): an untracked repository inside the submodule was counted
/// among the untracked files the discard deletes, and `git clean -fd` keeps it: the discard
/// said done and it stayed. It is named as left now, before and after; the deletion, which
/// takes the folder, still counts it as lost.
#[test]
fn an_untracked_repository_inside_a_submodule_is_said_to_stay() {
    let area = TestArea::new("discard_untracked_repository");
    let parent = parent_with(&area, &["sub"]);
    let sub = parent.join("sub");
    repository_at(&sub.join("vendor"));
    std::fs::write(sub.join("notes.txt"), "mine\n").unwrap();

    assert_eq!(
        submodule_uncommitted(root(&parent), "sub").unwrap(),
        SubmoduleWorkLost {
            untracked: 2,
            // The repository of its own named as the folder it is.
            named: vec!["notes.txt".to_string(), "vendor/".to_string()],
            ..Default::default()
        },
        "the deletion loses both"
    );
    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert_eq!(
        shown.untracked,
        vec!["notes.txt".to_string()],
        "the repository is said to be deleted"
    );
    assert_eq!(shown.kept_repositories, vec!["vendor".to_string()]);

    let result = discard_submodule_changes(root(&parent), "sub", &shown, true);
    let Err(ctrlgit_core::AppError::PartlyDone(note)) = &result else {
        panic!("the discard says nothing of what stays: {result:?}");
    };
    assert!(note.contains("'vendor'"), "{note}");
    assert!(!sub.join("notes.txt").exists());
    assert!(sub.join("vendor/own.txt").exists(), "git clean keeps it");

    // Without deleting the untracked files, there is nothing to say of it.
    std::fs::write(sub.join("f.txt"), "edited\n").unwrap();
    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    discard_submodule_changes(root(&parent), "sub", &shown, false).expect("done in full");
}

/// Roadmap (phase 4 of the plan after review 2026-11-25): a repository deeper inside an untracked
/// folder of the submodule (`tools/vendor/` in a new `tools/`), which `git clean -fd` keeps and
/// exits 0, is named as left, as Discard of the folder in the parent names it (the preview finds
/// it since phase 5 of that plan).
#[test]
fn discard_submodule_changes_names_a_repository_deeper_in_an_untracked_folder() {
    let area = TestArea::new("discard_deeper_repository");
    let parent = parent_with(&area, &["sub"]);
    let sub = parent.join("sub");
    std::fs::create_dir_all(sub.join("tools")).unwrap();
    std::fs::write(sub.join("tools/run.sh"), "echo\n").unwrap();
    repository_at(&sub.join("tools/vendor"));

    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert_eq!(shown.kept_repositories, vec!["tools/vendor".to_string()]);
    let result = discard_submodule_changes(root(&parent), "sub", &shown, true);
    let Err(ctrlgit_core::AppError::PartlyDone(note)) = &result else {
        panic!("the discard says nothing of what stays: {result:?}");
    };
    assert!(note.contains("'tools/vendor'"), "{note}");
    assert!(!sub.join("tools/run.sh").exists());
    assert!(
        sub.join("tools/vendor/own.txt").exists(),
        "git clean keeps it"
    );
}

/// Roadmap (review 2026-11-25, phase 3): a repository added to the submodule's index (`git
/// add`, an embedded repository) goes out of the index with the discard, and its folder stays
/// as an untracked repository: the discard said done. It is named as left now.
#[test]
fn a_repository_added_to_a_submodules_index_is_said_to_stay_after_the_discard() {
    let area = TestArea::new("discard_added_repository");
    let parent = parent_with(&area, &["sub"]);
    let sub = parent.join("sub");
    repository_at(&sub.join("emb"));
    git(&sub, &["add", "emb"]);

    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert!(shown.changed.contains(&"emb".to_string()), "{shown:?}");
    assert_eq!(shown.kept_repositories, vec!["emb".to_string()]);
    let result = discard_submodule_changes(root(&parent), "sub", &shown, false);
    let Err(ctrlgit_core::AppError::PartlyDone(note)) = &result else {
        panic!("the discard says nothing of what stays: {result:?}");
    };
    assert!(note.contains("'emb'"), "{note}");
    assert_eq!(git(&sub, &["diff", "--cached", "--name-only"]), "");
    assert!(sub.join("emb/own.txt").exists());
}

/// Code review 2026-11-25, B21 (the rest): the refresh says which nested repositories have no
/// commit yet, from their files, for their row's menu: a branch with no ref. One whose branch
/// is only in `packed-refs`, or whose HEAD is detached, has one.
#[test]
fn the_refresh_finds_the_nested_repositories_without_a_commit() {
    let area = TestArea::new("nested_no_commit");
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    let fresh = parent.join("fresh");
    std::fs::create_dir_all(&fresh).unwrap();
    git(&fresh, &["init", "-q", "-b", "main"]);
    std::fs::write(fresh.join("todo.txt"), "todo\n").unwrap();
    let packed = parent.join("packed");
    repository_at(&packed);
    git(&packed, &["pack-refs", "--all"]);
    assert!(!packed.join(".git/refs/heads/main").exists());
    let detached = parent.join("detached");
    repository_at(&detached);
    git(&detached, &["checkout", "-q", "--detach"]);

    let (state, _) = full_state(&parent);
    let mut nested = state.working.nested_repositories.clone();
    nested.sort();
    assert_eq!(nested, ["detached/", "fresh/", "packed/"]);
    assert_eq!(state.working.nested_without_commit, ["fresh/"]);
}

/// Counter-review of phase 5: `.git/config` is shared by the worktrees. Deleting, in a linked
/// worktree, a submodule never checked out there keeps the settings the main checkout's
/// checked-out submodule needs (`git submodule status` would call it not initialized).
#[test]
fn deleting_a_submodule_in_a_worktree_keeps_the_settings_another_one_uses() {
    let f = Fixture::new("delete_settings_worktree");
    let wt = f.area.0.join("wt");
    git(
        &f.parent,
        &["worktree", "add", "-q", "-b", "side", root(&wt)],
    );
    assert!(!wt.join("deps/lib/.git").exists(), "not checked out there");
    let before = settings_of(&f.parent, &["--local"], "deps/lib");
    assert!(!before.is_empty());

    delete_submodule(root(&wt), "deps/lib", "deps/lib", false).expect("delete");

    assert_eq!(settings_of(&f.parent, &["--local"], "deps/lib"), before);
    assert!(
        !git(&f.parent, &["submodule", "status"]).starts_with('-'),
        "the main checkout's submodule is called not initialized"
    );
}

/// Counter-review of phase 5: with changes to `.gitmodules` not staged, `git submodule deinit -f`
/// emptied the folder and then `git rm` refused: the submodule stayed, its work gone. Refused
/// before anything is done.
#[test]
fn deleting_a_submodule_with_gitmodules_changes_not_staged_is_refused_first() {
    let f = Fixture::new("delete_gitmodules_unstaged");
    let gitmodules = std::fs::read_to_string(f.parent.join(".gitmodules")).unwrap();
    std::fs::write(
        f.parent.join(".gitmodules"),
        format!("{gitmodules}# note\n"),
    )
    .unwrap();
    std::fs::write(f.sub().join("mine.txt"), "work\n").unwrap();

    let refused = delete_submodule(root(&f.parent), "deps/lib", "deps/lib", false).unwrap_err();
    assert!(refused.to_string().contains(".gitmodules"), "{refused}");
    assert!(f.sub().join("mine.txt").exists(), "its work is gone");
    assert!(f.sub().join(".git").exists());
}

/// Plan after review 2026-11-25, phase 7 (*Sync URL* live, never tried with `file://` remotes):
/// a parent cloned from a `file://` URL whose `.gitmodules` gives a relative URL; a pull moves
/// the library and records a commit only the new place has. The difference is said with the URL
/// git will write, the update fails until the sync (git still fetches from the old place), and
/// after *Sync URL* the parent's setting and the submodule's remote are that URL and the update
/// brings the commit.
#[test]
fn sync_url_with_file_urls_lets_the_update_fetch_from_the_new_place() {
    let area = TestArea::new("sync_url_live");
    let a = &area.0;
    // `file:///C:/…` on Windows: with `\` git and `relative_url` resolve `../lib1.git` to
    // `file://C:\…/lib1.git`, which is no URL of the folder.
    let file_url = |name: &str| {
        let text = a.join(name).to_string_lossy().replace('\\', "/");
        if text.starts_with('/') {
            format!("file://{text}")
        } else {
            format!("file:///{text}")
        }
    };
    let seed = area.repo("lib-seed");
    std::fs::write(seed.join("lib.txt"), "one\n").unwrap();
    git(&seed, &["add", "lib.txt"]);
    git(&seed, &["commit", "-qm", "one"]);
    git(a, &["clone", "-q", "--bare", root(&seed), "lib1.git"]);
    std::fs::write(seed.join("lib.txt"), "two\n").unwrap();
    git(&seed, &["commit", "-qam", "two, only at the new place"]);
    let only_new = git(&seed, &["rev-parse", "HEAD"]).trim().to_string();
    git(a, &["clone", "-q", "--bare", root(&seed), "lib2.git"]);

    // The parent, published at a `file://` URL, its submodule at `../lib1.git`.
    git(a, &["init", "-q", "--bare", "-b", "main", "parent.git"]);
    let publisher = area.repo("publisher");
    git(
        &publisher,
        &["remote", "add", "origin", &file_url("parent.git")],
    );
    git(
        &publisher,
        &["submodule", "add", "-q", "../lib1.git", "deps/lib"],
    );
    git(&publisher, &["commit", "-qm", "lib"]);
    git(&publisher, &["push", "-q", "-u", "origin", "main"]);
    git(
        a,
        &[
            "clone",
            "-q",
            "--recurse-submodules",
            &file_url("parent.git"),
            "work",
        ],
    );
    let work = a.join("work");
    configure(&work);
    assert_eq!(only(detect_submodules(root(&work))).url_drift, None);
    assert_eq!(
        config_get(&work.join("deps/lib"), "remote.origin.url"),
        file_url("lib1.git")
    );

    // The library moves; the parent records a commit only the new place has.
    git(
        &publisher,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.deps/lib.url",
            "../lib2.git",
        ],
    );
    git(
        &publisher.join("deps/lib"),
        &["fetch", "-q", &file_url("lib2.git"), "main"],
    );
    git(&publisher.join("deps/lib"), &["checkout", "-q", &only_new]);
    git(&publisher, &["add", ".gitmodules", "deps/lib"]);
    git(&publisher, &["commit", "-qm", "the library moved"]);
    git(&publisher, &["push", "-q"]);
    git(
        &work,
        &["pull", "-q", "--no-rebase", "--no-recurse-submodules"],
    );

    let drift = only(detect_submodules(root(&work)))
        .url_drift
        .expect("said after the pull");
    assert_eq!(
        drift.declared,
        file_url("lib2.git"),
        "the URL git will write"
    );
    assert_eq!(
        drift.configured.as_deref(),
        Some(file_url("lib1.git").as_str())
    );
    let refused = ctrlgit_core::ops::update_submodules(root(&work), None, false)
        .expect_err("the old place lacks the commit");
    assert!(!refused.to_string().is_empty());

    ctrlgit_core::ops::sync_submodules(root(&work), Some(&["deps/lib".to_string()]), false)
        .expect("sync");
    assert_eq!(only(detect_submodules(root(&work))).url_drift, None);
    assert_eq!(
        config_get(&work, "submodule.deps/lib.url"),
        file_url("lib2.git")
    );
    assert_eq!(
        config_get(&work.join("deps/lib"), "remote.origin.url"),
        file_url("lib2.git")
    );
    ctrlgit_core::ops::update_submodules(root(&work), None, false).expect("updated");
    assert_eq!(
        git(&work.join("deps/lib"), &["rev-parse", "HEAD"]).trim(),
        only_new
    );
}

/// Code review 2026-11-26, A1: two submodules whose names nest (`a` and `a/b`, as a history that
/// removed `a/b` and added `a` leaves them; here declared side by side at `x` and `y`), only `a/b`
/// checked out, its clone at `.git/modules/a/b`. `a` has no clone of its own, but
/// `.git/modules/a` is a folder (it holds `b`): *Delete Submodule…* of `x` offered to delete "its
/// clone" and deleted `.git/modules/a`, the clone of `a/b` with its commits inside.
#[test]
fn deleting_the_clone_of_a_submodule_never_deletes_another_submodules_clone() {
    let area = TestArea::new("nested_names");
    let lib = area.repo("lib");
    commit_file(&lib, "f.txt", "v1\n", "lib v1");
    let lib_head = head(&lib);
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    std::fs::write(
        parent.join(".gitmodules"),
        format!(
            "[submodule \"a/b\"]\n\tpath = y\n\turl = {0}\n[submodule \"a\"]\n\tpath = x\n\turl = {0}\n",
            // With `/`: `\U` and the like in a Windows path are no escapes git knows in a
            // config file.
            root(&lib).replace('\\', "/")
        ),
    )
    .unwrap();
    for path in ["x", "y"] {
        git(
            &parent,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{lib_head},{path}"),
            ],
        );
    }
    git(&parent, &["add", ".gitmodules"]);
    git(&parent, &["commit", "-qm", "two submodules"]);
    git(&parent, &["submodule", "update", "--init", "-q", "--", "y"]);
    let y = parent.join("y");
    configure(&y);
    commit_file(&y, "f.txt", "mine\n", "only in the clone of a/b");
    assert!(parent.join(".git/modules/a/b/HEAD").is_file());

    // `a` has no clone: `.git/modules/a` is no Git directory, only the folder above `a/b`'s.
    assert_eq!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "a").expect("read"),
        None
    );
    delete_submodule(root(&parent), "x", "a", true).expect("delete 'a', which has no clone");
    assert!(
        parent.join(".git/modules/a/b/HEAD").is_file(),
        "the clone of submodule 'a/b' was deleted with 'a'"
    );
    // A name whose clone would be inside another's (`a/b/modules/c`, inside the clone of `a/b`):
    // refused, as git's validate_submodule_git_dir refuses it.
    std::fs::create_dir_all(parent.join(".git/modules/a/b/modules/c/objects")).unwrap();
    std::fs::create_dir_all(parent.join(".git/modules/a/b/modules/c/refs")).unwrap();
    std::fs::write(
        parent.join(".git/modules/a/b/modules/c/HEAD"),
        "ref: refs/heads/main\n",
    )
    .unwrap();
    assert!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "a/b/modules/c").is_err(),
        "a clone inside the clone of another submodule"
    );
    // And the clone of `a/b` holds that of another known name: refused too.
    git(
        &parent,
        &["config", "submodule.a/b/modules/c.url", root(&lib)],
    );
    assert!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "a/b").is_err(),
        "the clone of a/b holds the one git keeps for 'a/b/modules/c'"
    );
    // A clone whose name nobody knows any more, two levels inside another's folder.
    let fake_git_dir = |dir: &Path| {
        std::fs::create_dir_all(dir.join("objects")).unwrap();
        std::fs::create_dir_all(dir.join("refs")).unwrap();
        std::fs::write(dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    };
    fake_git_dir(&parent.join(".git/modules/z"));
    assert!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "z")
            .expect("a clone of its own")
            .is_some()
    );
    fake_git_dir(&parent.join(".git/modules/z/x/y"));
    assert!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "z").is_err(),
        "the clone of z holds another Git directory deeper inside"
    );
}

/// Code review 2026-11-26, B9: with `extensions.submodulePathConfig` a submodule with no
/// `submodule.<name>.gitdir` (never initialized, or after `git submodule deinit`, which takes the
/// setting out and keeps the clone) was said to have a clone "git does not know either", and the
/// clone kept by the deinit could not be deleted; git sets the setting again on the next `update
/// --init` and finds that clone (`modules/lib%2fa`).
#[test]
fn a_deinitialized_submodule_with_clone_paths_still_has_its_clone() {
    let area = TestArea::new("clone_paths_deinit");
    let Some(parent) = parent_with_clone_paths(&area) else {
        return;
    };
    let clone = parent.join(".git/modules/lib%2fa");
    git(&parent, &["submodule", "deinit", "-q", "-f", "--", "lib/a"]);
    assert!(clone.is_dir(), "git keeps the clone");
    let found = ctrlgit_core::ops::submodule_clone_dir(root(&parent), "lib/a");
    assert!(
        matches!(&found, Ok(Some(dir)) if dir.canonicalize().unwrap() == clone.canonicalize().unwrap()),
        "the clone git keeps and finds again is not offered: {found:?}"
    );
    // git finds that one again.
    git(&parent, &["submodule", "update", "--init", "-q"]);
    assert_eq!(
        git(&parent, &["config", "--get", "submodule.lib/a.gitdir"]).trim(),
        ".git/modules/lib%2fa"
    );
    git(&parent, &["submodule", "deinit", "-q", "-f", "--", "lib/a"]);
    // A name never initialized: no clone, and nothing to warn about.
    assert_eq!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "never/there").expect("read"),
        None
    );
    delete_submodule(root(&parent), "lib/a", "lib/a", true).expect("delete with its clone");
    assert!(!clone.exists(), "the clone stays");

    // A name git does not encode although it has a `/`: what follows its last `modules/` has
    // none (`c/modules/d` keeps `.git/modules/c/modules/d`, counter-review).
    let lib = area.0.join("lib");
    git(
        &parent,
        &[
            "submodule",
            "add",
            "-q",
            "--name",
            "c/modules/d",
            root(&lib),
            "cd",
        ],
    );
    let kept = parent.join(".git/modules/c/modules/d");
    assert!(kept.join("HEAD").is_file(), "git puts it there");
    git(&parent, &["submodule", "deinit", "-q", "-f", "--", "cd"]);
    assert_eq!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "c/modules/d")
            .expect("read")
            .map(|dir| dir.canonicalize().unwrap()),
        Some(kept.canonicalize().unwrap())
    );

    // A `.git` folder inside a submodule whose `gitdir` is not set: git's deinit refuses to
    // move it, so nothing is said to go anywhere.
    git(&parent, &["clone", "-q", root(&lib), "inner"]);
    git(&parent, &["submodule", "add", "-q", root(&lib), "inner"]);
    git(&parent, &["config", "--unset", "submodule.inner.gitdir"]);
    let refused = ctrlgit_core::ops::submodule_clone_to_delete(root(&parent), "inner", "inner")
        .expect_err("git refuses the deinit");
    assert!(refused.to_string().contains("gitdir"), "{refused}");
}

/// Code review 2026-11-26, B10: the settings of a submodule were kept while another worktree
/// had it checked out, looked for at the same path only: a branch that moved it (*Move
/// Submodule* keeps its name), checked out in a linked worktree, deleted it there (not checked
/// out) and took the settings of the main checkout's submodule, at its old path, out of the
/// shared `.git/config`.
#[test]
fn deleting_a_moved_submodule_in_a_worktree_keeps_the_main_checkouts_settings() {
    let f = Fixture::new("moved_in_worktree");
    git(&f.parent, &["checkout", "-q", "-b", "feature"]);
    std::fs::create_dir_all(f.parent.join("third")).unwrap();
    git(&f.parent, &["mv", "deps/lib", "third/lib"]);
    git(&f.parent, &["commit", "-qm", "moved"]);
    git(&f.parent, &["checkout", "-q", "main"]);
    if f.parent.join("third").exists() {
        std::fs::remove_dir_all(f.parent.join("third")).unwrap();
    }
    git(&f.parent, &["submodule", "update", "-q"]);
    assert!(f.sub().join(".git").exists());
    let wt = f.area.0.join("wt");
    git(&f.parent, &["worktree", "add", "-q", root(&wt), "feature"]);
    let url_before = git(&f.parent, &["config", "--get", "submodule.deps/lib.url"]);

    delete_submodule(root(&wt), "third/lib", "deps/lib", false).expect("delete");

    let url_after = common::git()
        .args(["config", "--get", "submodule.deps/lib.url"])
        .current_dir(&f.parent)
        .output()
        .expect("start git");
    assert_eq!(
        String::from_utf8_lossy(&url_after.stdout),
        url_before,
        "the main checkout's submodule lost its settings"
    );
}

/// Code review 2026-11-26, B6: a submodule whose `.git` is a folder inside it (one added from a
/// repository already there): `git submodule deinit -f` moves that folder to
/// `.git/modules/<name>` (absorbgitdirs), with the whole history. *Also delete its clone* deletes
/// it there; without it git keeps it, as for any clone.
#[test]
fn deleting_a_submodule_with_its_git_folder_inside_keeps_its_history_in_the_git_directory() {
    let area = TestArea::new("delete_unabsorbed");
    let origin = area.repo("origin");
    commit_file(&origin, "a.txt", "a\n", "a");
    for (name, remove_clone) in [("kept", false), ("deleted", true)] {
        let parent = area.repo(&format!("parent_{name}"));
        commit_file(&parent, "p.txt", "p\n", "p");
        git(&parent, &["clone", "-q", root(&origin), "nested"]);
        let nested = parent.join("nested");
        configure(&nested);
        commit_file(&nested, "b.txt", "b\n", "only here");
        git(
            &parent,
            &["submodule", "add", "-q", root(&origin), "nested"],
        );
        git(&parent, &["commit", "-qm", "add nested"]);
        assert!(nested.join(".git").is_dir());

        delete_submodule(root(&parent), "nested", "nested", remove_clone).expect("delete");
        let history = parent.join(".git/modules/nested");
        assert_eq!(
            history.join("HEAD").is_file(),
            !remove_clone,
            "{name}: the history git moved to {}",
            history.display()
        );
        assert!(!nested.exists() || std::fs::read_dir(&nested).unwrap().next().is_none());
    }
}

/// Code review 2026-11-26, B6: what the dialog reads for a submodule whose `.git` is a folder
/// inside it: the folder `deinit -f` moves it to, said as such; refused when that folder is
/// there already (git's deinit then refuses, and nothing is deleted).
#[test]
fn the_history_of_a_git_folder_inside_a_submodule_is_said_where_it_goes() {
    let area = TestArea::new("absorbed_read");
    let origin = area.repo("origin");
    commit_file(&origin, "a.txt", "a\n", "a");
    let parent = area.repo("parent");
    commit_file(&parent, "p.txt", "p\n", "p");
    git(&parent, &["clone", "-q", root(&origin), "nested"]);
    git(
        &parent,
        &["submodule", "add", "-q", root(&origin), "nested"],
    );
    git(&parent, &["commit", "-qm", "add nested"]);
    // What `submodule_clone_dir` reads: no clone yet.
    assert_eq!(
        ctrlgit_core::ops::submodule_clone_dir(root(&parent), "nested").expect("read"),
        None
    );
    let read = ctrlgit_core::ops::submodule_clone_to_delete(root(&parent), "nested", "nested")
        .expect("read")
        .expect("its history goes there");
    assert!(read.moved_there);
    assert!(read.dir.ends_with(".git/modules/nested"), "{read:?}");
    std::fs::create_dir_all(parent.join(".git/modules/nested")).unwrap();
    std::fs::write(parent.join(".git/modules/nested/old"), "old\n").unwrap();
    let refused = ctrlgit_core::ops::submodule_clone_to_delete(root(&parent), "nested", "nested")
        .expect_err("the folder is there already");
    assert!(refused.to_string().contains("there already"), "{refused}");
}

/// Code review 2026-11-26, M9: an untracked file where the recorded commit has a file. Kept,
/// the discard is refused before a file is touched; deleted, the HEAD goes back. An error after
/// files were discarded says what was done.
#[test]
fn a_discard_with_an_untracked_file_in_the_way_does_all_or_nothing() {
    let f = Fixture::new("untracked_in_the_way");
    commit_file(&f.source, "extra.txt", "theirs\n", "extra");
    let sub = f.sub();
    git(&sub, &["fetch", "-q", "origin"]);
    git(&sub, &["checkout", "-q", "origin/main"]);
    let recorded = head(&sub);
    git(&f.parent, &["add", "deps/lib"]);
    git(&f.parent, &["commit", "-qm", "lib with extra"]);
    git(&sub, &["checkout", "-q", &f.first]);
    std::fs::write(sub.join("lib.txt"), "my edit\n").unwrap();
    std::fs::write(sub.join("extra.txt"), "mine\n").unwrap();
    std::fs::write(sub.join("other.txt"), "not in the way\n").unwrap();

    let shown = submodule_discard_preview(root(&f.parent), "deps/lib").expect("preview");
    assert_eq!(shown.in_the_way, vec!["extra.txt".to_string()]);
    assert!(
        shown
            .untracked_in_the_way("deps/lib", false)
            .is_some_and(|why| why.contains("'extra.txt'"))
    );
    assert_eq!(shown.untracked_in_the_way("deps/lib", true), None);
    let refused =
        discard_submodule_changes(root(&f.parent), "deps/lib", &shown, false).expect_err("refused");
    assert!(
        refused.to_string().starts_with("Nothing was discarded"),
        "{refused}"
    );
    assert_eq!(
        std::fs::read_to_string(sub.join("lib.txt")).unwrap(),
        "my edit\n"
    );
    discard_submodule_changes(root(&f.parent), "deps/lib", &shown, true).expect("discard");
    assert_eq!(head(&sub), recorded);
    assert_eq!(
        std::fs::read_to_string(sub.join("extra.txt")).unwrap(),
        "theirs\n"
    );

    // The recorded commit gone from the submodule's clone and from its URL: what going back
    // would write over can't be read, so the discard is refused before it touches anything, and
    // says to fetch first (Matteo, 2026-12-02; it used to discard the changed file, then fail).
    commit_file(&f.source, "later.txt", "later\n", "later");
    git(&sub, &["fetch", "-q", "origin"]);
    git(&sub, &["checkout", "-q", "origin/main"]);
    git(&f.parent, &["add", "deps/lib"]);
    git(&f.parent, &["commit", "-qm", "lib later"]);
    git(&sub, &["checkout", "-q", &f.first]);
    git(&sub, &["reset", "-q", "--hard", &f.first]);
    git(
        &sub,
        &["remote", "set-url", "origin", "/nonexistent/lib.git"],
    );
    git(
        &f.parent,
        &["config", "submodule.deps/lib.url", "/nonexistent/lib.git"],
    );
    git(&sub, &["update-ref", "-d", "refs/remotes/origin/main"]);
    git(&sub, &["reflog", "expire", "--expire=now", "--all"]);
    git(&sub, &["gc", "-q", "--prune=now"]);
    std::fs::write(sub.join("lib.txt"), "edit again\n").unwrap();
    // An untracked file beside it: what is in the way of a commit not fetched yet is not known
    // before it is fetched, and the preview is read all the same (counter-review).
    std::fs::write(sub.join("loose.txt"), "mine\n").unwrap();
    let shown = submodule_discard_preview(root(&f.parent), "deps/lib")
        .expect("a preview with the recorded commit not fetched");
    assert!(shown.in_the_way.is_empty(), "{shown:?}");
    assert!(shown.target_missing, "{shown:?}");
    assert!(
        shown
            .refusal
            .as_deref()
            .is_some_and(|refusal| refusal.contains("Fetch")),
        "{shown:?}"
    );
    let error = discard_submodule_changes(root(&f.parent), "deps/lib", &shown, false)
        .expect_err("refused until fetched");
    assert!(
        matches!(&error, ctrlgit_core::AppError::Refused(message) if message.contains("not in it yet")),
        "{error:?}"
    );
    assert_eq!(
        std::fs::read_to_string(sub.join("lib.txt")).unwrap(),
        "edit again\n"
    );
    assert!(sub.join("loose.txt").is_file(), "kept, as asked");
}

/// Code review 2026-11-26, merge of wave 1, U3: the guard of phase 2 kept a broken repository
/// among the submodule's untracked files out of the clean (`DiscardedIn.kept_out`), and Discard
/// Submodule Changes dropped that answer and said the discard went through. Now it names it; and
/// since the restructuring's phase 2 its confirmation no longer lists the files of that
/// repository, which the discard keeps (roadmap, step 1, *Resta*), but names the repository.
#[test]
fn discard_submodule_changes_names_a_broken_repository_the_guard_kept() {
    let f = Fixture::new("broken_in_sub");
    let sub = f.sub();
    let broken = sub.join("junk");
    std::fs::create_dir_all(broken.join(".git/objects/aa")).unwrap();
    std::fs::create_dir_all(broken.join(".git/refs/heads")).unwrap();
    std::fs::write(broken.join(".git/objects/aa/object"), "object").unwrap();
    std::fs::write(broken.join("work.txt"), "work\n").unwrap();
    std::fs::write(sub.join("scratch.txt"), "scratch\n").unwrap();
    let shown = submodule_discard_preview(root(&f.parent), "deps/lib").unwrap();
    assert_eq!(
        shown.untracked,
        vec!["scratch.txt".to_string()],
        "{shown:?}"
    );
    assert_eq!(shown.broken, vec!["junk/".to_string()], "{shown:?}");
    let note = ctrlgit_core::ops::kept_git_would_delete_note("deps/lib", &shown).unwrap();
    assert!(note.contains("'deps/lib/junk/'"), "{note}");
    // The preview of the guard says the same: kept, none of its files lost.
    let read = ctrlgit_core::ops::working_tree_preview(
        root(&f.parent),
        &ctrlgit_core::ops::WorkingTreeAction::DiscardSubmodule {
            path: "deps/lib".to_string(),
            remove_untracked: true,
        },
    )
    .unwrap();
    assert_eq!(
        read.lost,
        vec!["deps/lib/scratch.txt".to_string()],
        "{read:?}"
    );
    assert!(
        read.kept_for(ctrlgit_core::ops::KeptWhy::BrokenRepository)
            .contains(&"deps/lib/junk/"),
        "{read:?}"
    );

    let result = discard_submodule_changes(root(&f.parent), "deps/lib", &shown, true);

    assert!(
        broken.join("work.txt").is_file(),
        "the guard did not keep it"
    );
    assert!(!sub.join("scratch.txt").exists(), "the rest is discarded");
    match result {
        Err(ctrlgit_core::AppError::PartlyDone(message)) => assert!(
            message.contains("'deps/lib/junk/' stayed") && message.contains("cannot open"),
            "{message}"
        ),
        other => panic!("the discard said it went through: {other:?}"),
    }
}

/// Code review 2026-11-26, merge of wave 1, U5: `git submodule deinit -f` deletes the
/// submodule's ignored files and its files marked *Assume Unchanged* with their changes, which no
/// status lists; the confirmation of *Delete Submodule…* counts them, in a nested submodule too.
#[test]
fn deleting_a_submodule_counts_its_ignored_and_assume_unchanged_files() {
    let area = TestArea::new("delete_unlisted");
    let parent = parent_with_nested(&area);
    let mid = parent.join("mid");
    let exclude = git(&mid, &["rev-parse", "--git-path", "info/exclude"]);
    let exclude = mid.join(exclude.trim());
    std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::fs::write(&exclude, "build/\n*.log\n").unwrap();
    std::fs::create_dir_all(mid.join("build")).unwrap();
    std::fs::write(mid.join("build/out.bin"), "out").unwrap();
    std::fs::write(mid.join("run.log"), "log").unwrap();
    configure(&mid);
    git(&mid, &["update-index", "--assume-unchanged", "m.txt"]);
    std::fs::write(mid.join("m.txt"), "my local change\n").unwrap();
    let inner = mid.join("inner");
    configure(&inner);
    git(&inner, &["update-index", "--assume-unchanged", "i.txt"]);
    std::fs::write(inner.join("i.txt"), "mine too\n").unwrap();
    // No list shows any of it.
    assert_eq!(git(&mid, &["status", "--porcelain"]), "");

    let lost = submodule_uncommitted(root(&parent), "mid").unwrap();

    assert_eq!(
        lost,
        SubmoduleWorkLost {
            changed: 0,
            untracked: 0,
            // The files first: a `.env` is the user's, a build's folder is not.
            ignored: vec!["run.log".into(), "build/".into()],
            assumed: vec!["m.txt".into(), "inner/i.txt".into()],
            ..Default::default()
        }
    );
    assert!(lost.any());
    // What git does: `deinit -f` deletes them.
    delete_submodule(root(&parent), "mid", "mid", false).expect("delete");
    assert!(!mid.join("run.log").exists() && !mid.join("m.txt").exists());
}

/// Counter-review of phase 5b: `git submodule deinit -f` moves only the submodule's own `.git`
/// folder into the Git directory; a submodule nested in it whose `.git` is a folder (added from a
/// repository already there) lost its history with the working tree, and nothing said it would.
/// `git submodule absorbgitdirs` first keeps it, for *Delete Submodule…* and *Deinitialize*.
#[test]
fn deleting_a_submodule_keeps_the_history_of_a_nested_one_with_its_git_folder_inside() {
    for delete in [true, false] {
        let area = TestArea::new(if delete {
            "nested_git_delete"
        } else {
            "nested_git_deinit"
        });
        let lib = area.repo("lib");
        commit_file(&lib, "l.txt", "l\n", "lib");
        let parent = area.repo("parent");
        commit_file(&parent, "root.txt", "root\n", "root");
        git(&parent, &["submodule", "add", "-q", root(&lib), "lib"]);
        git(&parent, &["commit", "-qm", "lib"]);
        let sub = parent.join("lib");
        configure(&sub);
        let inner = sub.join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        git(&inner, &["init", "-q", "-b", "main"]);
        configure(&inner);
        commit_file(&inner, "precious.txt", "only here\n", "the only copy");
        let commit = head(&inner);
        git(&sub, &["submodule", "add", "-q", "./inner", "inner"]);
        git(&sub, &["commit", "-qm", "inner"]);
        git(&parent, &["add", "lib"]);
        git(&parent, &["commit", "-qm", "lib with inner"]);
        assert!(inner.join(".git").is_dir());

        if delete {
            delete_submodule(root(&parent), "lib", "lib", false).expect("delete");
        } else {
            ctrlgit_core::ops::deinit_submodule(root(&parent), "lib", true).expect("deinit");
        }

        let clone = parent.join(".git/modules/lib/modules/inner");
        // Its `core.worktree` names the folder deleted: read as a Git directory alone.
        let found = common::git()
            .arg(format!("--git-dir={}", clone.display()))
            .arg(format!("--work-tree={}", parent.display()))
            .args(["cat-file", "-e", &format!("{commit}^{{commit}}")])
            .current_dir(&parent)
            .output()
            .map(|output| output.status.success());
        assert!(
            matches!(found, Ok(true)),
            "the nested submodule's only commit is gone (delete {delete})"
        );
    }
}

/// A submodule checked out at the commit before the one its parent records, where going back
/// writes over the user's ignored files: its HEAD has the tracked folder `a/` (with the ignored
/// `a/junk.log` in it) where the recorded commit has the file `a`, and the recorded commit has a
/// `cfg` where the user keeps an ignored one. The parent at `parent/`, the submodule at
/// `parent/sub` (code review 2026-12-01, C3).
fn submodule_going_back_over_ignored_files(area: &TestArea) -> PathBuf {
    let source = area.repo("source");
    commit_file(&source, ".gitignore", "*.log\ncfg\n", "ignore");
    std::fs::create_dir_all(source.join("a")).unwrap();
    commit_file(&source, "a/1.txt", "tracked in the folder\n", "a folder");
    git(&source, &["rm", "-q", "-r", "a"]);
    std::fs::write(source.join("a"), "the recorded commit's file a\n").unwrap();
    std::fs::write(source.join("cfg"), "the recorded commit's cfg\n").unwrap();
    git(&source, &["add", "a"]);
    git(&source, &["add", "-f", "cfg"]);
    git(&source, &["commit", "-qm", "a is a file, cfg tracked"]);
    let parent = area.repo("parent");
    commit_file(&parent, "readme.txt", "parent\n", "parent");
    git(&parent, &["submodule", "add", "-q", root(&source), "sub"]);
    git(&parent, &["commit", "-qm", "sub"]);
    let sub = parent.join("sub");
    configure(&sub);
    git(&sub, &["checkout", "-q", "HEAD~1"]);
    std::fs::write(sub.join("a/junk.log"), "the user's log, ignored\n").unwrap();
    std::fs::write(sub.join("cfg"), "the user's own cfg\n").unwrap();
    parent
}

/// C3 with the bin off: the preview the dialog renders from names the ignored files going back
/// writes over, the guard's preview names them as lost (one inside a folder the recorded commit
/// has a file at too), a new one saved after the question stops the discard, and git then
/// deletes or writes over them as said.
#[test]
fn discarding_a_submodule_names_the_ignored_files_going_back_writes_over() {
    let area = TestArea::new("discard_ignored_written_over");
    let parent = submodule_going_back_over_ignored_files(&area);
    let sub = parent.join("sub");
    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert!(shown.moves_head());
    assert!(
        shown.changed.is_empty() && shown.untracked.is_empty(),
        "{shown:?}"
    );
    assert_eq!(shown.ignored_written_over, ["a/junk.log", "cfg"]);
    let read = ctrlgit_core::ops::working_tree_preview(
        root(&parent),
        &ctrlgit_core::ops::WorkingTreeAction::DiscardSubmodule {
            path: "sub".to_string(),
            remove_untracked: false,
        },
    )
    .unwrap();
    assert!(read.loses("sub/a/junk.log"), "{read:?}");
    assert!(read.loses("sub/cfg"), "{read:?}");
    assert!(read.to_trash.is_empty(), "the bin is off: {read:?}");

    // One more saved after the question: not what it said, nothing is done.
    std::fs::write(sub.join("a/more.log"), "saved since\n").unwrap();
    let refused = discard_submodule_changes(root(&parent), "sub", &shown, false);
    assert!(
        matches!(&refused, Err(ctrlgit_core::error::AppError::Refused(why)) if why.contains("changed since")),
        "{refused:?}"
    );
    assert!(sub.join("a/more.log").exists());
    assert_eq!(
        std::fs::read_to_string(sub.join("cfg")).unwrap(),
        "the user's own cfg\n"
    );

    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert_eq!(
        shown.ignored_written_over,
        ["a/junk.log", "a/more.log", "cfg"]
    );
    discard_submodule_changes(root(&parent), "sub", &shown, false).expect("discard");
    assert!(sub.join("a").is_file());
    assert_eq!(
        std::fs::read_to_string(sub.join("cfg")).unwrap(),
        "the recorded commit's cfg\n"
    );
}

/// A repository `top` cloned without `--recurse-submodules` from one recording the submodule
/// `lib`: `lib/` is the empty folder git leaves for it.
fn clone_with_a_submodule_not_checked_out(area: &TestArea) -> PathBuf {
    let lib = area.repo("lib-origin");
    commit_file(&lib, "lib.c", "int lib;\n", "lib");
    let origin = area.repo("origin");
    commit_file(&origin, "a.txt", "a\n", "a");
    git(&origin, &["submodule", "add", "-q", root(&lib), "lib"]);
    git(&origin, &["commit", "-qm", "lib"]);
    git(&area.0, &["clone", "-q", root(&origin), "top"]);
    let top = area.0.join("top");
    configure(&top);
    assert!(top.join("lib").is_dir() && !top.join("lib/.git").exists());
    top
}

/// C4 with the bin off: the files the user put in the folder of a submodule that is not checked
/// out (no list shows them) are named by *Delete This Submodule…*'s read and by `deinit`'s
/// preview, which says too that git refuses `deinit` without `--force`; `git rm -f` and `deinit
/// -f` then delete them, as said.
#[test]
fn the_files_in_the_folder_of_a_submodule_not_checked_out_are_named_before_they_go() {
    let area = TestArea::new("not_checked_out_files");
    let top = clone_with_a_submodule_not_checked_out(&area);
    // Its empty folder loses nothing.
    let lost = submodule_uncommitted(root(&top), "lib").unwrap();
    assert!(!lost.any(), "{lost:?}");

    std::fs::write(top.join("lib/notes.txt"), "mine, in no commit\n").unwrap();
    std::fs::create_dir_all(top.join("lib/src")).unwrap();
    std::fs::write(top.join("lib/src/copied.c"), "copied by hand\n").unwrap();
    let lost = submodule_uncommitted(root(&top), "lib").unwrap();
    assert!(lost.any());
    assert_eq!(lost.not_checked_out, ["lib/notes.txt", "lib/src/"]);

    let deinit = |force| {
        ctrlgit_core::ops::working_tree_preview(
            root(&top),
            &ctrlgit_core::ops::WorkingTreeAction::Deinit {
                path: "lib".to_string(),
                force,
            },
        )
        .unwrap()
    };
    let forced = deinit(true);
    assert_eq!(forced.refusal, None);
    assert!(
        forced.loses("lib/notes.txt") && forced.loses("lib/src/copied.c"),
        "{forced:?}"
    );
    assert!(forced.to_trash.is_empty(), "the bin is off: {forced:?}");
    let plain = deinit(false);
    assert!(
        plain
            .refusal
            .as_deref()
            .is_some_and(|why| why.contains("--force")),
        "{plain:?}"
    );
    assert!(ctrlgit_core::ops::deinit_submodule(root(&top), "lib", false).is_err());
    assert!(top.join("lib/notes.txt").exists(), "git refused, as said");

    delete_submodule(root(&top), "lib", "lib", false).expect("delete");
    assert!(
        !top.join("lib").exists(),
        "the folder went, with what was named"
    );
}

/// C3 on Windows and macOS (`core.ignorecase=true`, set here by hand): the recorded commit's
/// `Config.json` is written over the user's ignored `config.json` there, which the question
/// names (counter-review of code review 2026-12-01, phase 2).
#[test]
fn the_ignored_file_written_over_is_named_without_case_where_git_ignores_it() {
    let area = TestArea::new("ignored_written_over_icase");
    let source = area.repo("source");
    commit_file(&source, ".gitignore", "*.json\n", "ignore");
    std::fs::write(source.join("Config.json"), "the commit's\n").unwrap();
    git(&source, &["add", "-f", "Config.json"]);
    git(&source, &["commit", "-qm", "Config.json tracked"]);
    let parent = area.repo("parent");
    commit_file(&parent, "readme.txt", "parent\n", "parent");
    git(&parent, &["submodule", "add", "-q", root(&source), "sub"]);
    git(&parent, &["commit", "-qm", "sub"]);
    let sub = parent.join("sub");
    configure(&sub);
    // A clone on Windows and macOS sets `core.ignorecase=true` by itself: off first, as on Linux.
    git(&sub, &["config", "core.ignorecase", "false"]);
    git(&sub, &["checkout", "-q", "HEAD~1"]);
    std::fs::write(sub.join("config.json"), "the user's\n").unwrap();
    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert!(shown.ignored_written_over.is_empty(), "{shown:?}");
    git(&sub, &["config", "core.ignorecase", "true"]);
    let shown = submodule_discard_preview(root(&parent), "sub").unwrap();
    assert_eq!(shown.ignored_written_over, ["config.json"]);
}

/// C2 of code review 2026-12-01b: a submodule deinitialized keeps its clone in `.git/modules`,
/// and `git submodule update` then checks it out into its folder with `checkout -f`, writing the
/// recorded commit's `lib.txt` over the user's file of that name with no word. Every update
/// CtrlGit runs (*Initialize* and *Initialize and Open This Submodule*, *Update All*, *Update
/// from Its Remote Branch*, the update after a checkout) refuses a folder that holds anything,
/// before git runs, naming what is there (Matteo, 2026-12-01: refuse, with or without the clone).
#[test]
fn an_update_never_checks_a_submodule_out_over_files_in_its_folder() {
    let f = Fixture::new("update_over_files");
    let parent = root(&f.parent);
    ctrlgit_core::ops::deinit_submodule(parent, "deps/lib", true).expect("deinit");
    assert!(!f.sub().join(".git").exists());
    assert!(
        ctrlgit_core::ops::submodule_clone_dir(parent, "deps/lib")
            .unwrap()
            .is_some(),
        "the clone is kept"
    );
    std::fs::write(f.sub().join("lib.txt"), "MY OWN lib.txt, never committed\n").unwrap();
    std::fs::write(f.sub().join("notes.txt"), "mine\n").unwrap();
    let mine = || {
        assert_eq!(
            std::fs::read_to_string(f.sub().join("lib.txt")).unwrap(),
            "MY OWN lib.txt, never committed\n"
        );
        assert_eq!(
            std::fs::read_to_string(f.sub().join("notes.txt")).unwrap(),
            "mine\n"
        );
        assert!(!f.sub().join(".git").exists(), "not checked out");
    };
    let refused = |what: &str, done: ctrlgit_core::AppResult<Option<String>>| {
        let Err(ctrlgit_core::AppError::Refused(why)) = &done else {
            panic!("{what}: {done:?}");
        };
        assert!(
            why.contains("'deps/lib/lib.txt'") && why.contains("'deps/lib/notes.txt'"),
            "{what}: {why}"
        );
        assert!(why.starts_with("Nothing was updated"), "{what}: {why}");
        mine();
    };
    let path = ["deps/lib".to_string()];
    refused("Initialize", update_submodules(parent, Some(&path), true));
    refused("Update All", update_submodules(parent, None, true));
    refused(
        "from its remote",
        ctrlgit_core::ops::update_submodule_from_remote(parent, "deps/lib", false),
    );
    // Deinitialized, git's update after a checkout skips it: nothing to refuse.
    ctrlgit_core::ops::update_submodules_after_checkout(parent, true).expect("skipped");
    mine();
    // Initialized again (`git submodule init`), the update after a checkout would take it.
    git(&f.parent, &["submodule", "init", "-q", "--", "deps/lib"]);
    refused(
        "after a checkout",
        ctrlgit_core::ops::update_submodules_after_checkout(parent, true),
    );

    // Its folder emptied, it is checked out as before.
    std::fs::remove_file(f.sub().join("lib.txt")).unwrap();
    std::fs::remove_file(f.sub().join("notes.txt")).unwrap();
    update_submodules(parent, Some(&path), true).expect("initialize");
    assert_eq!(
        std::fs::read_to_string(f.sub().join("lib.txt")).unwrap(),
        "v1\n"
    );
}

/// C2, the other ways: without its clone (a clone made without `--recurse-submodules`) the
/// refusal is CtrlGit's too, before git refuses in its own words; `submodule.<name>.active=false`
/// does not keep `--init` away (it sets it back to `true`), so it refuses all the same; a
/// submodule nested in one checked out is looked at with a recursive update.
#[test]
fn an_update_refuses_files_without_a_clone_and_looks_only_where_git_goes() {
    let area = TestArea::new("update_over_files_no_clone");
    let top = clone_with_a_submodule_not_checked_out(&area);
    std::fs::write(top.join("lib/lib.c"), "mine\n").unwrap();
    let done = update_submodules(root(&top), None, true);
    assert!(
        matches!(&done, Err(ctrlgit_core::AppError::Refused(why)) if why.contains("'lib/lib.c'")),
        "{done:?}"
    );
    assert_eq!(
        std::fs::read_to_string(top.join("lib/lib.c")).unwrap(),
        "mine\n"
    );
    git(&top, &["config", "submodule.lib.active", "false"]);
    let done = update_submodules(root(&top), None, true);
    assert!(
        matches!(&done, Err(ctrlgit_core::AppError::Refused(why)) if why.contains("'lib/lib.c'")),
        "{done:?}"
    );

    // Nested: `outer` checked out, its `inner` deinitialized with a file of the user's there.
    let inner = area.repo("inner-origin");
    commit_file(&inner, "in.txt", "inner\n", "inner");
    let outer = area.repo("outer-origin");
    commit_file(&outer, "out.txt", "outer\n", "outer");
    git(&outer, &["submodule", "add", "-q", root(&inner), "inner"]);
    git(&outer, &["commit", "-qm", "inner"]);
    let parent = area.repo("parent");
    commit_file(&parent, "p.txt", "p\n", "p");
    git(&parent, &["submodule", "add", "-q", root(&outer), "outer"]);
    git(&parent, &["commit", "-qm", "outer"]);
    git(
        &parent,
        &["submodule", "update", "--init", "--recursive", "-q"],
    );
    let nested = parent.join("outer");
    git(&nested, &["submodule", "deinit", "-q", "--", "inner"]);
    std::fs::write(nested.join("inner/in.txt"), "mine\n").unwrap();
    let done = update_submodules(root(&parent), None, true);
    assert!(
        matches!(&done, Err(ctrlgit_core::AppError::Refused(why)) if why.contains("'outer/inner/in.txt'")),
        "{done:?}"
    );
    update_submodules(root(&parent), None, false).expect("not recursive: inner is not reached");
    assert_eq!(
        std::fs::read_to_string(nested.join("inner/in.txt")).unwrap(),
        "mine\n"
    );
}

/// Counter-review of code review 2026-12-01b, C2: `git submodule update --recursive` checks a
/// submodule out at its recorded commit first, then goes through that commit's gitlinks: a
/// nested submodule only the recorded commit has (deinitialized there, its clone kept) is checked
/// out over a file of the user's in its folder. And a `.gitmodules` deleted from the disk does
/// not stop git, which reads it from the index: the submodule is still updated. Both refused.
#[test]
fn a_recursive_update_looks_at_the_submodules_of_the_commit_it_checks_out_first() {
    let area = TestArea::new("update_nested_moved");
    let inner = area.repo("inner");
    commit_file(&inner, "a.txt", "fromB\n", "b1");
    let outer = area.repo("outer");
    commit_file(&outer, "x.txt", "a\n", "x0");
    git(&outer, &["submodule", "add", "-q", root(&inner), "b"]);
    git(&outer, &["commit", "-qm", "with b"]);
    let with_b = head(&outer);
    git(&outer, &["rm", "-q", "b"]);
    git(&outer, &["commit", "-qm", "without b"]);
    let without_b = head(&outer);
    git(&outer, &["revert", "--no-edit", "HEAD"]);
    let recorded = head(&outer);
    let parent = area.repo("parent");
    commit_file(&parent, "p.txt", "p\n", "p");
    git(&parent, &["submodule", "add", "-q", root(&outer), "a"]);
    git(&parent, &["commit", "-qm", "a"]);
    let a = parent.join("a");
    configure(&a);
    git(&a, &["checkout", "-q", &with_b]);
    git(&a, &["submodule", "update", "--init", "-q"]);
    git(&a, &["submodule", "deinit", "-q", "--", "b"]);
    git(&a, &["checkout", "-q", &without_b]);
    std::fs::create_dir_all(a.join("b")).unwrap();
    std::fs::write(a.join("b/a.txt"), "MINE\n").unwrap();
    assert_ne!(head(&a), recorded);
    let done = update_submodules(root(&parent), None, true);
    assert!(
        matches!(&done, Err(ctrlgit_core::AppError::Refused(why)) if why.contains("'a/b/a.txt'")),
        "{done:?}"
    );
    assert_eq!(
        std::fs::read_to_string(a.join("b/a.txt")).unwrap(),
        "MINE\n"
    );

    // `.gitmodules` gone from the disk of the submodule at its recorded commit: git still
    // updates its submodule from the index's.
    git(&a, &["checkout", "-q", &recorded]);
    std::fs::remove_file(a.join(".gitmodules")).unwrap();
    let done = update_submodules(root(&parent), None, true);
    assert!(
        matches!(&done, Err(ctrlgit_core::AppError::Refused(why)) if why.contains("'a/b/a.txt'")),
        "{done:?}"
    );
    assert_eq!(
        std::fs::read_to_string(a.join("b/a.txt")).unwrap(),
        "MINE\n"
    );
}

/// The targeted review of 0.33, I2: a clone made where a committed file `f` stood is listed
/// ` T f` (git's own status), and `git add f` records its commit with no `.gitmodules`, as for a
/// nested repository. The refresh names it, so that a Stage covering it asks first; leaving it
/// out stages the rest and records nothing for it, embedding it records the commit as git does.
/// Not a symbolic link where a file was, nor a file where a link was.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_stage__a_clone_where_a_committed_file_was_is_asked_about_as_a_nested_repository() {
    let area = TestArea::new("nested_where_a_file_was");
    let parent = area.repo("parent");
    commit_file(&parent, "f", "x\n", "f");
    commit_file(&parent, "g.txt", "g\n", "g");
    std::fs::remove_file(parent.join("f")).unwrap();
    repository_at(&parent.join("f"));
    std::fs::write(parent.join("g.txt"), "changed\n").unwrap();
    assert_eq!(
        git(&parent, &["status", "--porcelain"]),
        " T f\n M g.txt\n",
        "git's own status"
    );

    let (state, _) = full_state(&parent);
    assert_eq!(state.working.nested_where_files_were, ["f"]);
    assert!(state.working.nested_repositories.is_empty());
    let asked = ctrlgit_core::ops::nested_repositories_covered(
        &["f".to_string()],
        &state.working.repositories_staged_as_commits(),
    );
    assert_eq!(asked, ["f"]);
    assert!(state.working.is_repository_staged_as_a_commit("f"));

    let trust = ctrlgit_core::ops::NestedTrust::default();
    let left = ctrlgit_core::ops::stage_with_nested_repositories(
        root(&parent),
        None,
        &asked,
        ctrlgit_core::ops::NestedStaging::LeaveOut,
        &[],
        &trust,
    )
    .expect("stage the rest");
    assert_eq!(left.left_out, ["f"]);
    assert_eq!(
        git(&parent, &["diff", "--cached", "--name-only"]),
        "g.txt\n"
    );
    assert_eq!(
        git(&parent, &["ls-files", "-s", "f"]).split(' ').next(),
        Some("100644")
    );

    let embedded = ctrlgit_core::ops::stage_with_nested_repositories(
        root(&parent),
        Some(&["f".to_string()]),
        &asked,
        ctrlgit_core::ops::NestedStaging::Embed,
        &[],
        &trust,
    )
    .expect("embed it");
    assert_eq!(embedded.embedded, ["f"]);
    assert_eq!(
        git(&parent, &["ls-files", "-s", "f"]).split(' ').next(),
        Some("160000")
    );

    // A symbolic link where a file was is a type change too, and no repository.
    #[cfg(unix)]
    {
        commit_file(&parent, "h.txt", "h\n", "h");
        std::fs::remove_file(parent.join("h.txt")).unwrap();
        std::os::unix::fs::symlink("g.txt", parent.join("h.txt")).unwrap();
        let (state, _) = full_state(&parent);
        assert!(
            state
                .working
                .unstaged
                .iter()
                .any(|f| f.path == "h.txt" && f.status == "T"),
            "{:?}",
            state.working.unstaged
        );
        assert!(
            !state
                .working
                .nested_where_files_were
                .contains(&"h.txt".to_string())
        );

        // A link to a checkout where a file was: git records the link (`120000`), not a commit,
        // so nothing is asked (the counter-review of 0.33 phase 10b).
        commit_file(&parent, "lib", "l\n", "lib");
        std::fs::remove_file(parent.join("lib")).unwrap();
        let other = area.repo("other");
        commit_file(&other, "own.txt", "own\n", "its own");
        std::os::unix::fs::symlink(&other, parent.join("lib")).unwrap();
        let (state, _) = full_state(&parent);
        assert!(
            state
                .working
                .unstaged
                .iter()
                .any(|f| f.path == "lib" && f.status == "T"),
            "{:?}",
            state.working.unstaged
        );
        assert!(
            !state
                .working
                .nested_where_files_were
                .contains(&"lib".to_string()),
            "a link is no repository staged as a commit"
        );
    }
}

/// SUBMODULE-4: a worktree linked to the submodule has its index, its `HEAD` and its commits in the clone.
/// And what only the clone has is counted for the question: it said *commits found only there are lost*,
/// whether there were some or not.
#[test]
#[allow(non_snake_case)]
fn submodule_delete__refuses_the_clone_of_a_linked_worktree_and_names_what_only_it_has() {
    let f = Fixture::new("clone_linked");
    let parent = root(&f.parent);
    let loss = || {
        let found = ctrlgit_core::ops::submodule_clone_to_delete(parent, "deps/lib", "deps/lib");
        let dir = found.expect("read").expect("a clone").dir;
        ctrlgit_core::ops::submodule_clone_loss(&dir, "deps/lib").expect("read")
    };
    let (unsent, linked) = loss();
    assert_eq!(
        (unsent.what().as_str(), linked.len()),
        ("", 0),
        "nothing of its own"
    );

    let other = f.area.0.join("linked");
    git(
        &f.sub(),
        &["worktree", "add", "-q", "-b", "feature", root(&other)],
    );
    commit_file(&other, "f.txt", "f\n", "feature work");
    std::fs::write(f.sub().join("lib.txt"), "stashed\n").unwrap();
    git(&f.sub(), &["stash", "push", "-q", "-m", "mine"]);
    let (unsent, linked) = loss();
    assert_eq!(linked.len(), 1);
    let what = unsent.what();
    assert!(
        what.starts_with("1 commit on none of its remotes ("),
        "{what}"
    );
    assert!(what.ends_with("feature work) and 1 stash"), "{what}");

    // Not checked out either, its commands send all of it: in its empty folder git is in the parent's.
    git(&f.parent, &["submodule", "deinit", "-f", "deps/lib"]);
    std::fs::remove_dir(f.sub()).unwrap();
    let (unsent, _) = loss();
    for command in &unsent.to_keep {
        let args: Vec<&str> = command.split(' ').skip(1).collect();
        git(&unsent.folder, &args);
    }
    assert_eq!(loss().0.what(), "");
    git(&f.parent, &["submodule", "update", "--init", "-q"]);

    let why = delete_submodule(parent, "deps/lib", "deps/lib", true)
        .expect_err("refused")
        .to_string();
    assert!(why.contains("was not deleted: the worktree at"), "{why}");
    assert!(f.sub().join("lib.txt").exists(), "nothing was touched");
    git(&other, &["status", "--short"]);
    // Without the clone the submodule goes, and the worktree stays whole.
    delete_submodule(parent, "deps/lib", "deps/lib", false).expect("deleted");
    git(&other, &["status", "--short"]);
}

/// SUBMODULE-10: a renamed section of `.gitmodules` finds the clone another submodule of that name left.
#[test]
#[allow(non_snake_case)]
fn submodule_delete__never_offers_the_clone_another_submodule_left() {
    let f = Fixture::new("clone_of_another");
    let parent = root(&f.parent);
    let path = f.parent.join(".gitmodules");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("\"deps/lib\"", "\"new\"")).unwrap();
    git(&f.parent, &["commit", "-qam", "rename the section"]);
    let left = f.parent.join(".git/modules/new");
    git(
        &f.parent,
        &["clone", "-q", "--bare", root(&f.source), root(&left)],
    );
    let why = ctrlgit_core::ops::submodule_clone_to_delete(parent, "deps/lib", "new")
        .expect_err("not its own")
        .to_string();
    assert!(why.contains("is another submodule's"), "{why}");
    delete_submodule(parent, "deps/lib", "new", true).expect_err("nothing is deleted");
    assert!(left.exists() && f.sub().join("lib.txt").exists());
}

/// SUBMODULE-9: counted as *1 ignored folder*, a repository there went with its history.
#[test]
#[allow(non_snake_case)]
fn submodule_deinit__names_a_repository_in_an_ignored_folder() {
    let f = Fixture::new("ignored_repository");
    let exclude = f.parent.join(".git/modules/deps/lib/info/exclude");
    std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::fs::write(&exclude, "vendor/\n.env\n").unwrap();
    std::fs::write(f.sub().join(".env"), "SECRET\n").unwrap();
    let nested = f.sub().join("vendor/tool");
    std::fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q"]);
    let lost = submodule_uncommitted(root(&f.parent), "deps/lib").unwrap();
    assert_eq!(lost.ignored, [".env", "vendor/"]);
    assert_eq!(lost.ignored_repositories, ["vendor/tool/"]);
    assert!(!lost.not_all_looked_at);
}
