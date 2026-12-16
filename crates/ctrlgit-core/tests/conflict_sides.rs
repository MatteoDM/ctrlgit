//! The sides of a conflict through the working tree's guard (phase 3 of
//! `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`): *Use current version*, *Use incoming
//! version*, *Keep base version*, the side that deletes the file, and *Restart Conflict
//! Resolution*. git writes over the file as it is, a resolution half done by hand too: with the
//! bin on it goes there first when it differs from what is kept (compared by content, as git
//! stores it, never by its markers); what stands where git writes the file goes too, and a
//! repository there refuses it. Each case checked against Git 2.56 by hand first. Tests never
//! reach the system's bin: a folder of their own ([`ctrlgit_core::trash::stand_in_folder`]).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{
    conflict_bin_note, get_unresolved_conflict_paths, resolve_conflict_with_base,
    resolve_conflict_with_side, restart_conflict_resolution,
};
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
            "ctrlgit_conflict_sides_{}_{nanos}_{}",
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
        git(&root, &["config", "rerere.enabled", "false"]);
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

    fn write(&self, path: &str, content: &[u8]) {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().expect("a parent")).expect("create folders");
        fs::write(file, content).expect("write a file");
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(self.root.join(path)).ok()
    }

    fn exists(&self, path: &str) -> bool {
        fs::symlink_metadata(self.root.join(path)).is_ok()
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    /// `path` committed as `base`, then `ours` on `main` and `theirs` on `other` (`None`: that
    /// side deletes it), and `other` merged into `main`: in conflict.
    fn conflict(&self, path: &str, base: &[u8], ours: Option<&[u8]>, theirs: Option<&[u8]>) {
        self.write(path, base);
        self.commit("base");
        self.git(&["checkout", "-q", "-b", "other"]);
        match theirs {
            Some(theirs) => self.write(path, theirs),
            None => fs::remove_file(self.root.join(path)).expect("delete theirs"),
        }
        self.commit("theirs");
        self.git(&["checkout", "-q", "main"]);
        match ours {
            Some(ours) => self.write(path, ours),
            None => fs::remove_file(self.root.join(path)).expect("delete ours"),
        }
        self.commit("ours");
        let merged = common::git()
            .args(["merge", "-q", "other"])
            .current_dir(&self.root)
            .output()
            .expect("run git merge");
        assert!(!merged.status.success(), "the merge stops at a conflict");
        assert_eq!(
            get_unresolved_conflict_paths(self.root()).expect("the conflicts"),
            vec![path.to_string()]
        );
    }

    /// Every file under the folder (its `.git` aside, but the `.git` of a repository in it), with
    /// its content, and `git status`: what a refusal must leave as it is.
    fn state(&self) -> (BTreeMap<String, Vec<u8>>, String) {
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
        (files, status)
    }

    /// `git status` of `path`, its two letters.
    fn status_of(&self, path: &str) -> String {
        let status = self.git(&["status", "--porcelain=v1", "--", path]);
        status.get(..2).unwrap_or_default().to_string()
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
    let output = common::git()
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

/// What the tests' bin holds, by the name each item had (`<n>-<name>` in a numbered folder): a
/// file's content, or a folder's files under `<name>/`.
fn bin() -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    for operation in fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .into_iter()
        .flatten()
        .flatten()
    {
        for item in fs::read_dir(operation.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = item.file_name().to_string_lossy().into_owned();
            let name = file
                .split_once('-')
                .map_or(file.clone(), |(_, rest)| rest.to_string());
            let mut pending = vec![(item.path(), name)];
            while let Some((path, name)) = pending.pop() {
                let meta = fs::symlink_metadata(&path).expect("an item of the bin");
                if meta.is_dir() {
                    for inner in fs::read_dir(&path).into_iter().flatten().flatten() {
                        pending.push((
                            inner.path(),
                            format!("{name}/{}", inner.file_name().to_string_lossy()),
                        ));
                    }
                } else if meta.file_type().is_symlink() {
                    let target = fs::read_link(&path).expect("a link");
                    found.insert(name, target.to_string_lossy().as_bytes().to_vec());
                } else {
                    found.insert(name, fs::read(&path).unwrap_or_default());
                }
            }
        }
    }
    found
}

fn refusal<T: std::fmt::Debug>(result: ctrlgit_core::AppResult<T>) -> String {
    match result {
        Err(AppError::Refused(why)) => why,
        other => panic!("refused expected, got {other:?}"),
    }
}

const HALF_DONE: &[u8] =
    b"a\nmy own merge of OURS and\n<<<<<<< HEAD\nOURS\n=======\nTHEIRS\n>>>>>>> other\nc\n";

/// A resolution half done by hand, then *Use incoming version*: git writes over it
/// (`checkout --theirs`); the file as it was goes to the bin first, and the conflict is resolved
/// with the incoming side.
#[test]
fn a_side_over_a_resolution_half_done_bins_the_file_first() {
    let repo = Repo::new(true);
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    repo.write("f.txt", HALF_DONE);
    let binned = resolve_conflict_with_side(repo.root(), "f.txt", false).expect("theirs kept");
    assert_eq!(binned, vec!["f.txt".to_string()]);
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"a\nTHEIRS\nc\n"[..]));
    assert_eq!(repo.status_of("f.txt"), "M ");
    assert_eq!(
        bin(),
        BTreeMap::from([("f.txt".to_string(), HALF_DONE.to_vec())])
    );
    assert_eq!(
        conflict_bin_note(&binned),
        format!(
            "; 'f.txt' as it was is in the {}",
            ctrlgit_core::trash::bin_name()
        )
    );
}

/// The file as git left it, with its markers, differs from either side: it goes to the bin too
/// (the markers are never read to tell an untouched file).
#[test]
fn a_side_over_the_markers_git_wrote_bins_them_too() {
    let repo = Repo::new(true);
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    let as_git_left_it = repo.read("f.txt").expect("the file with markers");
    let binned = resolve_conflict_with_side(repo.root(), "f.txt", true).expect("ours kept");
    assert_eq!(binned, vec!["f.txt".to_string()]);
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"a\nOURS\nc\n"[..]));
    assert_eq!(bin().get("f.txt"), Some(&as_git_left_it));
}

/// A file that already holds the side kept loses nothing: nothing goes to the bin. A binary
/// conflict, which git leaves with the current side's bytes and no markers.
#[test]
fn a_side_the_file_already_holds_bins_nothing_and_a_binary_file_is_compared_whole() {
    let repo = Repo::new(true);
    let (base, ours, theirs) = (
        b"\x00\x01base\x00".to_vec(),
        b"\x00\x02ours\x00".to_vec(),
        b"\x00\x03theirs\x00".to_vec(),
    );
    repo.conflict("img.bin", &base, Some(&ours), Some(&theirs));
    assert_eq!(repo.read("img.bin"), Some(ours.clone()), "git leaves ours");
    let binned = resolve_conflict_with_side(repo.root(), "img.bin", true).expect("ours kept");
    assert!(binned.is_empty(), "{binned:?}");
    assert!(bin().is_empty(), "{:?}", bin());
    assert_eq!(repo.read("img.bin"), Some(ours.clone()));
    assert_eq!(repo.status_of("img.bin"), "");
}

/// A binary file kept with the other side: the bytes git left are not that side's, so they go to
/// the bin, whole.
#[test]
fn a_binary_file_kept_with_the_other_side_goes_to_the_bin_whole() {
    let repo = Repo::new(true);
    let (base, ours, theirs) = (
        b"\x00\x01base\x00".to_vec(),
        b"\x00\x02ours\x00".to_vec(),
        b"\x00\x03theirs\x00".to_vec(),
    );
    repo.conflict("img.bin", &base, Some(&ours), Some(&theirs));
    let binned = resolve_conflict_with_side(repo.root(), "img.bin", false).expect("theirs kept");
    assert_eq!(binned, vec!["img.bin".to_string()]);
    assert_eq!(repo.read("img.bin"), Some(theirs));
    assert_eq!(bin().get("img.bin"), Some(&ours));
}

/// With the bin off, as git: the side is written over the file, which is lost, and nothing says
/// it went to a bin.
#[test]
fn with_the_bin_off_a_side_writes_over_the_file_as_git_does() {
    let repo = Repo::new(false);
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    repo.write("f.txt", HALF_DONE);
    let binned = resolve_conflict_with_side(repo.root(), "f.txt", false).expect("theirs kept");
    assert!(binned.is_empty());
    assert_eq!(conflict_bin_note(&binned), "");
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"a\nTHEIRS\nc\n"[..]));
    assert!(bin().is_empty());
}

/// *Keep base version* (`checkout-index --stage=1 --force`) over a resolution half done: in the
/// bin first, then the base.
#[test]
fn keeping_the_base_bins_the_file_as_it_was() {
    let repo = Repo::new(true);
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    repo.write("f.txt", HALF_DONE);
    let binned = resolve_conflict_with_base(repo.root(), "f.txt").expect("the base kept");
    assert_eq!(binned, vec!["f.txt".to_string()]);
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"a\nb\nc\n"[..]));
    assert_eq!(bin().get("f.txt").map(Vec::as_slice), Some(HALF_DONE));
}

/// A modify/delete conflict: the side that deleted the file (`git rm -f`) deletes it as it is,
/// edited since: in the bin first. With the bin off it is gone, as with git.
#[test]
fn the_side_that_deletes_the_file_bins_it_and_with_the_bin_off_deletes_it() {
    for bin_on in [true, false] {
        let repo = Repo::new(bin_on);
        repo.conflict("f.txt", b"base\n", None, Some(b"incoming\n"));
        repo.write("f.txt", b"incoming, and my edit\n");
        let binned =
            resolve_conflict_with_side(repo.root(), "f.txt", true).expect("the deletion kept");
        assert!(!repo.exists("f.txt"));
        assert_eq!(repo.status_of("f.txt"), "");
        assert!(
            get_unresolved_conflict_paths(repo.root())
                .unwrap()
                .is_empty()
        );
        if bin_on {
            assert_eq!(binned, vec!["f.txt".to_string()]);
            assert_eq!(
                bin().get("f.txt").map(Vec::as_slice),
                Some(&b"incoming, and my edit\n"[..])
            );
        } else {
            assert!(binned.is_empty());
            assert!(bin().is_empty());
        }
    }
}

/// A modify/delete conflict kept with the side that has the file, as git left it on disk:
/// nothing to bin.
#[test]
fn the_side_that_keeps_the_file_as_git_left_it_bins_nothing() {
    let repo = Repo::new(true);
    repo.conflict("f.txt", b"base\n", None, Some(b"incoming\n"));
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"incoming\n"[..]));
    let binned = resolve_conflict_with_side(repo.root(), "f.txt", false).expect("incoming kept");
    assert!(binned.is_empty(), "{binned:?}");
    assert!(bin().is_empty());
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"incoming\n"[..]));
}

/// The comparison goes through the filters, as git stores the file: a file checked out with
/// CRLF line endings (`eol=crlf`) that holds the side kept is the side, not a change.
#[test]
fn the_comparison_goes_through_the_attributes_filters() {
    let repo = Repo::new(true);
    repo.write(".gitattributes", b"*.txt text eol=crlf\n");
    repo.commit("attributes");
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    // What a checkout of theirs writes: CRLF.
    repo.write("f.txt", b"a\r\nTHEIRS\r\nc\r\n");
    let binned = resolve_conflict_with_side(repo.root(), "f.txt", false).expect("theirs kept");
    assert!(binned.is_empty(), "{binned:?}");
    assert!(bin().is_empty());
    assert_eq!(
        repo.read("f.txt").as_deref(),
        Some(&b"a\r\nTHEIRS\r\nc\r\n"[..])
    );
}

/// A folder where the file in conflict goes: git deletes it with all it holds to write the file
/// (`checkout_entry`, checked with Git 2.56). In the bin first, whole; with the bin off the side
/// is refused, nothing touched.
#[test]
fn a_folder_where_the_file_goes_is_binned_or_refuses_the_side() {
    for bin_on in [true, false] {
        let repo = Repo::new(bin_on);
        repo.conflict(
            "f.txt",
            b"a\nb\nc\n",
            Some(b"a\nOURS\nc\n"),
            Some(b"a\nTHEIRS\nc\n"),
        );
        fs::remove_file(repo.path().join("f.txt")).unwrap();
        repo.write("f.txt/notes.md", b"mine\n");
        if bin_on {
            let binned =
                resolve_conflict_with_side(repo.root(), "f.txt", false).expect("theirs kept");
            assert_eq!(binned, vec!["f.txt/".to_string()], "a folder named as one");
            assert_eq!(repo.read("f.txt").as_deref(), Some(&b"a\nTHEIRS\nc\n"[..]));
            assert_eq!(
                bin(),
                BTreeMap::from([("f.txt/notes.md".to_string(), b"mine\n".to_vec())])
            );
        } else {
            let before = repo.state();
            let why = refusal(resolve_conflict_with_side(repo.root(), "f.txt", false));
            assert!(
                why.starts_with("Nothing was changed: 'f.txt/' is a folder now"),
                "{why}"
            );
            assert_eq!(repo.state(), before);
        }
    }
}

/// A repository where the file in conflict goes: git deletes it with its history. Refused, bin
/// or not, nothing touched.
#[test]
fn a_repository_where_the_file_goes_refuses_every_version() {
    for bin_on in [true, false] {
        let repo = Repo::new(bin_on);
        repo.conflict(
            "f.txt",
            b"a\nb\nc\n",
            Some(b"a\nOURS\nc\n"),
            Some(b"a\nTHEIRS\nc\n"),
        );
        fs::remove_file(repo.path().join("f.txt")).unwrap();
        fs::create_dir(repo.path().join("f.txt")).unwrap();
        git(&repo.path().join("f.txt"), &["init", "-q"]);
        repo.write("f.txt/work.txt", b"history\n");
        let before = repo.state();
        for result in [
            resolve_conflict_with_side(repo.root(), "f.txt", true),
            resolve_conflict_with_side(repo.root(), "f.txt", false),
            resolve_conflict_with_base(repo.root(), "f.txt"),
        ] {
            let why = refusal(result);
            assert!(why.contains("holds a Git repository"), "{why}");
        }
        assert_eq!(repo.state(), before);
        assert!(bin().is_empty());
    }
}

/// A file where a folder of the file's path goes: git deletes it to make the folder. In the
/// bin first; with the bin off the side is refused.
#[test]
fn a_file_where_a_folder_of_its_path_goes_is_binned_or_refuses_the_side() {
    for bin_on in [true, false] {
        let repo = Repo::new(bin_on);
        repo.conflict(
            "d/f.txt",
            b"a\nb\nc\n",
            Some(b"a\nOURS\nc\n"),
            Some(b"a\nTHEIRS\nc\n"),
        );
        fs::remove_dir_all(repo.path().join("d")).unwrap();
        repo.write("d", b"a file of mine\n");
        if bin_on {
            let binned = resolve_conflict_with_side(repo.root(), "d/f.txt", true).expect("ours");
            assert_eq!(binned, vec!["d".to_string()]);
            assert_eq!(repo.read("d/f.txt").as_deref(), Some(&b"a\nOURS\nc\n"[..]));
            assert_eq!(
                bin().get("d").map(Vec::as_slice),
                Some(&b"a file of mine\n"[..])
            );
        } else {
            let before = repo.state();
            let why = refusal(resolve_conflict_with_side(repo.root(), "d/f.txt", true));
            assert!(why.contains("'d' is a file now"), "{why}");
            assert_eq!(repo.state(), before);
        }
    }
}

/// A symbolic link where the file in conflict is: git replaces the link (not what it points
/// to). The link goes to the bin, its target stays.
#[cfg(unix)]
#[test]
fn a_link_where_the_file_is_goes_to_the_bin_and_its_target_stays() {
    let repo = Repo::new(true);
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    repo.write("elsewhere.txt", b"kept\n");
    fs::remove_file(repo.path().join("f.txt")).unwrap();
    std::os::unix::fs::symlink("elsewhere.txt", repo.path().join("f.txt")).unwrap();
    let binned = resolve_conflict_with_side(repo.root(), "f.txt", false).expect("theirs kept");
    assert_eq!(binned, vec!["f.txt".to_string()]);
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"a\nTHEIRS\nc\n"[..]));
    assert_eq!(repo.read("elsewhere.txt").as_deref(), Some(&b"kept\n"[..]));
    assert_eq!(
        bin().get("f.txt").map(Vec::as_slice),
        Some(&b"elsewhere.txt"[..])
    );
}

/// *Restart Conflict Resolution* of a file saved as resolved: the markers come back and the
/// resolution goes to the bin first; one that holds a side's version stays out of it (*Use
/// current/incoming version* give it back). With the bin off it is lost, as the question says.
#[test]
fn restarting_bins_a_resolution_and_not_a_side() {
    for bin_on in [true, false] {
        let repo = Repo::new(bin_on);
        repo.conflict(
            "f.txt",
            b"a\nb\nc\n",
            Some(b"a\nOURS\nc\n"),
            Some(b"a\nTHEIRS\nc\n"),
        );
        ctrlgit_core::ops::save_conflict_resolution(repo.root(), "f.txt", "a\nmine\nc\n")
            .expect("saved and resolved");
        let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
        assert_eq!(restarted.files, 1);
        let back = String::from_utf8(repo.read("f.txt").unwrap()).unwrap();
        assert!(back.contains("<<<<<<<"), "{back}");
        assert_eq!(repo.status_of("f.txt"), "UU");
        if bin_on {
            assert_eq!(restarted.binned, vec!["f.txt".to_string()]);
            assert_eq!(
                bin().get("f.txt").map(Vec::as_slice),
                Some(&b"a\nmine\nc\n"[..])
            );
        } else {
            assert!(restarted.binned.is_empty());
            assert!(bin().is_empty());
        }
    }
    let repo = Repo::new(true);
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    resolve_conflict_with_side(repo.root(), "f.txt", false).expect("theirs");
    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    let restarted =
        restart_conflict_resolution(repo.root(), Some(&["f.txt".to_string()])).expect("restarted");
    assert!(restarted.binned.is_empty(), "{:?}", restarted.binned);
    assert!(bin().is_empty());
    assert_eq!(repo.status_of("f.txt"), "UU");
}

/// *Restart* of a modify/delete conflict resolved by deleting the file: the file comes back as
/// git's merge left it (the side that has it), and nothing was there to bin.
#[test]
fn restarting_a_deletion_puts_the_side_with_the_file_back() {
    let repo = Repo::new(true);
    repo.conflict("f.txt", b"base\n", None, Some(b"incoming\n"));
    resolve_conflict_with_side(repo.root(), "f.txt", true).expect("deleted");
    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    let before = ctrlgit_core::get_git_command_log()
        .last()
        .map_or(0, |entry| entry.id);
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1);
    assert!(restarted.binned.is_empty());
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"incoming\n"[..]));
    assert_eq!(repo.status_of("f.txt"), "DU");
    // No git command failed on the way, which the Git Console would show in red: `checkout
    // --conflict=merge` is not tried on a file without both sides (the release review of
    // 2026-12-07, minor 18).
    let failed: Vec<String> = ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > before && entry.repo_path == repo.root() && !entry.success)
        .map(|entry| format!("{}: {}", entry.command, entry.stderr))
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
}

/// *Restart* with a repository where a file in conflict goes: refused before anything, its
/// history kept; a folder of files there goes to the bin, whole.
#[test]
fn restarting_over_a_repository_is_refused_and_over_a_folder_bins_it() {
    let repo = Repo::new(true);
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    fs::remove_file(repo.path().join("f.txt")).unwrap();
    fs::create_dir(repo.path().join("f.txt")).unwrap();
    git(&repo.path().join("f.txt"), &["init", "-q"]);
    let before = repo.state();
    let why = refusal(restart_conflict_resolution(repo.root(), None));
    assert!(
        why.starts_with("Nothing was restarted:") && why.contains("holds a Git repository"),
        "{why}"
    );
    assert_eq!(repo.state(), before);

    fs::remove_dir_all(repo.path().join("f.txt")).unwrap();
    repo.write("f.txt/notes.md", b"mine\n");
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.binned, vec!["f.txt/".to_string()]);
    assert_eq!(
        bin(),
        BTreeMap::from([("f.txt/notes.md".to_string(), b"mine\n".to_vec())])
    );
    assert!(
        String::from_utf8(repo.read("f.txt").unwrap())
            .unwrap()
            .contains("<<<<<<<")
    );
}

/// The note of the status bar names what the bin took, one or more.
#[test]
fn the_note_names_what_the_bin_took() {
    let bin = ctrlgit_core::trash::bin_name();
    assert_eq!(conflict_bin_note(&[]), "");
    assert_eq!(
        conflict_bin_note(&["a.txt".to_string(), "b/".to_string()]),
        format!("; 'a.txt', 'b/' as they were are in the {bin}")
    );
}

/// A submodule in conflict: its side is a commit, recorded and checked out with `git submodule
/// update` through the guard (`update_submodules`); nothing of the user's goes to the bin. Work
/// inside it is git's checkout's to keep: a change there that the commit would overwrite stops
/// the checkout, the change stays as it was, and the error says so and that the commit is
/// recorded (before this phase it said only git's error).
#[test]
fn a_submodule_side_bins_nothing_and_keeps_the_work_inside_it() {
    let repo = Repo::new(true);
    let source = repo.path().join("source");
    fs::create_dir_all(&source).unwrap();
    git(&source, &["init", "-q", "-b", "main"]);
    git(&source, &["config", "user.name", "CtrlGit Tests"]);
    git(&source, &["config", "user.email", "tests@example.invalid"]);
    fs::write(source.join("file.txt"), "base\n").unwrap();
    git(&source, &["add", "file.txt"]);
    git(&source, &["commit", "-qm", "base"]);
    let base = git(&source, &["rev-parse", "HEAD"]).trim().to_string();
    fs::write(source.join("file.txt"), "incoming\n").unwrap();
    git(&source, &["commit", "-qam", "incoming"]);
    let incoming = git(&source, &["rev-parse", "HEAD"]).trim().to_string();
    git(&source, &["checkout", "-q", &base]);
    fs::write(source.join("file.txt"), "current\n").unwrap();
    git(&source, &["commit", "-qam", "current"]);
    let current = git(&source, &["rev-parse", "HEAD"]).trim().to_string();

    let parent = repo.path().join("parent");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    git(&parent, &["config", "user.name", "CtrlGit Tests"]);
    git(&parent, &["config", "user.email", "tests@example.invalid"]);
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "lib",
        ],
    );
    let lib = parent.join("lib");
    git(&lib, &["checkout", "-q", &base]);
    git(&parent, &["add", "-A"]);
    git(&parent, &["commit", "-qm", "add lib"]);
    git(&parent, &["checkout", "-q", "-b", "other"]);
    git(&lib, &["checkout", "-q", &incoming]);
    git(&parent, &["commit", "-qam", "lib incoming"]);
    git(&parent, &["checkout", "-q", "main"]);
    git(&lib, &["checkout", "-q", &current]);
    git(&parent, &["commit", "-qam", "lib current"]);
    let merged = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(&parent)
        .output()
        .unwrap();
    assert!(!merged.status.success(), "a gitlink conflict");
    let root = parent.to_str().unwrap();

    fs::write(lib.join("file.txt"), "my work in the submodule\n").unwrap();
    let error = resolve_conflict_with_side(root, "lib", false).expect_err("git's checkout stops");
    assert!(error.to_string().contains("lib"), "{error}");
    assert_eq!(
        fs::read_to_string(lib.join("file.txt")).unwrap(),
        "my work in the submodule\n"
    );
    assert!(bin().is_empty(), "{:?}", bin());

    // The commit is recorded all the same, as the error says: the conflict is resolved.
    assert!(
        matches!(&error, AppError::PartlyDone(message)
            if message.starts_with("The conflict of 'lib' is resolved with that commit, but git did not check it out")
                && message.contains("would be overwritten")),
        "{error:?}"
    );
    let recorded = git(&parent, &["ls-files", "--stage", "--", "lib"]);
    assert_eq!(recorded.split_whitespace().nth(1), Some(incoming.as_str()));
    assert_eq!(git(&lib, &["rev-parse", "HEAD"]).trim(), current);
}

/// The side that deletes a submodule (a modify/delete of a gitlink): git's `rm`, without `-f`.
/// While the submodule holds work (an untracked file, a change), git refuses and so does the
/// side, the work where it was and nothing in the bin; clean, its folder goes and its history
/// stays in `.git/modules` (counter-review of phase 3: `rm -f` deleted the work for good).
#[test]
fn the_side_that_deletes_a_submodule_keeps_its_work() {
    let repo = Repo::new(true);
    let source = repo.path().join("source");
    fs::create_dir_all(&source).unwrap();
    git(&source, &["init", "-q", "-b", "main"]);
    git(&source, &["config", "user.name", "CtrlGit Tests"]);
    git(&source, &["config", "user.email", "tests@example.invalid"]);
    fs::write(source.join("file.txt"), "base\n").unwrap();
    git(&source, &["add", "file.txt"]);
    git(&source, &["commit", "-qm", "base"]);
    fs::write(source.join("file.txt"), "current\n").unwrap();
    git(&source, &["commit", "-qam", "current"]);

    let parent = repo.path().join("parent");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    git(&parent, &["config", "user.name", "CtrlGit Tests"]);
    git(&parent, &["config", "user.email", "tests@example.invalid"]);
    let add = [
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        source.to_str().unwrap(),
        "lib",
    ];
    git(&parent, &add);
    let lib = parent.join("lib");
    git(&lib, &["checkout", "-q", "HEAD~1"]);
    git(&parent, &["add", "-A"]);
    git(&parent, &["commit", "-qm", "add lib"]);
    git(&parent, &["checkout", "-q", "-b", "other"]);
    git(&parent, &["rm", "-q", "lib"]);
    git(&parent, &["commit", "-qm", "remove lib"]);
    git(&parent, &["checkout", "-q", "main"]);
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "update",
            "-q",
        ],
    );
    git(&lib, &["checkout", "-q", "main"]);
    git(&parent, &["commit", "-qam", "lib current"]);
    let merged = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(&parent)
        .output()
        .unwrap();
    assert!(!merged.status.success(), "a modify/delete of a gitlink");
    let root = parent.to_str().unwrap();

    // A change of a file marked Assume Unchanged, which no status lists: refused all the same
    // (the release review of 2026-12-07, minor 2: `git rm` took it with the folder).
    git(&lib, &["update-index", "--assume-unchanged", "file.txt"]);
    fs::write(lib.join("file.txt"), "my unseen work\n").unwrap();
    let why = refusal(resolve_conflict_with_side(root, "lib", false));
    assert!(
        why.starts_with(
            "Nothing was changed: the submodule 'lib' holds changes, untracked or ignored files"
        ),
        "{why}"
    );
    assert_eq!(
        fs::read_to_string(lib.join("file.txt")).unwrap(),
        "my unseen work\n"
    );
    assert!(bin().is_empty(), "{:?}", bin());
    git(&lib, &["update-index", "--no-assume-unchanged", "file.txt"]);
    git(&lib, &["checkout", "-q", "--", "file.txt"]);

    fs::write(lib.join("notes.txt"), "my work in the submodule\n").unwrap();
    let why = refusal(resolve_conflict_with_side(root, "lib", false));
    assert!(
        why.starts_with(
            "Nothing was changed: the submodule 'lib' holds changes, untracked or ignored files"
        ),
        "{why}"
    );
    assert_eq!(
        fs::read_to_string(lib.join("notes.txt")).unwrap(),
        "my work in the submodule\n"
    );
    assert!(bin().is_empty(), "{:?}", bin());
    assert_eq!(
        get_unresolved_conflict_paths(root).unwrap(),
        vec!["lib".to_string()]
    );

    fs::remove_file(lib.join("notes.txt")).unwrap();
    let binned = resolve_conflict_with_side(root, "lib", false).expect("deleted, clean");
    assert!(binned.is_empty());
    assert!(!lib.exists(), "its folder goes, as with git rm");
    assert_eq!(git(&parent, &["ls-files", "--stage", "--", "lib"]), "");
    assert!(get_unresolved_conflict_paths(root).unwrap().is_empty());
    assert!(bin().is_empty(), "{:?}", bin());
}

/// A link where a folder of the file's path goes, to a folder elsewhere: git would delete the
/// file there through it (`git rm`), or delete the link to write the file; the bin takes nothing
/// beyond a link. Refused for every side, bin or not, nothing touched (counter-review of phase 3:
/// the file outside went, and the message said it was in the bin).
#[cfg(unix)]
#[test]
fn a_link_where_a_folder_of_the_path_goes_refuses_every_side() {
    for bin_on in [true, false] {
        let repo = Repo::new(bin_on);
        repo.conflict("a/f.txt", b"base\n", Some(b"current\n"), None);
        let outside = repo.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("f.txt"), "not the repository's\n").unwrap();
        fs::remove_dir_all(repo.path().join("a")).unwrap();
        std::os::unix::fs::symlink("outside", repo.path().join("a")).unwrap();
        let before = repo.state();
        for use_current in [false, true] {
            let why = refusal(resolve_conflict_with_side(
                repo.root(),
                "a/f.txt",
                use_current,
            ));
            assert!(
                why.starts_with("Nothing was changed: 'a' is a link now"),
                "{why}"
            );
        }
        let why = refusal(restart_conflict_resolution(repo.root(), None));
        assert!(
            why.starts_with("Nothing was restarted: 'a' is a link now"),
            "{why}"
        );
        assert_eq!(repo.state(), before);
        assert_eq!(
            fs::read_to_string(outside.join("f.txt")).unwrap(),
            "not the repository's\n"
        );
        assert!(bin().is_empty(), "{:?}", bin());
    }
}

/// A version committed with CRLF while `text=auto` says to store LF: `git add` keeps the CRLF
/// (it reads the index), `hash-object` with the filters does not. A file whose bytes are the
/// version as it is holds nothing to lose: nothing is binned (counter-review of phase 3).
#[test]
fn a_file_that_holds_a_version_byte_for_byte_bins_nothing() {
    let repo = Repo::new(true);
    repo.conflict(
        "f.txt",
        b"a\r\nb\r\nc\r\n",
        Some(b"a\r\nOURS\r\nc\r\n"),
        Some(b"a\r\nTHEIRS\r\nc\r\n"),
    );
    fs::write(repo.path().join(".git/info/attributes"), "* text=auto\n").unwrap();
    repo.write("f.txt", b"a\r\nTHEIRS\r\nc\r\n");
    let binned = resolve_conflict_with_side(repo.root(), "f.txt", false).expect("theirs kept");
    assert!(binned.is_empty(), "{binned:?}");
    assert!(bin().is_empty(), "{:?}", bin());
    assert_eq!(
        repo.read("f.txt").as_deref(),
        Some(&b"a\r\nTHEIRS\r\nc\r\n"[..])
    );

    // Restart: a side as it is stays to pick again, nothing binned.
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1);
    assert!(restarted.binned.is_empty(), "{:?}", restarted.binned);
}

/// *Restart* of a modify/delete and of a file with both sides, resolved together: the one in
/// batches, the other alone (git's `checkout --conflict=merge` refuses a whole batch for a file
/// without both sides); both are back, the hand resolution in the bin.
#[test]
fn restarting_a_deletion_and_a_merge_together_puts_both_back() {
    let repo = Repo::new(true);
    repo.write("gone.txt", b"base\n");
    repo.write("both.txt", b"a\nb\nc\n");
    repo.commit("base");
    repo.git(&["checkout", "-q", "-b", "other"]);
    fs::remove_file(repo.path().join("gone.txt")).unwrap();
    repo.write("both.txt", b"a\nTHEIRS\nc\n");
    repo.commit("theirs");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("gone.txt", b"current\n");
    repo.write("both.txt", b"a\nOURS\nc\n");
    repo.commit("ours");
    let merged = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(repo.path())
        .output()
        .unwrap();
    assert!(!merged.status.success());
    repo.write("both.txt", b"a\nOURS and THEIRS, by hand\nc\n");
    repo.git(&["add", "both.txt"]);
    repo.git(&["rm", "-q", "gone.txt"]);

    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 2);
    assert_eq!(restarted.binned, vec!["both.txt".to_string()]);
    assert_eq!(
        bin(),
        BTreeMap::from([(
            "both.txt".to_string(),
            b"a\nOURS and THEIRS, by hand\nc\n".to_vec()
        )])
    );
    assert!(
        String::from_utf8(repo.read("both.txt").unwrap())
            .unwrap()
            .contains("<<<<<<<")
    );
    assert_eq!(repo.read("gone.txt").as_deref(), Some(&b"current\n"[..]));
    assert_eq!(repo.status_of("gone.txt"), "UD");
    assert_eq!(repo.status_of("both.txt"), "UU");
}

/// The side that deletes a submodule when the current side is the one that deleted it (a
/// rebase onto a branch that removed it, a merge on such a branch): `git rm` checks nothing then
/// and deletes the folder with all it holds (second counter-review of phase 3). The folder is read
/// first: files without a checkout, a repository of its own, a checkout with an ignored file each
/// refuse the side, all left where they were; a clean checkout goes, its history kept in
/// `.git/modules`.
#[test]
fn the_current_side_that_deleted_a_submodule_reads_its_folder_first() {
    let repo = Repo::new(true);
    let source = repo.path().join("source");
    fs::create_dir_all(&source).unwrap();
    git(&source, &["init", "-q", "-b", "main"]);
    git(&source, &["config", "user.name", "CtrlGit Tests"]);
    git(&source, &["config", "user.email", "tests@example.invalid"]);
    fs::write(source.join("file.txt"), "base\n").unwrap();
    git(&source, &["add", "file.txt"]);
    git(&source, &["commit", "-qm", "base"]);
    fs::write(source.join("file.txt"), "incoming\n").unwrap();
    git(&source, &["commit", "-qam", "incoming"]);

    let parent = repo.path().join("parent");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    git(&parent, &["config", "user.name", "CtrlGit Tests"]);
    git(&parent, &["config", "user.email", "tests@example.invalid"]);
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "lib",
        ],
    );
    let lib = parent.join("lib");
    git(&lib, &["checkout", "-q", "HEAD~1"]);
    git(&parent, &["add", "-A"]);
    git(&parent, &["commit", "-qm", "add lib"]);
    git(&parent, &["checkout", "-q", "-b", "other"]);
    git(&lib, &["checkout", "-q", "main"]);
    git(&parent, &["commit", "-qam", "lib incoming"]);
    git(&parent, &["checkout", "-q", "main"]);
    git(&lib, &["checkout", "-q", "HEAD~1"]);
    git(&parent, &["rm", "-q", "lib"]);
    git(&parent, &["commit", "-qm", "remove lib"]);
    let merged = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(&parent)
        .output()
        .unwrap();
    assert!(!merged.status.success(), "a delete/modify of a gitlink");
    let stages = git(&parent, &["ls-files", "--stage", "--", "lib"]);
    assert!(!stages.contains(" 2\tlib"), "no current side: {stages}");
    let root = parent.to_str().unwrap();
    let history = parent.join(".git/modules/lib");
    assert!(history.is_dir());
    let still_in_conflict = || {
        assert_eq!(
            get_unresolved_conflict_paths(root).unwrap(),
            vec!["lib".to_string()]
        );
    };

    // Files there, no checkout of the submodule.
    fs::create_dir_all(&lib).unwrap();
    fs::write(lib.join("notes.txt"), "mine\n").unwrap();
    let why = refusal(resolve_conflict_with_side(root, "lib", true));
    assert!(
        why.starts_with("Nothing was changed: the submodule 'lib' holds changes"),
        "{why}"
    );
    assert_eq!(fs::read_to_string(lib.join("notes.txt")).unwrap(), "mine\n");
    still_in_conflict();
    fs::remove_dir_all(&lib).unwrap();

    // A repository of its own there.
    fs::create_dir_all(&lib).unwrap();
    git(&lib, &["init", "-q"]);
    let why = refusal(resolve_conflict_with_side(root, "lib", true));
    assert!(
        why.starts_with("Nothing was changed: the submodule 'lib' has its Git repository"),
        "{why}"
    );
    assert!(lib.join(".git").is_dir());
    still_in_conflict();
    fs::remove_dir_all(&lib).unwrap();

    // A checkout of the submodule (a `.git` file into `.git/modules/lib`) with an ignored file.
    fs::create_dir_all(&lib).unwrap();
    fs::write(
        lib.join(".git"),
        format!("gitdir: {}\n", history.to_str().unwrap()),
    )
    .unwrap();
    git(&lib, &["config", "core.worktree", lib.to_str().unwrap()]);
    git(&lib, &["checkout", "-q", "-f", "main"]);
    let exclude = git(&lib, &["rev-parse", "--git-path", "info/exclude"]);
    let exclude = lib.join(exclude.trim());
    fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    fs::write(&exclude, "*.o\n").unwrap();
    fs::write(lib.join("build.o"), "built\n").unwrap();
    let why = refusal(resolve_conflict_with_side(root, "lib", true));
    assert!(
        why.starts_with("Nothing was changed: the submodule 'lib' holds changes"),
        "{why}"
    );
    assert_eq!(fs::read_to_string(lib.join("build.o")).unwrap(), "built\n");
    still_in_conflict();

    // Clean: it goes, its history stays.
    fs::remove_file(lib.join("build.o")).unwrap();
    let binned = resolve_conflict_with_side(root, "lib", true).expect("deleted, clean");
    assert!(binned.is_empty());
    assert!(!lib.exists());
    assert!(history.is_dir(), "the submodule's history stays");
    assert!(get_unresolved_conflict_paths(root).unwrap().is_empty());
    assert!(bin().is_empty(), "{:?}", bin());
}

/// A link written as a file (`core.symlinks=false`, Windows' default) holds its target: when it
/// is byte for byte the link kept, nothing is binned (second counter-review of phase 3).
#[test]
fn a_link_written_as_a_file_that_is_the_side_bins_nothing() {
    let repo = Repo::new(true);
    repo.git(&["config", "core.symlinks", "false"]);
    let link = |target: &str| {
        let output = common::git()
            .args(["hash-object", "-w", "--stdin"])
            .current_dir(repo.path())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child.stdin.take().unwrap().write_all(target.as_bytes())?;
                child.wait_with_output()
            })
            .unwrap();
        let id = String::from_utf8(output.stdout).unwrap().trim().to_string();
        repo.git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("120000,{id},l"),
        ]);
        repo.write("l", target.as_bytes());
    };
    link("base-target");
    repo.git(&["commit", "-qm", "base"]);
    repo.git(&["checkout", "-q", "-b", "other"]);
    link("theirs-target");
    repo.git(&["commit", "-qm", "theirs"]);
    repo.git(&["checkout", "-q", "main"]);
    link("ours-target");
    repo.git(&["commit", "-qm", "ours"]);
    let merged = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(repo.path())
        .output()
        .unwrap();
    assert!(!merged.status.success());
    repo.write("l", b"ours-target");
    let binned = resolve_conflict_with_side(repo.root(), "l", true).expect("ours kept");
    assert!(binned.is_empty(), "{binned:?}");
    assert!(bin().is_empty(), "{:?}", bin());
}

/// The unmerged paths of the index, sorted.
fn unmerged(repo: &Repo) -> Vec<String> {
    let mut paths: Vec<String> = repo
        .git(&["diff", "--name-only", "--diff-filter=U"])
        .lines()
        .map(str::to_string)
        .collect();
    paths.sort();
    paths
}

/// The release review of 2026-12-07, I3: git's resolve-undo record of a merge resolved and
/// committed outlives the commit, and `git apply --3way` (*Apply file from stash*) does not
/// clear it; CtrlGit clears it before its apply. *Restart* after that apply's conflict restarts
/// the apply's file alone: the merge's file keeps its committed resolution, out of the bin.
/// Each step checked with Git 2.56 by hand.
#[test]
fn restarting_after_an_apply_from_a_stash_leaves_a_merge_already_committed() {
    let repo = Repo::new(true);
    repo.write("g.txt", b"g base\n");
    // The stash is made before the merge: a stash clears the resolve-undo records.
    repo.write("f.txt", b"base\n");
    repo.commit("base");
    repo.write("g.txt", b"g stashed\n");
    repo.git(&["stash", "push", "-q"]);
    let stash = repo.git(&["rev-parse", "stash@{0}"]).trim().to_string();
    repo.write("g.txt", b"g head\n");
    repo.commit("g on main");
    repo.git(&["checkout", "-q", "-b", "other", "HEAD~1"]);
    repo.write("f.txt", b"theirs\n");
    repo.commit("theirs");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("f.txt", b"ours\n");
    repo.commit("ours");
    let merged = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(repo.path())
        .output()
        .expect("run git merge");
    assert!(!merged.status.success(), "the merge stops at a conflict");
    repo.write("f.txt", b"merged\n");
    repo.commit("merge");
    assert!(
        repo.git(&["ls-files", "--resolve-undo"]).contains("f.txt"),
        "git keeps the record after the commit"
    );

    let change = ctrlgit_core::types::FileChange {
        status: "M".to_string(),
        path: "g.txt".to_string(),
        old_path: None,
    };
    let conflicted = ctrlgit_core::ops::stash_apply_file(repo.root(), &stash, &change, false)
        .expect("applied with a conflict");
    assert!(conflicted, "the stash's change conflicts with HEAD");
    assert_eq!(unmerged(&repo), vec!["g.txt".to_string()]);
    // Something staged meanwhile, as the review did.
    repo.write("h.txt", b"new\n");
    repo.git(&["add", "h.txt"]);

    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1, "{restarted:?}");
    assert!(
        !restarted.binned.iter().any(|path| path == "f.txt"),
        "{:?}",
        restarted.binned
    );
    assert_eq!(unmerged(&repo), vec!["g.txt".to_string()]);
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"merged\n"[..]));
    assert!(!bin().contains_key("f.txt"), "{:?}", bin());
    assert_eq!(repo.status_of("f.txt"), "");

    // The apply's file resolved (staged as neither side): *Restart* puts it back in conflict,
    // still without the merge's file.
    repo.write("g.txt", b"g mine\n");
    repo.git(&["add", "g.txt"]);
    assert!(unmerged(&repo).is_empty());
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1, "{restarted:?}");
    assert_eq!(unmerged(&repo), vec!["g.txt".to_string()]);
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"merged\n"[..]));
    assert_eq!(restarted.binned, vec!["g.txt".to_string()]);
}

/// I3, from the counter-reviews of its fix: a merge resolved with the current side and
/// committed, its file edited again and staged, still has git's old record, whose current side
/// is what `HEAD` has. *Restart* after an apply's conflict leaves it alone all the same, the
/// staged edit kept. A conflict of `git stash apply` (which clears the old records itself),
/// resolved and staged, is restarted.
#[test]
fn restarting_leaves_a_merged_file_staged_again_and_restarts_a_stash_apply() {
    let repo = Repo::new(true);
    repo.write("g.txt", b"g base\n");
    repo.write("f.txt", b"base\n");
    repo.commit("base");
    repo.write("g.txt", b"g stashed\n");
    repo.git(&["stash", "push", "-q"]);
    repo.write("g.txt", b"g head\n");
    repo.commit("g on main");
    repo.git(&["checkout", "-q", "-b", "other", "HEAD~1"]);
    repo.write("f.txt", b"theirs\n");
    repo.commit("theirs");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("f.txt", b"ours\n");
    repo.commit("ours");
    let merged = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(repo.path())
        .output()
        .expect("run git merge");
    assert!(!merged.status.success(), "the merge stops at a conflict");
    resolve_conflict_with_side(repo.root(), "f.txt", true).expect("ours");
    repo.commit("merge");
    // The merge's file edited and staged again.
    repo.write("f.txt", b"merged, then edited\n");
    repo.git(&["add", "f.txt"]);
    assert!(repo.git(&["ls-files", "--resolve-undo"]).contains("f.txt"));
    // The stash's change applied by *Apply file from stash* (`git apply --3way`, the old
    // records cleared first), which leaves g.txt in conflict.
    let stash = repo.git(&["rev-parse", "stash@{0}"]).trim().to_string();
    let change = ctrlgit_core::types::FileChange {
        status: "M".to_string(),
        path: "g.txt".to_string(),
        old_path: None,
    };
    assert!(
        ctrlgit_core::ops::stash_apply_file(repo.root(), &stash, &change, false)
            .expect("applied with a conflict")
    );
    assert!(!repo.git(&["ls-files", "--resolve-undo"]).contains("f.txt"));
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1, "{restarted:?}");
    assert_eq!(unmerged(&repo), vec!["g.txt".to_string()]);
    assert_eq!(
        repo.read("f.txt").as_deref(),
        Some(&b"merged, then edited\n"[..])
    );
    assert_eq!(repo.status_of("f.txt"), "M ");
    drop(repo);

    // `git stash apply`, its conflict resolved by hand and staged: restarted.
    let repo = Repo::new(true);
    repo.write("g.txt", b"g base\n");
    repo.commit("base");
    repo.write("g.txt", b"g stashed\n");
    repo.git(&["stash", "push", "-q"]);
    repo.write("g.txt", b"g head\n");
    repo.commit("g on main");
    let applied = common::git()
        .args(["stash", "apply", "-q"])
        .current_dir(repo.path())
        .output()
        .expect("run git stash apply");
    assert!(!applied.status.success(), "the apply stops at a conflict");
    assert_eq!(unmerged(&repo), vec!["g.txt".to_string()]);
    repo.write("g.txt", b"g mine\n");
    repo.git(&["add", "g.txt"]);
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1, "{restarted:?}");
    assert_eq!(unmerged(&repo), vec!["g.txt".to_string()]);
}

/// The rule of I3 keeps every record while an operation is in progress: in a merge, a side
/// taken stages what `HEAD` has, and *Restart* still puts that file back in conflict.
#[test]
fn restarting_a_side_taken_in_a_merge_in_progress_still_works() {
    let repo = Repo::new(true);
    repo.conflict(
        "f.txt",
        b"a\nb\nc\n",
        Some(b"a\nOURS\nc\n"),
        Some(b"a\nTHEIRS\nc\n"),
    );
    resolve_conflict_with_side(repo.root(), "f.txt", true).expect("ours");
    assert!(
        repo.git(&["diff-index", "--cached", "--name-only", "HEAD"])
            .trim()
            .is_empty(),
        "the side taken is HEAD's"
    );
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1, "{restarted:?}");
    assert_eq!(repo.status_of("f.txt"), "UU");
}

/// An apply's conflict on a file with staged changes (its current side is the index's, not
/// `HEAD`'s), and one resolved with the current side (what `HEAD` has): *Restart* puts both
/// back in conflict.
#[test]
fn restarting_an_apply_over_a_staged_file_or_a_side_taken_restarts_it() {
    let repo = Repo::new(true);
    repo.write("f.txt", b"1\n2\n3\n");
    repo.write("g.txt", b"g base\n");
    repo.commit("base");
    repo.write("f.txt", b"1\nS\n3\n");
    repo.write("g.txt", b"g stashed\n");
    repo.git(&["stash", "push", "-q"]);
    let stash = repo.git(&["rev-parse", "stash@{0}"]).trim().to_string();
    repo.write("g.txt", b"g head\n");
    repo.commit("g on main");
    repo.write("f.txt", b"1\nI\n3\n");
    repo.git(&["add", "f.txt"]);
    let change = |path: &str| ctrlgit_core::types::FileChange {
        status: "M".to_string(),
        path: path.to_string(),
        old_path: None,
    };
    for path in ["f.txt", "g.txt"] {
        assert!(
            ctrlgit_core::ops::stash_apply_file(repo.root(), &stash, &change(path), false)
                .expect("applied with a conflict"),
            "{path}"
        );
    }
    assert_eq!(
        unmerged(&repo),
        vec!["f.txt".to_string(), "g.txt".to_string()]
    );
    repo.write("f.txt", b"1\nmine\n3\n");
    repo.git(&["add", "f.txt"]);
    resolve_conflict_with_side(repo.root(), "g.txt", true).expect("ours");
    assert!(unmerged(&repo).is_empty());
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 2, "{restarted:?}");
    assert_eq!(
        unmerged(&repo),
        vec!["f.txt".to_string(), "g.txt".to_string()]
    );
}

/// *Apply Patch* with a 3-way merge clears the old records as *Apply file from stash* does:
/// after its conflict, *Restart* leaves a merge already committed alone.
#[test]
fn restarting_after_a_patch_applied_with_a_conflict_leaves_a_merge_already_committed() {
    let repo = Repo::new(true);
    repo.write("f.txt", b"base\n");
    repo.write("g.txt", b"g base\n");
    repo.commit("base");
    repo.write("g.txt", b"g patched\n");
    let patch = repo.git(&["diff", "--full-index", "--binary"]);
    repo.git(&["checkout", "-q", "--", "g.txt"]);
    let patch_path = std::env::temp_dir().join(format!(
        "ctrlgit_conflict_sides_{}_{}.patch",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&patch_path, patch).expect("write the patch");
    repo.write("g.txt", b"g head\n");
    repo.commit("g on main");
    repo.git(&["checkout", "-q", "-b", "other", "HEAD~1"]);
    repo.write("f.txt", b"theirs\n");
    repo.commit("theirs");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("f.txt", b"ours\n");
    repo.commit("ours");
    let merged = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(repo.path())
        .output()
        .expect("run git merge");
    assert!(!merged.status.success(), "the merge stops at a conflict");
    repo.write("f.txt", b"merged\n");
    repo.commit("merge");
    assert!(repo.git(&["ls-files", "--resolve-undo"]).contains("f.txt"));
    let applied = ctrlgit_core::ops::apply_patch(repo.root(), &patch_path, true, false);
    let _ = fs::remove_file(&patch_path);
    applied.expect("applied with a conflict");
    assert_eq!(unmerged(&repo), vec!["g.txt".to_string()]);
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1, "{restarted:?}");
    assert_eq!(unmerged(&repo), vec!["g.txt".to_string()]);
    assert_eq!(repo.read("f.txt").as_deref(), Some(&b"merged\n"[..]));
    assert_eq!(repo.status_of("f.txt"), "");
}

/// A resolution not committed yet (a `git stash apply` left `f.txt` in conflict, resolved and
/// staged): git keeps its resolve-undo record, which *Restart* puts back in conflict. An *Apply
/// file from stash* and an *Apply Patch* whose `git apply --3way` then refuses (`g.txt` changed
/// and not staged: "does not match index") apply nothing, and must not clear that record first
/// (the release review of 0.30.1, minor 5): the records are cleared only once the 3-way merge
/// applied. Checked with Git 2.56 by hand.
fn a_resolution_not_committed_and_a_change_the_three_way_refuses(repo: &Repo) -> String {
    repo.write("f.txt", b"base\n");
    repo.write("g.txt", b"g base\n");
    repo.commit("base");
    // A stash of `g.txt`, then `HEAD` changes it: the stash's patch no longer applies as is.
    repo.write("g.txt", b"g stashed\n");
    repo.git(&["stash", "push", "-q"]);
    let stash = repo.git(&["rev-parse", "stash@{0}"]).trim().to_string();
    repo.write("g.txt", b"g head\n");
    repo.commit("g on main");
    // `f.txt` left in conflict by a stash apply, resolved by hand and staged: no operation.
    repo.write("f.txt", b"stashed\n");
    repo.git(&["stash", "push", "-q"]);
    repo.write("f.txt", b"head\n");
    repo.commit("f on main");
    let applied = common::git()
        .args(["stash", "apply", "-q"])
        .current_dir(repo.path())
        .output()
        .expect("run git stash apply");
    assert!(!applied.status.success(), "the stash apply conflicts");
    repo.write("f.txt", b"resolved\n");
    repo.git(&["add", "f.txt"]);
    assert!(repo.git(&["ls-files", "--resolve-undo"]).contains("f.txt"));
    // `g.txt` changed and not staged: `git apply --3way` refuses it.
    repo.write("g.txt", b"g mine\n");
    stash
}

#[test]
fn stash_apply_file__a_refused_three_way_apply_keeps_the_resolve_undo_records() {
    let repo = Repo::new(false);
    let stash = a_resolution_not_committed_and_a_change_the_three_way_refuses(&repo);
    let change = ctrlgit_core::types::FileChange {
        status: "M".to_string(),
        path: "g.txt".to_string(),
        old_path: None,
    };
    let refused = ctrlgit_core::ops::stash_apply_file(repo.root(), &stash, &change, false);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(repo.read("g.txt").as_deref(), Some(&b"g mine\n"[..]));
    assert!(
        repo.git(&["ls-files", "--resolve-undo"]).contains("f.txt"),
        "the record of the resolution is still there"
    );
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1, "{restarted:?}");
    assert_eq!(unmerged(&repo), vec!["f.txt".to_string()]);
}

#[test]
fn patch_apply__a_refused_three_way_apply_keeps_the_resolve_undo_records() {
    let repo = Repo::new(false);
    let stash = a_resolution_not_committed_and_a_change_the_three_way_refuses(&repo);
    let patch = repo.git(&[
        "diff",
        "--full-index",
        "--binary",
        &format!("{stash}^1"),
        &stash,
        "--",
        "g.txt",
    ]);
    let patch_path = std::env::temp_dir().join(format!(
        "ctrlgit_conflict_sides_{}_{}.patch",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&patch_path, patch).expect("write the patch");
    let refused = ctrlgit_core::ops::apply_patch(repo.root(), &patch_path, true, false);
    let _ = fs::remove_file(&patch_path);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(repo.read("g.txt").as_deref(), Some(&b"g mine\n"[..]));
    assert!(
        repo.git(&["ls-files", "--resolve-undo"]).contains("f.txt"),
        "the record of the resolution is still there"
    );
    let restarted = restart_conflict_resolution(repo.root(), None).expect("restarted");
    assert_eq!(restarted.files, 1, "{restarted:?}");
    assert_eq!(unmerged(&repo), vec!["f.txt".to_string()]);
}
