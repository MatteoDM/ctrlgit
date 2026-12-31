//! What a discard, a Hard Reset or a restore does with a file another program saves while it runs, or
//! while it waits (DISCARD-4, RESET-6 and RESTOREFILE-6 of the search for lost work), and with what it
//! used to pass over in its question (DISCARD-7, RESTOREFILE-2 and RESTOREFILE-4).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{self, WorkingTreeAction, working_tree_preview};
use ctrlgit_core::types::FileChange;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(0);
/// The tests' bin, and whether discards go there, are the process's.
static BIN: Mutex<()> = Mutex::new(());
/// The repositories open: the last one to go takes the tests' bin with it, or its 55 000 files stay in
/// the temporary folder after every run, until that has no room for more. Held over the removal: a
/// test starting meanwhile waits, then bins anew.
static OPEN: Mutex<usize> = Mutex::new(0);

fn open() -> std::sync::MutexGuard<'static, usize> {
    OPEN.lock().unwrap_or_else(|failed| failed.into_inner())
}

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("ctrlgit_saved_{}_{id}", std::process::id()));
        std::fs::create_dir_all(&root).expect("create the repository");
        let repo = Self(ctrlgit_core::git::discover::canonical_path(&root).expect("canonical"));
        *open() += 1;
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
        std::fs::write(file, contents).expect("write");
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.0.join(file)).ok()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn unstaged(&self) -> Vec<FileChange> {
        let output = common::git()
            .args(["status", "--porcelain=v1", "-z"])
            .current_dir(&self.0)
            .output()
            .expect("start git");
        String::from_utf8_lossy(&output.stdout)
            .split('\0')
            .filter(|entry| entry.len() > 3)
            .filter(|entry| entry.as_bytes()[1] != b' ')
            .map(|entry| FileChange {
                status: entry[1..2].to_string(),
                path: entry[3..].to_string(),
                old_path: None,
            })
            .collect()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        let mut open = open();
        *open -= 1;
        if *open == 0 {
            let _ = std::fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        }
    }
}

fn in_the_bin(contents: &str) -> bool {
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                pending.push(entry.path());
            } else if std::fs::read_to_string(entry.path()).is_ok_and(|text| text == contents) {
                return true;
            }
        }
    }
    false
}

/// A repository of its own at `path`, with one commit, to add as a submodule.
fn submodule_at(repo: &Repo, path: &str) {
    let folder = repo.0.join(path);
    std::fs::create_dir_all(&folder).expect("create the folder");
    let inside = std::mem::ManuallyDrop::new(Repo(folder));
    inside.git(&["init", "-q", "-b", "main"]);
    inside.git(&["config", "user.name", "CtrlGit Test"]);
    inside.git(&["config", "user.email", "ctrlgit@example.invalid"]);
    inside.write("in", "in\n");
    inside.commit("one");
}

/// Another program: as soon as the bin has taken `once_gone`, writes `file`.
fn saves(repo: &Repo, once_gone: &str, file: &str, contents: &str) -> std::thread::JoinHandle<()> {
    let (gone, file, contents) = (
        repo.0.join(once_gone),
        repo.0.join(file),
        contents.to_string(),
    );
    std::thread::spawn(move || {
        let started = Instant::now();
        while gone.exists() {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "the bin never took it"
            );
            std::hint::spin_loop();
        }
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("create the folder");
        std::fs::write(file, contents).expect("save");
    })
}

const SAVED: &str = "typed while it ran\n";
const MANY: usize = 1500;

/// Many files changed, so that the bin takes a while after the first (`m/0000`), and `b.txt` as
/// committed.
fn changed_files() -> Repo {
    let repo = Repo::new();
    repo.write("b.txt", "b\n");
    repo.write("d/c.txt", "c\n");
    for n in 0..MANY {
        repo.write(&format!("m/{n:04}"), "m\n");
    }
    repo.commit("files");
    for n in 0..MANY {
        repo.write(&format!("m/{n:04}"), "changed\n");
    }
    repo
}

#[test]
fn changes_discard_all__keeps_a_file_saved_meanwhile() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for how in ["all", "unstaged", "folder"] {
        // A file that was clean, and one the bin takes, saved again.
        for file in ["b.txt", "m/0000"] {
            let repo = changed_files();
            repo.write("b-was/x", "x\n");
            let target = if how == "folder" { "m/0001" } else { file };
            let root = repo.root();
            let list = repo.unstaged();
            let rows = vec!["m".to_string()];
            let action = match how {
                "all" => WorkingTreeAction::DiscardAll,
                "unstaged" => WorkingTreeAction::DiscardUnstagedChanges(list.clone()),
                _ => WorkingTreeAction::DiscardUnstagedFiles(rows.clone()),
            };
            let shown = working_tree_preview(root, &action).expect("the question");
            let editor = saves(&repo, "m/0002", target, SAVED);
            let done = match how {
                "all" => ops::discard_all_asked(root, &shown).map(drop),
                "unstaged" => ops::discard_unstaged_changes_asked(root, &list, &shown).map(drop),
                _ => ops::discard_unstaged_files_asked(root, &rows, &shown).map(drop),
            };
            editor.join().expect("the save");
            // One saved before the bin came to it goes there with the others, as any change.
            if repo.read(target).as_deref() == Some(SAVED) {
                let said = done.expect_err("said").to_string();
                assert!(
                    said.contains(&format!("'{target}' was saved while")),
                    "{how}: {said}"
                );
            } else {
                assert!(in_the_bin(SAVED), "{how}, {target}: gone, {done:?}");
            }
            assert_eq!(
                repo.read("m/0700").as_deref(),
                Some("m\n"),
                "{how}: the rest is back"
            );
        }
    }
}

/// So with a file that was deleted when the discard began, staged or not, and with one given exactly that had
/// nothing to lose: by a discard of rows and a restore too.
#[test]
fn changes_discard__keeps_a_deleted_or_clean_file_saved_meanwhile() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for how in ["all", "unstaged", "rows", "rows to HEAD", "restore"] {
        for was in ["deleted", "staged deleted", "clean"] {
            if was == "staged deleted" && how.starts_with("unstaged") {
                continue;
            }
            let repo = changed_files();
            match was {
                "deleted" => std::fs::remove_file(repo.0.join("b.txt")).expect("delete"),
                "clean" => {}
                _ => drop(repo.git(&["rm", "-q", "b.txt"])),
            }
            let root = repo.root();
            let list = repo.unstaged();
            let mut rows: Vec<String> = (0..MANY).map(|n| format!("m/{n:04}")).collect();
            if !(was == "staged deleted" && how == "rows") {
                rows.push("b.txt".to_string());
            }
            let head = repo.git(&["rev-parse", "HEAD"]);
            let mine = format!("{SAVED}{how} {was}\n");
            let editor = saves(&repo, "m/0002", "b.txt", &mine);
            let done = match how {
                "all" => ops::discard_all(root).map(drop),
                "unstaged" => ops::discard_unstaged_changes(root, &list).map(drop),
                "rows" => ops::discard_unstaged_files(root, &rows).map(drop),
                "restore" => {
                    ops::restore_files_known(root, &head, &rows, true, Some(&rows)).map(drop)
                }
                _ => ops::discard_files(root, &rows),
            };
            editor.join().expect("the save");
            assert!(
                repo.read("b.txt").as_deref() == Some(mine.as_str()) || in_the_bin(&mine),
                "{how}, {was}: gone, {done:?}"
            );
            if how == "restore" && repo.read("b.txt").as_deref() == Some(mine.as_str()) {
                let said = done.expect_err("said").to_string();
                assert!(said.contains("'b.txt' was saved while"), "{was}: {said}");
                assert!(
                    !said.contains("The version before"),
                    "none is there: {said}"
                );
            }
        }
    }
}

#[test]
fn reset_hard__a_file_saved_meanwhile_goes_to_the_bin_too() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    // A clean file; one only the commit has; one marked Assume Unchanged; one the bin took.
    for file in ["b.txt", "old.txt", "d/c.txt", "m/0000"] {
        let repo = changed_files();
        repo.git(&["stash", "push", "-q"]);
        repo.write("old.txt", "old\n");
        let target = repo.commit("has old.txt");
        repo.git(&["rm", "-q", "old.txt"]);
        repo.git(&["commit", "-qm", "without it"]);
        repo.git(&["stash", "pop", "-q"]);
        repo.git(&["update-index", "--assume-unchanged", "d/c.txt"]);
        let contents = format!("{SAVED}{file}");
        let shown = working_tree_preview(
            repo.root(),
            &WorkingTreeAction::HardReset {
                commit: target.clone(),
            },
        )
        .expect("the question");
        let editor = saves(&repo, "m/0002", file, &contents);
        let done = ops::hard_reset_asked(repo.root(), &target, &shown);
        editor.join().expect("the save");
        assert!(
            repo.read(file).as_deref() == Some(&contents) || in_the_bin(&contents),
            "{file}: gone, {done:?}"
        );
        done.unwrap_or_else(|error| panic!("{file}: {error}"));
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), target);
        assert_eq!(repo.read("old.txt").as_deref(), Some("old\n"));
    }
}

/// A program that goes on writing a file (a log): the reset gave up with the other files in the bin, and out
/// of the folder. The program may miss a look of the reset's, which then ends as any other: tried until it
/// does not. On Unix alone, where that takes a few seconds: on Windows each try is slow, and most miss.
#[cfg(unix)]
#[test]
fn reset_hard__a_file_saved_without_end_is_named_and_the_others_are_reset() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let named = (0..30).find_map(|_| reset_beside_a_log());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let said = named.expect("saved at every look, once in thirty times");
    assert!(said.starts_with("Reset (hard) to "), "{said}");
    assert!(
        said.contains("'app.log' is saved again and again"),
        "{said}"
    );
}

/// What a Hard Reset says of `app.log`, written all along, when it says something; the other files are the
/// commit's in any case.
#[cfg(unix)]
fn reset_beside_a_log() -> Option<String> {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let repo = Repo::new();
    // Each look of git's at the log takes longer than the program between two writes: it reads the file, as
    // long as it was.
    repo.git(&["config", "filter.slow.clean", "sleep 0.05; cat"]);
    repo.write(".gitattributes", "*.log filter=slow\n");
    repo.write("app.log", "one\n");
    repo.write("src/a.txt", "a\n");
    let commit = repo.commit("one");
    repo.write("src/a.txt", "changed\n");
    let over = Arc::new(AtomicBool::new(false));
    let program = {
        let (log, over) = (repo.0.join("app.log"), over.clone());
        std::thread::spawn(move || {
            let mut line = 0;
            while !over.load(Ordering::Relaxed) {
                line += 1;
                let _ = std::fs::write(&log, format!("{:03}\n", line % 1000));
                std::thread::sleep(Duration::from_micros(100));
            }
        })
    };
    let said = ops::hard_reset(repo.root(), &commit);
    over.store(true, Ordering::Relaxed);
    program.join().expect("the program ends");
    // git itself failed: the log cut under the filter that makes it slow here, or made again as git wrote
    // it, after a look the program had missed.
    let by_git = ["external filter", "File exists"];
    let failed = |error: &AppError| by_git.iter().any(|why| error.to_string().contains(why));
    if said.as_ref().is_err_and(failed) {
        return None;
    }
    assert_eq!(repo.read("src/a.txt").as_deref(), Some("a\n"), "{said:?}");
    match said {
        Ok(_) => None,
        Err(AppError::PartlyDone(said)) => {
            assert!(in_the_bin("changed\n"));
            Some(said)
        }
        Err(error) => panic!("not reset: {error:?}"),
    }
}

/// So with what is saved before the plan ends: a filter of the repository, which git runs on the file marked
/// *Assume Unchanged* once everything else is read, saves it. Where the bin takes nothing too, and in a folder
/// that stands where a file goes.
#[test]
fn reset_hard__a_file_saved_while_the_plan_reads_is_kept() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for was in ["deleted", "deletion staged", "clean", "a folder"] {
        for another_changed in [true, false] {
            let repo = Repo::new();
            let to = if was == "a folder" {
                "gone.txt/in"
            } else {
                "gone.txt"
            };
            repo.git(&[
                "config",
                "filter.saves.clean",
                &format!("if test -f .git/now; then rm .git/now; cp .git/typed {to}; fi; cat"),
            ]);
            repo.write(".gitattributes", "marked filter=saves\n");
            for file in ["changed.txt", "gone.txt", "marked"] {
                repo.write(file, "as committed\n");
            }
            let head = repo.commit("files");
            repo.git(&["update-index", "--assume-unchanged", "marked"]);
            if another_changed {
                repo.write("changed.txt", "changed\n");
            }
            let gone = repo.0.join("gone.txt");
            match was {
                "clean" => {}
                "deletion staged" => drop(repo.git(&["rm", "-q", "gone.txt"])),
                _ => std::fs::remove_file(&gone).expect("delete"),
            }
            if was == "a folder" {
                std::fs::create_dir(&gone).expect("a folder there");
            }
            let mine = format!("{SAVED}{was} {another_changed}\n");
            repo.write(".git/typed", &mine);
            repo.write(".git/now", "");
            let done = ops::hard_reset(repo.root(), &head);
            let case = format!("{was}, another changed: {another_changed}: {done:?}");
            assert!(!repo.0.join(".git/now").exists(), "the filter ran: {case}");
            assert!(
                repo.read(to).as_deref() == Some(mine.as_str()) || in_the_bin(&mine),
                "gone: {case}"
            );
            // It says that something is in the bin, when that is where it went.
            assert_eq!(
                in_the_bin(&mine),
                done.as_ref().is_ok_and(|done| done.binned),
                "{case}"
            );
        }
    }
}

/// A folder replaced by hand with a file of its name: git deletes that file to make the folder again. It is
/// named in the question, and goes to the bin, whatever stood in the folder.
#[test]
fn reset_hard__a_file_in_place_of_a_folder_goes_to_the_bin() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for what in [
        "alone",
        "a new file staged in it",
        "one the commit lacks",
        "marked",
        "a submodule",
        "a submodule in its place",
    ] {
        let repo = Repo::new();
        repo.write("other", "other\n");
        if what == "a submodule" {
            submodule_at(&repo, "d/s");
        } else {
            repo.write("d/x", "x\n");
        }
        let to = repo.commit("a folder");
        match what {
            "a new file staged in it" | "one the commit lacks" => {
                repo.write("d/a", "new\n");
                repo.git(&["add", "d/a"]);
                if what == "one the commit lacks" {
                    repo.commit("adds it");
                }
            }
            "marked" => drop(repo.git(&["update-index", "--assume-unchanged", "d/x"])),
            "a submodule in its place" => {
                repo.git(&["rm", "-rq", "d"]);
                submodule_at(&repo, "d");
                repo.commit("a submodule");
            }
            _ => {}
        }
        std::fs::remove_dir_all(repo.0.join("d")).expect("delete the folder");
        let mine = format!("mine, {what}\n");
        repo.write("d", &mine);
        repo.write("other", "changed\n");
        let action = WorkingTreeAction::HardReset { commit: to.clone() };
        let shown = working_tree_preview(repo.root(), &action).expect("the question");
        assert!(
            shown.lost.contains(&"d".to_string()),
            "{what}: {:?}",
            shown.lost
        );
        ops::hard_reset_asked(repo.root(), &to, &shown).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(in_the_bin(&mine), "{what}: gone");
    }
}

/// git leaves a file that stands where the folder of one marked Skip Worktree was, when the commit has
/// the same version of it: so does the reset, without naming it.
#[test]
fn reset_hard__leaves_a_file_where_the_folder_of_a_skipped_one_was() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = Repo::new();
    repo.write("d/x", "x\n");
    repo.write("other", "other\n");
    let to = repo.commit("a folder");
    repo.git(&["update-index", "--skip-worktree", "d/x"]);
    std::fs::remove_dir_all(repo.0.join("d")).expect("delete the folder");
    repo.write("d", "mine\n");
    repo.write("other", "changed\n");
    let action = WorkingTreeAction::HardReset { commit: to.clone() };
    let shown = working_tree_preview(repo.root(), &action).expect("the question");
    assert_eq!(shown.lost, ["other"]);
    ops::hard_reset_asked(repo.root(), &to, &shown).expect("the reset");
    assert_eq!(repo.read("d").as_deref(), Some("mine\n"));
    assert_eq!(repo.read("other").as_deref(), Some("other\n"));
}

/// A folder that comes where the commit writes a file stops the reset, which says where the files are.
#[test]
fn reset_hard__a_folder_that_came_meanwhile_stops_it() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = changed_files();
    std::fs::remove_file(repo.0.join("b.txt")).expect("delete");
    let head = repo.git(&["rev-parse", "HEAD"]);
    let editor = saves(&repo, "m/0002", "b.txt/in", SAVED);
    let error = ops::hard_reset(repo.root(), &head)
        .expect_err("stopped")
        .to_string();
    editor.join().expect("the save");
    assert!(
        error.contains("'b.txt/' came where the commit writes"),
        "{error}"
    );
    assert!(
        error.contains("already"),
        "it says where the others are: {error}"
    );
    assert_eq!(repo.read("b.txt/in").as_deref(), Some(SAVED));
}

/// Nothing is taken for a save where the commit has a folder and this branch a file, or the reverse, or where
/// something stands that git leaves.
#[test]
fn reset_hard__a_file_that_becomes_a_folder_is_no_save() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = Repo::new();
    repo.write("f", "a file\n");
    repo.write("d/x", "in a folder\n");
    repo.write("other", "other\n");
    let files = repo.commit("a file");
    std::fs::remove_file(repo.0.join("f")).expect("delete");
    std::fs::remove_dir_all(repo.0.join("d")).expect("delete");
    repo.write("f/deep", "deep\n");
    repo.write("d", "a file\n");
    let folders = repo.commit("a folder");
    for to in [&files, &folders, &files] {
        repo.write("other", "changed\n");
        ops::hard_reset(repo.root(), to).expect("reset");
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
        assert_eq!(&repo.git(&["rev-parse", "HEAD"]), to);
    }
    // The commit has nothing where this one has a file, and a folder of the user's stands there.
    repo.git(&["rm", "-q", "f"]);
    let without = repo.commit("without it");
    repo.git(&["reset", "-q", "--hard", &files]);
    std::fs::remove_file(repo.0.join("f")).expect("delete");
    repo.write("f/mine", "mine\n");
    repo.write("other", "changed\n");
    ops::hard_reset(repo.root(), &without).expect("reset");
    assert_eq!(repo.read("f/mine").as_deref(), Some("mine\n"));
}

/// A staged change put back by hand is no save: the reset goes through, and says nothing of it. One saved
/// with other content is.
#[test]
fn reset_hard__a_staged_change_put_back_by_hand_is_no_save() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = changed_files();
    repo.write("b.txt", "staged\n");
    repo.git(&["add", "b.txt"]);
    repo.write("b.txt", "b\n");
    let head = repo.git(&["rev-parse", "HEAD"]);
    ops::hard_reset(repo.root(), &head).expect("reset");
    assert!(!in_the_bin("b\n"), "nothing of it is taken for a save");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");

    repo.write("b.txt", "staged\n");
    repo.git(&["add", "b.txt"]);
    repo.write("b.txt", "b\n");
    for n in 0..MANY {
        repo.write(&format!("m/{n:04}"), "changed again\n");
    }
    let mine = format!("{SAVED}over the staged one\n");
    let editor = saves(&repo, "m/0002", "b.txt", &mine);
    let done = ops::hard_reset(repo.root(), &head);
    editor.join().expect("the save");
    assert!(
        repo.read("b.txt").as_deref() == Some(mine.as_str()) || in_the_bin(&mine),
        "gone, {done:?}"
    );
}

/// A file put meanwhile where the folder of a deleted one goes, or in an empty folder where one goes.
#[test]
fn changes_discard_all__keeps_what_came_where_a_deleted_file_goes() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for (folder, to) in [(false, "d"), (true, "b.txt/in")] {
        let repo = changed_files();
        if folder {
            std::fs::remove_file(repo.0.join("b.txt")).expect("delete");
            std::fs::create_dir(repo.0.join("b.txt")).expect("a folder there");
        } else {
            std::fs::remove_dir_all(repo.0.join("d")).expect("delete");
        }
        let mine = format!("{SAVED}{to}\n");
        let editor = saves(&repo, "m/0002", to, &mine);
        let done = ops::discard_all(repo.root());
        editor.join().expect("the save");
        assert!(
            repo.read(to).as_deref() == Some(mine.as_str()) || in_the_bin(&mine),
            "{to}: gone, {done:?}"
        );
        assert_eq!(
            repo.read("m/0700").as_deref(),
            Some("m\n"),
            "the rest is back"
        );
    }
}

/// So when several files are restored from a commit.
#[test]
fn changes_restore_file__keeps_what_came_where_a_deleted_file_goes() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for (folder, to) in [(false, "d"), (true, "b.txt/in")] {
        let repo = changed_files();
        let mut rows: Vec<String> = (0..MANY).map(|n| format!("m/{n:04}")).collect();
        if folder {
            std::fs::remove_file(repo.0.join("b.txt")).expect("delete");
            std::fs::create_dir(repo.0.join("b.txt")).expect("a folder there");
            rows.push("b.txt".into());
        } else {
            std::fs::remove_dir_all(repo.0.join("d")).expect("delete");
            rows.push("d/c.txt".into());
        }
        let mine = format!("{SAVED}restore {to}\n");
        let editor = saves(&repo, "m/0002", to, &mine);
        let done = ops::restore_files_from(repo.root(), "HEAD", &rows, true);
        editor.join().expect("the save");
        assert!(
            repo.read(to).as_deref() == Some(mine.as_str()) || in_the_bin(&mine),
            "{to}: gone, {done:?}"
        );
    }
}

/// A file that stood where the folder goes from the start is no save: the restore replaces it. One saved
/// again meanwhile is.
#[test]
fn changes_restore_file__a_file_in_place_of_the_folder_is_replaced() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for (rows, mine) in [
        (["d/x"].as_slice(), None),
        (&["d", "d/x"], None),
        (&["d/x"], Some("mine, one row\n")),
        (&["d", "d/x"], Some("mine, both\n")),
    ] {
        let repo = Repo::new();
        repo.write("d/x", "x\n");
        let folder = repo.commit("a folder");
        repo.git(&["rm", "-rq", "d"]);
        repo.write("d", "a file\n");
        repo.commit("a file");
        if let Some(mine) = mine {
            repo.write("d", mine);
        }
        let rows: Vec<String> = rows.iter().map(|row| row.to_string()).collect();
        ops::restore_files_from(repo.root(), &folder, &rows, true)
            .unwrap_or_else(|e| panic!("{rows:?} {mine:?}: {e}"));
        assert_eq!(
            repo.read("d/x").as_deref(),
            Some("x\n"),
            "{rows:?} {mine:?}"
        );
        assert!(mine.is_none_or(in_the_bin), "{rows:?} {mine:?}: gone");
    }

    let repo = changed_files();
    let folder = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["rm", "-rq", "--cached", "d"]);
    std::fs::remove_dir_all(repo.0.join("d")).expect("delete");
    repo.write("d", "a file\n");
    repo.git(&["add", "d"]);
    repo.git(&["commit", "-qm", "a file"]);
    let mut rows: Vec<String> = (0..MANY).map(|n| format!("m/{n:04}")).collect();
    rows.push("d/c.txt".into());
    let mine = format!("{SAVED}over the file\n");
    let editor = saves(&repo, "m/0002", "d", &mine);
    let done = ops::restore_files_from(repo.root(), &folder, &rows, true);
    editor.join().expect("the save");
    assert!(
        repo.read("d").as_deref() == Some(mine.as_str()) || in_the_bin(&mine),
        "gone, {done:?}"
    );
}

/// `git stash --include-untracked` saves a file that stands where a submodule removed from the index was:
/// a checkout that puts the changes aside is not refused for it. It is where the index still has the
/// submodule: the stash would delete the file.
#[test]
fn branch_checkout_with_changes__a_file_where_a_removed_submodule_was_is_put_aside() {
    for removed in [true, false] {
        let repo = Repo::new();
        repo.write("other", "other\n");
        submodule_at(&repo, "sub");
        repo.commit("a submodule");
        repo.git(&["checkout", "-qb", "side"]);
        repo.write("other", "side\n");
        repo.git(&["commit", "-qam", "side"]);
        repo.git(&["checkout", "-q", "main"]);
        if removed {
            repo.git(&["rm", "-q", "--cached", "sub"]);
        }
        std::fs::remove_dir_all(repo.0.join("sub")).expect("delete the submodule");
        repo.write("sub", "mine\n");
        repo.write("other", "changed\n");
        let done = ops::checkout_with_autostash(repo.root(), "side", || {
            let output = common::git()
                .args(["checkout", "-q", "side"])
                .current_dir(&repo.0)
                .output()
                .expect("start git");
            match output.status.success() {
                true => Ok(()),
                false => Err(AppError::GitError(
                    String::from_utf8_lossy(&output.stderr).into_owned(),
                )),
            }
        });
        if removed {
            assert!(
                !matches!(done, Err(AppError::Refused(_))),
                "refused: {done:?}"
            );
            assert_eq!(repo.git(&["branch", "--show-current"]), "side");
            let saved = repo.read("sub").is_some_and(|text| text == "mine\n")
                || repo.git(&["show", "stash^3:sub"]) == "mine";
            assert!(saved, "gone: {done:?}");
        } else {
            assert!(matches!(done, Err(AppError::Refused(_))), "{done:?}");
            assert_eq!(repo.read("sub").as_deref(), Some("mine\n"));
        }
    }
}

/// The row of a file that stands where a tracked folder was: it is named and goes to the bin, also when
/// what the folder had is marked Assume Unchanged, which no diff lists. With the bin off it stays.
#[test]
fn changes_discard__a_file_in_place_of_a_folder_goes_to_the_bin() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        for marked in [false, true] {
            for (staged_too, row) in [(false, "d"), (true, "d"), (false, "d/"), (true, "d/")] {
                let case = format!("{row}, bin {bin}, marked {marked}, staged too {staged_too}");
                let repo = Repo::new();
                repo.write("d/x", "x\n");
                repo.write("other", "other\n");
                repo.commit("a folder");
                if marked {
                    repo.git(&["update-index", "--assume-unchanged", "d/x"]);
                }
                std::fs::remove_dir_all(repo.0.join("d")).expect("delete the folder");
                let mine = format!("mine, {case}\n");
                repo.write("d", &mine);
                repo.write("other", "changed\n");
                let rows = [row.to_string(), "other".to_string()];
                let action = match staged_too {
                    true => WorkingTreeAction::DiscardFiles(rows.to_vec()),
                    false => WorkingTreeAction::DiscardUnstagedFiles(rows.to_vec()),
                };
                let shown = working_tree_preview(repo.root(), &action).expect("the question");
                assert_eq!(
                    shown.lost.contains(&"d".to_string()),
                    bin,
                    "{case}: {shown:?}"
                );
                let done = match staged_too {
                    true => ops::discard_files_asked(repo.root(), &rows, &shown).map(drop),
                    false => {
                        ops::discard_unstaged_files_asked(repo.root(), &rows, &shown).map(drop)
                    }
                };
                let stays = repo.read("d").as_deref() == Some(mine.as_str());
                assert!(
                    stays != bin && (stays || in_the_bin(&mine)),
                    "{case}: {done:?}"
                );
                assert_eq!(repo.read("other").as_deref(), Some("other\n"), "{case}");
            }
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(true);
}

/// A marked file, whose changes no status lists, that stands where the restore makes a folder.
#[test]
fn changes_restore_file__names_a_marked_file_where_the_folder_goes() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for mark in ["--assume-unchanged", "--skip-worktree"] {
        let repo = Repo::new();
        repo.write("d/x", "x\n");
        let folder = repo.commit("a folder");
        repo.git(&["rm", "-rq", "d"]);
        repo.write("d", "a file\n");
        repo.commit("a file");
        repo.git(&["update-index", mark, "d"]);
        let mine = format!("mine, {mark}\n");
        repo.write("d", &mine);
        let rows = ["d/x".to_string()];
        assert_eq!(
            ops::uncommitted_paths(repo.root(), &rows).expect("the question"),
            ["d"],
            "{mark}"
        );
        let done = ops::restore_files_from(repo.root(), &folder, &rows, true);
        let stays = repo.read("d").as_deref() == Some(mine.as_str());
        assert!(stays || in_the_bin(&mine), "{mark}: gone, {done:?}");
    }
}

/// A file saved where the folder of a submodule is missing, or a folder above it: git would delete it to
/// make the folder again.
#[test]
fn changes_discard_all__keeps_what_came_where_a_missing_submodule_goes() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for (sub, to) in [("sub", "sub"), ("s/sub", "s")] {
        for reset in [false, true] {
            let repo = changed_files();
            submodule_at(&repo, sub);
            repo.git(&["add", sub]);
            repo.git(&["commit", "-qm", "a submodule"]);
            let head = repo.git(&["rev-parse", "HEAD"]);
            std::fs::remove_dir_all(repo.0.join(to)).expect("delete");
            let mine = format!("{SAVED}{to} {reset}\n");
            let editor = saves(&repo, "m/0002", to, &mine);
            let done = match reset {
                true => ops::hard_reset(repo.root(), &head).map(drop),
                false => ops::discard_all(repo.root()).map(drop),
            };
            editor.join().expect("the save");
            assert!(
                repo.read(to).as_deref() == Some(mine.as_str()) || in_the_bin(&mine),
                "{to}, reset {reset}: gone, {done:?}"
            );
        }
    }
}

/// The same where the commit has a folder of files in place of the submodule.
#[test]
fn reset_hard__keeps_what_came_where_a_missing_submodule_was() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = changed_files();
    let to = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["rm", "-rq", "--cached", "d"]);
    std::fs::remove_dir_all(repo.0.join("d")).expect("delete");
    submodule_at(&repo, "d");
    repo.git(&["add", "d"]);
    repo.git(&["commit", "-qm", "a submodule"]);
    std::fs::remove_dir_all(repo.0.join("d")).expect("delete");
    let mine = format!("{SAVED}in place of the submodule\n");
    let editor = saves(&repo, "m/0002", "d", &mine);
    let done = ops::hard_reset(repo.root(), &to);
    editor.join().expect("the save");
    assert!(
        repo.read("d").as_deref() == Some(mine.as_str()) || in_the_bin(&mine),
        "gone, {done:?}"
    );
}

/// The row of a file that stands where the files of a folder are all marked Skip Worktree, or left out
/// by a sparse checkout: git has nothing to put back there, and the other rows are discarded all the same.
#[test]
fn changes_discard__a_file_in_place_of_a_skipped_folder_stops_nothing() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        for sparse in [false, true] {
            for (staged_too, row) in [(false, "d"), (true, "d"), (false, "d/"), (true, "d/")] {
                let case = format!("{row}, bin {bin}, sparse {sparse}, staged too {staged_too}");
                let repo = Repo::new();
                repo.write("d/x", "x\n");
                repo.write("k/y", "y\n");
                repo.write("other", "other\n");
                repo.commit("a folder");
                if sparse {
                    repo.git(&["sparse-checkout", "set", "k"]);
                } else {
                    repo.git(&["update-index", "--skip-worktree", "d/x"]);
                    std::fs::remove_dir_all(repo.0.join("d")).expect("delete the folder");
                }
                let mine = format!("mine, {case}\n");
                repo.write("d", &mine);
                repo.write("other", "changed\n");
                let rows = [row.to_string(), "other".to_string()];
                let done = match staged_too {
                    true => ops::discard_files(repo.root(), &rows).map(drop),
                    false => ops::discard_unstaged_files(repo.root(), &rows).map(drop),
                };
                assert_eq!(
                    repo.read("other").as_deref(),
                    Some("other\n"),
                    "{case}: {done:?}"
                );
                let stays = repo.read("d").as_deref() == Some(mine.as_str());
                assert!(
                    stays != bin && (stays || in_the_bin(&mine)),
                    "{case}: {done:?}"
                );
                assert!(!bin || done.is_ok(), "{case}: {done:?}");
            }
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(true);
}

/// Nothing is saved meanwhile: nothing is said, whatever the plan left as it was on purpose.
#[test]
fn changes_discard_all__says_nothing_of_a_save_when_there_is_none() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = Repo::new();
    for file in ["a.txt", "back.txt", "marked.txt", "touched.txt"] {
        repo.write(file, "1\n");
    }
    let head = repo.commit("c1");
    repo.write("a.txt", "2\n");
    // Staged, then put back by hand; marked and changed; only touched.
    repo.write("back.txt", "2\n");
    repo.git(&["add", "back.txt"]);
    repo.write("back.txt", "1\n");
    repo.git(&["update-index", "--assume-unchanged", "marked.txt"]);
    repo.write("marked.txt", "mine\n");
    repo.write("touched.txt", "1\n");
    let done = ops::discard_all(repo.root()).expect("nothing to say");
    assert!(done.binned);
    assert_eq!(repo.read("marked.txt").as_deref(), Some("mine\n"));
    repo.write("a.txt", "3\n");
    repo.write("touched.txt", "1\n");
    let action = WorkingTreeAction::HardReset {
        commit: head.clone(),
    };
    let shown = working_tree_preview(repo.root(), &action).expect("the question");
    ops::hard_reset_asked(repo.root(), &head, &shown).expect("the reset");
}

/// *Restore This Version* of a file saved since the window looked at it.
#[test]
fn changes_restore_file__refuses_over_a_save_nobody_asked_about() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let repo = Repo::new();
        repo.write("a.txt", "1\n");
        let first = repo.commit("c1");
        repo.write("a.txt", "2\n");
        repo.commit("c2");
        let known = ops::uncommitted_paths(repo.root(), &["a.txt".into()]).expect("the read");
        assert!(known.is_empty());
        repo.write("a.txt", SAVED);
        let refused = ops::restore_file_known(repo.root(), &first, "a.txt", false, Some(&known))
            .expect_err("refused");
        assert!(matches!(refused, AppError::Refused(_)), "{refused}");
        assert!(
            refused
                .to_string()
                .contains("'a.txt' has uncommitted changes now"),
            "{refused}"
        );
        assert_eq!(repo.read("a.txt").as_deref(), Some(SAVED));
        let paths = ["a.txt".to_string()];
        ops::restore_files_known(repo.root(), &first, &paths, true, Some(&[]))
            .expect_err("refused");
        // Asked about: replaced.
        ops::restore_file_known(repo.root(), &first, "a.txt", false, Some(&paths))
            .expect("the restore");
        assert_eq!(repo.read("a.txt").as_deref(), Some("1\n"));
    }
    ctrlgit_core::trash::set_discard_to_trash(true);
}

#[test]
fn changes_restore_file__names_a_marked_file_in_the_folder_it_replaces() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    for mark in ["--assume-unchanged", "--skip-worktree"] {
        let repo = Repo::new();
        repo.write("config", "a file\n");
        let file = repo.commit("a file");
        repo.git(&["rm", "-q", "config"]);
        repo.write("config/local.toml", "tracked\n");
        repo.write("config/same.toml", "tracked\n");
        repo.commit("a folder");
        repo.git(&["update-index", mark, "config/local.toml"]);
        let mine = format!("my settings {mark}\n");
        repo.write("config/local.toml", &mine);
        let asked = ops::uncommitted_paths(repo.root(), &["config".into()]).expect("the read");
        assert_eq!(asked, ["config/local.toml"], "{mark}");
        let done = ops::restore_file_known(repo.root(), &file, "config", false, Some(&asked))
            .expect("the restore");
        assert!(done.binned && in_the_bin(&mine), "{mark}");
        assert_eq!(repo.read("config").as_deref(), Some("a file\n"));
    }
}

#[test]
fn changes_restore_file__remove_leaves_a_folder_that_has_its_name_now() {
    let repo = Repo::new();
    repo.write("a.txt", "a\n");
    let before = repo.commit("before");
    repo.write("config", "a file\n");
    repo.commit("adds config");
    repo.git(&["rm", "-q", "config"]);
    repo.write("config/one.toml", "1\n");
    repo.write("config/two.toml", "2\n");
    repo.commit("a folder");
    let refused = ops::restore_file_from(repo.root(), &before, "config", true)
        .expect_err("refused")
        .to_string();
    assert!(refused.contains("'config' is a folder now"), "{refused}");
    let both = ["config".to_string(), "a.txt".to_string()];
    let done = ops::restore_files_from(repo.root(), &before, &both, true).expect("the restore");
    assert!(done.removed.is_empty(), "{done:?}");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    // The file, when it is there, still goes.
    repo.write("new.txt", "new\n");
    repo.commit("adds new.txt");
    ops::restore_file_from(repo.root(), &before, "new.txt", true).expect("removed");
    assert!(repo.read("new.txt").is_none());
}

/// A row added with `git add -N`: gone, as *Discard All* takes it, never emptied and left there.
#[test]
fn changes_discard__a_file_added_with_no_content_goes_whole() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        for rows in [&["n.txt"][..], &["d"], &["d", "a.txt"], &["n.txt", "a.txt"]] {
            let repo = Repo::new();
            repo.write("a.txt", "a\n");
            repo.commit("c1");
            let text = format!("my notes {bin} {rows:?}\n");
            repo.write("a.txt", "changed\n");
            repo.write("n.txt", &text);
            repo.write("d/n.txt", &text);
            repo.write("empty", "");
            repo.git(&["add", "-N", "n.txt", "d/n.txt"]);
            repo.git(&["add", "empty"]);
            let paths: Vec<String> = rows.iter().map(|row| row.to_string()).collect();
            let action = WorkingTreeAction::DiscardUnstagedFiles(paths.clone());
            let shown = working_tree_preview(repo.root(), &action).expect("the question");
            let file = if rows[0] == "d" { "d/n.txt" } else { "n.txt" };
            assert!(shown.loses(file), "{rows:?}: {shown:?}");
            ops::discard_unstaged_files_asked(repo.root(), &paths, &shown)
                .unwrap_or_else(|error| panic!("bin {bin}, {rows:?}: {error}"));
            assert_eq!(repo.read(file), None, "bin {bin}, {rows:?}");
            assert_eq!(in_the_bin(&text), bin, "{rows:?}");
            let listed = repo.git(&["ls-files"]);
            assert!(!listed.lines().any(|line| line == file), "{listed}");
            assert_eq!(
                repo.read("a.txt").as_deref(),
                Some(if rows.contains(&"a.txt") {
                    "a\n"
                } else {
                    "changed\n"
                })
            );
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(true);
}

/// *Discard all changes* and *Hard Reset* in a repository at the root of a mounted disk kept, but for a
/// `git clean` after the bin, what the bin had just taken there (DISCARD-2): none runs.
#[test]
fn changes_discard_all__runs_no_clean_after_the_bin() {
    let _one = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let repo = Repo::new();
    repo.write("a.txt", "a\n");
    repo.commit("c1");
    repo.write("a.txt", "2\n");
    repo.write("new.txt", "new\n");
    ops::discard_all(repo.root()).expect("the discard");
    let ran: Vec<String> = ctrlgit_core::git::exec::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.repo_path == repo.root())
        .map(|entry| entry.command)
        .collect();
    assert!(
        !ran.is_empty() && !ran.iter().any(|command| command.contains("clean")),
        "{ran:?}"
    );
}
