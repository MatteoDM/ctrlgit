//! A `.gitmodules` entry is a submodule only with a gitlink, as git takes it: a section left in
//! `.gitmodules` after a commit removed the gitlink (`git rm --cached`, a merge that dropped
//! it) is not listed by `git submodule status`, and `git submodule update -- <path>` fails on
//! it ("pathspec did not match any file(s) known to git"). CtrlGit listed it as not
//! initialized, and *Update* failed. Kept: a gitlink in `HEAD`, one staged (a
//! submodule added and not committed yet), one in conflict. Every case with the reads in process
//! and through git (the switch is one for the process: the tests take turns).

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::git::parse::{detect_submodules, parse_status, read_submodules};
use ctrlgit_core::ops::update_submodules;
use ctrlgit_core::repo::{RefreshOutcome, refresh_repo_state};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);
static INPROC: Mutex<()> = Mutex::new(());

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_orphan_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn repo(area: &Area, name: &str) -> PathBuf {
    let repo = area.0.join(name);
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    git(&repo, &["config", "protocol.file.allow", "always"]);
    repo
}

fn commit_file(repo: &Path, path: &str, content: &str) {
    std::fs::write(repo.join(path), content).unwrap();
    git(repo, &["add", path]);
    git(repo, &["commit", "-qm", path]);
}

fn root(path: &Path) -> &str {
    path.to_str().expect("UTF-8 temp path")
}

/// The paths of the submodules CtrlGit lists, both ways it reads them.
fn listed(repo: &Path) -> Vec<String> {
    let mut detected: Vec<String> = detect_submodules(root(repo))
        .into_iter()
        .map(|s| s.path)
        .collect();
    detected.sort();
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
    let mut read: Vec<String> = read_submodules(root(repo), &parse_status(&status), false, None)
        .into_iter()
        .map(|s| s.path)
        .collect();
    read.sort();
    assert_eq!(
        detected, read,
        "detect_submodules and read_submodules agree"
    );
    detected
}

/// *Update* on each row the sidebar shows, as its menu runs it (`git submodule update --init
/// --recursive -- :(literal)<path>`): on the orphan it failed with "did not match any file(s)
/// known to git".
fn updates_each_listed(repo: &Path) {
    for path in listed(repo) {
        update_submodules(root(repo), Some(std::slice::from_ref(&path)), true)
            .unwrap_or_else(|e| panic!("Update of '{path}': {e}"));
    }
}

/// Runs `test` with the reads in process and through git.
fn both_ways(test: impl Fn()) {
    let _turn = INPROC
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for inproc in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        test();
    }
    ctrlgit_core::git::inproc::set_enabled(true);
}

/// A library repository with one commit.
fn library(area: &Area, name: &str) -> PathBuf {
    let lib = repo(area, name);
    commit_file(&lib, "lib.txt", "lib\n");
    lib
}

/// The `.gitmodules` section of a submodule whose gitlink a commit removed, with no folder and
/// no `.git/modules` left: the shape seen in a real repository.
const ORPHAN: &str = "[submodule \"Submodules/GSL\"]\n\tpath = Submodules/GSL\n\turl = https://github.com/microsoft/GSL.git\n";

#[test]
fn a_gitmodules_entry_with_no_gitlink_is_no_submodule() {
    both_ways(|| {
        let area = Area::new("alone");
        let top = repo(&area, "top");
        commit_file(&top, "a.txt", "a\n");
        commit_file(&top, ".gitmodules", ORPHAN);
        assert_eq!(git(&top, &["submodule", "status"]), "", "git lists none");

        assert_eq!(listed(&top), Vec::<String>::new());
        updates_each_listed(&top);
    });
}

#[test]
fn beside_a_real_submodule_only_the_real_one_is_listed() {
    both_ways(|| {
        let area = Area::new("beside");
        let lib = library(&area, "lib");
        let top = repo(&area, "top");
        commit_file(&top, "a.txt", "a\n");
        git(&top, &["submodule", "add", "-q", root(&lib), "deps/lib"]);
        let mut gitmodules = std::fs::read_to_string(top.join(".gitmodules")).unwrap();
        gitmodules.push_str(ORPHAN);
        std::fs::write(top.join(".gitmodules"), gitmodules).unwrap();
        git(&top, &["add", ".gitmodules"]);
        git(&top, &["commit", "-qm", "lib, and a section left behind"]);

        assert_eq!(listed(&top), ["deps/lib"]);
        updates_each_listed(&top);
    });
}

/// The orphan made by hand as it happens: a submodule committed, then its gitlink removed and
/// committed with `.gitmodules` left as it was.
#[test]
fn a_submodule_whose_gitlink_a_commit_removed_is_no_longer_listed() {
    both_ways(|| {
        let area = Area::new("removed");
        let lib = library(&area, "lib");
        let top = repo(&area, "top");
        commit_file(&top, "a.txt", "a\n");
        git(&top, &["submodule", "add", "-q", root(&lib), "deps/lib"]);
        git(&top, &["commit", "-qm", "add lib"]);
        assert_eq!(listed(&top), ["deps/lib"]);

        git(&top, &["rm", "-q", "--cached", "deps/lib"]);
        git(&top, &["commit", "-qm", "drop the gitlink"]);
        assert_eq!(git(&top, &["submodule", "status"]), "", "git lists none");
        assert_eq!(listed(&top), Vec::<String>::new());
    });
}

/// Still listed: a submodule added and not committed yet (its gitlink only staged), also in a
/// repository with no commit yet, and one recorded in `HEAD` but not checked out.
#[test]
fn a_submodule_added_and_not_committed_and_one_not_checked_out_stay_listed() {
    both_ways(|| {
        let area = Area::new("kept");
        let lib = library(&area, "lib");
        let top = repo(&area, "top");
        commit_file(&top, "a.txt", "a\n");
        git(&top, &["submodule", "add", "-q", root(&lib), "deps/lib"]);
        assert_eq!(listed(&top), ["deps/lib"], "added, not committed");

        let unborn = repo(&area, "unborn");
        git(&unborn, &["submodule", "add", "-q", root(&lib), "deps/lib"]);
        assert_eq!(
            listed(&unborn),
            ["deps/lib"],
            "added before the first commit"
        );

        git(&top, &["commit", "-qm", "add lib"]);
        let clone = area.0.join("clone");
        git(&area.0, &["clone", "-q", root(&top), root(&clone)]);
        let subs = detect_submodules(root(&clone));
        assert_eq!(subs.len(), 1, "{subs:?}");
        assert!(!subs[0].initialized, "recorded, not checked out");
    });
}

/// Still listed: a submodule in conflict (both sides moved its gitlink).
#[test]
fn a_submodule_in_conflict_stays_listed() {
    both_ways(|| {
        let area = Area::new("conflict");
        let lib = library(&area, "lib");
        let lib_first = git(&lib, &["rev-parse", "HEAD"]).trim().to_string();
        commit_file(&lib, "lib.txt", "lib 2\n");
        let top = repo(&area, "top");
        commit_file(&top, "a.txt", "a\n");
        git(&top, &["submodule", "add", "-q", root(&lib), "deps/lib"]);
        git(&top, &["commit", "-qm", "add lib"]);

        // Both sides move the gitlink to a different commit: a conflict on it.
        git(&top, &["checkout", "-q", "-b", "other"]);
        git(
            &top,
            &[
                "update-index",
                "--cacheinfo",
                &format!("160000,{lib_first},deps/lib"),
            ],
        );
        git(&top, &["commit", "-qm", "other moves lib"]);
        git(&top, &["checkout", "-q", "main"]);
        let third = {
            commit_file(&lib, "lib.txt", "lib 3\n");
            git(&lib, &["rev-parse", "HEAD"]).trim().to_string()
        };
        git(
            &top,
            &[
                "update-index",
                "--cacheinfo",
                &format!("160000,{third},deps/lib"),
            ],
        );
        git(&top, &["commit", "-qm", "main moves lib"]);
        let merge = common::git()
            .args(["merge", "-q", "other"])
            .current_dir(&top)
            .output()
            .unwrap();
        assert!(!merge.status.success(), "the merge stops on the gitlink");
        assert!(git(&top, &["ls-files", "-u"]).contains("deps/lib"));
        assert_eq!(listed(&top), ["deps/lib"], "in conflict");
        git(&top, &["merge", "--abort"]);
    });
}

/// The orphan's gitlink staged again from a terminal (`git add` of the folder `git rm --cached`
/// left), `HEAD` and `.gitmodules` unchanged: the next tick of the refresh lists the submodule
/// again, without waiting for a full refresh (counter-review: the refresh watched only the
/// listed submodules' rows, so the orphan's new row went unseen).
#[test]
fn a_gitlink_staged_again_is_seen_by_the_next_tick() {
    both_ways(|| {
        let area = Area::new("restage");
        let lib = library(&area, "lib");
        let top = repo(&area, "top");
        commit_file(&top, "a.txt", "a\n");
        git(&top, &["submodule", "add", "-q", root(&lib), "deps/lib"]);
        git(&top, &["commit", "-qm", "add lib"]);
        git(&top, &["rm", "-q", "--cached", "deps/lib"]);
        git(&top, &["commit", "-qm", "drop the gitlink"]);
        let config = AppConfig::default();
        let (outcome, cursor) =
            refresh_repo_state(root(&top), 50, None, None, &config, None).expect("refresh");
        let RefreshOutcome::Full(state) = outcome else {
            panic!("a first refresh reads everything");
        };
        assert!(state.submodules.is_empty(), "{:?}", state.submodules);

        git(&top, &["add", "deps/lib"]);
        let (outcome, _) = refresh_repo_state(root(&top), 50, None, None, &config, Some(&cursor))
            .expect("refresh");
        let submodules = match outcome {
            RefreshOutcome::Full(state) => Some(state.submodules),
            RefreshOutcome::Working(snapshot) => snapshot.submodules,
            RefreshOutcome::Unchanged | RefreshOutcome::NotTrusted(_) => None,
        };
        let paths: Option<Vec<String>> =
            submodules.map(|list| list.into_iter().map(|s| s.path).collect());
        assert_eq!(paths, Some(vec!["deps/lib".to_string()]));
    });
}

/// The gitlink taken out of the index only (`git rm --cached`, not committed yet: `HEAD` still
/// records it, `.gitmodules` keeps its section): git looks at the index, so `git submodule
/// status` lists nothing and `git submodule update -- <path>` fails; CtrlGit listed it (the `HEAD`
/// gitlink counted) and its *Update* failed (code review 2026-12-01b, M1). Staged again, it is
/// listed again.
#[test]
fn a_gitlink_taken_out_of_the_index_only_is_no_longer_listed() {
    both_ways(|| {
        let area = Area::new("rm_cached_only");
        let lib = library(&area, "lib");
        let top = repo(&area, "top");
        commit_file(&top, "a.txt", "a\n");
        git(&top, &["submodule", "add", "-q", root(&lib), "deps/lib"]);
        git(&top, &["commit", "-qm", "add lib"]);

        git(&top, &["rm", "-q", "--cached", "deps/lib"]);
        assert_eq!(git(&top, &["submodule", "status"]), "", "git lists none");
        assert_eq!(listed(&top), Vec::<String>::new());
        updates_each_listed(&top);

        git(&top, &["add", "deps/lib"]);
        assert_eq!(listed(&top), ["deps/lib"]);
        updates_each_listed(&top);
    });
}

/// 700 submodules staged at once (after `git submodule update --remote` and `git add` of all of
/// them): every refresh read their staged gitlinks with one `ls-files` naming each, 43 000
/// characters, which cannot start on Windows (32 767), and the submodules were then all kept
/// as if no gitlink had been read. Now in runs that fit.
#[test]
fn seven_hundred_staged_submodules_are_read_with_short_command_lines() {
    both_ways(|| {
        let area = Area::new("many_staged");
        let repo = repo(&area, "parent");
        commit_file(&repo, "README.md", "parent\n");
        let commit = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        let paths: Vec<String> = (0..700)
            .map(|n| format!("third_party/vendored-library-number-{n:04}"))
            .collect();
        let mut gitmodules = String::new();
        let mut index = String::new();
        for path in &paths {
            gitmodules.push_str(&format!(
                "[submodule \"{path}\"]\n\tpath = {path}\n\turl = ./{path}\n"
            ));
            index.push_str(&format!("160000 {commit} 0\t{path}\n"));
        }
        std::fs::write(repo.join(".gitmodules"), gitmodules).unwrap();
        git(&repo, &["add", ".gitmodules"]);
        let mut child = common::git()
            .args(["update-index", "--index-info"])
            .current_dir(&repo)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("run git update-index");
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), index.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());

        let since = ctrlgit_core::get_git_command_log()
            .last()
            .map_or(0, |entry| entry.id + 1);
        assert_eq!(listed(&repo).len(), 700);
        let longest = ctrlgit_core::get_git_command_log()
            .into_iter()
            .filter(|entry| entry.id >= since && entry.repo_path == root(&repo))
            .map(|entry| entry.command.len())
            .max()
            .unwrap_or(0);
        assert!(longest < 24_000, "a command line of {longest} characters");
    });
}
