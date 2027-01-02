//! Two names that are one thing: files whose names differ only by case, where the disk ignores it
//! (RESTOREFILE-W2 and DISCARD-W1 of the search for lost work), branches and tags too (REFS-W1); and the
//! names git keeps in no stash (WINDOWS-W1), or that Windows reads as another file's (WINDOWS-4).
//!
//! The first ones need a disk that ignores case: Windows and macOS have one, Linux a folder made so
//! (`chattr +F` where the file system allows it) given in `TMPDIR`. Elsewhere they say the names stay two.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{self, WorkingTreeAction, working_tree_preview};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);
/// The tests' bin, and whether discards go there, are the process's.
static BIN: Mutex<()> = Mutex::new(());

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("ctrlgit_alike_{}_{id}", std::process::id()));
        std::fs::create_dir_all(&root).expect("create the repository");
        let repo = Self(ctrlgit_core::git::discover::canonical_path(&root).expect("canonical"));
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "ctrlgit@example.invalid"),
            ("core.autocrlf", "false"),
            ("maintenance.auto", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("a UTF-8 path")
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("start git");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn write(&self, file: &str, contents: &str) {
        let file = self.0.join(file);
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("create the folder");
        std::fs::write(as_named(&file), contents).expect("write");
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(as_named(&self.0.join(file))).ok()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn ignores_case(&self) -> bool {
        self.write("ProbE", "");
        let ignores = self.0.join("probe").exists();
        std::fs::remove_file(self.0.join("ProbE")).expect("remove the probe");
        ignores
    }

    /// `git mv` of the first part of the path, by a name of its own: a rename that changes only the case
    /// does nothing in a Linux folder that ignores it.
    fn rename(&self, old: &str, new: &str) {
        let first = |path: &str| path.split('/').next().expect("a name").to_string();
        self.git(&["mv", &first(old), "between"]);
        self.git(&["mv", "between", &first(new)]);
    }

    fn status(&self) -> String {
        self.git(&["status", "--porcelain", "--no-renames"])
    }
}

/// `path` as Windows takes it without changing its name: `aux.h` is a device's in the ordinary form, and
/// `odd.` is `odd`.
fn as_named(path: &std::path::Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(format!(
            r"\\?\{}",
            path.display().to_string().replace('/', r"\")
        ))
    } else {
        path.to_path_buf()
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

fn bin_holds(text: &str) -> bool {
    let mut folders = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else if std::fs::read(entry.path()).is_ok_and(|b| b == text.as_bytes()) {
                return true;
            }
        }
    }
    false
}

/// The version before a rename that changes only the case is written over the file of today: its changes
/// are asked about, and go to the bin.
#[test]
fn changes_restore_file__a_name_of_another_case_asks_about_the_file_it_replaces() {
    let _bin = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for (old, new) in [("Readme.txt", "readme.txt"), ("Docs/a.txt", "docs/a.txt")] {
        for marked in [false, true] {
            let repo = Repo::new();
            let one_file = repo.ignores_case();
            repo.write(old, "one\n");
            let before = repo.commit("one");
            repo.rename(old, new);
            repo.git(&["commit", "-qm", "case"]);
            let work = format!("work on {new} {marked}\n");
            if marked {
                repo.git(&["update-index", "--skip-worktree", new]);
            }
            repo.write(new, &work);

            let asked = names(&[old]);
            let uncommitted = ops::uncommitted_paths(repo.root(), &asked).expect("read");
            let marks = ops::marked_paths(repo.root(), &asked).expect("read");
            let done = ops::restore_file_known(repo.root(), &before, old, false, None)
                .unwrap_or_else(|error| panic!("{old}, marked {marked}: {error}"));
            if one_file {
                assert_eq!(marks.len(), usize::from(marked), "{old}");
                assert!(
                    marked || uncommitted == names(&[new]),
                    "{old}: {uncommitted:?}"
                );
                assert!(done.binned && bin_holds(&work), "{old}, marked {marked}");
                assert_eq!(repo.read(old).as_deref(), Some("one\n"));
            } else {
                assert!(
                    uncommitted.is_empty() && marks.is_empty(),
                    "two files: {uncommitted:?}"
                );
                assert_eq!(
                    repo.read(new).as_deref(),
                    Some(work.as_str()),
                    "the other file"
                );
            }
        }
    }
}

/// A file where a folder of the path goes, under another case, is asked about and goes to the bin too; and
/// the disk is what counts, not `core.ignoreCase`.
#[test]
fn changes_restore_file__a_file_of_another_case_where_the_folder_goes_is_asked_about() {
    let _bin = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for (tracked, setting) in [
        (false, None),
        (true, None),
        (false, Some("false")),
        (true, Some("true")),
    ] {
        let repo = Repo::new();
        let one_file = repo.ignores_case();
        repo.write("Foo/x", "one\n");
        let before = repo.commit("one");
        repo.git(&["rm", "-q", "Foo/x"]);
        repo.write("other", "other\n");
        if tracked {
            repo.write("foo", "old\n");
        }
        repo.commit("two");
        if let Some(setting) = setting {
            repo.git(&["config", "core.ignorecase", setting]);
        }
        let work = format!("work, {tracked} {setting:?}\n");
        repo.write("foo", &work);
        let asked = ops::uncommitted_paths(repo.root(), &names(&["Foo/x"])).expect("read");
        let done = ops::restore_file_known(repo.root(), &before, "Foo/x", false, None)
            .unwrap_or_else(|error| panic!("{tracked} {setting:?}: {error}"));
        assert_eq!(repo.read("Foo/x").as_deref(), Some("one\n"));
        if one_file {
            assert_eq!(asked, names(&["foo"]), "{tracked} {setting:?}");
            assert!(done.binned && bin_holds(&work), "{tracked} {setting:?}");
        } else {
            assert!(asked.is_empty(), "{asked:?}");
            assert_eq!(repo.read("foo").as_deref(), Some(work.as_str()));
        }
    }
}

/// Restoring both sides of such a rename leaves the file on disk, not deleted under its new name.
#[test]
fn changes_restore_file__both_names_of_a_case_only_rename_leave_the_file() {
    let _bin = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = Repo::new();
    repo.write("Readme.txt", "one\n");
    let before = repo.commit("one");
    repo.rename("Readme.txt", "readme.txt");
    repo.git(&["commit", "-qm", "case"]);
    let both = names(&["Readme.txt", "readme.txt"]);
    ops::restore_files_from(repo.root(), &before, &both, true).expect("restored");
    assert_eq!(repo.read("Readme.txt").as_deref(), Some("one\n"));
    assert_eq!(
        repo.git(&["diff", "--name-only"]),
        "",
        "as the index has it"
    );
}

/// A staged rename that changes only the case, discarded in every way: one file in the question and in
/// the bin, and the committed one back.
#[test]
fn changes_discard_all__a_case_only_rename_is_one_file() {
    let _bin = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        for way in ["all", "rows", "hard reset"] {
            let repo = Repo::new();
            let one_file = repo.ignores_case();
            repo.write("Foo.txt", "committed\n");
            repo.write("z.txt", "z\n");
            repo.commit("one");
            repo.rename("Foo.txt", "foo.txt");
            let work = format!("work, {way}, bin {bin}\n");
            repo.write("foo.txt", &work);
            let rows = names(&["foo.txt", "Foo.txt"]);
            let action = match way {
                "all" => WorkingTreeAction::DiscardAll,
                "rows" => WorkingTreeAction::DiscardFiles(rows.clone()),
                _ => WorkingTreeAction::HardReset {
                    commit: "HEAD".into(),
                },
            };
            let shown = working_tree_preview(repo.root(), &action).expect("read");
            if one_file {
                assert_eq!(shown.lost, ["foo.txt"], "{way}, bin {bin}");
            }
            let done = match way {
                "all" => ops::discard_all_asked(repo.root(), &shown).map(drop),
                "rows" => ops::discard_files_asked(repo.root(), &rows, &shown),
                _ => ops::hard_reset_asked(repo.root(), "HEAD", &shown).map(drop),
            };
            done.unwrap_or_else(|error| panic!("{way}, bin {bin}: {error}"));
            assert_eq!(repo.status(), "", "{way}, bin {bin}");
            assert_eq!(
                repo.read("Foo.txt").as_deref(),
                Some("committed\n"),
                "{way}"
            );
            assert_eq!(bin_holds(&work), bin, "{way}, bin {bin}");
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(true);
}

/// Where the disk tells them apart, two files whose names differ by case both go, and both to the bin.
#[test]
fn changes_discard__two_files_told_apart_by_case_stay_two() {
    let _bin = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = Repo::new();
    if repo.ignores_case() {
        return;
    }
    repo.write("a.txt", "committed\n");
    repo.write("A.txt", "committed\n");
    repo.commit("one");
    // Even in a repository copied from Windows.
    repo.git(&["config", "core.ignorecase", "true"]);
    repo.write("a.txt", "work on the small one\n");
    repo.write("A.txt", "work on the big one\n");
    let shown = working_tree_preview(repo.root(), &WorkingTreeAction::DiscardAll).expect("read");
    assert_eq!(shown.lost, ["A.txt", "a.txt"]);
    ops::discard_all_asked(repo.root(), &shown).expect("discarded");
    assert!(bin_holds("work on the small one\n") && bin_holds("work on the big one\n"));
}

/// A branch or a tag whose name differs only by case from one that is there is refused, on a disk that
/// takes them for one file; a rename that changes only the case is not.
#[test]
fn branch_create__a_name_of_another_case_is_refused_where_the_disk_ignores_it() {
    let repo = Repo::new();
    let one_file = repo.ignores_case();
    repo.write("a", "a\n");
    let first = repo.commit("one");
    repo.git(&["branch", "feat/\u{fc}ber"]);
    repo.git(&["branch", "old"]);
    repo.git(&["tag", "v1"]);
    repo.git(&["update-ref", "refs/remotes/origin/OLD", "HEAD"]);
    repo.git(&["pack-refs", "--all"]);
    repo.write("a", "b\n");
    repo.commit("two");
    let root = repo.root();
    let tree = repo.0.with_extension("linked");
    // The disk is asked, not the setting, which another machine may have written.
    repo.git(&[
        "config",
        "core.ignorecase",
        if one_file { "false" } else { "true" },
    ]);
    let refs = repo.git(&["for-each-ref"]);
    let refused = |what: &str, done: ctrlgit_core::AppResult<()>, twin: &str| {
        let Err(error) = done else {
            assert!(!one_file, "{what} was accepted");
            return;
        };
        assert!(one_file, "{what}: {error}");
        assert!(
            error.to_string().contains(&format!("'{twin}' exists")),
            "{what}: {error}"
        );
        assert_eq!(repo.git(&["for-each-ref"]), refs, "{what}");
    };
    let upper = "FEAT/\u{dc}BER";
    refused(
        "create",
        ops::create_branch(root, upper, "HEAD", false).map(drop),
        "feat/\u{fc}ber",
    );
    refused(
        "create and check out",
        ops::create_branch(root, "Old", "HEAD", true).map(drop),
        "old",
    );
    refused("rename", ops::rename_branch(root, "main", "oLd"), "old");
    refused(
        "tag",
        ops::create_tag(root, "V1", "HEAD", None, false),
        "v1",
    );
    refused(
        "remote branch",
        ops::checkout(root, "origin/OLD").map(drop),
        "old",
    );
    refused(
        "worktree",
        ops::worktree_add(root, tree.to_str().expect("UTF-8"), &first, Some("OlD")),
        "old",
    );
    let _ = std::fs::remove_dir_all(&tree);

    if one_file {
        // Packed, then a file of its own, checked out or not.
        for (from, to) in [("old", "Old"), ("Old", "oLD")] {
            let commit = repo.git(&["rev-parse", from]);
            ops::rename_branch(root, from, to).expect("only its case changes");
            let branches = repo.git(&["for-each-ref", "--format=%(refname:strip=2)", "refs/heads"]);
            assert!(branches.lines().any(|name| name == to), "{branches}");
            assert!(!branches.lines().any(|name| name == from), "{branches}");
            assert_eq!(repo.git(&["rev-parse", to]), commit);
        }
        // Never over a branch that has the new name, as one packed with git alone may be.
        repo.git(&["branch", "twin", "HEAD~1"]);
        repo.git(&["pack-refs", "--all"]);
        repo.git(&["branch", "Twin", "HEAD"]);
        repo.git(&["pack-refs", "--all"]);
        let twins = repo.git(&["for-each-ref", "refs/heads"]);
        assert!(
            twins.contains("heads/twin") && twins.contains("heads/Twin"),
            "{twins}"
        );
        ops::rename_branch(root, "twin", "Twin").expect_err("there already");
        assert_eq!(repo.git(&["for-each-ref", "refs/heads"]), twins);
        repo.git(&["branch", "new"]);
        repo.git(&["checkout", "-q", "new"]);
        ops::rename_branch(root, "new", "New").expect("only its case changes");
        assert_eq!(repo.git(&["symbolic-ref", "HEAD"]), "refs/heads/New");
        repo.git(&["checkout", "-q", "main"]);
        // A damaged reference, which the read in process stops at: git is asked.
        repo.write(".git/refs/tags/damaged", "nothing\n");
        let error = ops::create_tag(root, "V1", "HEAD", None, false).expect_err("next to v1");
        assert!(error.to_string().contains("'v1' exists"), "{error}");
        std::fs::remove_file(repo.0.join(".git/refs/tags/damaged")).expect("removed");
    }
    ops::create_branch(root, "older", "HEAD", false).expect("another name");
}

/// A name git keeps in no stash is named before the stash deletes it, and stops the ones that ask nothing.
#[test]
fn stash_save__a_file_git_keeps_in_no_stash_is_named_first() {
    let _bin = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    // At the top `git~1` is the short name of `.git` on Windows.
    let odd = if cfg!(windows) {
        ["new/GIT~1", "aux.h", "logs/com1.log"].as_slice()
    } else {
        ["git~1", "new/GIT~1"].as_slice()
    };
    for &name in odd {
        let repo = Repo::new();
        repo.write("a", "a\n");
        repo.write(".gitignore", "*.skip\nlogs2/\n");
        repo.commit("one");
        repo.git(&["checkout", "-q", "-b", "other"]);
        repo.write("a", "of the other branch\n");
        repo.commit("other");
        repo.git(&["checkout", "-q", "main"]);
        repo.write("a", "changed\n");
        repo.write("plain.txt", "saved by the stash\n");
        repo.write("logs2/git~1", "ignored: stays\n");
        repo.write(name, "only copy\n");
        let root = repo.root();

        let shown = ops::stash_preview(root, true, "Nothing was stashed").expect("read");
        assert_eq!(shown.lost, [name], "{shown:?}");
        assert!(!shown.to_trash.contains(&name.to_string()));
        let tracked_only = ops::stash_preview(root, false, "Nothing was stashed").expect("read");
        assert!(tracked_only.lost.is_empty(), "{tracked_only:?}");

        let error = ops::stash_push(root, Some(&names(&["a", name])), false, Some("m"))
            .expect_err("refused");
        assert!(
            error.to_string().starts_with("Nothing was stashed"),
            "{error}"
        );
        assert_eq!(repo.git(&["stash", "list"]), "");
        assert_eq!(repo.read(name).as_deref(), Some("only copy\n"));

        // The checkout's own stash asks nothing: refused, and the file stays.
        let error = ops::checkout_with_autostash(root, "other", || ops::checkout(root, "other"))
            .expect_err("refused");
        assert!(error.to_string().contains(name), "{error}");
        assert_eq!(repo.read(name).as_deref(), Some("only copy\n"));
        assert_eq!(repo.git(&["stash", "list"]), "");
    }
}

/// `odd.` is `odd` to Windows, and git would delete that one.
#[cfg(windows)]
#[test]
fn changes_discard__a_name_windows_reads_as_another_is_refused() {
    let _bin = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let repo = Repo::new();
        repo.write("odd", "tracked\n");
        repo.commit("one");
        repo.write("odd", "work\n");
        repo.write("odd.", "made by WSL\n");
        for action in [
            WorkingTreeAction::DiscardFiles(names(&["odd."])),
            WorkingTreeAction::DiscardAll,
        ] {
            let said = match working_tree_preview(repo.root(), &action) {
                Ok(shown) => shown.refusal.expect("refused"),
                Err(error) => error.to_string(),
            };
            assert!(said.contains("'odd.'") && said.contains("'odd'"), "{said}");
        }
        ops::discard_files(repo.root(), &names(&["odd."])).expect_err("refused");
        assert_eq!(repo.read("odd").as_deref(), Some("work\n"), "bin {bin}");
        assert_eq!(
            repo.read("odd.").as_deref(),
            Some("made by WSL\n"),
            "bin {bin}"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(true);
}
