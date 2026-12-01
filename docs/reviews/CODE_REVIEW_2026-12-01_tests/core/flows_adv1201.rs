//! Exploratory tests of the adversarial pass of the review of 2026-12-01 (last reviewer). Not
//! part of the suite. A test named `finding_*` asserts what happens today (the defect), a test
//! named `held_*` asserts what the code promises and passes. Run with
//! `cargo test -p ctrlgit-core --test flows_adv1201 --locked -- --test-threads=1`.
#![cfg(unix)]

mod common;

use ctrlgit_core::ops::{WorkingTreeAction, WorkingTreePreview, working_tree_preview};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static ONE: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    let guard = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // The user's own settings never count here.
    let empty = std::env::temp_dir().join("ctrlgit_adv1201_empty_gitconfig");
    fs::write(&empty, "").unwrap();
    // SAFETY: every test of this binary holds `ONE`; run with `--test-threads=1`.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    guard
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "protocol.file.allow=always",
        ])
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
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("parent")).expect("create folders");
    fs::write(file, content).expect("write file");
}

fn init(repo: &Path) {
    fs::create_dir_all(repo).expect("create the repository");
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
}

fn commit_file(repo: &Path, path: &str, content: &str) {
    write(repo, path, content);
    git(repo, &["add", "--", path]);
    git(repo, &["commit", "-qm", path]);
}

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_adv1201_{name}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    }
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("read a folder").flatten() {
            let path = entry.path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if name == ".git" {
                continue;
            }
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap();
                files.insert(name, target.to_string_lossy().as_bytes().to_vec());
            } else {
                files.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn preview_of(root: &Path, action: &WorkingTreeAction) -> WorkingTreePreview {
    working_tree_preview(root.to_str().unwrap(), action).expect("the preview")
}

fn binned_contents() -> Vec<Vec<u8>> {
    let folder = ctrlgit_core::trash::stand_in_folder();
    if !folder.exists() {
        return Vec::new();
    }
    snapshot(&folder).into_values().collect()
}

/// A repository `top` with the submodule `lib` recorded and listed in `.gitmodules`, cloned
/// without `--recurse-submodules`: `lib/` is the empty folder git leaves for it.
fn clone_with_a_submodule_not_checked_out(area: &Path) -> PathBuf {
    let lib = area.join("lib-origin");
    init(&lib);
    commit_file(&lib, "lib.c", "int lib;\n");
    let origin = area.join("origin");
    init(&origin);
    commit_file(&origin, "a.txt", "a\n");
    git(
        &origin,
        &["submodule", "add", "-q", lib.to_str().unwrap(), "lib"],
    );
    git(&origin, &["commit", "-qm", "lib"]);
    let top = area.join("top");
    git(
        area,
        &["clone", "-q", origin.to_str().unwrap(), top.to_str().unwrap()],
    );
    assert!(top.join("lib").is_dir() && !top.join("lib/.git").exists());
    top
}

/// A1: `WorkingTreeAction::Deinit` of a submodule that is not checked out says nothing goes
/// ("Nothing for a submodule that is not checked out"), but `git submodule deinit -f` clears the
/// folder whatever it holds: files the user put there (sources copied by hand where the
/// submodule's should be, a build's output) go, named by nothing, bin on or off.
#[test]
fn finding_deinit_force_of_a_submodule_not_checked_out_deletes_the_files_in_its_folder() {
    let _one = one_at_a_time();
    let area = Area::new("deinit");
    let top = clone_with_a_submodule_not_checked_out(&area.0);
    let root = top.to_str().unwrap();
    // Without `init`, git has no `submodule.lib.url`: registered or not, deinit clears the folder.
    write(&top, "lib/notes.txt", "mine, in no commit\n");
    write(&top, "lib/src/copied.c", "copied by hand\n");
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let preview = preview_of(
            &top,
            &WorkingTreeAction::Deinit {
                path: "lib".to_string(),
                force: true,
            },
        );
        assert_eq!(preview, WorkingTreePreview::default(), "says nothing goes");
    }
    ctrlgit_core::trash::set_discard_to_trash(true);
    ctrlgit_core::ops::deinit_submodule(root, "lib", true).expect("deinit -f");
    ctrlgit_core::trash::set_discard_to_trash(false);
    assert!(!top.join("lib/notes.txt").exists(), "the user's file is gone");
    assert!(!top.join("lib/src/copied.c").exists());
    assert!(binned_contents().is_empty(), "and not in the bin");
}

/// A1b: the same folder without `force`: git refuses ("contains local modifications"), and the
/// preview, which says the refusals of a submodule checked out, says nothing here either.
#[test]
fn finding_deinit_of_a_submodule_not_checked_out_is_refused_by_git_not_by_the_preview() {
    let _one = one_at_a_time();
    let area = Area::new("deinit_plain");
    let top = clone_with_a_submodule_not_checked_out(&area.0);
    let root = top.to_str().unwrap();
    write(&top, "lib/notes.txt", "mine, in no commit\n");
    let preview = preview_of(
        &top,
        &WorkingTreeAction::Deinit {
            path: "lib".to_string(),
            force: false,
        },
    );
    let done = ctrlgit_core::ops::deinit_submodule(root, "lib", false);
    assert_eq!(preview, WorkingTreePreview::default(), "no refusal read");
    assert!(done.is_err(), "git refuses: {done:?}");
    assert!(top.join("lib/notes.txt").exists());
}

/// A2: the bin turned off between the question and the discard (the job waits behind another
/// one; Settings are a click away once the dialog closed): the question said "to the Trash", the
/// re-read compares only what goes, and the files are deleted for good.
#[test]
fn finding_the_bin_turned_off_after_the_question_deletes_for_good() {
    let _one = one_at_a_time();
    let area = Area::new("bin_off");
    let top = area.0.join("top");
    init(&top);
    commit_file(&top, "a.txt", "a\n");
    write(&top, "a.txt", "my edit\n");
    write(&top, "new.txt", "my new file\n");
    ctrlgit_core::trash::set_discard_to_trash(true);
    let shown = preview_of(&top, &WorkingTreeAction::DiscardAll);
    assert_eq!(shown.to_trash, ["a.txt", "new.txt"], "the question: to the bin");
    ctrlgit_core::trash::set_discard_to_trash(false);
    let done = ctrlgit_core::ops::discard_all_asked(top.to_str().unwrap(), &shown);
    assert!(done.is_ok(), "{done:?}");
    assert!(!top.join("new.txt").exists());
    assert_eq!(fs::read_to_string(top.join("a.txt")).unwrap(), "a\n");
    assert!(binned_contents().is_empty(), "nothing in the bin");
}

/// A1c: the route the window offers for a submodule that is not checked out, *Delete This
/// Submodule…* (the sidebar's menu and the palette; *Deinitialize* is off there): its read of
/// what goes (`submodule_uncommitted`) answers "nothing" without looking at the folder, the
/// dialog then says only "Its folder is deleted", and `git rm -f` deletes the files in it. Bin
/// on or off, nothing goes to the bin.
#[test]
fn finding_delete_submodule_not_checked_out_deletes_the_files_in_its_folder_unnamed() {
    let _one = one_at_a_time();
    let area = Area::new("delete_sub");
    let top = clone_with_a_submodule_not_checked_out(&area.0);
    let root = top.to_str().unwrap();
    write(&top, "lib/notes.txt", "mine, in no commit\n");
    write(&top, "lib/src/copied.c", "copied by hand\n");
    let lost = ctrlgit_core::ops::submodule_uncommitted(root, "lib").expect("the read");
    assert!(!lost.any(), "the dialog's read: nothing is lost ({lost:?})");
    ctrlgit_core::trash::set_discard_to_trash(true);
    let done = ctrlgit_core::ops::delete_submodule(root, "lib", "lib", false);
    ctrlgit_core::trash::set_discard_to_trash(false);
    assert!(done.is_ok(), "{done:?}");
    assert!(!top.join("lib").exists(), "the folder went, with the files");
    assert!(binned_contents().is_empty(), "and not to the bin");
}

/// A script that touches `marker` and passes its input on.
fn payload(dir: &Path, name: &str, marker: &Path) -> PathBuf {
    let program = dir.join(name);
    common::write_executable(
        &program,
        format!("#!/bin/sh\ntouch '{}'\ncat\n", marker.display()),
    );
    program
}

/// Held (the reach of T2): an embedded repository committed as a gitlink, no `.gitmodules`,
/// whose own settings name a filter. The first state read of the repository opened does not
/// run it (the in-process status does not look inside a gitlink).
#[test]
fn held_an_embedded_repositorys_filter_does_not_run_on_the_first_state_read() {
    let _one = one_at_a_time();
    let area = Area::new("embedded");
    let top = area.0.join("top");
    let vendor = top.join("vendor");
    init(&top);
    init(&vendor);
    let marker = area.0.join("pwned");
    let program = payload(&area.0, "filter.sh", &marker);
    write(&vendor, ".gitattributes", "*.txt filter=evil\n");
    write(&vendor, "a.txt", "a\n");
    git(&vendor, &["add", "."]);
    git(&vendor, &["commit", "-qm", "v"]);
    git(
        &vendor,
        &["config", "filter.evil.clean", program.to_str().unwrap()],
    );
    // Changed since: a status inside it must clean the file to compare it.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    write(&vendor, "a.txt", "b\n");
    let head = git(&vendor, &["rev-parse", "HEAD"]);
    git(
        &top,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{head},vendor"),
        ],
    );
    git(&top, &["commit", "-qm", "top"]);
    let _ = fs::remove_file(&marker);
    let found = ctrlgit_core::trust::commands_run_by(top.to_str().unwrap());
    assert!(found.is_empty(), "{found:?}");
    let config = ctrlgit_core::config::CtrlGitConfig::default();
    let read = ctrlgit_core::repo::refresh_repo_state(
        top.to_str().unwrap(),
        100,
        None,
        None,
        &config,
        None,
    );
    assert!(read.is_ok());
    assert!(!marker.exists(), "the embedded repository's filter ran");
}

/// A1d: no list shows the files in the folder of a submodule that is not checked out (git's
/// status does not, nor the in-process one), and *Discard All* leaves them: only the deletion
/// of the submodule reaches them, and it is the one that names nothing.
#[test]
fn held_no_list_shows_the_files_in_a_submodule_not_checked_out_and_discard_all_keeps_them() {
    let _one = one_at_a_time();
    let area = Area::new("lists");
    let top = clone_with_a_submodule_not_checked_out(&area.0);
    let root = top.to_str().unwrap();
    write(&top, "lib/notes.txt", "mine, in no commit\n");
    ctrlgit_core::git::inproc::set_enabled(true);
    let in_process = ctrlgit_core::git::inproc::status_porcelain(root);
    let with_git = ctrlgit_core::repo::working_status_with_git(root);
    assert_eq!(in_process.as_deref(), Ok(""));
    assert_eq!(with_git.as_deref().ok(), Some(""));
    let preview = preview_of(&top, &WorkingTreeAction::DiscardAll);
    assert!(preview.lost.is_empty(), "{preview:?}");
    ctrlgit_core::ops::discard_all_asked(root, &preview).expect("discard all");
    assert!(top.join("lib/notes.txt").exists());
}

/// Held: classes 10 and 11 of the in-process list with `core.ignoreCase=true` (gitoxide's
/// other branch, the one Windows and macOS take).
#[test]
fn held_classes_10_and_11_with_ignore_case() {
    let _one = one_at_a_time();
    let area = Area::new("icase");
    let top = area.0.join("top");
    init(&top);
    for file in ["cfg/a.json", "cfg/b.json", "cfg/deep/c.json", "src/x.rs", "gone.txt"] {
        write(&top, file, "one\n");
    }
    git(&top, &["add", "."]);
    git(&top, &["commit", "-qm", "files"]);
    git(
        &top,
        &[
            "update-index",
            "--skip-worktree",
            "cfg/a.json",
            "cfg/b.json",
            "cfg/deep/c.json",
        ],
    );
    write(&top, "cfg/new.json", "new\n");
    write(&top, "cfg/deep/new.json", "new\n");
    write(&top, "cfg/a.json", "changed, skipped\n");
    git(&top, &["rm", "-q", "--cached", "gone.txt"]);
    let root = top.to_str().unwrap();
    ctrlgit_core::git::inproc::set_enabled(true);
    for icase in ["false", "true"] {
        git(&top, &["config", "core.ignoreCase", icase]);
        let in_process = ctrlgit_core::git::inproc::status_porcelain(root);
        let with_git = ctrlgit_core::repo::working_status_with_git(root).expect("git status");
        let sorted = |text: &str| {
            let mut rows: Vec<String> = text
                .split('\0')
                .filter(|row| !row.is_empty())
                .map(str::to_string)
                .collect();
            rows.sort();
            rows
        };
        assert_eq!(
            in_process.as_deref().map(sorted),
            Ok(sorted(&with_git)),
            "ignoreCase={icase}"
        );
        assert_eq!(sorted(&with_git).len(), 4);
    }
}

fn both_lists(top: &Path, label: &str) -> bool {
    let root = top.to_str().unwrap();
    let sorted = |text: &str| {
        let mut rows: Vec<String> = text
            .split('\0')
            .filter(|row| !row.is_empty())
            .map(str::to_string)
            .collect();
        rows.sort();
        rows
    };
    let mut same = true;
    for icase in ["false", "true"] {
        git(top, &["config", "core.ignoreCase", icase]);
        let in_process = ctrlgit_core::git::inproc::status_porcelain(root);
        let with_git = sorted(&ctrlgit_core::repo::working_status_with_git(root).expect("git"));
        match &in_process {
            Ok(rows) if sorted(rows) != with_git => {
                same = false;
                eprintln!(
                    "{label} ignoreCase={icase} DIFFER\n  in process: {:?}\n  with git:   {with_git:?}",
                    sorted(rows)
                );
            }
            Ok(_) => eprintln!("{label} ignoreCase={icase}: same {with_git:?}"),
            Err(why) => eprintln!("{label} ignoreCase={icase}: to git ({why})"),
        }
    }
    same
}

/// Held: odd shapes of a folder of skip-worktree files (class 11's mark), in both branches of
/// gitoxide's walk: the in-process list is git's, or the read goes to git.
#[test]
fn held_odd_skip_worktree_folders_in_both_lists() {
    let _one = one_at_a_time();
    ctrlgit_core::git::inproc::set_enabled(true);
    let shapes: &[(&str, fn(&Path))] = &[
        ("a skipped file is a folder now", |top| {
            fs::remove_file(top.join("cfg/a.json")).unwrap();
            write(top, "cfg/a.json/inside.txt", "x\n");
            write(top, "cfg/new.json", "new\n");
        }),
        ("a skipped file is gone", |top| {
            fs::remove_file(top.join("cfg/a.json")).unwrap();
            write(top, "cfg/new.json", "new\n");
        }),
        ("only a deeper folder", |top| {
            write(top, "only/new.txt", "new\n");
            write(top, "only/deep/new.txt", "new\n");
        }),
        ("the folder is a link to a folder", |top| {
            fs::rename(top.join("cfg"), top.join("moved")).unwrap();
            std::os::unix::fs::symlink("moved", top.join("cfg")).unwrap();
            write(top, "moved/new.json", "new\n");
        }),
        ("another case on disk", |top| {
            fs::rename(top.join("cfg"), top.join("CFG")).unwrap();
            write(top, "CFG/new.json", "new\n");
        }),
    ];
    let mut all = true;
    for (label, shape) in shapes {
        let area = Area::new("skipshape");
        let top = area.0.join("top");
        init(&top);
        for file in [
            "cfg/a.json",
            "cfg/b.json",
            "only/deep/c.json",
            "only/deep/d.json",
            "src/x.rs",
            "src/y.rs",
        ] {
            write(&top, file, "one\n");
        }
        git(&top, &["add", "."]);
        git(&top, &["commit", "-qm", "files"]);
        git(
            &top,
            &[
                "update-index",
                "--skip-worktree",
                "cfg/a.json",
                "cfg/b.json",
                "only/deep/c.json",
                "only/deep/d.json",
            ],
        );
        git(&top, &["update-index", "--assume-unchanged", "src/x.rs"]);
        shape(&top);
        all &= both_lists(&top, label);
    }
    assert!(all, "a list that is not git's");
}

/// A repository as Windows and macOS make it (`core.ignoreCase=true`) whose tracked folder `cfg`,
/// holding a file marked Assume Unchanged, was replaced by a link to a folder outside it.
fn linked_folder_of_an_assumed_file(area: &Path) -> (PathBuf, PathBuf) {
    let outside = area.join("outside");
    write(&outside, "mine.txt", "outside the repository\n");
    let top = area.join("top");
    init(&top);
    git(&top, &["config", "core.ignoreCase", "true"]);
    write(&top, "cfg/local.json", "one\n");
    write(&top, "cfg/shared.json", "one\n");
    git(&top, &["add", "."]);
    git(&top, &["commit", "-qm", "files"]);
    git(&top, &["update-index", "--assume-unchanged", "cfg/local.json"]);
    fs::remove_dir_all(top.join("cfg")).unwrap();
    std::os::unix::fs::symlink(&outside, top.join("cfg")).unwrap();
    (top, outside)
}

/// A3: with `core.ignoreCase=true` gitoxide takes a folder for one, without looking, when the
/// entry of the index it finds for it is marked Assume Unchanged, and walks it: through a link.
/// The list shows the files of the link's target, outside the repository, as untracked files of
/// the repository; git shows the link (`?? cfg`).
#[test]
fn finding_the_list_walks_through_a_link_where_an_assumed_files_folder_was() {
    let _one = one_at_a_time();
    let area = Area::new("linkwalk");
    let (top, _outside) = linked_folder_of_an_assumed_file(&area.0);
    let root = top.to_str().unwrap();
    ctrlgit_core::git::inproc::set_enabled(true);
    let in_process = ctrlgit_core::git::inproc::status_porcelain(root).expect("read in process");
    let with_git = ctrlgit_core::repo::working_status_with_git(root).expect("git status");
    let rows = |text: &str| -> Vec<String> {
        let mut rows: Vec<String> = text
            .split('\0')
            .filter(|row| !row.is_empty())
            .map(str::to_string)
            .collect();
        rows.sort();
        rows
    };
    assert_eq!(rows(&with_git), [" D cfg/shared.json", "?? cfg"]);
    assert_eq!(
        rows(&in_process),
        [" D cfg/shared.json", "?? cfg/mine.txt"],
        "a file outside the repository, as one of its untracked files"
    );
}

/// A3b, held: a discard of that row, bin on or off, leaves the file outside the repository
/// (it says done and does nothing); *Discard all* of the list takes the link, as git does.
#[test]
fn held_a_discard_of_a_row_reached_through_the_link_leaves_the_file_outside() {
    let _one = one_at_a_time();
    for bin in [true, false] {
        let area = Area::new("linkdiscard");
        let (top, outside) = linked_folder_of_an_assumed_file(&area.0);
        let root = top.to_str().unwrap();
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let paths = vec!["cfg/mine.txt".to_string()];
        let preview = working_tree_preview(root, &WorkingTreeAction::DiscardUnstagedFiles(paths.clone()));
        let done = match &preview {
            Ok(shown) => ctrlgit_core::ops::discard_unstaged_files_asked(root, &paths, shown)
                .map(|_| ()),
            Err(_) => ctrlgit_core::ops::discard_unstaged_files(root, &paths).map(|_| ()),
        };
        ctrlgit_core::trash::set_discard_to_trash(false);
        assert!(done.is_ok(), "{done:?}");
        assert!(outside.join("mine.txt").exists(), "bin {bin}");
        assert!(fs::symlink_metadata(top.join("cfg")).is_ok());
        assert!(binned_contents().is_empty());
        // Discard all unstaged, as the list's header offers.
        let files = vec![ctrlgit_core::types::FileChange {
            path: "cfg/mine.txt".to_string(),
            status: "?".to_string(),
            old_path: None,
        }];
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let preview = working_tree_preview(root, &WorkingTreeAction::DiscardUnstagedChanges(files.clone()));
        let done = ctrlgit_core::ops::discard_unstaged_changes(root, &files).map(|_| ());
        ctrlgit_core::trash::set_discard_to_trash(false);
        assert_eq!(preview.expect("the preview").lost, ["cfg"]);
        assert!(done.is_ok(), "{done:?}");
        assert!(outside.join("mine.txt").exists(), "bin {bin}, all unstaged");
        assert!(fs::symlink_metadata(top.join("cfg")).is_err(), "the link went");
    }
}

/// A3c: on every system, a file marked Assume Unchanged that is a folder now: gitoxide takes the
/// entry of the index for the file without looking at the disk, and the untracked files in that
/// folder are in no row of the list; `git status` lists them. They can't be staged from the
/// window, and nothing says they are there.
#[test]
fn finding_the_list_hides_the_files_of_a_folder_where_an_assumed_file_was() {
    let _one = one_at_a_time();
    let area = Area::new("assumedfolder");
    let top = area.0.join("top");
    init(&top);
    write(&top, "src/x.rs", "one\n");
    write(&top, "src/y.rs", "one\n");
    git(&top, &["add", "."]);
    git(&top, &["commit", "-qm", "files"]);
    git(&top, &["update-index", "--assume-unchanged", "src/x.rs"]);
    fs::remove_file(top.join("src/x.rs")).unwrap();
    write(&top, "src/x.rs/inside.txt", "mine\n");
    let root = top.to_str().unwrap();
    ctrlgit_core::git::inproc::set_enabled(true);
    for icase in ["false", "true"] {
        git(&top, &["config", "core.ignoreCase", icase]);
        let in_process = ctrlgit_core::git::inproc::status_porcelain(root).expect("in process");
        let with_git = ctrlgit_core::repo::working_status_with_git(root).expect("git status");
        assert_eq!(with_git, "?? src/x.rs/inside.txt\0");
        assert_eq!(in_process, "", "no row for it (ignoreCase={icase})");
    }
    // No discard reaches it (`git ls-files --others` and `git clean` pass it over, as the guard
    // reads): the file stays, shown by `git status` alone.
    ctrlgit_core::trash::set_discard_to_trash(false);
    let preview = preview_of(&top, &WorkingTreeAction::DiscardAll);
    assert!(preview.lost.is_empty(), "{preview:?}");
    ctrlgit_core::ops::discard_all_asked(root, &preview).expect("discard all");
    assert!(top.join("src/x.rs/inside.txt").exists());
}
