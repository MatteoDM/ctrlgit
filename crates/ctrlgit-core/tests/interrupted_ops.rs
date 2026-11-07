//! Operations stopped midway (by a conflict, by CtrlGit closing while git ran, or left in another
//! worktree or submodule) and the ways back from them: skip, a stale lock file, the interactive
//! rebase's message files, and telling the parent repository about it.

use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::git::parse::detect_submodules;
use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseTarget, run_interactive_rebase,
};
use ctrlgit_core::ops::{
    abort_operation, cherry_pick_multiple, continue_operation, is_lock_file_error, rebase,
    remove_stale_lock_file, skip_operation, stage_all, stale_lock_file,
};
use ctrlgit_core::repo::assemble_repo_state;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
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
    let output = Command::new("git")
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
        stale_lock_file(root(&repo)).is_none(),
        "a fresh lock may belong to a running git"
    );
    let error = stage_all(root(&repo))
        .expect_err("the lock blocks staging")
        .to_string();
    assert!(is_lock_file_error(&error), "{error}");

    file.set_modified(SystemTime::now() - Duration::from_secs(120))
        .expect("age the lock");
    drop(file);
    let (found, age) = stale_lock_file(root(&repo)).expect("an old lock is stale");
    assert_eq!(found.file_name().unwrap(), "index.lock");
    assert!(age >= Duration::from_secs(60), "{age:?}");

    remove_stale_lock_file(root(&repo)).expect("remove the lock");
    assert!(!lock.exists());
    stage_all(root(&repo)).expect("staging works again");
    assert!(
        remove_stale_lock_file(root(&repo)).is_err(),
        "nothing left to remove"
    );
    assert!(!is_lock_file_error("fatal: not a git repository"));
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
    let pick = Command::new("git")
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
