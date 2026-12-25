//! Operations stopped midway (by a conflict, by CtrlGit closing while git ran, or left in another
//! worktree or submodule) and the ways back from them: skip, a stale lock file, the interactive
//! rebase's message files, and telling the parent repository about it.

mod common;

use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::git::parse::detect_submodules;
use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseTarget, run_interactive_rebase,
};
use ctrlgit_core::ops::{
    abort_operation, cherry_pick_multiple, continue_operation, is_lock_file_error,
    is_submodule_lock, rebase, remove_stale_lock_file, skip_operation, stage_all, stale_lock_file,
    update_submodules,
};
use ctrlgit_core::repo::assemble_repo_state;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root =
            std::env::temp_dir().join(format!("ctrlgit_{name}_{}_{}", std::process::id(), nonce));
        fs::create_dir_all(&root).expect("create test area");
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn repo(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(&path).expect("create repository directory");
        git(&path, &["init", "-q", "-b", "main"]);
        git(&path, &["config", "user.name", "CtrlGit Test"]);
        git(&path, &["config", "user.email", "ctrlgit@example.invalid"]);
        git(&path, &["config", "commit.gpgsign", "false"]);
        git(&path, &["config", "core.autocrlf", "false"]);
        path
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        if self.0.exists() {
            fs::remove_dir_all(&self.0).expect("remove test area");
        }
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
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn root(repo: &Path) -> &str {
    repo.to_str().expect("UTF-8 temporary repository path")
}

fn commit_file(repo: &Path, path: &str, content: &str, message: &str) -> String {
    fs::write(repo.join(path), content).expect("write commit file");
    git(repo, &["add", "--", path]);
    git(repo, &["commit", "-qm", message]);
    git(repo, &["rev-parse", "HEAD"])
}

/// `topic` changes `f.txt` (conflicting with `main`) then adds `g.txt`; `main` is checked out.
fn diverged(repo: &Path) -> (String, String) {
    commit_file(repo, "f.txt", "base\n", "base");
    git(repo, &["checkout", "-qb", "topic"]);
    let conflicting = commit_file(repo, "f.txt", "topic\n", "topic change");
    let clean = commit_file(repo, "g.txt", "new\n", "add g");
    git(repo, &["checkout", "-q", "main"]);
    commit_file(repo, "f.txt", "main\n", "main change");
    (conflicting, clean)
}

fn subjects(repo: &Path, count: usize) -> String {
    git(repo, &["log", &format!("-{count}"), "--format=%s"])
}

#[test]
fn a_cherry_pick_emptied_by_its_resolution_is_skipped_and_the_rest_applied() {
    let area = TestArea::new("skip_cherry_pick");
    let repo = area.repo("repo");
    let (conflicting, clean) = diverged(&repo);
    assert!(cherry_pick_multiple(root(&repo), &[conflicting, clean]).is_err());

    // Keep main's line: nothing of the picked commit is left.
    fs::write(repo.join("f.txt"), "main\n").unwrap();
    git(&repo, &["add", "f.txt"]);
    let error = continue_operation(root(&repo), "cherry-pick", None).expect_err("an empty pick");
    assert!(error.to_string().contains("is now empty"), "{error}");

    skip_operation(root(&repo), "cherry-pick").expect("skip the empty commit");
    assert!(!repo.join(".git/CHERRY_PICK_HEAD").exists());
    assert!(!repo.join(".git/sequencer").exists());
    assert_eq!(subjects(&repo, 2), "add g\nmain change");
}

#[test]
fn skipping_drops_the_conflicting_commit_of_a_rebase_and_refuses_a_merge() {
    let area = TestArea::new("skip_rebase");
    let repo = area.repo("repo");
    diverged(&repo);
    git(&repo, &["checkout", "-q", "topic"]);
    assert!(rebase(root(&repo), "main", None).is_err());

    skip_operation(root(&repo), "rebase").expect("skip the conflicting commit");
    assert!(!repo.join(".git/rebase-merge").exists());
    assert_eq!(git(&repo, &["symbolic-ref", "--short", "HEAD"]), "topic");
    assert_eq!(subjects(&repo, 2), "add g\nmain change");

    let error = skip_operation(root(&repo), "merge").expect_err("a merge has nothing to skip");
    assert!(error.to_string().contains("no commit to skip"), "{error}");
}

#[test]
fn a_lock_file_is_stale_only_once_old_and_is_removed_on_request() {
    let area = TestArea::new("stale_lock");
    let repo = area.repo("repo");
    commit_file(&repo, "f.txt", "base\n", "base");
    fs::write(repo.join("f.txt"), "edited\n").unwrap();

    let lock = repo.join(".git/index.lock");
    let file = fs::File::create(&lock).expect("leave a lock file");
    assert!(
        stale_lock_file(root(&repo), "").is_none(),
        "a fresh lock may belong to a running git"
    );
    let error = stage_all(root(&repo))
        .expect_err("the lock blocks staging")
        .to_string();
    assert!(is_lock_file_error(&error), "{error}");

    file.set_modified(SystemTime::now() - Duration::from_secs(120))
        .expect("age the lock");
    drop(file);
    let (found, age) = stale_lock_file(root(&repo), &error).expect("an old lock is stale");
    assert_eq!(found.file_name().unwrap(), "index.lock");
    assert!(age >= Duration::from_secs(60), "{age:?}");

    remove_stale_lock_file(root(&repo), &found).expect("remove the lock");
    assert!(!lock.exists());
    stage_all(root(&repo)).expect("staging works again");
    assert!(
        remove_stale_lock_file(root(&repo), &found).is_err(),
        "nothing left to remove"
    );
    assert!(!is_lock_file_error("fatal: not a git repository"));
}

/// The lock of `CHERRY_PICK_HEAD` a cancelled cherry-pick left: git refused every checkout over it, and
/// nothing offered to remove it.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_stale_lock_file__the_lock_of_a_cherry_picks_own_ref_is_offered() {
    let area = TestArea::new("stale_ref_lock");
    let repo = area.repo("repo");
    commit_file(&repo, "f.txt", "base\n", "base");
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "f.txt", "side\n", "side");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "f.txt", "main\n", "main");
    let lock = repo.join(".git/CHERRY_PICK_HEAD.lock");
    let file = fs::File::create(&lock).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(120))
        .unwrap();
    drop(file);
    let error = ctrlgit_core::ops::cherry_pick(root(&repo), "side")
        .expect_err("git cannot write CHERRY_PICK_HEAD")
        .to_string();
    eprintln!("{error}");
    let (found, _) = stale_lock_file(root(&repo), &error).expect("offered");
    remove_stale_lock_file(root(&repo), &found).unwrap();
    assert!(!lock.exists());
}

/// A lock file a git stopped `age` ago left at `lock`.
fn leave_lock(lock: &Path, age: Duration) {
    let file = fs::File::create(lock).expect("leave a lock file");
    file.set_modified(SystemTime::now() - age)
        .expect("age the lock");
}

/// Adds the repository `library` as the submodule at `path` of `repo`, and commits it.
fn add_submodule(repo: &Path, library: &Path, path: &str) {
    git(
        repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            root(library),
            path,
        ],
    );
    git(repo, &["commit", "-qm", "a submodule"]);
}

/// A `git submodule update` stopped by force can leave the `index.lock` of the submodule's
/// clone, where only the repository's own Git directory was looked at: the offer the message
/// promised came only with the submodule open in a tab of its own (roadmap of the 0.35, 2b).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_stale_lock_file__a_submodules_lock_is_the_one_the_error_names() {
    // A `'` in the path, as git's message quotes it.
    let area = TestArea::new("stale_lock_o'brien");
    let library = area.repo("library");
    let first = commit_file(&library, "f.txt", "one\n", "one");
    commit_file(&library, "f.txt", "two\n", "two");
    let repo = area.repo("repo");
    commit_file(&repo, "f.txt", "base\n", "base");
    add_submodule(&repo, &library, "deps/lib");
    git(&repo.join("deps/lib"), &["checkout", "-q", &first]);
    let lock = repo.join(".git/modules/deps/lib/index.lock");
    leave_lock(&lock, Duration::from_secs(1));

    let update = || update_submodules(root(&repo), Some(&["deps/lib".to_string()]), false);
    let error = update().expect_err("the lock stops it").to_string();
    assert!(is_lock_file_error(&error), "{error}");
    assert!(
        stale_lock_file(root(&repo), &error).is_none(),
        "a fresh one may be a running git's"
    );
    leave_lock(&lock, Duration::from_secs(120));
    let (found, _) = stale_lock_file(root(&repo), &error).expect("the submodule's lock");
    assert_eq!(
        found.canonicalize().unwrap(),
        lock.canonicalize().unwrap(),
        "{error}"
    );
    assert!(is_submodule_lock(root(&repo), &found));
    assert!(!is_submodule_lock(
        root(&repo),
        &repo.join(".git/index.lock")
    ));

    remove_stale_lock_file(root(&repo), &found).expect("remove it");
    assert!(!lock.exists());
    update().expect("the update runs again");
}

/// Nested submodules, one that keeps its Git directory in its folder (added where a repository
/// already was), and an update of all of them stopped by two locks, one of them fresh.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_stale_lock_file__nested_submodules_and_ones_with_their_own_git_folder_count() {
    let area = TestArea::new("stale_lock_nested");
    let library = area.repo("library");
    commit_file(&library, "f.txt", "one\n", "one");
    let repo = area.repo("repo");
    commit_file(&repo, "f.txt", "base\n", "base");
    // Its own `.git` folder, with a submodule of its own cloned in it.
    let own = area.repo("repo/deps/own");
    commit_file(&own, "f.txt", "own\n", "own");
    add_submodule(&own, &library, "inner");
    git(&own, &["remote", "add", "origin", root(&library)]);
    add_submodule(&repo, &library, "deps/own");
    // A clone under `modules/`, with one under it.
    let middle = area.repo("middle");
    commit_file(&middle, "f.txt", "middle\n", "middle");
    add_submodule(&middle, &library, "inner");
    add_submodule(&repo, &middle, "mid/dle");
    git(
        &repo.join("mid/dle"),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "update",
            "-q",
            "--init",
        ],
    );

    let said = |lock: &Path| {
        format!(
            "fatal: Unable to create '{}': File exists.\n",
            lock.display()
        )
    };
    for lock in [
        "deps/own/.git/index.lock",
        "deps/own/.git/modules/inner/index.lock",
        ".git/modules/mid/dle/HEAD.lock",
        ".git/modules/mid/dle/modules/inner/index.lock",
    ] {
        let lock = repo.join(lock);
        leave_lock(&lock, Duration::from_secs(120));
        let (found, _) = stale_lock_file(root(&repo), &said(&lock))
            .unwrap_or_else(|| panic!("{} not found", lock.display()));
        assert_eq!(found.canonicalize().unwrap(), lock.canonicalize().unwrap());
    }
    let (fresh, old) = (
        repo.join("deps/own/.git/index.lock"),
        repo.join(".git/modules/mid/dle/HEAD.lock"),
    );
    leave_lock(&fresh, Duration::from_secs(1));
    let (found, _) = stale_lock_file(root(&repo), &(said(&fresh) + &said(&old))).unwrap();
    assert_eq!(found.canonicalize().unwrap(), old.canonicalize().unwrap());
}

/// Only a lock a command in the repository may take: an error can name another one (a hook that
/// runs git elsewhere), and removing it would be removing another program's.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_stale_lock_file__a_lock_of_another_repository_or_worktree_is_never_offered() {
    let area = TestArea::new("stale_lock_elsewhere");
    let repo = area.repo("repo");
    commit_file(&repo, "f.txt", "base\n", "base");
    let other = area.repo("other");
    commit_file(&other, "o.txt", "other\n", "other");
    // One in the repository's folder too, where a worktree's Git directory is under `.git`.
    git(&repo, &["worktree", "add", "-q", "inside", "-b", "inside"]);
    add_submodule(&repo, &other, "lib");
    git(
        &repo.join("lib"),
        &["worktree", "add", "-q", "../../lib-wt", "-b", "wt"],
    );
    // A clone in the folder that is no submodule, and a tool's own file.
    git(&repo, &["clone", "-q", root(&other), "nested"]);
    fs::create_dir_all(repo.join("cache")).unwrap();
    fs::create_dir_all(repo.join(".git/modules/lib/refs/heads/feature")).unwrap();
    let old = Duration::from_secs(120);
    for lock in [
        other.join(".git/index.lock"),
        repo.join(".git/worktrees/inside/index.lock"),
        repo.join(".git/config.lock"),
        repo.join(".git/modules/lib/worktrees/lib-wt/index.lock"),
        repo.join(".git/modules/lib/refs/heads/feature/index.lock"),
        repo.join("nested/.git/index.lock"),
        repo.join("cache/index.lock"),
    ] {
        leave_lock(&lock, old);
        let error = format!("fatal: Unable to create '{}': File exists.", lock.display());
        assert!(
            stale_lock_file(root(&repo), &error).is_none(),
            "{}",
            lock.display()
        );
        assert!(remove_stale_lock_file(root(&repo), &lock).is_err());
        assert!(lock.exists());
    }
    // From the worktree it is its own.
    let inside = repo.join("inside");
    let (found, _) = stale_lock_file(root(&inside), "").expect("the worktree's own lock");
    assert!(!is_submodule_lock(root(&inside), &found));
}

fn reword(hash: &str) -> PlanStep {
    PlanStep {
        hash: hash.to_string(),
        action: RebaseAction::Reword,
        message: Some("reworded".to_string()),
        exec: None,
    }
}

#[test]
fn the_message_files_of_an_interactive_rebase_go_once_it_is_over() {
    let area = TestArea::new("rebase_work_dir");
    let repo = area.repo("repo");
    let (conflicting, _) = diverged(&repo);
    let work_dir = repo.join(".git/ctrlgit-rebase");

    // Aborted.
    assert!(
        run_interactive_rebase(
            root(&repo),
            &RebaseTarget::OntoHead,
            &[reword(&conflicting)]
        )
        .is_err()
    );
    assert!(
        work_dir.is_dir(),
        "kept while the rebase is stopped: its exec lines read them"
    );
    abort_operation(root(&repo), "rebase").expect("abort");
    assert!(!work_dir.exists());

    // Finished after resolving.
    assert!(
        run_interactive_rebase(
            root(&repo),
            &RebaseTarget::OntoHead,
            &[reword(&conflicting)]
        )
        .is_err()
    );
    fs::write(repo.join("f.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "f.txt"]);
    continue_operation(root(&repo), "rebase", None).expect("continue");
    assert_eq!(subjects(&repo, 1), "reworded");
    assert!(!work_dir.exists());
}

#[test]
fn an_operation_inside_a_submodule_or_another_worktree_is_reported() {
    let area = TestArea::new("nested_operations");

    // A submodule stopped at a cherry-pick conflict, HEAD unmoved.
    let source = area.repo("source");
    let (conflicting, _) = diverged(&source);
    let parent = area.repo("parent");
    commit_file(&parent, "readme.txt", "parent\n", "parent base");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            root(&source),
            "deps/source",
        ],
    );
    git(&parent, &["commit", "-qm", "add submodule"]);
    let submodule = parent.join("deps/source");
    git(&submodule, &["config", "user.name", "CtrlGit Test"]);
    git(
        &submodule,
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    let pick = common::git()
        .args(["cherry-pick", &conflicting])
        .current_dir(&submodule)
        .output()
        .expect("start the cherry-pick");
    assert!(!pick.status.success(), "the cherry-pick conflicts");
    let found = detect_submodules(root(&parent));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].operation.as_deref(), Some("cherry-pick"));

    // A linked worktree stopped in a rebase.
    let worktree = area.path().join("topic-worktree");
    git(
        &source,
        &["worktree", "add", "-q", root(&worktree), "topic"],
    );
    assert!(rebase(root(&worktree), "main", None).is_err());
    let state = assemble_repo_state(root(&source), 1, None, None, &CtrlGitConfig::default())
        .expect("read the main worktree");
    assert_eq!(
        state.operation, None,
        "the main worktree itself is not rebasing"
    );
    let linked = state
        .worktrees
        .iter()
        .find(|w| !w.current)
        .expect("the linked worktree is listed");
    assert_eq!(linked.operation.as_deref(), Some("rebase"));
    abort_operation(root(&worktree), "rebase").expect("abort");
}
