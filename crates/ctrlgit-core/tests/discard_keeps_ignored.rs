//! No discard deletes an ignored file, also when the rule that ignores it goes with the discard: a
//! `.gitignore` changed and not committed, a new folder with a `.gitignore` of its own, a
//! repository with no commit yet. With the bin on and off; and what the question names does go.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    WorkingTreeAction, WorkingTreePreview, discard_all_asked, discard_files_asked,
    discard_submodule_changes, discard_unstaged_changes_asked, discard_unstaged_files_asked,
    submodule_discard_preview, working_tree_preview,
};
use ctrlgit_core::types::FileChange;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The bin's switch is one for the process: the tests take turns.
static BIN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_keeps_ignored_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let repo = Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap());
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn has(&self, path: &str) -> bool {
        self.0.join(path).exists()
    }

    fn unstaged(&self) -> Vec<FileChange> {
        let status = ctrlgit_core::repo::working_status(self.root()).unwrap();
        ctrlgit_core::git::parse::parse_status(&status).unstaged
    }

    fn shown(&self, action: WorkingTreeAction) -> WorkingTreePreview {
        working_tree_preview(self.root(), &action).expect("the question's read")
    }
}

/// The discards of the window, each as it runs after its question.
const DISCARDS: [&str; 4] = [
    "discard all changes",
    "discard all of the unstaged list",
    "every row of the unstaged list",
    "every row, back to the last commit",
];

fn discard(repo: &Repo, how: &str) {
    let root = repo.root();
    let rows = repo.unstaged();
    let paths: Vec<String> = rows.iter().map(|row| row.path.clone()).collect();
    match how {
        "discard all changes" => {
            let shown = repo.shown(WorkingTreeAction::DiscardAll);
            discard_all_asked(root, &shown).map(|_| ())
        }
        "discard all of the unstaged list" => {
            let shown = repo.shown(WorkingTreeAction::DiscardUnstagedChanges(rows.clone()));
            discard_unstaged_changes_asked(root, &rows, &shown).map(|_| ())
        }
        "every row of the unstaged list" => {
            let shown = repo.shown(WorkingTreeAction::DiscardUnstagedFiles(paths.clone()));
            discard_unstaged_files_asked(root, &paths, &shown).map(|_| ())
        }
        _ => {
            let shown = repo.shown(WorkingTreeAction::DiscardFiles(paths.clone()));
            discard_files_asked(root, &paths, &shown)
        }
    }
    .expect(how);
}

fn with_the_bin_on_and_off(test: impl Fn(bool)) {
    let _turn = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for on in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(on);
        test(on);
    }
    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
}

#[test]
fn changes_discard_all__keeps_the_files_a_gitignore_not_committed_ignores() {
    with_the_bin_on_and_off(|bin| {
        for how in DISCARDS {
            let case = format!("{how}, bin {bin}");
            let repo = Repo::new();
            repo.write(".gitignore", "*.log\n");
            repo.write("a.txt", "a\n");
            repo.git(&["add", "."]);
            repo.git(&["commit", "-q", "-m", "base"]);
            repo.write(".gitignore", "*.log\n.env\nremotes/\n");
            repo.write(".env", "the only copy\n");
            repo.write("app/.env", "the only copy\n");
            repo.git(&["init", "-q", "--bare", "remotes/origin.git"]);
            repo.write("a.txt", "changed\n");
            repo.write("new/deep/file.txt", "new\n");
            discard(&repo, how);
            for kept in [".env", "app/.env", "remotes/origin.git/HEAD"] {
                assert!(repo.has(kept), "{case}: '{kept}' is gone");
            }
            assert!(!repo.has("new/deep/file.txt"), "{case}: named, it goes");
            assert_eq!(repo.git(&["diff", "HEAD"]), "", "{case}");
            if how.starts_with("discard all") {
                assert!(!repo.has("new"), "{case}: its folders go with it");
            }
        }
    });
}

/// A changed `.gitignore` that ignores less: those files are new for the list, which only counts
/// them. With the bin off the question names them.
#[test]
fn changes_discard_all__names_what_the_changed_gitignore_no_longer_ignores() {
    with_the_bin_on_and_off(|bin| {
        for in_process in [true, false] {
            let reads = common::in_process_reads();
            reads.set(in_process);
            let repo = Repo::new();
            repo.write(".gitignore", ".env\nbuild/\n*.log\n");
            repo.write("a.txt", "a\n");
            repo.git(&["add", "."]);
            repo.git(&["commit", "-q", "-m", "base"]);
            repo.write("app/.env", "the only copy\n");
            repo.write("build/deep/x", "built\n");
            repo.write("run.log", "log\n");
            repo.write("new.txt", "new\n");
            let shown = repo.shown(WorkingTreeAction::DiscardAll);
            assert_eq!(
                shown.no_longer_ignored, [""; 0],
                "bin {bin}: no rule changed"
            );
            repo.write(".gitignore", "*.log\n");
            let shown = repo.shown(WorkingTreeAction::DiscardAll);
            let note = shown.note().unwrap_or_default();
            let named = !bin && in_process;
            let expected: &[&str] = if named { &["app/.env", "build/"] } else { &[] };
            assert_eq!(shown.no_longer_ignored, expected, "bin {bin}");
            assert_eq!(note.contains("'app/.env', 'build/'"), named, "{note}");
            assert!(shown.loses("app/.env") && !shown.loses("run.log"));
        }
    });
}

#[test]
fn changes_discard_all__keeps_what_a_new_folder_ignores_by_itself() {
    with_the_bin_on_and_off(|bin| {
        for how in DISCARDS {
            let case = format!("{how}, bin {bin}");
            let repo = Repo::new();
            repo.write("a.txt", "a\n");
            repo.git(&["add", "."]);
            repo.git(&["commit", "-q", "-m", "base"]);
            repo.write("tool/.gitignore", ".env\ntarget/\n");
            repo.write("tool/src/main.rs", "new\n");
            repo.write("tool/.env", "the only copy\n");
            repo.write("tool/target/x", "built\n");
            discard(&repo, how);
            assert!(repo.has("tool/.env") && repo.has("tool/target/x"), "{case}");
            assert!(!repo.has("tool/src/main.rs"), "{case}: named, it goes");
            assert!(!repo.has("tool/.gitignore"), "{case}: named, it goes");
        }
    });
}

#[test]
fn changes_discard_all__before_the_first_commit_keeps_the_ignored_files() {
    with_the_bin_on_and_off(|bin| {
        for staged in [true, false] {
            for whole in [true, false] {
                let case = format!("staged {staged}, all changes {whole}, bin {bin}");
                let repo = Repo::new();
                repo.write(".gitignore", ".env\n");
                repo.write("src/a.txt", "a\n");
                repo.write(".env", "the only copy\n");
                repo.write("src/.env", "the only copy\n");
                if staged {
                    repo.git(&["add", "."]);
                }
                repo.write("new.txt", "new\n");
                if whole {
                    discard(&repo, "discard all changes");
                } else {
                    let paths = [".gitignore", "src/a.txt", "new.txt"].map(str::to_string);
                    let shown = repo.shown(WorkingTreeAction::DiscardFiles(paths.to_vec()));
                    discard_files_asked(repo.root(), &paths, &shown).expect(&case);
                }
                assert!(repo.has(".env") && repo.has("src/.env"), "{case}");
                for gone in [".gitignore", "src/a.txt", "new.txt"] {
                    assert!(!repo.has(gone), "{case}: '{gone}' was named");
                }
            }
        }
    });
}

#[test]
fn submodule_discard__keeps_what_a_new_folder_in_it_ignores_by_itself() {
    with_the_bin_on_and_off(|bin| {
        let library = Repo::new();
        library.write("lib.txt", "lib\n");
        library.git(&["add", "."]);
        library.git(&["commit", "-q", "-m", "lib"]);
        let repo = Repo::new();
        repo.git(&[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.root(),
            "sub",
        ]);
        repo.git(&["commit", "-q", "-m", "sub"]);
        repo.write("sub/tool/.gitignore", ".env\n");
        repo.write("sub/tool/main.rs", "new\n");
        repo.write("sub/tool/.env", "the only copy\n");
        let shown = submodule_discard_preview(repo.root(), "sub").unwrap();
        discard_submodule_changes(repo.root(), "sub", &shown, true).expect("discarded");
        assert!(repo.has("sub/tool/.env"), "bin {bin}");
        assert!(!repo.has("sub/tool/main.rs"), "bin {bin}: named, it goes");
    });
}

/// A conflict in a file only the other branch has, and a folder of nothing where the index adds a
/// submodule: what only the clean after the reset used to take still goes, the bin on or off.
#[test]
fn changes_discard_all__takes_what_leaves_the_index_with_the_reset() {
    with_the_bin_on_and_off(|bin| {
        let repo = Repo::new();
        repo.write("a.txt", "a\n");
        repo.write("gone.txt", "here\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-q", "-m", "base"]);
        repo.git(&["checkout", "-q", "-b", "other"]);
        repo.write("gone.txt", "changed there\n");
        repo.git(&["commit", "-q", "-am", "changed"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.git(&["rm", "-q", "gone.txt"]);
        repo.git(&["commit", "-q", "-m", "deleted"]);
        let merge = common::git()
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(["merge", "-q", "other"])
            .current_dir(&repo.0)
            .output()
            .unwrap();
        assert!(!merge.status.success(), "deleted here, changed there");
        assert!(repo.has("gone.txt"));
        let commit = repo.git(&["rev-parse", "HEAD"]);
        fs::create_dir_all(repo.0.join("libs/sub")).unwrap();
        let entry = format!("160000,{},libs/sub", commit.trim());
        repo.git(&["update-index", "--add", "--cacheinfo", &entry]);
        discard(&repo, "discard all changes");
        assert!(!repo.has("gone.txt"), "bin {bin}");
        assert!(!repo.has("libs"), "bin {bin}");
        assert_eq!(repo.git(&["status", "--porcelain"]), "", "bin {bin}");
    });
}

/// With the bin off a file git can't write back stops the discard before the untracked files go:
/// they are only deleted first where an ignore file goes with the discard.
#[cfg(unix)]
#[test]
fn changes_discard_all__with_the_bin_off_a_restore_that_fails_deletes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    with_the_bin_on_and_off(|bin| {
        if bin {
            return;
        }
        for how in DISCARDS {
            let repo = Repo::new();
            repo.write("closed/a.txt", "a\n");
            repo.git(&["add", "."]);
            repo.git(&["commit", "-qm", "base"]);
            repo.write("closed/a.txt", "changed\n");
            repo.write("mine.txt", "the only copy\n");
            let closed = repo.0.join("closed");
            let mode = |bits| fs::set_permissions(&closed, fs::Permissions::from_mode(bits));
            mode(0o555).unwrap();
            if fs::write(closed.join("probe"), "").is_ok() {
                // Root writes everywhere.
                mode(0o755).unwrap();
                return;
            }
            let result = std::panic::catch_unwind(|| discard(&repo, how));
            mode(0o755).unwrap();
            assert!(result.is_err(), "{how}: git can't write the file");
            assert!(
                repo.has("mine.txt"),
                "{how}: deleted for a discard not done"
            );
        }
    });
}
