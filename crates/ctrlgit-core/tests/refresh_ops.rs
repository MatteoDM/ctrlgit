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
