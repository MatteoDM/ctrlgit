//! git's own autostash, and the user's stash of the whole working tree, through the working
//! tree's guard (phase 4 of
//! `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`): `git pull --autostash` and `git rebase
//! --autostash` save the changes of the tracked files with `git stash create` and run `git reset
//! --hard`, which deletes what stands where the last commit has a file, unsaved. The question
//! names it ([`git_autostash_preview`]); *Stash Anyway* reads again and puts it in the bin first
//! ([`git_autostash_asked`]); a repository there is refused. `git stash push` (with and without
//! `--include-untracked`) resets the same way and also writes over the changes of a file marked
//! *Assume Unchanged* ([`stash_preview`], [`stash_asked`]). Each case checked against Git 2.56
//! by hand first. Tests never reach the system's bin: a folder of their own
//! ([`ctrlgit_core::trash::stand_in_folder`]).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::interactive_rebase::{PlanStep, RebaseAction, RebaseTarget};
use ctrlgit_core::ops::{
    AutostashSetting, PullMode, PullOptions, WorkingTreePreview, git_autostash_asked,
    git_autostash_preview, merge_autostash_on, merge_autostash_said, merge_autostashes, pull,
    pull_autostashes, setting_autostashes, stash_asked, stash_preview, stash_push_with_options,
};
use ctrlgit_core::{AppError, clear_git_command_log, get_git_command_log};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin's switch, its stand-in folder and the command log are one for the process: the tests
/// take turns.
static BIN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

const NOTHING: &str = "Nothing was pulled";

/// A repository `up` with `a.txt`, `x` (a file), `d/f.txt` and a `.gitignore` of `*.log`, and
/// its clone `down`, one commit behind (`up` changed `a.txt` again), with a change to
/// `notes.txt` (a tracked change: git's autostash runs). The bin as the test asks, empty.
struct Pair {
    dir: PathBuf,
    down: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Pair {
    fn new(bin: bool) -> Self {
        let turn = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        isolate_the_git_configuration();
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_git_autostash_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the folder");
        let dir = ctrlgit_core::git::discover::canonical_path(&dir).expect("canonical");
        let up = dir.join("up");
        fs::create_dir_all(&up).expect("up");
        git(&up, &["init", "-q", "-b", "main"]);
        configure(&up);
        write(&up, "a.txt", "a\n");
        write(&up, "notes.txt", "notes\n");
        write(&up, "x", "x\n");
        write(&up, "d/f.txt", "f\n");
        write(&up, ".gitignore", "*.log\n");
        git(&up, &["add", "-A"]);
        git(&up, &["commit", "-q", "-m", "one"]);
        git(&dir, &["clone", "-q", "up", "down"]);
        let down = dir.join("down");
        configure(&down);
        write(&up, "a.txt", "a\nb\n");
        git(&up, &["commit", "-q", "-am", "two"]);
        write(&down, "notes.txt", "notes\nmine\n");
        Self {
            dir,
            down,
            _turn: turn,
        }
    }

    fn root(&self) -> &str {
        self.down.to_str().expect("UTF-8")
    }

    fn write(&self, path: &str, content: &str) {
        write(&self.down, path, content);
    }

    fn exists(&self, path: &str) -> bool {
        fs::symlink_metadata(self.down.join(path)).is_ok()
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.down, args)
    }

    /// `git pull --no-rebase --autostash`, as CtrlGit runs it.
    fn pull(&self) -> ctrlgit_core::AppResult<()> {
        pull(
            self.root(),
            PullMode::Merge,
            PullOptions {
                autostash: true,
                prune: false,
            },
        )
        .map(drop)
    }

    fn pulled(&self) -> bool {
        fs::read_to_string(self.down.join("a.txt")).is_ok_and(|text| text == "a\nb\n")
    }
}

/// CtrlGit's own git and its in-process reads take neither the machine's system nor its global
/// configuration, as the tests' `git` does ([`common::isolated`]): a `pull.autoStash` or
/// `merge.autoStash` of the user's would change what these tests expect (the counter-review of
/// the release review of 0.30.1's fixes). Set once, by the first test to take its turn.
fn isolate_the_git_configuration() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let probe = common::git();
        let empty = probe
            .get_envs()
            .find(|(key, _)| *key == "GIT_CONFIG_GLOBAL")
            .and_then(|(_, value)| value.map(PathBuf::from))
            .expect("the tests' empty global configuration");
        // SAFETY: called with the turn taken (`BIN`), before this test starts any git or
        // thread; every other test of this binary waits for the turn, and none reads the
        // environment before it.
        unsafe {
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
            std::env::set_var("GIT_CONFIG_GLOBAL", empty);
        }
    });
}

impl Drop for Pair {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        ctrlgit_core::trash::set_discard_to_trash(false);
    }
}

fn configure(root: &Path) {
    for (key, value) in [
        ("user.name", "CtrlGit Tests"),
        ("user.email", "tests@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
        ("maintenance.auto", "false"),
        ("gc.auto", "0"),
    ] {
        git(root, &["config", key, value]);
    }
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("a parent")).expect("create folders");
    fs::write(file, content).expect("write a file");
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
fn bin() -> BTreeMap<String, String> {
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
                if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir()) {
                    for inner in fs::read_dir(&path).into_iter().flatten().flatten() {
                        pending.push((
                            inner.path(),
                            format!("{name}/{}", inner.file_name().to_string_lossy()),
                        ));
                    }
                } else {
                    found.insert(name, fs::read_to_string(&path).unwrap_or_default());
                }
            }
        }
    }
    found
}

/// The preview from what the list of changes shows (`git status`): the deleted paths, and those
/// of another type, as the window passes them.
fn preview_from_the_list(pair: &Pair) -> WorkingTreePreview {
    let status = pair.git(&["status", "--porcelain=v1", "-z"]);
    let mut written = Vec::new();
    for entry in status.split('\0') {
        let bytes = entry.as_bytes();
        if bytes.len() > 3 && (bytes[..2].contains(&b'D') || bytes[..2].contains(&b'T')) {
            written.push((entry[3..].to_string(), false));
        }
    }
    clear_git_command_log();
    let preview = git_autostash_preview(pair.root(), Some(&written), NOTHING).expect("preview");
    assert!(
        get_git_command_log().is_empty(),
        "the preview from the list runs no git: {:?}",
        get_git_command_log()
    );
    // The same as the preview that reads with git, in one `git diff`.
    clear_git_command_log();
    let read = git_autostash_preview(pair.root(), None, NOTHING).expect("preview read");
    assert_eq!(get_git_command_log().len(), 1, "one git diff");
    assert_eq!(read, preview, "read with git or from the list: the same");
    preview
}

/// An ignored file in a folder where the last commit has a file: git's reset deletes the folder
/// with it (Git 2.56: "LOST"). Named; *Stash Anyway* puts the folder in the bin, and the pull
/// goes on.
#[test]
fn an_ignored_file_where_the_commit_has_a_file_goes_to_the_bin_first() {
    let pair = Pair::new(true);
    fs::remove_file(pair.down.join("x")).expect("rm x");
    pair.write("x/keep.log", "secret\n");
    let preview = preview_from_the_list(&pair);
    assert_eq!(preview.refusal, None);
    assert_eq!(preview.lost, vec!["x/keep.log".to_string()]);
    assert_eq!(preview.aside, vec!["x/".to_string()]);
    assert_eq!(preview.to_trash, vec!["x".to_string()]);

    let binned = git_autostash_asked(pair.root(), &preview, NOTHING).expect("stash anyway");
    assert_eq!(binned, vec!["x/".to_string()]);
    assert_eq!(
        bin().get("x/keep.log").map(String::as_str),
        Some("secret\n")
    );
    assert!(!pair.exists("x/keep.log"));
    pair.pull().expect("the pull goes on");
    assert!(pair.pulled());
    assert_eq!(
        fs::read_to_string(pair.down.join("notes.txt")).expect("notes"),
        "notes\nmine\n",
        "the autostash put the changes back"
    );
}

/// With the bin off the question says it is lost, *Stash Anyway* takes nothing and git deletes
/// it, as the question said.
#[test]
fn with_the_bin_off_stash_anyway_loses_what_the_question_named() {
    let pair = Pair::new(false);
    fs::remove_file(pair.down.join("x")).expect("rm x");
    pair.write("x/keep.log", "secret\n");
    let preview = preview_from_the_list(&pair);
    assert_eq!(preview.lost, vec!["x/keep.log".to_string()]);
    assert!(preview.to_trash.is_empty() && preview.aside.is_empty());

    let binned = git_autostash_asked(pair.root(), &preview, NOTHING).expect("stash anyway");
    assert!(binned.is_empty());
    assert!(bin().is_empty());
    pair.pull().expect("the pull");
    assert!(pair.pulled());
    assert!(!pair.exists("x/keep.log"), "git deleted it, as named");
}

/// A repository in a folder where the last commit has a file: git deletes it with its history.
/// Refused, bin or not: the bin does not take repositories.
#[test]
fn a_nested_repository_where_the_commit_has_a_file_is_refused() {
    for bin_on in [true, false] {
        let pair = Pair::new(bin_on);
        fs::remove_file(pair.down.join("x")).expect("rm x");
        pair.write("x/n.txt", "n\n");
        git(&pair.down.join("x"), &["init", "-q"]);
        let preview = preview_from_the_list(&pair);
        let refusal = preview.refusal.clone().expect("refused");
        assert!(
            refusal.starts_with("Nothing was pulled: 'x/' holds a Git repository"),
            "{refusal}"
        );
        assert!(preview.lost.is_empty() && preview.to_trash.is_empty());
        match git_autostash_asked(pair.root(), &preview, NOTHING) {
            Err(AppError::Refused(why)) => assert_eq!(why, refusal),
            other => panic!("refused expected, got {other:?}"),
        }
        assert!(pair.exists("x/.git") && pair.exists("x/n.txt"));
        assert!(bin().is_empty());
    }
}

/// An untracked file in such a folder, and an untracked file where the last commit has a
/// folder: `git stash create` saves neither, the reset deletes both (Git 2.56). A folder of
/// empty folders loses nothing.
#[test]
fn untracked_files_in_the_way_go_to_the_bin_and_empty_folders_are_nothing() {
    let pair = Pair::new(true);
    fs::remove_file(pair.down.join("x")).expect("rm x");
    pair.write("x/u.txt", "untracked\n");
    fs::remove_dir_all(pair.down.join("d")).expect("rm d");
    pair.write("d", "a file where a folder goes\n");
    let preview = preview_from_the_list(&pair);
    assert_eq!(preview.aside, vec!["d".to_string(), "x/".to_string()]);
    assert_eq!(preview.lost, vec!["d".to_string(), "x/u.txt".to_string()]);
    let binned = git_autostash_asked(pair.root(), &preview, NOTHING).expect("stash anyway");
    assert_eq!(binned, vec!["d".to_string(), "x/".to_string()]);
    assert_eq!(
        bin().get("d").map(String::as_str),
        Some("a file where a folder goes\n")
    );
    assert_eq!(
        bin().get("x/u.txt").map(String::as_str),
        Some("untracked\n")
    );
    pair.pull().expect("the pull");
    assert!(pair.pulled());
    drop(pair);

    let pair = Pair::new(true);
    fs::remove_file(pair.down.join("x")).expect("rm x");
    fs::create_dir_all(pair.down.join("x/a/b")).expect("folders");
    let preview = preview_from_the_list(&pair);
    assert_eq!(preview, WorkingTreePreview::default(), "nothing to ask");
}

/// A change to a file marked *Assume Unchanged*: git's autostash keeps it (unlike the checkout's
/// `stash push -u`), so nothing is asked, and it is there after the pull.
#[test]
fn an_assume_unchanged_change_is_kept_and_nothing_is_asked() {
    let pair = Pair::new(true);
    pair.git(&["update-index", "--assume-unchanged", "x"]);
    pair.write("x", "my local x\n");
    let preview = preview_from_the_list(&pair);
    assert_eq!(preview, WorkingTreePreview::default());
    pair.pull().expect("the pull");
    assert!(pair.pulled());
    assert_eq!(
        fs::read_to_string(pair.down.join("x")).expect("x"),
        "my local x\n"
    );
}

/// Untracked and ignored files out of the way, a broken repository in an untracked folder, a
/// file deleted with nothing in its place: git's autostash touches none of them. No question.
#[test]
fn nothing_lost_means_no_question() {
    let pair = Pair::new(true);
    pair.write("new.txt", "untracked\n");
    pair.write("build.log", "ignored\n");
    pair.write("junk/r/.git", "gitdir: nowhere\n");
    pair.write("junk/r/f", "j\n");
    fs::remove_file(pair.down.join("x")).expect("rm x");
    let preview = preview_from_the_list(&pair);
    assert_eq!(preview, WorkingTreePreview::default());
    pair.pull().expect("the pull");
    assert!(pair.pulled());
    for path in ["new.txt", "build.log", "junk/r/.git", "junk/r/f"] {
        assert!(pair.exists(path), "{path} stays");
    }
}

/// What came after the question and would go too refuses *Stash Anyway*, before the bin.
#[test]
fn what_changed_since_the_question_refuses_stash_anyway() {
    let pair = Pair::new(true);
    fs::remove_file(pair.down.join("x")).expect("rm x");
    pair.write("x/keep.log", "secret\n");
    let preview = preview_from_the_list(&pair);
    fs::remove_dir_all(pair.down.join("d")).expect("rm d");
    pair.write("d", "new since\n");
    match git_autostash_asked(pair.root(), &preview, NOTHING) {
        Err(AppError::Refused(why)) => assert!(
            why.starts_with("Nothing was pulled: the working tree changed since the question")
                && why.contains("'d'"),
            "{why}"
        ),
        other => panic!("refused expected, got {other:?}"),
    }
    assert!(bin().is_empty());
    assert!(pair.exists("x/keep.log") && pair.exists("d"));
}

/// The interactive rebase (`git rebase -i --autostash`) deletes the same; after *Stash Anyway*
/// the folder is in the bin and the rebase runs.
#[test]
fn a_rebase_with_autostash_after_stash_anyway() {
    let pair = Pair::new(true);
    pair.git(&["commit", "-q", "--allow-empty", "-m", "e1"]);
    pair.git(&["commit", "-q", "--allow-empty", "-m", "e2"]);
    fs::remove_file(pair.down.join("x")).expect("rm x");
    pair.write("x/keep.log", "secret\n");
    let preview = preview_from_the_list(&pair);
    assert_eq!(preview.aside, vec!["x/".to_string()]);
    git_autostash_asked(pair.root(), &preview, "Nothing was rebased").expect("stash anyway");
    let hashes: Vec<String> = pair
        .git(&["rev-list", "--reverse", "HEAD~2..HEAD"])
        .lines()
        .map(str::to_string)
        .collect();
    let steps: Vec<PlanStep> = hashes
        .iter()
        .map(|hash| PlanStep {
            hash: hash.clone(),
            action: RebaseAction::Pick,
            message: None,
            exec: None,
        })
        .collect();
    let base = pair.git(&["rev-parse", "HEAD~2"]).trim().to_string();
    ctrlgit_core::interactive_rebase::run_interactive_rebase(
        pair.root(),
        &RebaseTarget::Branch { base: Some(base) },
        &steps,
    )
    .expect("the rebase");
    assert_eq!(
        bin().get("x/keep.log").map(String::as_str),
        Some("secret\n")
    );
    assert_eq!(
        fs::read_to_string(pair.down.join("notes.txt")).expect("notes"),
        "notes\nmine\n"
    );
}

const NOT_STASHED: &str = "Nothing was stashed";

/// `git stash push [--include-untracked]` of everything, as the quick stashes run it.
fn stash(pair: &Pair, untracked: bool) -> ctrlgit_core::AppResult<()> {
    stash_push_with_options(pair.root(), None, false, untracked, Some("test"))
}

/// A stash with the untracked files: an ignored file in a folder where the last commit has a
/// file and a change to a file marked *Assume Unchanged* are lost (Git 2.56); *Stash Anyway*
/// puts both in the bin first (the folder's ignored file alone), and the stash keeps the rest. The marked file is back as the
/// index has it, still marked.
#[test]
fn a_stash_with_the_untracked_files_bins_what_it_would_delete() {
    let pair = Pair::new(true);
    fs::remove_file(pair.down.join("x")).expect("rm x");
    pair.write("x/keep.log", "secret\n");
    pair.git(&["update-index", "--assume-unchanged", "a.txt"]);
    pair.write("a.txt", "my local a\n");
    pair.write("free.txt", "untracked, saved by the stash\n");
    let preview = stash_preview(pair.root(), true, NOT_STASHED).expect("preview");
    assert_eq!(preview.refusal, None);
    assert_eq!(
        preview.lost,
        vec!["a.txt".to_string(), "x/keep.log".to_string()]
    );
    assert_eq!(
        preview.to_trash,
        vec!["a.txt".to_string(), "x/keep.log".to_string()]
    );
    let binned = stash_asked(pair.root(), true, &preview, NOT_STASHED).expect("stash anyway");
    assert_eq!(binned, vec!["a.txt".to_string(), "x/keep.log".to_string()]);
    stash(&pair, true).expect("the stash");
    assert_eq!(bin().get("keep.log").map(String::as_str), Some("secret\n"));
    assert_eq!(bin().get("a.txt").map(String::as_str), Some("my local a\n"));
    assert_eq!(
        fs::read_to_string(pair.down.join("a.txt")).expect("a"),
        "a\n",
        "the index's version, written back by the stash's reset"
    );
    assert!(pair.git(&["ls-files", "-v", "a.txt"]).starts_with("h "));
    assert!(!pair.exists("free.txt"), "stashed");
    pair.git(&["stash", "pop", "-q"]);
    assert!(pair.exists("free.txt"));
}

/// The same folder where its `.gitignore` names the folder itself (`x/`, as `build/` or
/// `node_modules/`, or `x`): git lists no `x/` whose name the index has, and the stash with the
/// untracked files deleted the folder's files unasked (Windows verification of the 0.33 plan,
/// phase 8; Git 2.56: "LOST" with either pattern). Named, and binned by *Stash Anyway* file by
/// file, as with `*.log`.
#[test]
fn stash_save__an_ignored_folder_its_gitignore_names_where_the_commit_has_a_file_is_asked_about() {
    for pattern in ["x/", "x"] {
        let pair = Pair::new(true);
        pair.write(".gitignore", &format!("{pattern}\n"));
        pair.git(&["commit", "-q", "-am", "ignore the folder x"]);
        fs::remove_file(pair.down.join("x")).expect("rm x");
        pair.write("x/out.bin", "built\n");
        pair.write("free.txt", "untracked, saved by the stash\n");
        let preview = stash_preview(pair.root(), true, NOT_STASHED).expect("preview");
        assert_eq!(preview.refusal, None, "{pattern}");
        assert_eq!(preview.lost, vec!["x/out.bin".to_string()], "{pattern}");
        assert_eq!(preview.to_trash, vec!["x/out.bin".to_string()], "{pattern}");
        let binned = stash_asked(pair.root(), true, &preview, NOT_STASHED).expect("stash anyway");
        assert_eq!(binned, vec!["x/out.bin".to_string()], "{pattern}");
        stash(&pair, true).expect("the stash");
        assert_eq!(
            bin().get("out.bin").map(String::as_str),
            Some("built\n"),
            "{pattern}"
        );
        assert_eq!(fs::read_to_string(pair.down.join("x")).expect("x"), "x\n");
        assert!(!pair.exists("free.txt"), "stashed");
    }
}

/// A folder where the last commit has a file holds untracked files and ignored ones: `git stash
/// push --include-untracked` saves the untracked ones and its reset deletes only the ignored ones
/// (Git 2.56: `x/mine.c` and `x/sub/n.c` in the stash's third parent, `x/keep.log` and
/// `x/sub/q.log` gone). *Stash Anyway* puts only the ignored ones in the bin, a folder all
/// ignored as one (`x/logs/`, as git lists it), and the stash keeps the rest: binned whole, the
/// folder took the untracked files with it and the stash never had them (review of the 0.33,
/// minor 18).
#[test]
fn stash_save__stash_anyway_bins_only_the_ignored_files_of_a_folder_where_the_commit_has_a_file() {
    let pair = Pair::new(true);
    fs::remove_file(pair.down.join("x")).expect("rm x");
    pair.write("x/keep.log", "ignored\n");
    pair.write("x/mine.c", "untracked\n");
    pair.write("x/sub/n.c", "untracked too\n");
    pair.write("x/sub/q.log", "ignored too\n");
    pair.write("x/logs/1.log", "one\n");
    pair.write("x/logs/2.log", "two\n");
    let preview = stash_preview(pair.root(), true, NOT_STASHED).expect("preview");
    assert_eq!(preview.refusal, None);
    assert_eq!(
        preview.lost,
        vec![
            "x/keep.log".to_string(),
            "x/logs/1.log".to_string(),
            "x/logs/2.log".to_string(),
            "x/sub/q.log".to_string()
        ],
        "the question names only what the stash does not save"
    );
    assert_eq!(
        preview.to_trash,
        vec![
            "x/keep.log".to_string(),
            "x/logs".to_string(),
            "x/sub/q.log".to_string()
        ]
    );
    let binned = stash_asked(pair.root(), true, &preview, NOT_STASHED).expect("stash anyway");
    assert_eq!(
        binned,
        vec![
            "x/keep.log".to_string(),
            "x/logs/".to_string(),
            "x/sub/q.log".to_string()
        ]
    );
    assert!(pair.exists("x/mine.c") && pair.exists("x/sub/n.c"));
    stash(&pair, true).expect("the stash");
    assert_eq!(
        bin().into_iter().collect::<Vec<_>>(),
        vec![
            ("keep.log".to_string(), "ignored\n".to_string()),
            ("logs/1.log".to_string(), "one\n".to_string()),
            ("logs/2.log".to_string(), "two\n".to_string()),
            ("q.log".to_string(), "ignored too\n".to_string()),
        ],
        "the bin has the ignored files only"
    );
    let saved = pair.git(&["show", "--name-only", "--format=", "stash@{0}^3"]);
    assert_eq!(
        saved.lines().collect::<Vec<_>>(),
        vec!["x/mine.c", "x/sub/n.c"],
        "the stash saved the untracked files, as `git stash -u` does"
    );
    assert_eq!(fs::read_to_string(pair.down.join("x")).expect("x"), "x\n");
}

/// Without the untracked files, the stash's reset also deletes an untracked file in such a
/// folder: named and binned. With the bin off, named as lost and gone after the stash.
#[test]
fn a_stash_without_the_untracked_files_names_them_too() {
    for bin_on in [true, false] {
        let pair = Pair::new(bin_on);
        fs::remove_file(pair.down.join("x")).expect("rm x");
        pair.write("x/u.txt", "untracked\n");
        let preview = stash_preview(pair.root(), false, NOT_STASHED).expect("preview");
        assert_eq!(preview.lost, vec!["x/u.txt".to_string()]);
        // With the untracked files the stash saves it: nothing to ask.
        let with_untracked = stash_preview(pair.root(), true, NOT_STASHED).expect("preview");
        assert_eq!(with_untracked, WorkingTreePreview::default());
        let binned = stash_asked(pair.root(), false, &preview, NOT_STASHED).expect("anyway");
        stash(&pair, false).expect("the stash");
        if bin_on {
            assert_eq!(binned, vec!["x/".to_string()]);
            assert_eq!(
                bin().get("x/u.txt").map(String::as_str),
                Some("untracked\n")
            );
        } else {
            assert!(binned.is_empty() && bin().is_empty());
        }
        assert!(!pair.exists("x/u.txt"));
    }
}

/// A repository the stash would delete: in a folder where the last commit has a file, or broken
/// in an untracked folder the stash with the untracked files cleans. Refused, bin or not.
#[test]
fn a_stash_that_would_delete_a_repository_is_refused() {
    for bin_on in [true, false] {
        let pair = Pair::new(bin_on);
        fs::remove_file(pair.down.join("x")).expect("rm x");
        pair.write("x/n.txt", "n\n");
        git(&pair.down.join("x"), &["init", "-q"]);
        for untracked in [true, false] {
            let preview = stash_preview(pair.root(), untracked, NOT_STASHED).expect("preview");
            let refusal = preview.refusal.clone().expect("refused");
            assert!(
                refusal.starts_with("Nothing was stashed: 'x/' holds a Git repository"),
                "{refusal}"
            );
            assert!(matches!(
                stash_asked(pair.root(), untracked, &preview, NOT_STASHED),
                Err(AppError::Refused(_))
            ));
        }
        assert!(pair.exists("x/.git"));
        drop(pair);

        let pair = Pair::new(bin_on);
        pair.write("junk/r/.git", "gitdir: nowhere\n");
        pair.write("junk/r/f", "j\n");
        let preview = stash_preview(pair.root(), true, NOT_STASHED).expect("preview");
        assert!(
            preview
                .refusal
                .as_deref()
                .is_some_and(|why| why.contains("'junk/r/'")),
            "{preview:?}"
        );
        // Without the untracked files nothing is cleaned: it stays, nothing to ask.
        let preview = stash_preview(pair.root(), false, NOT_STASHED).expect("preview");
        assert_eq!(preview, WorkingTreePreview::default());
    }
}

/// A committed file replaced by a repository with a commit at its very path (` T x`, `git
/// diff` `:100644 160000`): the reset of git's autostash and of a stash deletes it with its
/// history (Git 2.56). The pull and the stash, with the untracked files or without, are refused,
/// read from the list or with git (found by phase 5 of the restructuring's leftovers: read with
/// git, the stash and the pull went on).
#[test]
fn a_repository_at_the_path_of_a_committed_file_is_refused() {
    for bin_on in [true, false] {
        let pair = Pair::new(bin_on);
        fs::remove_file(pair.down.join("x")).expect("rm x");
        let x = pair.down.join("x");
        fs::create_dir_all(&x).expect("x/");
        git(&x, &["init", "-q", "-b", "main"]);
        configure(&x);
        write(&x, "n.txt", "n\n");
        git(&x, &["add", "n.txt"]);
        git(&x, &["commit", "-q", "-m", "its history"]);
        assert!(pair.git(&["status", "--porcelain=v1"]).contains(" T x"));

        let preview = preview_from_the_list(&pair);
        let refusal = preview.refusal.clone().expect("refused");
        assert!(
            refusal.starts_with("Nothing was pulled: 'x/' holds a Git repository"),
            "bin {bin_on}: {refusal}"
        );
        assert!(matches!(
            git_autostash_asked(pair.root(), &preview, NOTHING),
            Err(AppError::Refused(_))
        ));
        for untracked in [true, false] {
            let preview = stash_preview(pair.root(), untracked, NOT_STASHED).expect("preview");
            let refusal = preview.refusal.clone().expect("refused");
            assert!(
                refusal.starts_with("Nothing was stashed: 'x/' holds a Git repository"),
                "bin {bin_on}, untracked {untracked}: {refusal}"
            );
            assert!(matches!(
                stash_asked(pair.root(), untracked, &preview, NOT_STASHED),
                Err(AppError::Refused(_))
            ));
        }
        assert!(pair.exists("x/.git") && pair.exists("x/n.txt"));
        assert_eq!(git(&x, &["log", "--format=%s"]), "its history\n");
        assert!(bin().is_empty());
    }
}

/// Untracked and ignored files out of the way, a file deleted with nothing in its place:
/// nothing is lost, nothing is asked.
#[test]
fn a_stash_that_loses_nothing_asks_nothing() {
    let pair = Pair::new(true);
    pair.write("new.txt", "untracked\n");
    pair.write("build.log", "ignored\n");
    fs::remove_file(pair.down.join("x")).expect("rm x");
    for untracked in [true, false] {
        clear_git_command_log();
        let preview = stash_preview(pair.root(), untracked, NOT_STASHED).expect("preview");
        assert_eq!(
            preview,
            WorkingTreePreview::default(),
            "untracked: {untracked}"
        );
        // What the look costs before every stash of the whole tree (measured on Windows: the
        // restructuring's residues, phase 4): with the untracked files, what `git clean` would
        // take and the repositories among them; without, one `git diff`. The index is read
        // in-process for files marked Assume Unchanged (one more process only with some).
        let log = get_git_command_log();
        assert_eq!(
            log.len(),
            if untracked { 2 } else { 1 },
            "untracked: {untracked}: {log:?}"
        );
    }
    stash(&pair, true).expect("the stash");
    assert!(pair.exists("build.log"));
}

/// With *Pull with autostash* off, git autostashes all the same when its configuration says so
/// (the counter-review of phase 4; each row proved with Git 2.56, in a configuration of its own,
/// by an ignored file deleted or kept): a pull that rebases follows `rebase.autoStash`, one that
/// merges `merge.autoStash`; a fast-forward only pull and one in git's own mode rebase when
/// `branch.<name>.rebase`, else `pull.rebase`, says so, and merge otherwise (`pull.ff = only`
/// too). Read without a git process. `pull.rebase` is always set here: the machine's own git
/// configuration may set it.
#[test]
fn a_pull_without_the_setting_autostashes_as_the_git_configuration_says() {
    let pair = Pair::new(true);
    let off = PullOptions::default();
    let on = PullOptions {
        autostash: true,
        ..off
    };
    let set = |pairs: &[(&str, &str)]| {
        for key in ["pull.ff", "branch.main.rebase"] {
            let _ = std::process::Command::new("git")
                .args(["config", "--unset-all", key])
                .current_dir(&pair.down)
                .output();
        }
        pair.git(&["config", "rebase.autoStash", "false"]);
        pair.git(&["config", "merge.autoStash", "false"]);
        pair.git(&["config", "pull.rebase", "false"]);
        for (key, value) in pairs {
            pair.git(&["config", key, value]);
        }
    };
    let root = pair.root();
    set(&[]);
    for mode in [
        PullMode::GitConfig,
        PullMode::Merge,
        PullMode::Rebase,
        PullMode::FastForwardOnly,
    ] {
        assert!(pull_autostashes(root, mode, on), "{mode:?}");
        assert!(!pull_autostashes(root, mode, off), "{mode:?}");
    }
    set(&[("rebase.autoStash", "true")]);
    assert!(pull_autostashes(root, PullMode::Rebase, off));
    assert!(!pull_autostashes(root, PullMode::FastForwardOnly, off));
    assert!(!pull_autostashes(root, PullMode::Merge, off));
    assert!(
        !pull_autostashes(root, PullMode::GitConfig, off),
        "git merges"
    );
    set(&[("merge.autoStash", "true")]);
    assert!(pull_autostashes(root, PullMode::Merge, off));
    assert!(pull_autostashes(root, PullMode::FastForwardOnly, off));
    assert!(pull_autostashes(root, PullMode::GitConfig, off));
    assert!(!pull_autostashes(root, PullMode::Rebase, off));

    // The rebase setting that applies.
    set(&[("rebase.autoStash", "true"), ("pull.rebase", "true")]);
    assert!(pull_autostashes(root, PullMode::GitConfig, off));
    assert!(pull_autostashes(root, PullMode::FastForwardOnly, off));
    assert!(!pull_autostashes(root, PullMode::Merge, off));
    set(&[("merge.autoStash", "true"), ("pull.rebase", "true")]);
    assert!(!pull_autostashes(root, PullMode::GitConfig, off));
    assert!(!pull_autostashes(root, PullMode::FastForwardOnly, off));
    set(&[("merge.autoStash", "true"), ("pull.ff", "only")]);
    assert!(pull_autostashes(root, PullMode::GitConfig, off));
    set(&[("rebase.autoStash", "true"), ("pull.ff", "only")]);
    assert!(!pull_autostashes(root, PullMode::GitConfig, off));
    set(&[
        ("rebase.autoStash", "true"),
        ("pull.rebase", "true"),
        ("branch.main.rebase", "false"),
    ]);
    assert!(
        !pull_autostashes(root, PullMode::GitConfig, off),
        "the branch's own wins"
    );
    set(&[("rebase.autoStash", "true"), ("branch.main.rebase", "true")]);
    assert!(pull_autostashes(root, PullMode::GitConfig, off));

    clear_git_command_log();
    pull_autostashes(root, PullMode::GitConfig, off);
    assert!(
        get_git_command_log().is_empty(),
        "read in process: {:?}",
        get_git_command_log()
    );
}

/// `x` made a folder holding the ignored `x/build.log`: what git's autostash deletes.
fn x_made_a_folder(pair: &Pair) {
    // Deleted already when git's autostash put the deletion back.
    let _ = fs::remove_file(pair.down.join("x"));
    pair.write("x/build.log", "ignored\n");
}

/// The release review of 2026-12-07, I2: a merge, a fast-forward or a rebase run without
/// `--autostash` autostashes when the git configuration says so, and only then. `git merge`
/// (`--ff-only` too) reads `merge.autoStash` alone and stashes only when it moves the branch;
/// `git rebase` reads `rebase.autoStash` alone and stashes even when the branch is up to date.
/// Each row proved with Git 2.56 by hand, and the merge's here by what it deletes. The settings
/// are read in process; the history only with `merge.autoStash` on.
#[test]
fn a_merge_or_a_rebase_autostashes_as_the_git_configuration_says() {
    let pair = Pair::new(true);
    let root = pair.root();
    pair.git(&["fetch", "-q"]);
    // `side`: a commit `origin/main` does not have, diverged from it.
    pair.git(&["branch", "side"]);
    pair.git(&["checkout", "-q", "side"]);
    pair.write("side.txt", "side\n");
    pair.git(&["add", "side.txt"]);
    pair.git(&["commit", "-q", "-m", "side"]);
    pair.git(&["checkout", "-q", "main"]);
    let set = |merge: &str, rebase: &str| {
        pair.git(&["config", "merge.autoStash", merge]);
        pair.git(&["config", "rebase.autoStash", rebase]);
    };

    set("false", "false");
    clear_git_command_log();
    assert!(!setting_autostashes(root, AutostashSetting::Merge));
    assert!(!setting_autostashes(root, AutostashSetting::Rebase));
    assert!(!merge_autostashes(root, "origin/main", None, false));
    assert!(!merge_autostashes(root, "origin/main", None, true));
    assert!(
        get_git_command_log().is_empty(),
        "read in process: {:?}",
        get_git_command_log()
    );

    set("true", "false");
    assert!(setting_autostashes(root, AutostashSetting::Merge));
    assert!(!setting_autostashes(root, AutostashSetting::Rebase));
    assert!(merge_autostashes(root, "origin/main", None, false));
    assert!(merge_autostashes(root, "origin/main", None, true));
    assert!(
        merge_autostashes(root, "side", None, false),
        "a fast-forward"
    );
    assert!(
        !merge_autostashes(root, "main", Some("side"), false),
        "already up to date"
    );
    assert!(
        merge_autostashes(root, "origin/main", Some("side"), false),
        "a merge of two lines"
    );
    assert!(
        !merge_autostashes(root, "origin/main", Some("side"), true),
        "a fast-forward git can't do"
    );
    set("yes", "false");
    assert!(
        setting_autostashes(root, AutostashSetting::Merge),
        "a boolean as git reads it"
    );

    set("false", "true");
    assert!(!setting_autostashes(root, AutostashSetting::Merge));
    assert!(setting_autostashes(root, AutostashSetting::Rebase));
    assert!(!merge_autostashes(root, "origin/main", None, false));

    // What the rule stands for: `git merge` deletes `x/build.log` with `merge.autoStash` on and
    // a merge to do, and leaves it with nothing to merge or with the setting off.
    x_made_a_folder(&pair);
    set("true", "false");
    ctrlgit_core::ops::merge(root, "side").expect("a fast-forward");
    assert!(!pair.exists("x/build.log"), "git's autostash deleted it");
    pair.git(&["reset", "-q", "--keep", "HEAD@{1}"]);
    x_made_a_folder(&pair);
    assert!(!merge_autostashes(root, "main", None, false));
    ctrlgit_core::ops::merge(root, "main").expect("already up to date");
    assert!(pair.exists("x/build.log"));
    set("false", "true");
    ctrlgit_core::ops::merge(root, "side").expect("a fast-forward");
    assert!(
        pair.exists("x/build.log"),
        "rebase.autoStash is not the merge's"
    );
}

/// A branch's `mergeOptions` and `merge.ff=only` change what `git merge` autostashes, as git
/// reads them: `--autostash` there turns it on without the setting, `--no-autostash` off, and a
/// merge git refuses (fast-forward only, histories with no common commit) autostashes nothing.
/// The question names what turned it on.
#[test]
fn a_merge_autostashes_as_the_branch_options_and_merge_ff_say() {
    let pair = Pair::new(true);
    let root = pair.root();
    pair.git(&["fetch", "-q"]);
    pair.git(&["branch", "side"]);
    pair.git(&["checkout", "-q", "side"]);
    pair.write("side.txt", "side\n");
    pair.git(&["add", "side.txt"]);
    pair.git(&["commit", "-q", "-m", "side"]);
    pair.git(&["checkout", "-q", "main"]);
    // `lonely`: a commit of the empty tree with no parent, made without touching the working
    // tree.
    let empty_tree = pair.git(&["hash-object", "-t", "tree", "-w", "--stdin"]);
    let lonely = pair.git(&["commit-tree", "-m", "lonely", empty_tree.trim()]);
    pair.git(&["branch", "lonely", lonely.trim()]);
    pair.git(&["config", "merge.autoStash", "false"]);

    pair.git(&["config", "branch.main.mergeOptions", "--autostash"]);
    assert!(merge_autostashes(root, "origin/main", None, false));
    assert!(merge_autostashes(root, "side", None, false));
    assert_eq!(merge_autostash_said(root, None), "branch.main.mergeOptions");
    assert!(
        !merge_autostashes(root, "origin/main", Some("side"), false),
        "the options of main, not of side, a merge of two lines all the same"
    );
    assert!(merge_autostash_on(root, None));
    assert!(!merge_autostash_on(root, Some("side")));

    pair.git(&["config", "merge.autoStash", "true"]);
    pair.git(&["config", "branch.main.mergeOptions", "--ff --no-autostash"]);
    assert!(!merge_autostashes(root, "side", None, false));
    assert_eq!(merge_autostash_said(root, None), "merge.autoStash");
    pair.git(&[
        "config",
        "branch.main.mergeOptions",
        "--no-autostash --autostash",
    ]);
    assert!(merge_autostashes(root, "side", None, false));
    pair.git(&["config", "--unset", "branch.main.mergeOptions"]);

    assert!(
        !merge_autostashes(root, "lonely", Some("side"), false),
        "no common commit: git refuses the merge"
    );
    pair.git(&["config", "merge.ff", "only"]);
    assert!(
        !merge_autostashes(root, "origin/main", Some("side"), false),
        "diverged with merge.ff=only"
    );
    assert!(
        merge_autostashes(root, "side", None, false),
        "a fast-forward is still one"
    );
    pair.git(&["config", "branch.side.mergeOptions", "--ff"]);
    assert!(
        merge_autostashes(root, "origin/main", Some("side"), false),
        "the branch's --ff wins over merge.ff=only"
    );
    assert!(
        !merge_autostashes(root, "origin/main", Some("side"), true),
        "the command's --ff-only wins over the branch's --ff"
    );
    pair.git(&["config", "--unset", "branch.side.mergeOptions"]);
    pair.git(&["config", "merge.ff", "ONLY"]);
    assert!(
        merge_autostashes(root, "origin/main", Some("side"), false),
        "git reads `only` as written: ONLY merges"
    );
    pair.git(&["config", "--unset", "merge.ff"]);
    pair.git(&["config", "branch.side.mergeOptions", "--ff-only"]);
    assert!(!merge_autostashes(root, "origin/main", Some("side"), false));

    // What the rule stands for: with `--autostash` in the options and the setting off,
    // `git merge` deletes `x/build.log`.
    pair.git(&["config", "merge.autoStash", "false"]);
    pair.git(&["config", "branch.main.mergeOptions", "--autostash"]);
    x_made_a_folder(&pair);
    ctrlgit_core::ops::merge(root, "side").expect("a fast-forward");
    assert!(!pair.exists("x/build.log"), "git's autostash deleted it");
}

/// The gits a pull's autostash is checked with: the one on PATH, and those of
/// `~/.cache/ctrlgit-gits/<version>/bin` when this machine has them (the Linux node keeps 2.35.8,
/// 2.39.5, the oldest tested, 2.45.4, 2.56.0 and 2.56.1 there, among others, built from their sources), each by its
/// path.
fn gits_to_check() -> Vec<Option<PathBuf>> {
    let mut gits = vec![None];
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if let Some(cache) = home.map(|home| PathBuf::from(home).join(".cache").join("ctrlgit-gits")) {
        for version in ["2.35.8", "2.45.4", "2.56.0", "2.56.1"] {
            let git = cache.join(version).join("bin").join("git");
            if git.is_file() {
                gits.push(Some(git));
            }
        }
    }
    gits
}

/// CtrlGit's git set to one of [`gits_to_check`] for as long as it lives (the tests of this file
/// take turns: [`Pair`]).
struct GitUnderTest;

impl GitUnderTest {
    fn set(git: Option<&Path>) -> Self {
        ctrlgit_core::git::exec::set_git_executable(git);
        Self
    }
}

impl Drop for GitUnderTest {
    fn drop(&mut self) {
        ctrlgit_core::git::exec::set_git_executable(None);
    }
}

/// The release review of 0.30.1, I1 and minor 2: `pull.autoStash`, set either way, decides a
/// pull's autostash alone with Git 2.51 and later (`git pull` passes `--autostash` or
/// `--no-autostash` to the merge and the rebase it runs, after the branch's `mergeOptions`);
/// older gits ignore it. Without it, a pull that merges autostashes as `git merge` would:
/// `merge.autoStash`, then `--[no-]autostash` in `branch.<name>.mergeOptions`; one that rebases
/// as `rebase.autoStash` says, as before. Each case with every git of [`gits_to_check`]: what
/// CtrlGit answers, and what that git's pull then does to `x/build.log` (deleted exactly when
/// it autostashes). No git process for the answer, the version being known.
#[test]
fn a_pull_autostashes_as_pull_autostash_and_the_branch_options_say_with_each_git() {
    let pair = Pair::new(false);
    let root = pair.root();
    let off = PullOptions::default();
    let mine = pair.git(&["rev-parse", "HEAD"]).trim().to_string();
    let set = |pairs: &[(&str, &str)]| {
        for key in [
            "pull.autoStash",
            "pull.ff",
            "branch.main.rebase",
            "branch.main.mergeOptions",
        ] {
            let _ = common::git()
                .args(["config", "--unset-all", key])
                .current_dir(&pair.down)
                .output();
        }
        pair.git(&["config", "rebase.autoStash", "false"]);
        pair.git(&["config", "merge.autoStash", "false"]);
        pair.git(&["config", "pull.rebase", "false"]);
        for (key, value) in pairs {
            pair.git(&["config", key, value]);
        }
    };
    // What the git under test does: the pull in `mode` from where `down` started, and whether
    // it deleted `x/build.log`.
    let git_deletes = |mode: PullMode| -> bool {
        pair.git(&["reset", "-q", "--keep", &mine]);
        x_made_a_folder(&pair);
        let pulled = pull(root, mode, off);
        let lost = !pair.exists("x/build.log");
        let _ = fs::remove_dir_all(pair.down.join("x"));
        // A pull that rebases without the autostash refuses the changes; one that merges goes.
        if lost || !matches!(mode, PullMode::Rebase) {
            assert!(pulled.is_ok() && pair.pulled(), "{mode:?}: {pulled:?}");
        }
        lost
    };

    for git in gits_to_check() {
        let _git = GitUnderTest::set(git.as_deref());
        let version = ctrlgit_core::ops::git_version(root).expect("the git's version");
        let knows = (version.0, version.1) >= ctrlgit_core::ops::PULL_AUTOSTASH_GIT;
        let named = format!("git {version:?} ({git:?})");
        eprintln!("checking with {named}");
        let check = |pairs: &[(&str, &str)], mode: PullMode, expected: bool| {
            set(pairs);
            clear_git_command_log();
            let asks = pull_autostashes(root, mode, off);
            assert!(
                get_git_command_log().is_empty(),
                "{named} {pairs:?}: read in process: {:?}",
                get_git_command_log()
            );
            assert_eq!(asks, expected, "{named} {pairs:?} {mode:?}: CtrlGit asks");
            assert_eq!(
                ctrlgit_core::ops::pull_autostash_said(root, mode, off).is_some(),
                expected,
                "{named} {pairs:?} {mode:?}: the question names what turned it on"
            );
            assert_eq!(
                git_deletes(mode),
                expected,
                "{named} {pairs:?} {mode:?}: git's autostash deletes"
            );
        };

        // I1: pull.autoStash alone turns it on, in all three kinds of pull.
        for mode in [PullMode::GitConfig, PullMode::Merge, PullMode::Rebase] {
            check(&[("pull.autoStash", "true")], mode, knows);
        }
        let said = |mode: PullMode| ctrlgit_core::ops::pull_autostash_said(root, mode, off);
        if knows {
            assert_eq!(said(PullMode::Merge).as_deref(), Some("pull.autoStash"));
        }
        assert_eq!(
            ctrlgit_core::ops::pull_autostash_said(
                root,
                PullMode::Merge,
                PullOptions {
                    autostash: true,
                    prune: false,
                }
            ),
            None,
            "a pull that asks for it names no setting"
        );
        // ... and off over merge.autoStash and rebase.autoStash.
        check(
            &[("pull.autoStash", "false"), ("merge.autoStash", "true")],
            PullMode::Merge,
            !knows,
        );
        check(
            &[("pull.autoStash", "false"), ("merge.autoStash", "true")],
            PullMode::GitConfig,
            !knows,
        );
        // Minor 2: the branch's mergeOptions in a pull that merges, and not in one that rebases.
        check(
            &[("branch.main.mergeOptions", "--autostash")],
            PullMode::Merge,
            true,
        );
        assert_eq!(
            said(PullMode::Merge).as_deref(),
            Some("branch.main.mergeOptions")
        );
        check(
            &[("branch.main.mergeOptions", "--autostash")],
            PullMode::GitConfig,
            true,
        );
        check(
            &[("branch.main.mergeOptions", "--autostash")],
            PullMode::Rebase,
            false,
        );
        check(
            &[
                ("merge.autoStash", "true"),
                ("branch.main.mergeOptions", "--no-autostash"),
            ],
            PullMode::Merge,
            false,
        );
        // pull.autoStash comes after the branch's options (git pull's --[no-]autostash does).
        check(
            &[
                ("pull.autoStash", "false"),
                ("branch.main.mergeOptions", "--autostash"),
            ],
            PullMode::Merge,
            !knows,
        );
        check(
            &[
                ("pull.autoStash", "true"),
                ("branch.main.mergeOptions", "--no-autostash"),
            ],
            PullMode::Merge,
            knows,
        );
        // A pull that rebases, as before: rebase.autoStash, unless pull.autoStash says
        // otherwise. Git 2.35.8 does not autostash a rebasing pull that only fast-forwards (the
        // release review of 0.30.1, minor 13), so what git does is checked with Git 2.51 and
        // later only.
        set(&[("rebase.autoStash", "true")]);
        assert!(pull_autostashes(root, PullMode::Rebase, off), "{named}");
        assert_eq!(said(PullMode::Rebase).as_deref(), Some("rebase.autoStash"));
        set(&[("merge.autoStash", "true")]);
        assert_eq!(said(PullMode::Merge).as_deref(), Some("merge.autoStash"));
        set(&[("rebase.autoStash", "true")]);
        assert!(!pull_autostashes(root, PullMode::Merge, off), "{named}");
        set(&[("pull.autoStash", "false"), ("rebase.autoStash", "true")]);
        assert_eq!(
            pull_autostashes(root, PullMode::Rebase, off),
            !knows,
            "{named}"
        );
        if knows {
            check(&[("rebase.autoStash", "true")], PullMode::Rebase, true);
            check(
                &[("pull.autoStash", "false"), ("rebase.autoStash", "true")],
                PullMode::Rebase,
                false,
            );
        }
        set(&[]);
        assert!(!pull_autostashes(root, PullMode::GitConfig, off), "{named}");
    }
}

/// A `side` branch one commit ahead of `main`, checked out: `main`; `lonely`, a commit with no
/// parent (no history in common). For the merges below.
fn with_side_and_lonely(pair: &Pair) {
    pair.git(&["fetch", "-q"]);
    pair.git(&["branch", "side"]);
    pair.git(&["checkout", "-q", "side"]);
    pair.write("side.txt", "side\n");
    pair.git(&["add", "side.txt"]);
    pair.git(&["commit", "-q", "-m", "side"]);
    pair.git(&["checkout", "-q", "main"]);
    let empty_tree = pair.git(&["hash-object", "-t", "tree", "-w", "--stdin"]);
    let lonely = pair.git(&["commit-tree", "-m", "lonely", empty_tree.trim()]);
    pair.git(&["branch", "lonely", lonely.trim()]);
    pair.git(&["config", "merge.autoStash", "false"]);
}

/// `git merge <target>` with the git under test, from where `HEAD` is, with `x/build.log` in the
/// way: whether its autostash deleted it. Put back as it was after.
fn merge_deletes(pair: &Pair, target: &str) -> bool {
    let before = pair.git(&["rev-parse", "HEAD"]).trim().to_string();
    x_made_a_folder(pair);
    let merged = ctrlgit_core::ops::merge(pair.root(), target);
    let lost = !pair.exists("x/build.log");
    let _ = fs::remove_dir_all(pair.down.join("x"));
    if merged.is_ok() {
        pair.git(&["reset", "-q", "--keep", &before]);
    }
    let _ = fs::remove_file(pair.down.join("x"));
    pair.git(&["checkout", "-q", "--", "x"]);
    lost
}

/// The release review of 0.30.1, minor 3: the configuration read in process was the pool's,
/// whose stamp watched neither the files an `include.path` names nor `HEAD`, which an
/// `includeIf "onbranch:"` depends on. `merge.autoStash` written in an included file after the
/// window had read the repository, or reached by a branch switch, was not seen: CtrlGit did not
/// ask, and the merge's autostash deleted `x/build.log`. The decision now reads from its own
/// opening, and the pool's stamp watches both. With each git of [`gits_to_check`]: what CtrlGit
/// answers, and what that git's merge does. No git process for the answer.
#[test]
fn merge_autostash_in_an_included_file_or_an_onbranch_include_is_read_as_git_reads_it() {
    let pair = Pair::new(false);
    let root = pair.root();
    with_side_and_lonely(&pair);
    pair.git(&["config", "include.path", "autostash.inc"]);
    pair.git(&["config", "includeIf.onbranch:topic.path", "on-topic.inc"]);
    pair.git(&["branch", "topic"]);
    let config = |name: &str| pair.down.join(".git").join(name);
    for git in gits_to_check() {
        let _git = GitUnderTest::set(git.as_deref());
        let named = format!("{git:?}");
        let _ = fs::remove_file(config("autostash.inc"));
        let _ = fs::remove_file(config("on-topic.inc"));
        // Read once, as the window does: the pool keeps the repository open.
        assert_eq!(
            ctrlgit_core::ops::config_bool(root, "merge.autoStash"),
            Some(false)
        );
        assert!(!merge_autostashes(root, "side", None, false), "{named}");

        // The included file, written after.
        fs::write(config("autostash.inc"), "[merge]\n\tautoStash = true\n").expect("write");
        clear_git_command_log();
        assert!(merge_autostashes(root, "side", None, false), "{named}");
        assert!(
            get_git_command_log()
                .iter()
                .all(|c| c.command.contains("merge-base")),
            "{named}: the configuration read in process: {:?}",
            get_git_command_log()
        );
        assert_eq!(
            ctrlgit_core::ops::config_bool(root, "merge.autoStash"),
            Some(true),
            "{named}: the pool's reads see it too"
        );
        assert!(
            merge_deletes(&pair, "side"),
            "{named}: git's autostash deletes"
        );
        fs::remove_file(config("autostash.inc")).expect("remove");

        // `includeIf "onbranch:topic"`: on `main` it does not apply, on `topic` it does.
        fs::write(config("on-topic.inc"), "[merge]\n\tautoStash = true\n").expect("write");
        assert!(!merge_autostashes(root, "side", None, false), "{named}");
        assert_eq!(
            ctrlgit_core::ops::config_bool(root, "merge.autoStash"),
            Some(false)
        );
        assert!(
            !merge_deletes(&pair, "side"),
            "{named}: on main git keeps it"
        );
        pair.git(&["checkout", "-q", "topic"]);
        assert!(merge_autostashes(root, "side", None, false), "{named}");
        assert_eq!(
            ctrlgit_core::ops::config_bool(root, "merge.autoStash"),
            Some(true),
            "{named}: the pool's reads follow the branch"
        );
        assert!(
            merge_deletes(&pair, "side"),
            "{named}: on topic git deletes"
        );
        pair.git(&["checkout", "-q", "main"]);
        // A merge into `topic` asked about from `main` (a remote branch's checkout, then its
        // fast-forward): git merges on `topic`, so its `onbranch:topic` file counts (the
        // counter-review of 0.31's phase 4).
        assert!(
            ctrlgit_core::ops::merge_autostash_on(root, Some("topic")),
            "{named}"
        );
        assert!(
            merge_autostashes(root, "side", Some("topic"), false),
            "{named}"
        );
        assert!(
            !ctrlgit_core::ops::merge_autostash_on(root, Some("main")),
            "{named}"
        );

        // The release review of 0.31, I1: `merge.autoStash` in a file the global configuration
        // includes for the repositories with a remote at `…/up` (`hasconfig:remote.*.url:`),
        // with the `onbranch:topic` condition above in the repository's file. git looks for the
        // remote in every file; reading the files one by one for `topic` looked for it in the
        // global file alone, and no question came before git deleted `x/build.log`.
        fs::remove_file(config("on-topic.inc")).expect("remove");
        // The repository's own `false` would come after the global file's include.
        let repository_file = fs::read(config("config")).expect("read");
        pair.git(&["config", "--unset", "merge.autoStash"]);
        let global = GlobalConfiguration::set(
            &pair.dir,
            "[includeIf \"hasconfig:remote.*.url:**/up\"]\n\tpath = work.inc\n",
        );
        fs::write(pair.dir.join("work.inc"), "[merge]\n\tautoStash = true\n").expect("write");
        assert!(
            ctrlgit_core::ops::merge_autostash_on(root, Some("topic")),
            "{named}: hasconfig in the global file, as on topic"
        );
        assert!(
            merge_autostashes(root, "side", Some("topic"), false),
            "{named}"
        );
        assert!(
            ctrlgit_core::ops::merge_autostash_on(root, Some("main")),
            "{named}: and on main"
        );
        // `hasconfig:` came with git 2.36.
        if !named.contains("2.35.") {
            pair.git(&["checkout", "-q", "topic"]);
            assert!(
                merge_deletes(&pair, "side"),
                "{named}: on topic git reads it and deletes"
            );
            pair.git(&["checkout", "-q", "main"]);
        }
        drop(global);
        fs::remove_file(pair.dir.join("work.inc")).expect("remove");
        fs::write(config("config"), repository_file).expect("put back");
    }
}

/// The release review of 0.31, minor 3: with "Git only" the question of a remote branch's
/// checkout read the references first (up to three `git show-ref`, and with the setting on
/// `refs/heads/refs/remotes/…` too) before the configuration. Without a setting, now only the
/// configuration is read (two `git config`, as in 0.30.1); with it, no `show-ref` of a name
/// already full.
#[test]
fn branch_track_remote__git_only_reads_the_configuration_before_the_references() {
    let pair = Pair::new(false);
    let root = pair.root();
    let up = pair.dir.join("up");
    git(&up, &["branch", "feature"]);
    git(&up, &["branch", "lone"]);
    pair.git(&["fetch", "-q"]);
    pair.git(&["branch", "--track", "feature", "origin/feature"]);
    git(&up, &["checkout", "-q", "feature"]);
    write(&up, "f.txt", "f\n");
    git(&up, &["add", "f.txt"]);
    git(&up, &["commit", "-q", "-m", "feature moves on"]);
    git(&up, &["checkout", "-q", "main"]);
    pair.git(&["fetch", "-q"]);
    let _ = ctrlgit_core::ops::git_version(root);
    let _git_only = GitOnly::set();
    let commands = |target: &str| {
        clear_git_command_log();
        let asks = ctrlgit_core::ops::checkout_autostashes(root, target);
        let log: Vec<String> = get_git_command_log()
            .into_iter()
            .map(|entry| entry.command)
            .collect();
        (asks, log)
    };
    for target in [
        "origin/feature",
        "origin/lone",
        "refs/remotes/origin/feature",
    ] {
        let (asks, log) = commands(target);
        assert!(!asks, "{target}");
        assert!(
            log.len() <= 2 && log.iter().all(|command| command.contains(" config ")),
            "{target}: {log:?}"
        );
    }
    pair.git(&["config", "merge.autoStash", "true"]);
    for target in ["origin/feature", "refs/remotes/origin/feature"] {
        let (asks, log) = commands(target);
        assert!(asks, "{target}: {log:?}");
        assert!(
            !log.iter()
                .any(|command| command.contains("refs/heads/refs/")
                    || command.contains("refs/remotes/refs/")),
            "{target}: {log:?}"
        );
    }
}

/// In-process reads off ("Git only") for as long as it lives. Set with the turn taken ([`Pair`]).
struct GitOnly;

impl GitOnly {
    fn set() -> Self {
        ctrlgit_core::git::inproc::set_enabled(false);
        Self
    }
}

impl Drop for GitOnly {
    fn drop(&mut self) {
        ctrlgit_core::git::inproc::set_enabled(true);
    }
}

/// The user's global configuration, for git and for the reader in process, as `text` (written
/// in `dir`) for as long as it lives; then the tests' empty one again. Set with the turn taken
/// ([`Pair`]), as [`isolate_the_git_configuration`] does.
struct GlobalConfiguration {
    empty: std::ffi::OsString,
}

impl GlobalConfiguration {
    fn set(dir: &Path, text: &str) -> Self {
        let empty = std::env::var_os("GIT_CONFIG_GLOBAL").expect("isolated");
        let file = dir.join("global.gitconfig");
        fs::write(&file, text).expect("write the global configuration");
        // SAFETY: as in `isolate_the_git_configuration`: the turn is taken, every other test of
        // this binary waits for it.
        unsafe { std::env::set_var("GIT_CONFIG_GLOBAL", &file) };
        Self { empty }
    }
}

impl Drop for GlobalConfiguration {
    fn drop(&mut self) {
        // SAFETY: as in `set`.
        unsafe { std::env::set_var("GIT_CONFIG_GLOBAL", &self.empty) };
    }
}

/// The release review of 0.30.1, minor 12: `branch.<name>.mergeOptions` was split at spaces and
/// compared whole, where `git merge` splits it as a command line and takes an option by a
/// unique abbreviation. `'--autostash'` in quotes, `--autos`, and `--autostash` with
/// `--allow-unrelated-histories` on histories with no commit in common made `git merge`
/// autostash without a question. With each git of [`gits_to_check`]: what CtrlGit answers,
/// and what that git's merge does to `x/build.log`.
#[test]
fn merge_options_are_read_as_git_merge_reads_them() {
    let pair = Pair::new(false);
    let root = pair.root();
    with_side_and_lonely(&pair);
    let cases: &[(&str, &str, bool)] = &[
        // Quoted, as `git config` writes a value it is given with quotes.
        ("'--autostash'", "side", true),
        ("\"--autostash\"", "side", true),
        // A unique abbreviation, and an ambiguous one (`--a`: abort, allow-…, autostash).
        ("--autos", "side", true),
        ("--au", "side", true),
        ("--no-autos --autos", "side", true),
        ("--autos --no-autos", "side", false),
        ("--a", "side", false),
        // Histories with no common commit: refused, unless the options allow them.
        ("--autostash", "lonely", false),
        ("--allow-unrelated-histories --autostash", "lonely", true),
        ("--allow-un --autos", "lonely", true),
        // A value that looks like an option is a value.
        ("-m --autostash", "side", false),
        ("--strategy-option --autostash", "side", false),
        // Bundled short options: `-m` takes the next argument (the counter-review of 0.31's
        // phase 4).
        ("-qm --autostash", "side", false),
        ("-qmmessage --autostash", "side", true),
        // The options end at `--end-of-options` as at `--`.
        ("--end-of-options --autostash", "side", false),
        // A quote left open: git refuses every merge.
        ("'--autostash", "side", false),
        // Abbreviated `--ff-only` on two lines of history: no merge, nothing stashed.
        ("--autostash --ff-o", "origin/main", false),
    ];
    for git in gits_to_check() {
        let _git = GitUnderTest::set(git.as_deref());
        for (options, target, expected) in cases {
            let named = format!("{git:?} mergeOptions {options} into main from {target}");
            pair.git(&["config", "branch.main.mergeOptions", options]);
            // `origin/main` diverges from `main` once `main` has a commit of its own.
            let own = *target == "origin/main";
            if own {
                pair.write("own.txt", "own\n");
                pair.git(&["add", "own.txt"]);
                pair.git(&["commit", "-q", "-m", "own"]);
            }
            assert_eq!(
                merge_autostashes(root, target, None, false),
                *expected,
                "{named}: CtrlGit asks"
            );
            assert_eq!(
                merge_deletes(&pair, target),
                *expected,
                "{named}: git's autostash deletes"
            );
            if own {
                pair.git(&["reset", "-q", "--keep", "HEAD~"]);
            }
        }
        pair.git(&["config", "--unset", "branch.main.mergeOptions"]);
    }
}

/// The release review of 0.31, minor 8 (and its mirror, minor 13 of 0.30.1): in a linked
/// worktree git evaluates `includeIf "gitdir:…"` against the worktree's own Git directory
/// (`<main>/.git/worktrees/<name>`), while gix evaluated it against the common one
/// (`<main>/.git`). `merge.autoStash` in a file included for the worktree's directory made git
/// stash, and delete `x/build.log`, with no question; one included for `<main>/.git` asked in the
/// worktree for nothing. The decision reads as git reads, with each git of [`gits_to_check`]:
/// what `git config` says in each checkout is what CtrlGit answers.
#[test]
fn merge_into_current__autostash_in_a_linked_worktree_reads_gitdir_as_git_reads_it() {
    let pair = Pair::new(false);
    pair.git(&["fetch", "-q"]);
    pair.git(&["branch", "side", "origin/main"]);
    pair.git(&["worktree", "add", "-q", "../wt", "-b", "wt", "main"]);
    let wt = pair.dir.join("wt");
    let main = pair.down.clone();
    fs::write(
        main.join(".git").join("wt.inc"),
        "[merge]\n\tautoStash = true\n",
    )
    .expect("write the included file");
    let git_dir = main.join(".git");
    let worktree_git_dir = git_dir.join("worktrees").join("wt");
    let slashes = |path: &Path| path.to_string_lossy().replace('\\', "/");
    for git_under_test in gits_to_check() {
        let _git = GitUnderTest::set(git_under_test.as_deref());
        let named = format!("{git_under_test:?}");
        // What that git reads in a checkout.
        let says = |dir: &Path| {
            let mut command = match &git_under_test {
                Some(path) => {
                    let mut command = std::process::Command::new(path);
                    command.env("GIT_CONFIG_NOSYSTEM", "1");
                    command.env(
                        "GIT_CONFIG_GLOBAL",
                        std::env::var_os("GIT_CONFIG_GLOBAL").expect("isolated"),
                    );
                    command
                }
                None => common::git(),
            };
            let output = command
                .args(["config", "--type=bool", "--get", "merge.autoStash"])
                .current_dir(dir)
                .output()
                .expect("run git config");
            String::from_utf8_lossy(&output.stdout).trim() == "true"
        };
        for (pattern, in_main, in_worktree) in [
            (slashes(&worktree_git_dir), false, true),
            (slashes(&git_dir), true, false),
        ] {
            let section = format!("includeIf.gitdir:{pattern}");
            pair.git(&["config", &format!("{section}.path"), "wt.inc"]);
            assert_eq!(
                says(&main),
                in_main,
                "{named} {pattern}: git in the main checkout"
            );
            assert_eq!(
                says(&wt),
                in_worktree,
                "{named} {pattern}: git in the worktree"
            );
            assert_eq!(
                merge_autostashes(main.to_str().expect("UTF-8"), "side", None, false),
                in_main,
                "{named} {pattern}: CtrlGit in the main checkout"
            );
            assert_eq!(
                merge_autostashes(wt.to_str().expect("UTF-8"), "side", None, false),
                in_worktree,
                "{named} {pattern}: CtrlGit in the worktree"
            );
            pair.git(&["config", "--remove-section", &section]);
        }
    }
}

/// The release review of 0.31, minor 7: a branch other than the one checked out, dropped onto
/// another to rebase it. CtrlGit then ran a checkout of it first and `git rebase`, which read
/// `rebase.autoStash` with that branch's `includeIf "onbranch:…"` files, while the question read
/// those of the branch checked out. Since the review of 0.32 (I9) it runs `git rebase <onto>
/// <branch>` from where it is, and git reads the configuration before it switches: the files of
/// the branch checked out, as the question reads them ([`setting_autostashes`]). With
/// `rebase.autoStash` only for `topic`, `main` checked out and a change of a tracked file, git
/// refuses ("You have unstaged changes"), no stash; only for `main`, it stashes.
#[test]
fn branch_drag_and_drop__a_rebase_of_another_branch_reads_onbranch_of_the_branch_checked_out() {
    let pair = Pair::new(false);
    let root = pair.root();
    pair.git(&["fetch", "-q"]);
    pair.git(&["branch", "side", "origin/main"]);
    pair.git(&["branch", "topic"]);
    fs::write(
        pair.down.join(".git").join("autostash.inc"),
        "[rebase]\n\tautoStash = true\n",
    )
    .expect("write the included file");
    for (on, stashes) in [("topic", false), ("main", true)] {
        let section = format!("includeIf.onbranch:{on}");
        pair.git(&["config", &format!("{section}.path"), "autostash.inc"]);
        assert_eq!(
            setting_autostashes(root, AutostashSetting::Rebase),
            stashes,
            "onbranch:{on}: CtrlGit's answer"
        );
        let rebased = ctrlgit_core::ops::rebase(root, "side", Some("topic"));
        // Without the autostash git refuses the change in the working tree; with it, the
        // rebase runs and puts the change back.
        assert_eq!(
            rebased.is_ok(),
            stashes,
            "onbranch:{on}: git's rebase: {rebased:?}"
        );
        assert_eq!(
            fs::read_to_string(pair.down.join("notes.txt")).expect("read"),
            "notes\nmine\n",
            "the change is kept either way"
        );
        if rebased.is_ok() {
            pair.git(&["checkout", "-q", "main"]);
            pair.git(&["branch", "-f", "topic", "main"]);
        }
        pair.git(&["config", "--remove-section", &section]);
    }
}
