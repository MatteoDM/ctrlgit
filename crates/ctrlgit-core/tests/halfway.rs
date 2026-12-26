//! What an action that stopped part way says: which files were already changed, what a hook's
//! failure is and is not (phase 2 of the plan by roots, cause E).

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops;
use ctrlgit_core::types::FileChange;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

impl Repo {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_halfway_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "test@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
            ("filter.held.clean", "cat"),
            ("filter.held.smudge", "cat"),
            ("filter.held.required", "true"),
            ("protocol.file.allow", "always"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.write(".gitattributes", "*.bin filter=held\n");
        for path in ["a.txt", "m.bin", "z.txt"] {
            repo.write(path, "one\n");
        }
        repo.commit("one");
        for path in ["a.txt", "m.bin", "z.txt"] {
            repo.write(path, "two\n");
        }
        repo.commit("two");
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.0, args)
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_else(|error| format!("<{error}>"))
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn post_checkout(&self, script: &str) {
        let hook = self.0.join(".git/hooks/post-checkout");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        let script = format!("#!/bin/sh\n{script}\n");
        #[cfg(unix)]
        common::write_executable(&hook, script);
        #[cfg(not(unix))]
        fs::write(&hook, script).unwrap();
    }
}

fn paths(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

/// git runs `post-checkout` for a discard too, and exits with its code: the files are back.
#[test]
fn changes_discard__a_failed_post_checkout_is_still_a_discard() {
    let repo = Repo::new("hook");
    repo.post_checkout("echo 'the hook says no' >&2; exit 1");
    let all = ["a.txt", "m.bin", "z.txt"];
    for everything in [false, true] {
        for path in all {
            repo.write(path, "mine\n");
        }
        let error = if everything {
            let unstaged: Vec<FileChange> = all
                .iter()
                .map(|path| FileChange {
                    status: "M".into(),
                    path: path.to_string(),
                    old_path: None,
                })
                .collect();
            ops::discard_unstaged_changes(repo.root(), &unstaged).map(|_| ())
        } else {
            ops::discard_files(repo.root(), &paths(&all))
        }
        .unwrap_err();
        for path in all {
            assert_eq!(repo.read(path), "two\n", "{error}");
        }
        let AppError::PartlyDone(said) = &error else {
            panic!("{error:?}");
        };
        assert!(
            said.starts_with("The files were put back, but the post-checkout hook failed."),
            "{said}"
        );
        assert!(said.contains("the hook says no"), "{said}");
        assert!(!said.contains("then git failed"), "{said}");
    }
}

/// A file git could not write is still a failure, hook or not, and what was already replaced is named.
#[test]
fn changes_restore_file__one_that_stops_names_the_files_already_replaced() {
    for hook in [false, true] {
        let repo = Repo::new("names");
        if hook {
            repo.post_checkout("exit 1");
        }
        repo.git(&["config", "filter.held.smudge", "false"]);
        let error = ops::restore_files_from(
            repo.root(),
            "HEAD~1",
            &paths(&["a.txt", "m.bin", "z.txt"]),
            false,
        )
        .unwrap_err()
        .to_string();
        assert_eq!(repo.read("a.txt"), "one\n");
        assert!(
            error.contains("'a.txt'") && error.contains("already put back, not"),
            "{error}"
        );
        assert!(error.contains("'m.bin'"), "{error}");
        assert!(!error.contains("post-checkout hook failed"), "{error}");
    }
}

#[test]
fn reset_hard__one_that_stops_part_way_says_the_branch_has_not_moved() {
    let repo = Repo::new("reset");
    let tip = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["config", "filter.held.smudge", "false"]);
    let error = ops::hard_reset(repo.root(), "HEAD~1")
        .unwrap_err()
        .to_string();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert!(error.contains("the branch has not moved"), "{error}");
    assert!(
        error.contains("'a.txt' is already as that commit has it"),
        "{error}"
    );
}

/// The lock stopped `git rm` once `deinit` had emptied the folder.
#[test]
fn submodule_delete__a_lock_stops_it_before_the_folder_is_emptied() {
    let repo = Repo::new("submodule");
    let lib = repo.0.join(".git/lib-origin");
    fs::create_dir_all(&lib).unwrap();
    git(&lib, &["init", "-q", "-b", "main"]);
    git(&lib, &["config", "user.name", "t"]);
    git(&lib, &["config", "user.email", "t@example.invalid"]);
    fs::write(lib.join("lib.txt"), "lib\n").unwrap();
    git(&lib, &["add", "."]);
    git(&lib, &["commit", "-q", "-m", "lib"]);
    repo.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        lib.to_str().unwrap(),
        "lib",
    ]);
    repo.git(&["commit", "-q", "-m", "a submodule"]);
    fs::write(repo.0.join(".git/index.lock"), "").unwrap();

    let error = ops::delete_submodule(repo.root(), "lib", "lib", false).unwrap_err();

    assert!(
        matches!(&error, AppError::Refused(why) if why.starts_with("Submodule 'lib' was not deleted")),
        "{error:?}"
    );
    assert_eq!(repo.read("lib/lib.txt"), "lib\n");
    fs::remove_file(repo.0.join(".git/index.lock")).unwrap();
    ops::delete_submodule(repo.root(), "lib", "lib", false).unwrap();
    assert!(!repo.0.join("lib").exists());
}

/// git turned the sparse checkout on, with no folder, before the lock stopped it.
#[test]
fn large_repo_sparse_folders__a_lock_changes_nothing() {
    let repo = Repo::new("sparse");
    fs::create_dir_all(repo.0.join("dir")).unwrap();
    repo.write("dir/d.txt", "d\n");
    repo.commit("a folder");
    fs::write(repo.0.join(".git/index.lock"), "").unwrap();

    let error = ops::sparse_checkout_set(repo.root(), &paths(&["dir"])).unwrap_err();

    assert!(matches!(error, AppError::Refused(_)), "{error:?}");
    let output = common::git()
        .args(["config", "core.sparseCheckout"])
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert_ne!(String::from_utf8_lossy(&output.stdout).trim(), "true");
}

/// git never began: the change there is the user's, and was said written by git, to be discarded.
#[test]
fn reset_hard__one_that_never_began_names_no_change_of_the_users() {
    let repo = Repo::new("never");
    repo.git(&["config", "core.hooksPath", "/nowhere"]);
    repo.write("a.txt", "work\n");
    // No other test here looks at the bin.
    ctrlgit_core::trash::set_discard_to_trash(false);
    fs::write(repo.0.join(".git/index.lock"), "").unwrap();
    let error = ops::hard_reset(repo.root(), "HEAD~1").unwrap_err();
    assert!(matches!(error, AppError::Refused(_)), "{error:?}");
    fs::remove_file(repo.0.join(".git/index.lock")).unwrap();

    repo.write("z.txt", "one\n");
    repo.git(&["config", "filter.held.smudge", "false"]);
    let error = ops::hard_reset(repo.root(), "HEAD~1")
        .unwrap_err()
        .to_string();
    assert!(!error.contains("'m.bin'"), "{error}");
    assert!(error.contains("'z.txt'"), "{error}");
}

/// A hook that is only there is not what failed: git did not do what was asked.
#[test]
fn changes_discard__a_failure_of_gits_is_not_put_on_the_hook() {
    let repo = Repo::new("not_the_hook");
    repo.post_checkout("exit 0");
    // Only staged, the file as the last commit has it; and another git at work.
    repo.write("a.txt", "staged\n");
    repo.git(&["add", "a.txt"]);
    repo.write("a.txt", "two\n");
    fs::write(repo.0.join(".git/index.lock"), "").unwrap();
    let error = ops::discard_files(repo.root(), &paths(&["a.txt"]))
        .unwrap_err()
        .to_string();
    assert!(!error.contains("were put back"), "{error}");
    assert!(ops::is_lock_file_error(&error), "{error}");
    fs::remove_file(repo.0.join(".git/index.lock")).unwrap();
    repo.git(&["reset", "-q", "--hard"]);

    // Marked, so that no diff shows it, and its filter fails: git has deleted it.
    repo.git(&["update-index", "--assume-unchanged", "m.bin"]);
    repo.write("m.bin", "mine\n");
    repo.git(&["config", "filter.held.smudge", "false"]);
    let error = ops::restore_files_from(repo.root(), "HEAD", &paths(&["m.bin"]), false)
        .unwrap_err()
        .to_string();
    assert!(!error.contains("were put back"), "{error}");
}

/// The new file is back already, from an earlier apply; one that git cannot write is not: the stash is the
/// only copy of its change.
#[cfg(unix)]
#[test]
fn stash_pop__is_kept_while_one_of_its_changes_is_not_in_the_files() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new("only_copy");
    fs::create_dir_all(repo.0.join("ro")).unwrap();
    repo.write("ro/b.txt", "one\n");
    repo.commit("a folder");
    for path in ["a.txt", "ro/b.txt", "new.txt"] {
        repo.write(path, "MINE\n");
    }
    repo.git(&["stash", "push", "-q", "-u"]);
    let id = repo.git(&["rev-parse", "stash@{0}"]);
    repo.write("new.txt", "MINE\n");
    let mode = |mode| {
        let folder = repo.0.join("ro");
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o555);
    let popped = ops::pop_autostash_id(repo.root(), &id);
    mode(0o755);

    assert!(
        !matches!(popped, Ok(ops::AutostashPopped::Applied)),
        "{popped:?}"
    );
    assert_eq!(repo.git(&["stash", "list", "--format=%H"]), id);

    // With nothing in the way, and the files as they were, it is applied and goes.
    repo.git(&["reset", "-q", "--hard"]);
    let popped = ops::pop_autostash_id(repo.root(), &id).unwrap();
    assert_eq!(popped, ops::AutostashPopped::Applied);
    assert_eq!(repo.read("ro/b.txt"), "MINE\n");
    assert_eq!(repo.git(&["stash", "list"]), "");
}

/// git took it off the index and could not delete it: with a hook that fails too, it was said put back.
#[cfg(unix)]
#[test]
fn changes_discard__a_new_file_git_cannot_delete_is_not_said_put_back() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new("not_deleted");
    repo.post_checkout("exit 1");
    ctrlgit_core::trash::set_discard_to_trash(false);
    fs::create_dir_all(repo.0.join("ro")).unwrap();
    repo.write("ro/new.txt", "new\n");
    repo.git(&["add", "-A"]);
    let mode = |mode| {
        let folder = repo.0.join("ro");
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o555);
    let done = ops::discard_files(repo.root(), &paths(&["ro/new.txt"]));
    mode(0o755);
    let error = done.unwrap_err().to_string();
    assert!(!error.contains("were put back"), "{error}");
}

/// A tracking ref two remotes write can be checked out, not tracked: git says so in words of its own.
#[test]
fn branch_track_remote__a_ref_two_remotes_write_is_checked_out() {
    let repo = Repo::new("ambiguous");
    repo.git(&["update-ref", "refs/remotes/origin/feat", "HEAD~1"]);
    for name in ["origin", "other"] {
        repo.git(&["remote", "add", name, "https://example.invalid/r.git"]);
        let key = format!("remote.{name}.fetch");
        repo.git(&["config", &key, "+refs/heads/*:refs/remotes/origin/*"]);
    }
    ops::checkout(repo.root(), "origin/feat").unwrap();
    assert_eq!(repo.git(&["branch", "--show-current"]), "feat");
    assert_eq!(repo.read("a.txt"), "one\n");
}

/// git makes the branch last: when it cannot, the files and the index are already the target's.
#[test]
fn branch_track_remote__put_back_takes_the_index_back_too() {
    let repo = Repo::new("index");
    fs::create_dir_all(repo.0.join("d")).unwrap();
    repo.write("d/x.txt", "x\n");
    fs::create_dir_all(repo.0.join("d2")).unwrap();
    fs::create_dir_all(repo.0.join("m")).unwrap();
    repo.write("m/f.txt", "two\n");
    repo.write("d2/x.txt", "x\n");
    repo.commit("a folder");
    repo.git(&["branch", "feat"]);
    repo.git(&["checkout", "-q", "-b", "far"]);
    repo.write("added.txt", "far\n");
    repo.write("a.txt", "far\n");
    repo.write("m/f.txt", "far\n");
    repo.git(&["rm", "-q", "z.txt", "d/x.txt", "d2/x.txt"]);
    // A folder where `main` has a file.
    fs::create_dir_all(repo.0.join("z.txt")).unwrap();
    repo.write("z.txt/in.txt", "far\n");
    repo.commit("far");
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["update-ref", "refs/remotes/origin/feat/x", "far"]);
    let url = "https://example.invalid/r.git";
    repo.git(&["remote", "add", "origin", url]);

    ops::checkout(repo.root(), "origin/feat/x").unwrap_err();
    let all = paths(&[
        "a.txt",
        "added.txt",
        "d/x.txt",
        "d2/x.txt",
        "m/f.txt",
        "z.txt",
        "z.txt/in.txt",
    ]);
    let put_back = || ops::put_back_half_done(repo.root(), "origin/feat/x", &all);

    // A file saved since, or one, also ignored, where git would write: refused, with nothing changed.
    fs::write(repo.0.join(".git/info/exclude"), "ignored\n*.log\nd2\n").unwrap();
    for (path, text) in [
        ("a.txt", "saved since\n"),
        ("d", "mine\n"),
        ("d2", "mine, ignored\n"),
        ("z.txt/mine.log", "mine, ignored\n"),
    ] {
        let before = fs::read(repo.0.join(path)).ok();
        repo.write(path, text);
        let error = put_back().unwrap_err();
        assert!(matches!(&error, AppError::Refused(_)), "{error:?}");
        assert_eq!(repo.read(path), text);
        assert!(repo.0.join("added.txt").exists());
        match before {
            Some(before) => fs::write(repo.0.join(path), before).unwrap(),
            None => fs::remove_file(repo.0.join(path)).unwrap(),
        }
    }

    // A folder the user moved away and linked.
    #[cfg(unix)]
    {
        fs::rename(repo.0.join("m"), repo.0.join("ignored")).unwrap();
        std::os::unix::fs::symlink("ignored", repo.0.join("m")).unwrap();
        put_back().unwrap_err();
        assert!(repo.0.join("m").symlink_metadata().unwrap().is_symlink());
        fs::remove_file(repo.0.join("m")).unwrap();
        fs::rename(repo.0.join("ignored"), repo.0.join("m")).unwrap();
    }

    // One only touched since is no change.
    let touched = fs::File::options()
        .write(true)
        .open(repo.0.join("a.txt"))
        .unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    touched.set_modified(later).unwrap();
    drop(touched);
    assert_eq!(put_back().unwrap().kept, Vec::<String>::new());
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(repo.read("a.txt"), "two\n");
    assert_eq!(repo.read("z.txt"), "two\n");
}

/// Stopped in the files, the index not written: one of git's files the user staged is the user's now.
#[test]
fn branch_checkout__put_back_leaves_a_file_the_user_staged_since() {
    let repo = Repo::new("staged_since");
    repo.git(&["checkout", "-q", "-b", "far"]);
    for path in ["a.txt", "z.txt"] {
        repo.write(path, "far\n");
    }
    repo.commit("far");
    repo.git(&["checkout", "-q", "main"]);
    for path in ["a.txt", "z.txt"] {
        repo.write(path, "far\n");
    }
    repo.git(&["add", "a.txt"]);
    let done = ops::put_back_half_done(repo.root(), "far", &paths(&["a.txt", "z.txt"])).unwrap();
    assert_eq!((done.put_back, done.kept), (1, vec!["a.txt".to_string()]));
    assert_eq!(repo.git(&["status", "--porcelain"]), "M  a.txt");
}

/// The index written, and one of the files changed and staged since: git refuses, and it is said. All of
/// git's files were taken for the user's, and left.
#[test]
fn branch_checkout__put_back_over_a_written_index_says_why_it_is_refused() {
    let repo = Repo::new("written");
    repo.git(&["checkout", "-q", "-b", "far"]);
    for path in ["a.txt", "z.txt"] {
        repo.write(path, "far\n");
    }
    repo.commit("far");
    // git stopped before `HEAD`.
    repo.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    repo.write("a.txt", "mine\n");
    repo.git(&["add", "a.txt"]);
    let all = paths(&["a.txt", "z.txt"]);
    let error = ops::put_back_half_done(repo.root(), "far", &all).unwrap_err();
    assert!(matches!(&error, AppError::Refused(_)), "{error:?}");
    assert!(error.to_string().contains("a.txt"), "{error}");
    assert_eq!(repo.read("a.txt"), "mine\n");
}

/// Windows, the bin off: git put back the files before the one held open and stopped, the conflict was gone
/// from the index, and with the file closed there was *Nothing to undo*.
#[cfg(windows)]
#[test]
fn stash_undo_apply__a_file_held_open_refuses_with_the_bin_off_too() {
    use std::os::windows::fs::OpenOptionsExt;
    ctrlgit_core::trash::set_discard_to_trash(false);
    let repo = Repo::new("undo");
    repo.write("a.txt", "from the stash\n");
    repo.write("z.txt", "from the stash\n");
    repo.git(&["stash", "push", "-q", "-m", "wip"]);
    repo.write("a.txt", "committed since\n");
    repo.commit("since");
    assert!(ops::stash_apply(repo.root(), "stash@{0}").is_err());
    let clash = repo.read("a.txt");
    let in_use = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(repo.0.join("z.txt"))
        .unwrap();
    let error = ops::undo_stash_apply(repo.root()).unwrap_err().to_string();
    assert!(
        error.starts_with("Nothing was undone") && error.contains("'z.txt' is open"),
        "{error}"
    );
    assert_eq!(repo.read("a.txt"), clash);
    drop(in_use);
    ops::undo_stash_apply(repo.root()).expect("the undo, the file closed");
    assert_eq!(repo.read("z.txt"), "two\n");
}
