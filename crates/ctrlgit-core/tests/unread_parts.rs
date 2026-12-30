//! What a refresh can't read is named, with the reason, and never shown as empty; and what is empty
//! for real is said to be nothing else (plan by roots, R2; phase 2 of 0.37). Each part is damaged by
//! itself, read in process and with git.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::ops;
use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, assemble_repo_state, refresh_repo_state};
use ctrlgit_core::types::{RepoPart, RepoState};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Repo {
    fn empty(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_unread_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).expect("create a repository");
        let repo = Self(ctrlgit_core::git::discover::canonical_path(&root).expect("its path"));
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.git(&["config", "maintenance.auto", "false"]);
        repo
    }

    /// Two commits, a branch at the first, a tag and a stash; and a change not staged.
    fn full(name: &str) -> Self {
        let repo = Self::empty(name);
        repo.commit("a.txt", "one\n", "first");
        repo.git(&["branch", "other"]);
        repo.git(&["tag", "v1"]);
        repo.commit("a.txt", "two\n", "second");
        repo.write("a.txt", "stashed\n");
        repo.git(&["stash", "push", "-q"]);
        repo.write("a.txt", "changed\n");
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("a UTF-8 path")
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).expect("write a file");
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.0, args)
    }

    fn commit(&self, file: &str, text: &str, message: &str) {
        self.write(file, text);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn state(&self) -> RepoState {
        assemble_repo_state(self.root(), 100, None, None, &CtrlGitConfig::default())
            .expect("the state")
    }

    fn refresh(&self, cursor: Option<&RefreshCursor>) -> (RefreshOutcome, RefreshCursor) {
        refresh_repo_state(
            self.root(),
            100,
            None,
            None,
            &CtrlGitConfig::default(),
            cursor,
        )
        .expect("the refresh")
    }

    /// Takes away the object `revision` names.
    fn lose(&self, revision: &str) -> String {
        let id = self.git(&["rev-parse", revision]).trim().to_string();
        let file = self.path(&format!(".git/objects/{}/{}", &id[..2], &id[2..]));
        #[cfg(windows)]
        {
            let mut writable = fs::metadata(&file).expect("the object").permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            writable.set_readonly(false);
            fs::set_permissions(&file, writable).expect("make it writable");
        }
        fs::remove_file(file).expect("remove the object");
        ctrlgit_core::git::inproc::forget_repository(self.root());
        id
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        ctrlgit_core::git::inproc::forget_repository(self.root());
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let done = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    String::from_utf8_lossy(&done.stdout).into_owned()
}

fn unread_parts(state: &RepoState) -> Vec<RepoPart> {
    state.unread.iter().map(|unread| unread.part).collect()
}

const A_LOST_COMMIT: &str = "1111111111111111111111111111111111111111";

/// A filter git can't do without, whose program is gone (Git LFS not installed), and a file of it
/// to be looked at again: `git status` fails.
fn a_filter_gone(repo: &Repo) {
    repo.write(".gitattributes", "*.bin filter=gone\n");
    repo.write("big.bin", "content\n");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "a filtered file"]);
    repo.git(&["config", "filter.gone.clean", "ctrlgit-no-such-program"]);
    repo.git(&["config", "filter.gone.required", "true"]);
    repo.write("big.bin", "CONTENT\n");
}

fn the_filter_back(repo: &Repo) {
    repo.git(&["config", "filter.gone.required", "false"]);
    repo.git(&["config", "--unset", "filter.gone.clean"]);
}

#[test]
fn repo_refresh__a_part_git_cannot_read_is_named_not_empty() {
    use RepoPart::*;
    type Damage = fn(&Repo);
    let cases: [(&str, Damage, &[RepoPart], &str); 8] = [
        ("changes", a_filter_gone, &[Changes], "filter 'gone' failed"),
        (
            "index",
            |repo| {
                let index = fs::read(repo.path(".git/index")).unwrap();
                fs::write(repo.path(".git/index"), &index[..index.len() / 2]).unwrap();
            },
            &[Changes],
            "",
        ),
        (
            "branches",
            // Every git command fails; not all of them are asked.
            |repo| repo.write(".git/packed-refs", "not a reference\n"),
            &[Branches],
            "packed-refs",
        ),
        (
            "history",
            |repo| {
                repo.lose("HEAD~1");
                repo.git(&["update-ref", "-d", "refs/tags/v1", "--no-deref"]);
                repo.git(&["update-ref", "-d", "refs/heads/other", "--no-deref"]);
            },
            &[History],
            "",
        ),
        (
            "commit",
            |repo| repo.write(".git/refs/heads/main", ""),
            &[Commit, Changes],
            "branch 'main' can't be read",
        ),
        (
            "stashes",
            |repo| {
                repo.lose("stash@{0}");
            },
            &[Stashes],
            "",
        ),
        (
            "stash",
            |repo| repo.write(".git/refs/stash", ""),
            &[Stashes],
            "refs/stash",
        ),
        (
            "submodules",
            |repo| {
                repo.write(
                    ".gitmodules",
                    "<<<<<<< HEAD\n[submodule \"a\"]\n\tpath = a\n=======\n>>>>>>> x\n",
                )
            },
            &[Submodules],
            ".gitmodules",
        ),
    ];
    let reads = common::in_process_reads();
    for in_process in [true, false] {
        reads.set(in_process);
        for (name, damage, parts, why) in &cases {
            let case = format!("{name}, in process: {in_process}");
            let repo = Repo::full(name);
            assert_eq!(repo.state().unread, [], "{case}: sound");
            damage(&repo);
            let state = repo.state();
            for part in *parts {
                // The history in process: the commits down to the one lost are read.
                let unread = (state.unread.iter())
                    .find(|unread| unread.part == *part)
                    .unwrap_or_else(|| panic!("{case}: {part:?} not among {:?}", state.unread));
                assert!(!unread.why.is_empty(), "{case}: no reason");
            }
            if *name == "history" {
                assert_eq!(state.rows.is_empty(), !in_process, "{case}");
            }
            let first = state.unread.iter().find(|unread| unread.part == parts[0]);
            let first = &first.unwrap().why;
            assert!(first.contains(why), "{case}: {first}");
            assert!(!first.starts_with("Git error"), "{case}: {first}");
            for part in unread_parts(&state) {
                // One lost object may take the history with it, a damaged `packed-refs` everything.
                assert!(
                    parts.contains(&part) || part == History || *name == "branches",
                    "{case}: {part:?} too: {:?}",
                    state.unread
                );
            }
        }
    }
}

/// When nothing is said: a new repository, one with no remote, stash, tag or submodule, a branch with
/// no commit yet beside others, `HEAD` on a commit, a remote whose `HEAD` names a branch that is gone.
#[test]
fn graph_show__a_new_repository_is_still_empty_with_no_error() {
    let reads = common::in_process_reads();
    for in_process in [true, false] {
        reads.set(in_process);
        let new = Repo::empty("new");
        let state = new.state();
        assert_eq!(state.unread, [], "new, in process: {in_process}");
        assert!(state.rows.is_empty() && state.head.is_none());
        assert_eq!(state.branch.as_deref(), Some("main"));
        new.write("a.txt", "one\n");
        new.git(&["add", "a.txt"]);
        let state = new.state();
        assert_eq!((state.unread.len(), state.working.staged.len()), (0, 1));

        new.commit("a.txt", "one\n", "first");
        let state = new.state();
        assert_eq!(state.unread, [], "one commit, in process: {in_process}");
        assert_eq!((state.rows.len(), state.stashes.len()), (1, 0));

        new.git(&["checkout", "-q", "--orphan", "fresh"]);
        let state = new.state();
        assert_eq!(state.unread, [], "orphan, in process: {in_process}");
        assert_eq!(state.rows.len(), 1);

        new.git(&["checkout", "-q", "-f", "--detach", "main"]);
        let state = new.state();
        assert_eq!(state.unread, [], "detached, in process: {in_process}");
        assert!(state.branch.is_none() && state.head.is_some());

        let id = new.git(&["rev-parse", "main"]);
        new.git(&["remote", "add", "origin", "https://example.invalid/x.git"]);
        new.git(&["update-ref", "refs/remotes/origin/main", id.trim()]);
        new.git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/gone",
        ]);
        let state = new.state();
        assert_eq!(state.unread, [], "dangling, in process: {in_process}");
        assert_eq!(state.remote_branches.len(), 1);
    }
}

/// One branch whose file is damaged, which git leaves out of the list, and one whose commit is missing,
/// which fails git's list and its log: each is named, and the others are shown with their history.
#[test]
fn repo_refresh__a_damaged_branch_is_named_and_the_others_are_listed() {
    let reads = common::in_process_reads();
    for in_process in [true, false] {
        reads.set(in_process);
        for (damage, why) in [
            (String::new(), "empty or damaged"),
            (format!("{A_LOST_COMMIT}\n"), "is not in this repository"),
        ] {
            let case = format!("{why}, in process: {in_process}");
            let repo = Repo::full("one_branch");
            let mut before = repo.state();
            repo.write(".git/refs/heads/other", &damage);
            let mut state = repo.state();
            assert_eq!(unread_parts(&state), [RepoPart::Branches], "{case}");
            assert_eq!(state.unread[0].only, ["refs/heads/other"], "{case}");
            assert!(state.unread[0].why.contains(why), "{:?}", state.unread);
            // Not the whole part: what goes by the other branches goes on.
            assert_eq!(state.unread(RepoPart::Branches), None);
            assert_eq!(state.branches.len(), 1, "{case}");
            assert_eq!(state.rows.len(), 3, "{case}: the history is read");
            state.keep_what_was_read(&mut before);
            assert!(state.branches.iter().any(|b| b.name == "other"));
            assert!(state.unread[0].kept);
        }
    }
}

/// The list of changes stays as it was read, operation and all, until it can be read again.
#[test]
fn repo_refresh__a_failed_status_keeps_the_changes_and_comes_back() {
    let _reads = common::in_process_reads();
    let repo = Repo::full("tick");
    a_filter_gone(&repo);
    the_filter_back(&repo);
    let (RefreshOutcome::Full(mut state), cursor) = repo.refresh(None) else {
        panic!("a first read is whole");
    };
    let shown = state.working.unstaged.clone();
    assert_eq!(shown.len(), 1);
    // The configuration moves the history's fingerprint: a complete read, then ticks.
    repo.git(&["config", "filter.gone.clean", "ctrlgit-no-such-program"]);
    repo.git(&["config", "filter.gone.required", "true"]);
    repo.write("big.bin", "CoNtEnT\n");
    let (RefreshOutcome::Full(mut failed), cursor_2) = repo.refresh(Some(&cursor)) else {
        panic!("the settings changed");
    };
    failed.keep_what_was_read(&mut state);
    assert_eq!(failed.working.unstaged, shown);
    assert_eq!(failed.changes, 1);
    assert!(failed.unread(RepoPart::Changes).expect("said").kept);

    // Nothing new to say on the ticks after, and no error that has everything read again.
    let (outcome, cursor_3) = repo.refresh(Some(&cursor_2));
    assert!(matches!(outcome, RefreshOutcome::Unchanged), "{outcome:?}");
    let attributes = fs::read_to_string(repo.path(".gitattributes")).unwrap();
    repo.write(".gitattributes", "");
    let (outcome, _) = repo.refresh(Some(&cursor_3));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("read again: {outcome:?}");
    };
    failed.apply_working(snapshot);
    assert_eq!(failed.unread, []);
    assert_eq!(failed.working.unstaged.len(), 2);

    // And it fails on a tick, with the history as it was.
    let (_, cursor) = repo.refresh(None);
    repo.write(".gitattributes", &attributes);
    let (outcome, _) = repo.refresh(Some(&cursor));
    let RefreshOutcome::Working(snapshot) = outcome else {
        panic!("a tick: {outcome:?}");
    };
    failed.apply_working(snapshot);
    assert_eq!(failed.working.unstaged.len(), 2, "as it was shown");
    assert!(failed.unread(RepoPart::Changes).expect("said").kept);
}

/// Each part stays as it was last read, twice in a row too; and nothing comes from another
/// repository, nor from what was never read.
#[test]
fn repo_refresh__what_was_shown_stays_while_a_part_is_unread() {
    let _reads = common::in_process_reads();
    let repo = Repo::full("kept");
    let mut before = repo.state();
    let (rows, branches, stashes) = (
        before.rows.len(),
        before.branches.len(),
        before.stashes.len(),
    );
    assert_eq!((rows, branches, stashes), (3, 2, 1));
    let head = before.head.clone();
    repo.write(".git/refs/heads/main", "");
    repo.write(".git/refs/stash", "");
    for round in 0..2 {
        let mut state = repo.state();
        state.keep_what_was_read(&mut before);
        assert_eq!(state.head, head, "round {round}");
        assert_eq!(state.branch.as_deref(), Some("main"));
        assert_eq!(state.rows.len(), rows);
        assert_eq!(state.branches.len(), branches);
        assert_eq!(state.stashes.len(), stashes);
        assert_eq!(state.working.unstaged.len(), 1);
        assert!(state.working.staged.is_empty(), "not every file staged");
        assert!(state.unread.iter().all(|unread| unread.kept));
        before = state;
    }
    // A first read has nothing to keep, and says so.
    let mut never = repo.state();
    let mut state = repo.state();
    state.keep_what_was_read(&mut never);
    assert!(state.unread.iter().all(|unread| !unread.kept));
    let other = Repo::full("elsewhere");
    let mut state = repo.state();
    state.keep_what_was_read(&mut other.state());
    assert!(state.head.is_none() && state.stashes.is_empty());
}

/// Opened with the branch checked out damaged: its name is known, no file is said staged, and the
/// commits of the other branches are shown.
#[test]
fn graph_show__a_repository_opened_with_its_branch_damaged_shows_the_others() {
    let reads = common::in_process_reads();
    for in_process in [true, false] {
        reads.set(in_process);
        let repo = Repo::full("first_open");
        repo.write(".git/refs/heads/main", "");
        let state = repo.state();
        assert_eq!(state.branch.as_deref(), Some("main"));
        assert_eq!(state.head, None);
        assert!(
            state.working.staged.is_empty(),
            "{:?}",
            state.working.staged
        );
        assert_eq!(state.worktrees[0].branch.as_deref(), Some("main"));
        // The first commit, by `other` and the tag, and those of the stash, made on the second.
        assert_eq!(state.rows.len(), 3, "in process: {in_process}");
        let reasons: Vec<&str> = state.unread.iter().map(|u| u.why.as_str()).collect();
        assert!(reasons.iter().all(|why| *why == reasons[0]), "{reasons:?}");
    }
}

/// The branch's file is damaged: the merge and the pull wrote the files, then git failed to move the
/// branch. Refused before git runs, in the words of the other actions.
#[test]
fn merge_into_current__a_damaged_branch_is_refused_before_git_writes() {
    let _reads = common::in_process_reads();
    let repo = Repo::empty("merge");
    repo.commit("a.txt", "one\n", "first");
    repo.git(&["checkout", "-q", "-b", "topic"]);
    repo.commit("new.txt", "new\n", "on topic");
    repo.git(&["checkout", "-q", "main"]);
    let remote = Repo::empty("merge_remote");
    remote.commit("a.txt", "one\n", "theirs");
    remote.commit("theirs.txt", "new\n", "more");
    let url = remote.root().to_string();
    repo.git(&["remote", "add", "origin", &url]);
    repo.git(&["fetch", "-q", "origin"]);
    repo.git(&["branch", "-q", "--set-upstream-to=origin/main", "main"]);
    let status = |repo: &Repo| repo.git(&["ls-files", "--others", "--exclude-standard"]);
    repo.write(".git/refs/heads/main", "");
    let refused = [
        ("merge", ops::merge(repo.root(), "topic")),
        (
            "pull",
            ops::pull(
                repo.root(),
                ops::PullMode::Merge,
                ops::PullOptions::default(),
            )
            .map(|_| ()),
        ),
        ("fast-forward", ops::fast_forward(repo.root(), "topic")),
    ];
    for (what, result) in refused {
        let error = result.expect_err(what).to_string();
        assert!(
            error.starts_with("Nothing was") && error.contains("branch 'main' can't be read"),
            "{what}: {error}"
        );
        assert!(!repo.path("new.txt").exists(), "{what} wrote a file");
        assert!(!repo.path("theirs.txt").exists(), "{what} wrote a file");
        assert_eq!(status(&repo), "", "{what}");
    }
}

/// Two indexes written in the same instant, or one put back from before: the second is read, not the
/// one kept in memory (STATUSREAD-4).
#[test]
fn repo_refresh__an_index_with_the_same_or_an_older_time_is_read_again() {
    let _reads = common::in_process_reads();
    let repo = Repo::empty("index_time");
    repo.write("f", "1\n");
    repo.write("g", "1\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-q", "-m", "first"]);
    repo.write("f", "2\n");
    repo.write("g", "2\n");
    let index = repo.path(".git/index");
    let set_time = |ago: u64| {
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(ago);
        let file = fs::File::options().write(true).open(&index).unwrap();
        file.set_modified(when).unwrap();
        when
    };
    let staged = || -> Vec<String> {
        let state = repo.state();
        assert_eq!(state.unread, []);
        state
            .working
            .staged
            .iter()
            .map(|f| f.path.clone())
            .collect()
    };
    for (what, first, second) in [("older", 100, 200), ("same", 0, 0)] {
        repo.git(&["reset", "-q"]);
        repo.git(&["add", "f"]);
        let when = set_time(first);
        assert_eq!(staged(), ["f"], "{what}");
        repo.git(&["reset", "-q"]);
        repo.git(&["add", "g"]);
        if second == first {
            let file = fs::File::options().write(true).open(&index).unwrap();
            file.set_modified(when).unwrap();
        } else {
            set_time(second);
        }
        assert_eq!(staged(), ["g"], "{what}: the index of before");
    }
}

/// `includeIf "gitdir:…/.git"` is for the main working tree: in a linked one git does not take what it
/// includes, and the read in process hid an untracked file there (STATUSREAD-3).
#[test]
fn repo_refresh__a_linked_worktree_takes_only_the_settings_meant_for_it() {
    let _reads = common::in_process_reads();
    let repo = Repo::empty("include");
    repo.commit("a.txt", "one\n", "first");
    let ignore = repo.path(".git/for-main-ignore");
    fs::write(&ignore, "notes.txt\n").unwrap();
    let shown = |path: &Path| path.to_str().unwrap().replace('\\', "/");
    fs::write(
        repo.path(".git/for-main"),
        format!("[core]\n\texcludesFile = {}\n", shown(&ignore)),
    )
    .unwrap();
    repo.git(&[
        "config",
        &format!("includeIf.gitdir:{}.path", shown(&repo.path(".git"))),
        &shown(&repo.path(".git/for-main")),
    ]);
    let side = Repo::empty("include_side");
    let linked = side.path("linked");
    repo.git(&["worktree", "add", "-q", linked.to_str().unwrap()]);
    fs::write(linked.join("notes.txt"), "mine\n").unwrap();
    repo.write("notes.txt", "mine\n");
    let untracked = |root: &Path| -> Vec<String> {
        assemble_repo_state(
            root.to_str().unwrap(),
            10,
            None,
            None,
            &CtrlGitConfig::default(),
        )
        .expect("the state")
        .working
        .unstaged
        .iter()
        .map(|f| f.path.clone())
        .collect()
    };
    assert_eq!(
        git_in(&linked, &["status", "--porcelain"]),
        "?? notes.txt\n"
    );
    assert_eq!(untracked(&linked), ["notes.txt"]);
    assert_eq!(untracked(&repo.0), Vec::<String>::new());
}

impl Repo {
    fn state_of(&self, scope: &ctrlgit_core::types::Scope) -> RepoState {
        let config = CtrlGitConfig::default();
        assemble_repo_state(self.root(), 100, None, Some(scope), &config).expect("the state")
    }
}

/// What is hidden is the same whatever the order of its names: the history stays. And with something
/// else hidden meanwhile, the rows last read are still better than none; not for a solo, which would
/// show other branches' commits as its own.
#[test]
fn repo_refresh__the_history_stays_whatever_is_hidden_meanwhile() {
    use ctrlgit_core::types::Scope;
    let _reads = common::in_process_reads();
    let repo = Repo::full("hidden");
    let muted = |names: &[&str], hide_tags| Scope::Muted {
        visible_refs: Vec::new(),
        muted_branches: names.iter().map(|name| name.to_string()).collect(),
        muted_tags: Vec::new(),
        muted_stashes: Vec::new(),
        hide_tags,
        hide_stashes: false,
    };
    let mut shown = repo.state_of(&muted(&["x", "other"], false));
    let rows = shown.rows.len();
    assert!(rows > 0);
    repo.write(".git/packed-refs", "not a reference\n");
    for scope in [muted(&["other", "x"], false), muted(&["other", "x"], true)] {
        let mut state = repo.state_of(&scope);
        state.keep_what_was_read(&mut shown);
        assert_eq!(state.rows.len(), rows, "{scope:?}");
        assert!(state.unread(RepoPart::History).unwrap().kept, "{scope:?}");
        shown = state;
    }
    let mut solo = repo.state_of(&Scope::Refs {
        refs: vec!["refs/heads/other".into()],
    });
    solo.keep_what_was_read(&mut shown);
    assert!(solo.rows.is_empty());
    // Nor is a solo's history the whole one, once left.
    let repo = Repo::full("leaving_a_solo");
    let mut shown = repo.state_of(&Scope::Refs {
        refs: vec!["refs/heads/other".into()],
    });
    repo.write(".git/packed-refs", "not a reference\n");
    let mut state = repo.state();
    state.keep_what_was_read(&mut shown);
    assert!(!state.unread(RepoPart::History).unwrap().kept);
}

/// The branch shown alone is damaged: its history is unread, not another branch's.
#[test]
fn graph_solo__a_damaged_branch_does_not_show_the_history_of_another() {
    use ctrlgit_core::types::Scope;
    let _reads = common::in_process_reads();
    let repo = Repo::full("solo");
    let scope = Scope::Refs {
        refs: vec!["refs/heads/other".into()],
    };
    let mut shown = repo.state_of(&scope);
    assert_eq!(shown.rows.len(), 1);
    let first = shown.rows[0].hash.clone();
    repo.write(".git/refs/heads/other", "");
    let mut state = repo.state_of(&scope);
    assert!(state.rows.is_empty(), "{:?}", state.rows);
    assert!(state.unread(RepoPart::History).is_some());
    state.keep_what_was_read(&mut shown);
    assert_eq!(state.rows.len(), 1);
    assert_eq!(state.rows[0].hash, first);
    // Nor what a search finds there.
    let (found, answer) = common::found(repo.root(), "second", Some(&scope));
    assert!(found.is_empty(), "{found:?}");
    assert!(answer.error.is_some());
    // The branch is sound and its remote branch is not: its history is read.
    let repo = Repo::full("solo_upstream");
    repo.git(&["update-ref", "refs/remotes/origin/other", "other"]);
    repo.write(".git/refs/remotes/origin/other", "");
    let state = repo.state_of(&Scope::Refs {
        refs: vec![
            "refs/heads/other".into(),
            "refs/remotes/origin/other".into(),
        ],
    });
    assert_eq!(state.rows.len(), 1);
    assert_eq!(state.unread(RepoPart::History), None);
}

/// `HEAD` itself damaged: with it go the commit and the worktrees; both lists stay, and half a name is
/// no branch.
#[test]
fn repo_refresh__a_damaged_head_keeps_the_worktrees_and_names_no_branch() {
    let _reads = common::in_process_reads();
    let repo = Repo::full("head");
    let side = Repo::empty("head_side");
    let linked = side.path("linked");
    repo.git(&["worktree", "add", "-q", linked.to_str().unwrap(), "other"]);
    let sound = fs::read(repo.path(".git/HEAD")).unwrap();
    for damage in ["", "ref: refs/heads/ma"] {
        fs::write(repo.path(".git/HEAD"), &sound).unwrap();
        let mut shown = repo.state();
        assert_eq!(shown.worktrees.len(), 2);
        repo.write(".git/HEAD", damage);
        for round in 0..2 {
            let mut state = repo.state();
            state.keep_what_was_read(&mut shown);
            assert!(state.unread(RepoPart::Commit).unwrap().kept, "{damage:?}");
            assert_eq!(state.branch.as_deref(), Some("main"), "{damage:?}");
            assert_eq!(state.worktrees.len(), 2, "{damage:?}, round {round}");
            shown = state;
        }
    }
}

/// An annotated tag whose commit is missing: the tag is named, the rest is shown.
#[test]
fn repo_refresh__a_tag_whose_commit_is_missing_is_named_and_the_others_are_listed() {
    let reads = common::in_process_reads();
    for in_process in [true, false] {
        reads.set(in_process);
        let repo = Repo::full("tag");
        repo.git(&["checkout", "-q", "-f", "--detach"]);
        repo.git(&["commit", "-q", "--allow-empty", "-m", "lost"]);
        repo.git(&["tag", "-a", "-m", "a release", "v2"]);
        repo.lose("HEAD");
        repo.git(&["checkout", "-q", "-f", "main"]);
        let state = repo.state();
        assert_eq!(
            unread_parts(&state),
            [RepoPart::Branches],
            "{:?}",
            state.unread
        );
        assert_eq!(state.unread[0].only, ["refs/tags/v2"]);
        assert!(state.unread[0].why.contains("not in this repository"));
        assert_eq!((state.tags.len(), state.branches.len()), (1, 2));
        assert_eq!(state.rows.len(), 3);
    }
}

/// A bisect is kept in references: it is not over because they can't be read.
#[test]
fn bisect_show__stays_while_the_references_cannot_be_read() {
    let _reads = common::in_process_reads();
    let repo = Repo::full("bisect");
    repo.git(&["checkout", "-q", "-f", "main"]);
    repo.commit("a.txt", "three\n", "third");
    repo.git(&["bisect", "start", "HEAD", "HEAD~2"]);
    let mut shown = repo.state();
    assert!(shown.bisect.is_some());
    repo.write(".git/packed-refs", "not a reference\n");
    let mut state = repo.state();
    state.keep_what_was_read(&mut shown);
    assert!(state.bisect.is_some());
}

/// A damaged index: git's words name an object that is not there; the file is said, with the way out.
#[test]
fn repo_refresh__a_damaged_index_is_named_with_the_way_out() {
    let _reads = common::in_process_reads();
    let repo = Repo::full("cut_index");
    let index = fs::read(repo.path(".git/index")).unwrap();
    fs::write(repo.path(".git/index"), &index[..index.len() / 2]).unwrap();
    let state = repo.state();
    let why = &state.unread(RepoPart::Changes).expect("said").why;
    assert!(why.contains("index") && why.contains("git reset"), "{why}");
    // As it says: the changes are back, and nothing in the files was touched.
    fs::rename(repo.path(".git/index"), repo.path(".git/index-damaged")).unwrap();
    repo.git(&["reset", "-q"]);
    let state = repo.state();
    assert_eq!((state.unread.len(), state.working.unstaged.len()), (0, 1));

    // During a merge `git reset` would end it: never said there.
    let repo = Repo::full("cut_index_merge");
    repo.git(&["checkout", "-q", "-f", "-b", "topic", "other"]);
    repo.commit("b.txt", "topic\n", "on topic");
    repo.git(&["merge", "-q", "--no-commit", "--no-ff", "main"]);
    let index = fs::read(repo.path(".git/index")).unwrap();
    fs::write(repo.path(".git/index"), &index[..index.len() / 2]).unwrap();
    let state = repo.state();
    assert_eq!(state.operation.as_deref(), Some("merge"));
    let why = &state.unread(RepoPart::Changes).expect("said").why;
    assert!(why.contains("read-tree HEAD"), "{why}");
    assert!(!why.contains("run git reset"), "{why}");
}

/// The same in a sparse checkout, where the commands said put the index back with the folders left out
/// still left out, and the merge still there.
#[test]
fn repo_refresh__a_damaged_index_of_a_sparse_checkout_is_named_with_the_way_out() {
    let _reads = common::in_process_reads();
    let repo = Repo::empty("cut_index_sparse");
    for folder in ["in", "out"] {
        fs::create_dir(repo.path(folder)).unwrap();
        repo.write(&format!("{folder}/f.txt"), "one\n");
    }
    repo.commit("a.txt", "one\n", "first");
    repo.git(&["checkout", "-q", "-b", "topic"]);
    repo.commit("b.txt", "topic\n", "on topic");
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["sparse-checkout", "set", "in"]);
    repo.git(&["merge", "-q", "--no-commit", "--no-ff", "topic"]);
    let index = fs::read(repo.path(".git/index")).unwrap();
    fs::write(repo.path(".git/index"), &index[..index.len() / 2]).unwrap();
    let state = repo.state();
    let why = &state.unread(RepoPart::Changes).expect("said").why;
    let said = "git read-tree HEAD, then git sparse-checkout reapply";
    assert!(why.contains(said), "{why}");
    fs::remove_file(repo.path(".git/index")).unwrap();
    repo.git(&["read-tree", "HEAD"]);
    repo.git(&["sparse-checkout", "reapply"]);
    let state = repo.state();
    assert_eq!(state.unread, []);
    assert_eq!(state.operation.as_deref(), Some("merge"));
    let listed: Vec<&str> = (state.working.unstaged.iter())
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(listed, ["b.txt"]);
}

/// An index that can't be opened (held by another program, or not ours) is not a damaged one.
#[cfg(unix)]
#[test]
fn repo_refresh__an_index_that_cannot_be_opened_is_not_called_damaged() {
    use std::os::unix::fs::PermissionsExt;
    let _reads = common::in_process_reads();
    let repo = Repo::full("closed_index");
    let index = repo.path(".git/index");
    fs::set_permissions(&index, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&index).is_ok() {
        return; // root reads everything
    }
    let state = repo.state();
    fs::set_permissions(&index, fs::Permissions::from_mode(0o644)).unwrap();
    let why = &state.unread(RepoPart::Changes).expect("said").why;
    assert!(
        !why.contains("damaged") && !why.contains("git reset"),
        "{why}"
    );
}
