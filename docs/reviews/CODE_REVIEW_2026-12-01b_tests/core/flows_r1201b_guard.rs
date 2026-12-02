//! Exploratory tests of review 2026-12-01b, area 2 (guard, bin, discard, restore, submodules,
//! in-process list). `finding_*` asserts a defect as it is now; `held_*` asserts behaviour that
//! is correct.

mod common;

use ctrlgit_core::ops::{WorkingTreeAction, working_tree_preview};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static ONE: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|p| p.into_inner())
}

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_r1201b_guard_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_result(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    git_result(root, args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

fn init(repo: &Path) {
    fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "T"]);
    git(repo, &["config", "user.email", "t@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
    git(repo, &["config", "protocol.file.allow", "always"]);
}

fn commit_all(repo: &Path, message: &str) {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", message]);
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

// ---------------------------------------------------------------------------------------------
// Roadmap: an Assume Unchanged file with a staged change, deleted from the disk, after Discard
// all changes: marked again and still missing, hidden by `git status`.
// ---------------------------------------------------------------------------------------------

#[test]
fn finding_an_assumed_file_with_a_staged_change_deleted_on_disk_stays_missing_and_hidden() {
    let _one = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("assumed_deleted");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "cfg.txt", "committed\n");
        write(&repo, "other.txt", "committed\n");
        commit_all(&repo, "base");
        write(&repo, "cfg.txt", "staged\n");
        git(&repo, &["add", "cfg.txt"]);
        git(&repo, &["update-index", "--assume-unchanged", "cfg.txt"]);
        fs::remove_file(repo.join("cfg.txt")).unwrap();
        write(&repo, "other.txt", "changed\n");
        let preview = working_tree_preview(s(&repo), &WorkingTreeAction::DiscardAll).unwrap();
        let note = preview.note().unwrap_or_default();
        ctrlgit_core::ops::discard_all_asked(s(&repo), &preview).expect("discard");
        assert_eq!(git(&repo, &["ls-files", "-v", "cfg.txt"]), "h cfg.txt\n");
        assert!(!repo.join("cfg.txt").exists(), "bin {bin}");
        assert_eq!(git(&repo, &["status", "--porcelain"]), "", "bin {bin}");
        // The question does not say the file stays missing.
        assert!(!note.contains("cfg.txt"), "bin {bin}: {note}");
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The re-mark after the reset: several files, in folders, with odd names; one with a staged
/// type change (a link staged where a file was).
#[test]
fn held_marks_come_back_for_many_and_odd_files() {
    let _one = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("assumed_many");
        let repo = area.0.join("repo");
        init(&repo);
        let names = [
            "-dash.txt",
            "d/sp ace.txt",
            "d/[x].txt",
            ":(glob)odd",
            "deep/a/b/c.txt",
        ];
        for name in names {
            write(&repo, name, "committed\n");
        }
        write(&repo, "t.txt", "committed\n");
        commit_all(&repo, "base");
        for name in names {
            write(&repo, name, "staged\n");
            git(&repo, &["add", "--", &format!(":(literal){name}")]);
        }
        fs::remove_file(repo.join("t.txt")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("elsewhere", repo.join("t.txt")).unwrap();
        git(&repo, &["add", "t.txt"]);
        let mut all: Vec<&str> = names.to_vec();
        all.push("t.txt");
        let mut args = vec!["update-index", "--assume-unchanged", "--"];
        args.extend(all.iter().copied());
        git(&repo, &args);
        let preview = working_tree_preview(s(&repo), &WorkingTreeAction::DiscardAll).unwrap();
        let done = ctrlgit_core::ops::discard_all_asked(s(&repo), &preview);
        assert!(done.is_ok(), "bin {bin}: {done:?}");
        let marks = git(&repo, &["ls-files", "-v"]);
        for name in &all {
            assert!(
                marks.lines().any(|l| l == format!("h {name}")),
                "bin {bin}: {name}: {marks}"
            );
        }
        assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "");
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

// ---------------------------------------------------------------------------------------------
// Staged deletion still on disk named as written over.
// ---------------------------------------------------------------------------------------------

/// A staged rename (`git mv a b`) and a new `a` of the user's: the restore to `HEAD` writes the
/// committed `a` over it.
#[test]
fn held_a_new_file_at_the_old_name_of_a_staged_rename_is_named_written_over() {
    let _one = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        for given in ["all", "f/a.txt", "f/"] {
            let area = Area::new("rename_old_name");
            let repo = area.0.join("repo");
            init(&repo);
            write(&repo, "f/a.txt", "committed\n");
            write(&repo, "top.txt", "t\n");
            commit_all(&repo, "base");
            git(&repo, &["mv", "f/a.txt", "f/b.txt"]);
            write(&repo, "f/a.txt", "mine, new\n");
            let action = if given == "all" {
                WorkingTreeAction::DiscardAll
            } else {
                WorkingTreeAction::DiscardFiles(vec![given.to_string()])
            };
            let preview = working_tree_preview(s(&repo), &action).unwrap();
            let note = preview.note().unwrap_or_default();
            assert!(preview.loses("f/a.txt"), "bin {bin} {given}: {preview:#?}");
            assert!(
                note.contains("'f/a.txt' is still in the folder"),
                "bin {bin} {given}: {note}"
            );
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

// ---------------------------------------------------------------------------------------------
// read_submodules without a gitlink.
// ---------------------------------------------------------------------------------------------

fn parent_with_submodule(area: &Area) -> PathBuf {
    let lib = area.0.join("lib");
    init(&lib);
    write(&lib, "x", "x\n");
    commit_all(&lib, "x");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "t", "t\n");
    commit_all(&repo, "t");
    git(&repo, &["submodule", "add", "-q", s(&lib), "sub"]);
    git(&repo, &["commit", "-qm", "sub"]);
    repo
}

fn listed(repo: &Path) -> Vec<String> {
    let status = git(
        repo,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=no",
            "--ignore-submodules=dirty",
        ],
    );
    ctrlgit_core::git::parse::read_submodules(
        s(repo),
        &ctrlgit_core::git::parse::parse_status(&status),
        false,
        None,
    )
    .into_iter()
    .map(|s| s.path)
    .collect()
}

/// `git rm --cached sub` (the gitlink out of the index, still in `HEAD`, `.gitmodules` kept):
/// git's `submodule status` lists nothing, and `git submodule update -- sub` fails; CtrlGit still
/// lists it (the `HEAD` gitlink counts), and its *Update* fails as the orphan entry did.
#[test]
fn finding_a_gitlink_removed_from_the_index_only_is_still_listed_and_update_fails() {
    let _one = one_at_a_time();
    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        let area = Area::new("rm_cached_sub");
        let repo = parent_with_submodule(&area);
        git(&repo, &["rm", "-q", "--cached", "sub"]);
        assert_eq!(git(&repo, &["submodule", "status"]), "");
        assert_eq!(listed(&repo), vec!["sub".to_string()], "inproc {inproc}");
        let update =
            ctrlgit_core::ops::update_submodules(s(&repo), Some(&["sub".to_string()]), true);
        assert!(update.is_err(), "inproc {inproc}: {update:?}");
    }
    ctrlgit_core::git::inproc::set_enabled(true);
}

// ---------------------------------------------------------------------------------------------
// Initialize and Open This Submodule with the clone still there.
// ---------------------------------------------------------------------------------------------

/// A submodule deinitialized (its clone kept in `.git/modules`), then a file of the user's in
/// its folder with the name of a file of the submodule's commit: *Initialize and Open This
/// Submodule* (`update_submodules(…, --init)`, what the click runs when the clone is there)
/// writes the commit's version over it with no word: git's `checkout -f` of a submodule never
/// checked out.
#[test]
fn finding_initialize_after_deinit_writes_over_a_users_file_in_the_folder() {
    let _one = one_at_a_time();
    let area = Area::new("init_after_deinit");
    let repo = parent_with_submodule(&area);
    ctrlgit_core::ops::deinit_submodule(s(&repo), "sub", true).expect("deinit");
    assert!(!repo.join("sub/.git").exists());
    let name = "sub";
    assert!(
        ctrlgit_core::ops::submodule_clone_dir(s(&repo), name)
            .unwrap()
            .is_some(),
        "the clone is kept: the click does not stop"
    );
    write(&repo, "sub/x", "MY OWN x, never committed\n");
    write(&repo, "sub/notes.txt", "mine\n");
    ctrlgit_core::ops::update_submodules(s(&repo), Some(&["sub".to_string()]), true)
        .expect("git runs and exits 0");
    assert_eq!(fs::read_to_string(repo.join("sub/x")).unwrap(), "x\n");
    assert_eq!(
        fs::read_to_string(repo.join("sub/notes.txt")).unwrap(),
        "mine\n"
    );
}

// ---------------------------------------------------------------------------------------------
// The in-process list with files marked Assume Unchanged: equal to git status in every shape.
// ---------------------------------------------------------------------------------------------

fn rows(text: &str) -> Vec<String> {
    let mut rows: Vec<String> = text
        .split('\0')
        .filter(|r| !r.is_empty())
        .map(str::to_string)
        .collect();
    rows.sort();
    rows
}

fn compare(repo: &Path, what: &str) -> Option<String> {
    let ours = match ctrlgit_core::git::inproc::status_porcelain(s(repo)) {
        Ok(out) => rows(&out),
        Err(why) => {
            eprintln!("FALLBACK {what}: {why}");
            return None;
        }
    };
    let theirs = rows(&git(repo, ctrlgit_core::git::parse::STATUS_ARGS));
    (ours != theirs).then(|| format!("{what}: in process {ours:?}\n git {theirs:?}"))
}

#[test]
fn finding_inproc_assumed_shapes_are_gits_but_an_unmarked_file_replaced_by_a_repository() {
    let _one = one_at_a_time();
    ctrlgit_core::git::inproc::set_enabled(true);
    let mut differences = Vec::new();
    for icase in ["false", "true"] {
        for shape in 0..14 {
            let area = Area::new("assumed_shape");
            let repo = area.0.join("repo");
            init(&repo);
            git(&repo, &["config", "core.ignoreCase", icase]);
            write(&repo, ".gitignore", "*.log\nignored/\n");
            write(&repo, "a", "a\n");
            write(&repo, "d/x", "x\n");
            write(&repo, "d/y", "y\n");
            write(&repo, "e/only", "only\n");
            write(&repo, "keep.txt", "k\n");
            commit_all(&repo, "base");
            git(
                &repo,
                &[
                    "update-index",
                    "--assume-unchanged",
                    "a",
                    "d/x",
                    "d/y",
                    "e/only",
                ],
            );
            let outside = area.0.join("outside");
            fs::create_dir_all(&outside).unwrap();
            write(&outside, "o1", "o\n");
            let what = match shape {
                0 => {
                    fs::remove_file(repo.join("a")).unwrap();
                    write(&repo, "a/inner.txt", "i\n");
                    "file replaced by folder"
                }
                1 => {
                    fs::remove_file(repo.join("a")).unwrap();
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(&outside, repo.join("a")).unwrap();
                    "file replaced by link to folder"
                }
                2 => {
                    fs::remove_dir_all(repo.join("d")).unwrap();
                    write(&repo, "d", "now a file\n");
                    "folder of assumed replaced by a file"
                }
                3 => {
                    fs::remove_dir_all(repo.join("d")).unwrap();
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(&outside, repo.join("d")).unwrap();
                    "folder of assumed replaced by link"
                }
                4 => {
                    fs::remove_dir_all(repo.join("e")).unwrap();
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(&outside, repo.join("e")).unwrap();
                    "folder of one assumed replaced by link"
                }
                5 => {
                    fs::remove_file(repo.join("a")).unwrap();
                    init(&repo.join("a"));
                    write(&repo, "a/r.txt", "r\n");
                    "file replaced by nested repository"
                }
                6 => {
                    write(&repo, "A", "upper case new\n");
                    "an untracked A beside assumed a"
                }
                7 => {
                    fs::remove_file(repo.join("a")).unwrap();
                    write(&repo, "a/x.log", "ignored inside\n");
                    "file replaced by folder of ignored"
                }
                8 => {
                    write(&repo, "d/new", "new\n");
                    fs::remove_file(repo.join("d/x")).unwrap();
                    write(&repo, "d/x/z", "z\n");
                    "assumed file in folder replaced by folder"
                }
                9 => {
                    fs::remove_dir_all(repo.join("d")).unwrap();
                    write(&repo, "D/x", "case\n");
                    "folder of assumed gone, D/ present"
                }
                10 => {
                    fs::remove_file(repo.join("e/only")).unwrap();
                    write(&repo, "e/only/deeper/f", "f\n");
                    "only assumed replaced by deep folder"
                }
                12 => {
                    fs::remove_file(repo.join("keep.txt")).unwrap();
                    init(&repo.join("keep.txt"));
                    write(&repo, "keep.txt/r.txt", "r\n");
                    "unmarked file replaced by nested repository (roadmap phase 4)"
                }
                13 => {
                    fs::remove_file(repo.join("keep.txt")).unwrap();
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(&outside, repo.join("keep.txt")).unwrap();
                    "unmarked file replaced by link to folder"
                }
                _ => {
                    fs::remove_file(repo.join("a")).unwrap();
                    write(&repo, "a/ignored/f", "f\n");
                    write(&repo, "a/kept", "k\n");
                    "file replaced by folder with an ignored folder"
                }
            };
            if let Some(d) = compare(&repo, &format!("ignoreCase={icase} {what}")) {
                differences.push(d);
            }
        }
    }
    // Every shape with an assumed entry is git's; the one left is the roadmap's (phase 4): an
    // unmarked file replaced by a repository of the user's lists `?? keep.txt/`, git does not.
    assert_eq!(differences.len(), 2, "{}", differences.join("\n"));
    assert!(
        differences.iter().all(|d| d.contains("roadmap phase 4")),
        "{}",
        differences.join("\n")
    );
}

/// A submodule moved with `git mv` (the rename staged, `.gitmodules` staged with the new path):
/// still listed, at its new path, both ways of reading.
#[test]
fn held_a_submodule_moved_with_git_mv_is_listed_at_its_new_path() {
    let _one = one_at_a_time();
    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        let area = Area::new("mv_sub");
        let repo = parent_with_submodule(&area);
        git(&repo, &["mv", "sub", "moved"]);
        assert_eq!(listed(&repo), vec!["moved".to_string()], "inproc {inproc}");
    }
    ctrlgit_core::git::inproc::set_enabled(true);
}

/// A restore of `f` where a folder `f/` of the user's stands now (the file deleted, a folder
/// made there): what the restore does with the bin off and on, and what it reports.
#[test]
fn held_a_restore_with_a_folder_where_the_file_goes_reports_the_bin_it_used() {
    let _one = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("restore_folder_in_way");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "f", "committed\n");
        write(&repo, "top", "t\n");
        commit_all(&repo, "base");
        git(&repo, &["rm", "-q", "f"]);
        write(&repo, "f/a", "mine\n");
        let uncommitted =
            ctrlgit_core::ops::uncommitted_paths(s(&repo), &["f".to_string()]).unwrap();
        let done = ctrlgit_core::ops::restore_file_reporting(s(&repo), "HEAD", "f", true);
        // The question names `f/a` (`also`), and the binned flag is what the bin did.
        assert_eq!(uncommitted, ["f", "f/a"]);
        let done = done.expect("restored");
        assert_eq!(done.binned, bin);
        assert!(repo.join("f").is_file() && !repo.join("f/a").exists());
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// A submodule's gitlink marked Assume Unchanged with a staged commit: Discard all changes puts the
/// submodule back, and the mark goes.
#[test]
fn finding_a_marked_gitlink_with_a_staged_commit_loses_its_mark_in_discard_all() {
    let _one = one_at_a_time();
    let area = Area::new("marked_gitlink");
    let repo = parent_with_submodule(&area);
    let sub = repo.join("sub");
    git(&sub, &["config", "user.name", "T"]);
    git(&sub, &["config", "user.email", "t@example.invalid"]);
    write(&sub, "x", "new\n");
    commit_all(&sub, "new");
    git(&repo, &["add", "sub"]);
    git(&repo, &["update-index", "--assume-unchanged", "sub"]);
    let preview = working_tree_preview(s(&repo), &WorkingTreeAction::DiscardAll).unwrap();
    let done = ctrlgit_core::ops::discard_all_asked(s(&repo), &preview);
    assert!(done.is_ok(), "{done:?}");
    // 577b0d7 marks a file again after the reset, never a gitlink (the guard's diff skips them):
    // the mark of the submodule is gone.
    assert_eq!(git(&repo, &["ls-files", "-v", "sub"]), "H sub\n");
}
