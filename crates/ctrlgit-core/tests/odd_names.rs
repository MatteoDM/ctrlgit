//! Files whose names are not UTF-8 (`relazione-citt\xe0.txt`, from an old archive: only on Linux),
//! which CtrlGit reads with `\u{FFFD}` in place of their bytes, and files whose name really holds
//! `\u{FFFD}`, as an old `unzip` left them. The first are refused before anything goes: a Hard Reset
//! looked for them on disk by the name it had read, did not find them, and said that nothing went
//! (RESET-1 of the data loss hunt). The second are files as any other: the discard took them for
//! the first once the bin had moved them, and stopped halfway (FORMATS-2).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    self, WorkingTreeAction, hard_reset_asked, restore_file_reporting, restore_files_from,
    working_tree_preview,
};
#[cfg(target_os = "linux")]
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin's switch and its stand-in folder are one for the process: the tests take turns.
static BIN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

/// A repository of its own, with the bin as the test asks and empty, the tests' turn held.
struct Repo {
    root: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Repo {
    fn new(bin: bool) -> Self {
        let turn = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_odd_names_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the repository");
        let root = ctrlgit_core::git::discover::canonical_path(&dir).expect("canonical");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit Tests"]);
        git(&root, &["config", "user.email", "tests@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        git(&root, &["config", "maintenance.auto", "false"]);
        git(&root, &["config", "gc.auto", "0"]);
        Self { root, _turn: turn }
    }

    fn path(&self) -> &Path {
        &self.root
    }

    fn root(&self) -> &str {
        self.root.to_str().expect("UTF-8")
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.root, args)
    }

    fn write(&self, path: &str, content: &str) {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().expect("a parent")).expect("create folders");
        fs::write(file, content).expect("write a file");
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }

    fn exists(&self, path: &str) -> bool {
        fs::symlink_metadata(self.root.join(path)).is_ok()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
        self.head()
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }

    #[cfg(target_os = "linux")]
    /// Every file under the folder (its `.git` aside, but the `.git` of a repository in it), with
    /// its content, and `git status`: what a refusal must leave as it is.
    fn state(&self) -> (BTreeMap<String, Vec<u8>>, String, String) {
        let mut files = BTreeMap::new();
        let mut pending = vec![self.root.clone()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir).expect("read a folder").flatten() {
                let path = entry.path();
                if path == self.root.join(".git") {
                    continue;
                }
                let name = path
                    .strip_prefix(&self.root)
                    .expect("under the root")
                    .to_string_lossy()
                    .replace('\\', "/");
                if entry.file_type().expect("a type").is_dir() {
                    files.insert(format!("{name}/"), Vec::new());
                    pending.push(path);
                } else {
                    files.insert(name, fs::read(&path).unwrap_or_default());
                }
            }
        }
        let status = self.git(&["status", "--porcelain=v1", "--untracked-files=all"]);
        (files, status, self.head())
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        ctrlgit_core::trash::set_discard_to_trash(false);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    // No automatic maintenance after a fixture's commit: `git maintenance run --auto --detach`
    // outlives the commit, and its `.git/objects/maintenance.lock` in a nested repository came
    // after a test's first look at the files and failed the comparison (macOS runners, phase 1d
    // of the 0.34 plan); the trace of every git process showed only the fixture's commit and
    // its maintenance in the nested repository, never a command of CtrlGit.
    let output = common::git()
        .args(["-c", "maintenance.auto=false"])
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        root.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// What the bin holds: the content of each file, sorted.
fn binned() -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                pending.push(entry.path());
            } else {
                found.push(fs::read_to_string(entry.path()).unwrap_or_default());
            }
        }
    }
    found.sort();
    found
}

#[cfg(target_os = "linux")]
mod latin1 {
    use super::*;
    use ctrlgit_core::ops::hard_reset;
    use std::os::unix::ffi::OsStrExt;

    /// `citt\xe0.txt`: git lists it as `citt\u{FFFD}.txt` once read as UTF-8.
    fn latin1(root: &Path, name: &[u8]) -> PathBuf {
        root.join(std::ffi::OsStr::from_bytes(name))
    }

    const NAME: &[u8] = b"citt\xe0.txt";

    /// Refused by the question and by the reset, with the bin on and off, nothing touched.
    fn is_refused(build: impl Fn(&Repo) -> String) {
        for bin in [true, false] {
            for in_process in [true, false] {
                let repo = Repo::new(bin);
                ctrlgit_core::git::inproc::set_enabled(in_process);
                let commit = build(&repo);
                let before = repo.state();
                let shown = working_tree_preview(
                    repo.root(),
                    &WorkingTreeAction::HardReset {
                        commit: commit.clone(),
                    },
                )
                .expect("the question reads");
                let why = shown.refusal.clone().unwrap_or_else(|| {
                    panic!("bin {bin}: the question says {shown:?}");
                });
                assert!(
                    why.starts_with("Nothing was reset: ") && why.contains("citt\u{FFFD}"),
                    "{why}"
                );
                let said = hard_reset(repo.root(), &commit)
                    .expect_err("refused")
                    .to_string();
                assert_eq!(said, why);
                assert_eq!(repo.state(), before, "bin {bin}");
                assert!(binned().is_empty());
                ctrlgit_core::git::inproc::set_enabled(true);
            }
        }
    }

    #[test]
    fn reset_hard__a_changed_file_with_a_name_not_utf8_is_refused() {
        is_refused(|repo| {
            fs::write(latin1(repo.path(), NAME), "committed\n").unwrap();
            let commit = repo.commit("base");
            fs::write(latin1(repo.path(), NAME), "my work\n").unwrap();
            commit
        });
    }

    /// Staged as new: git deletes it.
    #[test]
    fn reset_hard__a_new_staged_file_with_a_name_not_utf8_is_refused() {
        is_refused(|repo| {
            repo.write("a.txt", "a\n");
            let commit = repo.commit("base");
            fs::write(latin1(repo.path(), NAME), "my work\n").unwrap();
            repo.git(&["add", "-A"]);
            commit
        });
    }

    #[test]
    fn reset_hard__an_untracked_file_with_a_name_not_utf8_the_commit_has_is_refused() {
        is_refused(|repo| {
            fs::write(latin1(repo.path(), NAME), "committed\n").unwrap();
            let commit = repo.commit("with it");
            fs::remove_file(latin1(repo.path(), NAME)).unwrap();
            repo.commit("without it");
            fs::write(latin1(repo.path(), NAME), "my work\n").unwrap();
            commit
        });
    }

    /// A folder of that name where the commit has a file, and a file where it has a folder.
    #[test]
    fn reset_hard__what_stands_in_the_way_with_a_name_not_utf8_is_refused() {
        is_refused(|repo| {
            fs::write(latin1(repo.path(), NAME), "committed\n").unwrap();
            let commit = repo.commit("a file");
            fs::remove_file(latin1(repo.path(), NAME)).unwrap();
            repo.commit("without it");
            fs::create_dir(latin1(repo.path(), NAME)).unwrap();
            fs::write(latin1(repo.path(), NAME).join("mine.txt"), "my work\n").unwrap();
            commit
        });
        is_refused(|repo| {
            fs::create_dir(latin1(repo.path(), NAME)).unwrap();
            fs::write(latin1(repo.path(), NAME).join("a.txt"), "committed\n").unwrap();
            let commit = repo.commit("a folder");
            fs::remove_dir_all(latin1(repo.path(), NAME)).unwrap();
            repo.commit("without it");
            fs::write(latin1(repo.path(), NAME), "my work\n").unwrap();
            commit
        });
    }

    /// Marked Assume Unchanged, where git writes over a change without a word.
    #[test]
    fn reset_hard__an_assumed_file_with_a_name_not_utf8_is_refused() {
        is_refused(|repo| {
            fs::write(latin1(repo.path(), NAME), "committed\n").unwrap();
            let commit = repo.commit("base");
            let marked = common::git()
                .args(["update-index", "--assume-unchanged"])
                .arg(std::ffi::OsStr::from_bytes(NAME))
                .current_dir(repo.path())
                .status()
                .expect("run git");
            assert!(marked.success());
            fs::write(latin1(repo.path(), NAME), "my work\n").unwrap();
            commit
        });
    }

    /// No refusal where nothing of such a file goes: as committed, changed only between the
    /// commits, deleted from the disk, or untracked and in no commit.
    #[test]
    fn reset_hard__beside_a_file_with_a_name_not_utf8_nothing_goes_of_still_works() {
        for bin in [true, false] {
            let repo = Repo::new(bin);
            let odd = latin1(repo.path(), NAME);
            fs::write(&odd, "one\n").unwrap();
            repo.write("a.txt", "one\n");
            let first = repo.commit("first");
            fs::write(&odd, "two\n").unwrap();
            let second = repo.commit("second");
            let untracked = latin1(repo.path(), b"altra-citt\xe0.txt");
            fs::write(&untracked, "mine\n").unwrap();
            repo.write("a.txt", "my work\n");
            hard_reset(repo.root(), &first).expect("as committed");
            assert_eq!(fs::read_to_string(&odd).unwrap(), "one\n");
            assert_eq!(repo.read("a.txt").as_deref(), Some("one\n"));
            fs::remove_file(&odd).unwrap();
            hard_reset(repo.root(), &second).expect("deleted from the disk");
            assert_eq!(fs::read_to_string(&odd).unwrap(), "two\n");
            assert_eq!(fs::read_to_string(&untracked).unwrap(), "mine\n");
        }
    }

    /// `citt\u{FFFD}.txt`, as a broken `unzip` left it, committed and then deleted, and `citt\xe0.txt`
    /// from the archive opened again: both read the same. Which one git means can't be told, so no
    /// work of either goes: with the first in the index, the second passed for it.
    #[test]
    fn changes_discard_all__two_names_that_read_the_same_are_refused() {
        const TWIN: &str = "citt\u{FFFD}.txt";
        for bin in [true, false] {
            for state in ["changed", "untracked", "staged as new", "beside it"] {
                let repo = Repo::new(bin);
                let odd = latin1(repo.path(), NAME);
                repo.write(TWIN, "one\n");
                repo.write("other.txt", "one\n");
                if state == "changed" || state == "beside it" {
                    fs::write(&odd, "one\n").unwrap();
                }
                let commit = repo.commit("base");
                if state != "beside it" {
                    fs::remove_file(repo.path().join(TWIN)).unwrap();
                }
                fs::write(&odd, "my work\n").unwrap();
                if state == "staged as new" {
                    repo.git(&["add", "-A"]);
                }
                let case = format!("bin {bin}, {state}");
                let before = repo.state();
                let mut refused = vec![(
                    "a discard of the row",
                    ops::discard_files(repo.root(), &[TWIN.to_string()]),
                )];
                // With the bin off git itself takes every change back, as asked.
                if bin || state != "beside it" {
                    refused.push(("Discard all", ops::discard_all(repo.root()).map(drop)));
                }
                for (what, done) in refused {
                    let said = done.expect_err(&format!("{case}: {what}")).to_string();
                    assert!(said.contains("not valid UTF-8"), "{case}: {what}: {said}");
                }
                // An untracked one, in no commit, stays through a reset.
                match hard_reset(repo.root(), &commit) {
                    Ok(_) => assert_eq!(state, "untracked", "{case}"),
                    Err(error) => assert!(error.to_string().contains(TWIN), "{case}: {error}"),
                }
                assert_eq!(fs::read_to_string(&odd).unwrap(), "my work\n", "{case}");
                if state != "untracked" {
                    assert_eq!(repo.state(), before, "{case}");
                }
                assert!(binned().is_empty(), "{case}");
            }
        }
    }

    /// The folder of such a file can be entered, not listed: what is there can't be told.
    #[test]
    fn reset_hard__a_folder_that_cannot_be_listed_with_a_name_not_utf8_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let repo = Repo::new(false);
        let folder = repo.path().join("d");
        fs::create_dir(&folder).unwrap();
        fs::write(latin1(&folder, NAME), "one\n").unwrap();
        let commit = repo.commit("base");
        fs::write(latin1(&folder, NAME), "my work\n").unwrap();
        let mode = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o311);
        let listed = fs::read_dir(&folder).is_ok();
        let done = hard_reset(repo.root(), &commit);
        mode(0o755);
        if listed {
            eprintln!("run as root: every folder can be listed");
            return;
        }
        assert!(done.unwrap_err().to_string().contains("not valid UTF-8"));
        assert_eq!(
            fs::read_to_string(latin1(&folder, NAME)).unwrap(),
            "my work\n"
        );
    }
}

const REAL: &str = "lit\u{FFFD}eral.txt";

/// A repository with [`REAL`] and `other.txt` committed twice, both changed since.
fn with_a_real_one(bin: bool) -> (Repo, [String; 2]) {
    let repo = Repo::new(bin);
    repo.write(REAL, "one\n");
    repo.write("other.txt", "one\n");
    let first = repo.commit("first");
    repo.write(REAL, "two\n");
    let second = repo.commit("second");
    repo.write(REAL, "my work\n");
    repo.write("other.txt", "my work\n");
    (repo, [first, second])
}

fn paths() -> Vec<String> {
    vec![REAL.to_string(), "other.txt".to_string()]
}

#[test]
fn changes_discard__a_name_holding_the_replacement_character_is_discarded_as_any_other() {
    for bin in [true, false] {
        for deleted in [false, true] {
            for in_process in [true, false] {
                let (repo, _) = with_a_real_one(bin);
                ctrlgit_core::git::inproc::set_enabled(in_process);
                let case = format!("bin {bin} deleted {deleted} in process {in_process}");
                if deleted {
                    fs::remove_file(repo.path().join(REAL)).unwrap();
                }
                let shown = working_tree_preview(
                    repo.root(),
                    &WorkingTreeAction::DiscardUnstagedFiles(paths()),
                )
                .expect("the question");
                assert_eq!(shown.refusal, None, "{case}");
                ops::discard_unstaged_files_asked(repo.root(), &paths(), &shown)
                    .unwrap_or_else(|error| panic!("{case}: {error}"));
                assert_eq!(repo.read(REAL).as_deref(), Some("two\n"), "{case}");
                assert_eq!(repo.read("other.txt").as_deref(), Some("one\n"), "{case}");
                let expected = match (bin, deleted) {
                    (true, false) => 2,
                    (true, true) => 1,
                    (false, _) => 0,
                };
                assert_eq!(binned().len(), expected, "{case}");

                // Untracked, and back to the last commit.
                repo.write(REAL, "my work\n");
                repo.git(&["rm", "-q", "--cached", "--", REAL]);
                ops::discard_files(repo.root(), &paths())
                    .unwrap_or_else(|error| panic!("{case}, untracked: {error}"));
                assert_eq!(repo.read(REAL).as_deref(), Some("two\n"), "{case}");
                repo.write("new-\u{FFFD}.txt", "new\n");
                ops::discard_unstaged_files(repo.root(), &["new-\u{FFFD}.txt".to_string()])
                    .unwrap_or_else(|error| panic!("{case}, new: {error}"));
                assert!(!repo.exists("new-\u{FFFD}.txt"), "{case}");
                ctrlgit_core::git::inproc::set_enabled(true);
            }
        }
    }
}

#[test]
fn changes_restore_file__a_name_holding_the_replacement_character_comes_back_once_deleted() {
    for bin in [true, false] {
        // Changed; deleted from the disk; deleted and committed so: only the old commit has it.
        for state in ["changed", "deleted", "gone from the branch"] {
            let (repo, [first, _]) = with_a_real_one(bin);
            let case = format!("bin {bin}, {state}");
            if state != "changed" {
                fs::remove_file(repo.path().join(REAL)).unwrap();
            }
            if state == "gone from the branch" {
                repo.commit("gone");
            }
            restore_file_reporting(repo.root(), &first, REAL, false)
                .unwrap_or_else(|error| panic!("{case}: {error}"));
            assert_eq!(repo.read(REAL).as_deref(), Some("one\n"), "{case}");

            if state != "changed" {
                repo.git(&["rm", "-qf", "--", REAL]);
            }
            let done = restore_files_from(repo.root(), &first, &paths(), true)
                .unwrap_or_else(|error| panic!("{case}, several: {error}"));
            assert_eq!(done.written, paths(), "{case}");
            assert_eq!(repo.read(REAL).as_deref(), Some("one\n"), "{case}");
        }
    }
}

#[test]
fn reset_hard__a_name_holding_the_replacement_character_is_reset_as_any_other() {
    for bin in [true, false] {
        let (repo, [first, _]) = with_a_real_one(bin);
        let action = WorkingTreeAction::HardReset {
            commit: first.clone(),
        };
        let shown = working_tree_preview(repo.root(), &action).expect("the question");
        assert_eq!(shown.lost, paths());
        hard_reset_asked(repo.root(), &first, &shown).expect("reset");
        assert_eq!(repo.read(REAL).as_deref(), Some("one\n"));
        assert_eq!(binned().len(), if bin { 2 } else { 0 });
    }
}

/// One look at the index and one at the last commit for all the names, however many.
#[test]
fn changes_unstage__many_names_holding_the_replacement_character_cost_a_command_not_one_each() {
    let repo = Repo::new(false);
    let names: Vec<String> = (0..200).map(|n| format!("f{n}-\u{FFFD}.txt")).collect();
    for name in &names {
        repo.write(name, "one\n");
    }
    repo.commit("base");
    repo.git(&["rm", "-q", "-r", "."]);
    let ran = || {
        let root = repo.root();
        let log = ctrlgit_core::get_git_command_log();
        log.iter().filter(|entry| entry.repo_path == root).count()
    };
    let before = ran();
    ops::unstage_files(repo.root(), &names).expect("unstage the deletions");
    assert!(ran() - before <= 4, "{} commands", ran() - before);
    assert_eq!(repo.git(&["ls-files"]).lines().count(), 200);
}

/// A folder and a file in it given together, and a name that begins with `:`, only in the last commit.
#[cfg(unix)]
#[test]
fn changes_unstage__a_folder_and_its_file_holding_the_replacement_character_are_known() {
    let repo = Repo::new(false);
    let paths = ["d\u{FFFD}", "d\u{FFFD}/x.txt", ":a\u{FFFD}.txt"].map(str::to_string);
    repo.write(&paths[1], "one\n");
    repo.write(&paths[2], "one\n");
    repo.commit("base");
    repo.git(&["rm", "-q", "-r", "."]);
    ops::unstage_files(repo.root(), &paths).expect("unstage the deletions");
    assert_eq!(repo.git(&["ls-files"]).lines().count(), 2);
}
