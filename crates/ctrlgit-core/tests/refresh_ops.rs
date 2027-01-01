#![allow(non_snake_case)] // Tests named after their card (R11.1).

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::ops::fetch_in_background;
use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
use ctrlgit_core::types::RepoState;
use ctrlgit_core::{GitCommandLogEntry, get_git_command_log};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_refresh_{name}_{}_{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create temporary area");
        // Not canonicalized: on Windows that yields a `\\?\C:\...` path, which git reads as a
        // host name when it is used as a remote or submodule URL.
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
        std::fs::remove_dir_all(&self.0).expect("remove temporary area");
    }
}

fn configure(repo: &Path) {
    git(repo, &["config", "user.name", "CtrlGit Test"]);
    git(repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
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

fn root(path: &Path) -> &str {
    path.to_str().expect("UTF-8 temp path")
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

/// Git commands this test ran in `repo` after the command with id `after`. The log is shared
/// by every test in the process, so entries are filtered by repository.
fn commands_since(repo: &Path, after: u64) -> Vec<GitCommandLogEntry> {
    get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > after && Path::new(&entry.repo_path) == repo)
        .collect()
}

/// The highest id logged so far, not the last entry's: an id is taken before its entry goes
/// into the log, so under load another test's command can land after one of this test with a
/// lower id.
fn last_command_id() -> u64 {
    get_git_command_log()
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(0)
}

#[test]
fn idle_refresh_runs_no_git_and_stashes_need_no_rev_list() {
    let area = TestArea::new("idle");
    let repo = area.repo("repo");
    commit_file(&repo, "file.txt", "base\n", "base");
    std::fs::write(repo.join("file.txt"), "stashed\n").expect("modify file");
    std::fs::write(repo.join("new.txt"), "untracked\n").expect("write untracked file");
    git(
        &repo,
        &["stash", "push", "-u", "-q", "-m", "with untracked"],
    );

    let before = last_command_id();
    let (state, cursor) = full_state(&repo);
    let stash = &state.stashes[0];
    assert_eq!(
        stash.snapshot_parents.len(),
        2,
        "index and untracked snapshots"
    );
    for snapshot in &stash.snapshot_parents {
        assert!(
            !state.rows.iter().any(|row| &row.hash == snapshot),
            "stash snapshot commits stay out of the history"
        );
    }
    assert!(state.rows.iter().any(|row| row.hash == stash.hash));
    assert!(
        commands_since(&repo, before)
            .iter()
            .all(|entry| !entry.command.starts_with("git rev-list")),
        "stash parents come from `git stash list`"
    );

    let before = last_command_id();
    let (outcome, next) = refresh(&repo, Some(&cursor));
    assert!(
        matches!(outcome, RefreshOutcome::Unchanged),
        "got {outcome:?}"
    );
    assert_eq!(next, cursor);
    // The status is read in process, so an idle refresh starts no git process at all.
    let commands = commands_since(&repo, before);
    assert!(commands.is_empty(), "idle refresh ran {commands:?}");
}

#[test]
fn full_refresh_runs_no_git_in_an_ordinary_repository() {
    let area = TestArea::new("full");
    let repo = area.repo("repo");
    commit_file(&repo, "file.txt", "base\n", "base");
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    commit_file(&repo, "file.txt", "feature\n", "feature");
    git(&repo, &["tag", "-a", "-m", "release", "v1"]);
    std::fs::write(repo.join("file.txt"), "stashed\n").expect("modify file");
    git(&repo, &["stash", "push", "-q"]);
    git(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/example/repo.git",
        ],
    );
    git(&repo, &["checkout", "-q", "-"]);

    // Everything a refresh after an operation reads (refs, upstreams, stashes, remotes, the
    // graph's history, status) is read in process: a git process can cost a second on Windows.
    let before = last_command_id();
    let (state, _) = full_state(&repo);
    assert_eq!(state.rows.len(), 3, "both commits and the stash");
    let commands = commands_since(&repo, before);
    assert!(commands.is_empty(), "a full refresh ran {commands:?}");
}

#[test]
fn working_tree_edits_are_incremental_and_new_commits_rebuild_history() {
    let area = TestArea::new("edits");
    let repo = area.repo("repo");
    commit_file(&repo, "file.txt", "base\n", "base");
    let (mut state, cursor) = full_state(&repo);
    assert_eq!(state.changes, 0);

    std::fs::write(repo.join("file.txt"), "edited\n").expect("edit file");
    let (outcome, cursor) = refresh(&repo, Some(&cursor));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("an edit only changes the working tree, got {outcome:?}");
    };
    assert!(snapshot.submodules.is_none());
    assert_eq!(snapshot.changes, 1);
    state.apply_working(snapshot);
    assert_eq!(state.working.unstaged[0].path, "file.txt");
    assert_eq!(state.rows.len(), 1, "history rows are kept");

    // Same `git status` line, different content: the selected diff must still refresh.
    std::fs::write(repo.join("file.txt"), "edited again, longer\n").expect("edit file again");
    let (outcome, cursor) = refresh(&repo, Some(&cursor));
    assert!(
        matches!(outcome, RefreshOutcome::Working(_)),
        "a second edit of a modified file is a change, got {outcome:?}"
    );
    let (outcome, cursor) = refresh(&repo, Some(&cursor));
    assert!(
        matches!(outcome, RefreshOutcome::Unchanged),
        "got {outcome:?}"
    );

    git(&repo, &["commit", "-qam", "outside CtrlGit"]);
    let (outcome, _) = refresh(&repo, Some(&cursor));
    let RefreshOutcome::Full(state) = outcome else {
        panic!("a new commit must rebuild history, got {outcome:?}");
    };
    assert_eq!(state.rows.len(), 2);
    assert_eq!(state.rows[0].subject, "outside CtrlGit");
    assert_eq!(state.changes, 0);
}

/// QA17 of the quality page, by what can be counted: the status read again after a change starts
/// no git process, with one file or thousands, and gives that change alone. Its time against
/// `git status` is checked by `bench_status`, in release.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_list__the_status_after_a_change_starts_no_git_process_whatever_the_files() {
    let area = TestArea::new("many_files");
    let repo = area.repo("repo");
    for n in 0..2_000 {
        let folder = repo.join(format!("d{:02}", n % 40));
        std::fs::create_dir_all(&folder).expect("create a folder");
        std::fs::write(folder.join(format!("f{n}.txt")), "x\n").expect("write a file");
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "many files"]);
    let (_, cursor) = full_state(&repo);

    std::fs::write(repo.join("d07/f7.txt"), "changed\n").expect("edit a file");
    let before = last_command_id();
    let (outcome, _) = refresh(&repo, Some(&cursor));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("an edit only changes the working tree, got {outcome:?}");
    };
    assert_eq!(snapshot.changes, 1);
    let commands = commands_since(&repo, before);
    assert!(commands.is_empty(), "the refresh ran {commands:?}");
}

#[test]
fn conflicting_merge_is_reported_without_a_history_rebuild() {
    let area = TestArea::new("merge");
    let repo = area.repo("repo");
    commit_file(&repo, "conflict.txt", "base\n", "base");
    git(&repo, &["checkout", "-qb", "incoming"]);
    commit_file(&repo, "conflict.txt", "incoming\n", "incoming");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "conflict.txt", "current\n", "current");
    let (_, cursor) = full_state(&repo);

    let merge = common::git()
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start merge");
    assert!(!merge.status.success(), "the merge must conflict");

    let (outcome, _) = refresh(&repo, Some(&cursor));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("a conflicting merge does not move refs, got {outcome:?}");
    };
    assert_eq!(snapshot.operation.as_deref(), Some("merge"));
    assert_eq!(snapshot.conflict_files.len(), 1);
    assert_eq!(snapshot.conflict_files[0].path, "conflict.txt");
}

#[test]
fn a_commit_inside_a_submodule_refreshes_only_the_submodules() {
    let area = TestArea::new("submodule");
    let source = area.repo("source");
    commit_file(&source, "lib.txt", "v1\n", "lib v1");
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            root(&source),
            "deps/lib",
        ],
    );
    git(&parent, &["commit", "-qm", "add submodule"]);

    let (state, cursor) = full_state(&parent);
    let submodule = &state.submodules[0];
    assert_eq!(submodule.path, "deps/lib");
    assert_eq!(submodule.head_branch.as_deref(), Some("main"));
    assert_eq!(submodule.ahead, Some(0));
    assert_eq!(submodule.head, submodule.recorded);

    let checkout = parent.join("deps/lib");
    configure(&checkout);
    commit_file(&checkout, "lib.txt", "v2\n", "lib v2");
    let (outcome, cursor) = refresh(&parent, Some(&cursor));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("a submodule commit does not move the parent's refs, got {outcome:?}");
    };
    let submodules = snapshot.submodules.expect("submodules are re-inspected");
    assert_eq!(submodules[0].ahead, Some(1));
    assert_eq!(submodules[0].behind, Some(0));

    commit_file(&checkout, "lib.txt", "v3\n", "lib v3");
    let (outcome, _) = refresh(&parent, Some(&cursor));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("a second submodule commit keeps the parent status line, got {outcome:?}");
    };
    let submodules = snapshot
        .submodules
        .expect("a moved submodule HEAD is noticed even when the parent status is unchanged");
    assert_eq!(submodules[0].ahead, Some(2));
}

#[test]
fn background_fetch_updates_remote_branches_without_writing_fetch_head() {
    let area = TestArea::new("fetch");
    let remote = area.0.join("origin.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let upstream = area.repo("upstream");
    commit_file(&upstream, "file.txt", "one\n", "one");
    git(&upstream, &["remote", "add", "origin", root(&remote)]);
    git(&upstream, &["push", "-q", "origin", "main"]);

    git(&area.0, &["clone", "-q", root(&remote), "local"]);
    let local = area.0.join("local");
    configure(&local);
    let (_, cursor) = full_state(&local);

    commit_file(&upstream, "file.txt", "two\n", "two");
    git(&upstream, &["push", "-q", "origin", "main"]);

    fetch_in_background(root(&local), true).expect("background fetch");
    assert!(
        !local.join(".git/FETCH_HEAD").exists(),
        "an unchanged FETCH_HEAD would wake the watcher on every fetch"
    );
    let (outcome, _) = refresh(&local, Some(&cursor));
    let RefreshOutcome::Full(state) = outcome else {
        panic!("fetched commits change remote refs, got {outcome:?}");
    };
    let main = state
        .branches
        .iter()
        .find(|branch| branch.name == "main")
        .expect("local main");
    assert_eq!(main.upstream.as_ref().map(|u| u.behind), Some(1));
}

#[test]
fn tags_deleted_locally_stay_visible_as_remote_tags_until_restored() {
    let area = TestArea::new("remote_tags");
    let remote = area.0.join("origin.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let upstream = area.repo("upstream");
    commit_file(&upstream, "file.txt", "one\n", "one");
    git(&upstream, &["tag", "v1"]);
    commit_file(&upstream, "file.txt", "two\n", "two");
    git(&upstream, &["tag", "-a", "v2", "-m", "annotated"]);
    git(&upstream, &["remote", "add", "origin", root(&remote)]);
    git(&upstream, &["push", "-q", "origin", "main", "--tags"]);

    git(&area.0, &["clone", "-q", root(&remote), "local"]);
    let local = area.0.join("local");
    configure(&local);
    fetch_in_background(root(&local), true).expect("background fetch lists remote tags");
    let (state, cursor) = full_state(&local);
    assert!(
        state.remote_only_tags.is_empty(),
        "every remote tag exists locally"
    );

    // A fetch that finds nothing new must not force a history rebuild.
    fetch_in_background(root(&local), true).expect("second fetch");
    let (outcome, cursor) = refresh(&local, Some(&cursor));
    assert!(
        matches!(outcome, RefreshOutcome::Unchanged),
        "got {outcome:?}"
    );

    let v2_commit = git(&local, &["rev-parse", "v2^{commit}"])
        .trim()
        .to_string();
    git(&local, &["tag", "-d", "v2"]);
    let (outcome, _) = refresh(&local, Some(&cursor));
    let RefreshOutcome::Full(state) = outcome else {
        panic!("deleting a tag moves refs, got {outcome:?}");
    };
    assert_eq!(state.remote_only_tags.len(), 1);
    let remote_tag = &state.remote_only_tags[0];
    assert_eq!(remote_tag.name, "v2");
    assert_eq!(
        remote_tag.hash, v2_commit,
        "annotated tags point at their commit"
    );
    assert_eq!(remote_tag.remotes, ["origin"]);
    assert!(state.rows.iter().any(|row| row.hash == v2_commit));

    ctrlgit_core::ops::fetch_remote_tag(root(&local), "origin", "v2").expect("restore tag");
    let (state, _) = full_state(&local);
    assert!(state.tags.iter().any(|tag| tag.name == "v2"));
    assert!(state.remote_only_tags.is_empty());

    git(&local, &["tag", "-d", "v1"]);
    ctrlgit_core::ops::delete_remote_tag(root(&local), "origin", "v1").expect("delete remote tag");
    let (state, _) = full_state(&local);
    assert!(
        state.remote_only_tags.is_empty(),
        "a tag deleted from the remote is no longer listed"
    );
    assert!(!git(&local, &["ls-remote", "--tags", "origin"]).contains("refs/tags/v1"));
}

/// A remote whose SSH key needs its passphrase stops the background fetch, which may not ask:
/// that is told apart from a real failure, so the window says "skipped", not "failed".
#[test]
fn a_background_fetch_stopped_by_a_question_is_told_apart_from_a_failure() {
    use ctrlgit_core::ops::background_fetch_needs_an_answer;

    let area = TestArea::new("needs_answer");
    let local = area.repo("local");
    commit_file(&local, "file.txt", "one\n", "one");
    // What ssh says in batch mode when the only key has a passphrase and no agent holds it.
    let fake_ssh = area.0.join("fake-ssh.sh");
    std::fs::write(
        &fake_ssh,
        "echo 'git@example.invalid: Permission denied (publickey).' >&2\nexit 255\n",
    )
    .expect("write the fake ssh");
    let fake_ssh = fake_ssh.to_string_lossy().replace('\\', "/");
    git(
        &local,
        &["config", "core.sshCommand", &format!("sh '{fake_ssh}'")],
    );
    git(
        &local,
        &[
            "remote",
            "add",
            "origin",
            "git@example.invalid:me/locked.git",
        ],
    );

    let error = fetch_in_background(root(&local), true)
        .expect_err("the remote needs a passphrase")
        .to_string();
    assert!(background_fetch_needs_an_answer(&error), "{error}");

    // A remote that is simply not there is a failure to show as one.
    git(&local, &["remote", "remove", "origin"]);
    let missing = area.0.join("missing.git");
    git(&local, &["remote", "add", "origin", root(&missing)]);
    let error = fetch_in_background(root(&local), true)
        .expect_err("nothing is at that path")
        .to_string();
    assert!(!background_fetch_needs_an_answer(&error), "{error}");

    for asked in [
        "Git error: Host key verification failed.\nfatal: Could not read from remote repository.",
        "Git error: fatal: could not read Username for 'https://example.invalid': terminal prompts disabled",
    ] {
        assert!(background_fetch_needs_an_answer(asked), "{asked}");
    }
}

/// `origin` (a bare repository with `main`, the lightweight tag `v1` and the annotated `v2`) and
/// `local`, a clone made by git: its tag list was never read.
fn published_tags(area: &TestArea) -> (PathBuf, PathBuf) {
    let remote = area.0.join("origin.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let upstream = area.repo("upstream");
    commit_file(&upstream, "file.txt", "one\n", "one");
    git(&upstream, &["tag", "v1"]);
    commit_file(&upstream, "file.txt", "two\n", "two");
    git(&upstream, &["tag", "-a", "v2", "-m", "annotated"]);
    git(&upstream, &["remote", "add", "origin", root(&remote)]);
    git(&upstream, &["push", "-q", "origin", "main", "--tags"]);
    git(&area.0, &["clone", "-q", root(&remote), "local"]);
    let local = area.0.join("local");
    configure(&local);
    (remote, local)
}

/// Matteo's case (14/12/2026): a remote that cannot be fetched in the background (here one that
/// does not exist; for him one asking for a password) stopped the read of every tag list, and a
/// tag deleted here then vanished though `origin` still has it.
#[test]
fn tag_remote_tags__a_background_fetch_failing_for_one_remote_still_lists_the_others() {
    let area = TestArea::new("remote_tags_bg_fail");
    let (_remote, local) = published_tags(&area);
    let missing = area.0.join("missing.git");
    git(&local, &["remote", "add", "broken", root(&missing)]);
    assert!(
        fetch_in_background(root(&local), true).is_err(),
        "the broken remote fails the fetch"
    );
    git(&local, &["tag", "-d", "v2"]);
    let (state, _) = full_state(&local);
    let names: Vec<&str> = state
        .remote_only_tags
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(names, ["v2"], "origin answered: its list is read");
    assert_eq!(state.remote_tag_lists_read, ["origin"]);
}

/// The user's Fetch, with one remote failing, reads the others' lists too.
#[test]
fn tag_remote_tags__a_fetch_failing_for_one_remote_still_lists_the_others() {
    let area = TestArea::new("remote_tags_fetch_fail");
    let (_remote, local) = published_tags(&area);
    let missing = area.0.join("missing.git");
    git(&local, &["remote", "add", "broken", root(&missing)]);
    let before = last_command_id();
    assert!(ctrlgit_core::ops::fetch(root(&local), false).is_err());
    let listed: Vec<String> = commands_since(&local, before)
        .into_iter()
        .filter(|entry| entry.command.contains("ls-remote"))
        .map(|entry| entry.command)
        .collect();
    assert_eq!(
        listed.len(),
        1,
        "origin only: the remote that just failed is not asked again: {listed:?}"
    );
    assert!(listed[0].ends_with("origin"), "{listed:?}");
    git(&local, &["tag", "-d", "v1"]);
    let (state, _) = full_state(&local);
    assert!(
        state.remote_only_tags.iter().any(|t| t.name == "v1"),
        "{:?}",
        state.remote_only_tags
    );
}

/// With `fetch.parallel`, git names the remote that failed in another sentence (*could not fetch
/// '<remote>' (exit code: <n>)*): the others' lists are still read (the second review of phase 4).
#[test]
fn tag_remote_tags__a_parallel_fetch_failing_for_one_remote_still_lists_the_others() {
    let area = TestArea::new("remote_tags_parallel_fail");
    let (_remote, local) = published_tags(&area);
    let missing = area.0.join("missing.git");
    git(&local, &["remote", "add", "broken", root(&missing)]);
    git(&local, &["config", "fetch.parallel", "2"]);
    let before = last_command_id();
    assert!(ctrlgit_core::ops::fetch(root(&local), false).is_err());
    let listed: Vec<String> = commands_since(&local, before)
        .into_iter()
        .filter(|entry| entry.command.contains("ls-remote"))
        .map(|entry| entry.command)
        .collect();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(listed[0].ends_with("origin"), "{listed:?}");
}

/// The counter-review of phase 4: a fetch whose only remote cannot be reached asks no tag list
/// (it would wait for the same remote again), and the list read before stays.
#[test]
fn tag_remote_tags__a_fetch_of_an_unreachable_only_remote_lists_nothing() {
    let area = TestArea::new("remote_tags_only_remote_fails");
    let (remote, local) = published_tags(&area);
    ctrlgit_core::ops::fetch(root(&local), false).expect("fetch");
    std::fs::rename(&remote, area.0.join("moved.git")).expect("move the remote away");
    let before = last_command_id();
    assert!(ctrlgit_core::ops::fetch(root(&local), false).is_err());
    assert!(
        fetch_in_background(root(&local), true).is_err(),
        "the background fetch fails too"
    );
    let commands = commands_since(&local, before);
    assert!(
        !commands
            .iter()
            .any(|entry| entry.command.contains("ls-remote")),
        "{commands:?}"
    );
    git(&local, &["tag", "-d", "v2"]);
    let (state, _) = full_state(&local);
    assert!(
        state.remote_only_tags.iter().any(|t| t.name == "v2"),
        "the last list stays: {:?}",
        state.remote_only_tags
    );
}

/// A pull reads the list of the remote it fetched from, as a fetch does: a tag deleted after it
/// stays on screen as the remote's. Another remote, not fetched, is not asked (one network round
/// trip, not one per remote).
#[test]
fn tag_remote_tags__a_pull_lists_the_remotes_tags() {
    let area = TestArea::new("remote_tags_pull");
    let (remote, local) = published_tags(&area);
    let mirror = area.0.join("mirror.git");
    git(
        &area.0,
        &["clone", "-q", "--bare", root(&remote), "mirror.git"],
    );
    git(&local, &["remote", "add", "mirror", root(&mirror)]);
    let (state, _) = full_state(&local);
    assert!(
        state.remote_tag_lists_read.is_empty(),
        "a clone made by git read nothing"
    );
    ctrlgit_core::ops::pull(
        root(&local),
        ctrlgit_core::ops::PullMode::Merge,
        ctrlgit_core::ops::PullOptions::default(),
    )
    .expect("pull");
    git(&local, &["tag", "-d", "v2"]);
    let (state, _) = full_state(&local);
    assert!(
        state.remote_only_tags.iter().any(|t| t.name == "v2"),
        "{:?}",
        state.remote_only_tags
    );
    assert_eq!(state.remote_tag_lists_read, ["origin"]);
}

/// The targeted review of 0.33, minor 5: the *Fetch* of one remote (the sidebar's) reads that
/// remote's tag list, as a fetch of every remote reads theirs: a tag deleted after it stays on
/// screen as the remote's. Another remote, not fetched, is not asked.
#[test]
fn tag_remote_tags__fetching_one_remote_lists_its_tags() {
    let area = TestArea::new("remote_tags_fetch_one");
    let (remote, local) = published_tags(&area);
    let mirror = area.0.join("mirror.git");
    git(
        &area.0,
        &["clone", "-q", "--bare", root(&remote), "mirror.git"],
    );
    git(&local, &["remote", "add", "mirror", root(&mirror)]);
    let before = last_command_id();
    ctrlgit_core::ops::fetch_remote_named(root(&local), "origin", false).expect("fetch origin");
    let listed: Vec<String> = commands_since(&local, before)
        .into_iter()
        .filter(|entry| entry.command.contains("ls-remote"))
        .map(|entry| entry.command)
        .collect();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(listed[0].ends_with("origin"), "{listed:?}");
    git(&local, &["tag", "-d", "v2"]);
    let (state, _) = full_state(&local);
    assert!(
        state.remote_only_tags.iter().any(|t| t.name == "v2"),
        "{:?}",
        state.remote_only_tags
    );
    assert_eq!(state.remote_tag_lists_read, ["origin"]);
}

/// A clone made by CtrlGit reads the list at once.
#[test]
fn tag_remote_tags__a_clone_lists_the_remotes_tags() {
    let area = TestArea::new("remote_tags_clone");
    let (remote, _) = published_tags(&area);
    let target = area.0.join("cloned");
    ctrlgit_core::ops::clone_repository(root(&remote), root(&target), false).expect("clone");
    configure(&target);
    git(&target, &["tag", "-d", "v1"]);
    let (state, _) = full_state(&target);
    assert!(
        state.remote_only_tags.iter().any(|t| t.name == "v1"),
        "{:?}",
        state.remote_only_tags
    );
}

/// A local tag says which remotes have it on the same commit and which on another, from the
/// same list; a remote whose list was never read is not among those read.
#[test]
fn tag_remote_tags__a_local_tag_says_which_remotes_have_it_and_where() {
    let area = TestArea::new("remote_tags_on_remotes");
    let (_remote, local) = published_tags(&area);
    git(&local, &["tag", "local-only"]);
    fetch_in_background(root(&local), true).expect("fetch");
    // `v1` moved here: origin has it on the first commit.
    let first = git(&local, &["rev-parse", "v1^{commit}"])
        .trim()
        .to_string();
    git(&local, &["tag", "-f", "v1", "HEAD"]);
    let (state, _) = full_state(&local);
    let v2 = &state.tags_on_remotes["v2"];
    assert_eq!(v2.same_commit, ["origin"], "the annotated tag, peeled");
    assert!(v2.other_commit.is_empty());
    let v1 = &state.tags_on_remotes["v1"];
    assert!(v1.same_commit.is_empty());
    assert_eq!(v1.other_commit, [("origin".to_string(), first)]);
    assert!(!state.tags_on_remotes.contains_key("local-only"));
    assert_eq!(state.remote_tag_lists_read, ["origin"]);

    // A remote added since: not read, so not known.
    git(
        &local,
        &["remote", "add", "fork", "https://example.invalid/fork.git"],
    );
    let (state, _) = full_state(&local);
    assert_eq!(state.remote_tag_lists_read, ["origin"]);
}

/// A remote with no tag is still read: the cache keeps a line for it, which a CtrlGit before
/// 0.33 skips (two fields), and a line of the old format still reads.
#[test]
fn tag_remote_tags__a_remote_without_tags_is_read_and_older_lines_still_read() {
    let area = TestArea::new("remote_tags_empty_remote");
    let remote = area.0.join("origin.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let local = area.repo("local");
    commit_file(&local, "file.txt", "one\n", "one");
    git(&local, &["remote", "add", "origin", root(&remote)]);
    git(&local, &["push", "-q", "origin", "main"]);
    fetch_in_background(root(&local), true).expect("fetch");
    let (state, _) = full_state(&local);
    assert_eq!(state.remote_tag_lists_read, ["origin"]);
    let cache = ctrlgit_core::remote_tags::cache_path(&local).expect("cache path");
    let content = std::fs::read_to_string(&cache).expect("cache written");
    assert_eq!(content, "# ctrlgit remote-tags 2\norigin\t\n");
    for line in content.lines() {
        assert_ne!(
            line.splitn(3, '\t').count(),
            3,
            "skipped by an older CtrlGit"
        );
    }

    let head = git(&local, &["rev-parse", "HEAD"]).trim().to_string();
    std::fs::write(&cache, format!("origin\told\t{head}\n")).expect("write an old cache");
    let (state, _) = full_state(&local);
    assert!(state.remote_only_tags.iter().any(|t| t.name == "old"));
    assert_eq!(
        state.remote_tag_lists_read,
        ["origin"],
        "an older CtrlGit wrote lines only for the remotes it read"
    );
}

/// The counter-review of phase 4: a tag pushed from CtrlGit is remembered as the remote's, but
/// the remote's list is still not read, so *Delete Tag* does not say "no remote has it" of a tag
/// the remote may have.
#[test]
fn tag_remote_tags__a_pushed_tag_does_not_count_as_the_remotes_list_read() {
    let area = TestArea::new("remote_tags_pushed_only");
    let (_remote, local) = published_tags(&area);
    git(&local, &["tag", "v3"]);
    ctrlgit_core::ops::push_tag(root(&local), "v3").expect("push the tag");
    let (state, _) = full_state(&local);
    assert!(
        state.remote_tag_lists_read.is_empty(),
        "{:?}",
        state.remote_tag_lists_read
    );
    assert!(
        state
            .tags_on_remotes
            .get("v3")
            .is_some_and(|t| t.same_commit == ["origin"]),
        "{:?}",
        state.tags_on_remotes
    );
}

/// The targeted review of 0.32, minor 24: before Git 2.44 `for-each-ref` peeled a tag of a tag
/// once, and the details gave the inner tag as the target. With every git of the matrix
/// (`scripts/test-guard-with-git.sh`) the target is the commit.
#[test]
fn tag_details__a_tag_of_a_tag_gives_the_commit_with_every_git() {
    let area = TestArea::new("tag_of_a_tag");
    let repo = area.repo("repo");
    commit_file(&repo, "file.txt", "one\n", "one");
    let commit = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    git(&repo, &["tag", "-a", "inner", "-m", "inner"]);
    git(&repo, &["tag", "-a", "outer", "-m", "outer", "inner"]);
    let inner = ctrlgit_core::ops::read_tag_detail(root(&repo), "inner").expect("inner");
    assert_eq!(inner.target_commit, commit);
    let outer = ctrlgit_core::ops::read_tag_detail(root(&repo), "outer").expect("outer");
    assert!(outer.is_annotated);
    assert_eq!(outer.target_commit, commit, "the commit, not the inner tag");
    assert_eq!(outer.message.as_deref(), Some("outer"));
}

/// git lets a tag name anything: what one is on, when that is no commit, is known with the tags,
/// through the tags between, as git and the read in process give it.
#[test]
fn tag_details__a_tag_on_no_commit_says_what_it_names() {
    use ctrlgit_core::git::{inproc_state, parse::parse_refs};
    use ctrlgit_core::types::NoCommit;
    let area = TestArea::new("tag_on_no_commit");
    let repo = area.repo("repo");
    commit_file(&repo, "file.txt", "one\n", "one");
    git(&repo, &["tag", "-a", "fine", "-m", "x"]);
    git(&repo, &["tag", "-a", "fine-again", "-m", "x", "fine"]);
    git(&repo, &["tag", "folder-light", "HEAD^{tree}"]);
    git(&repo, &["tag", "-a", "folder", "-m", "x", "HEAD^{tree}"]);
    git(&repo, &["tag", "-a", "folder-again", "-m", "x", "folder"]);
    git(&repo, &["tag", "-a", "file", "-m", "x", "HEAD:file.txt"]);
    git(&repo, &["tag", "-a", "file-again", "-m", "x", "file"]);
    let wanted = [
        ("file", Some(NoCommit::File)),
        ("file-again", Some(NoCommit::File)),
        ("fine", None),
        ("fine-again", None),
        ("folder", Some(NoCommit::Folder)),
        ("folder-again", Some(NoCommit::Folder)),
        ("folder-light", Some(NoCommit::Folder)),
    ];
    let in_process = parse_refs(&inproc_state::refs_output(root(&repo)).expect("in process"));
    let with_git = parse_refs(&ctrlgit_core::repo::refs_with_git(root(&repo)).expect("with git"));
    for read in [in_process, with_git] {
        let found: Vec<_> = (read.on_no_commit.iter())
            .map(|on| (on.name.as_str(), Some(on.names)))
            .collect();
        let named: Vec<_> = (wanted.iter().filter(|(_, names)| names.is_some()))
            .map(|(tag, names)| (format!("refs/tags/{tag}"), *names))
            .collect();
        let named: Vec<_> = named
            .iter()
            .map(|(tag, names)| (tag.as_str(), *names))
            .collect();
        assert_eq!(found, named);
    }
    for (tag, names) in wanted {
        let detail = ctrlgit_core::ops::read_tag_detail(root(&repo), tag).expect("its details");
        assert_eq!(detail.no_commit, names, "{tag}");
        let id = git(&repo, &["rev-parse", tag]).trim().to_string();
        let looked = ctrlgit_core::repo::no_commit(root(&repo), &id).expect("a look");
        assert_eq!(looked, names, "{tag}");
    }
    let gone = ctrlgit_core::repo::no_commit(root(&repo), &"12345678".repeat(5)).expect("a look");
    assert_eq!(gone, Some(NoCommit::Missing));
}

/// The background fetch fetches the repository's remotes, never inside its submodules, even with
/// `submodule.recurse` or `fetch.recurseSubmodules` on: a fetch there runs with the submodule's
/// own settings and hooks, which nobody asked for in the background. The user's Fetch still
/// fetches them (decision of 20/12/2026).
#[test]
fn sync_background_fetch__never_fetches_inside_a_submodule() {
    let area = TestArea::new("fetch_submodules");
    git(&area.0, &["init", "-q", "--bare", "-b", "main", "lib.git"]);
    let lib_remote = area.0.join("lib.git");
    let seed = area.repo("seed");
    commit_file(&seed, "lib.txt", "one\n", "one");
    git(&seed, &["push", "-q", root(&lib_remote), "main"]);

    let top = area.repo("top");
    git(&top, &["clone", "-q", root(&lib_remote), "lib"]);
    let lib = top.join("lib");
    git(&top, &["add", "lib"]);
    git(&top, &["commit", "-qm", "lib embedded"]);
    git(&top, &["remote", "add", "origin", root(&lib_remote)]);
    for (setting, value) in [
        ("submodule.recurse", "true"),
        ("fetch.recurseSubmodules", "true"),
    ] {
        git(&top, &["config", setting, value]);
    }
    commit_file(&seed, "lib.txt", "two\n", "two");
    git(&seed, &["push", "-q", root(&lib_remote), "main"]);
    let two = git(&seed, &["rev-parse", "HEAD"]).trim().to_string();
    let lib_knows = || {
        git(&lib, &["rev-parse", "refs/remotes/origin/main"])
            .trim()
            .to_string()
    };
    let before = lib_knows();
    assert_ne!(before, two);

    let _ = fetch_in_background(root(&top), false);
    assert_eq!(lib_knows(), before, "nothing fetched inside the submodule");

    ctrlgit_core::ops::fetch(root(&top), false).expect("the user's fetch");
    assert_eq!(lib_knows(), two, "the user's Fetch fetches inside it");
}
