//! What stands where a discard or a restore writes a tracked file (code review 2026-11-26,
//! section 13): a folder where git has a file (R1), a file where git has a folder (R2), which
//! `git restore` and `git checkout` delete with no word while `git status` lists only the file
//! as deleted; the bin and another git at work (R3); a file in conflict and the bin (R8). Every
//! way through `ops/working_tree_guard.rs` is tried, with the bin on and off. Tests never reach
//! the system's bin: [`ctrlgit_core::trash::stand_in_folder`] is read instead.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::types::FileChange;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin switch and its stand-in folder are global: these tests run one at a time.
static BIN: Mutex<()> = Mutex::new(());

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

/// A scratch folder, removed with the bin's stand-in folder when the test ends.
struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_in_the_way_{name}_{}_{nanos}",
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
        ctrlgit_core::trash::set_discard_to_trash(false);
    }
}

/// Every path under the bin's stand-in folder.
fn in_the_bin() -> Vec<String> {
    let mut names = Vec::new();
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            names.push(entry.path().to_string_lossy().replace('\\', "/"));
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    names
}

fn binned(name: &str) -> bool {
    in_the_bin().iter().any(|path| path.ends_with(name))
}

fn message(result: &ctrlgit_core::AppResult<()>) -> String {
    match result {
        Ok(()) => String::new(),
        Err(error) => error.to_string(),
    }
}

/// A repository whose committed file `a` is a folder `a/` now, holding the user's notes and,
/// with `repository`, a repository of their own with a commit: `git status` lists ` D a`.
fn file_become_folder(dir: &Path, repository: bool) -> PathBuf {
    let repo = dir.join("repo");
    init(&repo);
    commit_file(&repo, "a", "committed file\n");
    commit_file(&repo, "other.txt", "other\n");
    fs::remove_file(repo.join("a")).unwrap();
    write(&repo, "a/notes.txt", "my notes, never committed\n");
    if repository {
        let nested = repo.join("a/nested");
        init(&nested);
        commit_file(&nested, "n.txt", "history\n");
    }
    write(&repo, "other.txt", "changed\n");
    repo
}

fn unstaged_rows(repo: &Path) -> Vec<FileChange> {
    git(repo, &["status", "--porcelain=v1", "-z"])
        .split('\0')
        .filter(|entry| entry.len() > 3)
        .filter(|entry| entry.as_bytes()[1] != b' ' || entry.starts_with('?'))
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

/// The unstaged rows of the app's own list (`repo::working_status`), as the window shows them.
fn app_unstaged_rows(repo: &Path) -> Vec<FileChange> {
    let text = ctrlgit_core::repo::working_status(repo.to_str().unwrap()).expect("the list");
    ctrlgit_core::git::parse::parse_status(&text).unstaged
}

/// Code review 2026-11-26, section 13, R1: a tracked file become a folder holding a repository
/// is never deleted, by any way that writes the file back, the bin on or off: it stays, and the
/// message says why (a refusal when nothing else went).
#[test]
fn a_file_become_a_folder_holding_a_repository_is_never_deleted() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    type Way = fn(&str) -> ctrlgit_core::AppResult<()>;
    let ways: [(&str, Way); 6] = [
        ("Discard (to HEAD)", |root| {
            ctrlgit_core::ops::discard_files(root, &["a".to_string()])
        }),
        ("Discard (unstaged)", |root| {
            ctrlgit_core::ops::discard_unstaged_files(root, &["a".to_string()]).map(|_| ())
        }),
        ("Discard All Unstaged", |root| {
            let rows = unstaged_rows(Path::new(root));
            ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
        }),
        ("Discard all", |root| {
            ctrlgit_core::ops::discard_all(root).map(|_| ())
        }),
        ("Restore from HEAD", |root| {
            ctrlgit_core::ops::restore_file_from(root, "HEAD", "a", false).map(|_| ())
        }),
        ("Restore files from HEAD", |root| {
            ctrlgit_core::ops::restore_files_from(root, "HEAD", &["a".to_string()], false)
                .map(|_| ())
        }),
    ];
    for bin in [false, true] {
        for (name, way) in ways {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("repository");
            let repo = file_become_folder(&area.0, true);
            let result = way(repo.to_str().unwrap());
            let action = format!("{name}, bin {bin}");
            assert!(
                repo.join("a/nested/.git").is_dir() && repo.join("a/nested/n.txt").is_file(),
                "{action}: the repository in 'a/' was deleted: {result:?}"
            );
            assert!(
                repo.join("a/notes.txt").is_file(),
                "{action}: 'a/notes.txt' left the folder: {result:?}"
            );
            assert!(!binned("n.txt"), "{action}: the repository went to the bin");
            let said = message(&result);
            assert!(
                said.contains("'a/'") && said.contains("Git repository"),
                "{action}: the message does not say why 'a/' stayed: {result:?}"
            );
            // The rest of a discard of everything went: `other.txt` is back as committed.
            if name.starts_with("Discard all") || name == "Discard All Unstaged" {
                assert_eq!(
                    fs::read_to_string(repo.join("other.txt")).unwrap(),
                    "other\n",
                    "{action}"
                );
                assert!(
                    matches!(result, Err(AppError::PartlyDone(_))),
                    "{action}: {result:?}"
                );
            } else {
                assert!(
                    matches!(result, Err(AppError::Refused(_))),
                    "{action}: {result:?}"
                );
            }
        }
    }
}

/// R1 through the checkout's autostash: `git stash push -u` puts the file back with `reset
/// --hard`, which deletes the folder with a repository it never saves: the autostash is refused
/// before it runs, with why, and nothing moves.
#[test]
fn the_autostash_is_refused_over_a_file_become_a_folder_holding_a_repository() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let area = Area::new("autostash");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "a", "committed file\n");
    commit_file(&repo, "f.txt", "base\n");
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit_file(&repo, "f.txt", "other\n");
    git(&repo, &["checkout", "-q", "main"]);
    write(&repo, "f.txt", "mine\n");
    fs::remove_file(repo.join("a")).unwrap();
    let nested = repo.join("a/nested");
    init(&nested);
    commit_file(&nested, "n.txt", "history\n");
    write(&repo, "a/notes.txt", "my notes\n");
    let root = repo.to_str().unwrap().to_string();
    let result = ctrlgit_core::ops::checkout_with_autostash(&root, "other", || {
        let out = common::git()
            .args(["checkout", "-q", "other"])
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
    });
    assert!(repo.join("a/nested/.git").is_dir(), "{result:?}");
    assert!(repo.join("a/notes.txt").is_file(), "{result:?}");
    let Err(AppError::Refused(message)) = &result else {
        panic!("not refused: {result:?}");
    };
    assert!(message.contains("'a/'"), "{message}");
    assert_eq!(git(&repo, &["stash", "list"]), "");
    assert_eq!(fs::read_to_string(repo.join("f.txt")).unwrap(), "mine\n");
}

/// The same with the repository at the very path of the committed file (` T a`, found by phase
/// 5 of the restructuring's leftovers): the stash's `reset --hard` would delete it with its
/// history. Refused before it runs, with the bin on and off, and nothing moves.
#[test]
fn the_autostash_is_refused_over_a_repository_at_the_path_of_a_committed_file() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("autostash_at_the_file");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "a", "committed file\n");
        commit_file(&repo, "f.txt", "base\n");
        git(&repo, &["checkout", "-q", "-b", "other"]);
        commit_file(&repo, "f.txt", "other\n");
        git(&repo, &["checkout", "-q", "main"]);
        write(&repo, "f.txt", "mine\n");
        fs::remove_file(repo.join("a")).unwrap();
        let nested = repo.join("a");
        init(&nested);
        commit_file(&nested, "n.txt", "history\n");
        assert!(git(&repo, &["status", "--porcelain=v1"]).contains(" T a"));
        let root = repo.to_str().unwrap().to_string();
        let result = ctrlgit_core::ops::checkout_with_autostash(&root, "other", || {
            let out = common::git()
                .args(["checkout", "-q", "other"])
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
        });
        assert!(repo.join("a/.git").is_dir(), "bin {bin}: {result:?}");
        assert_eq!(git(&nested, &["log", "--format=%s"]), "n.txt\n");
        let Err(AppError::Refused(message)) = &result else {
            panic!("bin {bin}: not refused: {result:?}");
        };
        assert!(message.contains("'a/'"), "{message}");
        assert_eq!(git(&repo, &["stash", "list"]), "");
        assert_eq!(fs::read_to_string(repo.join("f.txt")).unwrap(), "mine\n");
        assert!(in_the_bin().is_empty(), "bin {bin}: {:?}", in_the_bin());
    }
}

/// R1 without a repository: with the bin on the folder goes there first, whole, the file is
/// written back and the message names the folder; with the bin off it stays, and the message
/// says why (the list of changes never showed what is in it).
#[test]
fn a_file_become_a_folder_goes_to_the_bin_first_or_stays() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for unstaged in [false, true] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("folder");
            let repo = file_become_folder(&area.0, false);
            let root = repo.to_str().unwrap();
            let result = if unstaged {
                ctrlgit_core::ops::discard_unstaged_files(root, &["a".to_string()])
                    .map(|done| done.in_the_bin())
            } else {
                ctrlgit_core::ops::discard_all(root).map(|done| done.in_the_bin())
            };
            let action = format!("unstaged {unstaged}, bin {bin}");
            if bin {
                let said = result.expect("discarded");
                assert!(binned("notes.txt"), "{action}: not in the bin");
                assert_eq!(
                    fs::read_to_string(repo.join("a")).unwrap(),
                    "committed file\n",
                    "{action}"
                );
                assert!(said.contains("'a/'"), "{action}: not named: {said}");
            } else {
                assert!(repo.join("a/notes.txt").is_file(), "{action}: {result:?}");
                let said = format!("{result:?}");
                assert!(
                    said.contains("'a/'") && said.contains("folder where git has a file"),
                    "{action}: {said}"
                );
                // What the list may miss is what the folder holds (the release review of
                // 2026-12-07, minor 5).
                assert!(
                    said.contains("may not show all it holds"),
                    "{action}: {said}"
                );
            }
        }
    }
}

/// A file staged as new (`A`) and made a folder since, then everything discarded: the `reset`
/// takes the file out of the index and the clean of `.` would delete the folder, which no list
/// showed (`git status` says `AD a`). It goes to the bin first, or stays with the bin off.
#[test]
fn a_new_file_become_a_folder_is_not_cleaned_without_a_copy() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("added");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "kept.txt", "kept\n");
        write(&repo, "a", "new\n");
        git(&repo, &["add", "a"]);
        fs::remove_file(repo.join("a")).unwrap();
        write(&repo, "a/notes.txt", "my notes\n");
        let result = ctrlgit_core::ops::discard_all(repo.to_str().unwrap()).map(|_| ());
        assert!(
            repo.join("a/notes.txt").is_file() || (bin && binned("notes.txt")),
            "bin {bin}: 'a/notes.txt' was deleted with no copy: {result:?}"
        );
    }
}

/// R2: a committed folder `d/` the user replaced with a file `d` (`?? d`); a discard of the row
/// ` D d/x` puts `d` in the bin first, or with the bin off leaves it and says why; *Restore*
/// names it in what it replaces (`uncommitted_paths`, its confirmation).
#[test]
fn a_folder_become_a_file_goes_to_the_bin_first_or_stays() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for unstaged in [false, true] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("file");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "d/x", "committed\n");
            fs::remove_dir_all(repo.join("d")).unwrap();
            write(&repo, "d", "my notes in a file named d\n");
            let root = repo.to_str().unwrap();
            let paths = ["d/x".to_string()];
            let result = if unstaged {
                ctrlgit_core::ops::discard_unstaged_files(root, &paths).map(|_| ())
            } else {
                ctrlgit_core::ops::discard_files(root, &paths)
            };
            let action = format!("unstaged {unstaged}, bin {bin}");
            if bin {
                assert!(binned("-d"), "{action}: 'd' is not in the bin: {result:?}");
                assert_eq!(
                    fs::read_to_string(repo.join("d/x")).unwrap(),
                    "committed\n",
                    "{action}"
                );
            } else {
                assert_eq!(
                    fs::read_to_string(repo.join("d")).unwrap(),
                    "my notes in a file named d\n",
                    "{action}: {result:?}"
                );
                let Err(AppError::Refused(said)) = &result else {
                    panic!("{action}: not refused: {result:?}");
                };
                assert!(
                    said.contains("'d'") && said.contains("file where git has a folder"),
                    "{action}: {said}"
                );
                // A file holds nothing: the list may miss the file itself.
                assert!(
                    said.contains("may not show it.") && !said.contains("all it holds"),
                    "{action}: {said}"
                );
            }
        }
    }

    // Restore: the confirmation names `d`, and the bin takes it first.
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("restore");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "d/x", "committed\n");
        fs::remove_dir_all(repo.join("d")).unwrap();
        write(&repo, "d", "my notes in a file named d\n");
        let root = repo.to_str().unwrap();
        let asked = ctrlgit_core::ops::uncommitted_paths(root, &["d/x".to_string()]).unwrap();
        assert!(asked.iter().any(|path| path == "d"), "bin {bin}: {asked:?}");
        ctrlgit_core::ops::restore_file_from(root, "HEAD", "d/x", false).unwrap();
        assert_eq!(bin, binned("-d"), "bin {bin}");
    }
}

/// R3: with the bin on, another git at work (its `index.lock` there) refuses the discard before
/// the bin takes anything; and when git fails once the bin took the files, the error says they
/// are in the bin, never only git's message.
#[test]
fn the_bin_waits_for_another_git_and_an_error_after_it_says_where_the_files_are() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("lock");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "committed\n");
    write(&repo, "f.txt", "an hour of work\n");
    fs::write(repo.join(".git/index.lock"), "").unwrap();
    let root = repo.to_str().unwrap();
    for (name, result) in [
        (
            "Discard",
            ctrlgit_core::ops::discard_files(root, &["f.txt".to_string()]),
        ),
        (
            "Discard all",
            ctrlgit_core::ops::discard_all(root).map(|_| ()),
        ),
        (
            "Restore",
            ctrlgit_core::ops::restore_file_from(root, "HEAD", "f.txt", false).map(|_| ()),
        ),
    ] {
        assert_eq!(
            fs::read_to_string(repo.join("f.txt")).unwrap(),
            "an hour of work\n",
            "{name}: {result:?}"
        );
        let Err(AppError::Refused(said)) = &result else {
            panic!("{name}: not refused: {result:?}");
        };
        assert!(said.contains("index.lock"), "{name}: {said}");
    }
    assert!(in_the_bin().is_empty());
    fs::remove_file(repo.join(".git/index.lock")).unwrap();

    // git failing after the bin: the Git directory made read-only, so git can't take its lock.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let git_dir = repo.join(".git");
        let mode = fs::metadata(&git_dir).unwrap().permissions().mode();
        fs::set_permissions(&git_dir, fs::Permissions::from_mode(0o555)).unwrap();
        // As root the folder stays writable: nothing to show then.
        let writable = fs::write(git_dir.join("probe"), "").is_ok();
        let result = ctrlgit_core::ops::discard_files(root, &["f.txt".to_string()]);
        fs::set_permissions(&git_dir, fs::Permissions::from_mode(mode)).unwrap();
        if !writable {
            let bin = ctrlgit_core::trash::bin_name();
            let Err(AppError::PartlyDone(said)) = &result else {
                panic!("not said as done in part: {result:?}");
            };
            assert!(said.contains(&format!("in the {bin}")), "{said}");
            assert!(binned("f.txt"));
        }
    }
}

/// R8: a file in conflict discarded from the list of unstaged files with the bin on: `git
/// restore --worktree` refuses it, so the discard is refused before the bin takes it.
#[test]
fn a_file_in_conflict_is_not_binned_before_git_refuses_it() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let area = Area::new("conflict");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "c.txt", "base\n");
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit_file(&repo, "c.txt", "theirs\n");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "c.txt", "ours\n");
    let _ = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(&repo)
        .output();
    write(&repo, "c.txt", "my resolution, half done\n");
    write(&repo, "other.txt", "untracked\n");
    ctrlgit_core::trash::set_discard_to_trash(true);
    let result = ctrlgit_core::ops::discard_unstaged_files(
        repo.to_str().unwrap(),
        &["c.txt".to_string(), "other.txt".to_string()],
    )
    .map(|_| ());
    assert_eq!(
        fs::read_to_string(repo.join("c.txt")).unwrap(),
        "my resolution, half done\n",
        "{result:?}"
    );
    assert!(repo.join("other.txt").is_file(), "{result:?}");
    assert!(in_the_bin().is_empty(), "{:?}", in_the_bin());
    let Err(AppError::Refused(said)) = &result else {
        panic!("not refused: {result:?}");
    };
    assert!(
        said.contains("'c.txt'") && said.contains("conflict"),
        "{said}"
    );
}

/// How the committed file a repository replaces was committed (`git diff --raw HEAD` then says
/// `:<mode> 160000 … T`).
#[derive(Debug, Clone, Copy)]
enum Committed {
    File,
    Executable,
    Link,
}

/// A repository whose committed file `c/e0.txt` (of `committed`'s kind) is a repository of the
/// user's now, at the very path, with a commit (`rm c/e0.txt; git clone … c/e0.txt`): `git
/// status` lists ` T c/e0.txt`. `other.txt` is changed, `c/keep.txt` is not.
fn file_become_repository(dir: &Path, committed: Committed) -> PathBuf {
    let repo = dir.join("repo");
    init(&repo);
    commit_file(&repo, "c/keep.txt", "kept\n");
    match committed {
        Committed::File => commit_file(&repo, "c/e0.txt", "committed file\n"),
        Committed::Executable => {
            write(&repo, "c/e0.txt", "#!/bin/sh\n");
            git(&repo, &["add", "--", "c/e0.txt"]);
            git(&repo, &["update-index", "--chmod=+x", "--", "c/e0.txt"]);
            git(&repo, &["commit", "-qm", "c/e0.txt"]);
        }
        Committed::Link => {
            // Committed as a link, never made on disk (Windows may not make one).
            write(&repo, "target.txt", "keep.txt");
            let id = git(&repo, &["hash-object", "-w", "--", "target.txt"]);
            fs::remove_file(repo.join("target.txt")).unwrap();
            git(
                &repo,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("120000,{},c/e0.txt", id.trim()),
                ],
            );
            git(&repo, &["commit", "-qm", "c/e0.txt"]);
        }
    }
    commit_file(&repo, "other.txt", "other\n");
    let _ = fs::remove_file(repo.join("c/e0.txt"));
    let nested = repo.join("c/e0.txt");
    init(&nested);
    commit_file(&nested, "n.txt", "history\n");
    write(&repo, "other.txt", "changed\n");
    let status = git(&repo, &["status", "--porcelain=v1"]);
    assert!(status.contains(" T c/e0.txt"), "{committed:?}: {status}");
    repo
}

/// Found by phase 5 of the restructuring's leftovers (roadmap, 07/12/2026): a committed file (a
/// file, an executable, a link) replaced by a repository at its very path, which `git diff`
/// lists as `:100644 160000 … T`, is kept and named as any repository in a folder where git has
/// a file, by every way that writes the file back, the bin on and off; the confirmation names
/// it too. It was deleted with its history by all but the row's discard with the bin off.
#[test]
fn a_file_become_a_repository_at_its_path_is_never_deleted() {
    use ctrlgit_core::ops::{KeptWhy, WorkingTreeAction, working_tree_preview};
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    type Way = fn(&str) -> ctrlgit_core::AppResult<()>;
    type Action = fn(&Path) -> WorkingTreeAction;
    fn file() -> Vec<String> {
        vec!["c/e0.txt".to_string()]
    }
    fn folder() -> Vec<String> {
        vec!["c".to_string()]
    }
    let ways: [(&str, Way, Action); 10] = [
        (
            "Discard (row, unstaged)",
            |root| ctrlgit_core::ops::discard_unstaged_files(root, &file()).map(|_| ()),
            |_| WorkingTreeAction::DiscardUnstagedFiles(file()),
        ),
        (
            "Discard (row, to HEAD)",
            |root| ctrlgit_core::ops::discard_files(root, &file()),
            |_| WorkingTreeAction::DiscardFiles(file()),
        ),
        (
            "Discard All Unstaged",
            |root| {
                let rows = unstaged_rows(Path::new(root));
                ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
            },
            |repo| WorkingTreeAction::DiscardUnstagedChanges(unstaged_rows(repo)),
        ),
        // The app's own list (read in process) shows ` D c/e0.txt` and `?? c/e0.txt/` where
        // git shows ` T c/e0.txt`: its rows, as the window passes them.
        (
            "Discard All Unstaged (the app's rows)",
            |root| {
                let rows = app_unstaged_rows(Path::new(root));
                ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
            },
            |repo| WorkingTreeAction::DiscardUnstagedChanges(app_unstaged_rows(repo)),
        ),
        (
            "Discard (the app's untracked row)",
            |root| {
                ctrlgit_core::ops::discard_unstaged_files(root, &["c/e0.txt/".to_string()])
                    .map(|_| ())
            },
            |_| WorkingTreeAction::DiscardUnstagedFiles(vec!["c/e0.txt/".to_string()]),
        ),
        (
            "Discard all",
            |root| ctrlgit_core::ops::discard_all(root).map(|_| ()),
            |_| WorkingTreeAction::DiscardAll,
        ),
        (
            "Discard folder (to HEAD)",
            |root| ctrlgit_core::ops::discard_files(root, &folder()),
            |_| WorkingTreeAction::DiscardFiles(folder()),
        ),
        (
            "Discard folder (unstaged)",
            |root| ctrlgit_core::ops::discard_unstaged_files(root, &folder()).map(|_| ()),
            |_| WorkingTreeAction::DiscardUnstagedFiles(folder()),
        ),
        (
            "Restore from HEAD",
            |root| {
                ctrlgit_core::ops::restore_file_from(root, "HEAD", "c/e0.txt", false).map(|_| ())
            },
            |_| WorkingTreeAction::Restore {
                rev: "HEAD".to_string(),
                paths: file(),
                remove_if_absent: false,
            },
        ),
        (
            "Restore files from HEAD",
            |root| ctrlgit_core::ops::restore_files_from(root, "HEAD", &file(), false).map(|_| ()),
            |_| WorkingTreeAction::Restore {
                rev: "HEAD".to_string(),
                paths: file(),
                remove_if_absent: false,
            },
        ),
    ];
    for committed in [Committed::File, Committed::Executable, Committed::Link] {
        for bin in [false, true] {
            for (name, way, action) in ways {
                ctrlgit_core::trash::set_discard_to_trash(bin);
                let area = Area::new("repository_at_the_file");
                let repo = file_become_repository(&area.0, committed);
                let root = repo.to_str().unwrap();
                let what = format!("{name}, {committed:?}, bin {bin}");
                let preview = working_tree_preview(root, &action(&repo)).expect("the preview");
                assert!(
                    !preview.loses("c/e0.txt/n.txt") && !preview.loses("c/e0.txt/"),
                    "{what}: the confirmation says the repository goes: {preview:?}"
                );
                assert!(
                    preview.refusal.as_deref().is_some_and(|why| {
                        why.contains("'c/e0.txt/'") && why.contains("Git repository")
                    }) || preview.kept.iter().any(|kept| {
                        kept.path.trim_end_matches('/') == "c/e0.txt"
                            && matches!(kept.why, KeptWhy::InTheWayRepository | KeptWhy::Repository)
                    }),
                    "{what}: the confirmation does not name the repository: {preview:?}"
                );
                let result = way(root);
                assert!(
                    repo.join("c/e0.txt/.git").is_dir() && repo.join("c/e0.txt/n.txt").is_file(),
                    "{what}: the repository at 'c/e0.txt' was deleted: {result:?}"
                );
                assert_eq!(
                    git(&repo.join("c/e0.txt"), &["log", "--format=%s"]),
                    "n.txt\n",
                    "{what}: its history"
                );
                assert!(!binned("n.txt"), "{what}: the repository went to the bin");
                let said = message(&result);
                assert!(
                    said.contains("'c/e0.txt/'") && said.contains("Git repository"),
                    "{what}: the message does not say why 'c/e0.txt/' stayed: {result:?}"
                );
                assert_eq!(
                    fs::read_to_string(repo.join("c/keep.txt")).unwrap(),
                    "kept\n",
                    "{what}"
                );
                if name.starts_with("Discard all") || name.starts_with("Discard All Unstaged") {
                    assert_eq!(
                        fs::read_to_string(repo.join("other.txt")).unwrap(),
                        "other\n",
                        "{what}"
                    );
                    assert!(
                        matches!(result, Err(AppError::PartlyDone(_))),
                        "{what}: {result:?}"
                    );
                } else {
                    assert!(
                        matches!(result, Err(AppError::Refused(_))),
                        "{what}: {result:?}"
                    );
                }
            }
        }
    }
}

/// The same repository staged (`git add` of the clone, git's "embedded git repository": `git
/// status` lists `T  c/e0.txt`, the index a gitlink where `HEAD` has a file): a discard back to
/// `HEAD` writes the file over it. The staged row's discard with the bin off deleted it while its
/// confirmation said the submodule stays (the counter-review of phase 6); every way back to
/// `HEAD` keeps it now and names it once, as a repository in git's way.
#[test]
fn a_staged_repository_at_the_path_of_a_committed_file_is_never_deleted() {
    use ctrlgit_core::ops::{KeptWhy, WorkingTreeAction, working_tree_preview};
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    type Way = fn(&str) -> ctrlgit_core::AppResult<()>;
    let ways: [(&str, Way, WorkingTreeAction); 3] = [
        (
            "Discard (staged row)",
            |root| ctrlgit_core::ops::discard_files(root, &["c/e0.txt".to_string()]),
            WorkingTreeAction::DiscardFiles(vec!["c/e0.txt".to_string()]),
        ),
        (
            "Discard folder (to HEAD)",
            |root| ctrlgit_core::ops::discard_files(root, &["c".to_string()]),
            WorkingTreeAction::DiscardFiles(vec!["c".to_string()]),
        ),
        (
            "Discard all",
            |root| ctrlgit_core::ops::discard_all(root).map(|_| ()),
            WorkingTreeAction::DiscardAll,
        ),
    ];
    for bin in [false, true] {
        for (name, way, action) in &ways {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("staged_repository_at_the_file");
            let repo = file_become_repository(&area.0, Committed::File);
            git(&repo, &["add", "--", "c/e0.txt"]);
            assert!(git(&repo, &["status", "--porcelain=v1"]).contains("T  c/e0.txt"));
            let root = repo.to_str().unwrap();
            let what = format!("{name}, bin {bin}");
            let preview = working_tree_preview(root, action).expect("the preview");
            let named: Vec<&KeptWhy> = preview
                .kept
                .iter()
                .filter(|kept| kept.path.trim_end_matches('/') == "c/e0.txt")
                .map(|kept| &kept.why)
                .collect();
            // Refused when nothing else goes, named once otherwise; never as a submodule kept.
            let refused = preview
                .refusal
                .as_deref()
                .is_some_and(|why| why.contains("'c/e0.txt/'") && why.contains("Git repository"));
            assert!(
                (refused && named.is_empty()) || named == vec![&KeptWhy::InTheWayRepository],
                "{what}: {preview:?}"
            );
            assert!(!preview.loses("c/e0.txt/n.txt"), "{what}: {preview:?}");
            let result = way(root);
            assert!(
                repo.join("c/e0.txt/.git").is_dir() && repo.join("c/e0.txt/n.txt").is_file(),
                "{what}: the repository at 'c/e0.txt' was deleted: {result:?}"
            );
            assert_eq!(
                git(&repo.join("c/e0.txt"), &["log", "--format=%s"]),
                "n.txt\n",
                "{what}"
            );
            assert!(!binned("n.txt"), "{what}: the repository went to the bin");
            let said = message(&result);
            assert!(
                said.contains("'c/e0.txt/'") && said.contains("Git repository"),
                "{what}: {result:?}"
            );
        }
    }
}
