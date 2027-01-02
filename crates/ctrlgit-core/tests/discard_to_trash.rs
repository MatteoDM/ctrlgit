//! Discards that move what they throw away to the bin first (`ctrlgit.discard.moveToTrash`).
//! Tests never reach the system's bin: `ctrlgit_core::trash` gives them a folder of their own,
//! [`ctrlgit_core::trash::stand_in_folder`], which is read here.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{discard_all, discard_files, discard_unstaged_files};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// While a test of this binary has a repository, the bin's stand-in folder (one per process,
/// [`ctrlgit_core::trash::stand_in_folder`]) may be in use; the last one to end removes it, so
/// the suite leaves nothing in the temporary directory (review 2026-11-18, B21). The lock is
/// held across the count and the removal: a test starting meanwhile waits, then bins anew.
static USING_THE_BIN: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

struct BinInUse;

impl BinInUse {
    fn new() -> Self {
        *USING_THE_BIN
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) += 1;
        Self
    }
}

impl Drop for BinInUse {
    fn drop(&mut self) {
        let mut using = USING_THE_BIN
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *using -= 1;
        if *using == 0 {
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        }
    }
}

struct TestRepo(PathBuf, BinInUse);

impl TestRepo {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let bin = BinInUse::new();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_discard_trash_{}_{}",
            std::process::id(),
            nonce
        ));
        fs::create_dir_all(&root).expect("create temporary repository");
        let root = ctrlgit_core::git::discover::canonical_path(&root).expect("canonical path");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit Tests"]);
        git(&root, &["config", "user.email", "tests@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        Self(root, bin)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 path")
    }

    fn write(&self, path: &str, content: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().expect("parent")).expect("create folders");
        fs::write(file, content).expect("write file");
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// What the tests' bin holds of the files named `name` (`<n>-<name>` in a numbered folder), by
/// content. A unique name per test keeps the tests, which share the bin, apart.
fn in_the_bin(name: &str) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(operations) = fs::read_dir(ctrlgit_core::trash::stand_in_folder()) else {
        return found;
    };
    for operation in operations.flatten() {
        for item in fs::read_dir(operation.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = item.file_name().to_string_lossy().into_owned();
            if file.split_once('-').is_some_and(|(_, rest)| rest == name) {
                found.push(fs::read_to_string(item.path()).unwrap_or_default());
            }
        }
    }
    found
}

/// The items of the tests' bin named `name`, files or folders.
fn bin_items(name: &str) -> Vec<PathBuf> {
    fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|op| fs::read_dir(op.path()).into_iter().flatten().flatten())
        .filter(|item| {
            item.file_name()
                .to_string_lossy()
                .split_once('-')
                .is_some_and(|(_, rest)| rest == name)
        })
        .map(|item| item.path())
        .collect()
}

/// The highest id logged so far, not the last entry's: an id is taken before its entry goes
/// into the log, so under load another test's command can land after one of this test with a
/// lower id.
fn last_command_id() -> u64 {
    ctrlgit_core::get_git_command_log()
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(0)
}

fn commands_since(repo: &Path, after: u64) -> Vec<String> {
    ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > after && Path::new(&entry.repo_path) == repo)
        .map(|entry| entry.command)
        .collect()
}

#[test]
fn discarded_files_go_to_the_bin_and_git_restores_the_tracked_ones() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("tracked-a1.txt", "committed\n");
    repo.write("dir/tracked-a2.txt", "committed\n");
    repo.write(".gitignore", "*.log\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);

    repo.write("tracked-a1.txt", "edited a1\n");
    repo.write("dir/tracked-a2.txt", "edited a2\n");
    repo.write("dir/new-a3.txt", "new a3\n");
    repo.write("dir/kept-a4.log", "ignored a4\n");
    repo.write("staged-a5.txt", "staged a5\n");
    git(repo.path(), &["add", "--", "staged-a5.txt"]);

    let before = last_command_id();
    discard_files(
        repo.root(),
        &[
            "tracked-a1.txt".to_string(),
            "dir/".to_string(),
            "dir/new-a3.txt".to_string(),
            "staged-a5.txt".to_string(),
        ],
    )
    .expect("discard");
    let commands = commands_since(repo.path(), before);
    assert!(commands.len() <= 7, "{commands:?}");

    assert_eq!(repo.read("tracked-a1.txt").as_deref(), Some("committed\n"));
    assert_eq!(
        repo.read("dir/tracked-a2.txt").as_deref(),
        Some("committed\n")
    );
    assert_eq!(repo.read("dir/new-a3.txt"), None);
    assert_eq!(repo.read("staged-a5.txt"), None);
    assert_eq!(
        repo.read("dir/kept-a4.log").as_deref(),
        Some("ignored a4\n"),
        "an ignored file stays where it is, as with git clean -fd"
    );
    assert_eq!(in_the_bin("tracked-a1.txt"), ["edited a1\n"]);
    assert_eq!(in_the_bin("tracked-a2.txt"), ["edited a2\n"]);
    assert_eq!(in_the_bin("new-a3.txt"), ["new a3\n"]);
    assert_eq!(in_the_bin("staged-a5.txt"), ["staged a5\n"]);
    assert!(in_the_bin("kept-a4.log").is_empty());
}

#[test]
fn a_discard_of_unstaged_changes_bins_only_the_unstaged_version() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("both-b1.txt", "committed\n");
    repo.write("same-b2.txt", "committed\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo.write("both-b1.txt", "staged\n");
    git(repo.path(), &["add", "--", "both-b1.txt"]);
    repo.write("both-b1.txt", "staged then edited\n");

    discard_unstaged_files(
        repo.root(),
        &["both-b1.txt".to_string(), "same-b2.txt".to_string()],
    )
    .expect("discard");

    assert_eq!(repo.read("both-b1.txt").as_deref(), Some("staged\n"));
    assert_eq!(in_the_bin("both-b1.txt"), ["staged then edited\n"]);
    assert!(
        in_the_bin("same-b2.txt").is_empty(),
        "an unchanged file is not binned"
    );
}

#[test]
fn discard_all_bins_every_change_and_a_deleted_file_is_just_restored() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("edited-c1.txt", "committed\n");
    repo.write("deleted-c2.txt", "committed\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo.write("edited-c1.txt", "edited c1\n");
    fs::remove_file(repo.path().join("deleted-c2.txt")).expect("delete");
    repo.write("untracked/new-c3.txt", "new c3\n");

    discard_all(repo.root()).expect("discard all");

    assert_eq!(repo.read("edited-c1.txt").as_deref(), Some("committed\n"));
    assert_eq!(repo.read("deleted-c2.txt").as_deref(), Some("committed\n"));
    assert!(
        !repo.path().join("untracked").exists(),
        "git clean took the empty folder"
    );
    assert_eq!(in_the_bin("edited-c1.txt"), ["edited c1\n"]);
    // The untracked folder goes whole, with its file.
    assert!(
        bin_items("untracked")
            .iter()
            .any(|folder| fs::read_to_string(folder.join("new-c3.txt"))
                .is_ok_and(|text| text == "new c3\n")),
        "{:?}",
        bin_items("untracked")
    );
    assert!(in_the_bin("deleted-c2.txt").is_empty());
}

#[test]
fn before_the_first_commit_the_files_leaving_the_index_go_to_the_bin() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("first-d1.txt", "first d1\n");
    git(repo.path(), &["add", "--", "first-d1.txt"]);

    discard_files(repo.root(), &["first-d1.txt".to_string()]).expect("discard");

    assert_eq!(repo.read("first-d1.txt"), None);
    assert_eq!(in_the_bin("first-d1.txt"), ["first d1\n"]);
}

/// The system's bin itself, run by hand (`--ignored`): a file of the temp folder goes there and
/// is purged from it right after, so the user's bin keeps nothing of it.
#[cfg(windows)]
#[test]
#[ignore = "uses the Recycle Bin of the user running it"]
fn the_system_bin_takes_a_file() {
    let name = format!("ctrlgit-bin-check-{}.txt", std::process::id());
    let file = std::env::temp_dir().join(&name);
    fs::write(&file, "bin check\n").expect("write");
    ctrlgit_core::trash::use_system_trash();
    ctrlgit_core::trash::move_to_trash(std::slice::from_ref(&file)).expect("to the bin");
    assert!(!file.exists());
    let items: Vec<_> = trash::os_limited::list()
        .expect("list the bin")
        .into_iter()
        .filter(|item| item.name.to_string_lossy() == name)
        .collect();
    assert_eq!(items.len(), 1, "the file is in the bin");
    trash::os_limited::purge_all(items).expect("purge it");
}

/// *Discard all* of the unstaged changes during a merge stopped at a conflict: the file in
/// conflict, resolved by hand so far, stays where it is (git's `restore --ignore-unmerged`
/// leaves it, so the bin must too); the other changes go to the bin and back to the index.
#[test]
fn a_discard_during_a_conflict_leaves_the_conflicted_file_in_place() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("conflict-c1.txt", "base\n");
    repo.write("other-c2.txt", "committed\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    git(repo.path(), &["checkout", "-q", "-b", "side"]);
    repo.write("conflict-c1.txt", "side\n");
    git(repo.path(), &["commit", "-qam", "side"]);
    git(repo.path(), &["checkout", "-q", "main"]);
    repo.write("conflict-c1.txt", "main\n");
    git(repo.path(), &["commit", "-qam", "main"]);
    let merge = common::git()
        .args(["merge", "side"])
        .current_dir(repo.path())
        .output()
        .expect("run git merge");
    assert!(!merge.status.success(), "the merge stops at the conflict");
    repo.write("conflict-c1.txt", "resolved by hand\n");
    repo.write("other-c2.txt", "edited c2\n");

    let unstaged = vec![
        ctrlgit_core::types::FileChange {
            status: "M".to_string(),
            path: "other-c2.txt".to_string(),
            old_path: None,
        },
        ctrlgit_core::types::FileChange {
            status: "U".to_string(),
            path: "conflict-c1.txt".to_string(),
            old_path: None,
        },
    ];
    ctrlgit_core::ops::discard_unstaged_changes(repo.root(), &unstaged).expect("discard");

    assert_eq!(
        repo.read("conflict-c1.txt").as_deref(),
        Some("resolved by hand\n"),
        "the conflicted file left the working tree"
    );
    assert!(in_the_bin("conflict-c1.txt").is_empty());
    assert_eq!(repo.read("other-c2.txt").as_deref(), Some("committed\n"));
    assert_eq!(in_the_bin("other-c2.txt"), ["edited c2\n"]);
}

/// An untracked folder goes to the bin as one item, not one per file (a build folder of tens of
/// thousands); a repository nested in an untracked folder stays, as with `git clean -fd`.
#[test]
fn an_untracked_folder_goes_to_the_bin_whole_and_a_nested_repository_stays() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("kept-d0.txt", "committed\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    for file in ["a", "b", "c"] {
        repo.write(&format!("build-d1/{file}.o"), "object\n");
    }
    repo.write("vendor-d2/loose.txt", "loose\n");
    git(&repo.path().join("vendor-d2"), &["init", "-q", "inner"]);

    // The nested repository stays, and the discard says so.
    match discard_all(repo.root()) {
        Err(ctrlgit_core::AppError::PartlyDone(message)) => {
            assert!(message.contains("'vendor-d2/inner/' stayed"), "{message}")
        }
        other => panic!("the repository kept is not named: {other:?}"),
    }

    assert!(!repo.path().join("build-d1").exists());
    let operations: Vec<PathBuf> = fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .expect("the bin")
        .flatten()
        .flat_map(|op| fs::read_dir(op.path()).into_iter().flatten().flatten())
        .map(|item| item.path())
        .collect();
    let folder: Vec<&PathBuf> = operations
        .iter()
        .filter(|item| {
            item.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.split_once('-')
                    .is_some_and(|(_, rest)| rest == "build-d1")
            })
        })
        .collect();
    assert_eq!(folder.len(), 1, "the folder is one item: {operations:?}");
    assert!(folder[0].join("a.o").is_file());
    assert!(in_the_bin("a.o").is_empty(), "not file by file");
    assert_eq!(in_the_bin("loose.txt"), ["loose\n"]);
    assert!(
        repo.path().join("vendor-d2/inner/.git").exists(),
        "the nested repository stays"
    );
}

/// Review 2026-11-18, A3: a new folder goes to the bin whole only when it holds no ignored file:
/// `git clean -fd` keeps a `.env` and a `node_modules/` inside it, and so do both *Discard all*.
#[test]
fn the_ignored_files_of_a_new_folder_stay_as_git_clean_leaves_them() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write(".gitignore", ".env\nnode_modules/\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    let fill = |name: &str| {
        repo.write(&format!("{name}/index-d3.js"), "new\n");
        repo.write(&format!("{name}/.env"), "TOKEN=local\n");
        repo.write(&format!("{name}/node_modules/dep/i.js"), "dep\n");
    };

    fill("newpkg-d3");
    let unstaged = vec![ctrlgit_core::types::FileChange {
        status: "?".into(),
        path: "newpkg-d3/".into(),
        old_path: None,
    }];
    ctrlgit_core::ops::discard_unstaged_changes(repo.root(), &unstaged).expect("discard");
    assert_eq!(repo.read("newpkg-d3/index-d3.js"), None);
    assert!(
        repo.read("newpkg-d3/.env").is_some(),
        "the ignored file stays"
    );
    assert!(repo.read("newpkg-d3/node_modules/dep/i.js").is_some());
    assert_eq!(in_the_bin("index-d3.js"), ["new\n"]);

    fill("other-d3");
    discard_all(repo.root()).expect("discard all");
    assert!(
        repo.read("other-d3/.env").is_some(),
        "the ignored file stays"
    );
    assert!(repo.read("other-d3/node_modules/dep/i.js").is_some());
}

/// *Discard Submodule Changes*: the files changed inside the submodule go to the bin, and its
/// untracked files only when they are deleted too.
#[test]
fn a_submodule_discard_bins_its_changed_files_and_the_untracked_ones_it_deletes() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let library = TestRepo::new();
    library.write("lib-s1.txt", "committed\n");
    git(library.path(), &["add", "-A"]);
    git(library.path(), &["commit", "-qm", "lib"]);
    let parent = TestRepo::new();
    parent.write("root.txt", "root\n");
    git(parent.path(), &["add", "-A"]);
    git(parent.path(), &["commit", "-qm", "root"]);
    git(
        parent.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.root(),
            "deps/lib",
        ],
    );
    git(parent.path(), &["commit", "-qm", "add lib"]);
    // As in the parent: CtrlGit's discard would read Git for Windows' `core.autocrlf=true`.
    git(
        &parent.path().join("deps/lib"),
        &["config", "core.autocrlf", "false"],
    );
    parent.write("deps/lib/lib-s1.txt", "edited s1\n");
    parent.write("deps/lib/untracked-s2.txt", "untracked s2\n");

    ctrlgit_core::ops::discard_submodule_changes(
        parent.root(),
        "deps/lib",
        &ctrlgit_core::ops::submodule_discard_preview(parent.root(), "deps/lib").unwrap(),
        false,
    )
    .expect("discard");
    assert_eq!(
        parent.read("deps/lib/lib-s1.txt").as_deref(),
        Some("committed\n")
    );
    assert_eq!(in_the_bin("lib-s1.txt"), ["edited s1\n"]);
    assert!(
        in_the_bin("untracked-s2.txt").is_empty(),
        "kept, so not binned"
    );

    ctrlgit_core::ops::discard_submodule_changes(
        parent.root(),
        "deps/lib",
        &ctrlgit_core::ops::submodule_discard_preview(parent.root(), "deps/lib").unwrap(),
        true,
    )
    .expect("discard untracked");
    assert_eq!(parent.read("deps/lib/untracked-s2.txt"), None);
    assert_eq!(in_the_bin("untracked-s2.txt"), ["untracked s2\n"]);
}

/// *Undo Stash Apply* throws away the stash's changes and what was resolved of its conflicts:
/// with the bin on they go there first, as a discard's (review 2026-11-25, B3).
#[test]
fn undo_stash_apply_bins_what_it_takes_back() {
    use ctrlgit_core::ops::{stash_apply, undo_stash_apply};
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("clean-e1.txt", "committed\n");
    repo.write("clash-e2.txt", "committed\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo.write("clean-e1.txt", "from the stash e1\n");
    repo.write("clash-e2.txt", "from the stash e2\n");
    repo.write("added-e3.txt", "added e3\n");
    git(repo.path(), &["add", "--", "added-e3.txt"]);
    git(repo.path(), &["stash", "push", "-q", "-m", "wip"]);
    repo.write("clash-e2.txt", "committed since\n");
    git(repo.path(), &["commit", "-qam", "since"]);
    assert!(stash_apply(repo.root(), "stash@{0}").is_err(), "conflict");
    repo.write("clash-e2.txt", "my resolution e2\n");

    let undone = undo_stash_apply(repo.root()).expect("undone");
    assert!(undone.kept.is_empty(), "{:?}", undone.kept);
    assert_eq!(repo.read("clean-e1.txt").as_deref(), Some("committed\n"));
    assert_eq!(
        repo.read("clash-e2.txt").as_deref(),
        Some("committed since\n")
    );
    assert_eq!(repo.read("added-e3.txt"), None);
    assert_eq!(in_the_bin("clean-e1.txt"), ["from the stash e1\n"]);
    assert_eq!(in_the_bin("clash-e2.txt"), ["my resolution e2\n"]);
    assert_eq!(in_the_bin("added-e3.txt"), ["added e3\n"]);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

/// Code review 2026-11-25, phase 4, left open: a bin that refuses the files of an *Undo Stash
/// Apply* said "Restore stopped…", the words of another action. It says that nothing was
/// undone, that every file is as it was, and why; and when the bin took some files before it
/// refused, which ones are in it. (A folder that can't be written to makes the tests' bin
/// refuse what is in it; not where the user can write anyway, as root.)
#[cfg(unix)]
#[test]
fn undo_stash_apply_refused_by_the_bin_says_nothing_was_undone() {
    use ctrlgit_core::ops::{stash_apply, undo_stash_apply};
    use std::os::unix::fs::PermissionsExt;
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("clash-r1.txt", "committed\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo.write("clash-r1.txt", "from the stash r1\n");
    repo.write("sub/added-r2.txt", "added r2\n");
    git(repo.path(), &["add", "--", "sub/added-r2.txt"]);
    git(repo.path(), &["stash", "push", "-q", "-m", "wip"]);
    repo.write("clash-r1.txt", "committed since\n");
    git(repo.path(), &["commit", "-qam", "since"]);
    assert!(stash_apply(repo.root(), "stash@{0}").is_err(), "conflict");
    let before = git(repo.path(), &["status", "--porcelain"]);
    let locked = |folder: &Path, locked: bool| {
        let mode = if locked { 0o555 } else { 0o755 };
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).expect("chmod");
    };
    locked(repo.path(), true);
    if fs::write(repo.path().join("probe"), "").is_ok() {
        // Root: the folder does not stop a rename.
        locked(repo.path(), false);
        return;
    }
    let error = undo_stash_apply(repo.root())
        .expect_err("the bin refused")
        .to_string();
    locked(repo.path(), false);
    let bin = ctrlgit_core::trash::bin_name();
    assert!(
        error.contains(&format!("Nothing was undone: the {bin} refused the files")),
        "{error}"
    );
    assert!(error.contains("every file is as it was"), "{error}");
    assert!(!error.contains("Restore"), "{error}");
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), before);
    assert_eq!(repo.read("sub/added-r2.txt").as_deref(), Some("added r2\n"));

    // The bin takes `clash-r1.txt`, then refuses what is in `sub/`: said, by name.
    locked(&repo.path().join("sub"), true);
    let error = undo_stash_apply(repo.root())
        .expect_err("the bin refused")
        .to_string();
    locked(&repo.path().join("sub"), false);
    assert!(
        error.contains(&format!(
            "Nothing was undone by git: the {bin} took 'clash-r1.txt', then refused the other files"
        )),
        "{error}"
    );
    assert_eq!(in_the_bin("clash-r1.txt").len(), 1);
    assert_eq!(repo.read("sub/added-r2.txt").as_deref(), Some("added r2\n"));
}

/// [`undo_stash_apply_refused_by_the_bin_says_nothing_was_undone`] on Windows, where the bin
/// refuses a file another program holds open without sharing its deletion (Excel, an editor,
/// an antivirus scanning it). The bin took the files before it and stopped there; now the file
/// held open is found before the bin takes anything (QA8, the 0.34 plan, phase 1c).
#[cfg(windows)]
#[test]
fn stash_undo_apply__a_file_held_open_refuses_before_the_bin_takes_anything() {
    use ctrlgit_core::ops::{stash_apply, undo_stash_apply};
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = TestRepo::new();
    repo.write("clash-r1.txt", "committed\n");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo.write("clash-r1.txt", "from the stash r1\n");
    repo.write("sub/added-r2.txt", "added r2\n");
    git(repo.path(), &["add", "--", "sub/added-r2.txt"]);
    git(repo.path(), &["stash", "push", "-q", "-m", "wip"]);
    repo.write("clash-r1.txt", "committed since\n");
    git(repo.path(), &["commit", "-qam", "since"]);
    assert!(stash_apply(repo.root(), "stash@{0}").is_err(), "conflict");
    let clash = repo.read("clash-r1.txt");
    let in_use = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(repo.path().join("sub/added-r2.txt"))
        .expect("open without sharing its deletion");
    let error = undo_stash_apply(repo.root())
        .expect_err("refused")
        .to_string();
    drop(in_use);
    assert!(
        error.starts_with("Nothing was undone")
            && error.contains("'sub/added-r2.txt' is open in another program"),
        "{error}"
    );
    assert!(!error.contains("Restore"), "{error}");
    assert!(
        in_the_bin("clash-r1.txt").is_empty(),
        "the bin took nothing"
    );
    assert_eq!(repo.read("clash-r1.txt"), clash);
    assert_eq!(repo.read("sub/added-r2.txt").as_deref(), Some("added r2\n"));
    // Closed, the undo runs.
    undo_stash_apply(repo.root()).expect("the undo, the file closed");
}

/// A discard with the bin on, on Windows, where another program holds open one of the files
/// without sharing its deletion: the bin took the files before it and stopped there, the discard
/// half done. Now the file is found before the bin takes anything (QA8's rule for every discard,
/// the 0.34 plan, phase 1c), named; *Discard all* too. Closed, the discard runs.
#[cfg(windows)]
#[test]
fn changes_discard__a_file_held_open_refuses_before_the_bin_takes_anything() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    for all in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(true);
        let repo = TestRepo::new();
        repo.write("a-first.txt", "committed\n");
        repo.write("z-held.txt", "committed\n");
        git(repo.path(), &["add", "-A"]);
        git(repo.path(), &["commit", "-qm", "base"]);
        repo.write("a-first.txt", "mine\n");
        repo.write("z-held.txt", "mine\n");
        let paths = vec!["a-first.txt".to_string(), "z-held.txt".to_string()];
        let discard = || {
            if all {
                discard_all(repo.root()).map(|_| ())
            } else {
                discard_files(repo.root(), &paths).map(|_| ())
            }
        };
        let in_use = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(repo.path().join("z-held.txt"))
            .expect("open without sharing its deletion");
        let binned = in_the_bin("a-first.txt").len();
        let error = discard().expect_err("refused").to_string();
        drop(in_use);
        assert!(
            error.starts_with("Nothing was discarded")
                && error.contains("'z-held.txt' is open in another program"),
            "all {all}: {error}"
        );
        assert_eq!(
            in_the_bin("a-first.txt").len(),
            binned,
            "all {all}: the bin took nothing"
        );
        assert_eq!(repo.read("a-first.txt").as_deref(), Some("mine\n"));
        assert_eq!(repo.read("z-held.txt").as_deref(), Some("mine\n"));
        discard().expect("the discard, the file closed");
        assert_eq!(repo.read("a-first.txt").as_deref(), Some("committed\n"));
        assert_eq!(repo.read("z-held.txt").as_deref(), Some("committed\n"));
    }
}

/// *Discard Submodule Changes* going back to the recorded commit, which writes over the user's
/// ignored `cfg-c3` and deletes the ignored `a-c3/junk-c3.log` (the recorded commit has the file
/// `a-c3` where HEAD has the folder): the preview its dialog shows names them, they go to the bin
/// first, and the result names them (code review 2026-12-01, C3).
#[test]
fn a_submodule_going_back_bins_the_ignored_files_it_writes_over_as_its_dialog_said() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let library = TestRepo::new();
    library.write(".gitignore", "*.log\ncfg-c3\n");
    library.write("a-c3/1.txt", "tracked in the folder\n");
    git(library.path(), &["add", "-A"]);
    git(library.path(), &["commit", "-qm", "a folder"]);
    git(library.path(), &["rm", "-q", "-r", "a-c3"]);
    library.write("a-c3", "the recorded commit's file\n");
    library.write("cfg-c3", "the recorded commit's cfg\n");
    git(library.path(), &["add", "a-c3"]);
    git(library.path(), &["add", "-f", "cfg-c3"]);
    git(library.path(), &["commit", "-qm", "a is a file"]);
    let parent = TestRepo::new();
    parent.write("root.txt", "root\n");
    git(parent.path(), &["add", "-A"]);
    git(parent.path(), &["commit", "-qm", "root"]);
    git(
        parent.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.root(),
            "sub",
        ],
    );
    git(parent.path(), &["commit", "-qm", "add sub"]);
    let sub = parent.path().join("sub");
    git(&sub, &["config", "core.autocrlf", "false"]);
    git(&sub, &["checkout", "-q", "HEAD~1"]);
    parent.write("sub/a-c3/junk-c3.log", "the user's log\n");
    parent.write("sub/cfg-c3", "the user's own cfg\n");

    let shown = ctrlgit_core::ops::submodule_discard_preview(parent.root(), "sub").unwrap();
    assert_eq!(shown.ignored_written_over, ["a-c3/junk-c3.log", "cfg-c3"]);
    let read = ctrlgit_core::ops::working_tree_preview(
        parent.root(),
        &ctrlgit_core::ops::WorkingTreeAction::DiscardSubmodule {
            path: "sub".to_string(),
            remove_untracked: false,
        },
    )
    .unwrap();
    assert!(
        ["sub/a-c3/junk-c3.log", "sub/cfg-c3"]
            .iter()
            .all(|file| read.to_trash.iter().any(|binned| binned == file)),
        "{read:?}"
    );

    let done = ctrlgit_core::ops::discard_submodule_changes(parent.root(), "sub", &shown, false)
        .expect("discard");
    assert!(done.binned, "{done:?}");
    assert_eq!(done.aside, ["sub/a-c3/junk-c3.log", "sub/cfg-c3"]);
    assert_eq!(in_the_bin("cfg-c3"), ["the user's own cfg\n"]);
    assert_eq!(in_the_bin("junk-c3.log"), ["the user's log\n"]);
    assert_eq!(
        parent.read("sub/cfg-c3").as_deref(),
        Some("the recorded commit's cfg\n")
    );
}

/// A repository cloned without `--recurse-submodules` from one recording the submodule `lib`,
/// with files of the user's in the folder git left for it: `(top, origin, library)`.
fn not_checked_out_with_files(tag: &str) -> (TestRepo, TestRepo, TestRepo) {
    let library = TestRepo::new();
    library.write("lib.c", "int lib;\n");
    git(library.path(), &["add", "-A"]);
    git(library.path(), &["commit", "-qm", "lib"]);
    let origin = TestRepo::new();
    origin.write("a.txt", "a\n");
    git(origin.path(), &["add", "-A"]);
    git(origin.path(), &["commit", "-qm", "a"]);
    git(
        origin.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.root(),
            "lib",
        ],
    );
    git(origin.path(), &["commit", "-qm", "lib"]);
    let top = TestRepo::new();
    fs::remove_dir_all(top.path()).unwrap();
    git(origin.path(), &["clone", "-q", origin.root(), top.root()]);
    assert!(top.path().join("lib").is_dir() && !top.path().join("lib/.git").exists());
    top.write(&format!("lib/notes-{tag}.txt"), "mine, in no commit\n");
    top.write(&format!("lib/src-{tag}/copied-{tag}.c"), "copied by hand\n");
    (top, origin, library)
}

/// C4 with the bin on: *Delete This Submodule…* and `deinit -f` of a submodule not checked out
/// put the files of its folder in the bin before git deletes them, as `deinit`'s preview says.
#[test]
fn the_files_in_the_folder_of_a_submodule_not_checked_out_go_to_the_bin() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (top, _origin, _library) = not_checked_out_with_files("c4d");
    let lost = ctrlgit_core::ops::submodule_uncommitted(top.root(), "lib").unwrap();
    assert_eq!(lost.not_checked_out, ["lib/notes-c4d.txt", "lib/src-c4d/"]);
    ctrlgit_core::ops::delete_submodule(top.root(), "lib", "lib", false).expect("delete");
    assert!(!top.path().join("lib").exists());
    assert_eq!(in_the_bin("notes-c4d.txt"), ["mine, in no commit\n"]);
    assert_eq!(
        bin_items("src-c4d").len(),
        1,
        "its folder went to the bin whole"
    );

    let (top, _origin, _library) = not_checked_out_with_files("c4i");
    let read = ctrlgit_core::ops::working_tree_preview(
        top.root(),
        &ctrlgit_core::ops::WorkingTreeAction::Deinit {
            path: "lib".to_string(),
            force: true,
        },
    )
    .unwrap();
    assert_eq!(read.to_trash, ["lib/notes-c4i.txt", "lib/src-c4i"]);
    assert!(read.loses("lib/src-c4i/copied-c4i.c"), "{read:?}");
    ctrlgit_core::ops::deinit_submodule(top.root(), "lib", true).expect("deinit -f");
    assert!(!top.path().join("lib/notes-c4i.txt").exists());
    assert_eq!(in_the_bin("notes-c4i.txt"), ["mine, in no commit\n"]);
    assert_eq!(bin_items("src-c4i").len(), 1);
}

/// C4, counter-review: the files of a submodule not checked out went to the bin, then `git rm`
/// failed (its gitlink was taken out of the index, `.gitmodules` still lists it): the error says
/// where the files went.
#[test]
fn a_deletion_git_refuses_after_the_bin_took_the_files_says_where_they_went() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (top, _origin, _library) = not_checked_out_with_files("c4r");
    git(top.path(), &["rm", "-q", "--cached", "lib"]);
    let done = ctrlgit_core::ops::delete_submodule(top.root(), "lib", "lib", false);
    let Err(ctrlgit_core::AppError::PartlyDone(message)) = &done else {
        panic!("{done:?}");
    };
    assert!(message.contains("'lib/notes-c4r.txt'"), "{message}");
    assert!(
        message.contains(ctrlgit_core::trash::bin_name()),
        "{message}"
    );
    assert_eq!(in_the_bin("notes-c4r.txt"), ["mine, in no commit\n"]);
}

/// A parent recording a submodule `lib` checked out, with work of every kind in it: a changed
/// tracked file, an untracked one, an ignored one and one marked *Assume Unchanged* with a
/// change; and a clean tracked file. Names end with `tag`: `(parent, library)`.
fn checked_out_with_work(tag: &str) -> (TestRepo, TestRepo) {
    let library = TestRepo::new();
    library.write(&format!("changed-{tag}.txt"), "committed\n");
    library.write(&format!("clean-{tag}.txt"), "clean\n");
    library.write(&format!("assumed-{tag}.txt"), "committed\n");
    library.write(".gitignore", "*.log\n");
    git(library.path(), &["add", "-A"]);
    git(library.path(), &["commit", "-qm", "lib"]);
    let parent = TestRepo::new();
    parent.write("root.txt", "root\n");
    git(parent.path(), &["add", "-A"]);
    git(parent.path(), &["commit", "-qm", "root"]);
    git(
        parent.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.root(),
            "lib",
        ],
    );
    git(parent.path(), &["commit", "-qm", "add lib"]);
    let sub = parent.path().join("lib");
    git(&sub, &["config", "core.autocrlf", "false"]);
    parent.write(&format!("lib/changed-{tag}.txt"), "edited\n");
    parent.write(&format!("lib/untracked-{tag}.txt"), "untracked\n");
    parent.write(&format!("lib/ignored-{tag}.log"), "ignored\n");
    git(
        &sub,
        &[
            "update-index",
            "--assume-unchanged",
            &format!("assumed-{tag}.txt"),
        ],
    );
    parent.write(&format!("lib/assumed-{tag}.txt"), "assumed, edited\n");
    (parent, library)
}

/// M2 of code review 2026-12-01b, with the bin on: `deinit -f` of a submodule checked out puts
/// in the bin, before git deletes the folder, what neither a commit nor its clone holds (its
/// changed, untracked, ignored and *Assume Unchanged* files), as its preview says; a clean
/// tracked file is not binned (its clone has it). Without `--force` git refuses a submodule with
/// changes: refused before anything is moved. Without changes it still deletes the ignored
/// files: they go to the bin first.
#[test]
fn deinit_of_a_checked_out_submodule_bins_its_work_first() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (parent, _library) = checked_out_with_work("m2d");
    let preview = |force| {
        ctrlgit_core::ops::working_tree_preview(
            parent.root(),
            &ctrlgit_core::ops::WorkingTreeAction::Deinit {
                path: "lib".to_string(),
                force,
            },
        )
        .unwrap()
    };
    assert!(preview(false).refusal.is_some());
    let done = ctrlgit_core::ops::deinit_submodule(parent.root(), "lib", false);
    assert!(
        matches!(&done, Err(ctrlgit_core::AppError::Refused(_))),
        "{done:?}"
    );
    assert!(in_the_bin("ignored-m2d.log").is_empty(), "nothing moved");
    assert!(parent.path().join("lib/ignored-m2d.log").exists());

    let shown = preview(true);
    assert_eq!(shown.lost, ["lib/"]);
    assert_eq!(
        shown.to_trash,
        [
            "lib/assumed-m2d.txt",
            "lib/changed-m2d.txt",
            "lib/ignored-m2d.log",
            "lib/untracked-m2d.txt"
        ]
    );
    ctrlgit_core::ops::deinit_submodule(parent.root(), "lib", true).expect("deinit -f");
    assert!(!parent.path().join("lib/changed-m2d.txt").exists());
    assert_eq!(in_the_bin("changed-m2d.txt"), ["edited\n"]);
    assert_eq!(in_the_bin("untracked-m2d.txt"), ["untracked\n"]);
    assert_eq!(in_the_bin("ignored-m2d.log"), ["ignored\n"]);
    assert_eq!(in_the_bin("assumed-m2d.txt"), ["assumed, edited\n"]);
    assert!(in_the_bin("clean-m2d.txt").is_empty(), "its clone has it");

    // Without changes, only ignored files: `deinit` without `--force` deletes them, binned first.
    let (parent, _library) = checked_out_with_work("m2e");
    let sub = parent.path().join("lib");
    git(&sub, &["checkout", "-q", "--", "."]);
    git(
        &sub,
        &["update-index", "--no-assume-unchanged", "assumed-m2e.txt"],
    );
    git(&sub, &["checkout", "-q", "--", "."]);
    fs::remove_file(sub.join("untracked-m2e.txt")).unwrap();
    assert_eq!(preview_of(&parent, false).to_trash, ["lib/ignored-m2e.log"]);
    ctrlgit_core::ops::deinit_submodule(parent.root(), "lib", false).expect("deinit");
    assert_eq!(in_the_bin("ignored-m2e.log"), ["ignored\n"]);
}

fn preview_of(parent: &TestRepo, force: bool) -> ctrlgit_core::ops::WorkingTreePreview {
    ctrlgit_core::ops::working_tree_preview(
        parent.root(),
        &ctrlgit_core::ops::WorkingTreeAction::Deinit {
            path: "lib".to_string(),
            force,
        },
    )
    .unwrap()
}

/// M2 for *Delete This Submodule…* (Matteo, 2026-12-01): the `deinit -f` it runs on a submodule
/// checked out bins the same work first.
#[test]
fn deleting_a_checked_out_submodule_bins_its_work_first() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (parent, _library) = checked_out_with_work("m2x");
    ctrlgit_core::ops::delete_submodule(parent.root(), "lib", "lib", false).expect("delete");
    assert!(!parent.path().join("lib").exists());
    assert_eq!(in_the_bin("changed-m2x.txt"), ["edited\n"]);
    assert_eq!(in_the_bin("untracked-m2x.txt"), ["untracked\n"]);
    assert_eq!(in_the_bin("ignored-m2x.log"), ["ignored\n"]);
    assert_eq!(in_the_bin("assumed-m2x.txt"), ["assumed, edited\n"]);
    assert!(in_the_bin("clean-m2x.txt").is_empty());
}

/// Counter-review of code review 2026-12-01b, M2: a file marked *Skip Worktree* with local
/// changes, which no status lists, goes with `deinit` too (even without `--force`): in the bin
/// first, and counted by the dialog's read.
#[test]
fn deinit_bins_a_skip_worktree_file_with_local_changes() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (parent, _library) = checked_out_with_work("m2s");
    let sub = parent.path().join("lib");
    git(&sub, &["checkout", "-q", "--", "."]);
    git(
        &sub,
        &["update-index", "--no-assume-unchanged", "assumed-m2s.txt"],
    );
    git(&sub, &["checkout", "-q", "--", "."]);
    fs::remove_file(sub.join("untracked-m2s.txt")).unwrap();
    fs::remove_file(sub.join("ignored-m2s.log")).unwrap();
    git(&sub, &["update-index", "--skip-worktree", "clean-m2s.txt"]);
    parent.write("lib/clean-m2s.txt", "skipped, edited\n");
    let lost = ctrlgit_core::ops::submodule_uncommitted(parent.root(), "lib").unwrap();
    assert_eq!(lost.assumed.len(), 1, "{lost:?}");
    assert_eq!(preview_of(&parent, false).to_trash, ["lib/clean-m2s.txt"]);
    ctrlgit_core::ops::deinit_submodule(parent.root(), "lib", false).expect("deinit");
    assert_eq!(in_the_bin("clean-m2s.txt"), ["skipped, edited\n"]);
}

/// Counter-review of code review 2026-12-01b, M2: git's `deinit` without `--force` also refuses a
/// submodule at another commit than the one recorded (`git rm -qn`): refused before its ignored
/// files go to the bin, never binned and then refused by git.
#[test]
fn deinit_without_force_of_a_moved_submodule_is_refused_before_the_bin() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (parent, _library) = checked_out_with_work("m2m");
    let sub = parent.path().join("lib");
    git(&sub, &["checkout", "-q", "--", "."]);
    git(
        &sub,
        &["update-index", "--no-assume-unchanged", "assumed-m2m.txt"],
    );
    git(&sub, &["checkout", "-q", "--", "."]);
    fs::remove_file(sub.join("untracked-m2m.txt")).unwrap();
    git(&sub, &["config", "user.name", "T"]);
    git(&sub, &["config", "user.email", "t@example.invalid"]);
    git(&sub, &["commit", "-q", "--allow-empty", "-m", "moved"]);
    assert!(ctrlgit_core::ops::deinit_needs_force(parent.root(), "lib"));
    assert!(preview_of(&parent, false).refusal.is_some());
    let done = ctrlgit_core::ops::deinit_submodule(parent.root(), "lib", false);
    assert!(
        matches!(&done, Err(ctrlgit_core::AppError::Refused(_))),
        "{done:?}"
    );
    assert!(in_the_bin("ignored-m2m.log").is_empty(), "nothing binned");
    assert!(sub.join("ignored-m2m.log").exists());
}

/// A submodule checked out with nothing of its own changed, holding a folder `copy-<tag>` whose
/// `.git` git does not open (no `HEAD`: a half-copied clone) and nothing else, which no status
/// lists: git skips every `.git` it meets, and the folder is empty to it.
fn checked_out_holding_a_broken_repository(tag: &str) -> (TestRepo, TestRepo) {
    let (parent, library) = checked_out_with_work(tag);
    let sub = parent.path().join("lib");
    git(&sub, &["checkout", "-q", "--", "."]);
    git(
        &sub,
        &[
            "update-index",
            "--no-assume-unchanged",
            &format!("assumed-{tag}.txt"),
        ],
    );
    git(&sub, &["checkout", "-q", "--", "."]);
    fs::remove_file(sub.join(format!("untracked-{tag}.txt"))).unwrap();
    fs::remove_file(sub.join(format!("ignored-{tag}.log"))).unwrap();
    let broken = sub.join(format!("copy-{tag}/.git"));
    fs::create_dir_all(broken.join("objects/aa")).unwrap();
    fs::create_dir_all(broken.join("refs/heads")).unwrap();
    fs::write(broken.join("objects/aa/object"), "history\n").unwrap();
    assert_eq!(
        git(&sub, &["status", "--porcelain", "--untracked-files=all"]),
        "",
        "git lists nothing of the broken repository"
    );
    (parent, library)
}

/// Roadmap cleanup of 2026-12-05 (R653): `git submodule deinit` deletes the submodule's folder
/// with a folder in it whose `.git` git does not open, its history with it, though no list shows
/// it. *Deinitialize* and *Delete This Submodule* name it before the click, as they name a
/// repository of its own in it, and the bin takes it first when discards go there.
#[test]
fn deinit_and_delete_name_and_bin_a_broken_repository_in_the_submodule() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (parent, _library) = checked_out_holding_a_broken_repository("r653d");
    let lost = ctrlgit_core::ops::submodule_uncommitted(parent.root(), "lib").unwrap();
    assert!(lost.any(), "{lost:?}");
    assert!(lost.named.contains(&"copy-r653d/".to_string()), "{lost:?}");
    assert_eq!(lost.untracked, 1, "{lost:?}");
    for force in [false, true] {
        let shown = preview_of(&parent, force);
        assert!(
            shown.to_trash.contains(&"lib/copy-r653d".to_string()),
            "force {force}: {shown:?}"
        );
    }
    ctrlgit_core::ops::deinit_submodule(parent.root(), "lib", false).expect("deinit");
    assert!(!parent.path().join("lib/copy-r653d").exists());
    let binned = bin_items("copy-r653d");
    assert_eq!(binned.len(), 1, "{binned:?}");
    assert_eq!(
        fs::read_to_string(binned[0].join(".git/objects/aa/object")).unwrap(),
        "history\n"
    );

    let (parent, _library) = checked_out_holding_a_broken_repository("r653x");
    ctrlgit_core::ops::delete_submodule(parent.root(), "lib", "lib", false).expect("delete");
    assert!(!parent.path().join("lib").exists());
    assert_eq!(bin_items("copy-r653x").len(), 1);
}

/// A submodule checked out at the commit its parent records, holding two folders tracked in it
/// with a repository each, which no status lists (git takes the index's files for its own and
/// skips every `.git`): `tracked-<tag>/`, whose `.git` git does not open (a clone copied halfway
/// and added with `git add -A`), and `valid-<tag>/`, a repository with a commit of its own made
/// in a folder the submodule tracks. With `embedded`, also `emb-<tag>/`, a repository the
/// submodule records as a gitlink with no `.gitmodules` entry, its `.git` a folder.
fn checked_out_holding_repositories_in_tracked_folders(
    tag: &str,
    embedded: bool,
) -> (TestRepo, TestRepo) {
    let (parent, library) = checked_out_holding_a_broken_repository(tag);
    let sub = parent.path().join("lib");
    fs::remove_dir_all(sub.join(format!("copy-{tag}"))).unwrap();
    git(&sub, &["config", "user.name", "T"]);
    git(&sub, &["config", "user.email", "t@example.invalid"]);
    parent.write(&format!("lib/tracked-{tag}/f.txt"), "tracked\n");
    parent.write(&format!("lib/valid-{tag}/v.txt"), "tracked too\n");
    git(&sub, &["add", "-A"]);
    if embedded {
        let emb = sub.join(format!("emb-{tag}"));
        fs::create_dir_all(&emb).unwrap();
        git(&emb, &["init", "-q", "-b", "main"]);
        git(&emb, &["config", "user.name", "T"]);
        git(&emb, &["config", "user.email", "t@example.invalid"]);
        fs::write(emb.join("e.txt"), "embedded\n").unwrap();
        git(&emb, &["add", "e.txt"]);
        git(&emb, &["commit", "-qm", "embedded"]);
        git(&sub, &["add", &format!("emb-{tag}")]);
    }
    git(&sub, &["commit", "-qm", "folders"]);
    git(parent.path(), &["add", "lib"]);
    git(parent.path(), &["commit", "-qm", "record lib"]);
    let broken = sub.join(format!("tracked-{tag}/.git"));
    fs::create_dir_all(broken.join("objects/aa")).unwrap();
    fs::create_dir_all(broken.join("refs/heads")).unwrap();
    fs::write(broken.join("objects/aa/object"), "history\n").unwrap();
    fs::write(broken.join(format!("marker-tracked-{tag}")), "").unwrap();
    let valid = sub.join(format!("valid-{tag}"));
    git(&valid, &["init", "-q", "-b", "main"]);
    git(&valid, &["config", "user.name", "T"]);
    git(&valid, &["config", "user.email", "t@example.invalid"]);
    git(&valid, &["add", "v.txt"]);
    git(&valid, &["commit", "-qm", "its own history"]);
    fs::write(valid.join(format!(".git/marker-valid-{tag}")), "").unwrap();
    assert_eq!(
        git(&sub, &["status", "--porcelain", "--untracked-files=all"]),
        "",
        "git lists none of them"
    );
    (parent, library)
}

/// The 0.34 plan, phase 1b (roadmap, counter-review of 2026-12-06): `git submodule deinit`
/// deletes a repository in a folder the submodule tracks, `.git` and all, and the reads looked
/// for repositories only in its untracked folders. *Deinitialize* names them before the click and
/// the bin takes them whole first, as it does a repository among the untracked files (Matteo,
/// 2026-12-16).
#[test]
fn submodule_deinit__names_and_bins_a_repository_in_a_folder_the_submodule_tracks() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (parent, _library) = checked_out_holding_repositories_in_tracked_folders("t1b", false);
    let lost = ctrlgit_core::ops::submodule_uncommitted(parent.root(), "lib").unwrap();
    assert!(lost.any(), "{lost:?}");
    for folder in ["tracked-t1b/", "valid-t1b/"] {
        assert!(lost.named.contains(&folder.to_string()), "{lost:?}");
    }
    let shown = preview_of(&parent, false);
    assert!(shown.refusal.is_none(), "{shown:?}");
    // Their `.git` only: the tracked files are in the clone's commits.
    for git_dir in ["lib/tracked-t1b/.git", "lib/valid-t1b/.git"] {
        assert!(shown.to_trash.contains(&git_dir.to_string()), "{shown:?}");
    }
    ctrlgit_core::ops::deinit_submodule(parent.root(), "lib", false).expect("deinit");
    assert!(!parent.path().join("lib/tracked-t1b").exists());
    let broken = binned_git_dir("marker-tracked-t1b");
    assert_eq!(
        fs::read_to_string(broken.join("objects/aa/object")).unwrap(),
        "history\n"
    );
    assert!(binned_git_dir("marker-valid-t1b").join("HEAD").is_file());
}

/// The `.git` folder in the tests' bin holding the file `marker`.
fn binned_git_dir(marker: &str) -> PathBuf {
    let found: Vec<PathBuf> = bin_items(".git")
        .into_iter()
        .filter(|item| item.join(marker).exists())
        .collect();
    assert_eq!(found.len(), 1, "{marker}: {found:?}");
    found[0].clone()
}

/// Phase 1b, *Delete This Submodule…* (`deinit -f`): the same. An embedded repository the
/// submodule records (a gitlink with no `.gitmodules` entry) is named too, its history being in
/// its folder; git's `absorbgitdirs`, which the deletion runs first, then fails on it ("could not
/// lookup name for submodule"), before anything is moved or deleted.
#[test]
fn submodule_delete__names_and_bins_an_embedded_repository_and_one_in_a_tracked_folder() {
    ctrlgit_core::trash::set_discard_to_trash(true);
    let (parent, _library) = checked_out_holding_repositories_in_tracked_folders("t1c", false);
    let shown = preview_of(&parent, true);
    for item in ["lib/tracked-t1c/.git", "lib/valid-t1c/.git"] {
        assert!(shown.to_trash.contains(&item.to_string()), "{shown:?}");
    }
    ctrlgit_core::ops::delete_submodule(parent.root(), "lib", "lib", false).expect("delete");
    assert!(!parent.path().join("lib").exists());
    assert!(
        binned_git_dir("marker-tracked-t1c")
            .join("objects/aa/object")
            .is_file()
    );
    assert!(binned_git_dir("marker-valid-t1c").join("HEAD").is_file());

    let (parent, _library) = checked_out_holding_repositories_in_tracked_folders("t1e", true);
    let lost = ctrlgit_core::ops::submodule_uncommitted(parent.root(), "lib").unwrap();
    for folder in ["emb-t1e/", "tracked-t1e/", "valid-t1e/"] {
        assert!(lost.named.contains(&folder.to_string()), "{lost:?}");
    }
    let shown = preview_of(&parent, true);
    assert!(
        shown.to_trash.contains(&"lib/emb-t1e".to_string()),
        "{shown:?}"
    );
    let done = ctrlgit_core::ops::delete_submodule(parent.root(), "lib", "lib", false);
    assert!(done.is_err(), "{done:?}");
    assert!(parent.path().join("lib/emb-t1e/.git").is_dir());
    assert!(
        parent
            .path()
            .join("lib/tracked-t1e/.git/objects/aa/object")
            .is_file()
    );
    assert!(bin_items("emb-t1e").is_empty());
}
