//! The preview of what an action does to the working tree (`ops::working_tree_preview`, the
//! restructuring's phase 2): read without changing anything (with the bin on too, where the guard
//! used to move files to the bin as it read), naming what a list of changes does not show, and
//! read again by the action, which stops when it would now lose what the confirmation did not
//! name (*changed since the question*). Every test holds the action to its preview: nothing it
//! does not name as lost goes.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{KeptWhy, WorkingTreeAction, WorkingTreePreview, working_tree_preview};
use ctrlgit_core::types::FileChange;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin's switch is one for the process: the tests that turn it take turns.
static BIN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_preview_{name}_{}_{nanos}_{}",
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

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

fn init(repo: &Path) {
    fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
    // No maintenance started by a commit, in the background: its `maintenance.lock` in a nested
    // repository's `.git` came and went while a test compared the working tree before and after
    // a preview.
    git(repo, &["config", "maintenance.auto", "false"]);
    git(repo, &["config", "gc.auto", "0"]);
}

fn commit_all(repo: &Path, message: &str) {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", message]);
}

/// A repository with what no list of changes shows, beside changes it does show:
///
/// - committed `a.txt` and `dir/b.txt`, changed; `dir/local.cfg` marked Assume Unchanged and
///   `dir/skip.cfg` marked Skip Worktree, both changed;
/// - untracked: `new.txt`; `junk/`, a folder whose `.git` git does not open, with a file;
///   `remotes/mirror.git/`, a bare repository, beside `remotes/readme.txt`; `tools/nested/`, a
///   repository of its own, beside `tools/loose.txt`; `build/out.txt` beside the ignored
///   `build/x.log`.
fn repository(area: &Area) -> PathBuf {
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, ".gitignore", "*.log\n");
    write(&repo, "a.txt", "a\n");
    write(&repo, "dir/b.txt", "b\n");
    write(&repo, "dir/local.cfg", "committed\n");
    write(&repo, "dir/skip.cfg", "committed\n");
    commit_all(&repo, "base");
    git(
        &repo,
        &["update-index", "--assume-unchanged", "dir/local.cfg"],
    );
    git(&repo, &["update-index", "--skip-worktree", "dir/skip.cfg"]);
    write(&repo, "dir/local.cfg", "my local settings\n");
    write(&repo, "dir/skip.cfg", "my skipped settings\n");
    write(&repo, "a.txt", "a, changed\n");
    write(&repo, "dir/b.txt", "b, changed\n");
    write(&repo, "new.txt", "new\n");
    let broken = repo.join("junk/.git");
    fs::create_dir_all(broken.join("objects/aa")).unwrap();
    fs::create_dir_all(broken.join("refs")).unwrap();
    fs::write(broken.join("objects/aa/object"), "an object").unwrap();
    write(&repo, "junk/work.txt", "inside the broken repository\n");
    fs::create_dir_all(repo.join("remotes")).unwrap();
    git(
        &repo.join("remotes"),
        &["init", "-q", "--bare", "mirror.git"],
    );
    write(&repo, "remotes/readme.txt", "untracked\n");
    let nested = repo.join("tools/nested");
    init(&nested);
    write(&nested, "n.txt", "n\n");
    commit_all(&nested, "nested");
    write(&repo, "tools/loose.txt", "untracked\n");
    write(&repo, "build/out.txt", "built\n");
    write(&repo, "build/x.log", "ignored\n");
    repo
}

/// Every file under `root` (its own `.git` aside, but the `.git` of every repository in it) with
/// its content.
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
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
                files.insert(
                    name,
                    fs::read_link(&path)
                        .unwrap()
                        .to_string_lossy()
                        .as_bytes()
                        .to_vec(),
                );
            } else {
                files.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// The working tree, the index and the bin: what a preview must leave as they are.
fn state(repo: &Path) -> (BTreeMap<String, Vec<u8>>, String, Vec<String>) {
    let bin = ctrlgit_core::trash::stand_in_folder();
    let mut binned: Vec<String> = fs::read_dir(&bin)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    binned.sort();
    (snapshot(repo), git(repo, &["ls-files", "-s", "-v"]), binned)
}

/// The invariant: every file whose content changed or that went is one the preview named as lost.
fn lost_only_what_it_named(
    action: &str,
    before: &BTreeMap<String, Vec<u8>>,
    repo: &Path,
    preview: &WorkingTreePreview,
) {
    let after = snapshot(repo);
    for (path, content) in before {
        if after.get(path) != Some(content) {
            assert!(
                preview.loses(path),
                "{action}: '{path}' was lost, not named: {preview:#?}"
            );
        }
    }
}

/// The rows of the list of unstaged files, as the app shows them.
fn unstaged_rows(repo: &Path) -> Vec<FileChange> {
    git(
        repo,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )
    .split('\0')
    .filter(|entry| entry.len() > 3)
    .filter(|entry| &entry[1..2] != " " || entry.starts_with('?'))
    .map(|entry| FileChange {
        status: if entry.starts_with('?') {
            "?".to_string()
        } else {
            entry[1..2].to_string()
        },
        path: entry[3..].to_string(),
        old_path: None,
    })
    .collect()
}

/// The preview of *Discard All Unstaged* changes nothing, with the bin off and on (where the
/// guard moved files to the bin as it read, before this phase), and names what the list on screen
/// does not show: the broken and bare repositories and the nested one it keeps, the files marked
/// Assume Unchanged and Skip Worktree, the ignored file that keeps its folder. The discard then
/// loses only what it named.
#[test]
fn a_discard_preview_changes_nothing_and_names_what_the_list_does_not_show() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("names");
        let repo = repository(&area);
        let root = repo.to_str().unwrap();
        let rows = unstaged_rows(&repo);
        let before = state(&repo);
        let action = WorkingTreeAction::DiscardUnstagedChanges(rows.clone());
        let preview = working_tree_preview(root, &action).expect("the preview");
        assert_eq!(
            state(&repo),
            before,
            "bin {bin}: the preview changed something"
        );

        assert_eq!(preview.refusal, None);
        for (path, why) in [
            ("junk/", KeptWhy::BrokenRepository),
            ("remotes/mirror.git/", KeptWhy::BareRepository),
            ("tools/nested/", KeptWhy::Repository),
            ("dir/local.cfg", KeptWhy::AssumeUnchanged),
            ("dir/skip.cfg", KeptWhy::SkipWorktree),
            ("build/x.log", KeptWhy::Ignored),
        ] {
            assert!(
                preview.kept_for(why).contains(&path),
                "bin {bin}: '{path}' not kept as {why:?}: {preview:#?}"
            );
            assert!(!preview.loses(path), "bin {bin}: {path}: {preview:#?}");
        }
        for path in [
            "a.txt",
            "dir/b.txt",
            "new.txt",
            "tools/loose.txt",
            "build/out.txt",
            "remotes/readme.txt",
        ] {
            assert!(preview.loses(path), "bin {bin}: {path}: {preview:#?}");
        }
        assert!(!preview.loses("junk/work.txt"), "{preview:#?}");
        assert_eq!(
            preview.to_trash.contains(&"a.txt".to_string()),
            bin,
            "{preview:#?}"
        );
        let note = preview.note().expect("a note");
        for named in [
            "'junk/'",
            "'remotes/mirror.git/'",
            "'dir/local.cfg'",
            "'build/x.log'",
        ] {
            assert!(note.contains(named), "bin {bin}: {named}: {note}");
        }

        let snapshot_before = snapshot(&repo);
        let result = ctrlgit_core::ops::discard_unstaged_changes_asked(root, &rows, &preview);
        assert!(
            matches!(&result, Ok(_) | Err(AppError::PartlyDone(_))),
            "bin {bin}: {result:?}"
        );
        lost_only_what_it_named("Discard All Unstaged", &snapshot_before, &repo, &preview);
        assert!(!repo.join("new.txt").exists(), "bin {bin}");
        assert_eq!(
            fs::read_to_string(repo.join("dir/local.cfg")).unwrap(),
            "my local settings\n"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// A file that appears after the question, where the discard deletes, is not lost: the discard
/// reads again before its first command and stops, saying the working tree changed since the
/// question; nothing is touched, not the bin either. Asked again, it goes.
#[test]
fn a_discard_stops_when_it_would_lose_what_the_question_did_not_name() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("changed_since");
        let repo = repository(&area);
        let root = repo.to_str().unwrap();
        let rows = unstaged_rows(&repo);
        let shown = working_tree_preview(
            root,
            &WorkingTreeAction::DiscardUnstagedChanges(rows.clone()),
        )
        .unwrap();
        write(
            &repo,
            "tools/written-since.txt",
            "saved after the question\n",
        );
        let before = state(&repo);
        let refused = ctrlgit_core::ops::discard_unstaged_changes_asked(root, &rows, &shown)
            .expect_err("changed since the question");
        let AppError::Refused(message) = &refused else {
            panic!("bin {bin}: {refused:?}");
        };
        assert!(
            message
                .starts_with("Nothing was discarded: the working tree changed since the question")
                && message.contains("'tools/written-since.txt'"),
            "bin {bin}: {message}"
        );
        assert_eq!(state(&repo), before, "bin {bin}: something was touched");

        // The other discards read again the same way.
        let shown_all = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
        let shown_files = working_tree_preview(
            root,
            &WorkingTreeAction::DiscardUnstagedFiles(vec!["tools/".to_string()]),
        )
        .unwrap();
        write(&repo, "tools/again.txt", "saved after the question\n");
        let before = state(&repo);
        for refused in [
            ctrlgit_core::ops::discard_all_asked(root, &shown_all).map(|_| ()),
            ctrlgit_core::ops::discard_unstaged_files_asked(
                root,
                &["tools/".to_string()],
                &shown_files,
            )
            .map(|_| ()),
        ] {
            assert!(
                matches!(&refused, Err(AppError::Refused(message))
                    if message.contains("changed since the question")
                        && message.contains("'tools/again.txt'")),
                "bin {bin}: {refused:?}"
            );
        }
        assert_eq!(state(&repo), before, "bin {bin}: something was touched");

        // Asked again, with what it reads now.
        let shown = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
        let snapshot_before = snapshot(&repo);
        let done = ctrlgit_core::ops::discard_all_asked(root, &shown);
        assert!(
            matches!(&done, Ok(_) | Err(AppError::PartlyDone(_))),
            "{done:?}"
        );
        lost_only_what_it_named("Discard All", &snapshot_before, &repo, &shown);
        assert!(!repo.join("tools/again.txt").exists());
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// A file changed since the question, already named, does not stop the discard: only what the
/// question did not name does.
#[test]
fn a_file_changed_again_after_the_question_is_still_what_it_named() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("named_again");
    let repo = repository(&area);
    let root = repo.to_str().unwrap();
    let paths = vec!["a.txt".to_string(), "new.txt".to_string()];
    let shown = working_tree_preview(
        root,
        &WorkingTreeAction::DiscardUnstagedFiles(paths.clone()),
    )
    .unwrap();
    write(&repo, "a.txt", "changed once more\n");
    write(&repo, "new.txt", "edited\n");
    ctrlgit_core::ops::discard_unstaged_files_asked(root, &paths, &shown).expect("discarded");
    assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "a\n");
    assert!(!repo.join("new.txt").exists());
}

/// The other actions of the guard: each preview changes nothing, and each action loses only
/// what its preview named. A restore over a folder of the user's where the file goes names the
/// folder; the checkout's autostash is refused before it runs when a broken repository would go;
/// `deinit` names the submodule's folder; *Undo Stash Apply* names the files it takes back.
#[test]
fn every_action_with_a_preview_loses_only_what_it_names() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);

        // Restore of a file whose path is a folder of the user's now.
        {
            let area = Area::new("restore");
            let repo = repository(&area);
            let root = repo.to_str().unwrap();
            fs::remove_file(repo.join("a.txt")).unwrap();
            write(&repo, "a.txt/notes.md", "the user's notes\n");
            let action = WorkingTreeAction::Restore {
                rev: "HEAD".to_string(),
                paths: vec!["a.txt".to_string()],
                remove_if_absent: false,
            };
            let before = state(&repo);
            let preview = working_tree_preview(root, &action).unwrap();
            assert_eq!(state(&repo), before, "restore, bin {bin}");
            assert!(preview.loses("a.txt/notes.md"), "{preview:#?}");
            let snapshot_before = snapshot(&repo);
            ctrlgit_core::ops::restore_files_from(root, "HEAD", &["a.txt".to_string()], false)
                .expect("restored");
            lost_only_what_it_named("Restore", &snapshot_before, &repo, &preview);
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "a\n");
        }

        // The checkout's autostash: refused, the broken repository named.
        {
            let area = Area::new("autostash");
            let repo = repository(&area);
            let root = repo.to_str().unwrap();
            let before = state(&repo);
            let preview =
                working_tree_preview(root, &WorkingTreeAction::CheckoutWithAutostash).unwrap();
            assert_eq!(state(&repo), before);
            let refusal = preview.refusal.clone().expect("refused");
            assert!(refusal.contains("'junk/'"), "{refusal}");
            assert!(preview.lost.is_empty(), "{preview:#?}");
        }

        // Discard of files back to HEAD, and every change.
        {
            let area = Area::new("to_head");
            let repo = repository(&area);
            let root = repo.to_str().unwrap();
            git(&repo, &["add", "a.txt"]);
            let paths = vec![
                "a.txt".to_string(),
                "dir/".to_string(),
                "build/".to_string(),
            ];
            let before = state(&repo);
            let preview =
                working_tree_preview(root, &WorkingTreeAction::DiscardFiles(paths.clone()))
                    .unwrap();
            assert_eq!(state(&repo), before);
            assert!(
                preview
                    .kept_for(KeptWhy::AssumeUnchanged)
                    .contains(&"dir/local.cfg"),
                "{preview:#?}"
            );
            let snapshot_before = snapshot(&repo);
            let done = ctrlgit_core::ops::discard_files_asked(root, &paths, &preview);
            assert!(
                matches!(&done, Ok(_) | Err(AppError::PartlyDone(_))),
                "{done:?}"
            );
            lost_only_what_it_named("Discard files", &snapshot_before, &repo, &preview);
            assert!(repo.join("build/x.log").is_file());
            assert!(!repo.join("build/out.txt").exists());
        }

        // Undo Stash Apply of a stash left in conflict.
        {
            let area = Area::new("undo_stash");
            let repo = area.0.join("repo");
            init(&repo);
            write(&repo, "f.txt", "base\n");
            write(&repo, "other.txt", "other\n");
            commit_all(&repo, "base");
            write(&repo, "f.txt", "stashed\n");
            write(&repo, "other.txt", "stashed other\n");
            git(&repo, &["stash", "push", "-q", "-m", "wip"]);
            write(&repo, "f.txt", "committed meanwhile\n");
            commit_all(&repo, "meanwhile");
            let root = repo.to_str().unwrap();
            let applied = ctrlgit_core::ops::stash_apply(root, "stash@{0}");
            assert!(applied.is_err(), "the apply conflicts: {applied:?}");
            let before = state(&repo);
            let preview = working_tree_preview(root, &WorkingTreeAction::UndoStashApply).unwrap();
            assert_eq!(state(&repo), before, "undo, bin {bin}");
            assert!(
                preview.loses("other.txt") && preview.loses("f.txt"),
                "{preview:#?}"
            );
            let snapshot_before = snapshot(&repo);
            ctrlgit_core::ops::undo_stash_apply(root).expect("undone");
            lost_only_what_it_named("Undo Stash Apply", &snapshot_before, &repo, &preview);
            assert_eq!(
                fs::read_to_string(repo.join("other.txt")).unwrap(),
                "other\n"
            );
        }

        // Deinitialize of a submodule with work in it: its folder, named whole.
        {
            let area = Area::new("deinit");
            let source = area.0.join("source");
            init(&source);
            write(&source, "lib.txt", "lib\n");
            commit_all(&source, "lib");
            let repo = area.0.join("repo");
            init(&repo);
            write(&repo, "top.txt", "top\n");
            commit_all(&repo, "top");
            git(
                &repo,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    source.to_str().unwrap(),
                    "sub",
                ],
            );
            git(&repo, &["commit", "-qm", "submodule"]);
            write(&repo, "sub/lib.txt", "work\n");
            let root = repo.to_str().unwrap();
            let refused = working_tree_preview(
                root,
                &WorkingTreeAction::Deinit {
                    path: "sub".to_string(),
                    force: false,
                },
            )
            .unwrap();
            assert!(refused.refusal.is_some(), "{refused:#?}");
            let action = WorkingTreeAction::Deinit {
                path: "sub".to_string(),
                force: true,
            };
            let before = state(&repo);
            let preview = working_tree_preview(root, &action).unwrap();
            assert_eq!(state(&repo), before);
            assert_eq!(preview.lost, vec!["sub/".to_string()]);
            let snapshot_before = snapshot(&repo);
            ctrlgit_core::ops::deinit_submodule(root, "sub", true).expect("deinit");
            lost_only_what_it_named("deinit", &snapshot_before, &repo, &preview);
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Found by the counter-review of phase 2: a file whose deletion is staged (`git rm --cached`)
/// and that is still on disk, changed, is written over by a restore to `HEAD` (of the whole tree,
/// of its folder, or of its row): the preview names it, and with the bin on the bin takes it
/// first. Ignored (an `.env`), no untracked listing finds it.
#[test]
fn a_staged_deletion_still_on_disk_is_named_and_binned() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        for given in ["all", "d/", "d/x.env"] {
            let area = Area::new("staged_deletion");
            let repo = area.0.join("repo");
            init(&repo);
            write(&repo, ".gitignore", "*.env\n");
            write(&repo, "d/x.env", "committed\n");
            write(&repo, "d/y.txt", "committed\n");
            git(&repo, &["add", "-f", ".gitignore", "d/x.env", "d/y.txt"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["rm", "-q", "--cached", "d/x.env"]);
            write(&repo, "d/x.env", "my secret, never committed\n");
            let root = repo.to_str().unwrap();
            let action = if given == "all" {
                WorkingTreeAction::DiscardAll
            } else {
                WorkingTreeAction::DiscardFiles(vec![given.to_string()])
            };
            let preview = working_tree_preview(root, &action).unwrap();
            assert!(preview.loses("d/x.env"), "bin {bin}, {given}: {preview:#?}");
            assert_eq!(preview.to_trash.contains(&"d/x.env".to_string()), bin);
            // The screen tests of 2026-12-01: its row is a staged deletion, which says nothing of
            // the file still in the folder that the committed version is written over. The
            // question names it, and where what it holds goes (the row given alone too, with the
            // bin off, which does not diff it: the counter-review of the fix).
            let note = preview.note().unwrap_or_default();
            let fate = if bin {
                format!("it goes to the {} first", ctrlgit_core::trash::bin_name())
            } else {
                "what it holds now is lost".to_string()
            };
            assert!(
                note.contains("'d/x.env' is still in the folder though its deletion is staged")
                    && note.contains(&fate),
                "bin {bin}, {given}: {note}"
            );
            let before = snapshot(&repo);
            let done = if given == "all" {
                ctrlgit_core::ops::discard_all_asked(root, &preview).map(|_| ())
            } else {
                ctrlgit_core::ops::discard_files_asked(root, &[given.to_string()], &preview)
            };
            assert!(done.is_ok(), "{done:?}");
            lost_only_what_it_named("staged deletion", &before, &repo, &preview);
            assert_eq!(
                fs::read_to_string(repo.join("d/x.env")).unwrap(),
                "committed\n"
            );
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The counter-review of the fix above: a staged deletion of the only file of a folder, not
/// ignored, makes the folder untracked, and the bin takes it whole (`e/`, not `e/only.txt`): the
/// note says the file goes to the bin, not that it is lost.
#[test]
fn a_staged_deletion_the_bin_takes_with_its_folder_is_said_to_go_there() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("staged_deletion_folder");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "top.txt", "top\n");
    write(&repo, "e/only.txt", "committed\n");
    commit_all(&repo, "base");
    git(&repo, &["rm", "-q", "--cached", "e/only.txt"]);
    write(&repo, "e/only.txt", "mine\n");
    let root = repo.to_str().unwrap();
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
    let note = preview.note().unwrap_or_default();
    assert!(
        note.contains("'e/only.txt' is still in the folder")
            && note.contains(&format!(
                "it goes to the {} first",
                ctrlgit_core::trash::bin_name()
            ))
            && !note.contains("lost"),
        "{note} {preview:#?}"
    );
    let before = snapshot(&repo);
    ctrlgit_core::ops::discard_all_asked(root, &preview).expect("the discard");
    lost_only_what_it_named("staged deletion in a folder", &before, &repo, &preview);
    assert_eq!(
        fs::read_to_string(repo.join("e/only.txt")).unwrap(),
        "committed\n"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The counter-review of the fix below: a file the index adds, marked Assume Unchanged, leaves the
/// index with the reset, and marking it again after the reset failed (`Unable to mark file`),
/// which stopped *Discard all changes* halfway: with the bin on, the changed files were in the
/// bin and nothing put them back. The discard goes to its end.
#[test]
fn an_added_file_marked_assume_unchanged_does_not_stop_discard_all() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("added_assumed");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "other.txt", "committed\n");
        commit_all(&repo, "base");
        write(&repo, "added.cfg", "added\n");
        git(&repo, &["add", "added.cfg"]);
        git(&repo, &["update-index", "--assume-unchanged", "added.cfg"]);
        write(&repo, "other.txt", "changed\n");
        let root = repo.to_str().unwrap();
        let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
        let before = snapshot(&repo);
        let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
        assert!(done.is_ok(), "bin {bin}: {done:?}");
        lost_only_what_it_named("added and assumed", &before, &repo, &preview);
        assert_eq!(
            fs::read_to_string(repo.join("other.txt")).unwrap(),
            "committed\n",
            "bin {bin}"
        );
        assert_eq!(git(&repo, &["status", "--porcelain"]), "", "bin {bin}");
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Found by the counter-review of phase 2: a file marked Assume Unchanged or Skip Worktree with
/// a staged change is listed by the diff, and with the bin on *Discard all changes* moved it to
/// the bin, then left it out of the checkout: the file was gone from the working tree. It is
/// left as it is, as the preview says.
#[test]
fn a_marked_file_with_a_staged_change_stays_where_it_is() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("marked_staged");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "assumed.cfg", "committed\n");
        write(&repo, "skipped.cfg", "committed\n");
        write(&repo, "other.txt", "committed\n");
        commit_all(&repo, "base");
        write(&repo, "assumed.cfg", "staged\n");
        write(&repo, "skipped.cfg", "staged\n");
        git(&repo, &["add", "assumed.cfg", "skipped.cfg"]);
        git(
            &repo,
            &["update-index", "--assume-unchanged", "assumed.cfg"],
        );
        git(&repo, &["update-index", "--skip-worktree", "skipped.cfg"]);
        write(&repo, "assumed.cfg", "my local settings\n");
        write(&repo, "skipped.cfg", "my local settings\n");
        write(&repo, "other.txt", "changed\n");
        let root = repo.to_str().unwrap();
        let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
        for file in ["assumed.cfg", "skipped.cfg"] {
            assert!(!preview.loses(file), "bin {bin}: {preview:#?}");
            assert!(
                !preview.to_trash.contains(&file.to_string()),
                "{preview:#?}"
            );
        }
        let before = snapshot(&repo);
        let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
        assert!(done.is_ok(), "{done:?}");
        lost_only_what_it_named("Discard all", &before, &repo, &preview);
        for file in ["assumed.cfg", "skipped.cfg"] {
            assert_eq!(
                fs::read_to_string(repo.join(file)).ok().as_deref(),
                Some("my local settings\n"),
                "bin {bin}: {file}"
            );
        }
        assert_eq!(
            fs::read_to_string(repo.join("other.txt")).unwrap(),
            "committed\n"
        );
        // The screen tests of 2026-12-01: `git reset HEAD` rewrote the entry of the file marked
        // Assume Unchanged and its mark went with it, so the file came back in the list as
        // changed and the status bar said it was not discarded. The staged change goes (it is a
        // discard of everything), each mark stays, and nothing is left to list.
        assert_eq!(
            git(&repo, &["ls-files", "-v", "assumed.cfg", "skipped.cfg"]),
            "h assumed.cfg\nS skipped.cfg\n",
            "bin {bin}: a mark was lost"
        );
        assert_eq!(
            git(&repo, &["diff", "--cached", "--name-only"]),
            "",
            "bin {bin}: a staged change stayed"
        );
        assert_eq!(
            git(&repo, &["status", "--porcelain"]),
            "",
            "bin {bin}: the discard left a change to list"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The release review of 2026-12-06, minor 10: the question of *Discard all changes* said of a
/// file marked Assume Unchanged "it stays as it is", but its staged change goes (the discard's
/// `git reset`). The sentence says so when there is one, and stays as it was when there is none.
#[test]
fn the_question_of_discard_all_says_the_staged_change_of_an_assume_unchanged_file_goes() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    // `staged`: the files marked whose change is staged before the mark; the others are marked
    // with only a change on disk.
    let note_for = |name: &str, marked: &[&str], staged: &[&str]| {
        let area = Area::new(name);
        let repo = area.0.join("repo");
        init(&repo);
        for file in marked {
            write(&repo, file, "committed\n");
        }
        write(&repo, "other.txt", "committed\n");
        commit_all(&repo, "base");
        for file in staged {
            write(&repo, file, "staged\n");
            git(&repo, &["add", file]);
        }
        for file in marked {
            git(&repo, &["update-index", "--assume-unchanged", file]);
            write(&repo, file, "my local settings\n");
        }
        write(&repo, "other.txt", "changed\n");
        let root = repo.to_str().unwrap();
        let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
        let note = preview.note().expect("a note");
        // What the sentence says is what the discard does.
        ctrlgit_core::ops::discard_all_asked(root, &preview).expect("discard all");
        for file in marked {
            assert_eq!(
                fs::read_to_string(repo.join(file)).unwrap(),
                "my local settings\n",
                "{file} stays on disk"
            );
        }
        assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "");
        note
    };

    assert_eq!(
        note_for("assumed_clean", &["a.cfg"], &[]),
        "'a.cfg' is marked Assume Unchanged, so no list of changes shows its changes on disk: it \
         stays as it is (Locally Ignored Files lists it)."
    );
    assert_eq!(
        note_for("assumed_staged", &["a.cfg"], &["a.cfg"]),
        "'a.cfg' is marked Assume Unchanged, so no list of changes shows its changes on disk: its \
         staged change is discarded, the file on disk stays as it is (Locally Ignored Files lists \
         it)."
    );
    assert_eq!(
        note_for(
            "assumed_both",
            &["a.cfg", "b.cfg", "c.cfg"],
            &["b.cfg", "c.cfg"]
        ),
        "'a.cfg', 'b.cfg', 'c.cfg' are marked Assume Unchanged, so no list of changes shows \
         their changes on disk: 'a.cfg' stays as it is; the staged changes of 'b.cfg', 'c.cfg' are \
         discarded, the files on disk stay as they are (Locally Ignored Files lists them)."
    );
}

/// The counter-review of 2026-12-06: a file the index adds, marked Assume Unchanged, is deleted
/// by *Discard all changes*, which its question said stayed as it is; and the discard of its
/// folder took it out of the index, then failed to mark it again (*Unable to mark file*) after
/// it had run. The question names it as going in the first; the second leaves it untracked, as
/// its question says, with no error.
#[test]
fn an_added_file_marked_assume_unchanged_is_said_as_each_discard_treats_it() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let setup = |name: &str| {
        let area = Area::new(name);
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "other.txt", "committed\n");
        commit_all(&repo, "base");
        write(&repo, "d/n.cfg", "new\n");
        git(&repo, &["add", "d/n.cfg"]);
        git(&repo, &["update-index", "--assume-unchanged", "d/n.cfg"]);
        write(&repo, "d/n.cfg", "local\n");
        write(&repo, "other.txt", "changed\n");
        (area, repo)
    };

    let (_area, repo) = setup("added_assumed_all");
    let root = repo.to_str().unwrap();
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
    assert!(preview.loses("d/n.cfg"), "{preview:#?}");
    assert!(
        preview.kept_for(KeptWhy::AssumeUnchanged).is_empty(),
        "{preview:#?}"
    );
    assert!(
        !preview
            .note()
            .unwrap_or_default()
            .contains("Assume Unchanged"),
        "{:?}",
        preview.note()
    );
    let before = snapshot(&repo);
    ctrlgit_core::ops::discard_all_asked(root, &preview).expect("discard all");
    lost_only_what_it_named("Discard all", &before, &repo, &preview);

    let (_area, repo) = setup("added_assumed_folder");
    let root = repo.to_str().unwrap();
    let paths = vec!["d/".to_string()];
    let preview =
        working_tree_preview(root, &WorkingTreeAction::DiscardFiles(paths.clone())).unwrap();
    let note = preview.note().unwrap_or_default();
    assert_eq!(
        note,
        "'d/n.cfg' is staged as new and marked Assume Unchanged: it leaves the index and stays \
         on disk as an untracked file."
    );
    let before = snapshot(&repo);
    ctrlgit_core::ops::discard_files_asked(root, &paths, &preview).expect("the folder's discard");
    lost_only_what_it_named("Discard folder", &before, &repo, &preview);
    assert_eq!(fs::read_to_string(repo.join("d/n.cfg")).unwrap(), "local\n");
    assert_eq!(git(&repo, &["ls-files", "d"]), "", "out of the index");
}

/// Found by the counter-review of phase 2: *Discard Submodule Changes* of a submodule at another
/// commit checks out the recorded one, which writes over an ignored file where that commit has a
/// file, and rewrites the files the two commits differ in: the preview names them.
#[test]
fn a_submodule_going_back_names_what_its_checkout_writes_over() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("submodule_back");
    let source = area.0.join("source");
    init(&source);
    write(&source, ".gitignore", "cfg\n");
    write(&source, "lib.txt", "one\n");
    commit_all(&source, "one");
    let old = git(&source, &["rev-parse", "HEAD"]).trim().to_string();
    write(&source, "lib.txt", "two\n");
    write(&source, "cfg", "committed settings\n");
    git(&source, &["add", "-f", "cfg", "lib.txt"]);
    git(&source, &["commit", "-qm", "two"]);
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "top.txt", "top\n");
    commit_all(&repo, "top");
    git(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&repo, &["commit", "-qm", "submodule"]);
    let sub = repo.join("sub");
    git(&sub, &["checkout", "-q", &old]);
    write(&sub, "cfg", "my local settings\n");
    let root = repo.to_str().unwrap();
    let action = WorkingTreeAction::DiscardSubmodule {
        path: "sub".to_string(),
        remove_untracked: false,
    };
    let preview = working_tree_preview(root, &action).unwrap();
    assert!(
        preview.loses("sub/cfg") && preview.loses("sub/lib.txt"),
        "{preview:#?}"
    );
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "sub").unwrap();
    let before = snapshot(&repo);
    let done = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false);
    assert!(done.is_ok(), "{done:?}");
    lost_only_what_it_named("Discard Submodule Changes", &before, &repo, &preview);
}

/// Counter-review of `3407cef`: the check after the question compares with the read its
/// confirmation showed, and *Discard all changes* shows no list of its own, so a file the list on
/// screen did not show yet (saved a moment before the click, on a slow refresh) was in that read
/// and went with no word. `beyond` names what the read loses that no row covers, for the
/// confirmation to say: not what stands in git's way (said apart), nor a folder of empty folders.
#[test]
fn what_the_read_loses_beyond_the_rows_is_named() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("beyond");
    let repo = repository(&area);
    let root = repo.to_str().unwrap();
    let rows: Vec<String> = unstaged_rows(&repo)
        .into_iter()
        .map(|row| row.path)
        .collect();
    write(&repo, "notes.txt", "saved after the list was read\n");
    fs::create_dir_all(repo.join("empty/inside")).unwrap();
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
    assert!(preview.loses("notes.txt"), "{preview:#?}");
    assert_eq!(preview.beyond(root, &rows), vec!["notes.txt".to_string()]);
    let mut all = rows.clone();
    all.push("notes.txt".to_string());
    assert!(preview.beyond(root, &all).is_empty());
}

/// The check after the question, with sets: a path under a folder the question named is named;
/// a folder whose files the question named one by one, which would now go whole, is said as such
/// (counter-review of `3407cef`), not as a new file.
#[test]
fn the_check_after_the_question_tells_a_new_file_from_a_folder_now_whole() {
    let shown = WorkingTreePreview {
        lost: vec![
            "build/a.o".to_string(),
            "build/b.o".to_string(),
            "dir/".to_string(),
            "x.txt".to_string(),
        ],
        ..WorkingTreePreview::default()
    };
    let same = WorkingTreePreview {
        lost: vec![
            "build/a.o".to_string(),
            "dir/deep/new.txt".to_string(),
            "x.txt".to_string(),
        ],
        ..WorkingTreePreview::default()
    };
    shown
        .check_still(&same, "Nothing was discarded")
        .expect("all named");
    let now = WorkingTreePreview {
        lost: vec!["build/".to_string(), "new.txt".to_string()],
        ..WorkingTreePreview::default()
    };
    assert_eq!(
        shown.unnamed_in(&now),
        vec!["build/".to_string(), "new.txt".to_string()]
    );
    let Err(AppError::Refused(message)) = shown.check_still(&now, "Nothing was discarded") else {
        panic!("not refused");
    };
    assert!(
        message.contains("'new.txt' would go too")
            && message.contains(
                "'build/' would now go whole, where the question named its files one by one"
            ),
        "{message}"
    );
}

/// Counter-review of `37e1156`: an untracked folder that goes whole was named as `dir/`, so a
/// file saved in it after the question (or in an empty one) passed the check after the question
/// and went with no word, and the list's rows (every untracked file) did not cover `dir/`. The
/// read names such a folder by its files: the rows cover them, and a file saved since stops the
/// discard.
#[test]
fn a_file_saved_after_the_question_in_a_folder_that_goes_whole_stops_the_discard() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("whole_folder");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "a.txt", "a\n");
        commit_all(&repo, "base");
        write(&repo, "build/out/one.o", "built\n");
        write(&repo, "build/two.o", "built\n");
        fs::create_dir_all(repo.join("empty/inside")).unwrap();
        let root = repo.to_str().unwrap();
        let rows: Vec<String> = unstaged_rows(&repo)
            .into_iter()
            .map(|row| row.path)
            .collect();
        let shown = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
        assert_eq!(
            shown.lost,
            vec!["build/out/one.o".to_string(), "build/two.o".to_string()],
            "bin {bin}"
        );
        assert!(shown.beyond(root, &rows).is_empty(), "{shown:#?}");
        write(&repo, "build/saved-since.txt", "mine\n");
        write(&repo, "empty/inside/saved-since.txt", "mine\n");
        let before = state(&repo);
        let refused = ctrlgit_core::ops::discard_all_asked(root, &shown).expect_err("refused");
        let message = refused.to_string();
        assert!(
            message.contains("'build/saved-since.txt'")
                && message.contains("'empty/inside/saved-since.txt'"),
            "bin {bin}: {message}"
        );
        assert_eq!(state(&repo), before, "bin {bin}: something was touched");
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Counter-review of `4a39cc0`: in an untracked folder the clean takes whole, a link (here to a
/// folder outside the repository) is one entry, never followed; a folder that can't be read is
/// named whole. Unix only: a link needs no privilege there, and a folder is made unreadable
/// with its mode.
#[cfg(unix)]
#[test]
fn a_link_and_an_unreadable_folder_in_a_folder_that_goes_whole_are_named_as_entries() {
    use std::os::unix::fs::PermissionsExt;
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("link_in_folder");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "a.txt", "a\n");
    commit_all(&repo, "base");
    let outside = area.0.join("outside");
    write(&outside, "kept.txt", "outside the repository\n");
    write(&repo, "venv/lib/mod.py", "code\n");
    std::os::unix::fs::symlink(&outside, repo.join("venv/link")).unwrap();
    write(&repo, "venv/locked/secret.txt", "unreadable\n");
    let locked = repo.join("venv/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let root = repo.to_str().unwrap();
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let preview = preview.unwrap();
    for path in ["venv/lib/mod.py", "venv/link", "venv/locked/secret.txt"] {
        assert!(preview.loses(path), "{path}: {preview:#?}");
    }
    assert!(
        preview.lost.contains(&"venv/link".to_string()),
        "{preview:#?}"
    );
    assert!(
        preview.lost.contains(&"venv/locked/".to_string()),
        "the unreadable folder is named whole: {preview:#?}"
    );
    assert!(
        !preview.lost.iter().any(|path| path.contains("kept.txt")),
        "the link was followed: {preview:#?}"
    );
    let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
    assert!(done.is_ok(), "{done:?}");
    assert!(
        outside.join("kept.txt").is_file(),
        "the link's target was touched"
    );
    assert!(!repo.join("venv").exists());
}

/// Every file the tests' bin holds, by content.
fn binned_contents() -> Vec<Vec<u8>> {
    snapshot(&ctrlgit_core::trash::stand_in_folder())
        .into_values()
        .collect()
}

/// Code review 2026-12-01, M1: a restore of a file marked Skip Worktree from a revision that has
/// it as the index has it (or lacks it): git keeps the mark and refuses the whole command ("did
/// not match any file(s) known to git") with nothing changed, while the class 7 fix had put the
/// file in the bin first, where it stayed, missing from the folder and listed nowhere. Now the
/// preview and the restore refuse before anything is touched, with the bin on and off, given
/// alone or with another file; a revision with another version of it still writes it, the local
/// version in the bin.
#[test]
fn a_restore_git_refuses_for_a_skip_worktree_file_is_refused_before_the_bin_takes_it() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("restore_skip_worktree");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "x.txt", "committed\n");
        write(&repo, "other.txt", "other\n");
        commit_all(&repo, "base");
        write(&repo, "gone.txt", "added later\n");
        write(&repo, "x.txt", "committed, second version\n");
        commit_all(&repo, "second");
        git(
            &repo,
            &["update-index", "--skip-worktree", "x.txt", "gone.txt"],
        );
        let local = format!("local work, marked Skip Worktree, bin {bin}\n");
        write(&repo, "x.txt", &local);
        write(&repo, "gone.txt", &local);
        write(&repo, "other.txt", "other, changed\n");
        let root = repo.to_str().unwrap();
        // `HEAD` has `x.txt` as the index has it; `HEAD~1` lacks `gone.txt`.
        let cases: [(&str, &[&str], bool, &str); 4] = [
            ("HEAD", &["x.txt"], false, "'x.txt'"),
            ("HEAD", &["other.txt", "x.txt"], false, "'x.txt'"),
            ("HEAD~1", &["gone.txt"], true, "'gone.txt'"),
            ("HEAD~1", &["gone.txt", "other.txt"], true, "'gone.txt'"),
        ];
        for (rev, paths, remove_if_absent, named) in cases {
            let paths: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
            let before = state(&repo);
            let preview = working_tree_preview(
                root,
                &WorkingTreeAction::Restore {
                    rev: rev.to_string(),
                    paths: paths.clone(),
                    remove_if_absent,
                },
            )
            .expect("the preview");
            let refusal = preview.refusal.clone().unwrap_or_default();
            assert!(
                refusal.contains(named) && refusal.contains("Skip Worktree"),
                "bin {bin}, {rev} {paths:?}: not refused in the preview: {preview:#?}"
            );
            let done = ctrlgit_core::ops::restore_files_from(root, rev, &paths, remove_if_absent);
            assert!(
                matches!(&done, Err(AppError::Refused(why)) if why.starts_with("Nothing was restored") && why.contains(named)),
                "bin {bin}, {rev} {paths:?}: {done:?}"
            );
            assert_eq!(state(&repo), before, "bin {bin}, {rev} {paths:?}: touched");
        }
        let one = ctrlgit_core::ops::restore_file_from(root, "HEAD", "x.txt", false);
        assert!(
            matches!(one, Err(AppError::Refused(_))),
            "bin {bin}: {one:?}"
        );
        assert_eq!(fs::read_to_string(repo.join("x.txt")).unwrap(), local);
        assert!(git(&repo, &["ls-files", "-v", "x.txt"]).starts_with("S "));
        assert!(
            !binned_contents().contains(&local.clone().into_bytes()),
            "bin {bin}: the local version went to the bin"
        );
        // `HEAD~1` has another version of `x.txt`: git writes it and takes the mark off, the
        // local version in the bin first (the class 7 fix).
        let done = ctrlgit_core::ops::restore_files_from(root, "HEAD~1", &["x.txt".into()], false);
        assert!(done.is_ok(), "bin {bin}: {done:?}");
        assert_eq!(
            fs::read_to_string(repo.join("x.txt")).unwrap(),
            "committed\n"
        );
        assert_eq!(
            binned_contents().contains(&local.clone().into_bytes()),
            bin,
            "bin {bin}: the local version and the bin"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Code review 2026-12-01, M4: a discard of rows that are all files of a bare or broken
/// repository the guard keeps (the list shows them with `--untracked-files=all`) loses nothing:
/// its preview is a refusal that says why, as for a nested repository, and so is the discard
/// itself, with nothing touched; with another file beside them it goes on.
#[test]
fn a_discard_of_only_a_kept_repositorys_files_is_refused_in_its_preview() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("only_kept");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "a.txt", "a\n");
        commit_all(&repo, "base");
        git(&repo, &["init", "-q", "--bare", "remote.git"]);
        let broken = repo.join("junk/.git");
        fs::create_dir_all(broken.join("objects")).unwrap();
        write(&repo, "junk/work.txt", "inside the broken repository\n");
        let root = repo.to_str().unwrap();
        let rows = unstaged_rows(&repo);
        let kept_rows: Vec<String> = rows
            .iter()
            .map(|row| row.path.clone())
            .filter(|path| path.starts_with("remote.git/") || path.starts_with("junk/"))
            .collect();
        assert!(
            kept_rows.contains(&"remote.git/HEAD".to_string()),
            "{kept_rows:?}"
        );
        let kept_files: Vec<FileChange> = rows
            .iter()
            .filter(|row| kept_rows.contains(&row.path))
            .cloned()
            .collect();
        let actions = [
            WorkingTreeAction::DiscardUnstagedFiles(vec!["remote.git/HEAD".into()]),
            WorkingTreeAction::DiscardUnstagedFiles(kept_rows.clone()),
            WorkingTreeAction::DiscardFiles(vec!["junk/work.txt".into()]),
            WorkingTreeAction::DiscardUnstagedChanges(kept_files.clone()),
        ];
        for action in &actions {
            let before = state(&repo);
            let preview = working_tree_preview(root, action).expect("the preview");
            let refusal = preview.refusal.clone().unwrap_or_default();
            assert!(
                refusal.starts_with("Nothing was discarded")
                    && refusal.contains("CtrlGit does not delete repositories"),
                "bin {bin}, {action:?}: {preview:#?}"
            );
            let done = match action {
                WorkingTreeAction::DiscardUnstagedFiles(paths) => {
                    ctrlgit_core::ops::discard_unstaged_files(root, paths).map(|_| ())
                }
                WorkingTreeAction::DiscardFiles(paths) => {
                    ctrlgit_core::ops::discard_files(root, paths)
                }
                WorkingTreeAction::DiscardUnstagedChanges(rows) => {
                    ctrlgit_core::ops::discard_unstaged_changes(root, rows).map(|_| ())
                }
                _ => unreachable!(),
            };
            assert!(
                matches!(&done, Err(AppError::Refused(why)) if *why == refusal),
                "bin {bin}, {action:?}: {done:?}"
            );
            assert_eq!(state(&repo), before, "bin {bin}, {action:?}: touched");
        }
        // Beside a file that goes, the discard goes on and the repositories stay.
        write(&repo, "loose.txt", "untracked\n");
        let mut with_loose = kept_rows.clone();
        with_loose.push("loose.txt".into());
        let preview = working_tree_preview(
            root,
            &WorkingTreeAction::DiscardUnstagedFiles(with_loose.clone()),
        )
        .expect("the preview");
        assert_eq!(preview.refusal, None, "bin {bin}");
        assert_eq!(preview.lost, ["loose.txt"], "bin {bin}");
        let done = ctrlgit_core::ops::discard_unstaged_files_asked(root, &with_loose, &preview);
        assert!(
            matches!(done, Err(AppError::PartlyDone(_))),
            "bin {bin}: {done:?}"
        );
        assert!(!repo.join("loose.txt").exists());
        assert!(repo.join("remote.git/HEAD").is_file() && repo.join("junk/work.txt").is_file());
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Code review 2026-12-01, B1: with the bin off, *Discard all changes* of an untracked folder
/// holding a file whose name is not UTF-8 is refused before it runs, as it is with the bin on:
/// the read names such a file with `�`, so a second one saved after the question read the same
/// and was deleted unnamed. A folder whose name is not UTF-8 is refused too.
#[cfg(target_os = "linux")]
#[test]
fn with_the_bin_off_a_name_not_utf8_the_clean_would_delete_refuses_the_discard() {
    use std::os::unix::ffi::OsStrExt;
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("not_utf8");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "top.txt", "top\n");
    commit_all(&repo, "base");
    write(&repo, "dir/a.txt", "untracked\n");
    let first = repo
        .join("dir")
        .join(std::ffi::OsStr::from_bytes(b"\xff.txt"));
    fs::write(&first, "the first\n").unwrap();
    let root = repo.to_str().unwrap();
    let before = state(&repo);
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).expect("the preview");
    let refusal = preview.refusal.clone().unwrap_or_default();
    assert!(refusal.contains("not valid UTF-8"), "{preview:#?}");
    let done = ctrlgit_core::ops::discard_all(root);
    assert!(matches!(done, Err(AppError::Refused(_))), "{done:?}");
    assert_eq!(state(&repo), before, "touched");
    assert!(first.exists());
    // The same for the rows of the folder, and for a folder named so.
    let rows = vec!["dir/a.txt".to_string(), "dir/\u{FFFD}.txt".to_string()];
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardUnstagedFiles(rows))
        .expect("the preview");
    assert!(preview.refusal.is_some(), "{preview:#?}");
    fs::remove_file(&first).unwrap();
    let folder = repo.join("dir").join(std::ffi::OsStr::from_bytes(b"\xfe"));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("in.txt"), "in a folder named so\n").unwrap();
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).expect("the preview");
    assert!(
        preview
            .refusal
            .as_deref()
            .is_some_and(|why| why.contains("not valid UTF-8")),
        "{preview:#?}"
    );
    assert!(ctrlgit_core::ops::discard_all(root).is_err());
    assert!(folder.join("in.txt").is_file());
    // Renamed, it goes.
    fs::rename(&folder, repo.join("dir/renamed")).unwrap();
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).expect("the preview");
    assert_eq!(preview.refusal, None);
    ctrlgit_core::ops::discard_all_asked(root, &preview).expect("the discard");
    assert!(!repo.join("dir").exists());
}

/// The screen tests of 2026-12-01: with the bin on, the refusal of an untracked file whose name
/// is not UTF-8 said to turn the bin off, but since B1 the discard refuses it with the bin off
/// too. The advice stays for a tracked file so named, which the discard puts back with the bin
/// off (git rewrites it, nothing names it).
#[cfg(target_os = "linux")]
#[test]
fn a_name_not_utf8_is_refused_with_the_bin_on_saying_to_turn_it_off_only_when_that_helps() {
    use std::os::unix::ffi::OsStrExt;
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let area = Area::new("not_utf8_bin");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "top.txt", "top\n");
    commit_all(&repo, "base");
    let root = repo.to_str().unwrap();
    let odd = repo.join(std::ffi::OsStr::from_bytes(b"caf\xe9.txt"));
    let folder = repo.join(std::ffi::OsStr::from_bytes(b"d\xe9r"));
    // Untracked: a file, then a folder, so named.
    for untracked in [true, false] {
        if untracked {
            fs::write(&odd, "odd\n").unwrap();
        } else {
            fs::remove_file(&odd).unwrap();
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("x"), "x\n").unwrap();
        }
        for bin in [true, false] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let preview =
                working_tree_preview(root, &WorkingTreeAction::DiscardAll).expect("the preview");
            let refusal = preview.refusal.clone().unwrap_or_default();
            assert!(
                refusal.contains("not valid UTF-8") && !refusal.contains("turn off"),
                "file {untracked}, bin {bin}: {refusal}"
            );
            let done = ctrlgit_core::ops::discard_all(root);
            assert!(
                matches!(&done, Err(AppError::Refused(m)) if !m.contains("turn off")),
                "file {untracked}, bin {bin}: {done:?}"
            );
        }
    }
    fs::remove_dir_all(&folder).unwrap();
    // Tracked and changed: refused with the bin on, which can't be handed it, and discarded with
    // it off, as the advice says.
    fs::write(&odd, "committed\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "odd"]);
    fs::write(&odd, "changed\n").unwrap();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).expect("the preview");
    let refusal = preview.refusal.clone().unwrap_or_default();
    assert!(
        refusal.contains("not valid UTF-8") && refusal.contains("turn off"),
        "{refusal}"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).expect("the preview");
    assert_eq!(preview.refusal, None);
    ctrlgit_core::ops::discard_all_asked(root, &preview).expect("the discard");
    assert_eq!(fs::read_to_string(&odd).unwrap(), "committed\n");
}

/// Code review 2026-12-01, B2: a discard confirmed after a question that said its files go to
/// the bin moves them there even when the setting was turned off before it ran (it waited behind
/// another job). The other way round (asked with the bin off, the bin on since) is left to the
/// setting: the files go to the bin, or the check refuses when the bin changes what goes (what
/// stands in git's way), as before.
#[test]
fn a_discard_uses_the_bin_its_question_said() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for which in 0..4 {
        let area = Area::new("bin_as_asked");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "a.txt", "a\n");
        commit_all(&repo, "base");
        let edit = format!("my edit {which}\n");
        let new = format!("my new file {which}\n");
        write(&repo, "a.txt", &edit);
        write(&repo, "new.txt", &new);
        let root = repo.to_str().unwrap();
        let paths = vec!["a.txt".to_string(), "new.txt".to_string()];
        let rows = unstaged_rows(&repo);
        let action = match which {
            0 => WorkingTreeAction::DiscardAll,
            1 => WorkingTreeAction::DiscardFiles(paths.clone()),
            2 => WorkingTreeAction::DiscardUnstagedFiles(paths.clone()),
            _ => WorkingTreeAction::DiscardUnstagedChanges(rows.clone()),
        };
        ctrlgit_core::trash::set_discard_to_trash(true);
        let shown = working_tree_preview(root, &action).expect("the preview");
        assert_eq!(shown.to_trash, ["a.txt", "new.txt"], "{action:?}");
        assert!(shown.said_the_bin());
        ctrlgit_core::trash::set_discard_to_trash(false);
        let binned = match which {
            0 => ctrlgit_core::ops::discard_all_asked(root, &shown).map(|done| done.binned),
            1 => ctrlgit_core::ops::discard_files_asked(root, &paths, &shown).map(|()| true),
            2 => ctrlgit_core::ops::discard_unstaged_files_asked(root, &paths, &shown)
                .map(|done| done.binned),
            _ => ctrlgit_core::ops::discard_unstaged_changes_asked(root, &rows, &shown)
                .map(|done| done.binned),
        };
        assert!(matches!(binned, Ok(true)), "{action:?}: {binned:?}");
        assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "a\n");
        assert!(!repo.join("new.txt").exists());
        let contents = binned_contents();
        assert!(
            contents.contains(&edit.into_bytes()) && contents.contains(&new.into_bytes()),
            "{action:?}: not in the bin"
        );
        assert!(
            !ctrlgit_core::trash::discards_go_to_trash(),
            "the setting is back as it was"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Counter-review of the fix of M1 (code review 2026-12-01): a file marked both Skip Worktree and
/// Assume Unchanged (`git ls-files -v` tags it `s`) is refused as one marked Skip Worktree alone,
/// with the reads in process and through git (where `s` was read as Assume Unchanged only, and
/// the bin took the file before git refused). Every test of this file holds `BIN`, which keeps
/// the switch of the in-process reads to this one.
#[test]
fn a_restore_refuses_a_file_with_both_marks_with_the_reads_in_process_or_not() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for in_process in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        let area = Area::new("both_marks");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "x.txt", "committed\n");
        commit_all(&repo, "base");
        git(&repo, &["update-index", "--skip-worktree", "x.txt"]);
        git(&repo, &["update-index", "--assume-unchanged", "x.txt"]);
        assert!(git(&repo, &["ls-files", "-v", "x.txt"]).starts_with("s "));
        let local = format!("local work, both marks, in process {in_process}\n");
        write(&repo, "x.txt", &local);
        let root = repo.to_str().unwrap();
        let before = state(&repo);
        let paths = vec!["x.txt".to_string()];
        let done = ctrlgit_core::ops::restore_files_from(root, "HEAD", &paths, false);
        ctrlgit_core::git::inproc::set_enabled(true);
        assert!(
            matches!(&done, Err(AppError::Refused(why)) if why.contains("Skip Worktree")),
            "in process {in_process}: {done:?}"
        );
        assert_eq!(state(&repo), before, "in process {in_process}: touched");
        assert!(!binned_contents().contains(&local.into_bytes()));
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Counter-review of the merge of review 2026-12-01, F1: the guard had its own copy of git's
/// `is_git_directory`, without the search permission phase 1 added to the trust check's. A nested
/// repository whose `.git/objects` git may not enter is no repository to git: `git clean -fd`
/// deletes its `.git` with the folder. The guard took it for one git keeps, named only its work
/// files, and the discard deleted `HEAD`, `config`, `refs` and the rest for good. Now the guard
/// keeps it, as it keeps any repository git would delete.
#[cfg(unix)]
#[test]
fn a_nested_repository_git_may_not_enter_is_kept_out_of_a_discard() {
    use std::os::unix::fs::PermissionsExt;
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [true, false] {
        let area = Area::new("unsearchable");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "a.txt", "a\n");
        commit_all(&repo, "base");
        let nested = repo.join("nested");
        init(&nested);
        write(&nested, "work.txt", "nested work\n");
        commit_all(&nested, "nested");
        write(&nested, "unsaved.txt", "nested untracked\n");
        let objects = nested.join(".git/objects");
        fs::set_permissions(&objects, fs::Permissions::from_mode(0o644)).unwrap();
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let root = repo.to_str().unwrap();
        let shown = working_tree_preview(root, &WorkingTreeAction::DiscardAll).expect("preview");
        let done = ctrlgit_core::ops::discard_all_asked(root, &shown);
        fs::set_permissions(&objects, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            shown.kept.iter().any(|kept| kept.path == "nested/"),
            "bin {bin}: the preview keeps the repository: {shown:?}"
        );
        assert!(
            nested.join(".git/HEAD").is_file() && nested.join("work.txt").is_file(),
            "bin {bin}: the discard deleted the nested repository: {done:?}"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Counter-review of the merge of review 2026-12-01, F2: *Delete This Submodule…* of a submodule
/// not checked out said the files of its folder go to the bin, then the setting was turned off
/// while the job waited behind another, and `git rm -f` deleted them for good. The dialog's job
/// runs with the bin as the dialog said it (`trash::with_the_bin_as_asked`), as the discards do
/// since B2; so do *Discard Submodule Changes* and *Deinitialize*.
#[test]
fn deleting_a_submodule_not_checked_out_uses_the_bin_its_dialog_said() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let area = Area::new("delete_as_asked");
    let library = area.0.join("lib");
    init(&library);
    write(&library, "lib.c", "int lib;\n");
    commit_all(&library, "lib");
    let origin = area.0.join("origin");
    init(&origin);
    write(&origin, "a.txt", "a\n");
    commit_all(&origin, "a");
    git(
        &origin,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.to_str().unwrap(),
            "lib",
        ],
    );
    git(&origin, &["commit", "-qm", "lib"]);
    let top = area.0.join("top");
    git(
        &area.0,
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            top.to_str().unwrap(),
        ],
    );
    write(&top, "lib/notes-f2.txt", "mine, in no commit (F2)\n");
    let root = top.to_str().unwrap();

    ctrlgit_core::trash::set_discard_to_trash(true);
    let lost = ctrlgit_core::ops::submodule_uncommitted(root, "lib").unwrap();
    assert_eq!(lost.not_checked_out, ["lib/notes-f2.txt"]);
    // What the dialog does at the click: the bin as it said it.
    let asked_the_bin = ctrlgit_core::trash::discards_go_to_trash();
    // The setting turned off while the job waits behind another.
    ctrlgit_core::trash::set_discard_to_trash(false);
    ctrlgit_core::trash::with_the_bin_as_asked(asked_the_bin, || {
        ctrlgit_core::ops::delete_submodule(root, "lib", "lib", false)
    })
    .expect("delete");
    assert!(!top.join("lib").exists());
    assert!(
        binned_contents().contains(&b"mine, in no commit (F2)\n".to_vec()),
        "the dialog said the bin; the file was deleted for good"
    );
    assert!(!ctrlgit_core::trash::discards_go_to_trash());
}

/// Counter-review of the fix of F1: a bare repository in the working tree whose `objects` git may
/// not enter (after `git gc`, so no loose objects to tell it by) is still kept out of a discard,
/// with the bin on and off: git does not take it for a repository, and `git clean -fd` would
/// delete its `HEAD`, `config` and `packed-refs`. The guard keeps a bare repository by its shape,
/// not by git's search permission.
#[cfg(unix)]
#[test]
fn a_bare_repository_git_may_not_enter_is_kept_out_of_a_discard() {
    use std::os::unix::fs::PermissionsExt;
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for bin in [false, true] {
        let area = Area::new("bare_unsearchable");
        let repo = area.0.join("repo");
        init(&repo);
        write(&repo, "a.txt", "a\n");
        commit_all(&repo, "base");
        let bare = repo.join("remote.git");
        git(
            &area.0,
            &[
                "clone",
                "-q",
                "--bare",
                repo.to_str().unwrap(),
                bare.to_str().unwrap(),
            ],
        );
        git(&bare, &["gc", "-q", "--prune=now"]);
        let objects = bare.join("objects");
        fs::set_permissions(&objects, fs::Permissions::from_mode(0o644)).unwrap();
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let root = repo.to_str().unwrap();
        let shown = working_tree_preview(root, &WorkingTreeAction::DiscardAll).expect("preview");
        let done = ctrlgit_core::ops::discard_all_asked(root, &shown);
        let head = bare.join("HEAD").is_file();
        let refs = bare.join("packed-refs").is_file();
        fs::set_permissions(&objects, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            shown.kept.iter().any(|kept| kept.path == "remote.git/"),
            "bin {bin}: the preview keeps the bare repository: {shown:?}"
        );
        assert!(
            head && refs,
            "bin {bin}: the bare repository lost HEAD or refs: {done:?}"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The shapes of a sparse checkout ([`sparse_with_a_marked_file_present`]): cone or not, and in
/// cone mode with a sparse index or not.
const SPARSE_SHAPES: [(bool, bool); 3] = [(true, false), (true, true), (false, false)];

/// A sparse checkout with two tracked files that carry the Skip Worktree bit in the index file
/// and are on disk, changed: `deep/a/cfg.txt`, inside the patterns and marked by hand (or from
/// CtrlGit's menu), and `out/far.txt`, outside them and written by the user. git (2.36 and
/// later) takes each for an ordinary file while it is there: it clears the bit in memory and
/// lists it changed (` M`). Read here as the app reads, without the optional locks: the index
/// file keeps the bit.
fn sparse_with_a_marked_file_present(area: &Area, cone: bool, sparse_index: bool) -> PathBuf {
    let repo = area.0.join("repo");
    init(&repo);
    for name in [
        "d/x.txt",
        "deep/a/cfg.txt",
        "kept/other.txt",
        "out/far.txt",
        "top.txt",
    ] {
        write(&repo, name, "committed\n");
    }
    commit_all(&repo, "base");
    write(&repo, "deep/a/cfg.txt", "second\n");
    commit_all(&repo, "second");
    if cone {
        let index = if sparse_index {
            "--sparse-index"
        } else {
            "--no-sparse-index"
        };
        git(
            &repo,
            &[
                "sparse-checkout",
                "set",
                "--cone",
                index,
                "d",
                "deep",
                "kept",
            ],
        );
    } else {
        git(
            &repo,
            &["sparse-checkout", "set", "--no-cone", "/*", "!/out/"],
        );
    }
    git(&repo, &["config", "advice.sparseIndexExpanded", "false"]);
    assert!(!repo.join("out").exists(), "the patterns leave out/ out");
    git(
        &repo,
        &["update-index", "--skip-worktree", "deep/a/cfg.txt"],
    );
    write(&repo, "deep/a/cfg.txt", "mine\n");
    write(&repo, "out/far.txt", "mine too\n");
    assert_eq!(
        git(&repo, &["--no-optional-locks", "status", "--porcelain"]),
        " M deep/a/cfg.txt\n M out/far.txt\n"
    );
    assert_eq!(marks(&repo), "S deep/a/cfg.txt\nS out/far.txt\n");
    repo
}

/// The marks of the two files as the index file holds them: git's read of a sparse checkout
/// clears the bit of a file on disk unless told it expects files outside the patterns.
fn marks(repo: &Path) -> String {
    git(
        repo,
        &[
            "-c",
            "sparse.expectFilesOutsideOfPatterns=true",
            "ls-files",
            "-v",
            "--",
            "deep/a/cfg.txt",
            "out/far.txt",
        ],
    )
}

/// What the two files of [`sparse_with_a_marked_file_present`] hold, their marks in the index
/// file and `git status`.
fn sparse_after(repo: &Path) -> (String, String, String, String) {
    let read = |path: &str| {
        fs::read_to_string(repo.join(path)).unwrap_or_else(|error| format!("<{:?}>", error.kind()))
    };
    (
        read("deep/a/cfg.txt"),
        read("out/far.txt"),
        marks(repo),
        git(repo, &["--no-optional-locks", "status", "--porcelain"]),
    )
}

/// Code review 2026-12-01b, A2: in a sparse checkout, a file the index file marks Skip Worktree
/// but that is on disk and changed is one git lists and discards as any other (with the bin off
/// `git checkout` writes the committed version and the mark goes). With the bin on the bin took
/// it first, the mark counted again once it was gone, and `git checkout -- .` left it out:
/// *Discard all changes* said done, the tracked file was missing and `git status` was clean.
/// Now every discard makes the index file say what git said before the bin takes anything: the
/// same result with the bin on and off, in every shape of sparse checkout, read in process or
/// not, and the local versions in the bin.
#[test]
fn a_sparse_checkouts_file_on_disk_is_discarded_with_the_bin_as_without_it() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let expected = (
        "second\n".to_string(),
        "committed\n".to_string(),
        "H deep/a/cfg.txt\nH out/far.txt\n".to_string(),
        String::new(),
    );
    for in_process in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        for (cone, sparse_index) in SPARSE_SHAPES {
            for bin in [false, true] {
                let what = format!(
                    "in process {in_process}, cone {cone}, sparse index {sparse_index}, bin {bin}"
                );
                ctrlgit_core::trash::set_discard_to_trash(bin);
                let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
                let area = Area::new("sparse_all");
                let repo = sparse_with_a_marked_file_present(&area, cone, sparse_index);
                let root = repo.to_str().unwrap();
                let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
                assert!(preview.loses("deep/a/cfg.txt"), "{what}: {preview:#?}");
                assert!(preview.loses("out/far.txt"), "{what}: {preview:#?}");
                let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
                assert!(done.is_ok(), "{what}: {done:?}");
                assert_eq!(sparse_after(&repo), expected, "{what}");
                let binned = binned_contents();
                for local in ["mine\n", "mine too\n"] {
                    assert_eq!(
                        binned.contains(&local.as_bytes().to_vec()),
                        bin,
                        "{what}: {local:?} in the bin"
                    );
                }
            }
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// A2 on the other paths: the row's *Discard* (back to `HEAD`), the discard of its unstaged
/// changes, *Discard all* of the unstaged list, and a restore from `HEAD`. With the bin on, git
/// refused the file the bin had just taken ("did not match any file(s) known to git"); now each
/// writes the committed version as with the bin off.
#[test]
fn every_discard_of_a_sparse_checkouts_file_on_disk_puts_it_back_with_the_bin_on() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let paths = vec!["deep/a/cfg.txt".to_string(), "out/far.txt".to_string()];
    let expected = (
        "second\n".to_string(),
        "committed\n".to_string(),
        "H deep/a/cfg.txt\nH out/far.txt\n".to_string(),
        String::new(),
    );
    let ways = [
        "discard files",
        "discard unstaged files",
        "discard unstaged changes",
        "restore from HEAD",
    ];
    for in_process in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        for (cone, sparse_index) in SPARSE_SHAPES {
            for way in ways {
                for bin in [false, true] {
                    let what = format!(
                        "{way}: in process {in_process}, cone {cone}, sparse index \
                         {sparse_index}, bin {bin}"
                    );
                    ctrlgit_core::trash::set_discard_to_trash(bin);
                    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
                    let area = Area::new("sparse_files");
                    let repo = sparse_with_a_marked_file_present(&area, cone, sparse_index);
                    let root = repo.to_str().unwrap();
                    let rows: Vec<FileChange> = paths
                        .iter()
                        .map(|path| FileChange {
                            status: "M".to_string(),
                            path: path.clone(),
                            old_path: None,
                        })
                        .collect();
                    let done = match way {
                        "discard files" => ctrlgit_core::ops::discard_files(root, &paths),
                        "discard unstaged files" => {
                            ctrlgit_core::ops::discard_unstaged_files(root, &paths).map(|_| ())
                        }
                        "discard unstaged changes" => {
                            ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
                        }
                        _ => ctrlgit_core::ops::restore_files_from(root, "HEAD", &paths, false)
                            .map(|_| ()),
                    };
                    assert!(done.is_ok(), "{what}: {done:?}");
                    assert_eq!(sparse_after(&repo), expected, "{what}");
                    assert_eq!(
                        binned_contents().contains(&b"mine\n".to_vec()),
                        bin,
                        "{what}: the local version in the bin"
                    );
                }
            }
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// A2: only what the bin takes loses its mark. A file the patterns leave out (not on disk)
/// keeps it through *Discard all changes* with the bin on, in every shape, while the file on disk
/// beside it is put back.
#[test]
fn a_sparse_checkouts_files_left_out_keep_their_mark_through_discard_all() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for (cone, sparse_index) in SPARSE_SHAPES {
        let what = format!("cone {cone}, sparse index {sparse_index}");
        let area = Area::new("sparse_left_out");
        let repo = sparse_with_a_marked_file_present(&area, cone, sparse_index);
        fs::remove_dir_all(repo.join("out")).unwrap();
        write(&repo, "top.txt", "changed\n");
        let root = repo.to_str().unwrap();
        let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
        assert!(!preview.loses("out/far.txt"), "{what}: {preview:#?}");
        let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
        assert!(done.is_ok(), "{what}: {done:?}");
        let (cfg, far, marks, status) = sparse_after(&repo);
        assert_eq!(
            (cfg.as_str(), far.as_str(), status.as_str()),
            ("second\n", "<NotFound>", ""),
            "{what}"
        );
        assert_eq!(marks, "H deep/a/cfg.txt\nS out/far.txt\n", "{what}");
        assert_eq!(
            fs::read_to_string(repo.join("top.txt")).unwrap(),
            "committed\n"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Code review 2026-12-01b, B1: a submodule's gitlink marked Assume Unchanged with a staged
/// commit. *Discard all changes* takes the staged commit back (`git reset` rewrites the entry)
/// and the mark went with it: `577b0d7` marks a file again after the reset, and the guard's diff
/// never lists a gitlink. Now the gitlink is marked again too, with the bin on and off, read in
/// process or not: the staged commit goes, the mark and the commit the submodule is at stay.
#[test]
fn a_marked_gitlink_with_a_staged_commit_keeps_its_mark_through_discard_all() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for in_process in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        for bin in [false, true] {
            let what = format!("in process {in_process}, bin {bin}");
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("marked_gitlink");
            let upstream = area.0.join("upstream");
            init(&upstream);
            write(&upstream, "x", "one\n");
            commit_all(&upstream, "one");
            let repo = area.0.join("repo");
            init(&repo);
            write(&repo, "a.txt", "committed\n");
            commit_all(&repo, "base");
            git(
                &repo,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    upstream.to_str().unwrap(),
                    "sub",
                ],
            );
            git(&repo, &["commit", "-qm", "submodule"]);
            let sub = repo.join("sub");
            git(&sub, &["config", "user.name", "CtrlGit Tests"]);
            git(&sub, &["config", "user.email", "tests@example.invalid"]);
            git(&sub, &["config", "commit.gpgsign", "false"]);
            write(&sub, "x", "two\n");
            commit_all(&sub, "two");
            let checked_out = git(&sub, &["rev-parse", "HEAD"]);
            git(&repo, &["add", "sub"]);
            git(&repo, &["update-index", "--assume-unchanged", "sub"]);
            write(&repo, "a.txt", "changed\n");
            let root = repo.to_str().unwrap();
            let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
            let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
            assert!(done.is_ok(), "{what}: {done:?}");
            assert_eq!(git(&repo, &["ls-files", "-v", "sub"]), "h sub\n", "{what}");
            assert_eq!(
                git(&repo, &["diff", "--cached", "--name-only"]),
                "",
                "{what}: the staged commit stayed"
            );
            // As a file marked so keeps its local version (C4), the submodule stays at the commit
            // it is at: the question named it kept, and git, told to assume it unchanged, lists
            // nothing. (The submodules of the index are read in process only.)
            assert!(
                !in_process
                    || preview
                        .kept
                        .iter()
                        .any(|kept| kept.path == "sub/" && kept.why == KeptWhy::Submodule),
                "{what}: {preview:#?}"
            );
            assert_eq!(git(&sub, &["rev-parse", "HEAD"]), checked_out, "{what}");
            assert_eq!(git(&repo, &["status", "--porcelain"]), "", "{what}");
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "committed\n"
            );
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// A2 costs no git process outside a sparse checkout: *Discard all changes* with the bin on, a
/// file marked Skip Worktree by hand and changed beside a changed file, reads the configuration
/// in process and never asks git for the marks nor unmarks anything (`bench_discard`: the same
/// commands as before on 25 000 files).
#[test]
fn outside_a_sparse_checkout_the_bin_asks_git_nothing_more() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("not_sparse");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "a.txt", "committed\n");
    write(&repo, "skipped.cfg", "committed\n");
    commit_all(&repo, "base");
    git(&repo, &["update-index", "--skip-worktree", "skipped.cfg"]);
    write(&repo, "skipped.cfg", "local\n");
    write(&repo, "a.txt", "changed\n");
    let root = repo.to_str().unwrap();
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
    ctrlgit_core::clear_git_command_log();
    let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
    assert!(done.is_ok(), "{done:?}");
    let commands: Vec<String> = ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.repo_path == root)
        .map(|entry| entry.command)
        .collect();
    assert!(
        commands.iter().any(|command| command.contains("reset")),
        "the discard's own commands are read: {commands:#?}"
    );
    assert!(
        commands.iter().all(|command| !command.contains("sparse")
            && !command.contains("--no-skip-worktree")
            && !command.contains("config")),
        "{commands:#?}"
    );
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "committed\n"
    );
    assert_eq!(
        fs::read_to_string(repo.join("skipped.cfg")).unwrap(),
        "local\n"
    );
    assert_eq!(
        git(&repo, &["ls-files", "-v", "skipped.cfg"]),
        "S skipped.cfg\n"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Counter-review of A2's fix: a file the patterns leave out with a staged change is not on disk,
/// keeps its mark and stays out, as with git's `reset --hard`: *Discard all changes* takes the
/// staged change back and writes nothing outside the patterns, with the bin on as off, read in
/// process or not. Only a file the bin takes from the disk loses its mark.
#[test]
fn a_staged_change_of_a_file_left_out_stays_out_with_the_bin_on() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for in_process in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        for bin in [false, true] {
            let what = format!("in process {in_process}, bin {bin}");
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("sparse_staged_out");
            let repo = area.0.join("repo");
            init(&repo);
            write(&repo, "d/x.txt", "committed\n");
            write(&repo, "out/far.txt", "one\n");
            write(&repo, "top.txt", "committed\n");
            commit_all(&repo, "base");
            write(&repo, "out/far.txt", "two\n");
            commit_all(&repo, "two");
            git(&repo, &["sparse-checkout", "set", "--cone", "d"]);
            git(&repo, &["reset", "-q", "--soft", "HEAD~1"]);
            assert!(!repo.join("out").exists());
            write(&repo, "top.txt", "changed\n");
            let root = repo.to_str().unwrap();
            let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
            let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
            assert!(done.is_ok(), "{what}: {done:?}");
            assert!(!repo.join("out/far.txt").exists(), "{what}: written");
            assert_eq!(
                git(
                    &repo,
                    &[
                        "-c",
                        "sparse.expectFilesOutsideOfPatterns=true",
                        "ls-files",
                        "-v",
                        "out/far.txt"
                    ]
                ),
                "S out/far.txt\n",
                "{what}"
            );
            assert_eq!(
                git(&repo, &["diff", "--cached", "--name-only"]),
                "",
                "{what}"
            );
            assert_eq!(
                fs::read_to_string(repo.join("top.txt")).unwrap(),
                "committed\n"
            );
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Counter-review of A2's fix: another git at work (its `index.lock`) in a sparse checkout is
/// CtrlGit's refusal, said before anything is touched, as outside one: the marks are cleared
/// only once the checks of the bin passed.
#[test]
fn another_git_at_work_refuses_a_sparse_discard_before_any_mark_changes() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("sparse_locked");
    let repo = sparse_with_a_marked_file_present(&area, true, false);
    let root = repo.to_str().unwrap();
    let preview = working_tree_preview(root, &WorkingTreeAction::DiscardAll).unwrap();
    fs::write(repo.join(".git/index.lock"), "").unwrap();
    let done = ctrlgit_core::ops::discard_all_asked(root, &preview);
    fs::remove_file(repo.join(".git/index.lock")).unwrap();
    assert!(
        matches!(&done, Err(AppError::Refused(why)) if why.contains("another git")),
        "{done:?}"
    );
    assert_eq!(marks(&repo), "S deep/a/cfg.txt\nS out/far.txt\n");
    assert_eq!(
        fs::read_to_string(repo.join("deep/a/cfg.txt")).unwrap(),
        "mine\n"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 9 of the invariant generator (`an-ignored-file-in-gits-way-goes-to-the-bin-with-no-row`,
/// seed `0xdef67a5356d58fd`), Matteo's answer of 05/12/2026: a committed folder (`out/`) the user
/// replaced with a file the repository ignores. The list shows the folder's files deleted and
/// nothing of the file; with the bin on, a discard of them (each discard of the app, *Discard all
/// changes*) puts the file in the bin first, as git would delete it to put the folder back. The
/// question now says it is an ignored file no list shows, where before it said only that it
/// stood in git's way; an untracked file there, which the list shows, is said as before.
#[test]
fn an_ignored_file_where_git_puts_back_a_folder_is_named_as_ignored() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let bin = ctrlgit_core::trash::bin_name();
    let ignored_said = format!(
        "'out' is an ignored file where git puts back a folder, and no list of changes shows \
         it: it goes to the {bin} first."
    );
    let rows = vec!["out/x.txt".to_string(), "out/y.txt".to_string()];
    for action in [
        WorkingTreeAction::DiscardAll,
        WorkingTreeAction::DiscardUnstagedFiles(rows.clone()),
        WorkingTreeAction::DiscardFiles(rows.clone()),
        WorkingTreeAction::DiscardUnstagedChanges(
            rows.iter()
                .map(|path| FileChange {
                    status: "D".into(),
                    path: path.clone(),
                    old_path: None,
                })
                .collect(),
        ),
    ] {
        for ignored in [true, false] {
            let area = Area::new("ignored_in_the_way");
            let repo = area.0.join("repo");
            init(&repo);
            write(
                &repo,
                ".gitignore",
                if ignored { "out\n" } else { "*.log\n" },
            );
            write(&repo, "out/x.txt", "x\n");
            write(&repo, "out/y.txt", "y\n");
            git(&repo, &["add", "-f", "."]);
            git(&repo, &["commit", "-qm", "base"]);
            fs::remove_dir_all(repo.join("out")).unwrap();
            write(&repo, "out", "the user's own file\n");
            let root = repo.to_str().unwrap();
            let preview = working_tree_preview(root, &action).unwrap();
            let note = preview.note().unwrap_or_default();
            assert!(preview.loses("out"), "{action:?}: {preview:#?}");
            if ignored {
                assert_eq!(preview.aside, ["out"], "{action:?}: {preview:#?}");
                assert_eq!(preview.aside_ignored, ["out"], "{action:?}: {preview:#?}");
                assert!(
                    note.contains(&ignored_said) && !note.contains("'out' stands"),
                    "{action:?}: {note}"
                );
            } else {
                // Untracked, a row of the list: the clean of *Discard all changes* takes it as
                // such; a discard of the deleted rows alone puts it aside, said as before.
                assert!(preview.aside_ignored.is_empty(), "{action:?}: {preview:#?}");
                assert!(!note.contains("ignored file"), "{action:?}: {note}");
                if !preview.aside.is_empty() {
                    assert!(
                        note.contains(&format!(
                            "'out' stands where git puts back what it has, and goes to the {bin} \
                             first."
                        )),
                        "{action:?}: {note}"
                    );
                }
            }
            let before = snapshot(&repo);
            let done = match &action {
                WorkingTreeAction::DiscardAll => {
                    ctrlgit_core::ops::discard_all_asked(root, &preview).map(|_| ())
                }
                WorkingTreeAction::DiscardUnstagedFiles(paths) => {
                    ctrlgit_core::ops::discard_unstaged_files_asked(root, paths, &preview)
                        .map(|_| ())
                }
                WorkingTreeAction::DiscardFiles(paths) => {
                    ctrlgit_core::ops::discard_files_asked(root, paths, &preview)
                }
                WorkingTreeAction::DiscardUnstagedChanges(files) => {
                    ctrlgit_core::ops::discard_unstaged_changes_asked(root, files, &preview)
                        .map(|_| ())
                }
                _ => unreachable!(),
            };
            assert!(done.is_ok(), "{action:?}: {done:?}");
            lost_only_what_it_named("ignored in the way", &before, &repo, &preview);
            assert_eq!(fs::read_to_string(repo.join("out/x.txt")).unwrap(), "x\n");
            assert!(
                binned_contents().contains(&b"the user's own file\n".to_vec()),
                "{action:?}: not in the bin"
            );
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}
