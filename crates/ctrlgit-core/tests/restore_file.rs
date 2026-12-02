//! A file restored as a revision has it, as `git checkout <rev> -- <path>` leaves it, and a
//! version of a file saved elsewhere through the filters of a checkout.

mod common;

use ctrlgit_core::ops::{
    RestoredFile, RestoredFiles, restore_file_from, restore_files_from, save_file_at_revision,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// Held while the process-wide *move discarded files to the bin* flag matters: on, a restore
/// also asks git which files hold work, one process more than a test that counts them expects.
static BIN_FLAG: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The flag, held: off when taken and off again when let go, so a test that turns it on (or
/// fails with it on) never leaves it on for the next one.
struct BinFlag {
    _held: std::sync::MutexGuard<'static, ()>,
}

impl Drop for BinFlag {
    fn drop(&mut self) {
        ctrlgit_core::trash::set_discard_to_trash(false);
    }
}

fn bin_flag() -> BinFlag {
    let held = BIN_FLAG
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    BinFlag { _held: held }
}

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

struct Repo(PathBuf, BinInUse);

impl Repo {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_restore_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        let bin = BinInUse::new();
        fs::create_dir_all(&path).unwrap();
        let repo = Self(path, bin);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit"]);
        repo.git(&["config", "user.email", "ctrlgit@example.invalid"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).to_string()
    }

    fn write(&self, path: &str, content: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }

    fn status(&self) -> String {
        self.git(&["status", "--porcelain"])
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_restored_file_is_staged_and_written_as_git_checkout_leaves_it() {
    let repo = Repo::new("checkout");
    repo.write("notes.txt", "first\n");
    repo.write("other.txt", "kept\n");
    let first = repo.commit("first");
    repo.write("notes.txt", "second\n");
    repo.commit("second");
    // Uncommitted work elsewhere is left alone.
    repo.write("other.txt", "still mine\n");

    let restored = restore_file_from(repo.root(), &first, "notes.txt", false).unwrap();

    assert_eq!(restored, RestoredFile::Written);
    assert_eq!(repo.read("notes.txt"), "first\n");
    assert_eq!(repo.git(&["show", ":notes.txt"]), "first\n");
    assert_eq!(repo.status(), "M  notes.txt\n M other.txt\n");

    // The same as git's own: undo it and let git do it.
    repo.git(&["checkout", "HEAD", "--", "notes.txt"]);
    repo.git(&["checkout", &first, "--", "notes.txt"]);
    assert_eq!(repo.read("notes.txt"), "first\n");
    assert_eq!(repo.status(), "M  notes.txt\n M other.txt\n");
}

#[test]
fn what_the_file_had_uncommitted_is_replaced_staged_or_not() {
    let repo = Repo::new("replaced");
    repo.write("a.txt", "one\n");
    let first = repo.commit("first");
    repo.write("a.txt", "two\n");
    repo.commit("second");
    repo.write("a.txt", "staged\n");
    repo.git(&["add", "a.txt"]);
    repo.write("a.txt", "staged and more\n");

    restore_file_from(repo.root(), &first, "a.txt", false).unwrap();

    assert_eq!(repo.read("a.txt"), "one\n");
    assert_eq!(repo.git(&["show", ":a.txt"]), "one\n");
    assert_eq!(repo.status(), "M  a.txt\n");
}

#[test]
fn a_path_the_revision_lacks_is_refused_unless_removing_it_is_asked() {
    let repo = Repo::new("absent");
    repo.write("base.txt", "base\n");
    let before = repo.commit("base");
    repo.write("added.txt", "new\n");
    repo.commit("adds a file");

    let error = restore_file_from(repo.root(), &before, "added.txt", false).unwrap_err();
    assert!(
        error.to_string().contains("has no file 'added.txt'"),
        "{error}"
    );
    assert_eq!(repo.read("added.txt"), "new\n");
    assert_eq!(repo.status(), "");

    // The version before the commit that added it: no file.
    let restored = restore_file_from(repo.root(), &before, "added.txt", true).unwrap();
    assert_eq!(restored, RestoredFile::Removed);
    assert!(!repo.0.join("added.txt").exists());
    assert_eq!(repo.status(), "D  added.txt\n");
}

#[test]
fn a_file_in_conflict_is_refused_and_left_as_it_is() {
    let repo = Repo::new("conflict");
    repo.write("c.txt", "base\n");
    let base = repo.commit("base");
    repo.git(&["checkout", "-q", "-b", "other"]);
    repo.write("c.txt", "theirs\n");
    repo.commit("theirs");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("c.txt", "ours\n");
    repo.commit("ours");
    let merge = common::git()
        .args(["merge", "other"])
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge must conflict");
    let conflicted = repo.read("c.txt");

    let error = restore_file_from(repo.root(), &base, "c.txt", false).unwrap_err();

    assert!(error.to_string().contains("is in conflict"), "{error}");
    assert_eq!(repo.read("c.txt"), conflicted);
    assert_eq!(repo.status(), "UU c.txt\n");
}

#[test]
fn folders_option_like_revisions_and_unknown_revisions_are_refused() {
    let repo = Repo::new("refusals");
    repo.write("dir/inside.txt", "x\n");
    let head = repo.commit("dir");

    let folder = restore_file_from(repo.root(), &head, "dir", false).unwrap_err();
    assert!(folder.to_string().contains("is a folder"), "{folder}");
    let option = restore_file_from(repo.root(), "--orphan", "dir/inside.txt", false).unwrap_err();
    assert!(option.to_string().contains("option"), "{option}");
    assert!(restore_file_from(repo.root(), "no-such-branch", "dir/inside.txt", false).is_err());
    assert_eq!(repo.status(), "");
}

#[test]
fn a_name_with_pattern_characters_restores_that_file_alone() {
    let repo = Repo::new("literal");
    repo.write("a[b].txt", "star one\n");
    repo.write("ab.txt", "plain one\n");
    let first = repo.commit("first");
    repo.write("a[b].txt", "star two\n");
    repo.write("ab.txt", "plain two\n");
    repo.commit("second");
    repo.write("ab.txt", "plain, not committed\n");

    restore_file_from(repo.root(), &first, "a[b].txt", false).unwrap();

    assert_eq!(repo.read("a[b].txt"), "star one\n");
    assert_eq!(repo.read("ab.txt"), "plain, not committed\n");
}

#[test]
fn a_file_is_restored_from_a_branch() {
    let repo = Repo::new("branch");
    repo.write("shared.txt", "main\n");
    repo.commit("main");
    repo.git(&["checkout", "-q", "-b", "topic"]);
    repo.write("shared.txt", "topic\n");
    repo.commit("topic");
    repo.git(&["checkout", "-q", "main"]);

    restore_file_from(repo.root(), "topic", "shared.txt", false).unwrap();

    assert_eq!(repo.read("shared.txt"), "topic\n");
    assert_eq!(repo.status(), "M  shared.txt\n");
}

#[cfg(unix)]
#[test]
fn the_mode_comes_back_with_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new("mode");
    repo.write("run.sh", "#!/bin/sh\n");
    fs::set_permissions(repo.0.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    let executable = repo.commit("executable");
    fs::set_permissions(repo.0.join("run.sh"), fs::Permissions::from_mode(0o644)).unwrap();
    repo.commit("not executable");

    restore_file_from(repo.root(), &executable, "run.sh", false).unwrap();

    let mode = fs::metadata(repo.0.join("run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111);
}

#[test]
fn a_saved_version_goes_through_the_filters_and_changes_nothing_here() {
    let repo = Repo::new("save");
    repo.write(".gitattributes", "*.txt text eol=crlf\n");
    repo.write("lines.txt", "one\ntwo\n");
    let first = repo.commit("first");
    repo.write("lines.txt", "three\n");
    repo.commit("second");
    let out = repo.0.join("saved-copy.bin");

    save_file_at_revision(repo.root(), &first, "lines.txt", &out).unwrap();

    // Committed with LF, written with CRLF as a checkout writes it.
    assert_eq!(fs::read(&out).unwrap(), b"one\r\ntwo\r\n");
    fs::remove_file(&out).unwrap();
    assert_eq!(repo.status(), "");

    let missing = save_file_at_revision(repo.root(), &first, "none.txt", &out).unwrap_err();
    assert!(missing.to_string().contains("has no file"), "{missing}");
    assert!(!out.exists());
}

#[test]
fn a_saved_version_of_a_path_with_spaces_and_accents() {
    let repo = Repo::new("names");
    repo.write("dir with space/café.txt", "première\n");
    let first = repo.commit("first");
    let out: &Path = &repo.0.join("out.txt");

    save_file_at_revision(repo.root(), &first, "dir with space/café.txt", out).unwrap();

    assert_eq!(fs::read_to_string(out).unwrap(), "première\n");
}

/// Many files at once, as a commit has them: written, removed when the commit lacks them, and
/// as `git checkout <rev> -- <paths>` leaves them, in a few git processes.
#[test]
fn many_files_are_restored_as_a_revision_has_them_in_a_few_processes() {
    let repo = Repo::new("many");
    repo.write("src/a.txt", "a1\n");
    repo.write("src/b.txt", "b1\n");
    repo.write("src/old name.txt", "old\n");
    let first = repo.commit("first");
    repo.write("src/a.txt", "a2\n");
    repo.write("src/b.txt", "b2\n");
    repo.write("src/added.txt", "added\n");
    repo.git(&["mv", "src/old name.txt", "src/new name.txt"]);
    repo.commit("second");
    repo.write("src/b.txt", "b uncommitted\n");

    let paths: Vec<String> = [
        "src/a.txt",
        "src/b.txt",
        "src/added.txt",
        "src/old name.txt",
        "src/new name.txt",
        "src/never.txt",
    ]
    .iter()
    .map(|p| p.to_string())
    .collect();
    let _bin_flag = bin_flag();
    ctrlgit_core::clear_git_command_log();
    let done = restore_files_from(repo.root(), &first, &paths, true).unwrap();
    let runs = ctrlgit_core::get_git_command_log()
        .iter()
        .filter(|e| e.repo_path.contains("ctrlgit_restore_many"))
        .count();
    assert!(runs <= 5, "a few processes, not two per file: {runs}");
    assert_eq!(
        done,
        RestoredFiles {
            written: vec![
                "src/a.txt".into(),
                "src/b.txt".into(),
                "src/old name.txt".into()
            ],
            removed: vec!["src/added.txt".into(), "src/new name.txt".into()],
            binned: false,
        },
        "src/never.txt is in neither: nothing to do"
    );
    assert_eq!(repo.read("src/a.txt"), "a1\n");
    assert_eq!(
        repo.read("src/b.txt"),
        "b1\n",
        "uncommitted changes replaced"
    );
    assert_eq!(repo.read("src/old name.txt"), "old\n");
    assert!(!repo.0.join("src/added.txt").exists());
    assert!(!repo.0.join("src/new name.txt").exists());
    // Staged as restored, as `git checkout <rev> -- <paths>` leaves them.
    let staged = repo.git(&["diff", "--cached", "--name-status", "HEAD"]);
    for line in ["M\tsrc/a.txt", "M\tsrc/b.txt", "D\tsrc/added.txt"] {
        assert!(staged.contains(line), "{line} in {staged}");
    }
    assert!(
        repo.git(&["diff", "--name-only"]).is_empty(),
        "nothing unstaged"
    );
}

#[test]
fn a_restore_of_many_files_refuses_what_it_cannot_do_and_changes_nothing() {
    let repo = Repo::new("many_refused");
    repo.write("a.txt", "a1\n");
    repo.write("dir/x.txt", "x\n");
    let first = repo.commit("first");
    repo.write("a.txt", "a2\n");
    repo.write("b.txt", "b\n");
    repo.commit("second");

    // A file the revision lacks, without removing: refused.
    let err = restore_files_from(
        repo.root(),
        &first,
        &["a.txt".into(), "b.txt".into()],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("has no file 'b.txt'"), "{err}");
    assert_eq!(repo.read("a.txt"), "a2\n", "nothing changed");
    // A folder: refused.
    let err = restore_files_from(repo.root(), &first, &["a.txt".into(), "dir".into()], true)
        .unwrap_err()
        .to_string();
    assert!(err.contains("is a folder"), "{err}");
    assert_eq!(repo.read("a.txt"), "a2\n", "nothing changed");
    assert!(repo.status().is_empty());
    // A revision that reads as an option.
    assert!(restore_files_from(repo.root(), "--orphan", &["a.txt".into()], true).is_err());
    // Nothing to restore: nothing runs.
    assert_eq!(
        restore_files_from(repo.root(), &first, &[], true).unwrap(),
        RestoredFiles::default()
    );
}

/// A file the status never shows, an ignored `.env` once committed: git says it holds work no
/// commit has, and with the bin on a restore puts it there before replacing it.
#[test]
fn an_ignored_file_is_work_a_restore_asks_about_and_bins() {
    let _bin_flag = bin_flag();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_restore_ignored_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let out = common::git()
            .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    run(&["init", "-q", "-b", "main"]);
    // The restore runs git without `-c`: a user's `core.autocrlf=true` (Windows) would check
    // the file out with CRLF.
    run(&["config", "core.autocrlf", "false"]);
    std::fs::write(dir.join("restore-e1.env"), "SECRET=old\n").unwrap();
    run(&["add", "-A"]);
    run(&["commit", "-qm", "add env"]);
    let old = run(&["rev-parse", "HEAD"]);
    run(&["rm", "-q", "--cached", "restore-e1.env"]);
    std::fs::write(dir.join(".gitignore"), "*.env\n").unwrap();
    run(&["add", ".gitignore"]);
    run(&["commit", "-qm", "ignore env"]);
    std::fs::write(dir.join("restore-e1.env"), "SECRET=mine\n").unwrap();
    std::fs::write(dir.join("clean-e2.txt"), "x\n").unwrap();
    run(&["add", "clean-e2.txt"]);
    run(&["commit", "-qm", "clean"]);
    let root = dir.to_str().unwrap();

    assert_eq!(
        ctrlgit_core::ops::uncommitted_paths(
            root,
            &["restore-e1.env".to_string(), "clean-e2.txt".to_string()]
        )
        .unwrap(),
        ["restore-e1.env"],
        "the ignored file holds work, the committed one does not"
    );
    ctrlgit_core::ops::restore_file_from(root, &old, "restore-e1.env", false).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("restore-e1.env")).unwrap(),
        "SECRET=old\n"
    );
    let binned: Vec<String> = std::fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|op| std::fs::read_dir(op.path()).into_iter().flatten().flatten())
        .filter(|item| {
            item.file_name()
                .to_string_lossy()
                .ends_with("-restore-e1.env")
        })
        .map(|item| std::fs::read_to_string(item.path()).unwrap_or_default())
        .collect();
    assert_eq!(
        binned,
        ["SECRET=mine\n"],
        "the local version went to the bin"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review 2026-11-18, A1: an old commit has a file `x`, the working tree an untracked folder
/// `x/` with work in it. Restoring `x` replaces the folder with the file: the files in it count
/// as work no commit holds, so the restore asks, and with the bin on they go there first.
#[test]
fn a_restore_over_an_untracked_folder_asks_and_bins_its_files() {
    let _bin_flag = bin_flag();
    let repo = Repo::new("over_folder");
    repo.write("x", "old\n");
    let first = repo.commit("one");
    repo.git(&["rm", "-q", "x"]);
    repo.commit("two");
    repo.write("x/work-f1.txt", "precious\n");

    assert_eq!(
        ctrlgit_core::ops::uncommitted_paths(repo.root(), &["x".to_string()]).unwrap(),
        ["x/work-f1.txt"]
    );
    ctrlgit_core::trash::set_discard_to_trash(true);
    restore_file_from(repo.root(), &first, "x", false).expect("restore");
    assert_eq!(repo.read("x"), "old\n");
    let binned: Vec<String> = fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .unwrap()
        .flatten()
        .flat_map(|op| fs::read_dir(op.path()).into_iter().flatten().flatten())
        .filter(|item| {
            item.file_name()
                .to_str()
                .is_some_and(|name| name.ends_with("work-f1.txt"))
        })
        .filter_map(|item| fs::read_to_string(item.path()).ok())
        .collect();
    assert_eq!(binned, ["precious\n"], "the folder's file went to the bin");
}

/// Review 2026-11-18, A2: a file ignored by its folder (`secrets/`, which `git status
/// --ignored=matching` names alone) is work a restore asks about, as one ignored by its name.
#[test]
fn a_file_in_an_ignored_folder_is_work_a_restore_asks_about() {
    let repo = Repo::new("ignored_folder");
    repo.write("secrets/key.pem", "old\n");
    repo.commit("one");
    repo.git(&["rm", "-q", "-r", "--cached", "secrets"]);
    repo.write(".gitignore", "secrets/\n");
    repo.commit("two");
    repo.write("secrets/key.pem", "LOCAL ONLY\n");
    assert_eq!(
        ctrlgit_core::ops::uncommitted_paths(repo.root(), &["secrets/key.pem".to_string()])
            .unwrap(),
        ["secrets/key.pem"]
    );
}
