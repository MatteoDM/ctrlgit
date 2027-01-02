//! The repository's hooks with real git: which ones git runs for each operation (each row of
//! `hooks::hooks_run_by`, a hook that exits 1 stopping it), which one `hook_stop` names, and the
//! ways on CtrlGit offers — continuing, committing, pushing or retrying without them, and a
//! checkout reported as done when only its `post-checkout` hook failed. Hooks are `sh` scripts,
//! which Git for Windows runs too.

mod common;

use ctrlgit_core::hooks::{HookManager, HookedOperation, active_hooks, hook_stop, hooks_run_by};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new(topic: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_hooks_{topic}_{}_{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create test area");
        Self(root)
    }

    /// A repository with `base` on `main`, `side` with two commits, and `main` moved on.
    fn repo(&self) -> PathBuf {
        let repo = self.0.join("repo");
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "user.email", "test@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        commit_file(&repo, "f.txt", "base\n", "base");
        git(&repo, &["checkout", "-q", "-b", "side"]);
        commit_file(&repo, "g.txt", "g\n", "side one");
        commit_file(&repo, "h.txt", "h\n", "side two");
        git(&repo, &["checkout", "-q", "main"]);
        commit_file(&repo, "i.txt", "i\n", "main moves on");
        repo
    }

    fn bare(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        git(
            &self.0,
            &["init", "-q", "--bare", "-b", "main", path.to_str().unwrap()],
        );
        path
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_output(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_EDITOR", "true")
        .env("LC_ALL", "C")
        .output()
        .expect("run git")
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_output(dir, args);
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit_file(repo: &Path, name: &str, content: &str, message: &str) -> String {
    fs::write(repo.join(name), content).unwrap();
    git(repo, &["add", name]);
    git(repo, &["commit", "-q", "-m", message]);
    git(repo, &["rev-parse", "HEAD"])
}

fn root(repo: &Path) -> &str {
    repo.to_str().unwrap()
}

/// Writes the hook `name` in `dir`: it prints a line and exits with `code`.
fn hook_in(dir: &Path, name: &str, code: i32) {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    fs::write(
        &path,
        format!("#!/bin/sh\necho \"the {name} hook says no\" >&2\nexit {code}\n"),
    )
    .unwrap();
    make_executable(&path);
}

fn hook(repo: &Path, name: &str, code: i32) {
    hook_in(&repo.join(".git/hooks"), name, code);
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

fn operation(repo: &Path) -> Option<String> {
    ctrlgit_core::git::gitdir::detect_operation(repo)
}

fn head(repo: &Path) -> String {
    git(repo, &["rev-parse", "HEAD"])
}

/// Every row of the table: each hook it lists, alone and exiting 1, stops the operation, and
/// `hook_stop` names it from what CtrlGit's own function returned.
#[test]
fn each_hook_of_the_table_stops_its_operation_and_is_named() {
    use ctrlgit_core::ops;
    type Run = fn(&Path) -> Result<(), String>;
    let cases: &[(HookedOperation, &str, Run)] = &[
        (HookedOperation::Commit, "pre-commit", commit_x),
        (HookedOperation::Commit, "prepare-commit-msg", commit_x),
        (HookedOperation::Commit, "commit-msg", commit_x),
        (HookedOperation::Merge, "pre-merge-commit", merge_side),
        (HookedOperation::Merge, "prepare-commit-msg", merge_side),
        (HookedOperation::Merge, "commit-msg", merge_side),
        (HookedOperation::RebaseStart, "pre-rebase", rebase_side),
        (
            HookedOperation::RebaseStart,
            "prepare-commit-msg",
            rebase_side,
        ),
        (
            HookedOperation::Replay,
            "prepare-commit-msg",
            cherry_pick_side,
        ),
        (HookedOperation::Am, "applypatch-msg", am_side),
        (HookedOperation::Am, "pre-applypatch", am_side),
    ];
    fn commit_x(repo: &Path) -> Result<(), String> {
        fs::write(repo.join("x.txt"), "x\n").unwrap();
        git(repo, &["add", "x.txt"]);
        ops::commit_changes(root(repo), "add x", false).map_err(|e| e.to_string())
    }
    fn merge_side(repo: &Path) -> Result<(), String> {
        ops::merge(root(repo), "side")
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    fn rebase_side(repo: &Path) -> Result<(), String> {
        git(repo, &["checkout", "-q", "side"]);
        ops::rebase(root(repo), "main", None)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    fn cherry_pick_side(repo: &Path) -> Result<(), String> {
        let side = git(repo, &["rev-parse", "side"]);
        ops::cherry_pick(root(repo), &side)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    fn am_side(repo: &Path) -> Result<(), String> {
        let patch = git(repo, &["format-patch", "-1", "side", "--stdout"]);
        let file = repo.join("../side.patch");
        fs::write(&file, patch + "\n").unwrap();
        let out = git_output(repo, &["am", file.to_str().unwrap()]);
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    }
    for (operation_kind, name, run) in cases {
        assert!(
            hooks_run_by(*operation_kind).contains(name),
            "{name} is in the row of {operation_kind:?}"
        );
        let area = TestArea::new("table");
        let repo = area.repo();
        let before = head(&repo);
        hook(&repo, name, 1);
        let error = run(&repo).expect_err(&format!("{name} stops {operation_kind:?}"));
        if *operation_kind != HookedOperation::RebaseStart {
            // No commit was made (a refused merge keeps HEAD and leaves MERGE_HEAD).
            assert_eq!(head(&repo), before, "{name}: no commit was made");
        }
        let hooks = active_hooks(root(&repo));
        assert!(hooks.has(name), "{name} is listed as active");
        let stop = hook_stop(*operation_kind, &error, &hooks, false)
            .unwrap_or_else(|| panic!("{name} named from: {error}"));
        assert_eq!(stop.hooks, [name.to_string()], "{error}");
        assert!(
            stop.tail.iter().any(|line| line.contains("says no")),
            "{name}: the hook's words are kept: {:?} from {error}",
            stop.tail
        );
    }
}

#[test]
fn hooks_that_run_after_the_work_stop_nothing() {
    use ctrlgit_core::ops;
    let area = TestArea::new("after");
    let repo = area.repo();
    for name in ["post-commit", "post-merge", "post-rewrite"] {
        hook(&repo, name, 1);
    }
    fs::write(repo.join("x.txt"), "x\n").unwrap();
    git(&repo, &["add", "x.txt"]);
    ops::commit_changes(root(&repo), "add x", false).expect("post-commit stops nothing");
    ops::merge(root(&repo), "side").expect("post-merge stops nothing");
    for name in ["post-commit", "post-merge", "post-rewrite"] {
        assert!(
            !HookedOperation::ALL
                .iter()
                .any(|op| hooks_run_by(*op).contains(&name)),
            "{name} is in no row"
        );
    }
}

#[test]
fn continuing_runs_the_commit_hooks_and_can_skip_every_one() {
    use ctrlgit_core::ops::{continue_operation, continue_operation_without_hooks};
    // A cherry-pick stopped at a conflict, continued: git commits it with `git commit`.
    let area = TestArea::new("continue");
    let repo = area.repo();
    commit_file(&repo, "g.txt", "main's g\n", "main touches g");
    hook(&repo, "commit-msg", 1);
    let side_one = git(&repo, &["rev-parse", "side~1"]);
    ctrlgit_core::ops::cherry_pick(root(&repo), &side_one).expect_err("conflict in g.txt");
    fs::write(repo.join("g.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "g.txt"]);
    let error = continue_operation(root(&repo), "cherry-pick", None)
        .expect_err("commit-msg refuses it")
        .to_string();
    let hooks = active_hooks(root(&repo));
    let stop = hook_stop(HookedOperation::ReplayContinue, &error, &hooks, false)
        .expect("the commit-msg hook stopped it");
    assert_eq!(stop.hooks, ["commit-msg"]);
    assert_eq!(operation(&repo).as_deref(), Some("cherry-pick"));
    continue_operation_without_hooks(root(&repo), "cherry-pick", None)
        .expect("continued without the hooks");
    assert_eq!(operation(&repo), None);
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "side one");

    // A merge whose pre-merge-commit hook refused: MERGE_HEAD is left, nothing in conflict.
    let area = TestArea::new("merge");
    let repo = area.repo();
    hook(&repo, "pre-merge-commit", 1);
    hook(&repo, "pre-commit", 1);
    ctrlgit_core::ops::merge(root(&repo), "side").expect_err("pre-merge-commit refuses it");
    assert_eq!(operation(&repo).as_deref(), Some("merge"));
    // `git commit`, which finishes a merge, runs pre-commit instead.
    let error = continue_operation(root(&repo), "merge", None)
        .expect_err("pre-commit refuses it")
        .to_string();
    let stop = hook_stop(
        HookedOperation::continuing("merge").unwrap(),
        &error,
        &active_hooks(root(&repo)),
        false,
    )
    .expect("a hook stopped it");
    assert_eq!(stop.hooks, ["pre-commit"]);
    continue_operation_without_hooks(root(&repo), "merge", None).expect("merged without hooks");
    assert_eq!(operation(&repo), None);
    assert_eq!(
        git(&repo, &["rev-list", "--count", "--merges", "HEAD"]),
        "1"
    );
}

#[test]
fn a_conflict_is_never_put_on_a_hook() {
    let area = TestArea::new("conflict");
    let repo = area.repo();
    commit_file(&repo, "g.txt", "main's g\n", "main touches g");
    hook(&repo, "prepare-commit-msg", 0);
    let side_one = git(&repo, &["rev-parse", "side~1"]);
    let error = ctrlgit_core::ops::cherry_pick(root(&repo), &side_one)
        .expect_err("conflict in g.txt")
        .to_string();
    assert_eq!(
        hook_stop(
            HookedOperation::Replay,
            &error,
            &active_hooks(root(&repo)),
            true
        ),
        None
    );
    // Even without being told: git's words say it.
    assert_eq!(
        hook_stop(
            HookedOperation::Replay,
            &error,
            &active_hooks(root(&repo)),
            false
        ),
        None,
        "{error}"
    );
}

/// A drop whose rebase checks out its base, where `post-checkout` fails, then replays a commit
/// `prepare-commit-msg` refuses: the hook named is the one that stopped it, with its own words
/// only (git prints the other's before `Rebasing (1/1)`), and the step's staged files are its
/// changes, not resolutions, until a conflict of the step is resolved (manual check 2026-11-25).
#[test]
fn a_drop_stopped_by_a_hook_quotes_that_hook_and_has_no_resolutions() {
    let area = TestArea::new("drop_tail");
    let repo = area.repo();
    let dropped = commit_file(&repo, "j.txt", "j\n", "dropped");
    commit_file(&repo, "k.txt", "k\n", "replayed");
    hook(&repo, "post-checkout", 1);
    hook(&repo, "prepare-commit-msg", 1);
    let error = ctrlgit_core::interactive_rebase::drop_commits(root(&repo), &[dropped])
        .expect_err("prepare-commit-msg refuses the replayed commit")
        .to_string();
    assert!(
        error.contains("the post-checkout hook says no"),
        "post-checkout ran first: {error}"
    );
    let stop = hook_stop(
        HookedOperation::RebaseStart,
        &error,
        &active_hooks(root(&repo)),
        false,
    )
    .expect("a hook stopped it");
    assert_eq!(stop.hooks, ["prepare-commit-msg"]);
    assert_eq!(
        stop.tail,
        ["the prepare-commit-msg hook says no"],
        "{error}"
    );
    let reads = common::in_process_reads();
    for in_process in [true, false] {
        reads.set(in_process);
        assert!(!ctrlgit_core::ops::has_resolutions(root(&repo)));
    }
    fs::remove_file(repo.join(".git/hooks/post-checkout")).unwrap();
    fs::remove_file(repo.join(".git/hooks/prepare-commit-msg")).unwrap();
    git(&repo, &["rebase", "--abort"]);

    // A conflict resolved: its records are there until the step is committed.
    commit_file(&repo, "g.txt", "main's g\n", "main touches g");
    let side_one = git(&repo, &["rev-parse", "side~1"]);
    ctrlgit_core::ops::cherry_pick(root(&repo), &side_one).expect_err("conflict in g.txt");
    for in_process in [true, false] {
        reads.set(in_process);
        assert!(!ctrlgit_core::ops::has_resolutions(root(&repo)), "not yet");
    }
    fs::write(repo.join("g.txt"), "both\n").unwrap();
    git(&repo, &["add", "g.txt"]);
    for in_process in [true, false] {
        reads.set(in_process);
        assert!(ctrlgit_core::ops::has_resolutions(root(&repo)));
    }
    reads.set(true);
    git(&repo, &["cherry-pick", "--abort"]);
}

#[test]
fn commit_without_hooks_skips_what_refused_it() {
    use ctrlgit_core::ops::{commit_changes, commit_changes_without_hooks};
    let area = TestArea::new("commit");
    let repo = area.repo();
    hook(&repo, "pre-commit", 1);
    hook(&repo, "commit-msg", 1);
    fs::write(repo.join("x.txt"), "x\n").unwrap();
    git(&repo, &["add", "x.txt"]);
    commit_changes(root(&repo), "add x", false).expect_err("the hooks refuse it");
    commit_changes_without_hooks(root(&repo), "add x", false, false, None, false)
        .expect("--no-verify skips pre-commit and commit-msg");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "add x");

    // prepare-commit-msg runs even with --no-verify: every hook is skipped then.
    hook(&repo, "prepare-commit-msg", 1);
    fs::write(repo.join("y.txt"), "y\n").unwrap();
    git(&repo, &["add", "y.txt"]);
    commit_changes_without_hooks(root(&repo), "add y", false, false, None, false)
        .expect_err("--no-verify still runs prepare-commit-msg");
    commit_changes_without_hooks(root(&repo), "add y", false, false, None, true)
        .expect("every hook skipped");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "add y");
    // The hooks are still there: CtrlGit never removes one.
    assert!(active_hooks(root(&repo)).has("pre-commit"));
}

/// A message too long for a command line is whole in a file before git starts: git reads it only once
/// `pre-commit` has ended, and CtrlGit may have been closed by then. The hooks are told what `-m` tells
/// them, a refusal keeps its words, and no file is left.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_create__a_long_message_is_whole_in_a_file_while_the_hooks_run() {
    use ctrlgit_core::ops::{commit_changes, commit_changes_without_hooks, merge, reword_commit};
    let area = TestArea::new("long_message");
    let repo = area.repo();
    let dot_git = repo.join(".git");
    let files = || {
        let mut names: Vec<String> = fs::read_dir(&dot_git)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("ctrlgit-message"))
            .collect();
        names.sort();
        names
    };
    let hooks = dot_git.join("hooks");
    fs::create_dir_all(&hooks).unwrap();
    for (name, script) in [
        (
            "pre-commit",
            "rm -f .git/whole; cp .git/ctrlgit-message-* .git/whole 2>/dev/null; exit 0",
        ),
        ("prepare-commit-msg", "echo \"$2\" >.git/told"),
    ] {
        let path = hooks.join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        make_executable(&path);
    }
    let whole = || fs::read_to_string(dot_git.join("whole")).ok();
    let told = || fs::read_to_string(dot_git.join("told")).unwrap();
    let last = || git(&repo, &["log", "-1", "--format=%B"]);
    let change = |name: &str| {
        fs::write(repo.join(name), name).unwrap();
        git(&repo, &["add", name]);
    };
    let long = |subject: &str| format!("{subject}\n\n{}", "\"y\" ".repeat(50 * 1024).trim_end());

    change("short.txt");
    commit_changes(root(&repo), "short", false).expect("commit");
    assert_eq!((last().as_str(), whole()), ("short", None));
    assert_eq!(told(), "message\n");

    change("long.txt");
    commit_changes(root(&repo), &long("long"), false).expect("commit");
    assert_eq!((last(), whole()), (long("long"), Some(long("long"))));
    assert_eq!(told(), "message\n");

    // What a small pipe may not hold: on standard input, a file already; on a command line, not yet.
    let middling = |subject: &str| format!("{subject}\n\n{}", "m".repeat(5_000));
    commit_changes(root(&repo), &middling("amended"), true).expect("amend");
    assert_eq!((last(), whole()), (middling("amended"), None));
    reword_commit(root(&repo), "HEAD", &middling("reworded")).expect("reword");
    assert_eq!(
        (last(), whole()),
        (middling("reworded"), Some(middling("reworded")))
    );

    reword_commit(root(&repo), "HEAD", &long("reworded")).expect("reword");
    assert_eq!(
        (last(), whole()),
        (long("reworded"), Some(long("reworded")))
    );

    // A merge stopped at a conflict.
    git(&repo, &["checkout", "-q", "-b", "long-side", "HEAD~1"]);
    commit_file(&repo, "long.txt", "theirs", "theirs");
    git(&repo, &["checkout", "-q", "-"]);
    merge(root(&repo), "long-side").expect_err("a conflict");
    fs::write(repo.join("long.txt"), "both").unwrap();
    git(&repo, &["add", "long.txt"]);
    ctrlgit_core::ops::continue_operation(root(&repo), "merge", Some(&middling("merged")))
        .expect("merge");
    assert_eq!(
        (last(), whole()),
        (middling("merged"), Some(middling("merged")))
    );
    assert!(files().is_empty(), "{:?}", files());

    hook(&repo, "pre-commit", 1);
    change("refused.txt");
    let refused = commit_changes(root(&repo), &long("refused"), false)
        .expect_err("the hook refuses it")
        .to_string();
    assert!(refused.contains("the pre-commit hook says no"), "{refused}");
    assert!(files().is_empty(), "{:?}", files());
    commit_changes_without_hooks(root(&repo), &long("refused"), false, false, None, false)
        .expect("--no-verify");
    assert_eq!(last(), long("refused"));
}

#[test]
fn push_without_hooks_skips_pre_push() {
    use ctrlgit_core::ops::{push, push_without_hooks};
    let area = TestArea::new("push");
    let repo = area.repo();
    let remote = area.bare("remote.git");
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    hook(&repo, "pre-push", 1);
    let error = push(root(&repo), None)
        .expect_err("pre-push refuses it")
        .to_string();
    assert!(
        git_output(&remote, &["rev-parse", "--verify", "-q", "refs/heads/main"])
            .stdout
            .is_empty()
    );
    let stop = hook_stop(
        HookedOperation::Push,
        &error,
        &active_hooks(root(&repo)),
        false,
    )
    .expect("the pre-push hook stopped it");
    assert_eq!(stop.hooks, ["pre-push"]);
    push_without_hooks(root(&repo)).expect("pushed without the hook");
    assert_eq!(git(&remote, &["rev-parse", "main"]), head(&repo));
}

#[test]
fn a_rebase_refused_by_pre_rebase_can_be_retried_without_hooks() {
    use ctrlgit_core::git::exec::without_hooks;
    let area = TestArea::new("pre_rebase");
    let repo = area.repo();
    hook(&repo, "pre-rebase", 1);
    git(&repo, &["checkout", "-q", "side"]);
    let before = head(&repo);
    let error = ctrlgit_core::ops::rebase(root(&repo), "main", None)
        .expect_err("pre-rebase refuses it")
        .to_string();
    assert_eq!(operation(&repo), None, "nothing is left in progress");
    assert_eq!(head(&repo), before);
    let stop = hook_stop(
        HookedOperation::RebaseStart,
        &error,
        &active_hooks(root(&repo)),
        false,
    )
    .expect("pre-rebase stopped it");
    assert_eq!(stop.hooks, ["pre-rebase"]);
    without_hooks(|| ctrlgit_core::ops::rebase(root(&repo), "main", None))
        .expect("rebased without the hooks");
    assert_eq!(
        git(&repo, &["merge-base", "--is-ancestor", "main", "side"]),
        ""
    );
    // Only inside: the next rebase runs the hook again.
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "j.txt", "j\n", "main again");
    git(&repo, &["checkout", "-q", "side"]);
    ctrlgit_core::ops::rebase(root(&repo), "main", None).expect_err("the hook runs again");
}

/// Code review of 2026-11-25, B4: after `pre-rebase` refused a rebase, the retry skips that hook
/// alone, as `git rebase --no-verify` does: the hooks of the commits replayed still run
/// (`prepare-commit-msg`, `post-rewrite`). Only the rebase that starts gets the flag, never a
/// `git rebase --continue`, which refuses it.
#[test]
fn a_retry_without_pre_rebase_runs_every_other_hook_as_git_rebase_no_verify() {
    use ctrlgit_core::git::exec::without_pre_rebase;
    let area = TestArea::new("no_verify");
    let repo = area.repo();
    hook(&repo, "pre-rebase", 1);
    let marker = repo.join(".git/post-rewrite-ran");
    let post_rewrite = repo.join(".git/hooks/post-rewrite");
    fs::write(
        &post_rewrite,
        format!("#!/bin/sh\necho ran > '{}'\n", marker.display()),
    )
    .unwrap();
    make_executable(&post_rewrite);
    git(&repo, &["checkout", "-q", "side"]);
    ctrlgit_core::ops::rebase(root(&repo), "main", None).expect_err("pre-rebase refuses it");
    without_pre_rebase(|| ctrlgit_core::ops::rebase(root(&repo), "main", None))
        .expect("rebased with pre-rebase skipped");
    assert_eq!(
        git(&repo, &["merge-base", "--is-ancestor", "main", "side"]),
        ""
    );
    assert!(marker.is_file(), "post-rewrite runs, as with --no-verify");

    // `prepare-commit-msg` still stops the replay; its continue gets no `--no-verify`.
    git(&repo, &["reset", "-q", "--hard", "side@{1}"]);
    hook(&repo, "prepare-commit-msg", 1);
    without_pre_rebase(|| ctrlgit_core::ops::rebase(root(&repo), "main", None))
        .expect_err("prepare-commit-msg stops it");
    assert_eq!(operation(&repo).as_deref(), Some("rebase"));
    fs::remove_file(repo.join(".git/hooks/prepare-commit-msg")).unwrap();
    without_pre_rebase(|| ctrlgit_core::ops::continue_operation(root(&repo), "rebase", None))
        .expect("continued");
    assert_eq!(operation(&repo), None);
}

/// The phase 1 open point of the code review of 2026-11-25: every way on "without hooks" that
/// turns all hooks off also turns off those set in the settings (`hook.<name>.command`), which
/// `core.hooksPath` alone leaves running (git 2.56). On an older git the keys are ignored.
#[test]
fn every_hook_off_includes_the_hooks_set_in_the_settings() {
    use ctrlgit_core::git::exec::without_hooks;
    let area = TestArea::new("config_hooks");
    let repo = area.repo();
    git(
        &repo,
        &[
            "config",
            "hook.guard.command",
            "echo 'guard says no' >&2; exit 1",
        ],
    );
    git(&repo, &["config", "hook.guard.event", "pre-rebase"]);
    git(
        &repo,
        &["config", "--add", "hook.guard.event", "pre-commit"],
    );
    git(&repo, &["checkout", "-q", "side"]);
    let before = head(&repo);
    let refused = ctrlgit_core::ops::rebase(root(&repo), "main", None);
    let runs_config_hooks = refused.is_err();
    if !runs_config_hooks {
        // A git without hooks set in the settings: nothing to turn off.
        eprintln!("this git runs no hook set in the settings; nothing to check");
        return;
    }
    assert_eq!(head(&repo), before);
    without_hooks(|| ctrlgit_core::ops::rebase(root(&repo), "main", None))
        .expect("rebased with the hooks of the settings off too");
    fs::write(repo.join("c.txt"), "c\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    git(
        &repo,
        &["config", "--add", "hook.guard.event", "prepare-commit-msg"],
    );
    assert!(
        !git_output(&repo, &["commit", "-qm", "c"]).status.success(),
        "the hook of the settings refuses a commit"
    );
    ctrlgit_core::ops::commit_changes_without_hooks(root(&repo), "c", false, false, None, true)
        .expect("committed with every hook off, prepare-commit-msg's too");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "c");
}

/// `git bisect reset` checks the branch out, then ends the bisect: when `post-checkout` fails,
/// git stops in between, and the bisect is still running. Said as a failure that says so, never
/// as "Ended the bisect" done in part (a warning).
#[test]
fn a_bisect_reset_whose_post_checkout_hook_failed_says_the_bisect_still_runs() {
    use ctrlgit_core::bisect::{bisect_reset, bisect_start};
    let area = TestArea::new("bisect_post_checkout");
    let repo = area.repo();
    bisect_start(root(&repo), "HEAD", Some("HEAD~1")).expect("start");
    hook(&repo, "post-checkout", 1);
    let message = bisect_reset(root(&repo))
        .expect_err("git exits with the hook's code")
        .to_string();
    assert!(repo.join(".git/BISECT_START").is_file(), "still bisecting");
    assert!(message.contains("the bisect is still running"), "{message}");
    assert!(!message.contains("Ended the bisect"), "{message}");
    assert!(message.contains("says no"), "the hook's words: {message}");
    assert!(!ctrlgit_core::ops::is_partly_done(&message), "{message}");
    assert!(!ctrlgit_core::ops::only_post_checkout_hook_failed(&message));
    // Once the hook is fixed, finishing again ends it.
    hook(&repo, "post-checkout", 0);
    bisect_reset(root(&repo)).expect("ended");
    assert!(!repo.join(".git/BISECT_START").exists());
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
}

#[test]
fn a_checkout_whose_post_checkout_hook_failed_is_done_and_says_so() {
    let area = TestArea::new("post_checkout");
    let repo = area.repo();
    hook(&repo, "post-checkout", 1);
    let message = ctrlgit_core::ops::checkout(root(&repo), "side")
        .expect_err("git exits with the hook's code")
        .to_string();
    assert_eq!(
        git(&repo, &["branch", "--show-current"]),
        "side",
        "switched"
    );
    assert!(
        ctrlgit_core::ops::is_partly_done(&message),
        "told as done in part: {message}"
    );
    assert!(message.contains("Switched to 'side'"), "{message}");
    assert!(message.contains("post-checkout hook failed"), "{message}");
    assert!(message.contains("says no"), "{message}");
    assert!(ctrlgit_core::ops::only_post_checkout_hook_failed(&message));
    // A checkout that git refused is still a failure.
    let refused = ctrlgit_core::ops::checkout(root(&repo), "nope")
        .expect_err("no such branch")
        .to_string();
    assert!(!ctrlgit_core::ops::is_partly_done(&refused), "{refused}");
    assert!(!ctrlgit_core::ops::only_post_checkout_hook_failed(&refused));
}

/// The remote branch of a local one checked out, its `post-checkout` hook failing: the local
/// branch "was not brought up to date" only when it was behind (review 2026-11-25: said even
/// when it was up to date, which made the same failure red there and yellow elsewhere).
#[test]
fn a_remote_branch_checked_out_says_not_brought_up_to_date_only_when_behind() {
    let area = TestArea::new("post_checkout_remote");
    let repo = area.repo();
    let remote = area.bare("origin.git");
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    // `side` tracks `origin/side`: only then would a checkout that worked fast-forward it.
    git(&repo, &["push", "-q", "-u", "origin", "side"]);
    git(&repo, &["fetch", "-q", "origin"]);
    hook(&repo, "post-checkout", 1);
    let up_to_date = ctrlgit_core::ops::checkout(root(&repo), "origin/side")
        .expect_err("the hook failed")
        .to_string();
    assert!(!up_to_date.contains("brought up to date"), "{up_to_date}");
    assert!(
        ctrlgit_core::ops::only_post_checkout_hook_failed(&up_to_date),
        "{up_to_date}"
    );

    // Behind its remote branch: not brought up to date, which is something not done.
    fs::remove_file(repo.join(".git/hooks/post-checkout")).unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["branch", "-f", "side", "side~1"]);
    hook(&repo, "post-checkout", 1);
    let behind = ctrlgit_core::ops::checkout(root(&repo), "origin/side")
        .expect_err("the hook failed")
        .to_string();
    assert!(
        behind.contains("'side' was not brought up to date with 'origin/side'."),
        "{behind}"
    );
    assert!(!ctrlgit_core::ops::only_post_checkout_hook_failed(&behind));

    // Diverged: a checkout that worked would not move it either, so nothing was left undone.
    fs::remove_file(repo.join(".git/hooks/post-checkout")).unwrap();
    git(&repo, &["checkout", "-q", "side"]);
    commit_file(&repo, "x.txt", "x\n", "local work");
    git(&repo, &["checkout", "-q", "main"]);
    hook(&repo, "post-checkout", 1);
    let diverged = ctrlgit_core::ops::checkout(root(&repo), "origin/side")
        .expect_err("the hook failed")
        .to_string();
    assert!(!diverged.contains("brought up to date"), "{diverged}");
    assert!(
        ctrlgit_core::ops::only_post_checkout_hook_failed(&diverged),
        "{diverged}"
    );
}

#[test]
fn active_hooks_are_those_git_runs() {
    let area = TestArea::new("active");
    let repo = area.repo();
    assert!(
        active_hooks(root(&repo)).is_empty(),
        "git's samples are not hooks"
    );
    hook(&repo, "pre-commit", 0);
    hook(&repo, "pre-commit.bak", 0);
    let hooks = active_hooks(root(&repo));
    assert_eq!(
        hooks
            .hooks
            .iter()
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>(),
        ["pre-commit"]
    );
    assert_eq!(hooks.folder.as_deref(), Some(".git/hooks"));
    #[cfg(unix)]
    {
        // git ignores a hook that is not executable.
        let path = repo.join(".git/hooks/commit-msg");
        fs::write(&path, "#!/bin/sh\nexit 1\n").unwrap();
        assert!(!active_hooks(root(&repo)).has("commit-msg"));
    }

    // core.hooksPath, relative to the working tree, replaces .git/hooks.
    git(&repo, &["config", "core.hooksPath", "githooks"]);
    hook_in(&repo.join("githooks"), "commit-msg", 0);
    let hooks = active_hooks(root(&repo));
    assert!(hooks.has("commit-msg") && !hooks.has("pre-commit"));
    assert_eq!(hooks.folder.as_deref(), Some("githooks"));

    // husky 9: stubs for every hook in .husky/_, the user's scripts in .husky.
    git(&repo, &["config", "core.hooksPath", ".husky/_"]);
    let stubs = repo.join(".husky/_");
    fs::create_dir_all(&stubs).unwrap();
    fs::write(stubs.join("h"), "#!/usr/bin/env sh\n# husky runner\n").unwrap();
    for name in ["pre-commit", "commit-msg", "pre-push"] {
        fs::write(
            stubs.join(name),
            "#!/usr/bin/env sh\n. \"$(dirname \"$0\")/h\"\n",
        )
        .unwrap();
        make_executable(&stubs.join(name));
    }
    fs::write(
        repo.join(".husky/commit-msg"),
        "npx commitlint --edit \"$1\"\n",
    )
    .unwrap();
    let hooks = active_hooks(root(&repo));
    assert_eq!(
        hooks
            .hooks
            .iter()
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>(),
        ["commit-msg"],
        "only the stubs with a script run anything"
    );
    let commit_msg = hooks.get("commit-msg").unwrap();
    assert_eq!(commit_msg.manager, Some(HookManager::Husky));
    assert_eq!(commit_msg.path, ".husky/commit-msg");
    assert_eq!(hooks.folder.as_deref(), Some(".husky"));

    // The state read with each refresh has them, from the same look at the configuration.
    let state = ctrlgit_core::repo::assemble_repo_state(
        root(&repo),
        50,
        None,
        None,
        &ctrlgit_core::CtrlGitConfig::default(),
    )
    .expect("read the state");
    assert_eq!(state.hooks, hooks);
}

#[test]
fn a_linked_worktree_runs_the_hooks_of_the_repository() {
    let area = TestArea::new("worktree");
    let repo = area.repo();
    hook(&repo, "pre-commit", 0);
    let linked = area.0.join("linked");
    git(
        &repo,
        &["worktree", "add", "-q", linked.to_str().unwrap(), "side"],
    );
    let hooks = active_hooks(root(&linked));
    assert!(hooks.has("pre-commit"), "{hooks:?}");
}

/// The rows a rebase continued and a pull have, checked with git: `rebase --continue` runs no
/// `pre-commit` nor `commit-msg`, even when it commits a resolved step; a pull that merges is
/// stopped by `commit-msg` (`Not committing merge`), one that rebases by `pre-rebase`.
#[test]
fn a_continued_rebase_and_a_pull_run_the_hooks_of_their_row() {
    use ctrlgit_core::ops::{PullMode, PullOptions, continue_operation, pull};
    let area = TestArea::new("rows");
    let repo = area.repo();
    commit_file(&repo, "g.txt", "main's g\n", "main touches g");
    git(&repo, &["checkout", "-q", "side"]);
    ctrlgit_core::ops::rebase(root(&repo), "main", None).expect_err("conflict in g.txt");
    hook(&repo, "pre-commit", 1);
    hook(&repo, "commit-msg", 1);
    assert!(!hooks_run_by(HookedOperation::RebaseContinue).contains(&"pre-commit"));
    assert!(!hooks_run_by(HookedOperation::RebaseContinue).contains(&"commit-msg"));
    fs::write(repo.join("g.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "g.txt"]);
    continue_operation(root(&repo), "rebase", None).expect("neither hook runs");
    assert_eq!(operation(&repo), None);
    fs::remove_file(repo.join(".git/hooks/pre-commit")).unwrap();
    assert!(!hooks_run_by(HookedOperation::Pull).contains(&"pre-commit"));

    // A pull that merges: commit-msg refuses the merge commit.
    let remote = area.bare("remote.git");
    git(
        &repo,
        &["push", "-q", remote.to_str().unwrap(), "main:main"],
    );
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["checkout", "-q", "-b", "local", "main~1"]);
    git(&repo, &["fetch", "-q", "origin"]);
    git(&repo, &["branch", "-q", "--set-upstream-to", "origin/main"]);
    fs::write(repo.join("l.txt"), "l\n").unwrap();
    git(&repo, &["add", "l.txt"]);
    git(&repo, &["commit", "-q", "--no-verify", "-m", "local work"]);
    let error = pull(root(&repo), PullMode::Merge, PullOptions::default())
        .expect_err("commit-msg refuses the merge")
        .to_string();
    let stop = hook_stop(
        HookedOperation::Pull,
        &error,
        &active_hooks(root(&repo)),
        false,
    )
    .unwrap_or_else(|| panic!("named from: {error}"));
    assert_eq!(stop.hooks, ["commit-msg"]);
    git(&repo, &["merge", "--abort"]);

    // A pull that rebases: pre-rebase refuses it.
    hook(&repo, "pre-rebase", 1);
    let error = pull(root(&repo), PullMode::Rebase, PullOptions::default())
        .expect_err("pre-rebase refuses it")
        .to_string();
    let stop = hook_stop(
        HookedOperation::Pull,
        &error,
        &active_hooks(root(&repo)),
        false,
    )
    .unwrap_or_else(|| panic!("named from: {error}"));
    assert_eq!(stop.hooks, ["pre-rebase"]);
}

#[test]
fn a_checkout_of_the_branch_checked_out_says_it_was_already_there() {
    let area = TestArea::new("already_on");
    let repo = area.repo();
    hook(&repo, "post-checkout", 1);
    let message = ctrlgit_core::ops::checkout(root(&repo), "main")
        .expect_err("git exits with the hook's code")
        .to_string();
    assert!(
        message.contains("Already on 'main', but the post-checkout hook failed"),
        "{message}"
    );
    assert!(!message.contains("Switched"), "{message}");
    // Detached: git's advice is not the hook's words.
    let message = ctrlgit_core::ops::checkout(root(&repo), "side~1")
        .expect_err("git exits with the hook's code")
        .to_string();
    assert!(
        message
            .contains("post-checkout hook failed. The hook said: the post-checkout hook says no"),
        "{message}"
    );
}

/// A reword of the rebase editor is a `pick` then `exec git commit --amend --no-verify -F
/// <message>`: `prepare-commit-msg` still runs, and when it refuses, git says only that the
/// command failed. The hook is named, and continuing — without hooks, or with the hook fixed —
/// gives the commit its new message instead of going on past it with the old one. The panel
/// shows that message, by itself (`waits_for_user`), and one corrected there is the one
/// committed.
#[test]
fn a_reword_refused_by_prepare_commit_msg_keeps_its_message() {
    use ctrlgit_core::interactive_rebase::{PlanStep, RebaseAction, RebaseTarget};
    for way_on in ["without hooks", "hook fixed", "message corrected"] {
        let area = TestArea::new("reword_refused");
        let repo = area.repo();
        let base = git(&repo, &["rev-parse", "main"]);
        let first = commit_file(&repo, "x.txt", "x\n", "first");
        let second = commit_file(&repo, "y.txt", "y\n", "second");
        // Refuses only the new message: the picks before it go through.
        let path = repo.join(".git/hooks/prepare-commit-msg");
        fs::write(
            &path,
            "#!/bin/sh\ngrep -q reworded \"$1\" && { echo 'JIRA: no ticket key' >&2; exit 1; }\nexit 0\n",
        )
        .unwrap();
        make_executable(&path);
        let step = |hash: &str, action, message: Option<&str>| PlanStep {
            hash: hash.to_string(),
            action,
            message: message.map(str::to_string),
            exec: None,
        };
        let error = ctrlgit_core::interactive_rebase::run_interactive_rebase(
            root(&repo),
            &RebaseTarget::Branch { base: Some(base) },
            &[
                step(&first, RebaseAction::Reword, Some("first, reworded")),
                step(&second, RebaseAction::Pick, None),
            ],
        )
        .expect_err("the hook refuses the amend")
        .to_string();
        let hooks = active_hooks(root(&repo));
        for operation in [
            HookedOperation::RebaseStart,
            HookedOperation::RebaseContinue,
        ] {
            let stop = hook_stop(operation, &error, &hooks, false)
                .unwrap_or_else(|| panic!("named from: {error}"));
            assert_eq!(stop.hooks, ["prepare-commit-msg"]);
            assert_eq!(stop.tail, ["JIRA: no ticket key"], "{error}");
        }
        let detail = ctrlgit_core::ops::operation_detail(root(&repo), "rebase").expect("detail");
        assert_eq!(detail.message.as_deref(), Some("first, reworded"));
        // A stop that waits for the user: the panel shows by itself, from a terminal's
        // `git rebase --continue` too (counter-review of the 0.32's phase 5).
        assert!(
            detail.waits_for_user,
            "{way_on}: the stop waits for the user"
        );
        let expected = match way_on {
            "without hooks" => {
                ctrlgit_core::ops::continue_operation_without_hooks(root(&repo), "rebase", None)
                    .expect("continue without hooks");
                "first, reworded"
            }
            "hook fixed" => {
                // Fixed in its folder: continuing runs the amend again, with the hook.
                fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
                ctrlgit_core::ops::continue_operation(root(&repo), "rebase", None)
                    .expect("continue");
                "first, reworded"
            }
            _ => {
                // What the hook asks for, typed in the panel: committed with the hook.
                ctrlgit_core::ops::continue_operation(
                    root(&repo),
                    "rebase",
                    Some("ABC-12 first, renamed"),
                )
                .expect("continue");
                "ABC-12 first, renamed"
            }
        };
        assert_eq!(
            git(&repo, &["log", "--format=%s", "-2"]),
            format!("second\n{expected}"),
            "{way_on}"
        );
        assert!(ctrlgit_core::git::gitdir::detect_operation(&repo).is_none());
    }
}

/// A reword whose amend went through is never run again on continue: here the hook let it
/// through but left a file changed, and git stopped right after the `exec` line for that.
#[test]
fn a_reword_done_is_not_run_again_on_continue() {
    use ctrlgit_core::interactive_rebase::{PlanStep, RebaseAction, RebaseTarget};
    let area = TestArea::new("reword_done");
    let repo = area.repo();
    let base = git(&repo, &["rev-parse", "main"]);
    let first = commit_file(&repo, "x.txt", "x\n", "first");
    let second = commit_file(&repo, "y.txt", "y\n", "second");
    let path = repo.join(".git/hooks/prepare-commit-msg");
    fs::write(&path, "#!/bin/sh\necho touched >> x.txt\nexit 0\n").unwrap();
    make_executable(&path);
    let step = |hash: &str, action, message: Option<&str>| PlanStep {
        hash: hash.to_string(),
        action,
        message: message.map(str::to_string),
        exec: None,
    };
    let error = ctrlgit_core::interactive_rebase::run_interactive_rebase(
        root(&repo),
        &RebaseTarget::Branch { base: Some(base) },
        &[
            step(&first, RebaseAction::Reword, Some("first, reworded")),
            step(&second, RebaseAction::Pick, None),
        ],
    )
    .expect_err("git stops on the changed file")
    .to_string();
    assert!(
        hook_stop(
            HookedOperation::RebaseStart,
            &error,
            &active_hooks(root(&repo)),
            false
        )
        .is_none(),
        "the amend went through: {error}"
    );
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "first, reworded");
    fs::remove_file(&path).unwrap();
    git(&repo, &["checkout", "--", "x.txt"]);
    let before = git(&repo, &["rev-parse", "HEAD"]);
    ctrlgit_core::ops::continue_operation(root(&repo), "rebase", None).expect("continue");
    assert_eq!(
        git(&repo, &["log", "--format=%s", "-2"]),
        "second\nfirst, reworded"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD~1"]),
        before,
        "the reworded commit is not amended again"
    );
}

/// What the user did at a reword's stop is theirs: a commit of their own, an amend with a
/// message of their own, or an amend a hook went through (adding a ticket key) and git stopped
/// after for a changed file — continuing never renames it with the reword's message, nor runs the
/// amend again for ever.
#[test]
fn a_commit_made_at_a_reword_stop_is_never_renamed() {
    use ctrlgit_core::interactive_rebase::{PlanStep, RebaseAction, RebaseTarget};
    for case in ["own commit", "own amend", "amend went through"] {
        let area = TestArea::new("reword_own");
        let repo = area.repo();
        let base = git(&repo, &["rev-parse", "main"]);
        let first = commit_file(&repo, "x.txt", "x\n", "first");
        let second = commit_file(&repo, "y.txt", "y\n", "second");
        let path = repo.join(".git/hooks/prepare-commit-msg");
        let body = if case == "amend went through" {
            // Adds a ticket key, and leaves a file changed: git stops after the `exec`.
            "#!/bin/sh\ngrep -q '^ABC-1' \"$1\" || { printf 'ABC-1 ' > \"$1.k\"; cat \"$1\" >> \"$1.k\"; mv \"$1.k\" \"$1\"; }\necho touched >> x.txt\nexit 0\n"
        } else {
            "#!/bin/sh\ngrep -q reworded \"$1\" && { echo 'JIRA: no ticket key' >&2; exit 1; }\nexit 0\n"
        };
        fs::write(&path, body).unwrap();
        make_executable(&path);
        let step = |hash: &str, action, message: Option<&str>| PlanStep {
            hash: hash.to_string(),
            action,
            message: message.map(str::to_string),
            exec: None,
        };
        ctrlgit_core::interactive_rebase::run_interactive_rebase(
            root(&repo),
            &RebaseTarget::Branch { base: Some(base) },
            &[
                step(&first, RebaseAction::Reword, Some("first, reworded")),
                step(&second, RebaseAction::Pick, None),
            ],
        )
        .expect_err("stopped");
        let expected = match case {
            "own commit" => {
                commit_file(&repo, "z.txt", "z\n", "my own commit");
                "second\nmy own commit\nfirst"
            }
            "own amend" => {
                fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
                git(&repo, &["commit", "--amend", "-q", "-m", "ABC-1 mine"]);
                "second\nABC-1 mine"
            }
            _ => {
                fs::remove_file(&path).unwrap();
                git(&repo, &["checkout", "--", "x.txt"]);
                "second\nABC-1 first, reworded"
            }
        };
        // As the panel continues: with the message it shows.
        let detail = ctrlgit_core::ops::operation_detail(root(&repo), "rebase").expect("detail");
        assert_ne!(detail.message.as_deref(), Some("first, reworded"), "{case}");
        ctrlgit_core::ops::continue_operation(root(&repo), "rebase", detail.message.as_deref())
            .expect("continue");
        assert!(
            ctrlgit_core::git::gitdir::detect_operation(&repo).is_none(),
            "{case}"
        );
        let count = expected.lines().count().to_string();
        assert_eq!(
            git(&repo, &["log", "--format=%s", "-n", &count]),
            expected,
            "{case}"
        );
    }
}
