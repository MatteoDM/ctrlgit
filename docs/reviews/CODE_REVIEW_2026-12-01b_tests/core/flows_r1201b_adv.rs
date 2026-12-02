//! Exploratory tests of review 2026-12-01b, the adversarial pass. `finding_*` asserts a defect as
//! it is now; `held_*` asserts behaviour that is correct.

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::ops::{WorkingTreeAction, working_tree_preview};
use ctrlgit_core::repo::{RefreshOutcome, refresh_repo_state};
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
            "ctrlgit_r1201b_adv_{name}_{}_{nanos}_{}",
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

fn rows(text: &str) -> Vec<String> {
    let mut rows: Vec<String> = text
        .split('\0')
        .filter(|r| !r.is_empty())
        .map(str::to_string)
        .collect();
    rows.sort();
    rows
}

/// The index forms git writes that the tests of the fixes never set.
const FORMS: &[&str] = &["plain", "v4", "split", "split-v4", "many-files", "untracked-cache"];

fn set_form(repo: &Path, form: &str) {
    match form {
        "plain" => {}
        "v4" => {
            git(repo, &["update-index", "--index-version", "4"]);
        }
        "split" => {
            git(repo, &["config", "core.splitIndex", "true"]);
            git(repo, &["update-index", "--split-index"]);
        }
        "split-v4" => {
            git(repo, &["update-index", "--index-version", "4"]);
            git(repo, &["config", "core.splitIndex", "true"]);
            git(repo, &["update-index", "--split-index"]);
        }
        "many-files" => {
            git(repo, &["config", "feature.manyFiles", "true"]);
            git(repo, &["update-index", "--index-version", "4"]);
            git(repo, &["update-index", "--untracked-cache"]);
        }
        "untracked-cache" => {
            git(repo, &["config", "core.untrackedCache", "true"]);
            git(repo, &["update-index", "--untracked-cache"]);
            git(repo, &["status"]);
        }
        "sparse-index" => {
            git(repo, &["sparse-checkout", "init", "--cone", "--sparse-index"]);
            git(repo, &["sparse-checkout", "set", "d", "deep", "kept"]);
        }
        other => panic!("{other}"),
    }
}

/// Discard all changes with files marked Assume Unchanged (one with a staged change, one with a
/// change on disk only) and one marked Skip Worktree, in every index form: the marks and the
/// files' contents stay, the staged change goes, in process and through git.
#[test]
fn held_marks_and_files_survive_discard_all_in_every_index_form() {
    let _one = one_at_a_time();
    let mut wrong = Vec::new();
    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        for bin in [false, true] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            for form in FORMS {
                let area = Area::new("forms");
                let repo = area.0.join("repo");
                init(&repo);
                for name in ["d/staged.txt", "d/disk.txt", "deep/a/skip.txt", "kept/other.txt", "out/far.txt", "top.txt"] {
                    write(&repo, name, "committed\n");
                }
                commit_all(&repo, "base");
                set_form(&repo, form);
                write(&repo, "d/staged.txt", "staged\n");
                git(&repo, &["add", "d/staged.txt"]);
                git(&repo, &["update-index", "--assume-unchanged", "d/staged.txt", "d/disk.txt"]);
                git(&repo, &["update-index", "--skip-worktree", "deep/a/skip.txt"]);
                write(&repo, "d/disk.txt", "mine\n");
                write(&repo, "deep/a/skip.txt", "mine\n");
                write(&repo, "kept/other.txt", "changed\n");
                write(&repo, "kept/new.txt", "new\n");
                let what = format!("inproc {inproc} bin {bin} {form}");

                // The lists, in process and git's.
                if inproc {
                    match ctrlgit_core::git::inproc::status_porcelain(s(&repo)) {
                        Ok(ours) => {
                            let theirs = rows(&git(&repo, ctrlgit_core::git::parse::STATUS_ARGS));
                            if rows(&ours) != theirs {
                                wrong.push(format!("{what}: status in process {:?} git {theirs:?}", rows(&ours)));
                            }
                        }
                        Err(why) => eprintln!("FALLBACK status {what}: {why}"),
                    }
                    match ctrlgit_core::git::inproc::locally_ignored_files(s(&repo)) {
                        Ok(files) => {
                            let mut ours: Vec<String> = files.into_iter().map(|f| f.path).collect();
                            ours.sort();
                            if ours != ["d/disk.txt", "d/staged.txt", "deep/a/skip.txt"] {
                                wrong.push(format!("{what}: locally ignored {ours:?}"));
                            }
                        }
                        Err(why) => eprintln!("FALLBACK ignored {what}: {why}"),
                    }
                }

                let preview = match working_tree_preview(s(&repo), &WorkingTreeAction::DiscardAll) {
                    Ok(p) => p,
                    Err(e) => {
                        wrong.push(format!("{what}: preview {e}"));
                        continue;
                    }
                };
                let done = ctrlgit_core::ops::discard_all_asked(s(&repo), &preview);
                if let Err(e) = &done {
                    wrong.push(format!("{what}: discard {e}"));
                }
                let marks = git(&repo, &["ls-files", "-v"]);
                for line in ["h d/staged.txt", "h d/disk.txt", "S deep/a/skip.txt"] {
                    if !marks.lines().any(|l| l == line) {
                        wrong.push(format!("{what}: no '{line}' in {marks:?}"));
                    }
                }
                for (file, content) in [("d/disk.txt", "mine\n"), ("deep/a/skip.txt", "mine\n"), ("d/staged.txt", "staged\n"), ("kept/other.txt", "committed\n")] {
                    let now = fs::read_to_string(repo.join(file)).unwrap_or_else(|e| format!("<{e}>"));
                    if now != content {
                        wrong.push(format!("{what}: {file} is {now:?}"));
                    }
                }
                if repo.join("kept/new.txt").exists() {
                    wrong.push(format!("{what}: kept/new.txt stays"));
                }
                let cached = git(&repo, &["diff", "--cached", "--name-only"]);
                if !cached.is_empty() {
                    wrong.push(format!("{what}: staged {cached:?}"));
                }
                if let Err(e) = git_result(&repo, &["fsck", "--no-dangling"]) {
                    wrong.push(format!("{what}: fsck {e}"));
                }
            }
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
    ctrlgit_core::git::inproc::set_enabled(true);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn listed_by_refresh(repo: &Path) -> Vec<String> {
    let config = AppConfig::default();
    let (outcome, _) = refresh_repo_state(s(repo), 50, None, None, &config, None).expect("refresh");
    let RefreshOutcome::Full(state) = outcome else {
        panic!("a first refresh reads everything");
    };
    state.submodules.into_iter().map(|s| s.path).collect()
}

fn listed_by_git(repo: &Path) -> Vec<String> {
    git(repo, &["submodule", "status"])
        .lines()
        .filter_map(|l| l.get(1..)?.split_whitespace().nth(1).map(str::to_string))
        .collect()
}

/// A submodule added and not committed yet (its gitlink only in the index), where what hides
/// submodule changes from the list is set: `ignore = all` in `.gitmodules`, or
/// `diff.ignoreSubmodules`. git lists it (`git submodule status`).
#[test]
fn held_a_submodule_added_and_not_committed_is_listed_whatever_ignore_says() {
    let _one = one_at_a_time();
    let mut wrong = Vec::new();
    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        for case in ["none", "gitmodules-all", "config-all", "diff-all", "gitmodules-dirty", "unborn", "assumed", "skip", "intent"] {
            let area = Area::new("added");
            let lib = area.0.join("lib");
            init(&lib);
            write(&lib, "lib.txt", "lib\n");
            commit_all(&lib, "lib");
            let top = area.0.join("top");
            init(&top);
            if case != "unborn" {
                write(&top, "a.txt", "a\n");
                commit_all(&top, "base");
            }
            git(&top, &["submodule", "add", "-q", s(&lib), "deps/lib"]);
            match case {
                "gitmodules-all" => {
                    git(&top, &["config", "-f", ".gitmodules", "submodule.deps/lib.ignore", "all"]);
                    git(&top, &["add", ".gitmodules"]);
                }
                "gitmodules-dirty" => {
                    git(&top, &["config", "-f", ".gitmodules", "submodule.deps/lib.ignore", "dirty"]);
                    git(&top, &["add", ".gitmodules"]);
                }
                "config-all" => {
                    git(&top, &["config", "submodule.deps/lib.ignore", "all"]);
                }
                "diff-all" => {
                    git(&top, &["config", "diff.ignoreSubmodules", "all"]);
                }
                "assumed" => {
                    git(&top, &["update-index", "--assume-unchanged", "deps/lib"]);
                }
                "skip" => {
                    git(&top, &["update-index", "--skip-worktree", "deps/lib"]);
                }
                _ => {}
            }
            let ours = listed_by_refresh(&top);
            let theirs = listed_by_git(&top);
            if ours != theirs {
                wrong.push(format!("inproc {inproc} {case}: CtrlGit {ours:?}, git {theirs:?}"));
            }
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A sparse checkout with a tracked file that carries the Skip Worktree bit and is on disk
/// (marked by hand or from CtrlGit's menu inside the cone, or a file outside the patterns the
/// user wrote): git (2.36+) takes such a file for an ordinary one while it is there.
fn sparse_with_a_marked_file_present(area: &Area, cone: bool) -> PathBuf {
    let repo = area.0.join("repo");
    init(&repo);
    for name in ["d/x.txt", "deep/a/cfg.txt", "kept/other.txt", "out/far.txt", "top.txt"] {
        write(&repo, name, "committed\n");
    }
    commit_all(&repo, "base");
    write(&repo, "deep/a/cfg.txt", "second\n");
    commit_all(&repo, "second");
    if cone {
        git(&repo, &["sparse-checkout", "set", "--cone", "d", "deep", "kept"]);
    } else {
        git(&repo, &["sparse-checkout", "set", "--no-cone", "/*", "!/out/"]);
    }
    git(&repo, &["update-index", "--skip-worktree", "deep/a/cfg.txt"]);
    write(&repo, "deep/a/cfg.txt", "mine\n");
    repo
}

/// What the app has read by the time a discard is asked: lists made without writing the index
/// (CtrlGit starts git with `GIT_OPTIONAL_LOCKS=0`), so the bit stays in the index file.
fn as_the_app_has_read_it(repo: &Path) -> String {
    git(repo, &["--no-optional-locks", "status", "--porcelain"])
}

fn after(repo: &Path) -> (String, String, String) {
    let file = fs::read_to_string(repo.join("deep/a/cfg.txt"))
        .unwrap_or_else(|e| format!("<{}>", e.kind()));
    (
        file,
        git(repo, &["ls-files", "-v", "deep/a/cfg.txt"]),
        git(repo, &["--no-optional-locks", "status", "--porcelain"]),
    )
}

/// *Discard all changes* with the bin on: the bin takes the file git lists as changed, the bit
/// that git ignored while the file was there counts again once it is gone, and `git checkout --
/// .` leaves the file out. The discard answers that it went through; the tracked file is missing
/// from the working tree and `git status` is clean. With the bin off (git alone) the committed
/// version is written.
#[test]
fn finding_sparse_checkout_marked_file_is_missing_and_hidden_after_discard_all_with_the_bin() {
    let _one = one_at_a_time();
    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        for cone in [true, false] {
            let what = format!("inproc {inproc} cone {cone}");
            // The bin off: git's own result.
            ctrlgit_core::trash::set_discard_to_trash(false);
            let area = Area::new("sparse_all_off");
            let repo = sparse_with_a_marked_file_present(&area, cone);
            assert_eq!(as_the_app_has_read_it(&repo), " M deep/a/cfg.txt\n", "{what}");
            let preview = working_tree_preview(s(&repo), &WorkingTreeAction::DiscardAll).unwrap();
            ctrlgit_core::ops::discard_all_asked(s(&repo), &preview).expect("discard");
            let (file, mark, status) = after(&repo);
            assert_eq!(
                (file.as_str(), mark.as_str(), status.as_str()),
                ("second\n", "H deep/a/cfg.txt\n", ""),
                "{what}"
            );

            // The bin on.
            ctrlgit_core::trash::set_discard_to_trash(true);
            let area = Area::new("sparse_all_on");
            let repo = sparse_with_a_marked_file_present(&area, cone);
            assert_eq!(as_the_app_has_read_it(&repo), " M deep/a/cfg.txt\n", "{what}");
            let preview = working_tree_preview(s(&repo), &WorkingTreeAction::DiscardAll).unwrap();
            assert_eq!(preview.note(), None, "{what}: nothing is said of it");
            let done = ctrlgit_core::ops::discard_all_asked(s(&repo), &preview);
            assert!(done.is_ok(), "{what}: {done:?}");
            let (file, mark, status) = after(&repo);
            // The defect: correct is what the bin off gives.
            assert_eq!(
                (file.as_str(), mark.as_str(), status.as_str()),
                ("<entity not found>", "S deep/a/cfg.txt\n", ""),
                "{what}"
            );
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
    ctrlgit_core::git::inproc::set_enabled(true);
}

/// The row's own *Discard* (and the discard of its unstaged changes) with the bin on: the bin
/// takes the file, then `git checkout`/`git restore` no longer knows the path ("did not match
/// any file(s) known to git"). Said as a failure, with the file in the bin; with the bin off the
/// same discard goes through.
#[test]
fn finding_sparse_checkout_marked_file_discard_fails_after_the_bin_took_it() {
    let _one = one_at_a_time();
    let paths = vec!["deep/a/cfg.txt".to_string()];
    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        for cone in [true, false] {
            for unstaged_only in [false, true] {
                let what = format!("inproc {inproc} cone {cone} unstaged only {unstaged_only}");
                let discard = |repo: &Path| {
                    if unstaged_only {
                        ctrlgit_core::ops::discard_unstaged_files(s(repo), &paths).map(|_| ())
                    } else {
                        ctrlgit_core::ops::discard_files(s(repo), &paths)
                    }
                };
                ctrlgit_core::trash::set_discard_to_trash(false);
                let area = Area::new("sparse_file_off");
                let repo = sparse_with_a_marked_file_present(&area, cone);
                as_the_app_has_read_it(&repo);
                discard(&repo).expect("the bin off: git's discard");
                assert_eq!(after(&repo).0, "second\n", "{what}");

                ctrlgit_core::trash::set_discard_to_trash(true);
                let area = Area::new("sparse_file_on");
                let repo = sparse_with_a_marked_file_present(&area, cone);
                as_the_app_has_read_it(&repo);
                let error = discard(&repo).expect_err("the defect").to_string();
                assert!(
                    error.contains("then git failed") && error.contains("did not match any file"),
                    "{what}: {error}"
                );
                let (file, mark, status) = after(&repo);
                assert_eq!(
                    (file.as_str(), mark.as_str(), status.as_str()),
                    ("<entity not found>", "S deep/a/cfg.txt\n", ""),
                    "{what}"
                );
            }
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
    ctrlgit_core::git::inproc::set_enabled(true);
}
