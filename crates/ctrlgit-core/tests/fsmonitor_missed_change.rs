//! A change git's file system monitor missed (`core.fsmonitor`): git trusts the monitor's list
//! of changed files, so `git add` of the file did nothing and said nothing, `git restore` and
//! `git stash` found no change, while CtrlGit, which reads the files themselves, showed it
//! modified. Seen in a submodule on Windows, where the built-in daemon had missed an edit: the
//! file could not be staged, and the commit left it out.
//!
//! The monitor here is a hook that never reports a change, as that daemon did. CtrlGit's git
//! never asks it (`-c core.fsmonitor=false` on every command): the actions that compare the
//! files with the index see the change, and those that would overwrite or delete it refuse
//! (review 2026-11-20, D1–D5).

mod common;

use ctrlgit_core::ops;
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) -> String {
    git_with(dir, args, &[])
}

fn git_with(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
    let out = common::git()
        .args(args)
        .current_dir(dir)
        .envs(env.iter().copied())
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// What git sees when it looks at the files themselves. Without writing the index, which
/// would drop the monitor's token.
fn real_status(dir: &Path) -> String {
    git_with(
        dir,
        &["-c", "core.fsmonitor=false", "status", "--porcelain"],
        &[("GIT_OPTIONAL_LOCKS", "0")],
    )
}

/// A test's own folder in the temporary directory, empty.
fn area(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_fsmonitor_missed_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A new repository in `repo`, with the settings the tests need and nothing committed.
fn init(repo: &Path) {
    std::fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "T"),
        ("user.email", "t@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(repo, &["config", key, value]);
    }
}

/// Commits `files` with their contents in `repo`.
fn commit(repo: &Path, files: &[(&str, &str)], message: &str) {
    for (file, content) in files {
        std::fs::write(repo.join(file), content).unwrap();
    }
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", message]);
}

/// A monitor in `dir` that never reports a change: version 2 of the hook protocol, a token,
/// then the changed paths (none). Its path as git's shell reads it, also on Windows.
fn lying_monitor(dir: &Path) -> String {
    let hook = dir.join("fsmonitor-hook");
    std::fs::write(&hook, "#!/bin/sh\nprintf 'token\\0'\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    hook.to_string_lossy().replace('\\', "/")
}

/// Turns the monitor `hook` on in `repo` (a repository, a worktree or a submodule) and makes
/// git trust it for `files`: written a while before the index, as files usually are (git
/// checks a file written in the same second as the index whatever the monitor says, "racy
/// git"), the monitor's token saved in the index, and the files marked as the monitor last saw
/// them, unchanged (git does it on its own as it goes).
fn trust_the_monitor(repo: &Path, hook: &str, files: &[&str]) {
    let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    for file in files {
        std::fs::File::options()
            .write(true)
            .open(repo.join(file))
            .and_then(|f| f.set_modified(earlier))
            .unwrap();
    }
    git(repo, &["config", "core.fsmonitor", hook]);
    // A status that may write the index saves the monitor's token in it, and the files' stat
    // data as they are now.
    git(repo, &["status", "--porcelain"]);
    let mut args = vec!["update-index", "--fsmonitor-valid", "--"];
    args.extend(files);
    git(repo, &args);
}

/// Writes `content` to `file` of `repo` where the monitor doesn't look: git, asking the
/// monitor, sees no change.
fn miss_a_change(repo: &Path, file: &str, content: &str) {
    std::fs::write(repo.join(file), content).unwrap();
    assert_eq!(real_status(repo), format!(" M {file}\n"));
    assert_eq!(
        git(repo, &["status", "--porcelain"]),
        "",
        "the monitor hides the change from git"
    );
}

const MISSED: &str = "a changed where the monitor didn't look\n";

/// A repository with `a.txt` and `b.txt` committed, a monitor that never reports a change and
/// whose token is in the index, then `a.txt` changed: a change the monitor missed.
fn repo(name: &str) -> PathBuf {
    let dir = area(name);
    let repo = dir.join("repo");
    init(&repo);
    commit(&repo, &[("a.txt", "a\n"), ("b.txt", "b\n")], "base");
    let hook = lying_monitor(&dir);
    trust_the_monitor(&repo, &hook, &["a.txt", "b.txt"]);
    miss_a_change(&repo, "a.txt", MISSED);
    git(&repo, &["add", "--", "a.txt"]);
    assert_eq!(
        real_status(&repo),
        " M a.txt\n",
        "git add alone leaves the change unstaged"
    );
    repo
}

/// The contents of the files the tests' bin holds.
fn in_the_bin() -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            } else if let Ok(content) = std::fs::read_to_string(entry.path()) {
                found.push(content);
            }
        }
    }
    found
}

#[test]
fn a_change_the_monitor_missed_is_staged_and_committed() {
    let repo = repo("stage");
    let root = repo.to_str().unwrap();
    ops::stage_files(root, &["a.txt".to_string()]).unwrap();
    assert_eq!(real_status(&repo), "M  a.txt\n");
    ops::commit_changes(root, "test", false).unwrap();
    assert_eq!(
        git(&repo, &["show", "HEAD:a.txt"]),
        "a changed where the monitor didn't look\n"
    );
    assert_eq!(real_status(&repo), "");
    // git's own status is right again: the monitor's token, which missed the change, is gone.
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

#[test]
fn stage_all_takes_a_change_the_monitor_missed() {
    let repo = repo("stage_all");
    ops::stage_all(repo.to_str().unwrap()).unwrap();
    assert_eq!(real_status(&repo), "M  a.txt\n");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

/// D1: a discard decides what goes to the bin with `git diff`, which asked the monitor: the
/// missed change was discarded and was not in the bin. The only test of this binary that turns
/// the bin on, after a discard with it off.
#[test]
fn a_discard_with_the_bin_keeps_a_change_the_monitor_missed() {
    let without_bin = repo("discard");
    ops::discard_unstaged_files(without_bin.to_str().unwrap(), &["a.txt".to_string()]).unwrap();
    assert_eq!(
        std::fs::read_to_string(without_bin.join("a.txt")).unwrap(),
        "a\n"
    );
    assert_eq!(real_status(&without_bin), "");
    let _ = std::fs::remove_dir_all(without_bin.parent().unwrap());

    type Discard = fn(&str) -> ctrlgit_core::AppResult<()>;
    let discards: [(&str, Discard); 3] = [
        ("discard_files", |root| {
            ops::discard_files(root, &["a.txt".to_string()])
        }),
        ("discard_unstaged_files", |root| {
            ops::discard_unstaged_files(root, &["a.txt".to_string()]).map(|_| ())
        }),
        ("discard_unstaged_changes", |root| {
            ops::discard_unstaged_changes(root, &unstaged_a_change()).map(|_| ())
        }),
    ];
    for (name, discard) in discards {
        let repo = repo(name);
        let change = format!("{name}: {MISSED}");
        miss_a_change(&repo, "a.txt", &change);
        // On this thread alone: the setting is the whole process's, the other tests' too.
        ctrlgit_core::trash::with_the_bin_as_asked(true, || discard(repo.to_str().unwrap()))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("a.txt")).unwrap(),
            "a\n",
            "{name}"
        );
        assert_eq!(real_status(&repo), "", "{name}");
        assert!(
            in_the_bin().contains(&change),
            "{name}: the change is in the bin: {:?}",
            in_the_bin()
        );
        let _ = std::fs::remove_dir_all(repo.parent().unwrap());
    }
    let _ = std::fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
}

fn unstaged_a_change() -> Vec<ctrlgit_core::types::FileChange> {
    vec![ctrlgit_core::types::FileChange {
        status: "M".to_string(),
        path: "a.txt".to_string(),
        old_path: None,
    }]
}

#[test]
fn a_change_the_monitor_missed_is_stashed() {
    let repo = repo("stash");
    ops::stash_push(repo.to_str().unwrap(), None, false, Some("missed")).unwrap();
    assert_eq!(real_status(&repo), "");
    assert_eq!(
        git(&repo, &["show", "stash@{0}:a.txt"]),
        "a changed where the monitor didn't look\n"
    );
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

#[test]
fn a_checkout_never_overwrites_a_change_the_monitor_missed() {
    let repo = repo("checkout");
    let root = repo.to_str().unwrap();
    // Another branch with another a.txt, made without touching the working tree.
    let blob = common::git()
        .args(["hash-object", "-w", "--stdin"])
        .current_dir(&repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"a on other\n")?;
            child.wait_with_output()
        })
        .unwrap();
    let blob = String::from_utf8_lossy(&blob.stdout).trim().to_string();
    let b_blob = git(&repo, &["rev-parse", "HEAD:b.txt"]);
    let tree_input = format!(
        "100644 blob {blob}\ta.txt\n100644 blob {}\tb.txt\n",
        b_blob.trim()
    );
    let tree = common::git()
        .args(["mktree"])
        .current_dir(&repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(tree_input.as_bytes())?;
            child.wait_with_output()
        })
        .unwrap();
    let tree = String::from_utf8_lossy(&tree.stdout).trim().to_string();
    let commit = git(&repo, &["commit-tree", &tree, "-p", "HEAD", "-m", "other"]);
    git(&repo, &["branch", "other", commit.trim()]);

    let result = ops::checkout(root, "other");
    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        std::fs::read_to_string(repo.join("a.txt")).unwrap(),
        "a changed where the monitor didn't look\n",
        "the change is still there"
    );
    assert_eq!(git(&repo, &["branch", "--show-current"]).trim(), "main");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

/// D2: `git worktree remove` checks that the worktree is clean with a status inside it, which
/// asked the monitor: the worktree went with the change.
#[test]
fn a_worktree_with_a_change_the_monitor_missed_is_not_removed() {
    let repo = repo("worktree");
    let root = repo.to_str().unwrap();
    let dir = repo.parent().unwrap().to_path_buf();
    let wt = dir.join("wt");
    git(
        &repo,
        &["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()],
    );
    trust_the_monitor(&wt, &lying_monitor(&dir), &["a.txt", "b.txt"]);
    miss_a_change(&wt, "a.txt", MISSED);

    let result = ops::worktree_remove(root, wt.to_str().unwrap(), false);
    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        std::fs::read_to_string(wt.join("a.txt")).unwrap(),
        MISSED,
        "the worktree and its change are still there"
    );
    assert!(git(&repo, &["worktree", "list"]).contains("[side]"));
    let _ = std::fs::remove_dir_all(dir);
}

/// A superproject `repo` in `dir` with the submodule `sub` (`a.txt` at v1, then v2), and the
/// monitor that never reports a change on in the submodule, as on Matteo's machine. With
/// `recorded_behind` the superproject records v1 while the submodule has v2 checked out, as
/// after a checkout of an older commit of the superproject.
fn superproject(name: &str, recorded_behind: bool) -> (PathBuf, PathBuf) {
    let dir = area(name);
    let lib = dir.join("lib");
    init(&lib);
    commit(&lib, &[("a.txt", "v1\n")], "v1");
    commit(&lib, &[("a.txt", "v2\n")], "v2");
    let repo = dir.join("repo");
    init(&repo);
    commit(&repo, &[("README", "super\n")], "base");
    git(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            "--",
            // Forward slashes, as git writes paths in `.gitmodules`, also on Windows.
            &lib.to_string_lossy().replace('\\', "/"),
            "sub",
        ],
    );
    git(&repo, &["commit", "-q", "-m", "sub at v2"]);
    let sub = repo.join("sub");
    if recorded_behind {
        git(&sub, &["checkout", "-q", "HEAD~1"]);
        git(&repo, &["commit", "-q", "-am", "sub at v1"]);
        git(&sub, &["checkout", "-q", "main"]);
    }
    trust_the_monitor(&sub, &lying_monitor(&dir), &["a.txt"]);
    (repo, sub)
}

/// D3: `git submodule update` checks the recorded commit out in the submodule, which asked the
/// submodule's monitor: the checkout overwrote the change. Also after a checkout (*Update
/// submodules after checkout*).
#[test]
fn a_submodule_update_never_overwrites_a_change_the_monitor_missed() {
    let (repo, sub) = superproject("submodule_update", true);
    let root = repo.to_str().unwrap();
    let change = "v2 and a change where the monitor didn't look\n";
    miss_a_change(&sub, "a.txt", change);
    let head = git(&sub, &["rev-parse", "HEAD"]);

    let update = ops::update_submodules(root, None, false);
    let after_checkout = ops::update_submodules_after_checkout(root, false);
    assert!(update.is_err(), "{update:?}");
    assert!(after_checkout.is_err(), "{after_checkout:?}");
    assert_eq!(std::fs::read_to_string(sub.join("a.txt")).unwrap(), change);
    assert_eq!(git(&sub, &["rev-parse", "HEAD"]), head, "still at v2");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

/// D4: `git submodule deinit` without `-f` refuses a submodule with local changes; asking the
/// monitor it cleared the submodule's folder.
#[test]
fn a_submodule_deinit_refuses_a_change_the_monitor_missed() {
    let (repo, sub) = superproject("submodule_deinit", false);
    miss_a_change(&sub, "a.txt", MISSED);

    let result = ops::deinit_submodule(repo.to_str().unwrap(), "sub", false);
    assert!(result.is_err(), "{result:?}");
    assert_eq!(std::fs::read_to_string(sub.join("a.txt")).unwrap(), MISSED);
    assert_eq!(real_status(&sub), " M a.txt\n");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

/// D5: `git bisect start <bad> <good>` checks out the commit in the middle, which asked the
/// monitor: the checkout overwrote the change.
#[test]
fn bisect_never_overwrites_a_change_the_monitor_missed() {
    let dir = area("bisect");
    let repo = dir.join("repo");
    init(&repo);
    for version in ["v1", "v2", "v3"] {
        commit(&repo, &[("a.txt", &format!("{version}\n"))], version);
    }
    trust_the_monitor(&repo, &lying_monitor(&dir), &["a.txt"]);
    let change = "v3 and a change where the monitor didn't look\n";
    miss_a_change(&repo, "a.txt", change);
    let head = git(&repo, &["rev-parse", "HEAD"]);

    let result = ctrlgit_core::bisect::bisect_start(repo.to_str().unwrap(), "HEAD", Some("HEAD~2"));
    assert!(result.is_err(), "{result:?}");
    assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), change);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    let _ = std::fs::remove_dir_all(dir);
}

/// The refresh's status shows a change the monitor missed with either reader: the in-process
/// one never asks the monitor, and `git status` no longer does. Here `git status` reads (a
/// sparse index times the two readers; git is made the faster), as the monitor once made it.
#[test]
fn the_status_always_shows_a_change_the_monitor_missed() {
    use ctrlgit_core::git::status_choice::{self, Reader};
    let repo = repo("status");
    let root = repo.to_str().unwrap();
    // Without a sparse index nothing is timed: the monitor alone no longer brings `git status` in.
    status_choice::forget(Some(root));
    for _ in 0..status_choice::PROBE_EVERY {
        assert!(
            ctrlgit_core::repo::working_status(root)
                .unwrap()
                .contains(" M a.txt\0")
        );
    }
    assert_eq!(status_choice::times(root), (None, None));

    git(&repo, &["config", "index.sparse", "true"]);
    for _ in 0..8 {
        status_choice::record(root, Reader::InProcess, std::time::Duration::from_secs(5));
        status_choice::record(root, Reader::Git, std::time::Duration::from_micros(1));
    }
    // git, made the faster, is judged against the files in a sandwich, then reads alone.
    assert_eq!(
        status_choice::next_pick(root),
        status_choice::Pick::Sandwich
    );
    for _ in 0..status_choice::PROBE_EVERY {
        assert!(
            ctrlgit_core::repo::working_status(root)
                .unwrap()
                .contains(" M a.txt\0"),
            "the change is in the list"
        );
    }
    status_choice::forget(Some(root));
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}
