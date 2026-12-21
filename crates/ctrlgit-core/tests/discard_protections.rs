//! What every discard, *Put Back* and the checkout's autostash keep, now that they all go
//! through one guard (`ops/working_tree_guard.rs`): the regression tests of code review
//! 2026-11-26, C4, C5, C6, M1, B1, B2, B3 and B4, red on the code before it. Each test sets the
//! bin on or off itself; the bin's switch is a global, so the tests of this binary take one lock
//! and run one at a time.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{
    discard_all, discard_unstaged_changes, discard_unstaged_files, put_back_half_done,
    set_assume_unchanged,
};
use ctrlgit_core::types::FileChange;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A folder for one test, the bin on or off, the lock held until it is dropped.
struct Area {
    dir: PathBuf,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl Area {
    fn new(name: &str, bin: bool) -> Self {
        let lock = ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_protections_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the area");
        Self {
            dir: ctrlgit_core::git::discover::canonical_path(&dir).expect("canonical path"),
            _lock: lock,
        }
    }

    /// A repository with `root.txt` committed.
    fn parent(&self) -> PathBuf {
        let repo = self.dir.join("parent");
        fs::create_dir_all(&repo).expect("create the repository");
        init(&repo);
        write(&repo, "root.txt", "root\n");
        git(&repo, &["add", "root.txt"]);
        git(&repo, &["commit", "-qm", "root"]);
        repo
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        ctrlgit_core::trash::set_discard_to_trash(false);
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    }
}

fn init(repo: &Path) {
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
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

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("parent")).expect("create folders");
    fs::write(file, content).expect("write file");
}

fn s(path: &Path) -> &str {
    path.to_str().expect("UTF-8 path")
}

fn row(status: &str, path: &str) -> FileChange {
    FileChange {
        status: status.to_string(),
        path: path.to_string(),
        old_path: None,
    }
}

/// Whether anything named `name` is in the tests' bin, at any depth.
fn anywhere_in_the_bin(name: &str) -> bool {
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            if file == name || file.split_once('-').is_some_and(|(_, rest)| rest == name) {
                return true;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    false
}

/// A folder holding a `.git` that git does not open: no `HEAD`.
fn broken_repository(parent: &Path, path: &str) {
    let dir = parent.join(path);
    fs::create_dir_all(dir.join(".git/objects/aa")).expect("create the .git");
    fs::create_dir_all(dir.join(".git/refs/heads")).expect("create refs");
    fs::write(dir.join(".git/objects/aa/object"), "object").expect("write an object");
}

fn broken_intact(parent: &Path, path: &str) -> bool {
    parent.join(path).join(".git/objects/aa/object").is_file()
}

/// `local.cfg` committed, marked *Assume Unchanged*, then changed: `git status` lists nothing.
fn assumed_with_changes(parent: &Path) {
    write(parent, "local.cfg", "committed\n");
    git(parent, &["add", "local.cfg"]);
    git(parent, &["commit", "-qm", "cfg"]);
    set_assume_unchanged(s(parent), &["local.cfg".to_string()], true).expect("assume unchanged");
    write(parent, "local.cfg", "my local settings\n");
}

/// The checkout of `other` that git refuses for `f.txt`, through the autostash.
fn checkout_with_autostash(parent: &Path) -> Result<((), Option<String>), AppError> {
    checkout_branch_with_autostash(parent, "other")
}

/// [`checkout_with_autostash`] of `branch`.
fn checkout_branch_with_autostash(
    parent: &Path,
    branch: &str,
) -> Result<((), Option<String>), AppError> {
    let root = s(parent).to_string();
    ctrlgit_core::ops::checkout_with_autostash(s(parent), branch, || {
        let out = common::git()
            .args(["checkout", "-q", branch, "--"])
            .current_dir(&root)
            .output()
            .map_err(|e| AppError::General(e.to_string()))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(AppError::GitError(
                String::from_utf8_lossy(&out.stderr).to_string(),
            ))
        }
    })
}

/// A branch `other` that changes `f.txt`, and `f.txt` changed here: git refuses the checkout.
fn checkout_refused_for_a_change(parent: &Path) {
    write(parent, "f.txt", "base\n");
    git(parent, &["add", "f.txt"]);
    git(parent, &["commit", "-qm", "f"]);
    git(parent, &["checkout", "-q", "-b", "other"]);
    write(parent, "f.txt", "other\n");
    git(parent, &["commit", "-qam", "other"]);
    git(parent, &["checkout", "-q", "main"]);
    write(parent, "f.txt", "mine\n");
}

fn head_branch(parent: &Path) -> String {
    git(parent, &["rev-parse", "--abbrev-ref", "HEAD"])
        .trim()
        .to_string()
}

// --- C4: Assume Unchanged ---------------------------------------------------------------------

#[test]
fn discard_all_unstaged_keeps_the_changes_of_an_assume_unchanged_file() {
    let area = Area::new("assume_unstaged", true);
    let parent = area.parent();
    assumed_with_changes(&parent);
    write(&parent, "root.txt", "changed\n");
    assert_eq!(
        git(&parent, &["status", "--porcelain"]).trim(),
        "M root.txt"
    );

    let result = discard_unstaged_changes(s(&parent), &[row("M", "root.txt")]);

    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        fs::read_to_string(parent.join("local.cfg")).unwrap(),
        "my local settings\n",
        "the assume-unchanged file was overwritten"
    );
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
}

#[test]
fn discard_all_keeps_the_changes_of_an_assume_unchanged_file() {
    let area = Area::new("assume_all", false);
    let parent = area.parent();
    assumed_with_changes(&parent);
    write(&parent, "root.txt", "changed\n");

    let result = discard_all(s(&parent));

    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        fs::read_to_string(parent.join("local.cfg")).unwrap(),
        "my local settings\n",
        "the assume-unchanged file was overwritten"
    );
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
}

/// A discard of a folder: the assume-unchanged file in it stays, the other files go back.
#[test]
fn discard_of_a_folder_keeps_the_assume_unchanged_file_in_it() {
    let area = Area::new("assume_folder", false);
    let parent = area.parent();
    write(&parent, "conf/local.cfg", "committed\n");
    write(&parent, "conf/other.cfg", "committed\n");
    git(&parent, &["add", "conf"]);
    git(&parent, &["commit", "-qm", "conf"]);
    set_assume_unchanged(s(&parent), &["conf/local.cfg".to_string()], true).unwrap();
    write(&parent, "conf/local.cfg", "mine\n");
    write(&parent, "conf/other.cfg", "changed\n");

    discard_unstaged_files(s(&parent), &["conf".to_string()]).expect("discarded");
    assert_eq!(
        fs::read_to_string(parent.join("conf/local.cfg")).unwrap(),
        "mine\n"
    );
    assert_eq!(
        fs::read_to_string(parent.join("conf/other.cfg")).unwrap(),
        "committed\n"
    );
    ctrlgit_core::ops::discard_files(s(&parent), &["conf/".to_string()]).expect("discarded");
    assert_eq!(
        fs::read_to_string(parent.join("conf/local.cfg")).unwrap(),
        "mine\n"
    );
}

// --- C5: the checkout's autostash ---------------------------------------------------------------

#[test]
fn the_autostash_keeps_a_broken_repository_in_an_untracked_folder() {
    let area = Area::new("autostash_broken", false);
    let parent = area.parent();
    checkout_refused_for_a_change(&parent);
    broken_repository(&parent, "vendor/copy");
    write(&parent, "vendor/notes.txt", "notes\n");

    let result = checkout_with_autostash(&parent);

    assert!(
        broken_intact(&parent, "vendor/copy"),
        "the autostash deleted the broken repository: {result:?}"
    );
    let Err(AppError::Refused(message)) = &result else {
        panic!("not refused: {result:?}");
    };
    assert!(message.contains("'vendor/copy/'"), "{message}");
    // Nothing moved: the change and the untracked file are where they were.
    assert_eq!(head_branch(&parent), "main");
    assert_eq!(fs::read_to_string(parent.join("f.txt")).unwrap(), "mine\n");
    assert!(parent.join("vendor/notes.txt").is_file());
    assert_eq!(git(&parent, &["stash", "list"]), "");
}

#[test]
fn the_autostash_keeps_a_bare_repository_in_an_untracked_folder() {
    let area = Area::new("autostash_bare", false);
    let parent = area.parent();
    checkout_refused_for_a_change(&parent);
    fs::create_dir_all(parent.join("remotes")).unwrap();
    git(
        &parent.join("remotes"),
        &["init", "-q", "--bare", "origin.git"],
    );

    let result = checkout_with_autostash(&parent);

    assert!(
        parent.join("remotes/origin.git/HEAD").is_file(),
        "the autostash deleted the bare repository: {result:?}"
    );
    assert!(matches!(&result, Err(AppError::Refused(m)) if m.contains("'remotes/origin.git/'")));
}

/// `git stash push` resets the tree with `reset --hard`, which overwrites a file marked Assume
/// Unchanged, and its diff never saved that file's changes: they would be gone after the pop.
#[test]
fn the_autostash_keeps_the_changes_of_an_assume_unchanged_file() {
    let area = Area::new("autostash_assumed", false);
    let parent = area.parent();
    assumed_with_changes(&parent);
    checkout_refused_for_a_change(&parent);

    let result = checkout_with_autostash(&parent);

    assert_eq!(
        fs::read_to_string(parent.join("local.cfg")).unwrap(),
        "my local settings\n",
        "the autostash lost the assume-unchanged file's changes: {result:?}"
    );
    assert!(
        matches!(&result, Err(AppError::Refused(m)) if m.contains("'local.cfg'")),
        "{result:?}"
    );
}

/// The autostash still runs as before when nothing stands in its way: an assume-unchanged file
/// as committed does not refuse it, and an untracked folder goes and comes back.
#[test]
fn the_autostash_still_runs_with_an_unchanged_assume_unchanged_file() {
    let area = Area::new("autostash_runs", false);
    let parent = area.parent();
    write(&parent, "local.cfg", "committed\n");
    git(&parent, &["add", "local.cfg"]);
    git(&parent, &["commit", "-qm", "cfg"]);
    set_assume_unchanged(s(&parent), &["local.cfg".to_string()], true).unwrap();
    checkout_refused_for_a_change(&parent);
    write(&parent, "tools/new.txt", "new\n");

    let result = checkout_with_autostash(&parent);

    assert!(result.is_ok(), "{result:?}");
    assert_eq!(head_branch(&parent), "other");
    assert!(parent.join("tools/new.txt").is_file());
}

// --- C6: Put Back -----------------------------------------------------------------------------

#[test]
fn put_back_keeps_a_broken_repository_in_a_folder_the_checkout_created_and_names_it() {
    let area = Area::new("put_back_broken", true);
    let repo = area.parent();
    git(&repo, &["checkout", "-q", "-b", "target"]);
    write(&repo, "new/a.txt", "a\n");
    git(&repo, &["add", "new/a.txt"]);
    git(&repo, &["commit", "-qm", "adds new/"]);
    git(&repo, &["checkout", "-q", "main"]);
    broken_repository(&repo, "new/copy");
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    // As the cancelled checkout left it: `new/a.txt` written, HEAD still on main.
    write(&repo, "new/a.txt", "a\n");

    let done = put_back_half_done(s(&repo), "target", &["new/".to_string()]).expect("put back");

    assert!(
        broken_intact(&repo, "new/copy"),
        "Put Back deleted the broken repository ({done:?})"
    );
    assert!(
        !repo.join("new/a.txt").exists(),
        "the checkout's file stayed"
    );
    assert_eq!(done.repositories, vec!["new/copy/".to_string()]);
    let note = done.repositories_note.expect("named");
    assert!(note.contains("'new/copy/' stayed"), "{note}");
}

// --- M1: a bare repository --------------------------------------------------------------------

#[test]
fn discard_all_keeps_a_bare_repository_in_an_untracked_folder_and_names_it() {
    for bin in [false, true] {
        let area = Area::new("bare", bin);
        let parent = area.parent();
        fs::create_dir_all(parent.join("remotes")).unwrap();
        git(
            &parent.join("remotes"),
            &["init", "-q", "--bare", "origin.git"],
        );
        git(&parent, &["push", "-q", "remotes/origin.git", "main"]);
        write(&parent, "remotes/notes.txt", "notes\n");

        let result = discard_all(s(&parent));

        assert!(
            parent.join("remotes/origin.git/HEAD").is_file(),
            "the bare repository went (bin {bin}): {result:?}"
        );
        assert!(!anywhere_in_the_bin("HEAD"), "a file of it went to the bin");
        assert!(!parent.join("remotes/notes.txt").exists());
        let Err(AppError::PartlyDone(message)) = &result else {
            panic!("not said: {result:?}");
        };
        assert!(
            message.contains("'remotes/origin.git/' stayed: it is a bare Git repository"),
            "{message}"
        );
    }
}

/// A bare repository given itself (its folder selected in the list): nothing is discarded, and
/// it is named.
#[test]
fn a_discard_of_a_bare_repository_itself_discards_nothing() {
    let area = Area::new("bare_itself", true);
    let parent = area.parent();
    git(&parent, &["init", "-q", "--bare", "origin.git"]);

    let result = discard_unstaged_files(s(&parent), &["origin.git/".to_string()]);

    assert!(parent.join("origin.git/HEAD").is_file(), "{result:?}");
    assert!(
        matches!(&result, Err(AppError::Refused(m)) if m.starts_with("Nothing was discarded") && m.contains("'origin.git/'")),
        "{result:?}"
    );
}

// --- B1: a bin that refuses halfway -----------------------------------------------------------

#[cfg(unix)]
#[test]
fn a_bin_refusing_halfway_says_which_files_it_took() {
    use std::os::unix::fs::PermissionsExt;
    let area = Area::new("bin_halfway", true);
    let parent = area.parent();
    write(&parent, "a-first.txt", "mine");
    write(&parent, "ro/b-second.txt", "mine too");
    fs::set_permissions(parent.join("ro"), fs::Permissions::from_mode(0o555)).unwrap();

    let result = discard_unstaged_files(
        s(&parent),
        &["a-first.txt".to_string(), "ro/b-second.txt".to_string()],
    );
    fs::set_permissions(parent.join("ro"), fs::Permissions::from_mode(0o755)).unwrap();

    let message = format!("{result:?}");
    assert!(result.is_err(), "{message}");
    // Root ignores the folder's permissions: then the bin took both, and nothing is said.
    if !parent.join("a-first.txt").exists() && parent.join("ro/b-second.txt").exists() {
        assert!(message.contains("took 'a-first.txt'"), "{message}");
        assert!(!message.contains("every file is as it was"), "{message}");
    }
    assert!(parent.join("ro/b-second.txt").exists(), "{message}");
}

// --- B2: no walk into the ignored folders -----------------------------------------------------

#[test]
fn the_walk_for_repositories_skips_the_ignored_folders() {
    let area = Area::new("walk_ignored", false);
    let parent = area.parent();
    write(&parent, ".gitignore", "node_modules/\n");
    git(&parent, &["add", ".gitignore"]);
    git(&parent, &["commit", "-qm", "ignore"]);
    for a in 0..20 {
        fs::create_dir_all(parent.join(format!("app/node_modules/p{a}/d"))).unwrap();
    }
    write(&parent, "app/main.js", "main");
    // A broken repository in the ignored folder, which git clean never reaches.
    broken_repository(&parent, "app/node_modules/p0/d/gitdep");
    write(&parent, "root.txt", "changed\n");

    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        write(&parent, "app/main.js", "main");
        let result =
            discard_unstaged_changes(s(&parent), &[row("M", "root.txt"), row("?", "app/main.js")]);
        ctrlgit_core::git::inproc::set_enabled(true);
        assert!(!parent.join("app/main.js").exists());
        assert!(broken_intact(&parent, "app/node_modules/p0/d/gitdep"));
        assert!(
            result.is_ok(),
            "names a folder git clean never reaches (in process: {inproc}): {result:?}"
        );
    }
}

// --- B3: "(in the Trash)" only when it is true ------------------------------------------------

#[test]
fn partly_done_says_in_the_bin_only_when_something_went_there() {
    let area = Area::new("bin_wording", true);
    let parent = area.parent();
    fs::remove_file(parent.join("root.txt")).unwrap();
    let nested = parent.join("u/n");
    fs::create_dir_all(&nested).unwrap();
    init(&nested);
    write(&nested, "x", "x");
    git(&nested, &["add", "x"]);
    git(&nested, &["commit", "-qm", "x"]);

    let result = discard_unstaged_files(s(&parent), &["root.txt".to_string(), "u/".to_string()]);

    assert!(parent.join("root.txt").is_file());
    let message = format!("{result:?}");
    assert!(
        message.contains("Discarded the other changes, but 'u/n/' stayed"),
        "{message}"
    );
    // And with a file that does go to the bin, it says so.
    write(&parent, "u/loose.txt", "loose");
    let result = discard_unstaged_files(s(&parent), &["u/".to_string()]);
    let message = format!("{result:?}");
    assert!(
        message.contains(&format!(
            "Discarded the other changes (in the {}), but 'u/n/' stayed",
            ctrlgit_core::trash::bin_name()
        )),
        "{message}"
    );
}

// --- B4: a staged ignored file ----------------------------------------------------------------

/// A file added with `git add -f` that `.gitignore` ignores goes with Discard all, as `git reset
/// --hard` deletes it, with the bin on (to the bin) and off.
#[test]
fn discard_all_deletes_a_staged_ignored_file_as_reset_hard_does() {
    for bin in [false, true] {
        let area = Area::new("staged_ignored", bin);
        let parent = area.parent();
        write(&parent, ".gitignore", "*.env\n");
        git(&parent, &["add", ".gitignore"]);
        git(&parent, &["commit", "-qm", "ignore"]);
        write(&parent, "secret-b4.env", "secret");
        write(&parent, "kept-b4.env", "ignored, never staged");
        git(&parent, &["add", "-f", "secret-b4.env"]);

        let result = discard_all(s(&parent));

        assert!(result.is_ok(), "{result:?}");
        assert!(
            !parent.join("secret-b4.env").exists(),
            "the staged ignored file stayed (bin {bin})"
        );
        assert_eq!(anywhere_in_the_bin("secret-b4.env"), bin);
        assert!(parent.join("kept-b4.env").is_file(), "an ignored file went");
        assert_eq!(git(&parent, &["status", "--porcelain"]), "");
    }
}

/// The files of a broken repository's folder staged with `git add -A` (which takes them, not its
/// `.git`): *Discard all changes* unstages them and keeps the folder whole, none of its files in
/// the bin nor deleted by the clean of the added files (B4's `clean -f -x`).
#[test]
fn discard_all_keeps_the_staged_files_of_a_broken_repository() {
    for bin in [false, true] {
        let area = Area::new("broken_staged", bin);
        let parent = area.parent();
        broken_repository(&parent, "half");
        write(&parent, "half/work.txt", "work of its own");
        git(&parent, &["add", "-A"]);
        assert_eq!(
            git(&parent, &["diff", "--cached", "--name-only"]).trim(),
            "half/work.txt"
        );

        let result = discard_all(s(&parent));

        assert!(broken_intact(&parent, "half"), "bin {bin}: {result:?}");
        assert!(
            parent.join("half/work.txt").is_file(),
            "bin {bin}: {result:?}"
        );
        assert!(!anywhere_in_the_bin("work.txt"), "bin {bin}");
        assert_eq!(git(&parent, &["diff", "--cached", "--name-only"]), "");
        assert!(format!("{result:?}").contains("'half/'"), "{result:?}");
    }
}

// --- Found by the counter-review of phase 2 ---------------------------------------------------

/// The rows of `git status -uall`: an untracked folder's files one by one, a bare repository's too.
fn untracked_rows(parent: &Path) -> Vec<String> {
    git(
        parent,
        &["status", "--porcelain", "-z", "--untracked-files=all"],
    )
    .split('\0')
    .filter_map(|entry| entry.strip_prefix("?? "))
    .map(str::to_string)
    .collect()
}

/// A bare repository's files given one by one, as the list shows them with
/// `status.showUntrackedFiles=all`: none goes, with any discard of files, the bin on or off.
#[test]
fn a_discard_of_the_files_of_a_bare_repository_keeps_it() {
    for (bin, to_head) in [(false, false), (false, true), (true, false), (true, true)] {
        let area = Area::new("bare_files", bin);
        let parent = area.parent();
        fs::create_dir_all(parent.join("remotes")).unwrap();
        git(
            &parent.join("remotes"),
            &["init", "-q", "--bare", "origin.git"],
        );
        git(&parent, &["push", "-q", "remotes/origin.git", "main"]);
        write(&parent, "remotes/notes.txt", "notes\n");
        let rows = untracked_rows(&parent);
        assert!(
            rows.iter().any(|row| row == "remotes/origin.git/HEAD"),
            "{rows:?}"
        );

        let result = if to_head {
            ctrlgit_core::ops::discard_files(s(&parent), &rows)
        } else {
            discard_unstaged_files(s(&parent), &rows).map(|_| ())
        };

        let bare = parent.join("remotes/origin.git");
        assert!(
            common::git()
                .args(["--git-dir", s(&bare), "rev-parse", "--verify", "-q", "main"])
                .output()
                .unwrap()
                .status
                .success(),
            "the bare repository lost its history (bin {bin}, to HEAD {to_head}): {result:?}"
        );
        assert!(!anywhere_in_the_bin("HEAD"), "bin {bin}");
        assert!(!parent.join("remotes/notes.txt").exists(), "{result:?}");
        assert!(
            format!("{result:?}").contains("'remotes/origin.git/'"),
            "not named: {result:?}"
        );
    }
}

/// `git reset HEAD` rewrites the index entry of a file with a staged change, and the Assume
/// Unchanged mark goes with it: the files to leave out are read before it.
#[test]
fn discard_all_keeps_an_assume_unchanged_file_with_a_staged_change() {
    let area = Area::new("assume_staged", false);
    let parent = area.parent();
    write(&parent, "local.cfg", "committed\n");
    git(&parent, &["add", "local.cfg"]);
    git(&parent, &["commit", "-qm", "cfg"]);
    write(&parent, "local.cfg", "staged\n");
    git(&parent, &["add", "local.cfg"]);
    set_assume_unchanged(s(&parent), &["local.cfg".to_string()], true).unwrap();
    write(&parent, "local.cfg", "my local settings\n");

    let result = discard_all(s(&parent));

    assert_eq!(
        fs::read_to_string(parent.join("local.cfg")).unwrap(),
        "my local settings\n",
        "{result:?}"
    );
}

/// A file marked Assume Unchanged whose name `hash-object --stdin-paths` can't read as written
/// counts as changed: the autostash is refused rather than losing its changes.
#[cfg(unix)]
#[test]
fn the_autostash_is_refused_for_an_assume_unchanged_file_with_an_odd_name() {
    for name in ["\"q.cfg", "a\nb.cfg"] {
        let area = Area::new("autostash_odd_name", false);
        let parent = area.parent();
        write(&parent, name, "committed\n");
        git(&parent, &["add", "--", name]);
        git(&parent, &["commit", "-qm", "odd"]);
        set_assume_unchanged(s(&parent), &[name.to_string()], true).unwrap();
        write(&parent, name, "my local settings\n");
        checkout_refused_for_a_change(&parent);

        let result = checkout_with_autostash(&parent);

        assert_eq!(
            fs::read_to_string(parent.join(name)).unwrap(),
            "my local settings\n",
            "{name:?}: {result:?}"
        );
        assert!(matches!(result, Err(AppError::Refused(_))), "{result:?}");
    }
}

/// A broken repository under a folder whose name is not UTF-8, which CtrlGit can't hand to git
/// as an exclude: the discard and the autostash stop before deleting it.
#[cfg(target_os = "linux")]
#[test]
fn a_broken_repository_under_a_folder_not_utf8_is_never_deleted() {
    use std::os::unix::ffi::OsStrExt;
    let area = Area::new("not_utf8", false);
    let parent = area.parent();
    let odd = std::ffi::OsStr::from_bytes(b"caf\xe9");
    let deep = parent.join("u").join(odd);
    broken_repository(&deep, "broken");
    broken_repository(&parent.join(odd), "broken2");
    write(&parent, "u/plain.txt", "plain");
    write(&parent, "root.txt", "changed\n");

    let all = discard_all(s(&parent));
    assert!(broken_intact(&deep, "broken"), "{all:?}");
    assert!(broken_intact(&parent.join(odd), "broken2"), "{all:?}");
    assert!(
        matches!(&all, Err(AppError::Refused(m)) if m.contains("UTF-8")),
        "{all:?}"
    );

    let files = discard_unstaged_files(s(&parent), &["u/".to_string()]);
    assert!(broken_intact(&deep, "broken"), "{files:?}");
    assert!(parent.join("u/plain.txt").exists(), "{files:?}");

    checkout_refused_for_a_change(&parent);
    let autostash = checkout_with_autostash(&parent);
    assert!(broken_intact(&deep, "broken"), "{autostash:?}");
    assert_eq!(head_branch(&parent), "main");
}

/// A folder of a path replaced by a link to another place: the bin never takes that place's
/// file (git refuses a path beyond a link).
#[cfg(unix)]
#[test]
fn the_bin_never_follows_a_link_in_the_middle_of_a_path() {
    let area = Area::new("bin_link", true);
    let parent = area.parent();
    write(&parent, "a/b", "committed\n");
    git(&parent, &["add", "a/b"]);
    git(&parent, &["commit", "-qm", "a/b"]);
    let outside = area.dir.join("outside");
    write(&outside, "b", "not the repository's\n");
    fs::remove_dir_all(parent.join("a")).unwrap();
    std::os::unix::fs::symlink(&outside, parent.join("a")).unwrap();

    let result = ctrlgit_core::ops::restore_file_from(s(&parent), "HEAD", "a/b", false);

    assert!(outside.join("b").is_file(), "{result:?}");
    assert!(!anywhere_in_the_bin("b"), "{result:?}");
}

/// A tracked folder with the files of a broken repository in it staged (`git add -A`): Discard
/// of the folder back to `HEAD` keeps them, as *Discard all changes* does, and names it.
#[test]
fn a_discard_of_a_folder_keeps_the_staged_files_of_a_broken_repository_in_it() {
    for bin in [false, true] {
        let area = Area::new("broken_in_folder", bin);
        let parent = area.parent();
        write(&parent, "vendor/README", "readme\n");
        git(&parent, &["add", "vendor"]);
        git(&parent, &["commit", "-qm", "vendor"]);
        broken_repository(&parent, "vendor/broken");
        write(&parent, "vendor/broken/a.txt", "work of its own");
        write(&parent, "vendor/README", "changed\n");
        git(&parent, &["add", "-A", "vendor"]);

        let result = ctrlgit_core::ops::discard_files(s(&parent), &["vendor".to_string()]);

        assert!(
            parent.join("vendor/broken/a.txt").is_file(),
            "bin {bin}: {result:?}"
        );
        assert!(broken_intact(&parent, "vendor/broken"));
        assert!(!anywhere_in_the_bin("a.txt"), "bin {bin}");
        assert_eq!(
            fs::read_to_string(parent.join("vendor/README")).unwrap(),
            "readme\n"
        );
        assert!(
            format!("{result:?}").contains("'vendor/broken/'"),
            "{result:?}"
        );
    }
}

/// Code review 2026-11-26, merge of wave 1, U2: a folder whose `.git` file is larger than the
/// 1 MiB git reads of one (`read_gitfile_gently`) is no repository for git, which lists its files
/// one by one and lets `git clean -fd` delete the folder with them; the guard read the file whole,
/// found a valid `gitdir:` and left the folder to git. Now it keeps it, and names it.
fn a_folder_whose_git_file_git_will_not_read(bin: bool) {
    let area = Area::new(
        if bin {
            "large_gitfile_bin"
        } else {
            "large_gitfile"
        },
        bin,
    );
    let parent = area.parent();
    let other = area.dir.join("other");
    fs::create_dir_all(&other).unwrap();
    init(&other);
    write(&other, "o.txt", "o\n");
    git(&other, &["add", "o.txt"]);
    git(&other, &["commit", "-qm", "o"]);
    let wt = parent.join("wt");
    fs::create_dir_all(&wt).unwrap();
    let mut gitfile = format!("gitdir: {}", s(&other.join(".git"))).into_bytes();
    gitfile.extend(std::iter::repeat_n(b'\n', 1 << 21));
    fs::write(wt.join(".git"), gitfile).unwrap();
    write(&parent, "wt/work.txt", "my work\n");
    // git does not take it for a repository: its files are listed one by one.
    let listed = git(&parent, &["status", "--porcelain", "-uall"]);
    assert!(listed.contains("wt/work.txt"), "{listed}");

    let result = discard_all(s(&parent));

    assert!(
        wt.join("work.txt").is_file() && wt.join(".git").is_file(),
        "git clean deleted the folder (bin {bin}, work.txt in the bin: {}): {result:?}",
        anywhere_in_the_bin("work.txt")
    );
    assert!(!anywhere_in_the_bin("work.txt"), "it went to the bin");
    match result {
        Err(AppError::Refused(message)) => assert!(message.contains("'wt/'"), "{message}"),
        other => panic!("nothing else to discard, and 'wt/' is named: {other:?}"),
    }
}

#[test]
fn a_folder_whose_git_file_git_will_not_read_is_kept() {
    a_folder_whose_git_file_git_will_not_read(false);
}

#[test]
fn a_folder_whose_git_file_git_will_not_read_is_kept_with_the_bin_on() {
    a_folder_whose_git_file_git_will_not_read(true);
}

/// git's other answers about a `.git`, which the guard follows: a `.git` file with a valid
/// `gitdir:` (a worktree's) is kept by git itself, and so is the folder of a `.git` that is a FIFO
/// by CtrlGit (git deletes it: it is no repository), never waited on.
#[cfg(unix)]
#[test]
fn a_git_fifo_is_kept_without_waiting_on_it() {
    let area = Area::new("git_fifo", false);
    let parent = area.parent();
    let folder = parent.join("odd");
    fs::create_dir_all(&folder).unwrap();
    write(&parent, "odd/work.txt", "my work\n");
    let c = std::ffi::CString::new(s(&folder.join(".git"))).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    let root = s(&parent).to_string();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(discard_all(&root));
    });
    let result = receiver
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the discard waited on the FIFO");
    assert!(folder.join("work.txt").is_file(), "{result:?}");
}

/// Code review 2026-11-26, phase 1's remainder (merge of wave 1): with a `core.worktree` the user
/// trusted, git restores and deletes the files of that other folder, while the bin took the file
/// of the same name in the folder opened (or nothing) and git's change was lost without a copy.
/// Now the bin refuses before anything is moved or discarded.
#[test]
fn the_bin_refuses_when_git_works_on_another_folder() {
    let area = Area::new("worktree_elsewhere", true);
    let parent = area.parent();
    let elsewhere = area.dir.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    write(&elsewhere, "root.txt", "the change git would discard\n");
    git(&parent, &["config", "core.worktree", s(&elsewhere)]);
    let listed = git(&parent, &["status", "--porcelain"]);
    assert!(listed.contains("root.txt"), "{listed}");

    let result = discard_unstaged_files(s(&parent), &["root.txt".to_string()]);

    assert!(matches!(result, Err(AppError::Refused(_))), "{result:?}");
    assert_eq!(
        fs::read_to_string(elsewhere.join("root.txt")).unwrap(),
        "the change git would discard\n"
    );
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
    assert!(!anywhere_in_the_bin("root.txt"));
}

/// Counter-review of phase 5b: a nested repository whose `.git` folder can't be read (made
/// unreadable; on Windows any folder, which a file open always refuses) was taken for a `.git`
/// file git keeps, while git takes it for no repository and `git clean -fd` deletes the folder.
#[cfg(unix)]
#[test]
fn a_repository_whose_git_folder_cant_be_read_is_kept() {
    use std::os::unix::fs::PermissionsExt;
    let area = Area::new("locked_git_folder", false);
    let parent = area.parent();
    let locked = parent.join("tools/locked");
    fs::create_dir_all(&locked).unwrap();
    init(&locked);
    write(&parent, "tools/locked/work.txt", "uncommitted\n");
    write(&parent, "tools/junk.txt", "junk\n");
    fs::set_permissions(locked.join(".git"), fs::Permissions::from_mode(0o000)).unwrap();
    // root reads it all the same: the case is not there.
    let readable = fs::read_dir(locked.join(".git")).is_ok();

    let result = discard_unstaged_files(s(&parent), &["tools/".to_string()]);

    let kept = locked.join("work.txt").is_file();
    fs::set_permissions(locked.join(".git"), fs::Permissions::from_mode(0o755)).unwrap();
    if !readable {
        assert!(kept, "the folder of the repository went: {result:?}");
        assert!(!parent.join("tools/junk.txt").exists(), "{result:?}");
    }
}

/// Counter-review of phase 5b: git's `validate_headref` skips only spaces, tabs and line breaks
/// after `ref:`; a `HEAD` of `ref:\x0crefs/heads/main` is no repository for git, which deletes
/// its folder, history and all. The guard read it with Rust's wider `trim_start` and left it to
/// git.
#[test]
fn a_repository_whose_head_git_does_not_take_is_kept() {
    let area = Area::new("formfeed_head", false);
    let parent = area.parent();
    let nested = parent.join("tools/odd");
    fs::create_dir_all(&nested).unwrap();
    init(&nested);
    write(&nested, "m.txt", "committed\n");
    git(&nested, &["add", "m.txt"]);
    git(&nested, &["commit", "-qm", "m"]);
    fs::write(nested.join(".git/HEAD"), "ref:\x0crefs/heads/main\n").unwrap();
    write(&parent, "tools/junk.txt", "junk\n");
    let dry = git(&parent, &["clean", "-nd", "--", "tools/"]);
    // git deletes the whole folder, the repository with it (it would name `tools/junk.txt`
    // alone if it kept `tools/odd/`).
    assert!(
        dry.lines().any(|line| line == "Would remove tools/"),
        "{dry}"
    );

    let result = discard_unstaged_files(s(&parent), &["tools/".to_string()]);

    assert!(
        nested.join("m.txt").is_file() && nested.join(".git/objects").is_dir(),
        "{result:?}"
    );
    assert!(!parent.join("tools/junk.txt").exists());
}

/// Counter-review of phase 5b: a `.git` file naming a Git directory whose `commondir` is a FIFO
/// made `git clean` wait for good, even with the folder kept out of it (`-e`): git looks at every
/// untracked folder with a `.git`. The discard is refused before git runs.
#[cfg(unix)]
#[test]
fn a_discard_is_refused_where_git_would_wait_on_a_fifo() {
    let area = Area::new("commondir_fifo", false);
    let parent = area.parent();
    let gitdir = area.dir.join("gd");
    fs::create_dir_all(gitdir.join("refs")).unwrap();
    fs::create_dir_all(gitdir.join("objects")).unwrap();
    fs::write(gitdir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    let c = std::ffi::CString::new(s(&gitdir.join("commondir"))).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    write(&parent, "tools/wt/work.txt", "work\n");
    fs::write(
        parent.join("tools/wt/.git"),
        format!("gitdir: {}\n", s(&gitdir)),
    )
    .unwrap();
    write(&parent, "tools/junk.txt", "junk\n");
    let root = s(&parent).to_string();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(discard_unstaged_files(&root, &["tools/".to_string()]));
    });
    let result = receiver.recv_timeout(std::time::Duration::from_secs(60));
    if result.is_err() {
        // Let the git waiting on it go.
        let _ = fs::OpenOptions::new()
            .write(true)
            .open(gitdir.join("commondir"));
    }
    let result = result.expect("the discard waited on the FIFO");
    match result {
        Err(AppError::Refused(message)) => assert!(message.contains("FIFO"), "{message}"),
        other => panic!("{other:?}"),
    }
    assert!(
        parent.join("tools/junk.txt").is_file(),
        "nothing was discarded"
    );
}

// --- Code review 2026-11-26, section 13: the module of what a discard deletes ------------------

/// R4: a bare repository damaged in an untracked folder (its `HEAD` lost, or its `refs/` dropped
/// by a copy that skips empty folders once `git gc` packed every ref) is kept out of `git clean`
/// as a broken non-bare one is, and named; the bin never takes its files.
#[test]
fn a_damaged_bare_repository_in_an_untracked_folder_is_kept_and_named() {
    for bin in [false, true] {
        for damage in ["HEAD", "refs"] {
            let area = Area::new("damaged_bare", bin);
            let parent = area.parent();
            fs::create_dir_all(parent.join("backup")).unwrap();
            git(
                &parent.join("backup"),
                &["init", "-q", "--bare", "proj.git"],
            );
            git(&parent, &["push", "-q", "backup/proj.git", "main"]);
            let bare = parent.join("backup/proj.git");
            git(&bare, &["gc", "-q"]);
            let gone = bare.join(damage);
            if gone.is_dir() {
                fs::remove_dir_all(&gone).unwrap();
            } else {
                fs::remove_file(&gone).unwrap();
            }
            write(&parent, "backup/notes.txt", "untracked\n");
            write(&parent, "root.txt", "changed\n");
            let result = ctrlgit_core::ops::discard_all(s(&parent)).map(|_| ());
            let case = format!("bin {bin}, no {damage}");
            assert!(
                bare.join("objects/pack").is_dir() && bare.join("packed-refs").is_file(),
                "{case}: the bare repository was deleted: {result:?}"
            );
            assert!(!anywhere_in_the_bin("packed-refs"), "{case}");
            assert!(!parent.join("backup/notes.txt").exists(), "{case}");
            let Err(AppError::PartlyDone(message)) = &result else {
                panic!("{case}: {result:?}");
            };
            assert!(
                message.contains("'backup/proj.git/'") && message.contains("bare"),
                "{case}: {message}"
            );
        }
    }
}

/// R5: a bare repository committed as files (a test fixture such as libgit2's
/// `tests/resources/testrepo.git/`) is files of this repository: a discard of one of them
/// restores it, and says nothing of a repository kept.
#[test]
fn a_bare_repository_committed_as_files_is_discarded_as_files() {
    for bin in [false, true] {
        let area = Area::new("fixture", bin);
        let parent = area.parent();
        let fixture = parent.join("tests/resources/testrepo.git");
        fs::create_dir_all(&fixture).unwrap();
        git(&fixture, &["init", "-q", "--bare"]);
        fs::write(fixture.join("refs/heads/keep"), "").unwrap();
        fs::write(fixture.join("objects/keep"), "").unwrap();
        git(&parent, &["add", "tests"]);
        git(&parent, &["commit", "-qm", "fixture"]);
        let committed = fs::read_to_string(fixture.join("description")).unwrap();
        fs::write(fixture.join("description"), "edited by a test run\n").unwrap();
        let file = "tests/resources/testrepo.git/description".to_string();
        let result = ctrlgit_core::ops::discard_files(s(&parent), std::slice::from_ref(&file));
        assert!(result.is_ok(), "bin {bin}: {result:?}");
        assert_eq!(
            fs::read_to_string(fixture.join("description")).unwrap(),
            committed,
            "bin {bin}"
        );
        fs::write(fixture.join("description"), "edited again\n").unwrap();
        let result = discard_unstaged_files(s(&parent), &[file]).map(|_| ());
        assert!(result.is_ok(), "bin {bin}: {result:?}");
        assert_eq!(
            fs::read_to_string(fixture.join("description")).unwrap(),
            committed,
            "bin {bin}"
        );
    }
}

/// R6: a file marked *Assume Unchanged* whose name is not UTF-8, with local changes: CtrlGit
/// can't hand its name to git to leave it out of the restore of `.`, so *Discard all* and
/// *Discard All Unstaged* are refused before anything is touched.
#[cfg(target_os = "linux")]
#[test]
fn an_assume_unchanged_file_with_a_name_not_utf8_refuses_the_discard() {
    use std::os::unix::ffi::OsStrExt;
    for bin in [false, true] {
        let area = Area::new("assumed_not_utf8", bin);
        let parent = area.parent();
        let odd = parent
            .join("cfg")
            .join(std::ffi::OsStr::from_bytes(b"local\xff.conf"));
        fs::create_dir_all(parent.join("cfg")).unwrap();
        fs::write(&odd, "committed\n").unwrap();
        git(&parent, &["add", "cfg"]);
        git(&parent, &["commit", "-qm", "cfg"]);
        let out = common::git()
            .args(["update-index", "--assume-unchanged", "--"])
            .arg(&odd)
            .current_dir(&parent)
            .output()
            .unwrap();
        assert!(out.status.success());
        fs::write(&odd, "my local settings\n").unwrap();
        write(&parent, "root.txt", "changed\n");
        for all in [true, false] {
            let result = if all {
                ctrlgit_core::ops::discard_all(s(&parent)).map(|_| ())
            } else {
                ctrlgit_core::ops::discard_unstaged_changes(s(&parent), &[row("M", "root.txt")])
                    .map(|_| ())
            };
            let case = format!("bin {bin}, all {all}");
            assert_eq!(
                fs::read_to_string(&odd).unwrap(),
                "my local settings\n",
                "{case}: {result:?}"
            );
            assert_eq!(
                fs::read_to_string(parent.join("root.txt")).unwrap(),
                "changed\n",
                "{case}: something was discarded before the refusal: {result:?}"
            );
            assert!(
                matches!(&result, Err(AppError::Refused(m)) if m.contains("not valid UTF-8")),
                "{case}: {result:?}"
            );
        }
    }
}

/// R7: a name that is not UTF-8 among the files of a discard is refused before any file is
/// touched (it used to be refused only at the clean, once the tracked files were restored), and
/// the refusal says nothing was discarded.
#[cfg(target_os = "linux")]
#[test]
fn a_name_not_utf8_is_refused_before_anything_is_discarded() {
    use std::os::unix::ffi::OsStrExt;
    for bin in [false, true] {
        let area = Area::new("not_utf8", bin);
        let parent = area.parent();
        write(&parent, "root.txt", "an hour of work\n");
        fs::write(
            parent.join(std::ffi::OsStr::from_bytes(b"odd\xff.txt")),
            "x",
        )
        .unwrap();
        let odd = "odd\u{FFFD}.txt".to_string();
        let result =
            ctrlgit_core::ops::discard_files(s(&parent), &["root.txt".to_string(), odd.clone()]);
        assert_eq!(
            fs::read_to_string(parent.join("root.txt")).unwrap(),
            "an hour of work\n",
            "bin {bin}: {result:?}"
        );
        assert!(
            matches!(&result, Err(AppError::Refused(m)) if m.starts_with("Nothing was discarded")),
            "bin {bin}: {result:?}"
        );
        // With the bin on, *Discard all* would hand the bin a name it can't take, and git would
        // then delete the file with no copy: refused too.
        if bin {
            let result = ctrlgit_core::ops::discard_all(s(&parent)).map(|_| ());
            assert!(
                parent
                    .join(std::ffi::OsStr::from_bytes(b"odd\xff.txt"))
                    .is_file(),
                "{result:?}"
            );
            assert!(matches!(result, Err(AppError::Refused(_))), "{result:?}");
        }
    }
}

/// R9: a tracked folder holding a `.git` (`git init` run in it by mistake) is no gitlink: the
/// index says so. A discard of the folder still leaves out the file marked *Assume Unchanged*
/// in it.
#[test]
fn a_tracked_folder_with_a_dot_git_keeps_its_assume_unchanged_file() {
    for bin in [false, true] {
        let area = Area::new("tracked_dot_git", bin);
        let parent = area.parent();
        write(&parent, "lib/a.txt", "committed\n");
        write(&parent, "lib/local.cfg", "committed\n");
        git(&parent, &["add", "lib"]);
        git(&parent, &["commit", "-qm", "lib"]);
        set_assume_unchanged(s(&parent), &["lib/local.cfg".to_string()], true).unwrap();
        git(&parent.join("lib"), &["init", "-q"]);
        write(&parent, "lib/local.cfg", "my local settings\n");
        write(&parent, "lib/a.txt", "changed\n");
        let result = discard_unstaged_files(s(&parent), &["lib".to_string()]).map(|_| ());
        assert_eq!(
            fs::read_to_string(parent.join("lib/local.cfg")).unwrap(),
            "my local settings\n",
            "bin {bin}: {result:?}"
        );
        assert_eq!(
            fs::read_to_string(parent.join("lib/a.txt")).unwrap(),
            "committed\n",
            "bin {bin}: {result:?}"
        );
        assert!(parent.join("lib/.git").is_dir(), "bin {bin}");
    }
}

/// The roadmap's *Un repository rotto sotto una cartella dal nome non UTF-8* (the counter-review
/// of the merge of 2026-11-26): `u/<0xe9>/broken/` gets no `-e` of its own, since its name can't
/// be handed to git, and `git clean -fd -- u/` would delete it with its objects. Every discard
/// that would clean it, its question too, refuses before anything is touched, with the bin on and
/// off, the repository one level or more below the name; a discard of a tracked `u/` cleans
/// nothing and keeps it. Already so since the rule of the review of 2026-11-26 (phase 2).
#[cfg(target_os = "linux")]
#[test]
fn every_discard_reaching_a_broken_repository_under_a_name_not_utf8_refuses() {
    use std::os::unix::ffi::OsStrExt;
    let odd = std::ffi::OsStr::from_bytes(b"caf\xe9");
    let mut failed = Vec::new();
    for bin in [false, true] {
        for tracked_above in [false, true] {
            for depth in ["broken", "deeper/broken"] {
                for action in [
                    "question",
                    "discard_files",
                    "discard_unstaged_files",
                    "discard_all",
                ] {
                    let case = format!("bin {bin}, u/ tracked {tracked_above}, {depth}, {action}");
                    let area = Area::new("not_utf8_every", bin);
                    let parent = area.parent();
                    if tracked_above {
                        write(&parent, "u/tracked.txt", "committed\n");
                        git(&parent, &["add", "u/tracked.txt"]);
                        git(&parent, &["commit", "-qm", "u"]);
                        write(&parent, "u/tracked.txt", "changed\n");
                    }
                    let deep = parent.join("u").join(odd);
                    broken_repository(&deep, depth);
                    write(&parent, "u/plain.txt", "plain");
                    write(&parent, "root.txt", "changed\n");
                    let given = vec!["u/".to_string()];
                    let root = s(&parent);
                    let refused = |message: &str| message.contains("UTF-8");
                    // A tracked `u/` given alone is restored, its untracked files kept: no clean.
                    let cleans = !tracked_above || action == "discard_all";
                    let untouched = |parent: &Path| {
                        parent.join("u/plain.txt").exists()
                            && fs::read_to_string(parent.join("root.txt")).unwrap() == "changed\n"
                            && (!tracked_above
                                || fs::read_to_string(parent.join("u/tracked.txt")).unwrap()
                                    == "changed\n")
                    };
                    let outcome = if action == "question" {
                        let preview = ctrlgit_core::ops::working_tree_preview(
                            root,
                            &ctrlgit_core::ops::WorkingTreeAction::DiscardFiles(given.clone()),
                        );
                        match &preview {
                            Ok(p) if p.refusal.as_deref().is_some_and(refused) == cleans => None,
                            _ => Some(format!("{preview:?}")),
                        }
                    } else {
                        let result = match action {
                            "discard_files" => ctrlgit_core::ops::discard_files(root, &given),
                            "discard_unstaged_files" => {
                                discard_unstaged_files(root, &given).map(|_| ())
                            }
                            _ => discard_all(root).map(|_| ()),
                        };
                        match &result {
                            Err(AppError::Refused(m))
                                if cleans && refused(m) && untouched(&parent) =>
                            {
                                None
                            }
                            Ok(()) if !cleans && parent.join("u/plain.txt").exists() => None,
                            _ => Some(format!("{result:?}")),
                        }
                    };
                    let intact = broken_intact(&deep, depth);
                    if let Some(outcome) = outcome {
                        failed.push(format!("{case}: repository intact {intact}; {outcome}"));
                    } else if !intact {
                        failed.push(format!("{case}: the repository is gone"));
                    }
                    if anywhere_in_the_bin("plain.txt") {
                        failed.push(format!("{case}: plain.txt in the bin"));
                    }
                    drop(area);
                }
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

// --- Roadmap cleanup 2026-12-05 ------------------------------------------------------------------

/// *Discard all changes* when `HEAD` has no file (a first commit made with `--allow-empty`): the
/// reset leaves the index empty, and `git checkout -- .` refuses an empty index ("pathspec '.'
/// did not match"). It stopped there, the staged file out of the index but still on disk and the
/// untracked one left. Everything goes, as `git reset --hard` and `git clean -fd` do.
#[test]
fn discard_all_when_head_has_no_file_discards_everything() {
    for bin in [false, true] {
        let area = Area::new(if bin { "empty_head_bin" } else { "empty_head" }, bin);
        let repo = area.dir.join("repo");
        fs::create_dir_all(&repo).unwrap();
        init(&repo);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "empty"]);
        write(&repo, "staged.txt", "staged\n");
        git(&repo, &["add", "staged.txt"]);
        write(&repo, "loose.txt", "untracked\n");
        write(&repo, "dir/deep.txt", "untracked\n");

        let result = discard_all(s(&repo));

        assert!(result.is_ok(), "bin {bin}: {result:?}");
        assert_eq!(
            git(&repo, &["status", "--porcelain", "--untracked-files=all"]),
            "",
            "bin {bin}: something was left"
        );
        assert!(!repo.join("staged.txt").exists(), "bin {bin}");
        assert!(!repo.join("loose.txt").exists(), "bin {bin}");
        assert!(!repo.join("dir").exists(), "bin {bin}");
        if bin {
            assert!(anywhere_in_the_bin("staged.txt"));
            assert!(anywhere_in_the_bin("loose.txt"));
        }
    }
}

/// The same with nothing staged: only untracked files, and the empty index of an empty `HEAD`.
#[test]
fn discard_all_when_head_has_no_file_and_nothing_is_staged() {
    let area = Area::new("empty_head_untracked", false);
    let repo = area.dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    init(&repo);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "empty"]);
    write(&repo, "loose.txt", "untracked\n");

    let result = discard_all(s(&repo));

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.join("loose.txt").exists());
}

/// A discard of a folder holding a file marked *Assume Unchanged* with a staged change: the
/// staged change goes (`git diff --cached` lists nothing), the file's local content and its mark
/// stay, as *Discard all changes* does since 577b0d76.
#[test]
fn a_discard_of_a_folder_takes_back_the_staged_change_of_an_assume_unchanged_file() {
    for bin in [false, true] {
        let area = Area::new(
            if bin {
                "assumed_staged_bin"
            } else {
                "assumed_staged"
            },
            bin,
        );
        let parent = area.parent();
        write(&parent, "dir/assumed.cfg", "committed\n");
        write(&parent, "dir/other.txt", "committed\n");
        git(&parent, &["add", "dir"]);
        git(&parent, &["commit", "-qm", "dir"]);
        write(&parent, "dir/assumed.cfg", "staged\n");
        git(&parent, &["add", "dir/assumed.cfg"]);
        set_assume_unchanged(s(&parent), &["dir/assumed.cfg".to_string()], true).unwrap();
        write(&parent, "dir/assumed.cfg", "mine\n");
        write(&parent, "dir/other.txt", "changed\n");

        let result = ctrlgit_core::ops::discard_files(s(&parent), &["dir".to_string()]);

        assert!(result.is_ok(), "bin {bin}: {result:?}");
        assert_eq!(
            git(&parent, &["diff", "--cached", "--name-only"]),
            "",
            "bin {bin}: the staged change of the assume-unchanged file stayed"
        );
        assert_eq!(
            fs::read_to_string(parent.join("dir/assumed.cfg")).unwrap(),
            "mine\n",
            "bin {bin}: the assume-unchanged file was overwritten"
        );
        assert_eq!(
            git(&parent, &["ls-files", "-v", "dir/assumed.cfg"]).trim(),
            "h dir/assumed.cfg",
            "bin {bin}: the mark was lost"
        );
        assert_eq!(
            fs::read_to_string(parent.join("dir/other.txt")).unwrap(),
            "committed\n",
            "bin {bin}"
        );
    }
}

/// The same stop in a sparse checkout whose folders hold none of the commit's files (cone `c`,
/// the files only under `a/` and `b/`): after the reset every entry of the index is marked Skip
/// Worktree, and `git checkout -- .` refuses with the same "pathspec '.' did not match" (found
/// by the counter-review of 2026-12-06 with git 2.56). Everything is discarded, and the files
/// outside the sparse checkout stay as they are.
#[test]
fn discard_all_in_a_sparse_checkout_without_files_in_its_folders_discards_everything() {
    let area = Area::new("sparse_empty_cone", false);
    let repo = area.dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    init(&repo);
    write(&repo, "a/1.txt", "one\n");
    write(&repo, "b/2.txt", "two\n");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "a and b"]);
    git(&repo, &["sparse-checkout", "set", "--cone", "c"]);
    assert!(!repo.join("a").exists());
    write(&repo, "c/new.txt", "staged\n");
    git(&repo, &["add", "c/new.txt"]);
    write(&repo, "loose.txt", "untracked\n");

    let result = discard_all(s(&repo));

    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.join("c/new.txt").exists());
    assert!(!repo.join("loose.txt").exists());
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(
        git(&repo, &["ls-files", "-t"]),
        "S a/1.txt\nS b/2.txt\n",
        "the files outside the sparse checkout stay out of it"
    );
}

/// The invariant generator's class 5: a file marked Skip Worktree with local changes that
/// `other` changes. `git stash` leaves its change where it is, so the checkout refused again
/// after the stash, and putting the rest back failed (a tracked file replaced by a folder of the
/// user's files): an error, with the files in the stash. Decided (0.34 plan, phase 1c): when
/// git's refusal names such a file the stash is not made, and the refusal says how to go on.
/// With only the marked file, and beside a change the stash would take.
#[test]
fn branch_checkout_with_changes__a_skip_worktree_change_the_branch_changes_is_refused_before_the_stash()
 {
    for with_other_changes in [false, true] {
        let area = Area::new("autostash_skip_worktree", false);
        let parent = area.parent();
        write(&parent, "f.txt", "base\n");
        write(&parent, "a/b.txt", "base\n");
        git(&parent, &["add", "f.txt", "a/b.txt"]);
        git(&parent, &["commit", "-qm", "f"]);
        git(&parent, &["checkout", "-q", "-b", "other"]);
        write(&parent, "f.txt", "other\n");
        git(&parent, &["commit", "-qam", "other"]);
        git(&parent, &["checkout", "-q", "main"]);
        git(&parent, &["update-index", "--skip-worktree", "f.txt"]);
        write(&parent, "f.txt", "mine\n");
        if with_other_changes {
            // `a/b.txt` replaced by a folder with a file of the user's.
            fs::remove_file(parent.join("a/b.txt")).unwrap();
            write(&parent, "a/b.txt/notes.txt", "notes\n");
        }
        let stashes = git(&parent, &["stash", "list"]);

        let result = checkout_with_autostash(&parent);

        assert!(
            matches!(&result, Err(AppError::Refused(m))
                if m.contains("'f.txt' is marked Skip Worktree") && m.contains("Locally Ignored Files")),
            "{with_other_changes}: {result:?}"
        );
        assert_eq!(git(&parent, &["stash", "list"]), stashes, "no stash made");
        assert_eq!(head_branch(&parent), "main");
        assert_eq!(fs::read_to_string(parent.join("f.txt")).unwrap(), "mine\n");
        if with_other_changes {
            assert_eq!(
                fs::read_to_string(parent.join("a/b.txt/notes.txt")).unwrap(),
                "notes\n"
            );
        }
    }
}

/// [`branch_checkout_with_changes__a_skip_worktree_change_the_branch_changes_is_refused_before_the_stash`]
/// for *Reset Local to Here* on the branch checked out, whose `git reset --keep` refuses with
/// "Entry 'f.txt' not uptodate. Cannot merge." (the counter-review of the 0.34 plan's phase 1c).
#[test]
fn branch_reset_local_to_remote__a_skip_worktree_change_is_refused_before_the_stash() {
    let area = Area::new("reset_local_skip_worktree", false);
    let parent = area.parent();
    write(&parent, "f.txt", "base\n");
    git(&parent, &["add", "f.txt"]);
    git(&parent, &["commit", "-qm", "f"]);
    git(&parent, &["checkout", "-q", "-b", "other"]);
    write(&parent, "f.txt", "other\n");
    git(&parent, &["commit", "-qam", "other"]);
    let remote_tip = git(&parent, &["rev-parse", "HEAD"]).trim().to_string();
    git(&parent, &["checkout", "-q", "main"]);
    git(&parent, &["remote", "add", "origin", s(&parent)]);
    git(
        &parent,
        &["update-ref", "refs/remotes/origin/main", &remote_tip],
    );
    git(
        &parent,
        &["branch", "-q", "--set-upstream-to=origin/main", "main"],
    );
    git(&parent, &["update-index", "--skip-worktree", "f.txt"]);
    write(&parent, "f.txt", "mine\n");
    let head = git(&parent, &["rev-parse", "HEAD"]);
    let stashes = git(&parent, &["stash", "list"]);

    let result = ctrlgit_core::ops::checkout_with_autostash(s(&parent), "origin/main", || {
        ctrlgit_core::ops::reset_branch_to_remote(s(&parent), "origin/main")
    });

    assert!(
        matches!(&result, Err(AppError::Refused(m)) if m.contains("'f.txt' is marked Skip Worktree")),
        "{result:?}"
    );
    assert_eq!(git(&parent, &["stash", "list"]), stashes, "no stash made");
    assert_eq!(git(&parent, &["rev-parse", "HEAD"]), head, "not moved");
    assert_eq!(fs::read_to_string(parent.join("f.txt")).unwrap(), "mine\n");
}

/// [`branch_reset_local_to_remote__a_skip_worktree_change_is_refused_before_the_stash`] when git
/// names first another file: `git reset --keep` stops at `a.txt` and never names the marked
/// `b.txt`, which would refuse it again after the stash (the second counter-review of phase 1c).
#[test]
fn branch_reset_local_to_remote__a_skip_worktree_change_git_does_not_name_is_refused_too() {
    let area = Area::new("reset_local_skip_worktree_unnamed", false);
    let parent = area.parent();
    write(&parent, "a.txt", "base\n");
    write(&parent, "b.txt", "base\n");
    write(&parent, "c.txt", "base\n");
    git(&parent, &["add", "-A"]);
    git(&parent, &["commit", "-qm", "base"]);
    git(&parent, &["checkout", "-q", "-b", "other"]);
    write(&parent, "a.txt", "other\n");
    write(&parent, "b.txt", "other\n");
    write(&parent, "c.txt", "other\n");
    git(&parent, &["commit", "-qam", "other"]);
    let remote_tip = git(&parent, &["rev-parse", "HEAD"]).trim().to_string();
    git(&parent, &["checkout", "-q", "main"]);
    git(&parent, &["remote", "add", "origin", s(&parent)]);
    git(
        &parent,
        &["update-ref", "refs/remotes/origin/main", &remote_tip],
    );
    git(
        &parent,
        &["branch", "-q", "--set-upstream-to=origin/main", "main"],
    );
    // `c.txt` marked and unchanged: the reset writes it, no refusal of its own.
    git(
        &parent,
        &["update-index", "--skip-worktree", "b.txt", "c.txt"],
    );
    write(&parent, "a.txt", "mine\n");
    write(&parent, "b.txt", "mine\n");
    let stashes = git(&parent, &["stash", "list"]);

    let result = ctrlgit_core::ops::checkout_with_autostash(s(&parent), "origin/main", || {
        ctrlgit_core::ops::reset_branch_to_remote(s(&parent), "origin/main")
    });

    assert!(
        matches!(&result, Err(AppError::Refused(m))
            if m.contains("'b.txt' is marked Skip Worktree") && !m.contains("'c.txt'")),
        "{result:?}"
    );
    assert_eq!(git(&parent, &["stash", "list"]), stashes, "no stash made");
    assert_eq!(fs::read_to_string(parent.join("a.txt")).unwrap(), "mine\n");
    assert_eq!(fs::read_to_string(parent.join("b.txt")).unwrap(), "mine\n");
}

/// A checkout with a local change the branch changes, in a sparse checkout with thousands of
/// files outside its cone (each marked Skip Worktree): the files git's refusal does not name are
/// read in one `git diff` of the two commits, not one per few hundred names, which started
/// hundreds of processes in a large repository (review of the 0.34, I11). The checkout goes
/// through, the change kept.
#[test]
fn branch_checkout_with_changes__a_large_sparse_checkout_reads_the_branch_in_one_diff() {
    // `in` too: a branch named as a folder of the tree, which git took for a path without `--`.
    for branch in ["other", "in"] {
        let area = Area::new("autostash_large_sparse", false);
        let parent = area.parent();
        write(&parent, "in/f.txt", "1\n2\n3\n4\n5\n");
        for n in 0..2000 {
            write(&parent, &format!("out/file-{n:04}.txt"), "out\n");
        }
        git(&parent, &["add", "-A"]);
        git(&parent, &["commit", "-qm", "base"]);
        git(&parent, &["checkout", "-q", "-b", branch]);
        write(&parent, "in/f.txt", "one\n2\n3\n4\n5\n");
        write(&parent, "out/file-0007.txt", "other\n");
        git(&parent, &["commit", "-qam", "other"]);
        git(&parent, &["checkout", "-q", "main"]);
        git(&parent, &["sparse-checkout", "set", "--cone", "in"]);
        assert!(!parent.join("out").exists(), "outside the cone");
        write(&parent, "in/f.txt", "1\n2\n3\n4\nfive\n");
        ctrlgit_core::clear_git_command_log();

        let result = checkout_branch_with_autostash(&parent, branch);

        let root = s(&parent).to_string();
        let diffs: Vec<_> = ctrlgit_core::get_git_command_log()
            .into_iter()
            .filter(|entry| {
                entry.repo_path == root
                    && entry.command.contains("diff --name-only")
                    && entry.command.contains(&format!("HEAD {branch}"))
            })
            .collect();
        assert!(result.is_ok(), "{branch}: {result:?}");
        assert_eq!(diffs.len(), 1, "{branch}: one diff of the two commits");
        assert!(diffs[0].success, "{branch}: {}", diffs[0].stderr);
        assert_eq!(head_branch(&parent), branch);
        assert_eq!(
            fs::read_to_string(parent.join("in/f.txt")).unwrap(),
            "one\n2\n3\n4\nfive\n",
            "{branch}: the change put back"
        );
    }
}
