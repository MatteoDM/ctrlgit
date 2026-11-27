//! Exploratory tests of reviewer area3 (review 2026-11-26): stash, hooks, operations left half
//! done. The tests that need an older git are ignored and read `CTRLGIT_TEST_GIT`, as
//! `config_hooks_git_versions.rs` does; run them one at a time (`--test-threads=1`): they set
//! CtrlGit's git for the whole process.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_flows_area3_{name}_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The git of the fixture: `bin` when given (the older git under test), else the system's.
/// Neither the system's nor the user's settings.
fn git_with(bin: Option<&Path>, dir: &Path, args: &[&str]) -> String {
    let mut command = match bin {
        Some(bin) => Command::new(bin),
        None => common::git(),
    };
    common::isolated(&mut command);
    let output = command
        .args(args)
        .current_dir(dir)
        .env("GIT_EDITOR", "true")
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn git(dir: &Path, args: &[&str]) -> String {
    git_with(None, dir, args)
}

fn r(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn test_git() -> PathBuf {
    PathBuf::from(std::env::var("CTRLGIT_TEST_GIT").expect("CTRLGIT_TEST_GIT: the git to check"))
}

fn init(bin: Option<&Path>, repo: &Path) {
    fs::create_dir_all(repo).unwrap();
    git_with(bin, repo, &["init", "-q", "-b", "main"]);
    git_with(bin, repo, &["config", "user.name", "T"]);
    git_with(bin, repo, &["config", "user.email", "t@example.invalid"]);
    git_with(bin, repo, &["config", "core.autocrlf", "false"]);
}

/// Finding: with Git 2.54 a hook set in the settings whose name holds `=` (`[hook "a=b"]`,
/// which git takes) keeps running in *Commit without hooks* (every hook off): CtrlGit passes
/// `-c hook.a=b.enabled=false`, which git splits at the first `=` (key `hook.a`).
#[test]
#[ignore = "needs CTRLGIT_TEST_GIT=<git 2.54>"]
fn area3_a_config_hook_named_with_an_equals_sign_stays_off_without_hooks() {
    let bin = test_git();
    ctrlgit_core::git::exec::set_git_executable(Some(&bin));
    let area = scratch("eq");
    let repo = area.join("repo");
    init(Some(&bin), &repo);
    fs::write(repo.join("f.txt"), "base\n").unwrap();
    git_with(Some(&bin), &repo, &["add", "f.txt"]);
    git_with(Some(&bin), &repo, &["commit", "-qm", "base"]);
    let marker = area.join("ran");
    git_with(
        Some(&bin),
        &repo,
        &[
            "config",
            "hook.a=b.command",
            &format!("echo ran >> '{}'; exit 1", marker.display()),
        ],
    );
    for event in ["pre-commit", "prepare-commit-msg", "commit-msg"] {
        git_with(
            Some(&bin),
            &repo,
            &["config", "--add", "hook.a=b.event", event],
        );
    }
    fs::write(repo.join("n.txt"), "n\n").unwrap();
    git_with(Some(&bin), &repo, &["add", "n.txt"]);
    let result =
        ctrlgit_core::ops::commit_changes_without_hooks(r(&repo), "n", false, false, None, true);
    let ran = marker.exists();
    let version = ctrlgit_core::ops::git_version(r(&repo));
    ctrlgit_core::git::exec::set_git_executable(None);
    let _ = fs::remove_dir_all(&area);
    assert!(
        !ran,
        "the hook 'a=b' ran in Commit without hooks (git {version:?}): {result:?}"
    );
    result.expect("committed without hooks");
}

/// Finding: with Git 2.54 a hook set in a submodule's own settings runs in a push of the parent
/// made without hooks, when the parent pushes its submodules (`push.recurseSubmodules=on-demand`):
/// the names switched off are read in the parent's settings only, and 2.54 has no switch per
/// event. The push is the retry of *Push without hooks*.
#[test]
#[ignore = "needs CTRLGIT_TEST_GIT=<git 2.54>"]
fn area3_a_submodules_config_hook_stays_off_in_a_push_without_hooks() {
    let bin = test_git();
    ctrlgit_core::git::exec::set_git_executable(Some(&bin));
    let area = scratch("subpush");
    let b = Some(bin.as_path());
    git_with(b, &area, &["init", "-q", "--bare", "-b", "main", "sub.git"]);
    git_with(b, &area, &["init", "-q", "--bare", "-b", "main", "par.git"]);
    let seed = area.join("seed");
    init(b, &seed);
    git_with(b, &seed, &["commit", "-q", "--allow-empty", "-m", "s1"]);
    git_with(b, &seed, &["push", "-q", "../sub.git", "main"]);
    let par = area.join("par");
    init(b, &par);
    git_with(
        b,
        &par,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            "../sub.git",
            "sub",
        ],
    );
    git_with(b, &par, &["commit", "-qm", "p1"]);
    git_with(b, &par, &["remote", "add", "origin", "../par.git"]);
    git_with(b, &par, &["push", "-q", "-u", "origin", "main"]);
    let sub = par.join("sub");
    git_with(b, &sub, &["commit", "-q", "--allow-empty", "-m", "s2"]);
    let marker = area.join("ran");
    git_with(b, &sub, &["config", "hook.guard.event", "pre-push"]);
    git_with(
        b,
        &sub,
        &[
            "config",
            "hook.guard.command",
            &format!("echo ran >> '{}'; exit 1", marker.display()),
        ],
    );
    git_with(b, &par, &["commit", "-qam", "p2"]);
    git_with(b, &par, &["config", "push.recurseSubmodules", "on-demand"]);
    let result =
        ctrlgit_core::git::exec::without_hooks(|| ctrlgit_core::ops::push_without_hooks(r(&par)));
    let ran = marker.exists();
    ctrlgit_core::git::exec::set_git_executable(None);
    let _ = fs::remove_dir_all(&area);
    assert!(
        !ran,
        "the submodule's hook of the settings ran in a push without hooks: {result:?}"
    );
    result.expect("pushed without hooks");
}

/// Finding: a checkout with autostash whose untracked file is tracked on the branch checked out:
/// git applies the changes to tracked files back, then refuses the untracked one ("already
/// exists, no checkout"). The note says the changes "could not be applied again and are kept in
/// the stash", while those of the tracked files are back in the working tree: applying the
/// stash as told then fails on them. Put Back and Finish say it (`AutostashPopped::UntrackedKept`);
/// the checkout itself does not.
#[test]
fn area3_a_checkout_with_autostash_says_the_tracked_changes_came_back() {
    use ctrlgit_core::ops::{checkout, checkout_with_autostash};
    let area = scratch("autostash_untracked");
    let repo = area.join("repo");
    init(None, &repo);
    fs::write(repo.join("a.txt"), "1\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "target"]);
    fs::write(repo.join("a.txt"), "one\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    fs::write(repo.join("new.txt"), "the branch's\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "target"]);
    git(&repo, &["checkout", "-q", "main"]);
    // My work: a change to a tracked file, and an untracked file the target tracks.
    fs::write(repo.join("a.txt"), "1\n2\n3\n4\n5\n6\n7\neight (mine)\n").unwrap();
    fs::write(repo.join("new.txt"), "mine\n").unwrap();
    let root = r(&repo);
    let (_, note) =
        checkout_with_autostash(root, "target", || checkout(root, "target")).expect("checked out");
    let note = note.expect("a note");
    let a = fs::read_to_string(repo.join("a.txt")).unwrap();
    let status = git(&repo, &["status", "--porcelain"]);
    let stashes = git(&repo, &["stash", "list"]);
    let _ = fs::remove_dir_all(&area);
    eprintln!("note: {note}\nstatus:\n{status}\nstashes: {stashes}\na.txt: {a}");
    assert!(a.contains("eight (mine)"), "the tracked change is back: {a}");
    assert!(
        !note.contains("could not be applied again"),
        "the note says nothing was applied while the change to a.txt was: {note}"
    );
}

/// A stash that brings `d/new.txt` (a new folder) and an untracked `n/u.txt`, applied in
/// conflict on `tracked.txt`.
fn stash_applied_in_conflict_with_new_folders(area: &Path) -> PathBuf {
    let repo = area.join("repo");
    init(None, &repo);
    fs::write(repo.join("tracked.txt"), "base\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "base"]);
    fs::write(repo.join("tracked.txt"), "stashed\n").unwrap();
    fs::create_dir_all(repo.join("d")).unwrap();
    fs::write(repo.join("d/new.txt"), "new\n").unwrap();
    git(&repo, &["add", "d/new.txt"]);
    fs::create_dir_all(repo.join("n")).unwrap();
    fs::write(repo.join("n/u.txt"), "u\n").unwrap();
    git(&repo, &["stash", "push", "-q", "-u", "-m", "wip"]);
    fs::write(repo.join("tracked.txt"), "committed since\n").unwrap();
    git(&repo, &["commit", "-qam", "since"]);
    assert!(ctrlgit_core::ops::stash_apply(r(&repo), "stash@{0}").is_err());
    assert!(git(&repo, &["status", "--porcelain"]).contains("UU tracked.txt"));
    repo
}

/// Checked fine: after the apply the user replaces the folder `d` the stash made with a file of
/// their own, and adds a file of their own in `n/`: the undo keeps both.
#[test]
fn area3_undo_stash_apply_keeps_a_file_where_its_folder_was_and_files_added_in_its_folders() {
    let area = scratch("undo_folders");
    let repo = stash_applied_in_conflict_with_new_folders(&area);
    fs::remove_dir_all(repo.join("d")).unwrap();
    fs::write(repo.join("d"), "my own file d\n").unwrap();
    fs::write(repo.join("n/mine.txt"), "mine\n").unwrap();
    let plan = ctrlgit_core::ops::stash_apply_undo_plan(r(&repo));
    let undone = plan
        .as_ref()
        .ok()
        .map(|plan| ctrlgit_core::ops::undo_stash_apply_asked(r(&repo), plan));
    let d = fs::read_to_string(repo.join("d")).ok();
    let mine = fs::read_to_string(repo.join("n/mine.txt")).ok();
    let u = repo.join("n/u.txt").exists();
    let status = git(&repo, &["status", "--porcelain", "--untracked-files=all"]);
    let _ = fs::remove_dir_all(&area);
    eprintln!("plan: {plan:?}\nundone: {undone:?}\nstatus:\n{status}");
    assert_eq!(d.as_deref(), Some("my own file d\n"));
    assert_eq!(mine.as_deref(), Some("mine\n"));
    assert!(!u, "the stash's untracked file goes");
}

/// Finding: *Finish Checking Out* applies the autostash on the branch it checked out
/// (`pop_autostash_id`). When its untracked file is tracked there, git applies the changes to
/// tracked files and refuses the untracked one; `tracked_changes_applied` compares the working
/// tree with the stash's tree, so a file the branch changed too (merged with the user's change)
/// differs from it, and the pop is said `NotApplied` ("could not be applied again … still kept")
/// while the change is in the file.
#[test]
fn area3_finish_says_the_tracked_changes_came_back_on_a_branch_that_changed_them_too() {
    use ctrlgit_core::ops::{AutostashPopped, pop_autostash_id};
    let area = scratch("finish_untracked");
    let repo = area.join("repo");
    init(None, &repo);
    fs::write(repo.join("a.txt"), "1\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "target"]);
    fs::write(repo.join("a.txt"), "one\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    fs::write(repo.join("new.txt"), "the branch's\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "target"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("a.txt"), "1\n2\n3\n4\n5\n6\n7\neight (mine)\n").unwrap();
    fs::write(repo.join("new.txt"), "mine\n").unwrap();
    git(
        &repo,
        &[
            "stash",
            "push",
            "-q",
            "--include-untracked",
            "-m",
            "CtrlGit autostash before checking out 'target'",
        ],
    );
    let id = git(&repo, &["rev-parse", "stash@{0}"]);
    git(&repo, &["checkout", "-q", "target"]);
    let popped = pop_autostash_id(r(&repo), &id).expect("read");
    let a = fs::read_to_string(repo.join("a.txt")).unwrap();
    let _ = fs::remove_dir_all(&area);
    eprintln!("popped: {popped:?}\na.txt: {a}");
    assert!(a.contains("eight (mine)") && a.starts_with("one"), "{a}");
    assert!(
        matches!(popped, AutostashPopped::UntrackedKept(_)),
        "the change to a.txt is back, but the pop is said: {popped:?}"
    );
}

/// Finding (Basso): the user's global hook, turned off there (`hook.<name>.enabled=false`), is
/// turned on again by the repository's own `hook.<name>.enabled=true`, and git runs it on the
/// repository's events (checked with git 2.56); the trust question does not list it, as it
/// lists a `hook.<name>.event` the repository sets for the user's command. Runs in a child
/// process whose global settings are a file of the test.
#[test]
fn area3_a_users_hook_turned_on_by_the_repository_is_listed() {
    const CHILD: &str = "CTRLGIT_AREA3_TRUST_CHILD";
    let Ok(_global) = std::env::var(CHILD) else {
        let area = scratch("trust_enabled");
        let global = area.join("global.gitconfig");
        fs::write(
            &global,
            "[hook \"lint\"]\n\tcommand = npx lint-everything\n\tevent = pre-commit\n\tenabled = false\n",
        )
        .unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "area3_a_users_hook_turned_on_by_the_repository_is_listed",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, &global)
            .env("GIT_CONFIG_GLOBAL", &global)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        let _ = fs::remove_dir_all(&area);
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    };
    let area = scratch("trust_enabled_child");
    let repo = area.join("repo");
    fs::create_dir_all(&repo).unwrap();
    let plain = |args: &[&str]| {
        let out = Command::new("git").args(args).current_dir(&repo).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    plain(&["init", "-q"]);
    let listed = || -> Vec<(String, String)> {
        ctrlgit_core::trust::commands_run_by(r(&repo))
            .into_iter()
            .map(|c| (c.source, c.command))
            .collect()
    };
    assert!(listed().is_empty(), "the user's hook, off: {:?}", listed());
    plain(&["config", "hook.lint.enabled", "true"]);
    let now = listed();
    let _ = fs::remove_dir_all(&area);
    assert!(
        now.iter().any(|(_, command)| command == "npx lint-everything"),
        "the repository turns the user's hook on, and git runs it on its commits: {now:?}"
    );
}
