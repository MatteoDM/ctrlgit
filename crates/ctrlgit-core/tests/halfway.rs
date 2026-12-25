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
