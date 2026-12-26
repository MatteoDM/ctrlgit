//! With in-process reads turned off (the setting, or `CTRLGIT_NO_INPROC`), every read goes
//! through `git`, cached results included: nothing gitoxide produced is shown. Diff context
//! ("Collapse unchanged regions") is checked here too. These settings are global to the
//! process, so the checks live in their own test binary.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::git::parse::detect_submodules;
use ctrlgit_core::git::{inproc, inproc_state};
use ctrlgit_core::ops::{
    cached_file_diff, checkout, discard_files, get_compare_file_diff, get_conflict_versions,
    get_file_diff, get_merge_side_labels, get_unresolved_conflict_paths, operation_detail,
    resolve_commit, stash_push_with_options,
};
use ctrlgit_core::prefetch::{PrefetchTask, prefetch};
use ctrlgit_core::repo::{
    assemble_repo_state, cached_commit_detail, get_commit_detail, working_status,
};
use ctrlgit_core::{CtrlGitConfig, DiffSource, clear_git_command_log, get_git_command_log};
use std::fs;
use std::path::PathBuf;

fn git(dir: &PathBuf, args: &[&str]) -> String {
    let out = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The settings are global to the process: the tests take turns.
static SETTINGS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Why in-process reads fell back to git (`read_or_git` says it at debug level): what a failing
/// check prints, since the fallback was seen once under the load of the whole suite and could
/// not be made again.
static FALLBACKS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

struct FallbackLog;

impl log::Log for FallbackLog {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let message = record.args().to_string();
        if message.contains("fell back") {
            FALLBACKS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(message);
        }
    }
    fn flush(&self) {}
}

/// The fallbacks seen so far, for a failing check's message.
fn fallbacks() -> Vec<String> {
    static LOGGER: FallbackLog = FallbackLog;
    // Set once per binary: later calls are refused, harmlessly.
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
    FALLBACKS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether a `git` command whose line contains every one of `words` ran since the log was
/// last cleared.
fn ran(words: &[&str]) -> bool {
    get_git_command_log()
        .iter()
        .any(|entry| words.iter().all(|word| entry.command.contains(word)))
}

#[test]
fn turning_in_process_reads_off_sends_every_read_and_cache_through_git() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ctrlgit_inproc_setting_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit-test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(&dir, &["config", key, value]);
    }
    fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "first"]);
    fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    fs::write(
        dir.join(".gitmodules"),
        "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib.git\n",
    )
    .unwrap();
    git(&dir, &["add", "-A"]);
    // Its gitlink, as `git submodule add` records it: without one, an entry of `.gitmodules` is
    // no submodule, to git as to CtrlGit.
    let first = git(&dir, &["rev-parse", "HEAD"]);
    git(
        &dir,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{},lib", first.trim()),
        ],
    );
    git(&dir, &["commit", "-qm", "second"]);
    let root = dir.to_str().unwrap();
    let hash = git(&dir, &["rev-parse", "HEAD"]);
    let parent = git(&dir, &["rev-parse", "HEAD~1"]);
    let source = DiffSource::Commit {
        hash: hash.clone(),
        parent: Some(parent.clone()),
    };

    // In process: read with gitoxide and cached.
    inproc::set_enabled(true);
    clear_git_command_log();
    let detail = get_commit_detail(root, &hash).unwrap().unwrap();
    let diff = get_file_diff(root, &source, "a.txt", "M").unwrap();
    get_compare_file_diff(root, &parent, &hash, "a.txt").unwrap();
    assert!(
        !ran(&["show"]) && !ran(&["diff"]),
        "{:?}",
        get_git_command_log()
    );
    assert!(cached_commit_detail(root, &hash).is_some());
    assert!(cached_file_diff(root, &source, "a.txt").is_some());

    // Off: the gitoxide results are not served, git runs, and its results are cached apart.
    inproc::set_enabled(false);
    assert!(cached_commit_detail(root, &hash).is_none());
    assert!(cached_file_diff(root, &source, "a.txt").is_none());
    clear_git_command_log();
    assert_eq!(
        get_commit_detail(root, &hash).unwrap().unwrap().files.len(),
        detail.files.len()
    );
    assert_eq!(get_file_diff(root, &source, "a.txt", "M").unwrap(), diff);
    get_compare_file_diff(root, &parent, &hash, "a.txt").unwrap();
    assert!(ran(&["show", &hash]), "{:?}", get_git_command_log());
    assert!(ran(&["diff", "-U5", "a.txt"]));
    assert!(ran(&["diff", "-U5", &parent, &hash, "a.txt"]));
    assert!(cached_file_diff(root, &source, "a.txt").is_some());

    // Prefetch does nothing, and submodules are read with git.
    clear_git_command_log();
    let other = DiffSource::Commit {
        hash: parent.clone(),
        parent: None,
    };
    prefetch(
        root,
        vec![PrefetchTask::FileDiff {
            source: other.clone(),
            path: "a.txt".into(),
        }],
    );
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(cached_file_diff(root, &other, "a.txt").is_none());
    let submodules = detect_submodules(root);
    assert_eq!(submodules.len(), 1);
    assert!(ran(&["config", "--file", ".gitmodules"]));
    assert!(ran(&["ls-tree"]));

    inproc::set_enabled(true);
    let _ = fs::remove_dir_all(&dir);
}

/// The reads of a refresh, of a conflict and of the checks around an operation, in both modes:
/// with in-process reads off they run `git`, and they give the same result as gitoxide.
#[test]
fn turning_in_process_reads_off_sends_refresh_conflict_and_ref_reads_through_git() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ctrlgit_inproc_off_reads_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit-test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(&dir, &["config", key, value]);
    }
    fs::write(dir.join("both.txt"), "a\nbase\nb\n").unwrap();
    fs::write(dir.join("other.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "base"]);
    git(&dir, &["tag", "v1"]);
    git(
        &dir,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/repo.git",
        ],
    );
    git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&dir, &["branch", "-q", "--set-upstream-to=origin/main"]);
    git(&dir, &["checkout", "-qb", "dev"]);
    fs::write(dir.join("both.txt"), "a\ndev\nb\n").unwrap();
    git(&dir, &["commit", "-qam", "dev"]);
    git(&dir, &["checkout", "-q", "main"]);
    fs::write(dir.join("both.txt"), "a\nmain\nb\n").unwrap();
    git(&dir, &["commit", "-qam", "main"]);
    fs::write(dir.join("other.txt"), "one\nstashed\n").unwrap();
    git(&dir, &["stash", "-q"]);
    let merge = common::git()
        .args(["merge", "-q", "dev"])
        .current_dir(&dir)
        .output()
        .expect("run git merge");
    assert!(!merge.status.success(), "the merge stops on a conflict");
    fs::write(dir.join("untracked.txt"), "new\n").unwrap();
    // An embedded repository (a gitlink with no `.gitmodules`) staged, then moved to another
    // commit: `AM emb`, in both modes (gitoxide alone looks only at declared submodules).
    let emb = dir.join("emb");
    fs::create_dir_all(&emb).unwrap();
    git(&emb, &["init", "-q", "-b", "main"]);
    git(&emb, &["config", "user.name", "Emb"]);
    git(&emb, &["config", "user.email", "emb@example.invalid"]);
    git(&emb, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&emb, &["commit", "-q", "--allow-empty", "-m", "two"]);
    git(&dir, &["add", "emb"]);
    git(&emb, &["checkout", "-q", "HEAD~1"]);
    let root = dir.to_str().unwrap();
    assert!(
        working_status(root).unwrap().contains("AM emb\0"),
        "{:?}",
        working_status(root)
    );

    fallbacks();
    let reads = |in_process: bool| {
        inproc::set_enabled(in_process);
        clear_git_command_log();
        let state = assemble_repo_state(root, 100, None, None, &CtrlGitConfig::default()).unwrap();
        (
            serde_json::to_value(&state).unwrap(),
            working_status(root).unwrap(),
            get_unresolved_conflict_paths(root).unwrap(),
            get_conflict_versions(root, "both.txt").unwrap(),
            get_merge_side_labels(root),
            operation_detail(root, "merge"),
            resolve_commit(root, "v1").unwrap(),
        )
    };
    let in_process = reads(true);
    for words in [
        &["status"][..],
        &["log"],
        &["for-each-ref"],
        &["stash", "list"],
        &["ls-files", "--unmerged"],
        &["cat-file", "blob"],
        &["rev-parse", "--short"],
        &["symbolic-ref"],
        &["rev-parse", "--verify", "v1^{commit}"],
    ] {
        assert!(
            !ran(words),
            "{words:?} ran in process ({:?}): {:?}",
            fallbacks(),
            get_git_command_log()
        );
    }
    let with_git = reads(false);
    for words in [
        &["status"][..],
        &["log"],
        &["for-each-ref"],
        &["stash", "list"],
        &["ls-files", "--unmerged"],
        // The versions of a conflict, in their bytes.
        &["cat-file", "blob"],
        &["rev-parse", "--short"],
        &["rev-parse", "--verify", "v1^{commit}"],
    ] {
        assert!(
            ran(words),
            "{words:?} did not run: {:?}",
            get_git_command_log()
        );
    }
    assert_eq!(in_process.0, with_git.0, "refresh");
    assert_eq!(in_process.1, with_git.1, "status");
    assert_eq!(in_process.2, with_git.2, "conflicted paths");
    assert_eq!(in_process.3, with_git.3, "conflict versions");
    assert_eq!(in_process.4, with_git.4, "side labels");
    assert_eq!(in_process.5, with_git.5, "operation detail");
    assert_eq!(in_process.6, with_git.6, "resolved commit");
    // The first-parent history: `git log --first-parent` with the reads off, the same state.
    let mut first_parent = CtrlGitConfig::default();
    first_parent.graph_first_parent.insert(root.to_string());
    let first_parent_reads = |in_process: bool| {
        inproc::set_enabled(in_process);
        clear_git_command_log();
        let state = assemble_repo_state(root, 100, None, None, &first_parent).unwrap();
        assert!(state.first_parent);
        serde_json::to_value(&state).unwrap()
    };
    let first_parent_in_process = first_parent_reads(true);
    assert!(
        !ran(&["log"]),
        "the first-parent log ran in process ({:?}): {:?}",
        fallbacks(),
        get_git_command_log()
    );
    let first_parent_with_git = first_parent_reads(false);
    assert!(
        ran(&["log", "--first-parent"]),
        "{:?}",
        get_git_command_log()
    );
    assert_eq!(
        first_parent_in_process, first_parent_with_git,
        "first-parent refresh"
    );
    // A caller that forgets to check the setting still gets git: the reads decline.
    assert!(inproc::status_porcelain(root).is_err());
    assert!(inproc::unmerged_paths(root).is_err());
    assert!(inproc::unmerged_stage_records(root).is_err());
    assert!(inproc::first_parent_count_since(root, "HEAD").is_err());
    assert!(inproc_state::gitmodules_output(root).is_err());
    assert!(inproc_state::superproject_output(root).is_err());

    // The checks around an operation: whether a branch exists (checkout), the newest stash
    // (stash), whether HEAD exists (discard).
    git(&dir, &["merge", "--abort"]);
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        clear_git_command_log();
        checkout(root, "dev").unwrap();
        checkout(root, "main").unwrap();
        // Distinct contents: two equal stashes made within a second are the same commit.
        fs::write(dir.join("other.txt"), format!("one\nagain {in_process}\n")).unwrap();
        stash_push_with_options(root, None, false, false, Some("again")).unwrap();
        fs::write(dir.join("other.txt"), "one\nthrown away\n").unwrap();
        discard_files(root, &["other.txt".to_string()]).unwrap();
        assert_eq!(fs::read_to_string(dir.join("other.txt")).unwrap(), "one\n");
        assert_eq!(
            ran(&["show-ref", "--verify"]),
            !in_process,
            "{:?}",
            get_git_command_log()
        );
        assert_eq!(
            ran(&["stash", "list", "-1"]),
            !in_process,
            "{:?}",
            get_git_command_log()
        );
        assert_eq!(
            ran(&["ls-files", "--unmerged"]),
            !in_process,
            "{:?}",
            get_git_command_log()
        );
        // Whether there is a commit is told by the repository's own files, with neither
        // (`git::head`): git is asked only when they do not say.
        assert!(
            !ran(&["rev-parse", "--verify", "HEAD"]) && !ran(&["rev-parse", "--verify", "--quiet"]),
            "{:?}",
            get_git_command_log()
        );
    }
    assert_eq!(
        git(&dir, &["stash", "list"]).lines().count(),
        3,
        "both stashes were made"
    );

    inproc::set_enabled(true);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn expanded_diffs_show_the_whole_file_in_process_and_with_git() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    use ctrlgit_core::ops::{get_file_diff_cli, set_collapse_unchanged};
    let dir = std::env::temp_dir().join(format!("ctrlgit_full_context_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "CtrlGit Test"]);
    git(
        &dir,
        &["config", "user.email", "ctrlgit-test@example.invalid"],
    );
    git(&dir, &["config", "commit.gpgsign", "false"]);
    let body: String = (1..=30).map(|n| format!("line {n}\n")).collect();
    fs::write(dir.join("a.txt"), &body).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "first"]);
    fs::write(
        dir.join("a.txt"),
        body.replace("line 15\n", "line fifteen\n"),
    )
    .unwrap();
    git(&dir, &["commit", "-qam", "second"]);
    let root = dir.to_str().unwrap();
    let source = DiffSource::Commit {
        hash: git(&dir, &["rev-parse", "HEAD"]),
        parent: Some(git(&dir, &["rev-parse", "HEAD~1"])),
    };

    let collapsed = get_file_diff(root, &source, "a.txt", "M").unwrap();
    assert!(!collapsed.contains(" line 1\n"));
    set_collapse_unchanged(false);
    let expanded = get_file_diff(root, &source, "a.txt", "M").unwrap();
    let with_git = get_file_diff_cli(root, &source, "a.txt", "M").unwrap();
    set_collapse_unchanged(true);
    assert!(
        expanded.contains(" line 1\n") && expanded.contains(" line 30\n"),
        "{expanded}"
    );
    assert_eq!(expanded, with_git, "in process and git agree");
    assert_eq!(
        get_file_diff(root, &source, "a.txt", "M").unwrap(),
        collapsed,
        "cached apart"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// An external diff driver: in process, and through every `git` fallback (commit view,
/// Compare, untracked file), the diff is git's own, never the external tool's output.
#[test]
fn external_diff_drivers_give_the_same_diff_in_every_view_and_mode() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ctrlgit_external_driver_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit-test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(&dir, &["config", key, value]);
    }
    fs::write(dir.join(".gitattributes"), "*.txt diff=ext\n").unwrap();
    fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "first"]);
    fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    git(&dir, &["commit", "-qam", "second"]);
    git(
        &dir,
        &["config", "diff.ext.command", "echo EXTERNAL-TOOL-RAN"],
    );
    fs::write(dir.join("new.txt"), "new\n").unwrap();
    let root = dir.to_str().unwrap();
    let to = git(&dir, &["rev-parse", "HEAD"]);
    let from = git(&dir, &["rev-parse", "HEAD~1"]);
    let source = DiffSource::Commit {
        hash: to.clone(),
        parent: Some(from.clone()),
    };

    let mut diffs = Vec::new();
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let commit_view = get_file_diff(root, &source, "a.txt", "M").unwrap();
        let compare = get_compare_file_diff(root, &from, &to, "a.txt").unwrap();
        let untracked = get_file_diff(root, &DiffSource::Unstaged, "new.txt", "?").unwrap();
        assert!(commit_view.contains("+two"), "{commit_view}");
        assert_eq!(compare, commit_view, "in process: {in_process}");
        assert!(untracked.contains("+new"), "{untracked}");
        assert!(!untracked.contains("EXTERNAL"), "{untracked}");
        // From the first hunk on: the app skips the header lines (ids, modes) before it.
        let hunks =
            |diff: &str| diff[diff.find("\n@@").map_or(diff.len(), |i| i + 1)..].to_string();
        diffs.push((hunks(&commit_view), hunks(&untracked)));
    }
    assert_eq!(diffs[0], diffs[1], "in process and with git");

    inproc::set_enabled(true);
    let _ = fs::remove_dir_all(&dir);
}

/// A `git` chosen in Settings that reads another system configuration than the `git` on PATH
/// (another installation) gets its own results, still read in process: the reader reads that
/// installation's configuration, and nothing it read or cached for the `git` on PATH is served.
#[cfg(unix)]
#[test]
fn a_chosen_git_with_another_system_configuration_is_read_in_process_with_it() {
    use ctrlgit_core::git::exec::{find_system_git, set_git_executable};
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_inproc_system_git_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let repo = dir.join("repo");
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit-test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(&repo, &["config", key, value]);
    }
    if !git_status_ok(&repo, &["config", "--get", "diff.suppressBlankEmpty"]).is_empty() {
        eprintln!("skipped: diff.suppressBlankEmpty is set outside the system configuration");
        return;
    }
    fs::write(repo.join("s.txt"), "a\n\nb\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "first"]);
    fs::write(repo.join("s.txt"), "a\n\nc\n").unwrap();
    git(&repo, &["commit", "-qam", "second"]);
    let root = repo.to_str().unwrap();
    let source = DiffSource::Commit {
        hash: git(&repo, &["rev-parse", "HEAD"]),
        parent: Some(git(&repo, &["rev-parse", "HEAD~1"])),
    };

    // Another installation: its system configuration prints blank context lines bare (the
    // wrapper's `GIT_CONFIG_SYSTEM` in place of the tests' empty one, `common`).
    let system_config = dir.join("gitconfig");
    fs::write(&system_config, "[diff]\n\tsuppressBlankEmpty = true\n").unwrap();
    let system_git = find_system_git().expect("git on PATH");
    let wrapper = dir.join("other-git");
    common::write_executable(
        &wrapper,
        format!(
            "#!/bin/sh\nGIT_CONFIG_SYSTEM='{}' exec '{}' \"$@\"\n",
            system_config.display(),
            system_git.display()
        ),
    );
    let blank_context = |diff: &str| diff.lines().any(|line| line == " ");
    let bare_blank = |diff: &str| diff.lines().any(str::is_empty);

    // The git on PATH, chosen by its path: read in process.
    inproc::set_enabled(true);
    set_git_executable(Some(&system_git));
    clear_git_command_log();
    let diff = get_file_diff(root, &source, "s.txt", "M").unwrap();
    assert!(blank_context(&diff) && !bare_blank(&diff), "{diff}");
    assert!(!ran(&["diff"]), "{:?}", get_git_command_log());

    // The other installation: read in process with its configuration, as git reads it.
    set_git_executable(Some(&wrapper));
    clear_git_command_log();
    let diff = get_file_diff(root, &source, "s.txt", "M").unwrap();
    assert!(bare_blank(&diff) && !blank_context(&diff), "{diff}");
    assert!(!ran(&["diff"]), "{:?}", get_git_command_log());
    inproc::set_enabled(false);
    let from_git = get_file_diff(root, &source, "s.txt", "M").unwrap();
    assert!(ran(&["diff"]), "{:?}", get_git_command_log());
    assert_eq!(
        diff[diff.find("\n@@").unwrap()..],
        from_git[from_git.find("\n@@").unwrap()..]
    );
    inproc::set_enabled(true);

    set_git_executable(None);
    let diff = get_file_diff(root, &source, "s.txt", "M").unwrap();
    assert!(blank_context(&diff), "{diff}");
    let _ = fs::remove_dir_all(&dir);
}

/// The output of a `git` command that may fail (a config key that is not set).
#[cfg(unix)]
fn git_status_ok(dir: &PathBuf, args: &[&str]) -> String {
    let out = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn configuration_booleans_go_through_git_when_in_process_reads_are_off() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_inproc_setting_bool_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "rerere.enabled", "on"]);
    let root = dir.to_str().unwrap();

    inproc::set_enabled(true);
    let in_process = ctrlgit_core::ops::config_bool(root, "rerere.enabled");
    inproc::set_enabled(false);
    clear_git_command_log();
    let with_git = ctrlgit_core::ops::config_bool(root, "rerere.enabled");
    assert!(
        ran(&["config", "--type=bool", "rerere.enabled"]),
        "the setting off asks git"
    );
    inproc::set_enabled(true);
    assert_eq!(in_process, Some(true));
    assert_eq!(with_git, in_process);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reading_a_file_at_a_commit_follows_the_setting() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ctrlgit_inproc_file_at_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "CtrlGit Test"]);
    git(
        &dir,
        &["config", "user.email", "ctrlgit-test@example.invalid"],
    );
    fs::write(dir.join("pic.png"), [1u8, 0, 2]).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "pic"]);
    let root = dir.to_str().unwrap();
    let commit = git(&dir, &["rev-parse", "HEAD"]);

    inproc::set_enabled(true);
    clear_git_command_log();
    let read = ctrlgit_core::read_file_raw_bytes(root, Some(commit.trim()), "pic.png").unwrap();
    assert_eq!(read, [1, 0, 2]);
    assert!(!ran(&["show"]), "{:?}", get_git_command_log());

    inproc::set_enabled(false);
    let read = ctrlgit_core::read_file_raw_bytes(root, Some(commit.trim()), "pic.png").unwrap();
    assert_eq!(read, [1, 0, 2]);
    assert!(ran(&["show"]), "{:?}", get_git_command_log());

    inproc::set_enabled(true);
    let _ = fs::remove_dir_all(&dir);
}

/// A submodule at a commit is refused as a file whichever way it is read: with in-process reads
/// off, `git show <commit>:<path>` printed the submodule's commit when the parent has it, and the
/// file view showed that log as the file (code review 2026-11-25, merge of phases 7–9). A file
/// whose text starts like a commit's log is still read.
#[test]
fn a_submodule_at_a_commit_is_refused_as_a_file_with_the_setting_on_or_off() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ctrlgit_inproc_gitlink_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "CtrlGit Test"]);
    git(
        &dir,
        &["config", "user.email", "ctrlgit-test@example.invalid"],
    );
    fs::write(dir.join("README.md"), "readme\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "first"]);
    let first = git(&dir, &["rev-parse", "HEAD"]);
    // A file that reads like a commit's log, and a submodule whose commit the parent has.
    fs::write(
        dir.join("log.txt"),
        format!("commit {first}\nAuthor: someone\n"),
    )
    .unwrap();
    git(&dir, &["add", "log.txt"]);
    git(
        &dir,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{first},vendor"),
        ],
    );
    git(&dir, &["commit", "-qm", "a submodule"]);
    let root = dir.to_str().unwrap();
    let commit = git(&dir, &["rev-parse", "HEAD"]);
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        let read = ctrlgit_core::read_file_raw_bytes(root, Some(&commit), "vendor");
        let error = read.expect_err("a submodule is no file").to_string();
        assert!(
            error.ends_with(ctrlgit_core::repo::NOT_A_FILE),
            "in process {in_process}: {error}"
        );
        let text = ctrlgit_core::read_file_raw_bytes(root, Some(&commit), "log.txt")
            .expect("a file that reads like a log");
        assert!(text.starts_with(b"commit "), "in process {in_process}");
    }
    inproc::set_enabled(true);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_pull_requests_proposal_follows_the_setting() {
    use ctrlgit_core::forge::{ForgeProvider, propose_pull_request};
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_inproc_pr_proposal_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "CtrlGit Test"]);
    git(
        &dir,
        &["config", "user.email", "ctrlgit-test@example.invalid"],
    );
    fs::create_dir_all(dir.join(".github/PULL_REQUEST_TEMPLATE")).unwrap();
    fs::write(dir.join(".github/pull_request_template.md"), "## What\n").unwrap();
    fs::write(dir.join(".github/PULL_REQUEST_TEMPLATE/bug.md"), "## Bug\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "templates"]);
    git(&dir, &["switch", "-q", "-c", "feature"]);
    fs::write(dir.join("a.txt"), "a\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "First"]);
    fs::write(dir.join("b.txt"), "b\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "Second"]);
    let root = dir.to_str().unwrap();
    let propose = || {
        propose_pull_request(
            root,
            ForgeProvider::GitHub,
            "main",
            "feature",
            "main",
            "feature",
        )
        .expect("a proposal")
    };

    inproc::set_enabled(true);
    clear_git_command_log();
    let in_process = propose();
    assert!(
        !ran(&["log"]) && !ran(&["ls-tree"]) && !ran(&["cat-file"]),
        "{:?} {:?}",
        get_git_command_log(),
        fallbacks()
    );
    inproc::set_enabled(false);
    clear_git_command_log();
    let with_git = propose();
    assert!(
        ran(&["log", "--encoding=UTF-8"]),
        "{:?}",
        get_git_command_log()
    );
    assert!(ran(&["ls-tree"]) && ran(&["cat-file", "--batch"]));
    inproc::set_enabled(true);
    assert_eq!(in_process.body, "## What");
    assert_eq!(in_process.templates.len(), 2);
    assert_eq!(with_git, in_process);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_submodule_check_before_a_push_follows_the_setting() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let area = std::env::temp_dir().join(format!(
        "ctrlgit_inproc_submodule_push_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&area);
    fs::create_dir_all(&area).expect("create area");
    let identity = |dir: &PathBuf| {
        git(dir, &["config", "user.name", "CtrlGit Test"]);
        git(
            dir,
            &["config", "user.email", "ctrlgit-test@example.invalid"],
        );
    };
    let seed = area.join("seed");
    fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    identity(&seed);
    fs::write(seed.join("lib.txt"), "v1\n").unwrap();
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-qm", "v1"]);
    git(&area, &["clone", "-q", "--bare", "seed", "lib.git"]);
    git(&area, &["init", "-q", "--bare", "-b", "main", "parent.git"]);
    let parent = area.join("parent");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    identity(&parent);
    git(&parent, &["remote", "add", "origin", "../parent.git"]);
    let lib = area.join("lib.git");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            lib.to_str().unwrap(),
            "lib",
        ],
    );
    git(&parent, &["commit", "-qm", "add lib"]);
    git(&parent, &["push", "-q", "-u", "origin", "main"]);
    let sub = parent.join("lib");
    identity(&sub);
    fs::write(sub.join("lib.txt"), "v2\n").unwrap();
    git(&sub, &["commit", "-qam", "v2"]);
    git(&parent, &["commit", "-qam", "lib at v2"]);
    let root = parent.to_str().unwrap();

    inproc::set_enabled(true);
    clear_git_command_log();
    let in_process = ctrlgit_core::ops::unpushed_submodules(root, None, None).unwrap();
    assert_eq!(in_process.len(), 1, "{in_process:?}");
    assert!(
        !ran(&["log", "--raw"]) && !ran(&["rev-list", "--all"]) && !ran(&["config"]),
        "{:?} {:?}",
        get_git_command_log(),
        fallbacks()
    );

    inproc::set_enabled(false);
    clear_git_command_log();
    let with_git = ctrlgit_core::ops::unpushed_submodules(root, None, None).unwrap();
    assert!(ran(&["log", "--raw"]) && ran(&["rev-list", "--all"]));
    inproc::set_enabled(true);
    assert_eq!(with_git, in_process);
    let _ = fs::remove_dir_all(&area);
}

/// The URL `.gitmodules` gives against the parent's `submodule.<name>.url` (a relative one taken
/// against the branch's remote): the same in process and with git, where it costs no `git`
/// beyond the one `git config` the submodules' settings were already read with.
#[test]
fn a_submodule_url_that_differs_is_found_alike_with_the_setting_off() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_inproc_submodule_url_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    fs::write(
        dir.join(".gitmodules"),
        "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib.git\n",
    )
    .unwrap();
    for (key, value) in [
        ("remote.origin.url", "https://host.invalid/o/app.git"),
        ("remote.fork.url", "https://host.invalid/f/app.git"),
        ("branch.main.remote", "fork"),
        ("submodule.lib.url", "https://host.invalid/o/lib.git"),
    ] {
        git(&dir, &["config", key, value]);
    }
    let root = dir.to_str().unwrap();
    // A name with a space (`git submodule add <url> "Third Party/x"`): read whole both ways.
    fs::write(
        dir.join(".gitmodules"),
        "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib.git\n\
         [submodule \"Third Party/x\"]\n\tpath = Third Party/x\n\turl = https://host.invalid/x.git\n",
    )
    .unwrap();
    git(
        &dir,
        &[
            "config",
            "submodule.Third Party/x.url",
            "https://host.invalid/old.git",
        ],
    );
    // Their gitlinks, staged as `git submodule add` leaves them: without one, an entry of
    // `.gitmodules` is no submodule, to git as to CtrlGit.
    for path in ["lib", "Third Party/x"] {
        git(
            &dir,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{},{path}", "1".repeat(40)),
            ],
        );
    }
    let drift = || {
        let mut submodules = detect_submodules(root);
        submodules.sort_by(|a, b| a.name.cmp(&b.name));
        submodules
            .into_iter()
            .map(|s| (s.name, s.url_drift))
            .collect::<Vec<_>>()
    };

    inproc::set_enabled(true);
    let in_process = drift();
    inproc::set_enabled(false);
    clear_git_command_log();
    let with_git = drift();
    let configs = get_git_command_log()
        .iter()
        .filter(|entry| {
            entry.command.contains(" config ") && !entry.command.contains(".gitmodules")
        })
        .count();
    inproc::set_enabled(true);
    let expected = ctrlgit_core::types::SubmoduleUrlDrift {
        // The branch follows `fork`: git takes the relative URL against it.
        declared: "https://host.invalid/f/lib.git".into(),
        configured: Some("https://host.invalid/o/lib.git".into()),
        remote: None,
    };
    let spaced = ctrlgit_core::types::SubmoduleUrlDrift {
        declared: "https://host.invalid/x.git".into(),
        configured: Some("https://host.invalid/old.git".into()),
        remote: None,
    };
    assert_eq!(
        in_process,
        vec![
            ("Third Party/x".to_string(), Some(spaced)),
            ("lib".to_string(), Some(expected)),
        ]
    );
    assert_eq!(with_git, in_process);
    assert_eq!(configs, 1, "{:?}", get_git_command_log());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_branch_rewritten_here_is_found_by_the_refresh_only_in_process() {
    // The toolbar's Force Push comes from an in-process read with no git counterpart: with the
    // setting off the refresh finds nothing and runs no git for it (a refused push still
    // explains itself with git).
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let area =
        std::env::temp_dir().join(format!("ctrlgit_inproc_rewritten_{}", std::process::id()));
    let _ = fs::remove_dir_all(&area);
    fs::create_dir_all(&area).expect("create area");
    git(&area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    git(
        &area,
        &[
            "clone",
            "-q",
            "-c",
            "core.autocrlf=false",
            "origin.git",
            "me",
        ],
    );
    let me = area.join("me");
    git(&me, &["config", "user.name", "CtrlGit Test"]);
    git(
        &me,
        &["config", "user.email", "ctrlgit-test@example.invalid"],
    );
    fs::write(me.join("f.txt"), "one\n").unwrap();
    git(&me, &["add", "-A"]);
    git(&me, &["commit", "-qm", "one"]);
    git(&me, &["push", "-q", "-u", "origin", "main"]);
    git(&me, &["commit", "-q", "--amend", "-m", "one, reworded"]);
    let root = me.to_str().unwrap();
    let state = || assemble_repo_state(root, 50, None, None, &CtrlGitConfig::default()).unwrap();

    inproc::set_enabled(true);
    assert!(state().rewritten_here.is_some());

    inproc::set_enabled(false);
    clear_git_command_log();
    assert!(state().rewritten_here.is_none());
    assert!(
        !ran(&["log", "-g"]) && !ran(&["rev-list", "--stdin"]),
        "{:?}",
        get_git_command_log()
    );

    inproc::set_enabled(true);
    let _ = fs::remove_dir_all(&area);
}

/// An embedded repository (a gitlink with no `.gitmodules`) at another commit is listed and
/// said to stay by a discard in both modes: with in-process reads off the discard asks `git
/// diff --raw` once, not `git ls-files` per batch of paths.
#[test]
fn an_embedded_repository_left_by_a_discard_is_named_in_both_modes() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ctrlgit_inproc_embedded_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("emb")).expect("create repository");
    let emb = dir.join("emb");
    for repo in [&dir, &emb] {
        git(repo, &["init", "-q", "-b", "main"]);
        git(repo, &["config", "user.name", "CtrlGit Test"]);
        git(
            repo,
            &["config", "user.email", "ctrlgit-test@example.invalid"],
        );
        git(repo, &["config", "commit.gpgsign", "false"]);
        // Git for Windows' system settings turn it on, which the discard reads: `a.txt` would
        // come back as `one\r\n`.
        git(repo, &["config", "core.autocrlf", "false"]);
    }
    git(&emb, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let recorded = git(&emb, &["rev-parse", "--short=7", "HEAD"]);
    fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "a.txt", "emb"]);
    git(&dir, &["commit", "-qm", "base"]);
    git(&emb, &["commit", "-q", "--allow-empty", "-m", "two"]);
    let root = dir.to_str().unwrap();
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        fs::write(dir.join("a.txt"), "changed\n").unwrap();
        assert_eq!(working_status(root).unwrap(), " M a.txt\0 M emb\0");
        clear_git_command_log();
        let said = ctrlgit_core::ops::discard_unstaged_files(
            root,
            &["a.txt".to_string(), "emb".to_string()],
        )
        .expect_err("said")
        .to_string();
        assert!(
            said.starts_with("Discarded the other changes")
                && said.contains("'emb' is an embedded repository")
                && said.contains(&format!("check out {recorded} in it")),
            "{in_process}: {said}"
        );
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
        // One `ls-files --stage`, the discard's own split of the paths (which tells the
        // gitlinks), never one more per batch to find the embedded repositories.
        let listings = get_git_command_log()
            .iter()
            .filter(|entry| entry.command.contains("ls-files"))
            .count();
        assert_eq!(listings, 1, "{:?}", get_git_command_log());
        assert!(ran(&["diff", "--raw"]), "{:?}", get_git_command_log());
    }
    inproc::set_enabled(true);
    let _ = fs::remove_dir_all(&dir);
}

/// Where a submodule is, ahead and behind the commit recorded: two git commands with in-process
/// reads off, none with them on, the same answer.
#[test]
fn submodule_status__the_position_of_a_submodule_follows_the_setting() {
    let _turn = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_inproc_submodule_position_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let sub = dir.join("lib");
    fs::create_dir_all(&sub).unwrap();
    for repo in [&dir, &sub] {
        git(repo, &["init", "-q", "-b", "main"]);
        git(repo, &["config", "user.name", "CtrlGit Test"]);
        git(
            repo,
            &["config", "user.email", "ctrlgit-test@example.invalid"],
        );
    }
    git(&sub, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let recorded = git(&sub, &["rev-parse", "HEAD"]);
    git(&sub, &["commit", "-q", "--allow-empty", "-m", "two"]);
    fs::write(
        dir.join(".gitmodules"),
        "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib.git\n",
    )
    .unwrap();
    git(&dir, &["add", ".gitmodules"]);
    let link = format!("160000,{},lib", recorded.trim());
    git(&dir, &["update-index", "--add", "--cacheinfo", &link]);
    git(&dir, &["commit", "-qm", "a submodule"]);
    let root = dir.to_str().unwrap();

    let mut read = Vec::new();
    for in_process in [true, false] {
        inproc::set_enabled(in_process);
        clear_git_command_log();
        let submodules = detect_submodules(root);
        assert_eq!(submodules.len(), 1);
        assert_eq!(
            (submodules[0].ahead, submodules[0].behind),
            (Some(1), Some(0))
        );
        for command in [["rev-parse", "--verify"], ["rev-list", "--left-right"]] {
            assert_eq!(ran(&command), !in_process, "{:?}", get_git_command_log());
        }
        read.push(format!("{submodules:?}"));
    }
    inproc::set_enabled(true);
    assert_eq!(read[0], read[1]);
    let _ = fs::remove_dir_all(&dir);
}
