//! Loading more commits into the graph continues the history where its rows end: each page
//! must give the rows a full read with the larger limit gives, in process and with git, or
//! ask for that full read. In-process reads are a setting global to the process, so these
//! checks live in their own test binary.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::git::inproc;
use ctrlgit_core::repo::{
    HistoryPage, RefreshOutcome, assemble_repo_state, history_commits_read_on_this_thread,
    history_commits_walked_on_this_thread, load_more_history, refresh_what_is_shown,
};
use ctrlgit_core::rows::Shown;
use ctrlgit_core::types::{Filter, RepoState, Scope};
use ctrlgit_core::{CtrlGitConfig, clear_git_command_log, get_git_command_log};
use std::path::{Path, PathBuf};

/// The settings are global to the process: the tests take turns.
static SETTINGS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Takes the turn on the process's settings, with a lookahead of two commits: the small histories
/// here would otherwise be read whole by the first read and have no page to ask for.
fn turn() -> std::sync::MutexGuard<'static, ()> {
    let turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::repo::set_history_lookahead(2);
    turn
}

struct TestRepo(PathBuf);

impl TestRepo {
    fn new(name: &str) -> Self {
        Self::new_with(name, &[])
    }

    /// [`Self::new`], `git init` given `init` too (`--object-format=sha256`).
    fn new_with(name: &str, init: &[&str]) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_history_pages_{name}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create repository");
        let mut args = vec!["init", "-q", "-b", "main"];
        args.extend_from_slice(init);
        git(&dir, &args, None);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "ctrlgit-test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(&dir, &["config", key, value], None);
        }
        Self(dir)
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 temp path")
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.0, args, None)
    }

    /// Commits a change to `file` dated `date` (seconds since the epoch).
    fn commit(&self, file: &str, message: &str, date: i64) {
        std::fs::write(self.0.join(file), format!("{message}\n")).expect("write file");
        git(&self.0, &["add", file], None);
        git(&self.0, &["commit", "-qm", message], Some(date));
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str], date: Option<i64>) -> String {
    let mut command = common::git();
    command.args(args).current_dir(dir);
    if let Some(date) = date {
        let date = format!("@{date} +0000");
        command
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date);
    }
    let out = command.output().expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A history with branches, merges, tags and stashes (with their snapshot commits), each
/// commit a minute after the one before.
fn branchy_history(name: &str) -> TestRepo {
    let repo = TestRepo::new(name);
    let mut date = 1_700_000_000;
    let mut tick = || {
        date += 60;
        date
    };
    for i in 0..12 {
        repo.commit("main.txt", &format!("main {i}"), tick());
    }
    for branch in ["feature/a", "feature/b"] {
        repo.git(&["checkout", "-q", "-b", branch, "main~6"]);
        for i in 0..5 {
            repo.commit(
                &format!("{}.txt", branch.replace('/', "_")),
                &format!("{branch} {i}"),
                tick(),
            );
        }
    }
    repo.git(&["checkout", "-q", "main"]);
    for i in 0..4 {
        repo.commit("main.txt", &format!("main after {i}"), tick());
    }
    repo.git(&["merge", "-q", "--no-ff", "-m", "merge a", "feature/a"]);
    repo.git(&["tag", "v1", "main~3"]);
    for i in 0..6 {
        repo.commit("main.txt", &format!("main late {i}"), tick());
    }
    // A stash with untracked files: three parents, two of them snapshot commits never shown.
    std::fs::write(repo.0.join("main.txt"), "edited\n").expect("edit");
    std::fs::write(repo.0.join("new.txt"), "untracked\n").expect("untracked");
    repo.git(&[
        "stash",
        "push",
        "-q",
        "--include-untracked",
        "-m",
        "work in progress",
    ]);
    repo.commit("main.txt", "after the stash", tick());
    repo
}

/// (hash, parents, subject) of every row, and whether there are more.
fn rows(state: &RepoState) -> (Vec<(String, Vec<String>, String)>, bool) {
    let rows = state
        .rows
        .iter()
        .map(|r| (r.hash.clone(), r.parents.clone(), r.subject.clone()))
        .collect();
    (rows, state.has_more)
}

fn full_read(
    repo: &TestRepo,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
) -> RepoState {
    full_read_with(repo, limit, filter, scope, &CtrlGitConfig::default())
}

fn full_read_with(
    repo: &TestRepo,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
) -> RepoState {
    assemble_repo_state(repo.root(), limit, filter, scope, config).expect("read the repository")
}

/// The settings with the graph of `repo` following only first parents.
fn first_parent_config(repo: &TestRepo) -> CtrlGitConfig {
    let mut config = CtrlGitConfig::default();
    config.graph_first_parent.insert(repo.root().to_string());
    config
}

type Rows = (Vec<(String, Vec<String>, String)>, bool);

thread_local! {
    // The rows of the full reads already made, by (repository, in process, limit, filter,
    // scope): the page sizes reach the same totals again and again, and with git a full read is
    // a refresh of several processes (the test took 177 s on Windows). The repository doesn't
    // change while a test reads it, so a read made again would give the same rows.
    static FULL_READS: std::cell::RefCell<std::collections::HashMap<String, Rows>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn full_read_rows(
    repo: &TestRepo,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
) -> Rows {
    let key = format!(
        "{:?} {} {limit} {filter:?} {scope:?} {:?}",
        repo.root(),
        inproc::enabled(),
        config.graph_first_parent
    );
    if let Some(rows) = FULL_READS.with(|reads| reads.borrow().get(&key).cloned()) {
        return rows;
    }
    let read = rows(&full_read_with(repo, limit, filter, scope, config));
    FULL_READS.with(|reads| reads.borrow_mut().insert(key, read.clone()));
    read
}

/// Pages of `sizes` after the first `limit` rows give the rows of a full read with the
/// larger limit, without ever asking for that full read.
fn assert_pages_match_full_reads(
    repo: &TestRepo,
    limit: usize,
    sizes: &[usize],
    filter: Option<&Filter>,
    scope: Option<&Scope>,
) {
    let config = CtrlGitConfig::default();
    assert_pages_match_full_reads_with(repo, limit, sizes, filter, scope, &config);
}

fn assert_pages_match_full_reads_with(
    repo: &TestRepo,
    limit: usize,
    sizes: &[usize],
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
) {
    let mut state = full_read_with(repo, limit, filter, scope, config);
    let mut loaded = limit;
    for &size in sizes.iter().cycle() {
        if !state.has_more {
            break;
        }
        let cursor = state
            .history
            .take()
            .expect("a cursor while there are more rows");
        match load_more_history(repo.root(), cursor, size) {
            HistoryPage::More {
                rows,
                has_more,
                cursor,
                ..
            } => {
                state.rows.append(rows);
                state.has_more = has_more;
                state.history = cursor;
            }
            HistoryPage::Reload => {
                panic!("page of {size} after {loaded} rows asked for a full read")
            }
        }
        // A page holds the extra rows a child and its parent need to be together: a full read
        // of as many rows as there are.
        loaded = state.rows.len();
        assert_eq!(
            rows(&state),
            full_read_rows(repo, loaded, filter, scope, config),
            "{loaded} rows loaded in pages ({filter:?}, {scope:?})"
        );
        assert_eq!(state.history.is_some(), state.has_more);
    }
    assert!(!state.has_more, "the pages reached the end of the history");
}

#[test]
fn pages_give_the_rows_of_a_full_read_in_process_and_with_git() {
    let _turn = turn();
    let repo = branchy_history("pages");
    let stash = repo.git(&["rev-parse", "stash@{0}"]);
    let all = full_read(&repo, 1000, None, None);
    assert!(
        all.rows.iter().any(|r| r.hash == stash),
        "the stash is in the graph"
    );
    assert!(
        all.rows
            .iter()
            .all(|r| !r.subject.starts_with("index on main"))
    );

    let solo = Scope::Refs {
        refs: vec!["refs/heads/main".to_string()],
    };
    let author = Filter::Author {
        query: "CtrlGit".to_string(),
    };
    let path = Filter::Path {
        path: "main.txt".to_string(),
        renamed_from: Vec::new(),
    };
    let reference = Filter::Ref {
        r#ref: "feature/b".to_string(),
        lost: false,
    };
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        for (limit, sizes) in [(1, &[1][..]), (3, &[2, 5]), (7, &[4]), (10, &[500])] {
            assert_pages_match_full_reads(&repo, limit, sizes, None, None);
            // Pages of one row ask for a full read after every row, and with git a full read
            // is a refresh of a dozen processes: with git they are checked without a filter
            // or scope only, the other sizes with all of them (docs/reviews/CODE_REVIEW_2026-11.md, 8.6).
            if !in_process && limit == 1 {
                continue;
            }
            assert_pages_match_full_reads(&repo, limit, sizes, None, Some(&Scope::Current));
            assert_pages_match_full_reads(&repo, limit, sizes, None, Some(&Scope::Local));
            assert_pages_match_full_reads(&repo, limit, sizes, None, Some(&solo));
            assert_pages_match_full_reads(&repo, limit, sizes, Some(&author), None);
            assert_pages_match_full_reads(&repo, limit, sizes, Some(&path), None);
            assert_pages_match_full_reads(&repo, limit, sizes, Some(&reference), None);
        }
    }
    inproc::set_enabled(true);
}

#[test]
fn a_first_parent_history_gives_git_log_first_parent_and_its_pages_the_full_reads() {
    let _turn = turn();
    let repo = branchy_history("first_parent");
    let config = first_parent_config(&repo);
    let stash = repo.git(&["rev-parse", "stash@{0}"]);
    let merge = repo.git(&["log", "--merges", "-1", "--format=%H", "main"]);
    let merged: Vec<String> = repo
        .git(&[
            "log",
            "--format=%H",
            &format!("{merge}^2"),
            "--not",
            &format!("{merge}^1"),
        ])
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        merged.len(),
        5,
        "feature/a's commits came in with the merge"
    );
    let hashes =
        |state: &RepoState| -> Vec<String> { state.rows.iter().map(|r| r.hash.clone()).collect() };
    let git_log = |revs: &[&str]| -> Vec<String> {
        let mut args = vec!["log", "--first-parent", "--format=%H"];
        args.extend(revs);
        repo.git(&args).lines().map(str::to_string).collect()
    };
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        // HEAD's line: the merge, without what it merged.
        let current = full_read_with(&repo, 1000, None, Some(&Scope::Current), &config);
        assert!(current.first_parent);
        assert_eq!(hashes(&current), git_log(&["HEAD", &stash]));
        assert!(current.rows.iter().all(|r| !merged.contains(&r.hash)));
        let merge = current.rows.iter().find(|r| r.subject == "merge a");
        assert_eq!(
            merge.map(|r| r.parents.len()),
            Some(2),
            "a merge still lists both parents, as %P does"
        );
        // Every ref: each branch's own line, so feature/a's commits are back as its line.
        let all = full_read_with(&repo, 1000, None, None, &config);
        assert_eq!(
            hashes(&all),
            git_log(&[
                "--branches",
                "--remotes",
                "--tags",
                "--ignore-missing",
                "HEAD",
                &stash
            ])
        );
        // With git each full read compared is a refresh of a dozen processes: one size there.
        let pages: &[(usize, &[usize])] = if in_process {
            &[(3, &[2, 5]), (7, &[4])]
        } else {
            &[(7, &[9])]
        };
        for &(limit, sizes) in pages {
            assert_pages_match_full_reads_with(&repo, limit, sizes, None, None, &config);
            assert_pages_match_full_reads_with(
                &repo,
                limit,
                sizes,
                None,
                Some(&Scope::Current),
                &config,
            );
        }
    }
    inproc::set_enabled(true);
    // Without the setting for this repository, the whole history.
    let whole = full_read(&repo, 1000, None, Some(&Scope::Current));
    assert!(!whole.first_parent);
    assert!(
        merged
            .iter()
            .all(|m| whole.rows.iter().any(|r| &r.hash == m))
    );
}

#[test]
fn a_page_read_in_process_starts_no_git_and_one_read_by_git_skips_what_is_shown() {
    let _turn = turn();
    let repo = branchy_history("processes");
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let mut state = full_read(&repo, 5, None, None);
        clear_git_command_log();
        let page = load_more_history(repo.root(), state.history.take().unwrap(), 4);
        assert!(matches!(page, HistoryPage::More { .. }));
        let commands: Vec<String> = get_git_command_log()
            .into_iter()
            .map(|e| e.command)
            .collect();
        if in_process {
            assert!(commands.is_empty(), "{commands:?}");
        } else {
            assert_eq!(commands.len(), 1, "{commands:?}");
            assert!(commands[0].contains("--skip="), "{commands:?}");
        }
    }
    inproc::set_enabled(true);
}

#[test]
fn a_commit_dated_before_its_parent_stays_in_the_page_of_the_parent() {
    let _turn = turn();
    let repo = TestRepo::new("skew");
    repo.commit("a.txt", "base", 1_700_000_100);
    repo.git(&["checkout", "-q", "-b", "skewed"]);
    // Dated before its parent: git's order lists it after the parent.
    repo.commit("b.txt", "skewed child", 1_700_000_050);
    repo.git(&["checkout", "-q", "main"]);
    repo.commit("a.txt", "newest", 1_700_000_200);
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        // The first read of two rows takes the child in with its parent, as a full read of
        // three rows has it: the child above its parent.
        let state = full_read(&repo, 2, None, None);
        let subjects: Vec<&str> = state.rows.iter().map(|r| r.subject.as_str()).collect();
        assert_eq!(subjects, ["newest", "skewed child", "base"]);
        assert!(!state.has_more && state.history.is_none());
        let full = full_read(&repo, 3, None, None);
        assert_eq!(rows(&state), rows(&full));
    }
    inproc::set_enabled(true);
}

#[test]
fn a_page_that_takes_in_everything_read_still_knows_there_are_more_commits() {
    let _turn = turn();
    ctrlgit_core::repo::set_history_lookahead(0);
    let repo = TestRepo::new("swallowed");
    repo.commit("a.txt", "root", 1_700_000_010);
    repo.commit("a.txt", "base", 1_700_000_100);
    repo.git(&["checkout", "-q", "-b", "skewed"]);
    repo.commit("b.txt", "skewed child", 1_700_000_050);
    repo.git(&["checkout", "-q", "main"]);
    repo.commit("a.txt", "newest", 1_700_000_200);
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        // Git's order: newest, base, skewed child, root. The first read of two rows takes the
        // child in with its parent, which is all it has read: the root is still to come.
        let mut state = full_read(&repo, 2, None, None);
        let subjects: Vec<&str> = state.rows.iter().map(|r| r.subject.as_str()).collect();
        assert_eq!(subjects, ["newest", "skewed child", "base"]);
        assert!(state.has_more, "the root is not shown yet");
        let cursor = state
            .history
            .take()
            .expect("a cursor while there are more rows");
        match load_more_history(repo.root(), cursor, 5) {
            HistoryPage::More { rows, has_more, .. } => {
                let subjects: Vec<&str> = rows.iter().map(|r| r.subject.as_str()).collect();
                assert_eq!(subjects, ["root"]);
                assert!(!has_more);
            }
            HistoryPage::Reload => panic!("asked for a full read"),
        }
    }
    inproc::set_enabled(true);
}

/// A root, a chain of three commits older than `base`, and a child of `base` dated before them:
/// git's order has the child four commits after its parent.
fn skew_across_commits(name: &str) -> TestRepo {
    let repo = TestRepo::new(name);
    repo.commit("r.txt", "root", 1_700_000_010);
    repo.git(&["checkout", "-q", "-b", "other"]);
    for (i, date) in [1_700_000_070, 1_700_000_080, 1_700_000_090]
        .iter()
        .enumerate()
    {
        repo.commit("o.txt", &format!("other {}", i + 1), *date);
    }
    repo.git(&["checkout", "-q", "main"]);
    repo.commit("a.txt", "base", 1_700_000_100);
    repo.git(&["checkout", "-q", "-b", "skewed"]);
    repo.commit("b.txt", "skewed child", 1_700_000_050);
    repo.git(&["checkout", "-q", "main"]);
    repo
}

#[test]
fn a_child_further_from_its_parent_than_the_lookahead_reads_the_history_again() {
    let _turn = turn();
    ctrlgit_core::repo::set_history_lookahead(0);
    let repo = skew_across_commits("skew-far");
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let mut state = full_read(&repo, 1, None, None);
        let mut asked = None;
        while state.has_more {
            let cursor = state
                .history
                .take()
                .expect("a cursor while there are more rows");
            match load_more_history(repo.root(), cursor, 1) {
                HistoryPage::More {
                    rows,
                    has_more,
                    cursor,
                    ..
                } => {
                    state.rows.append(rows);
                    state.has_more = has_more;
                    state.history = cursor;
                }
                HistoryPage::Reload => {
                    asked = Some(state.rows.len());
                    break;
                }
            }
        }
        let loaded = asked.expect("the child past the parent asked for a full read");
        // What the full read gives instead: the child above its parent.
        let full = full_read(&repo, loaded + 1, None, None);
        let subjects: Vec<&str> = full.rows.iter().map(|r| r.subject.as_str()).collect();
        let child = subjects.iter().position(|s| *s == "skewed child").unwrap();
        let base = subjects.iter().position(|s| *s == "base").unwrap();
        assert!(child < base, "{subjects:?}");
    }
    inproc::set_enabled(true);
}

#[test]
fn reading_ahead_the_same_history_loads_in_pages_without_a_full_read() {
    let _turn = turn();
    ctrlgit_core::repo::set_history_lookahead(8);
    let repo = skew_across_commits("skew-ahead");
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        // Pages of one row: none is asked to be read again, and each leaves the rows a full read
        // of as many gives.
        assert_pages_match_full_reads(&repo, 1, &[1], None, None);
    }
    inproc::set_enabled(true);
}

#[test]
fn a_page_of_a_history_that_moved_reads_it_again() {
    let _turn = turn();
    let repo = branchy_history("moved");
    let mut state = full_read(&repo, 5, None, None);
    repo.commit("main.txt", "made meanwhile", 1_800_000_000);
    let page = load_more_history(repo.root(), state.history.take().unwrap(), 5);
    assert!(matches!(page, HistoryPage::Reload), "{page:?}");
}

#[test]
fn in_solo_mode_a_stash_based_on_a_commit_of_the_page_reads_the_history_again() {
    let _turn = turn();
    let repo = TestRepo::new("solo_stash");
    for i in 0..8 {
        repo.commit("a.txt", &format!("c{i}"), 1_700_000_000 + i * 60);
    }
    repo.git(&["checkout", "-q", "main~6"]);
    std::fs::write(repo.0.join("a.txt"), "edited\n").expect("edit");
    git(
        &repo.0,
        &["stash", "push", "-q", "-m", "old work"],
        Some(1_700_001_000),
    );
    repo.git(&["checkout", "-q", "main"]);
    let solo = Scope::Refs {
        refs: vec!["refs/heads/main".to_string()],
    };
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let mut state = full_read(&repo, 3, None, Some(&solo));
        let stash = repo.git(&["rev-parse", "stash@{0}"]);
        assert!(state.rows.iter().all(|r| r.hash != stash));
        let page = load_more_history(repo.root(), state.history.take().unwrap(), 5);
        assert!(matches!(page, HistoryPage::Reload), "{page:?}");
        // The full read takes the stash as a tip: it is listed by its date, at the top.
        let full = full_read(&repo, 8, None, Some(&solo));
        assert_eq!(full.rows[0].hash, stash);
    }
    inproc::set_enabled(true);
}

#[test]
fn a_message_search_has_no_cursor_and_the_end_of_the_history_none_either() {
    let _turn = turn();
    let repo = branchy_history("search");
    let search = Filter::Message {
        query: "main".to_string(),
        path: None,
    };
    // What it finds is looked for apart (`history_search`): a refresh reads no commit for it.
    let state = full_read(&repo, 2, Some(&search), None);
    assert!(state.history.is_none() && state.rows.is_empty() && !state.has_more);
    let all = full_read(&repo, 1000, None, None);
    assert!(!all.has_more);
    assert!(all.history.is_none());
}

#[test]
fn a_muted_scope_walks_the_branches_there_are_now_not_the_ones_it_was_chosen_on() {
    let _turn = turn();
    let repo = branchy_history("muted_refs");
    let only_on_b = repo.git(&["rev-parse", "feature/b"]);
    repo.git(&["branch", "fresh", "feature/b~2"]);
    repo.git(&["checkout", "-q", "fresh"]);
    repo.commit("fresh.txt", "only on fresh", 1_800_000_000);
    let only_on_fresh = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "main"]);
    // Chosen while `gone` existed and before `fresh` did: `gone` was deleted since.
    let muted = Scope::Muted {
        visible_refs: vec![
            "refs/heads/main".to_string(),
            "refs/heads/feature/a".to_string(),
            "refs/heads/gone".to_string(),
        ],
        muted_branches: vec!["feature/b".to_string()],
        muted_tags: Vec::new(),
        muted_stashes: Vec::new(),
        hide_tags: false,
        hide_stashes: false,
    };
    // Solo on a branch whose upstream was pruned meanwhile.
    let solo = Scope::Refs {
        refs: vec![
            "refs/heads/main".to_string(),
            "refs/remotes/origin/main".to_string(),
        ],
    };
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let state = full_read(&repo, 200, None, Some(&muted));
        let hashes: Vec<&str> = state.rows.iter().map(|r| r.hash.as_str()).collect();
        assert!(hashes.len() > 20, "in process {in_process}: {hashes:?}");
        assert!(
            hashes.contains(&only_on_fresh.as_str()),
            "a branch made since is walked"
        );
        assert!(
            !hashes.contains(&only_on_b.as_str()),
            "the muted branch is not"
        );
        let (found, _) = common::found(repo.root(), "main", Some(&muted));
        assert!(!found.is_empty(), "in process {in_process}");
        let state = full_read(&repo, 200, None, Some(&solo));
        assert!(state.rows.len() > 20, "in process {in_process}");
    }
    inproc::set_enabled(true);
}

#[test]
fn every_stash_is_in_the_graph_however_many_there_are() {
    let _turn = turn();
    let repo = TestRepo::new("many_stashes");
    repo.commit("main.txt", "first", 1_700_000_000);
    for i in 0..30 {
        std::fs::write(repo.0.join("main.txt"), format!("edit {i}\n")).expect("edit");
        repo.git(&["stash", "push", "-q", "-m", &format!("stash {i}")]);
    }
    let stashes: Vec<String> = repo
        .git(&["log", "-g", "--format=%H", "refs/stash"])
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(stashes.len(), 30);

    let solo = Scope::Refs {
        refs: vec!["refs/heads/main".to_string()],
    };
    let path = Filter::Path {
        path: "main.txt".to_string(),
        renamed_from: Vec::new(),
    };
    let muted = Scope::Muted {
        visible_refs: vec!["refs/heads/main".to_string()],
        muted_branches: Vec::new(),
        muted_tags: Vec::new(),
        muted_stashes: Vec::new(),
        hide_tags: false,
        hide_stashes: false,
    };
    let reads = [
        (None, None),
        (None, Some(&Scope::Current)),
        (None, Some(&Scope::Local)),
        (None, Some(&solo)),
        (None, Some(&muted)),
        (Some(&path), None),
    ];
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        for (filter, scope) in reads {
            let state = full_read(&repo, 100, filter, scope);
            let missing = stashes
                .iter()
                .filter(|hash| !state.rows.iter().any(|r| &r.hash == *hash))
                .count();
            assert_eq!(missing, 0, "in process {in_process}, {filter:?}, {scope:?}");
            assert!(
                state
                    .rows
                    .iter()
                    .all(|r| !r.subject.starts_with("index on main")),
                "the snapshots stay out"
            );
        }
    }
    inproc::set_enabled(true);
}

/// A small deterministic generator: the histories below must be the same on every run.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

/// `commits` commits with branches left open and merges, written with `git fast-import`. About a
/// third of them are dated before they should be, so before their parent: by a few commits (most),
/// by dozens, or by hundreds. Git's order lists such a commit after its parent.
#[allow(clippy::needless_range_loop)] // `i` is the commit's number: its mark, date and message
fn skewed_history(name: &str, seed: u64, commits: usize) -> TestRepo {
    let repo = TestRepo::new(name);
    let mut random = Lcg(seed);
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); commits + 1];
    let mut stream = String::new();
    for i in 1..=commits {
        if i > 1 {
            let first = if random_below(&mut random, 100) < 75 {
                i - 1
            } else {
                i - 1 - random_below(&mut random, (i - 1).min(25))
            };
            parents[i].push(first);
            if i > 2 && random_below(&mut random, 100) < 15 {
                let second = i - 1 - random_below(&mut random, (i - 1).min(40));
                if second != first {
                    parents[i].push(second);
                }
            }
        }
        let skew = if random_below(&mut random, 100) < 30 {
            let reach = match random_below(&mut random, 100) {
                0..=69 => 5,
                70..=94 => 60,
                _ => 400,
            };
            (1 + random_below(&mut random, reach)) as i64 * 100
                + random_below(&mut random, 100) as i64
        } else {
            0
        };
        let date = 1_700_000_000 + 100 * i as i64 - skew;
        let message = format!("c{i}");
        stream.push_str(&format!(
            "commit refs/heads/scratch\nmark :{i}\ncommitter T <t@example.invalid> {date} +0000\ndata {}\n{message}\n",
            message.len()
        ));
        if let Some(first) = parents[i].first() {
            stream.push_str(&format!("from :{first}\n"));
        }
        for merged in parents[i].iter().skip(1) {
            stream.push_str(&format!("merge :{merged}\n"));
        }
        // Each commit changes one of three files, so a history of a path has its own commits.
        let content = format!("{message}\n");
        stream.push_str(&format!(
            "M 100644 inline f{}.txt\ndata {}\n{content}",
            i % 3,
            content.len()
        ));
        stream.push('\n');
    }
    // Every commit nothing builds on is a branch tip, the last one `main`.
    let mut has_child = vec![false; commits + 1];
    for parent in parents.iter().flatten() {
        has_child[*parent] = true;
    }
    for i in (1..=commits).filter(|i| !has_child[*i]) {
        let branch = if i == commits {
            "main".to_string()
        } else {
            format!("tip{i}")
        };
        stream.push_str(&format!("reset refs/heads/{branch}\nfrom :{i}\n\n"));
    }
    let mut import = common::git()
        .arg("-C")
        .arg(repo.root())
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    repo.git(&["update-ref", "-d", "refs/heads/scratch"]);
    repo.git(&["reset", "-q", "--hard", "main"]);
    // Two stashes on old commits, the second with an untracked file (three parents): their
    // snapshot commits are never shown, and each stash is a tip of the graph.
    let late = 1_700_000_000 + 100 * commits as i64;
    let line = repo.git(&["rev-list", "--first-parent", "main"]);
    let line: Vec<&str> = line.lines().collect();
    for (n, base) in [line[line.len() / 5], line[line.len() * 3 / 5]]
        .into_iter()
        .enumerate()
    {
        repo.git(&["checkout", "-q", "--detach", base]);
        std::fs::write(repo.0.join("f0.txt"), format!("edited {n}\n")).expect("edit");
        let mut args = vec!["stash", "push", "-q"];
        if n == 1 {
            std::fs::write(repo.0.join("u.txt"), "untracked\n").expect("untracked");
            args.push("--include-untracked");
        }
        git(&repo.0, &args, Some(late + n as i64));
    }
    repo.git(&["checkout", "-q", "main"]);
    repo
}

fn random_below(random: &mut Lcg, n: usize) -> usize {
    random.below(n.max(1) as u64) as usize
}

/// Parents that git's own order lists before a child of theirs.
fn inverted_pairs(repo: &TestRepo) -> usize {
    let listing = repo.git(&["log", "--format=%H %P", "--branches"]);
    let lines: Vec<(&str, Vec<&str>)> = listing
        .lines()
        .map(|line| {
            let mut words = line.split(' ');
            (words.next().unwrap_or(""), words.collect())
        })
        .collect();
    let position: std::collections::HashMap<&str, usize> = lines
        .iter()
        .enumerate()
        .map(|(at, (hash, _))| (*hash, at))
        .collect();
    lines
        .iter()
        .enumerate()
        .flat_map(|(at, (_, parents))| {
            parents
                .iter()
                .filter_map(|p| position.get(p))
                .filter(move |parent_at| **parent_at < at)
        })
        .count()
}

/// Every parent is below its children: what the graph's lanes need to be drawn.
fn assert_parents_below_children(state: &RepoState, what: &str) {
    let position: std::collections::HashMap<&str, usize> = state
        .rows
        .iter()
        .enumerate()
        .map(|(at, row)| (row.hash.as_str(), at))
        .collect();
    for (at, row) in state.rows.iter().enumerate() {
        for parent in &row.parents {
            if let Some(&parent_at) = position.get(parent.as_str()) {
                assert!(
                    parent_at > at,
                    "{what}: {} (row {at}) is below its parent {} (row {parent_at})",
                    row.subject,
                    state.rows[parent_at].subject
                );
            }
        }
    }
}

/// How the graph reads the history: what it filters, which refs it walks, how it follows parents.
struct Reading {
    name: &'static str,
    filter: Option<Filter>,
    scope: Option<Scope>,
    config: CtrlGitConfig,
}

fn readings(repo: &TestRepo) -> Vec<Reading> {
    let tips: Vec<String> = repo
        .git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        .lines()
        .filter(|branch| branch.starts_with("tip"))
        .map(str::to_string)
        .collect();
    vec![
        Reading {
            name: "every ref",
            filter: None,
            scope: None,
            config: CtrlGitConfig::default(),
        },
        Reading {
            name: "first parents",
            filter: None,
            scope: None,
            config: first_parent_config(repo),
        },
        Reading {
            name: "first parents of HEAD",
            filter: None,
            scope: Some(Scope::Current),
            config: first_parent_config(repo),
        },
        Reading {
            name: "the history of a path",
            filter: Some(Filter::Path {
                path: "f0.txt".to_string(),
                renamed_from: Vec::new(),
            }),
            scope: None,
            config: CtrlGitConfig::default(),
        },
        Reading {
            name: "solo on main",
            filter: None,
            scope: Some(Scope::Refs {
                refs: vec!["refs/heads/main".to_string()],
            }),
            config: CtrlGitConfig::default(),
        },
        Reading {
            name: "branches muted",
            filter: None,
            scope: Some(Scope::Muted {
                visible_refs: Vec::new(),
                muted_branches: tips.iter().take(2).cloned().collect(),
                muted_tags: Vec::new(),
                muted_stashes: Vec::new(),
                hide_tags: false,
                hide_stashes: false,
            }),
            config: CtrlGitConfig::default(),
        },
    ]
}

/// What loading a history in pages came to.
#[derive(Default)]
struct Loaded {
    /// Full reads the pages asked for.
    reloads: usize,
    /// Rows compared with a full read of as many.
    compared: usize,
    /// Comparisons left out: the full read brings up a child whose parent the pages showed long
    /// before, further than the lookahead, and has more rows than were loaded. The page that
    /// reaches the child asks for that full read itself.
    full_read_ahead: usize,
}

/// The history in pages of `size` after a first read of `limit`, a full read where a page asks
/// for one (as the app does), every row checked against a full read of as many rows now and then
/// and at the end.
fn load_in_pages_and_compare(
    repo: &TestRepo,
    reading: &Reading,
    limit: usize,
    size: usize,
    what: &str,
) -> Loaded {
    let read = |limit: usize| {
        full_read_with(
            repo,
            limit,
            reading.filter.as_ref(),
            reading.scope.as_ref(),
            &reading.config,
        )
    };
    let solo = matches!(reading.scope, Some(Scope::Refs { .. }));
    let mut state = read(limit);
    let mut loaded = Loaded::default();
    let mut pages = 0;
    assert_parents_below_children(&state, what);
    while state.has_more {
        let cursor = state
            .history
            .take()
            .expect("a cursor while there are more rows");
        match load_more_history(repo.root(), cursor, size) {
            HistoryPage::More {
                rows: page,
                has_more,
                cursor,
                ..
            } => {
                state.rows.append(page);
                state.has_more = has_more;
                state.history = cursor;
                pages += 1;
                assert_parents_below_children(&state, what);
                if pages % 4 != 0 && state.has_more {
                    continue;
                }
                let rows_now = state.rows.len();
                let paged = rows(&state);
                let whole = full_read_rows(
                    repo,
                    rows_now,
                    reading.filter.as_ref(),
                    reading.scope.as_ref(),
                    &reading.config,
                );
                if state.has_more && whole.0.len() != rows_now {
                    loaded.full_read_ahead += 1;
                    continue;
                }
                // Solo walks the refs chosen, then again with the stashes based on the commits it
                // walked as tips, counting rows with the stashes in them: a full read of as many
                // rows can show a stash whose commit is the first one not shown, which the pages
                // show when they reach it. Already so before the lookahead (checked on 3c70521,
                // comparing at every page).
                let stash_ahead = solo
                    && state.has_more
                    && whole.0.iter().any(|row| {
                        row.2.starts_with("WIP on") && paged.0.iter().all(|p| p.0 != row.0)
                    });
                if stash_ahead {
                    loaded.full_read_ahead += 1;
                    continue;
                }
                loaded.compared += 1;
                if paged != whole {
                    let at = paged
                        .0
                        .iter()
                        .zip(&whole.0)
                        .position(|(a, b)| a != b)
                        .unwrap_or(paged.0.len().min(whole.0.len()));
                    let subjects = |rows: &[(String, Vec<String>, String)]| {
                        rows.iter()
                            .skip(at.saturating_sub(3))
                            .take(8)
                            .map(|r| r.2.clone())
                            .collect::<Vec<_>>()
                    };
                    panic!(
                        "{what}: {rows_now} rows loaded in pages differ from a full read: {} against {} rows, has_more {} against {}, the first difference at row {at}\n  pages:     {:?}\n  full read: {:?}",
                        paged.0.len(),
                        whole.0.len(),
                        paged.1,
                        whole.1,
                        subjects(&paged.0),
                        subjects(&whole.0),
                    );
                }
            }
            HistoryPage::Reload => {
                loaded.reloads += 1;
                state = read(state.rows.len() + size);
                assert_parents_below_children(&state, what);
            }
        }
    }
    loaded
}

#[test]
fn pages_of_a_history_full_of_commits_dated_before_their_parents_are_those_of_a_full_read() {
    let _turn = turn();
    // `CTRLGIT_PAGES_SEEDS=<n>` runs seeds 1 to n, with more page sizes and lookaheads: a longer
    // hunt.
    let hunt = std::env::var("CTRLGIT_PAGES_SEEDS")
        .ok()
        .and_then(|n| n.parse::<u64>().ok());
    let seeds: Vec<(u64, usize)> = match hunt {
        Some(n) => (1..=n)
            .map(|seed| (seed, [1, 3, 7, 25, 100][seed as usize % 5]))
            .collect(),
        None => vec![(1, 7), (2, 25), (3, 100)],
    };
    let lookaheads: &[usize] = if hunt.is_some() {
        &[0, 1, 3, 8, 50, 2_000]
    } else {
        &[0, 8, 2_000]
    };
    let mut asked_without_lookahead = 0;
    let mut per_reading: std::collections::BTreeMap<&'static str, (usize, usize)> =
        Default::default();
    for (seed, size) in seeds {
        let repo = skewed_history(&format!("random{seed}"), seed, 400);
        let inverted = inverted_pairs(&repo);
        assert!(
            inverted >= 10,
            "seed {seed}: the history has {inverted} parents listed before a child"
        );
        for reading in readings(&repo) {
            for in_process in [true, false] {
                inproc::set_enabled(in_process);
                for &lookahead in lookaheads {
                    ctrlgit_core::repo::set_history_lookahead(lookahead);
                    // The full reads made under another lookahead are other reads.
                    FULL_READS.with(|reads| reads.borrow_mut().clear());
                    let what = format!(
                        "{}: seed {seed}, pages of {size}, {} lookahead {lookahead}",
                        reading.name,
                        if in_process { "in process," } else { "git," }
                    );
                    let loaded = load_in_pages_and_compare(&repo, &reading, 10, size, &what);
                    let totals = per_reading.entry(reading.name).or_default();
                    totals.0 += loaded.compared;
                    totals.1 += loaded.full_read_ahead;
                    if lookahead == 0 && reading.name == "every ref" {
                        asked_without_lookahead += loaded.reloads;
                    }
                    if lookahead == 2_000 && reading.name == "solo on main" {
                        // Solo walks only main: a stash on a commit of a page is a tip of the
                        // full read, which the page cannot append (one read for each of the two).
                        assert!(
                            loaded.reloads <= 2,
                            "{what}: {} full reads for two stashes",
                            loaded.reloads
                        );
                    } else if lookahead == 2_000 {
                        assert_eq!(
                            (loaded.reloads, loaded.full_read_ahead),
                            (0, 0),
                            "{what}: a history read whole ahead has no child out of reach"
                        );
                    }
                }
            }
        }
    }
    inproc::set_enabled(true);
    for (name, (compared, skipped)) in &per_reading {
        eprintln!("{name}: {compared} comparisons with a full read, {skipped} left out");
        assert!(
            compared > skipped,
            "{name}: most comparisons are made: {compared} made, {skipped} left out"
        );
    }
    assert!(
        asked_without_lookahead > 0,
        "without a lookahead the histories hold pairs that a page cannot take in"
    );
}

/// `count` commits in a line on `main`, a second apart, made in one `git fast-import`.
fn long_line(name: &str, count: usize) -> TestRepo {
    use std::io::Write;
    let repo = TestRepo::new(name);
    let mut stream = String::new();
    for i in 0..count {
        let message = format!("commit {i}\n\nbody of {i}\n");
        let content = format!("{i}\n");
        stream.push_str(&format!(
            "commit refs/heads/main\nauthor A <a@example.invalid> {date} +0000\ncommitter A <a@example.invalid> {date} +0000\ndata {}\n{message}M 644 inline f.txt\ndata {}\n{content}\n",
            message.len(),
            content.len(),
            date = 1_700_000_000 + i,
        ));
    }
    let mut import = common::git()
        .current_dir(&repo.0)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    import
        .stdin
        .take()
        .expect("stdin")
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    repo.git(&["reset", "-q", "--hard", "main"]);
    repo
}

/// What a window would show of `repo`, read again from what it shows.
struct Window<'a> {
    repo: &'a TestRepo,
    config: CtrlGitConfig,
    limit: usize,
    scope: Option<Scope>,
    filter: Option<Filter>,
    shown: RepoState,
}

/// The commits a refresh walked, and of those the ones it read.
#[derive(Debug, PartialEq, Eq)]
struct Cost {
    walked: usize,
    read: usize,
}

impl<'a> Window<'a> {
    fn open(repo: &'a TestRepo, limit: usize) -> Self {
        let mut window = Self {
            repo,
            config: CtrlGitConfig::default(),
            limit,
            scope: None,
            filter: None,
            shown: RepoState::default(),
        };
        window.refresh();
        window
    }

    fn at_hand(&self) -> Shown {
        Shown {
            rows: self.shown.rows.clone(),
            has_more: self.shown.has_more,
            history: self.shown.history.clone(),
        }
    }

    fn read(&self, at_hand: &Shown) -> (RepoState, Cost) {
        let counts = || {
            (
                history_commits_walked_on_this_thread(),
                history_commits_read_on_this_thread(),
            )
        };
        let before = counts();
        let (outcome, _) = refresh_what_is_shown(
            self.repo.root(),
            self.limit,
            self.filter.as_ref(),
            self.scope.as_ref(),
            &self.config,
            None,
            at_hand,
        )
        .expect("refresh the repository");
        let RefreshOutcome::Full(state) = outcome else {
            panic!("a refresh without a cursor reads the whole state");
        };
        let after = counts();
        let cost = Cost {
            walked: after.0 - before.0,
            read: after.1 - before.1,
        };
        (*state, cost)
    }

    /// The refresh an action ends with: held to a read from nothing.
    fn refresh(&mut self) -> Cost {
        let (state, cost) = self.read(&self.at_hand());
        let (from_nothing, _) = self.read(&Shown::default());
        assert_eq!(rows(&state), rows(&from_nothing));
        assert_eq!(state.has_more, from_nothing.has_more);
        self.shown = state;
        cost
    }

    fn page(&mut self, count: usize) {
        let cursor = self.shown.history.take().expect("more rows to load");
        match load_more_history(self.repo.root(), cursor, count) {
            HistoryPage::More {
                rows,
                has_more,
                cursor,
                ..
            } => {
                self.shown.rows.append(rows);
                (self.shown.has_more, self.shown.history) = (has_more, cursor);
            }
            HistoryPage::Reload => panic!("the page asked for a full read"),
        }
        self.limit = self.limit.max(self.shown.rows.len());
    }
}

const STILL: Cost = Cost { walked: 0, read: 0 };

/// Every action ends in a full refresh. Where the history did not move the rows are those shown, the
/// pages after them included, and nothing is walked; where it did, only the commits that came are
/// read.
#[test]
fn repo_refresh__a_still_history_is_not_walked_and_a_moved_one_reads_what_came() {
    let _turn = turn();
    // The lookahead the app uses: 2 000 commits past a first page of 1 000 rows.
    ctrlgit_core::repo::set_history_lookahead(usize::MAX);
    inproc::set_enabled(true);
    let repo = long_line("still_history", 3_500);
    let mut window = Window::open(&repo, 1_000);
    assert_eq!(window.shown.rows.len(), 1_000);
    let (_, opened) = window.read(&Shown::default());
    // 1 000 rows, one more, and 2 000 read ahead.
    let all = Cost {
        walked: 3_001,
        read: 3_001,
    };
    assert_eq!(opened, all, "read from nothing, as F5 does");

    // Staged a file, discarded a change: the very same rows.
    std::fs::write(repo.0.join("f.txt"), "edited\n").expect("edit");
    let before = window.shown.rows.clone();
    assert_eq!(window.refresh(), STILL);
    assert!(window.shown.rows.same_history(&before));
    assert_eq!(window.shown.changes, 1, "the rest is read again");
    repo.git(&["checkout", "-q", "--", "f.txt"]);

    // The pages after them too, whose rows a read of as many gives.
    window.page(500);
    assert_eq!(window.shown.rows.len(), 1_500);
    assert_eq!(window.refresh(), STILL);
    window.page(700);

    // A commit more: that one is read, and none of those shown or read ahead.
    let shown = window.shown.rows.clone();
    repo.commit("f.txt", "made since", 1_800_000_000);
    let cost = window.refresh();
    assert_eq!(cost.read, 1, "{cost:?}");
    assert!(cost.walked > 2_200);
    assert!(!window.shown.rows.same_history(&shown));
    assert_eq!(window.shown.rows[0].subject, "made since");
    assert!(
        std::sync::Arc::ptr_eq(&window.shown.rows[1], &shown[0]),
        "the commits shown are shared, not kept twice"
    );
    assert_eq!(window.refresh(), STILL);

    // A stash: its commit and the one inside it.
    std::fs::write(repo.0.join("f.txt"), "work\n").expect("edit");
    repo.git(&["stash", "push", "-q", "-m", "kept work"]);
    assert_eq!(window.refresh().read, 2);
    // Another scope, first parents alone: walked again, from the commits at hand.
    window.scope = Some(Scope::Current);
    let cost = window.refresh();
    assert!(cost.walked > 0 && cost.read < 5, "{cost:?}");
    window.config = first_parent_config(&repo);
    let cost = window.refresh();
    assert!(cost.walked > 0 && cost.read < 5, "{cost:?}");
    assert_eq!(window.refresh(), STILL);

    // With in-process reads off git walks it, every time.
    inproc::set_enabled(false);
    assert!(window.refresh().read > 1_000);
    assert!(window.refresh().read > 1_000);
    inproc::set_enabled(true);
    ctrlgit_core::repo::set_history_lookahead(2);
}

/// How far each branch is from its upstream is counted for the two commits once: twenty branches far
/// from theirs cost one read, and then only the one that moves does.
#[test]
fn repo_refresh__a_branch_that_did_not_move_is_not_counted_against_its_upstream_again() {
    let _turn = turn();
    inproc::set_enabled(true);
    let repo = long_line("counted_once", 60);
    repo.git(&["update-ref", "refs/remotes/origin/main", "main~40"]);
    repo.git(&[
        "config",
        "remote.origin.url",
        "https://example.invalid/x.git",
    ]);
    repo.git(&[
        "config",
        "remote.origin.fetch",
        "+refs/heads/*:refs/remotes/origin/*",
    ]);
    for n in 0..20 {
        let name = format!("topic{n}");
        repo.git(&["branch", "--no-track", &name, &format!("main~{n}")]);
        repo.git(&["branch", "-q", "--set-upstream-to=origin/main", &name]);
    }
    let counted = || ctrlgit_core::git::inproc_state::branches_counted();
    let ahead = |window: &Window, name: &str| {
        let branch = window.shown.branches.iter().find(|b| b.name == name);
        let upstream = branch.and_then(|branch| branch.upstream.as_ref());
        upstream.map(|upstream| (upstream.ahead, upstream.behind))
    };
    let mut window = Window::open(&repo, 100);
    let before = counted();
    std::fs::write(repo.0.join("f.txt"), "edited\n").expect("edit");
    window.refresh();
    assert_eq!(counted(), before, "nothing moved");
    assert_eq!(ahead(&window, "topic0"), Some((40, 0)));
    assert_eq!(ahead(&window, "topic19"), Some((21, 0)));
    repo.git(&["branch", "-f", "topic3", "main~50"]);
    window.refresh();
    assert_eq!(counted(), before + 1, "the one that moved");
    assert_eq!(ahead(&window, "topic3"), Some((0, 10)));
    // Nor taken from what was counted, when all is read from the disk again.
    let before = counted() - 1;
    inproc::read_from_the_disk(repo.root());
    window.refresh();
    assert!(counted() > before + 20);
    let before = counted() - 1;
    // The history cut elsewhere counts otherwise, with no branch moved.
    let at = repo.git(&["rev-parse", "main~5"]);
    repo.git(&["replace", "--graft", &at]);
    window.refresh();
    assert!(counted() > before + 1);
}

/// git writes other parents for the commits of a folder and of a shallow clone: given again to the
/// walk in process, whole branches would be missing.
#[test]
fn repo_refresh__rows_git_gave_are_never_given_again() {
    let _turn = turn();
    inproc::set_enabled(true);
    let repo = TestRepo::new("rows_of_git");
    repo.commit("a.txt", "one", 1_700_000_000);
    repo.commit("src.txt", "two", 1_700_000_060);
    repo.commit("a.txt", "three", 1_700_000_120);
    repo.commit("src.txt", "four", 1_700_000_180);
    let mut window = Window::open(&repo, 100);
    let whole = window.shown.rows.len();
    assert!(whole >= 4);

    window.filter = Some(Filter::Path {
        path: "src.txt".into(),
        renamed_from: Vec::new(),
    });
    window.refresh();
    let of_the_file = window.shown.rows.len();
    assert!(of_the_file < whole);
    assert!(
        window
            .shown
            .rows
            .iter()
            .all(|row| !row.walked_at.is_known())
    );
    // Nor taken for the history of the file as it stays: git reads it again.
    assert!(window.refresh().read > 0);
    window.filter = None;
    assert_eq!(window.refresh().read, whole, "all read from their objects");
    assert_eq!(window.shown.rows.len(), whole);

    // A clone cut short, and then completed with no reference moved.
    let shallow = TestRepo::new("rows_of_a_shallow_clone");
    let origin = format!("file://{}", repo.root());
    shallow.git(&["fetch", "-q", "--depth", "2", &origin, "HEAD"]);
    shallow.git(&["reset", "-q", "--hard", "FETCH_HEAD"]);
    let mut window = Window::open(&shallow, 100);
    let cut = window.shown.rows.len();
    assert!(cut < whole, "{cut} of {whole}");
    shallow.git(&["fetch", "-q", "--unshallow", &origin, "HEAD"]);
    window.refresh();
    assert_eq!(window.shown.rows.len(), whole);
}

/// The history can move and its files look the same: a replaced object is no reference shown, and
/// grafts are in no file the refresh looks at.
#[test]
fn repo_refresh__a_history_cut_with_no_reference_moved_is_read_again() {
    let _turn = turn();
    inproc::set_enabled(true);
    let repo = TestRepo::new("cut_history");
    for (n, subject) in ["one", "two", "three", "four"].iter().enumerate() {
        repo.commit("a.txt", subject, 1_700_000_000 + 60 * n as i64);
    }
    let mut window = Window::open(&repo, 100);
    let whole = window.shown.rows.len();
    assert_eq!(window.refresh(), STILL);
    let second = repo.git(&["rev-parse", "HEAD~1"]);
    let grafts = repo.0.join(".git/info/grafts");
    std::fs::create_dir_all(repo.0.join(".git/info")).expect("the folder");
    std::fs::write(&grafts, format!("{}\n", second.trim())).expect("a graft");
    window.refresh();
    assert_eq!(window.shown.rows.len(), 2, "cut at the graft");
    std::fs::remove_file(&grafts).expect("no graft");
    window.refresh();
    assert_eq!(window.shown.rows.len(), whole);

    repo.git(&["replace", "--graft", second.trim()]);
    window.refresh();
    assert_eq!(window.shown.rows.len(), 2, "cut by the replaced commit");
    repo.git(&["replace", "-d", second.trim()]);
    window.refresh();
    assert_eq!(window.shown.rows.len(), whole);
}

/// A commit lost under the ones shown (a disk error): the refresh keeps giving those, and says what is
/// missing once it is looked at again from nothing.
#[test]
fn repo_refresh__a_commit_lost_is_said_when_all_is_read_again() {
    let _turn = turn();
    inproc::set_enabled(true);
    let repo = TestRepo::new("lost_commit");
    for (n, subject) in ["one", "two", "three", "four"].iter().enumerate() {
        repo.commit("a.txt", subject, 1_700_000_000 + 60 * n as i64);
    }
    let mut window = Window::open(&repo, 100);
    let lost = window.shown.rows[2].hash.clone();
    let object = repo
        .0
        .join(".git/objects")
        .join(&lost[..2])
        .join(&lost[2..]);
    let aside = repo.0.join(".git/lost");
    std::fs::rename(&object, &aside).expect("a loose commit");
    // As F5 does: the handles kept have it still.
    inproc::read_from_the_disk(repo.root());
    let (state, _) = window.read(&Shown::default());
    let subjects = |state: &RepoState| -> Vec<String> {
        state.rows.iter().map(|row| row.subject.clone()).collect()
    };
    assert_eq!(subjects(&state), ["four", "three"]);
    let said = &state.unread[0];
    assert!(said.why.contains(&lost), "{}", said.why);
    // Those rows are of no still history: the commit may be back, and moves no reference.
    window.shown = state;
    std::fs::rename(&aside, &object).expect("back, as after a fetch");
    window.refresh();
    assert_eq!(
        subjects(&window.shown)[..4],
        ["four", "three", "two", "one"]
    );
    assert!(window.shown.unread.is_empty());
}

/// The longest command line of the git commands run in `repo` since the log was cleared.
fn longest_command_line(repo: &TestRepo) -> usize {
    get_git_command_log()
        .iter()
        .filter(|entry| entry.repo_path == repo.root())
        .map(|entry| entry.command.len())
        .max()
        .unwrap_or(0)
}

/// A search typed in a repository with 1 000 tags whose name it matches, and the graph and the
/// search with a branch muted among 1 000: each named every ref on one command line, which
/// cannot start on Windows past 32 767 characters (git's error was swallowed: no result, or no
/// graph). The refs now go on git's standard input.
#[test]
fn a_thousand_refs_in_a_search_or_a_muted_scope_go_on_gits_standard_input() {
    let _turn = turn();
    let repo = TestRepo::new("thousand_refs");
    let mut stream = String::new();
    for n in 0..1000 {
        stream.push_str(&format!(
            "commit refs/heads/main\nmark :{}\ncommitter A <a@example.invalid> {} +0000\n\
             data 12\ncommit {n:05}\n{}M 100644 inline f.txt\ndata 6\n{n:05}\n\n",
            n + 1,
            1_700_000_000 + n * 60,
            if n == 0 {
                String::new()
            } else {
                format!("from :{n}\n")
            },
        ));
    }
    let mut import = common::git();
    import
        .args(["fast-import", "--quiet"])
        .current_dir(&repo.0)
        .stdin(std::process::Stdio::piped());
    let mut child = import.spawn().expect("run git fast-import");
    std::io::Write::write_all(&mut child.stdin.take().expect("input"), stream.as_bytes())
        .expect("write the history");
    assert!(child.wait().expect("git fast-import").success());
    repo.git(&["reset", "-q", "--hard", "main"]);
    let hashes: Vec<String> = repo
        .git(&["rev-list", "--reverse", "main"])
        .lines()
        .map(str::to_string)
        .collect();
    let mut refs = String::new();
    for (n, hash) in hashes.iter().enumerate() {
        refs.push_str(&format!(
            "create refs/tags/release-candidate-{n:04} {hash}\n\
             create refs/heads/topic/a-branch-of-the-team-{n:04} {hash}\n"
        ));
    }
    let mut update = common::git();
    update
        .args(["update-ref", "--stdin"])
        .current_dir(&repo.0)
        .stdin(std::process::Stdio::piped());
    let mut child = update.spawn().expect("run git update-ref");
    std::io::Write::write_all(&mut child.stdin.take().expect("input"), refs.as_bytes())
        .expect("write the refs");
    assert!(child.wait().expect("git update-ref").success());

    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        clear_git_command_log();
        let (found, _) = common::found(repo.root(), "release-candidate", None);
        assert_eq!(found.len(), 1000, "in process {in_process}");
        assert!(
            longest_command_line(&repo) < 24_000,
            "in process {in_process}: {}",
            longest_command_line(&repo)
        );

        let mut visible: Vec<String> = (1..1000)
            .map(|n| format!("refs/heads/topic/a-branch-of-the-team-{n:04}"))
            .collect();
        visible.push("refs/heads/main".to_string());
        let muted = Scope::Muted {
            visible_refs: visible,
            muted_branches: vec!["topic/a-branch-of-the-team-0000".to_string()],
            muted_tags: vec!["release-candidate-0000".to_string()],
            muted_stashes: Vec::new(),
            hide_tags: false,
            hide_stashes: false,
        };
        clear_git_command_log();
        let graph = full_read(&repo, 3000, None, Some(&muted));
        assert_eq!(graph.rows.len(), 1000, "in process {in_process}");
        let (found, _) = common::found(repo.root(), "commit 00099", Some(&muted));
        assert_eq!(found.len(), 1, "in process {in_process}");
        assert!(
            longest_command_line(&repo) < 24_000,
            "in process {in_process}: {}",
            longest_command_line(&repo)
        );
    }
    inproc::set_enabled(true);
}

/// A line of 14 commits, a minute apart, whose ninth from the top is written with `headers`
/// (`encoding …`) and a message in Latin-1 bytes: past the first page of three rows and what it
/// reads ahead.
fn line_with_an_encoded_commit(name: &str, headers: &[u8]) -> TestRepo {
    let repo = TestRepo::new(name);
    let mut date = 1_700_000_000;
    for i in 0..5 {
        date += 60;
        repo.commit("a.txt", &format!("before {i}"), date);
    }
    date += 60;
    let parent = repo.git(&["rev-parse", "HEAD"]);
    let encoded = common::encoded_commit(
        &repo.0,
        &parent,
        date,
        common::LATIN1_AUTHOR,
        headers,
        common::LATIN1_MESSAGE,
    );
    repo.git(&["reset", "-q", "--hard", &encoded]);
    for i in 0..8 {
        date += 60;
        repo.commit("a.txt", &format!("after {i}"), date);
    }
    repo
}

/// Loads `repo` from 3 rows in pages of 3 in process: the git commands the pages ran, and the
/// rows they gave against a full read of as many rows with git.
fn page_through(repo: &TestRepo) -> Vec<String> {
    inproc::set_enabled(true);
    let mut state = full_read(repo, 3, None, None);
    let mark = ctrlgit_core::get_git_command_log()
        .last()
        .map_or(0, |entry| entry.id);
    while state.has_more {
        let cursor = state
            .history
            .take()
            .expect("a cursor while there are more rows");
        match load_more_history(repo.root(), cursor, 3) {
            HistoryPage::More {
                rows,
                has_more,
                cursor,
                ..
            } => {
                state.rows.append(rows);
                state.has_more = has_more;
                state.history = cursor;
            }
            HistoryPage::Reload => panic!("a full read asked after {} rows", state.rows.len()),
        }
    }
    let commands: Vec<String> = get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > mark && entry.repo_path == repo.root())
        .map(|entry| entry.command)
        .collect();
    inproc::set_enabled(false);
    let with_git = rows(&full_read(repo, state.rows.len(), None, None));
    inproc::set_enabled(true);
    assert_eq!(
        rows(&state),
        with_git,
        "the rows paged in process against git's"
    );
    assert!(
        state.rows.iter().any(|r| r.subject.starts_with("Caf")),
        "the commit in another encoding is among the rows"
    );
    commands
}

#[test]
fn graph_load_more__a_latin1_commit_past_the_first_page_is_read_in_process_without_a_full_read() {
    let _turn = turn();
    let repo = line_with_an_encoded_commit("latin1-page", b"encoding ISO-8859-1\n");
    let commands = page_through(&repo);
    assert!(commands.is_empty(), "{commands:?}");
    let full = full_read(&repo, 20, None, None);
    let latin = full
        .rows
        .iter()
        .find(|r| r.subject.starts_with("Caf"))
        .unwrap();
    assert_eq!(latin.subject, "Cafè crème \u{80}\u{92}\u{9f} fin\u{a0}");
    assert_eq!(latin.author.to_string(), "José Müller");
}

#[test]
fn graph_load_more__a_commit_in_another_encoding_is_read_by_git_alone_and_the_walk_goes_on() {
    let _turn = turn();
    let repo = line_with_an_encoded_commit("latin2-page", b"encoding ISO-8859-2\n");
    let commands = page_through(&repo);
    // One `git log --no-walk` for that commit, and no full read nor `--skip`.
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert!(
        commands[0].contains("log --no-walk --stdin"),
        "{commands:?}"
    );
    let full = full_read(&repo, 20, None, None);
    let latin2 = full
        .rows
        .iter()
        .find(|r| r.subject.starts_with("Caf"))
        .unwrap();
    // 0xE8 is č in ISO-8859-2.
    assert!(
        latin2.subject.starts_with("Cafč crčme"),
        "{}",
        latin2.subject
    );
}

#[test]
fn graph_load_more__a_failed_in_process_read_past_the_first_page_reads_on_with_git() {
    let _turn = turn();
    let repo = long_line("in-process-fails", 12);
    inproc::set_enabled(true);
    let mut state = full_read(&repo, 3, None, None);
    // A grafts file the history's fingerprint does not see: the in-process walk refuses to go on
    // (git's parents could differ), which is no matter of encoding.
    let grafts = repo.0.join(".git").join("info").join("grafts");
    std::fs::create_dir_all(grafts.parent().unwrap()).expect("create .git/info");
    std::fs::write(&grafts, "").expect("write grafts");
    let page = load_more_history(repo.root(), state.history.take().unwrap(), 3);
    assert!(matches!(page, HistoryPage::Reload), "{page:?}");
    // The full read that follows is git's, and its pages skip what is shown.
    let mut state = full_read(&repo, 6, None, None);
    let mark = ctrlgit_core::get_git_command_log()
        .last()
        .map_or(0, |entry| entry.id);
    match load_more_history(repo.root(), state.history.take().unwrap(), 3) {
        HistoryPage::More { rows, .. } => assert_eq!(rows.len(), 3),
        HistoryPage::Reload => panic!("the page after the full read asked for another"),
    }
    let commands: Vec<String> = get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > mark && entry.repo_path == repo.root())
        .map(|entry| entry.command)
        .collect();
    // One git, which skips the rows git has read (those shown and the ones read ahead).
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert!(commands[0].contains("log -z --skip="), "{commands:?}");
}

#[test]
fn graph_show__the_graph_of_a_sha256_repository_is_what_git_log_gives() {
    // The in-process reads leave a SHA-256 repository to git (gix is built for SHA-1 alone): its
    // graph is still git's, read whole and in pages.
    let _turn = turn();
    let repo = TestRepo::new_with("sha256", &["--object-format=sha256"]);
    let mut date = 1_700_000_000;
    let mut tick = || {
        date += 60;
        date
    };
    for i in 0..6 {
        repo.commit("main.txt", &format!("main {i}"), tick());
    }
    repo.git(&["checkout", "-q", "-b", "feature", "main~3"]);
    for i in 0..4 {
        repo.commit("feature.txt", &format!("feature {i}"), tick());
    }
    repo.git(&["checkout", "-q", "main"]);
    repo.commit("main.txt", "main after", tick());
    repo.git(&["merge", "-q", "--no-ff", "-m", "merge feature", "feature"]);
    repo.git(&["tag", "v1", "main~2"]);
    let with_git: Vec<(String, Vec<String>, String, String, String, i64)> = {
        use ctrlgit_core::git::parse::{LOG_FORMAT, parse_log};
        let format = format!("--format={LOG_FORMAT}");
        let out = repo.git(&[
            "log",
            "-z",
            &format,
            "--branches",
            "--remotes",
            "--tags",
            "HEAD",
        ]);
        parse_log(&out)
            .into_iter()
            .map(|c| (c.hash, c.parents, c.subject, c.author, c.email, c.date))
            .collect()
    };
    assert_eq!(with_git.len(), 12);
    assert_eq!(with_git[0].0.len(), 64, "SHA-256 ids");
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let state = full_read(&repo, 1000, None, None);
        let graph: Vec<_> = state
            .rows
            .iter()
            .map(|r| {
                (
                    r.hash.clone(),
                    r.parents.clone(),
                    r.subject.clone(),
                    r.author.to_string(),
                    r.email.to_string(),
                    r.date,
                )
            })
            .collect();
        assert_eq!(graph, with_git, "in process: {in_process}");
        assert_pages_match_full_reads(&repo, 3, &[2, 3], None, None);
    }
    inproc::set_enabled(true);
}

#[test]
fn graph_show__rows_are_utf8_whatever_i18n_log_output_encoding_says() {
    // `i18n.logOutputEncoding` makes git write commit text in another encoding: every read of a
    // commit's text asks git for UTF-8 (`--encoding=UTF-8`), as the in-process reads give it.
    let _turn = turn();
    let repo = TestRepo::new("log-output-encoding");
    repo.commit("a.txt", "first", 1_700_000_000);
    std::fs::write(repo.0.join("b.txt"), "b\n").expect("write file");
    repo.git(&["add", "b.txt"]);
    git(
        &repo.0,
        &[
            "-c",
            "user.name=Zoë Brontë",
            "commit",
            "-qm",
            "Été déjà vu\n\nCorps écrit",
        ],
        Some(1_700_000_060),
    );
    repo.git(&["config", "i18n.logOutputEncoding", "ISO-8859-1"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    // git alone writes Latin-1 now.
    let raw = common::git()
        .args(["log", "-1", "--format=%s"])
        .current_dir(&repo.0)
        .output()
        .expect("run git");
    assert!(
        std::str::from_utf8(&raw.stdout).is_err(),
        "{:?}",
        raw.stdout
    );

    let subject = "Été déjà vu";
    for in_process in [false, true] {
        inproc::set_enabled(in_process);
        let state = full_read(&repo, 10, None, None);
        let row = &state.rows[0];
        assert_eq!(row.subject, subject, "in process: {in_process}");
        assert_eq!(
            row.author.to_string(),
            "Zoë Brontë",
            "in process: {in_process}"
        );
        assert_eq!(row.description, "Corps écrit", "in process: {in_process}");
        let (found, _) = common::found(repo.root(), "déjà", None);
        assert_eq!(found.len(), 1, "in process: {in_process}");
        assert_eq!(found[0].subject, subject, "in process: {in_process}");
    }
    inproc::set_enabled(true);
    let root = repo.root();
    let detail = ctrlgit_core::repo::get_commit_detail_cli(root, &head)
        .expect("git show")
        .expect("the commit");
    assert_eq!(
        (detail.subject.as_str(), detail.author.as_str()),
        (subject, "Zoë Brontë")
    );
    let history = ctrlgit_core::ops::file_history(root, "b.txt", None).expect("the file's history");
    assert_eq!(history[0].subject, subject);
    assert_eq!(history[0].author, "Zoë Brontë");
    assert!(
        ctrlgit_core::ops::commit_message(root, &head)
            .expect("the message to reword")
            .starts_with(subject)
    );
    let plan =
        ctrlgit_core::interactive_rebase::cherry_pick_plan(root, std::slice::from_ref(&head))
            .expect("the plan");
    assert_eq!(
        (plan[0].subject(), plan[0].author.as_str()),
        (subject, "Zoë Brontë")
    );
    let authors = ctrlgit_core::commit_message::repository_authors(root, 10).expect("authors");
    assert!(
        authors.iter().any(|a| a.name == "Zoë Brontë"),
        "{authors:?}"
    );
}

/// Under *solo* the stashes made on the commits shown are shown. One of them can bring up a commit
/// that was further down (a clock behind: `main` is dated 400, 300, 200 over 500, 450), with a stash
/// of its own: it was left out though its commit was among the rows, until the rows were read again
/// with more of them. Found by the proof of the graph (`graph_shown.rs`, 0.37).
#[test]
fn graph_solo__a_stash_on_a_commit_that_another_stash_brings_up_is_shown() {
    let _turn = turn();
    let repo = TestRepo::new("solo_stash_brought_up");
    for (at, date) in [450, 500, 200, 300, 400].into_iter().enumerate() {
        repo.commit("f.txt", &format!("c{at}"), 1_700_000_000 + date);
    }
    let made = |message: &str, parents: &[&str], date: i64| {
        let mut args = vec!["commit-tree", "HEAD^{tree}", "-m", message];
        for parent in parents {
            args.extend(["-p", parent]);
        }
        git(&repo.0, &args, Some(1_700_000_000 + date))
            .trim()
            .to_string()
    };
    for (name, base, date) in [("first", "HEAD~3", 1_000), ("second", "HEAD~4", 900)] {
        let index = made(&format!("index on {name}"), &[base], date);
        let stash = made(&format!("WIP on {name}"), &[base, &index], date);
        repo.git(&["stash", "store", "-q", "-m", name, &stash]);
    }
    let solo = Scope::Refs {
        refs: vec!["refs/heads/main".into()],
    };
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        for limit in 1..=7 {
            let state = assemble_repo_state(
                repo.root(),
                limit,
                None,
                Some(&solo),
                &CtrlGitConfig::default(),
            )
            .expect("read the graph");
            let shown = |hash: &str| state.rows.iter().any(|row| row.hash == hash);
            for stash in &state.stashes {
                let base = stash.parent_hash.as_deref().expect("its commit");
                assert!(
                    !shown(base) || shown(&stash.hash),
                    "in process {in_process}, limit {limit}: {} is left out: {:?}",
                    stash.message,
                    rows(&state)
                );
            }
        }
    }
    inproc::set_enabled(true);
}

/// Where git reads the history (a shallow clone, a path, in-process reads off) it does it in more
/// than one command, each going on where the one before stopped (`--skip`). A commit made between
/// two of them pushed the others down by one, and the last one read came twice. Found by the proof
/// of the graph (`graph_shown.rs`, 0.37).
#[cfg(unix)]
#[test]
fn graph_load_more__a_commit_made_while_git_reads_the_history_shows_none_twice() {
    use std::os::unix::fs::PermissionsExt;
    let _turn = turn();
    let repo = TestRepo::new("moved_while_read");
    for at in 0..40 {
        repo.commit("f.txt", &format!("c{at}"), 1_700_000_960 + at);
    }
    // A child dated seven commits after its parent, the last of those read at once: the page goes
    // on to it, and one more read tells whether there are others.
    let old = |parent: &str, date: i64| {
        let args = ["commit-tree", "HEAD^{tree}", "-p", parent, "-m", "side"];
        git(&repo.0, &args, Some(1_700_000_000 + date))
    };
    let parent = old("HEAD~39", 1_000);
    let child = old(&parent, 993);
    repo.git(&["tag", "parent", &parent]);
    repo.git(&["branch", "child", &child]);
    let made = [
        "commit-tree",
        "HEAD^{tree}",
        "-p",
        "HEAD",
        "-m",
        "meanwhile",
    ];
    let made = repo.git(&made);
    let program = common::git().get_program().to_string_lossy().to_string();
    let once = repo.0.join(".git").join("moved");
    let wrapper = repo.0.join(".git").join("git-that-moves");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\ncase \"$*\" in *--skip=*) [ -e '{once}' ] || {{ : > '{once}'; \
             {program} -C '{root}' update-ref refs/heads/main {made}; }};; esac\nexec {program} \"$@\"\n",
            once = once.display(),
            root = repo.root(),
        ),
    )
    .expect("write the wrapper");
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    inproc::set_enabled(false);
    ctrlgit_core::git::exec::set_git_executable(Some(&wrapper));
    let read = assemble_repo_state(repo.root(), 5, None, None, &CtrlGitConfig::default());
    ctrlgit_core::git::exec::set_git_executable(None);
    inproc::set_enabled(true);
    let state = read.expect("read the graph");
    assert!(once.exists(), "the history was read in one command");
    let mut ids: Vec<&str> = state.rows.iter().map(|row| row.hash.as_str()).collect();
    let shown = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(
        ids.len(),
        shown,
        "a commit is shown twice: {:?}",
        rows(&state).0
    );
    assert!(
        ids.contains(&made.as_str()),
        "the commit made meanwhile is there"
    );
}

/// With a branch hidden, commits of one second came in one order read in process and in another read
/// by git (a path, a shallow clone), which was given the tags and `HEAD` before the branches.
#[test]
fn graph_hide_ref__commits_of_one_second_come_in_one_order_whoever_reads() {
    let _turn = turn();
    let repo = TestRepo::new("one_second");
    repo.commit("f.txt", "base", 1_700_000_000);
    for branch in ["a", "b", "c", "hidden"] {
        repo.git(&["checkout", "-q", "-b", branch, "main"]);
        repo.commit("f.txt", branch, 1_700_000_060);
        repo.git(&["tag", &format!("on-{branch}"), "main"]);
    }
    let lone = ["commit-tree", "HEAD^{tree}", "-p", "main", "-m", "tagged"];
    let lone = git(&repo.0, &lone, Some(1_700_000_060));
    repo.git(&["tag", "lone", &lone]);
    repo.git(&["checkout", "-q", "b"]);
    for muted_tags in [vec![], vec!["on-a".to_string()]] {
        let muted = Scope::Muted {
            visible_refs: Vec::new(),
            muted_branches: vec!["hidden".to_string()],
            muted_tags,
            muted_stashes: Vec::new(),
            hide_tags: false,
            hide_stashes: false,
        };
        let subjects = |in_process: bool| -> Vec<String> {
            inproc::set_enabled(in_process);
            let state = full_read(&repo, 50, None, Some(&muted));
            state.rows.iter().map(|row| row.subject.clone()).collect()
        };
        let here = subjects(true);
        assert_eq!(here, ["a", "b", "c", "tagged", "base"]);
        assert_eq!(subjects(false), here, "read by git");
    }
    inproc::set_enabled(true);
}

/// A commit dated before 1970 is at the top for `git log`, which reads the date as an enormous one,
/// and was under all the others in the graph read in process.
#[test]
fn graph_show__a_commit_dated_before_1970_is_where_git_log_puts_it() {
    let _turn = turn();
    let repo = TestRepo::new("before_1970");
    repo.commit("f.txt", "first", 1_700_000_000);
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    let first = repo.git(&["rev-parse", "HEAD"]);
    for (branch, date) in [("older", -90_000), ("old", -5_000)] {
        let commit = repo.0.join(".git").join("old-commit");
        std::fs::write(
            &commit,
            format!(
                "tree {tree}\nparent {first}\nauthor A <a@example.invalid> 1700000000 +0000\n\
                 committer A <a@example.invalid> {date} +0000\n\n{branch}\n"
            ),
        )
        .expect("write the commit");
        let file = commit.to_str().expect("UTF-8 path");
        let args = ["hash-object", "-t", "commit", "--literally", "-w", file];
        let id = repo.git(&args);
        repo.git(&["branch", branch, &id]);
    }
    repo.commit("f.txt", "second", 1_700_000_060);
    let log = repo.git(&["log", "--branches", "--format=%s"]);
    let log: Vec<&str> = log.lines().collect();
    assert_eq!(log, ["old", "older", "second", "first"], "git log");
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let state = full_read(&repo, 50, None, None);
        let shown: Vec<&str> = state.rows.iter().map(|row| row.subject.as_str()).collect();
        assert_eq!(shown, log, "in process {in_process}");
    }
    inproc::set_enabled(true);
}

/// With a branch hidden the tags were given to git by name: one whose name is not UTF-8 was not
/// found, and the commits only it has were missing with nothing said.
#[cfg(target_os = "linux")]
#[test]
fn graph_hide_ref__a_tag_whose_name_is_not_utf8_keeps_its_commits() {
    use std::os::unix::ffi::OsStrExt;
    let _turn = turn();
    let repo = TestRepo::new("latin1_tag");
    repo.commit("a.txt", "one", 1_700_000_000);
    repo.git(&["branch", "hidden"]);
    repo.git(&["checkout", "-q", "--detach"]);
    repo.commit("a.txt", "only the tag has it", 1_700_000_100);
    let only = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "main"]);
    let mut update = common::git();
    let name = std::ffi::OsStr::from_bytes(b"refs/tags/caf\xe9");
    update.current_dir(&repo.0).arg("update-ref").arg(name);
    assert!(update.arg(&only).status().expect("git").success());
    let muted = Scope::Muted {
        visible_refs: Vec::new(),
        muted_branches: vec!["hidden".to_string()],
        muted_tags: Vec::new(),
        muted_stashes: Vec::new(),
        hide_tags: false,
        hide_stashes: false,
    };
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let state = full_read(&repo, 50, None, Some(&muted));
        let shown: Vec<&str> = state.rows.iter().map(|row| row.subject.as_str()).collect();
        assert_eq!(shown, ["only the tag has it", "one"], "{in_process}");
    }
    inproc::set_enabled(true);
}

/// The branch a remote names its own (`origin/HEAD`) is in no list, and git starts from it in its place
/// among the remote branches: the search started from it last, and listed commits of one second in
/// another order than the graph.
#[test]
fn graph_filter_search__commits_of_one_second_are_listed_as_the_graph_has_them() {
    let _turn = turn();
    let repo = TestRepo::new("origin_head");
    repo.commit("f.txt", "base", 1_700_000_000);
    for branch in ["a", "z"] {
        repo.git(&["checkout", "-q", "--detach", "main"]);
        repo.commit("f.txt", &format!("found {branch}"), 1_700_000_060);
        repo.git(&[
            "update-ref",
            &format!("refs/remotes/origin/{branch}"),
            "HEAD",
        ]);
    }
    repo.git(&["checkout", "-q", "main"]);
    let head = "refs/remotes/origin/HEAD";
    repo.git(&["symbolic-ref", head, "refs/remotes/origin/z"]);
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let state = full_read(&repo, 50, None, None);
        let graph: Vec<&str> = state.rows.iter().map(|row| row.subject.as_str()).collect();
        assert_eq!(graph, ["found z", "found a", "base"], "{in_process}");
        let (found, _) = common::found(repo.root(), "found", None);
        let found: Vec<&str> = found.iter().map(|row| row.subject.as_str()).collect();
        assert_eq!(found, graph[..2], "{in_process}");
    }
    inproc::set_enabled(true);
}

/// Two writes of a branch in one tick of a coarse clock leave its file the same size and time.
#[test]
fn repo_refresh__a_branch_moved_within_one_tick_of_the_clock_is_seen() {
    let _turn = turn();
    inproc::set_enabled(true);
    let repo = TestRepo::new("one_tick");
    for (n, subject) in ["one", "two", "three", "four"].iter().enumerate() {
        repo.commit("a.txt", subject, 1_700_000_000 + 60 * n as i64);
    }
    let (now, before) = (
        repo.git(&["rev-parse", "HEAD"]),
        repo.git(&["rev-parse", "HEAD~1"]),
    );
    let branch = repo.git(&["symbolic-ref", "HEAD"]);
    let file = repo.0.join(".git").join(branch.trim());
    let mut window = Window::open(&repo, 100);
    let date = std::fs::metadata(&file).unwrap().modified().unwrap();
    std::fs::write(&file, format!("{}\n", before.trim())).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(date)
        .unwrap();
    window.refresh();
    assert!(window.shown.rows.iter().all(|row| row.hash != now.trim()));
}

/// `main` of twelve commits, ten after its upstream.
fn ten_ahead(name: &str) -> TestRepo {
    let repo = TestRepo::new(name);
    for n in 0..12 {
        repo.commit("a.txt", &format!("m{n}"), 1_700_000_000 + 60 * n);
    }
    repo.git(&["branch", "base", "main~10"]);
    repo.git(&["branch", "-q", "-u", "base", "main"]);
    repo
}

/// The rows, and how far `main` is ahead of its upstream: as read, and as git says them.
fn shown_and_gits(repo: &TestRepo, state: &RepoState) -> [(usize, String); 2] {
    let main = state.branches.iter().find(|branch| branch.name == "main");
    let ahead = main.and_then(|main| main.upstream.as_ref());
    let ahead = ahead.map_or_else(String::new, |far| match far.behind {
        0 => format!("[ahead {}]", far.ahead),
        behind => format!("[ahead {}, behind {behind}]", far.ahead),
    });
    let log = repo.git(&["log", "--branches", "--format=%H"]);
    let track = [
        "for-each-ref",
        "--format=%(upstream:track)",
        "refs/heads/main",
    ];
    [
        (state.rows.len(), ahead),
        (log.lines().count(), repo.git(&track).trim().to_string()),
    ]
}

/// A commit replaced (`git replace`) while the repository is open, and put back: the graph and the
/// count of the branch are git's at the next refresh, and so are the refreshes after it.
#[test]
fn repo_refresh__a_commit_replaced_or_put_back_while_open_is_read_as_git_reads_it() {
    let _turn = turn();
    inproc::set_enabled(true);
    let repo = ten_ahead("replaced_while_open");
    repo.git(&["replace", "--graft", "main~3", "main~8"]);
    inproc::forget_repository(repo.root());
    let mut window = Window::open(&repo, 100);
    let replaced = repo.git(&["rev-parse", "main~3"]);
    let mut seen = Vec::new();
    let mut look = |window: &Window, when: &str| {
        let [shown, gits] = shown_and_gits(&repo, &window.shown);
        seen.push((when.to_string(), shown, gits));
    };
    look(&window, "opened with it");
    for round in 0..2 {
        repo.git(&["replace", "-d", replaced.trim()]);
        window.refresh();
        look(&window, &format!("{round}: put back"));
        repo.commit("a.txt", &format!("later {round}"), 1_700_100_000 + round);
        window.refresh();
        look(&window, &format!("{round}: a commit after"));
        let parent = format!("{}~4", replaced.trim());
        repo.git(&["replace", "--graft", replaced.trim(), &parent]);
        window.refresh();
        look(&window, &format!("{round}: replaced"));
    }
    let wrong: Vec<_> = (seen.iter())
        .filter(|(_, shown, gits)| shown != gits)
        .collect();
    assert!(wrong.is_empty(), "shown and git's: {wrong:#?}");
    let rows: Vec<usize> = seen.iter().map(|(_, shown, _)| shown.0).collect();
    assert_eq!(rows[..4], [8, 12, 13, 10], "{seen:#?}");
}

/// Replaced, or put back, as a refresh reads: the repository is as it was opened, and what goes by the
/// parents of a commit is left to git until it is opened again.
#[test]
fn repo_refresh__a_commit_replaced_as_it_reads_is_left_to_git() {
    use ctrlgit_core::git::inproc_state::{parents_of, refs_output};
    let _turn = turn();
    inproc::set_enabled(true);
    let repo = ten_ahead("replaced_as_it_reads");
    let root = repo.root();
    let commit = repo.git(&["rev-parse", "main~3"]);
    let other = repo.git(&["rev-parse", "main~8"]);
    let (commit, other) = (commit.trim(), other.trim());
    let in_process = || (parents_of(root, commit).is_ok(), refs_output(root).is_ok());
    inproc::forget_repository(root);
    assert_eq!(in_process(), (true, true), "nothing replaced");
    repo.commit("a.txt", "not counted yet", 1_700_100_000);
    repo.git(&["replace", "--graft", commit, other]);
    assert_eq!(in_process(), (false, false), "replaced");
    inproc::forget_repository(root);
    assert_eq!(in_process(), (false, true), "opened with it");
    repo.commit("a.txt", "nor this one", 1_700_100_060);
    repo.git(&["replace", "-d", commit]);
    assert_eq!(in_process(), (false, false), "put back");
    inproc::forget_repository(root);
    assert_eq!(in_process(), (true, true), "opened again");
    // By one, then by another.
    let replace = |parent: &str| {
        let parent = repo.git(&["rev-parse", parent]);
        repo.git(&["replace", "-f", "--graft", commit, parent.trim()]);
    };
    replace("main~7");
    inproc::forget_repository(root);
    assert_eq!(in_process(), (false, true), "opened with the first");
    repo.commit("a.txt", "the last one", 1_700_100_120);
    replace("main~11");
    assert_eq!(in_process(), (false, false), "by another");
}

/// With `core.useReplaceRefs` off nothing is replaced: the repository is not opened again, nor its
/// branches counted, at each refresh. Nor for a reference there that names another one.
#[test]
fn repo_refresh__replaced_objects_that_are_not_used_have_nothing_read_again() {
    use ctrlgit_core::git::inproc_state::branches_counted;
    let _turn = turn();
    inproc::set_enabled(true);
    for unused in ["the setting", "a symbolic reference"] {
        let repo = ten_ahead(&format!("not_used_{}", unused.len()));
        let commit = repo.git(&["rev-parse", "main~3"]);
        if unused == "the setting" {
            repo.git(&["config", "core.useReplaceRefs", "false"]);
            repo.git(&["replace", "--graft", "main~3", "main~8"]);
        } else {
            let name = format!("refs/replace/{}", commit.trim());
            repo.git(&["symbolic-ref", &name, "refs/heads/base"]);
        }
        let mut window = Window::open(&repo, 100);
        let counted = branches_counted();
        window.refresh();
        assert_eq!(branches_counted(), counted, "{unused}");
        // And it is not left to git.
        repo.commit("a.txt", "later", 1_700_100_000);
        window.refresh();
        assert_eq!(branches_counted(), counted + 1, "{unused}");
    }
}

/// What was read of a commit before it was replaced is not shown after.
#[test]
fn repo_refresh__the_details_of_a_commit_replaced_are_read_again() {
    let _turn = turn();
    inproc::set_enabled(true);
    let repo = ten_ahead("details_replaced");
    let mut window = Window::open(&repo, 100);
    let commit = repo.git(&["rev-parse", "main~3"]);
    let parents = || {
        let detail = ctrlgit_core::repo::get_commit_detail(repo.root(), commit.trim());
        detail.expect("read").expect("its details").parents
    };
    let was = parents();
    let other = repo.git(&["rev-parse", "main~8"]);
    repo.git(&["replace", "--graft", commit.trim(), other.trim()]);
    window.refresh();
    assert_eq!(parents(), [other.trim()], "before: {was:?}");
}

/// Where a file says that a commit has no parents, or others, and they are on the disk all the same, a
/// branch is as far from its upstream as git counts it.
#[test]
fn branch_tracking_status__a_history_cut_by_a_file_is_counted_as_git_counts_it() {
    let _turn = turn();
    inproc::set_enabled(true);
    let mut wrong = Vec::new();
    for file in ["shallow", "info/grafts"] {
        let repo = ten_ahead(&format!("cut_by_{}", file.replace('/', "_")));
        let at = repo.git(&["rev-parse", "main~3"]);
        let file = repo.0.join(".git").join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut window = Window::open(&repo, 100);
        for cut in [true, false] {
            match cut {
                true => std::fs::write(&file, format!("{}\n", at.trim())).unwrap(),
                false => std::fs::remove_file(&file).unwrap(),
            }
            window.refresh();
            let [shown, gits] = shown_and_gits(&repo, &window.shown);
            if shown.1 != gits.1 || (gits.1 == "[ahead 10]") == cut {
                wrong.push(format!("{file:?}, cut {cut}: {} not {}", shown.1, gits.1));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
