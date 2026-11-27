//! Exploratory tests of review 2026-11-26, area 1 (discard, stage and nested repositories).
//! Each test sets the bin on or off itself; the bin is a global, so the tests of this binary
//! take one lock and run one at a time.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{
    discard_all, discard_unstaged_changes, discard_unstaged_files, stage_all_keeping,
    stage_files_keeping,
};
use ctrlgit_core::types::FileChange;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
            "ctrlgit_area1_{name}_{}_{nanos}_{}",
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
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    }
}

fn init(repo: &Path) {
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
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
    fs::write(dir.join("work.txt"), "work").expect("write a file of its own");
}

fn broken_intact(parent: &Path, path: &str) -> bool {
    let dir = parent.join(path);
    dir.join(".git/objects/aa/object").is_file() && dir.join("work.txt").is_file()
}

// ---------------------------------------------------------------------------------------------
// A1. A file marked assume-unchanged (CtrlGit's *Assume Unchanged*, listed under Locally
// ignored files) loses its local changes with *Discard All Unstaged* and the graph's *Discard
// all*: `git restore -- .` and `git checkout -- .` overwrite it (`ie_match_stat` with
// `CE_MATCH_IGNORE_VALID`), while `git status` and `git diff` never list it, so the list does
// not show it and the bin does not get it.
// ---------------------------------------------------------------------------------------------

#[test]
fn a1_discard_all_unstaged_keeps_an_assume_unchanged_file() {
    let area = Area::new("assume_unstaged", true);
    let parent = area.parent();
    write(&parent, "local.cfg", "committed\n");
    git(&parent, &["add", "local.cfg"]);
    git(&parent, &["commit", "-qm", "cfg"]);
    ctrlgit_core::ops::set_assume_unchanged(s(&parent), &["local.cfg".to_string()], true)
        .expect("assume unchanged");
    write(&parent, "local.cfg", "my local settings\n");
    write(&parent, "root.txt", "changed\n");
    // The list shows root.txt only.
    let listed = git(&parent, &["status", "--porcelain"]);
    assert_eq!(listed.trim(), "M root.txt");

    let result = discard_unstaged_changes(s(&parent), &[row("M", "root.txt")]);

    assert!(result.is_ok(), "{result:?}");
    let kept = fs::read_to_string(parent.join("local.cfg")).unwrap();
    let in_bin = anywhere_in_the_bin("local.cfg");
    assert_eq!(
        kept, "my local settings\n",
        "the assume-unchanged file was overwritten (in the bin: {in_bin})"
    );
}

#[test]
fn a1_discard_all_keeps_an_assume_unchanged_file() {
    let area = Area::new("assume_all", true);
    let parent = area.parent();
    write(&parent, "local.cfg", "committed\n");
    git(&parent, &["add", "local.cfg"]);
    git(&parent, &["commit", "-qm", "cfg"]);
    ctrlgit_core::ops::set_assume_unchanged(s(&parent), &["local.cfg".to_string()], true)
        .expect("assume unchanged");
    write(&parent, "local.cfg", "my local settings\n");
    write(&parent, "root.txt", "changed\n");

    let result = discard_all(s(&parent));

    assert!(result.is_ok(), "{result:?}");
    let kept = fs::read_to_string(parent.join("local.cfg")).unwrap();
    let in_bin = anywhere_in_the_bin("local.cfg");
    assert_eq!(
        kept, "my local settings\n",
        "the assume-unchanged file was overwritten (in the bin: {in_bin})"
    );
}

// ---------------------------------------------------------------------------------------------
// Roadmap entries, checked again.
// ---------------------------------------------------------------------------------------------

/// "*Discard all changes* e i file in stage di un repository rotto".
#[test]
fn roadmap_discard_all_with_staged_files_of_a_broken_repository() {
    let area = Area::new("broken_staged", false);
    let parent = area.parent();
    broken_repository(&parent, "half/");
    git(&parent, &["add", "-A"]);
    let staged = git(&parent, &["diff", "--cached", "--name-only"]);
    assert_eq!(staged.trim(), "half/work.txt");

    let result = discard_all(s(&parent));
    eprintln!("discard_all: {result:?}");
    assert!(broken_intact(&parent, "half"), "the broken repository went");
    let staged = git(&parent, &["diff", "--cached", "--name-only"]);
    assert_eq!(staged.trim(), "", "still staged");
    // The reset took the staged file out of the index: something was discarded.
    match result {
        Err(AppError::Refused(message)) => panic!("said nothing was discarded: {message}"),
        other => eprintln!("{other:?}"),
    }
}

/// "*Discard all* in un repository il cui HEAD non ha file".
#[test]
fn roadmap_discard_all_with_a_head_without_files() {
    let area = Area::new("empty_head", false);
    let repo = area.dir.join("empty");
    fs::create_dir_all(&repo).unwrap();
    init(&repo);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "empty"]);
    write(&repo, "new.txt", "new");

    let result = discard_all(s(&repo));
    assert!(result.is_ok(), "{result:?}");
    assert!(!repo.join("new.txt").exists(), "the untracked file stayed");
}

/// "Un repository rotto sotto una cartella dal nome non UTF-8 si perde con il discard".
#[cfg(unix)]
#[test]
fn roadmap_a_broken_repository_under_a_folder_not_utf8_stays() {
    use std::os::unix::ffi::OsStrExt;
    let area = Area::new("not_utf8", false);
    let parent = area.parent();
    let odd = parent.join("u").join(std::ffi::OsStr::from_bytes(b"\xff"));
    fs::create_dir_all(&odd).unwrap();
    broken_repository(&odd, "broken");
    write(&parent, "u/plain.txt", "plain");

    let result = discard_unstaged_files(s(&parent), &["u/".to_string()]);
    eprintln!("{result:?}");
    assert!(
        odd.join("broken/.git/objects/aa/object").is_file(),
        "the broken repository under the folder not UTF-8 went"
    );
}

// ---------------------------------------------------------------------------------------------
// Broken repositories of other shapes.
// ---------------------------------------------------------------------------------------------

/// A linked worktree whose record in the main repository was pruned (its `.git` file names a
/// folder that is gone): git does not open it, so `git clean -fd` deletes it.
#[test]
fn a_worktree_whose_record_was_pruned_stays_and_is_named() {
    let area = Area::new("pruned_worktree", false);
    let parent = area.parent();
    let main = area.dir.join("main");
    fs::create_dir_all(&main).unwrap();
    init(&main);
    write(&main, "m.txt", "m");
    git(&main, &["add", "."]);
    git(&main, &["commit", "-qm", "m"]);
    let worktree = parent.join("tools/wt");
    git(&main, &["worktree", "add", "-q", "-b", "wt", s(&worktree)]);
    write(&parent, "tools/wt/unsaved.txt", "work in progress");
    // The record goes (as `git worktree prune` after the folder seemed gone).
    fs::remove_dir_all(main.join(".git/worktrees/wt")).unwrap();
    write(&parent, "tools/other.txt", "other");

    let result = discard_unstaged_files(s(&parent), &["tools/".to_string()]);
    eprintln!("{result:?}");
    assert!(
        worktree.join("unsaved.txt").is_file(),
        "the worktree's work went"
    );
    assert!(!parent.join("tools/other.txt").exists());
    let message = format!("{result:?}");
    assert!(message.contains("tools/wt/"), "not named: {message}");
}

/// With the bin on, a broken repository in an untracked folder: nothing of it goes to the bin
/// and it stays; the rest goes.
#[test]
fn a_broken_repository_stays_out_of_the_bin_with_discard_all_unstaged() {
    let area = Area::new("broken_bin", true);
    let parent = area.parent();
    broken_repository(&parent, "tools/half");
    write(&parent, "tools/other-a1.txt", "other");
    write(&parent, "root.txt", "changed\n");

    let result = discard_unstaged_changes(
        s(&parent),
        &[
            row("M", "root.txt"),
            row("?", "tools/half/work.txt"),
            row("?", "tools/other-a1.txt"),
        ],
    );
    eprintln!("{result:?}");
    assert!(broken_intact(&parent, "tools/half"));
    assert!(!anywhere_in_the_bin("work.txt"));
    assert!(!anywhere_in_the_bin("object"));
    assert!(!parent.join("tools/other-a1.txt").exists());
    assert!(matches!(result, Err(AppError::PartlyDone(_))), "{result:?}");
}

// ---------------------------------------------------------------------------------------------
// Stage with exclusions past the command line, and names that are patterns.
// ---------------------------------------------------------------------------------------------

#[test]
fn stage_of_many_files_and_a_folder_with_a_kept_path_goes_through_stdin() {
    let area = Area::new("stage_stdin", false);
    let parent = area.parent();
    let mut paths = Vec::new();
    for i in 0..1500 {
        let name = format!("many/a-rather-long-file-name-to-fill-the-line-{i:05}.txt");
        write(&parent, &name, "x");
        paths.push(name);
    }
    write(&parent, "dir [1]/keep me/file.txt", "kept");
    write(&parent, "dir [1]/staged.txt", "staged");
    paths.push("dir [1]/".to_string());

    let refused =
        stage_files_keeping(s(&parent), &paths, &["dir [1]/keep me".to_string()]).expect("staged");
    assert!(refused.is_empty());
    let staged = git(&parent, &["diff", "--cached", "--name-only", "-z"]);
    let staged: Vec<&str> = staged.split('\0').filter(|p| !p.is_empty()).collect();
    assert_eq!(staged.len(), 1501, "{:?}", &staged[..3.min(staged.len())]);
    assert!(staged.contains(&"dir [1]/staged.txt"));
    assert!(!staged.contains(&"dir [1]/keep me/file.txt"));
}

#[test]
fn stage_all_keeping_a_path_with_pattern_characters() {
    let area = Area::new("stage_all_kept", false);
    let parent = area.parent();
    write(&parent, "lib*/inner.txt", "kept");
    write(&parent, "libx/inner.txt", "staged");
    let refused = stage_all_keeping(s(&parent), &["lib*".to_string()]).expect("staged");
    assert!(refused.is_empty());
    let staged = git(&parent, &["diff", "--cached", "--name-only"]);
    assert_eq!(staged.trim(), "libx/inner.txt");
}

// ---------------------------------------------------------------------------------------------
// Probes.
// ---------------------------------------------------------------------------------------------

#[test]
fn probe_status_of_a_broken_repository() {
    let area = Area::new("probe_status", false);
    let parent = area.parent();
    broken_repository(&parent, "half");
    broken_repository(&parent, "deep/er/half");
    ctrlgit_core::git::inproc::set_enabled(true);
    let inproc = ctrlgit_core::repo::working_status(s(&parent)).unwrap();
    ctrlgit_core::git::inproc::set_enabled(false);
    let cli = ctrlgit_core::repo::working_status(s(&parent)).unwrap();
    eprintln!("inproc: {inproc:?}\ncli: {cli:?}");
    assert_eq!(inproc, cli);
}

/// A bare repository in an untracked folder (`git init --bare remote.git`, a local remote): it
/// has no `.git`, so `git clean -fd` deletes it with its history, and the discard says nothing.
#[test]
fn probe_a_bare_repository_in_an_untracked_folder() {
    let area = Area::new("bare", false);
    let parent = area.parent();
    fs::create_dir_all(parent.join("remotes")).unwrap();
    git(&parent.join("remotes"), &["init", "-q", "--bare", "origin.git"]);
    git(&parent, &["push", "-q", "remotes/origin.git", "main"]);
    let result = discard_all(s(&parent));
    eprintln!("{result:?}");
    assert!(
        parent.join("remotes/origin.git/HEAD").is_file(),
        "the bare repository went: {result:?}"
    );
}

/// A file added with `git add -f` that `.gitignore` ignores: Discard all leaves it with the bin
/// off (`git clean -fd` keeps ignored files, and `added` is empty for `.`), moves it to the bin
/// with the bin on.
#[test]
fn probe_discard_all_of_a_staged_ignored_file_bin_off() {
    let area = Area::new("staged_ignored", false);
    let parent = area.parent();
    write(&parent, ".gitignore", "*.env\n");
    git(&parent, &["add", ".gitignore"]);
    git(&parent, &["commit", "-qm", "ignore"]);
    write(&parent, "secret.env", "secret");
    git(&parent, &["add", "-f", "secret.env"]);
    let result = discard_all(s(&parent));
    eprintln!("{result:?}");
    assert!(
        !parent.join("secret.env").exists(),
        "the staged ignored file stayed with the bin off"
    );
}

#[test]
fn probe_discard_all_of_a_staged_ignored_file_bin_on() {
    let area = Area::new("staged_ignored_bin", true);
    let parent = area.parent();
    write(&parent, ".gitignore", "*.env\n");
    git(&parent, &["add", ".gitignore"]);
    git(&parent, &["commit", "-qm", "ignore"]);
    write(&parent, "secret-a1.env", "secret");
    git(&parent, &["add", "-f", "secret-a1.env"]);
    let result = discard_all(s(&parent));
    eprintln!("{result:?}");
    eprintln!(
        "exists: {} in bin: {}",
        parent.join("secret-a1.env").exists(),
        anywhere_in_the_bin("secret-a1.env")
    );
}

/// "(in the Trash)" when nothing went there: a deleted file restored, a repository kept.
#[test]
fn probe_partly_done_says_in_the_bin_when_nothing_went_there() {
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
    eprintln!("{result:?}");
    assert!(parent.join("root.txt").is_file());
    let message = format!("{result:?}");
    assert!(
        !message.contains("(in the"),
        "says the bin got something: {message}"
    );
}

/// The walk of `broken_repositories` goes into the ignored folders of an untracked folder
/// (`git clean -fd` never does): one `read_dir` per folder, at each discard that cleans.
#[test]
fn probe_cost_of_the_walk_through_an_ignored_folder() {
    let area = Area::new("walk_cost", false);
    let parent = area.parent();
    write(&parent, ".gitignore", "node_modules/\n");
    git(&parent, &["add", ".gitignore"]);
    git(&parent, &["commit", "-qm", "ignore"]);
    for a in 0..100 {
        for b in 0..100 {
            fs::create_dir_all(parent.join(format!("app/node_modules/p{a}/d{b}"))).unwrap();
        }
    }
    write(&parent, "app/main.js", "main");
    // A broken repository in the ignored folder, which git clean never reaches.
    broken_repository(&parent, "app/node_modules/p0/d0/gitdep");
    write(&parent, "root.txt", "changed\n");
    let started = std::time::Instant::now();
    let result = discard_unstaged_changes(
        s(&parent),
        &[row("M", "root.txt"), row("?", "app/main.js")],
    );
    eprintln!("took {:?}: {result:?}", started.elapsed());
    assert!(!parent.join("app/main.js").exists());
    let message = format!("{result:?}");
    assert!(
        !message.contains("node_modules"),
        "names a folder git clean never reaches: {message}"
    );
}

/// Roadmap "Repository embedded …": `discard_files` (to HEAD) of an embedded repository staged at
/// another commit takes the staged commit back and says nothing was discarded.
#[test]
fn roadmap_discard_files_of_a_staged_embedded_repository() {
    let area = Area::new("embedded_staged", false);
    let parent = area.parent();
    let emb = parent.join("emb");
    fs::create_dir_all(&emb).unwrap();
    init(&emb);
    write(&emb, "a", "1");
    git(&emb, &["add", "a"]);
    git(&emb, &["commit", "-qm", "1"]);
    git(&parent, &["add", "emb"]);
    git(&parent, &["commit", "-qm", "emb"]);
    write(&emb, "a", "2");
    git(&emb, &["commit", "-qam", "2"]);
    git(&parent, &["add", "emb"]);
    let staged = git(&parent, &["diff", "--cached", "--name-only"]);
    assert_eq!(staged.trim(), "emb");
    let result = ctrlgit_core::ops::discard_files(s(&parent), &["emb".to_string()]);
    let staged = git(&parent, &["diff", "--cached", "--name-only"]);
    eprintln!("{result:?}; staged after: {staged:?}");
}

/// The bin takes some files, then refuses one: the discard says it stopped before git ran, as
/// if every file were where it was, while the first went to the bin (restore.rs says it since
/// the plan after review 2026-11-25; the discards do not).
#[cfg(unix)]
#[test]
fn bin_refusing_halfway_says_which_files_it_took() {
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
    eprintln!("{message}");
    let first_gone = !parent.join("a-first.txt").exists();
    assert!(
        !first_gone || message.contains("a-first.txt"),
        "a-first.txt went to the bin, and the error does not say so: {message}"
    );
}
