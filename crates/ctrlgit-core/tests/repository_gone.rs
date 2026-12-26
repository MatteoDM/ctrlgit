//! The repository of a tab that lost its `.git` (a submodule deinitialized in a terminal, a `.git`
//! deleted) while another repository is above its folder: git goes up and acts on that one. A *Hard
//! Reset* threw its uncommitted changes away and said that nothing went (ALTRUI-8 of the data loss
//! hunt). Every git CtrlGit starts looks at the folder first (`git::exec::git_command`), so every
//! action is refused; the repository above never changes.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{self, WorkingTreeAction, hard_reset, working_tree_preview};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin's switch and the in-process reads are one for the process.
static TURN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_gone_{}_{nanos}_{}",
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
        .args([
            "-c",
            "maintenance.auto=false",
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
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn repository(root: &Path) {
    fs::create_dir_all(root).unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Tests"),
        ("user.email", "tests@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
        ("maintenance.auto", "false"),
    ] {
        git(root, &["config", key, value]);
    }
    fs::write(root.join("a.txt"), "one\n").unwrap();
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-qm", "first"]);
}

/// `above`, with uncommitted work, and `above/inside`, whose `.git` is gone. A file of the same
/// name is in both.
fn above_and_inside(area: &Area, name: &str) -> (PathBuf, PathBuf) {
    let above = area.0.join(name);
    repository(&above);
    fs::write(above.join(".gitignore"), "inside/\n").unwrap();
    git(&above, &["add", ".gitignore"]);
    git(&above, &["commit", "-qm", "second"]);
    git(&above, &["branch", "side"]);
    fs::write(above.join("a.txt"), "work of the one above\n").unwrap();
    fs::write(above.join("staged.txt"), "staged\n").unwrap();
    git(&above, &["add", "staged.txt"]);
    let inside = above.join("inside");
    repository(&inside);
    fs::write(inside.join("a.txt"), "work inside\n").unwrap();
    fs::remove_dir_all(inside.join(".git")).unwrap();
    (above, inside)
}

fn state(above: &Path) -> [String; 6] {
    [
        git(above, &["status", "--porcelain", "--untracked-files=all"]),
        git(above, &["ls-files", "--stage"]),
        git(above, &["for-each-ref"]) + &git(above, &["symbolic-ref", "HEAD"]),
        fs::read_to_string(above.join(".git/config")).unwrap(),
        fs::read_to_string(above.join("a.txt")).unwrap(),
        fs::read_to_string(above.join("inside/a.txt")).unwrap(),
    ]
}

fn each_action(check: impl Fn(&Path, &str, &str)) {
    let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for (bin, in_process) in [(false, true), (true, true), (false, false)] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        ctrlgit_core::git::inproc::set_enabled(in_process);
        let area = Area::new();
        let (above, inside) = above_and_inside(&area, "above");
        let commit = git(&above, &["rev-parse", "HEAD~1"]).trim().to_string();
        check(&above, inside.to_str().unwrap(), &commit);
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    ctrlgit_core::trash::set_discard_to_trash(false);
}

#[test]
fn reset_hard__a_repository_without_its_git_folder_is_refused() {
    each_action(|above, inside, commit| {
        let before = state(above);
        let action = WorkingTreeAction::HardReset {
            commit: commit.to_string(),
        };
        let question = working_tree_preview(inside, &action);
        assert!(
            question
                .as_ref()
                .map_or(true, |shown| shown.refusal.is_some()),
            "the question: {question:?}"
        );
        let said = hard_reset(inside, commit).expect_err("refused").to_string();
        assert!(said.contains("its .git is gone"), "{said}");
        assert_eq!(state(above), before);
    });
}

/// The other actions that write, one by one: none reaches the repository above.
#[test]
fn repo_gone__no_action_reaches_the_repository_above() {
    each_action(|above, inside, commit| {
        let before = state(above);
        let paths = vec!["a.txt".to_string()];
        let refused = |what: &str, result: ctrlgit_core::AppResult<()>| {
            let said = result.expect_err(what).to_string();
            assert!(said.contains("its .git is gone"), "{what}: {said}");
            assert_eq!(state(above), before, "{what}: {said}");
        };
        refused("Discard all", ops::discard_all(inside).map(drop));
        refused("discard", ops::discard_files(inside, &paths));
        refused(
            "discard unstaged",
            ops::discard_unstaged_files(inside, &paths).map(drop),
        );
        refused("stage", ops::stage_files(inside, &paths));
        refused("stage all", ops::stage_all(inside));
        refused(
            "unstage",
            ops::unstage_files(inside, &["staged.txt".to_string()]),
        );
        refused("unstage all", ops::unstage_all(inside));
        refused(
            "commit",
            ops::commit_changes_ext(inside, "message", false, false, None).map(drop),
        );
        refused(
            "amend",
            ops::commit_changes_ext(inside, "message", true, false, None).map(drop),
        );
        refused(
            "stash",
            ops::stash_push_with_options(inside, None, true, false, Some("mine")).map(drop),
        );
        refused("checkout", ops::checkout(inside, "side").map(drop));
        refused("soft reset", ops::reset(inside, commit, "soft"));
        refused("merge", ops::merge(inside, "side"));
        refused("cherry-pick", ops::cherry_pick(inside, commit));
        refused("undo", ops::undo(inside).map(drop));
        // `git config` says it in its own words, and writes nothing there.
        assert!(
            ctrlgit_core::git::exec::git_exec(inside, &["config", "user.name", "Other"]).is_err()
        );
        assert_eq!(state(above), before, "a setting");
    });
}

/// The refresh of the tab says it, and never shows the repository above; back once `.git` is.
#[test]
fn repo_refresh__a_repository_without_its_git_folder_is_said_not_the_one_above() {
    let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let area = Area::new();
    let (_, inside) = above_and_inside(&area, "above");
    repository(&inside);
    let config = ctrlgit_core::config::CtrlGitConfig::default();
    let refresh = |cursor: Option<&ctrlgit_core::repo::RefreshCursor>| {
        ctrlgit_core::repo::refresh_repo_state(
            inside.to_str().unwrap(),
            50,
            None,
            None,
            &config,
            cursor,
        )
    };
    let (_, cursor) = refresh(None).expect("the repository itself");
    let aside = inside.join("git-aside");
    fs::rename(inside.join(".git"), &aside).unwrap();
    for cursor in [None, Some(&cursor)] {
        let said = refresh(cursor).expect_err("no repository").to_string();
        assert!(said.contains("its .git is gone"), "{said}");
    }
    fs::rename(&aside, inside.join(".git")).unwrap();
    refresh(Some(&cursor)).expect("back with its .git");
}

/// A submodule deinitialized in a terminal: its folder stays, empty, in the repository above.
#[test]
fn reset_hard__in_a_submodule_deinitialized_meanwhile_is_refused() {
    let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let area = Area::new();
    let source = area.0.join("source");
    repository(&source);
    let above = area.0.join("above");
    repository(&above);
    git(
        &above,
        &["submodule", "add", "-q", source.to_str().unwrap(), "lib"],
    );
    git(&above, &["commit", "-qm", "lib"]);
    fs::write(above.join("a.txt"), "work of the one above\n").unwrap();
    let lib = above.join("lib");
    let root = lib.to_str().unwrap();
    // With its `.git`, a file, the submodule is reset as any repository.
    fs::write(lib.join("a.txt"), "work inside\n").unwrap();
    let commit = git(&lib, &["rev-parse", "HEAD"]).trim().to_string();
    hard_reset(root, &commit).expect("a submodule is a repository");
    assert_eq!(fs::read_to_string(lib.join("a.txt")).unwrap(), "one\n");

    git(&above, &["submodule", "deinit", "-f", "lib"]);
    let commit = git(&above, &["rev-parse", "HEAD"]).trim().to_string();
    let said = hard_reset(root, &commit).expect_err("refused").to_string();
    assert!(said.contains("its .git is gone"), "{said}");
    assert_eq!(
        fs::read_to_string(above.join("a.txt")).unwrap(),
        "work of the one above\n"
    );
}

/// *Check Out Pull Request* and the list of them run the service's CLI, whose git goes up from a
/// folder with no `.git`, and from one with a `.git` git skips.
#[test]
fn pr_checkout__a_repository_without_its_git_folder_never_reaches_the_one_above() {
    use ctrlgit_core::forge::{ForgeProvider, checkout_pull_request, list_pull_requests};
    let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let area = Area::new();
    let (above, inside) = above_and_inside(&area, "above");
    let before = state(&above);
    for empty in [false, true] {
        if empty {
            fs::create_dir(inside.join(".git")).unwrap();
        }
        let root = inside.to_str().unwrap();
        for done in [
            checkout_pull_request(root, ForgeProvider::GitHub, 1, None, None),
            list_pull_requests(root, ForgeProvider::GitHub, "open").map(|_| String::new()),
        ] {
            let said = done.expect_err("refused");
            assert!(
                said.contains("its .git is gone") || said.contains("empty or damaged"),
                "{said}"
            );
        }
        assert_eq!(state(&above), before);
    }
}
