mod common;

use ctrlgit_core::bisect::{
    BisectMark, BisectPhase, BisectVerdict, bisect_mark, bisect_reset, bisect_start, bisect_view,
};
use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, apply_autosquash, branch_rebase_plan,
    cherry_pick_plan, run_interactive_rebase, validate_rebase_steps,
};
use ctrlgit_core::ops::{
    CLONE_CANCELLED, SelectedPatchMode, build_hunk_patch, checkout, cherry_pick,
    cherry_pick_multiple, clone_progress_percent, clone_repository, clone_repository_with_progress,
    commit_changes, create_branch, create_tag, delete_branch, delete_remote_branch,
    delete_remote_tag, delete_tag, discard_all, discard_files, discard_hunk,
    discard_selected_patch, discard_unstaged_changes, discard_unstaged_files,
    extract_repo_name_from_url, fast_forward, fetch, get_blame, get_commit_diff, get_compare_diff,
    get_compare_file_diff, get_compare_files, get_conflict_versions, get_file_blame,
    get_file_content, get_file_diff, get_merge_side_labels, get_repo_files,
    get_unresolved_conflict_paths, hard_reset, mark_conflicts_resolved, merge, push_tag, rebase,
    rebase_abort, rebase_continue, rename_branch, reset, revert, revert_multiple, reword_commit,
    search_commits, stage_all, stage_files, stage_hunk, stage_selected_patch, stash_apply,
    stash_branch, stash_clear, stash_drop, stash_pop, stash_push, stash_push_with_options, undo,
    unstage_all, unstage_files, unstage_hunk, unstage_selected_patch, update_submodules,
    worktree_add, worktree_lock, worktree_prune, worktree_remove, worktree_unlock,
};
use ctrlgit_core::repo::assemble_repo_state;
use ctrlgit_core::{DiffSource, git_exec};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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
        git(&path, &["config", "user.name", "CtrlGit E2E"]);
        git(
            &path,
            &["config", "user.email", "ctrlgit-e2e@example.invalid"],
        );
        git(&path, &["config", "commit.gpgsign", "false"]);
        git(&path, &["config", "core.editor", "true"]);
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

fn git_output(root: &Path, args: &[&str]) -> Output {
    common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git")
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = git_output(root, args);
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
    let file = repo.join(path);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).expect("create file parent");
    }
    fs::write(&file, content).expect("write commit file");
    git(repo, &["add", "--", path]);
    git(repo, &["commit", "-qm", message]);
    git(repo, &["rev-parse", "HEAD"])
}

fn status(repo: &Path) -> String {
    git(repo, &["status", "--porcelain"])
}

#[test]
fn branch_tag_remote_and_pull_workflows_use_local_remotes() {
    let area = TestArea::new("remote_workflows");
    let local = area.repo("local");
    let bare = area.path().join("origin.git");
    git(
        area.path(),
        &[
            "init",
            "--bare",
            "-q",
            "--initial-branch=main",
            bare.to_str().unwrap(),
        ],
    );
    let base = commit_file(&local, "tracked.txt", "base\n", "base");
    git(
        &local,
        &[
            "remote",
            "add",
            "origin",
            bare.to_str().expect("UTF-8 bare remote path"),
        ],
    );
    git_exec(root(&local), &["push", "--set-upstream", "origin", "main"])
        .expect("seed local bare remote");

    create_branch(root(&local), "feature/not-checked-out", &base, false)
        .expect("create branch without checkout");
    assert!(
        git(
            &local,
            &["show-ref", "--verify", "refs/heads/feature/not-checked-out"]
        )
        .contains("feature/not-checked-out")
    );
    create_branch(root(&local), "feature/push", "main", true).expect("create and checkout branch");
    let feature = commit_file(&local, "feature.txt", "feature\n", "feature");
    checkout(root(&local), "main").expect("return to main");
    fast_forward(root(&local), &feature).expect("fast-forward to feature");
    assert_eq!(git(&local, &["rev-parse", "HEAD"]), feature);
    ctrlgit_core::ops::push(root(&local), None).expect("publish fast-forwarded main");

    create_branch(root(&local), "rename-me", "HEAD", false).expect("create branch to rename");
    rename_branch(root(&local), "rename-me", "renamed").expect("rename branch");
    delete_branch(root(&local), "renamed", false).expect("delete merged branch");

    create_tag(root(&local), "lightweight", "HEAD", None, false).expect("create lightweight tag");
    create_tag(
        root(&local),
        "annotated",
        "HEAD",
        Some("annotated test tag"),
        false,
    )
    .expect("create annotated tag");
    push_tag(root(&local), "lightweight").expect("push tag to local remote");
    delete_remote_tag(root(&local), "origin", "lightweight").expect("delete remote tag");
    delete_tag(root(&local), "lightweight").expect("delete local lightweight tag");
    delete_tag(root(&local), "annotated").expect("delete local annotated tag");
    assert!(!git(&local, &["tag", "--list"]).contains("annotated"));

    create_branch(root(&local), "remote-delete", "HEAD", true).expect("create remote branch");
    git_exec(
        root(&local),
        &["push", "--set-upstream", "origin", "remote-delete"],
    )
    .expect("publish remote branch");
    checkout(root(&local), "main").expect("checkout main before deleting remote");
    delete_remote_branch(root(&local), "refs/remotes/origin/remote-delete")
        .expect("delete remote branch");
    assert!(git(&local, &["ls-remote", "--heads", "origin", "remote-delete"]).is_empty());

    let clone_dir = area.path().join("remote-writer");
    git_exec(
        area.path(),
        &["clone", bare.to_str().unwrap(), clone_dir.to_str().unwrap()],
    )
    .expect("clone bare remote for incoming change");
    git(&clone_dir, &["config", "user.name", "Remote Writer"]);
    git(
        &clone_dir,
        &["config", "user.email", "remote@example.invalid"],
    );
    commit_file(&clone_dir, "remote.txt", "remote change\n", "remote update");
    git_exec(root(&clone_dir), &["push"]).expect("push remote update");
    fetch(root(&local), true).expect("fetch local remote");
    use ctrlgit_core::ops::PullMode;
    for mode in [
        PullMode::GitConfig,
        PullMode::Merge,
        PullMode::Rebase,
        PullMode::FastForwardOnly,
    ] {
        for autostash in [false, true] {
            let options = ctrlgit_core::ops::PullOptions {
                autostash,
                prune: true,
            };
            ctrlgit_core::ops::pull(root(&local), mode, options)
                .expect("pull without additional changes");
        }
    }
    assert_eq!(
        fs::read_to_string(local.join("remote.txt")).expect("read pulled file"),
        "remote change\n"
    );
    commit_file(&local, "local.txt", "local update\n", "local update");
    ctrlgit_core::ops::push(root(&local), Some("forceWithLease"))
        .expect("push with force-with-lease");
    ctrlgit_core::ops::push(root(&local), Some("force")).expect("force push current branch");
}

#[test]
fn working_tree_diff_patch_and_commit_workflows() {
    let area = TestArea::new("working_tree");
    let repo = area.repo("repo");
    let root = root(&repo);
    commit_file(&repo, "tracked.txt", "one\nkeep\nthree\n", "base");

    fs::write(repo.join("tracked.txt"), "ONE\nkeep\nTHREE\n").expect("modify tracked file");
    fs::write(repo.join("untracked.txt"), "new file\n").expect("create untracked file");
    stage_files(root, &["tracked.txt".to_string()]).expect("stage selected file");
    let staged =
        get_file_diff(root, &DiffSource::Staged, "tracked.txt", "M").expect("read staged diff");
    assert!(staged.contains("+ONE"));
    assert!(staged.contains("+THREE"));
    unstage_files(root, &["tracked.txt".to_string()]).expect("unstage selected file");
    assert!(
        get_file_diff(root, &DiffSource::Unstaged, "tracked.txt", "M")
            .expect("read unstaged diff")
            .contains("+ONE")
    );

    let unstaged = get_file_diff(root, &DiffSource::Unstaged, "tracked.txt", "M")
        .expect("prepare patch operations");
    stage_hunk(root, &unstaged).expect("stage hunk");
    let staged_after_hunk =
        get_file_diff(root, &DiffSource::Staged, "tracked.txt", "M").expect("read staged hunk");
    assert!(staged_after_hunk.contains("+ONE"));
    unstage_hunk(root, &staged_after_hunk).expect("unstage hunk");
    assert!(status(&repo).contains("tracked.txt"));

    let unstaged = get_file_diff(root, &DiffSource::Unstaged, "tracked.txt", "M")
        .expect("prepare selected patch");
    stage_selected_patch(root, &unstaged).expect("stage selected patch");
    let staged_patch = get_file_diff(root, &DiffSource::Staged, "tracked.txt", "M")
        .expect("read selected staged patch");
    unstage_selected_patch(root, &staged_patch).expect("unstage selected patch");
    let unstaged = get_file_diff(root, &DiffSource::Unstaged, "tracked.txt", "M")
        .expect("prepare discard patch");
    discard_selected_patch(root, &unstaged).expect("discard selected patch");
    assert_eq!(
        fs::read_to_string(repo.join("tracked.txt")).expect("read discarded file"),
        "one\nkeep\nthree\n"
    );

    fs::write(repo.join("tracked.txt"), "changed\nkeep\nthree\n").expect("modify for discard hunk");
    let patch =
        get_file_diff(root, &DiffSource::Unstaged, "tracked.txt", "M").expect("read discard hunk");
    discard_hunk(root, &patch).expect("discard hunk");
    assert_eq!(
        fs::read_to_string(repo.join("tracked.txt")).expect("read discarded hunk"),
        "one\nkeep\nthree\n"
    );

    fs::write(repo.join("tracked.txt"), "staged version\n").expect("modify tracked file");
    fs::write(repo.join("untracked.txt"), "untracked content\n").expect("modify untracked file");
    stage_all(root).expect("stage all files");
    assert_eq!(get_repo_files(root).expect("list tracked files").len(), 2);
    unstage_all(root).expect("unstage all files");
    stage_files(root, &[]).expect("empty stage selection is a no-op");
    unstage_files(root, &[]).expect("empty unstage selection is a no-op");
    stage_files(root, &["tracked.txt".to_string()]).expect("stage tracked file");
    commit_changes(root, "change tracked", false).expect("commit staged changes");
    let commit = git(&repo, &["rev-parse", "HEAD"]);
    assert!(
        get_commit_diff(root, &commit)
            .expect("get commit patches")
            .iter()
            .any(|patch| patch.file.path == "tracked.txt")
    );

    fs::write(repo.join("tracked.txt"), "amended content\n").expect("modify for amend");
    stage_all(root).expect("stage amend");
    commit_changes(root, "amended message", true).expect("amend latest commit");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "amended message");

    fs::write(repo.join("tracked.txt"), "unstaged\n").expect("modify for worktree diff");
    assert!(
        !get_file_diff(root, &DiffSource::Worktree, "tracked.txt", "M")
            .expect("worktree diff")
            .is_empty()
    );
    assert!(
        !get_file_diff(root, &DiffSource::Conflict, "tracked.txt", "M")
            .expect("conflict-source diff outside conflict")
            .is_empty()
    );
    assert!(
        get_file_diff(root, &DiffSource::Unstaged, "untracked.txt", "?")
            .expect("untracked diff")
            .contains("untracked content")
    );

    stage_all(root).expect("stage before staged diff");
    assert!(
        get_file_diff(root, &DiffSource::Unstaged, "tracked.txt", "M")
            .expect("empty unstaged diff")
            .is_empty()
    );
    discard_all(root).expect("discard all working changes");
    assert!(
        status(&repo).is_empty(),
        "discard all should clear the index and worktree"
    );

    fs::write(repo.join("tracked.txt"), "discard me\n").expect("modify before discard");
    fs::write(repo.join("extra.txt"), "delete me\n").expect("create untracked before discard");
    stage_files(root, &["tracked.txt".to_string()]).expect("stage selected discard target");
    discard_files(root, &["tracked.txt".to_string(), "extra.txt".to_string()])
        .expect("discard selected files");
    assert!(!repo.join("extra.txt").exists());
    assert_eq!(
        fs::read_to_string(repo.join("tracked.txt")).expect("read discarded tracked file"),
        "amended content\n"
    );

    let base = git(&repo, &["rev-parse", "HEAD~1"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    assert!(
        !get_file_diff(
            root,
            &DiffSource::Commit {
                hash: head.clone(),
                parent: Some(base.clone()),
            },
            "tracked.txt",
            "M",
        )
        .expect("commit diff")
        .is_empty()
    );
    assert!(
        !get_file_diff(
            root,
            &DiffSource::Compare {
                from: base.clone(),
                to: head.clone(),
            },
            "tracked.txt",
            "M",
        )
        .expect("compare file diff")
        .is_empty()
    );
    assert!(
        !get_compare_diff(root, &base, &head)
            .expect("compare diff")
            .is_empty()
    );
    assert!(
        get_compare_files(root, &base, &head)
            .expect("compare files")
            .iter()
            .any(|file| file.path == "tracked.txt")
    );
    assert!(
        !get_compare_file_diff(root, &base, &head, "tracked.txt")
            .expect("compare file diff")
            .is_empty()
    );
    assert!(
        !get_blame(root, "tracked.txt")
            .expect("get raw blame")
            .is_empty()
    );
    let blame = get_file_blame(root, "tracked.txt").expect("get structured blame");
    assert_eq!(blame.path, "tracked.txt");
    assert_eq!(
        blame.content.last().map(String::as_str),
        Some("amended content")
    );
    assert_eq!(
        get_file_content(root, "tracked.txt").expect("read working file"),
        "amended content\n"
    );
    assert!(
        get_repo_files(root)
            .expect("list tracked files after discard")
            .contains(&"tracked.txt".to_string())
    );
    assert!(
        search_commits(root, "amended message", "message")
            .expect("search by commit message")
            .contains(&head)
    );
    assert!(
        search_commits(root, "CtrlGit E2E", "author")
            .expect("search by author")
            .contains(&head)
    );
    assert!(
        search_commits(root, &head[..8], "hash")
            .expect("search by hash")
            .contains(&head)
    );
    update_submodules(root, None, false).expect("update no submodules");
}

#[test]
fn clone_and_selected_submodule_updates_use_local_repositories() {
    let area = TestArea::new("clone_submodule");
    let source = area.repo("source");
    commit_file(&source, "source.txt", "source\n", "source commit");
    assert_eq!(
        extract_repo_name_from_url("git@host:group/example.git"),
        "example"
    );
    assert_eq!(
        extract_repo_name_from_url("https://host/group/example/"),
        "example"
    );
    let clone_path = area.path().join("clone");
    clone_repository(
        root(&source),
        clone_path.to_str().expect("UTF-8 clone path"),
        false,
    )
    .expect("clone local repository");
    // Windows runners check out with autocrlf=true, so the clone may contain CRLF.
    assert_eq!(
        fs::read_to_string(clone_path.join("source.txt"))
            .expect("read cloned file")
            .replace("\r\n", "\n"),
        "source\n"
    );

    assert_eq!(
        clone_progress_percent("Receiving objects:  45% (450/1000), 1.20 MiB | 2.00 MiB/s"),
        Some(45)
    );
    assert_eq!(clone_progress_percent("Cloning into 'repo'..."), None);
    let cancelled_path = area.path().join("cancelled-clone");
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let err = clone_repository_with_progress(
        root(&source),
        cancelled_path.to_str().expect("UTF-8 cancelled path"),
        false,
        &cancel,
        |_| {},
    )
    .expect_err("cancelled clone returns an error");
    assert_eq!(err.to_string(), CLONE_CANCELLED);
    assert!(
        !cancelled_path.exists(),
        "cancelled clone cleans up its folder"
    );

    let superproject = area.repo("superproject");
    commit_file(&superproject, "root.txt", "root\n", "superproject base");
    git(&superproject, &["config", "protocol.file.allow", "always"]);
    git(
        &superproject,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            root(&source),
            "vendor/dependency",
        ],
    );
    git(&superproject, &["commit", "-qm", "add local submodule"]);
    git(
        &superproject,
        &["submodule", "deinit", "-f", "--", "vendor/dependency"],
    );
    assert!(!superproject.join("vendor/dependency/source.txt").exists());
    let selected = ["vendor/dependency".to_string()];
    update_submodules(root(&superproject), Some(&selected), true)
        .expect("initialize selected submodule recursively");
    assert_eq!(
        fs::read_to_string(superproject.join("vendor/dependency/source.txt"))
            .expect("read restored submodule file")
            .replace("\r\n", "\n"),
        "source\n"
    );

    // The update after a checkout moves initialised submodules only: one the user deinitialised
    // (or never initialised) stays out, as with git.
    let moved = commit_file(&source, "source.txt", "source v2\n", "source v2");
    // In the submodule CtrlGit's update checked out, with CtrlGit's git: it reads the machine's
    // configuration as that update did (Git for Windows' system file turns `core.autocrlf` on),
    // where the fixture's git, which reads none, would take the files for changed.
    let dependency = superproject.join("vendor/dependency");
    ctrlgit_core::git_exec(root(&dependency), &["fetch", "-q", "origin"])
        .expect("fetch in the submodule");
    ctrlgit_core::git_exec(root(&dependency), &["checkout", "-q", &moved])
        .expect("move the submodule");
    git(&superproject, &["commit", "-qam", "move submodule"]);
    git(&superproject, &["checkout", "-q", "HEAD~1"]);
    ctrlgit_core::ops::update_submodules_after_checkout(root(&superproject), true)
        .expect("update the initialised submodule");
    assert_eq!(
        fs::read_to_string(superproject.join("vendor/dependency/source.txt"))
            .expect("read submodule file")
            .replace("\r\n", "\n"),
        "source\n"
    );
    git(
        &superproject,
        &["submodule", "deinit", "-q", "-f", "--", "vendor/dependency"],
    );
    ctrlgit_core::ops::update_submodules_after_checkout(root(&superproject), true)
        .expect("nothing to update");
    assert!(
        !superproject.join("vendor/dependency/source.txt").exists(),
        "a deinitialised submodule was cloned again"
    );
}

#[test]
fn discard_operations_work_before_the_first_commit() {
    let area = TestArea::new("discard_unborn");
    let repo = area.repo("repo");
    let root = root(&repo);

    fs::write(repo.join("selected.txt"), "staged file\n").expect("write staged file");
    stage_all(root).expect("stage in unborn repository");
    discard_files(root, &["selected.txt".to_string()])
        .expect("discard selected staged file without HEAD");
    assert!(!repo.join("selected.txt").exists());
    assert!(status(&repo).is_empty());

    fs::write(repo.join("all.txt"), "staged file\n").expect("write staged file");
    stage_all(root).expect("stage for discard all");
    fs::write(repo.join("untracked.txt"), "untracked file\n").expect("write untracked file");
    discard_all(root).expect("discard all before initial commit");
    assert!(!repo.join("all.txt").exists());
    assert!(!repo.join("untracked.txt").exists());
    assert!(status(&repo).is_empty());
}

#[cfg(unix)]
#[test]
fn configured_editor_launches_with_repository_as_argument() {
    use ctrlgit_core::ops::open_in_editor;

    let area = TestArea::new("editor_launch");
    let repo = area.repo("repo");
    let editor = area.path().join("test-editor");
    common::write_executable(
        &editor,
        "#!/bin/sh\nprintf launched > \"$1/editor-launched\"\n",
    );

    open_in_editor(root(&repo), editor.to_str().expect("UTF-8 editor path"))
        .expect("launch configured editor");
    let marker = repo.join("editor-launched");
    // The launcher creates the marker before `printf` writes into it, so wait for content.
    let written = |marker: &PathBuf| fs::read_to_string(marker).is_ok_and(|text| !text.is_empty());
    let deadline = SystemTime::now() + std::time::Duration::from_secs(2);
    while !written(&marker) && SystemTime::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        fs::read_to_string(marker).expect("read editor marker"),
        "launched"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn terminal_launcher_receives_the_requested_repository_directory() {
    use ctrlgit_core::ops::open_terminal;
    const CHILD_MARKER: &str = "CTRLGIT_TERMINAL_API_E2E_CHILD";
    const TEST_ROOT: &str = "CTRLGIT_TERMINAL_API_E2E_ROOT";
    const MARKER_PATH: &str = "CTRLGIT_TERMINAL_API_E2E_MARKER";
    if std::env::var_os(CHILD_MARKER).is_none() {
        let area = TestArea::new("terminal_launch");
        let repo = area.repo("repo");
        let marker = area.path().join("terminal-launched");
        let launcher = area.path().join("test-terminal");
        common::write_executable(
            &launcher,
            "#!/bin/sh\npwd > \"$CTRLGIT_TERMINAL_API_E2E_MARKER\"\n",
        );
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "--exact",
                "terminal_launcher_receives_the_requested_repository_directory",
                "--nocapture",
            ])
            .env(CHILD_MARKER, "1")
            .env(TEST_ROOT, root(&repo))
            .env(MARKER_PATH, &marker)
            .env("TERMINAL", &launcher)
            .output()
            .expect("run isolated terminal test");
        assert!(
            output.status.success(),
            "isolated terminal test failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            PathBuf::from(
                fs::read_to_string(marker)
                    .expect("read terminal working-directory marker")
                    .trim()
            )
            .canonicalize()
            .expect("canonicalize launched directory"),
            repo.canonicalize().expect("canonicalize repository")
        );
        return;
    }

    open_terminal(&std::env::var(TEST_ROOT).expect("isolated repository path"))
        .expect("launch terminal test stub");
    let marker = PathBuf::from(std::env::var_os(MARKER_PATH).expect("terminal marker path"));
    // The launcher creates the marker before `pwd` writes into it, so wait for content.
    let written =
        |marker: &PathBuf| fs::read_to_string(marker).is_ok_and(|text| !text.trim().is_empty());
    let deadline = SystemTime::now() + std::time::Duration::from_secs(2);
    while !written(&marker) && SystemTime::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(written(&marker), "terminal launcher should run");
}

#[test]
fn stash_operations_restore_drop_branch_and_clear() {
    let area = TestArea::new("stash_workflows");
    let repo = area.repo("repo");
    let root = root(&repo);
    commit_file(&repo, "tracked.txt", "base\n", "base");

    fs::write(repo.join("tracked.txt"), "first change\n").expect("modify tracked file");
    fs::write(repo.join("untracked.txt"), "untracked\n").expect("create untracked file");
    stash_push_with_options(root, None, false, true, Some("include untracked"))
        .expect("stash tracked and untracked changes");
    assert!(status(&repo).is_empty());
    stash_apply(root, "stash@{0}").expect("apply stash without dropping it");
    assert_eq!(
        fs::read_to_string(repo.join("untracked.txt")).expect("read applied untracked file"),
        "untracked\n"
    );
    git(&repo, &["reset", "--hard", "HEAD"]);
    git(&repo, &["clean", "-fd"]);
    stash_pop(root, "stash@{0}").expect("pop stash");
    assert_eq!(
        fs::read_to_string(repo.join("tracked.txt")).expect("read popped tracked file"),
        "first change\n"
    );
    git(&repo, &["reset", "--hard", "HEAD"]);
    git(&repo, &["clean", "-fd"]);

    fs::write(repo.join("tracked.txt"), "path-scoped change\n").expect("modify tracked file");
    stash_push(
        root,
        Some(&["tracked.txt".to_string()]),
        false,
        Some("path stash"),
    )
    .expect("stash selected path");
    stash_drop(root, "stash@{0}").expect("drop selected-path stash");
    assert!(git(&repo, &["stash", "list"]).is_empty());

    fs::write(repo.join("tracked.txt"), "branch change\n").expect("modify for stash branch");
    stash_push(root, None, false, Some("branch stash")).expect("stash for branch");
    stash_branch(root, "from-stash", "stash@{0}").expect("create branch from stash");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "from-stash");
    assert_eq!(
        fs::read_to_string(repo.join("tracked.txt")).expect("read branch-restored file"),
        "branch change\n"
    );

    commit_file(&repo, "another.txt", "new\n", "leave stash branch clean");
    fs::write(repo.join("tracked.txt"), "final stashed value\n").expect("create final stash");
    stage_files(root, &["tracked.txt".to_string()]).expect("stage for staged stash");
    stash_push_with_options(root, None, true, false, Some("staged-only"))
        .expect("stash staged changes");
    assert!(status(&repo).is_empty());
    stash_clear(root).expect("clear remaining stashes");
    assert!(git(&repo, &["stash", "list"]).is_empty());
}

#[test]
fn history_operations_cover_cherry_pick_revert_rebase_merge_reset_and_undo() {
    let area = TestArea::new("history_workflows");

    let repo = area.repo("pick");
    commit_file(&repo, "base.txt", "base\n", "base");
    let base = git(&repo, &["rev-parse", "HEAD"]);
    create_branch(root(&repo), "topic", &base, true).expect("create topic branch");
    let first = commit_file(&repo, "first.txt", "first\n", "first topic change");
    let second = commit_file(&repo, "second.txt", "second\n", "second topic change");
    let third = commit_file(&repo, "third.txt", "third\n", "third topic change");
    let fourth = commit_file(&repo, "fourth.txt", "fourth\n", "fourth topic change");
    let fifth = commit_file(&repo, "fifth.txt", "fifth\n", "fifth topic change");
    checkout(root(&repo), "main").expect("checkout main");
    cherry_pick(root(&repo), &first).expect("cherry-pick a single commit");
    cherry_pick_multiple(
        root(&repo),
        &[fourth.clone(), third.clone(), second.clone()],
    )
    .expect("cherry-pick multiple commits in order");
    assert!(repo.join("first.txt").exists());
    assert!(repo.join("second.txt").exists());

    let plan =
        cherry_pick_plan(root(&repo), std::slice::from_ref(&fifth)).expect("plan a cherry-pick");
    run_interactive_rebase(
        root(&repo),
        &RebaseTarget::OntoHead,
        &[PlanStep {
            hash: plan[0].hash.clone(),
            action: RebaseAction::Reword,
            message: Some("reworded cherry-pick".into()),
            exec: None,
        }],
    )
    .expect("apply interactive pick actions");
    assert!(repo.join("fifth.txt").exists());
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"]),
        "reworded cherry-pick"
    );

    let picked = git(&repo, &["rev-parse", "HEAD"]);
    revert(root(&repo), &picked).expect("revert latest picked commit");
    assert!(!repo.join("fifth.txt").exists());
    let base2 = git(&repo, &["rev-parse", "HEAD"]);
    let fourth = commit_file(&repo, "revert-a.txt", "fourth\n", "fourth");
    let fifth = commit_file(&repo, "revert-b.txt", "fifth\n", "fifth");
    revert_multiple(root(&repo), &[fifth.clone(), fourth.clone()])
        .expect("revert multiple independent commits");
    assert!(!repo.join("revert-a.txt").exists());
    assert!(!repo.join("revert-b.txt").exists());

    commit_file(&repo, "undo.txt", "undo\n", "commit to undo");
    let undo_result = undo(root(&repo)).expect("undo latest commit");
    assert!(undo_result.contains("Undid"));
    assert!(
        repo.join("undo.txt").exists(),
        "undo preserves worktree content"
    );
    assert_eq!(
        status(&repo),
        "A  undo.txt",
        "the undone commit's changes come back staged"
    );
    git(&repo, &["rm", "-qf", "undo.txt"]);

    commit_file(&repo, "reword.txt", "content\n", "old message");
    let head = git(&repo, &["rev-parse", "HEAD"]);
    reword_commit(root(&repo), &head[..8], "new message").expect("reword HEAD");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "new message");

    let old_head = git(&repo, &["rev-parse", "HEAD"]);
    reset(root(&repo), &base2, "soft").expect("soft reset");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base2);
    assert!(
        !status(&repo).is_empty(),
        "soft reset should preserve staged changes"
    );
    reset(root(&repo), &old_head, "mixed").expect("mixed reset");
    assert!(
        status(&repo).is_empty(),
        "mixed reset should leave the worktree clean"
    );
    hard_reset(root(&repo), &base2).expect("hard reset");
    assert!(status(&repo).is_empty());

    create_branch(root(&repo), "merge-source", "HEAD", true).expect("create merge source");
    commit_file(&repo, "merge.txt", "merge\n", "merge source change");
    checkout(root(&repo), "main").expect("return to main");
    commit_file(&repo, "main.txt", "main\n", "main side change");
    merge(root(&repo), "merge-source").expect("merge non-conflicting branch");
    assert!(repo.join("merge.txt").exists());

    let rebase_repo = area.repo("rebase");
    commit_file(&rebase_repo, "base.txt", "base\n", "base");
    create_branch(root(&rebase_repo), "topic", "HEAD", true).expect("create rebase topic");
    commit_file(&rebase_repo, "topic.txt", "topic\n", "topic");
    let topic = git(&rebase_repo, &["rev-parse", "HEAD"]);
    checkout(root(&rebase_repo), "main").expect("checkout rebase main");
    commit_file(&rebase_repo, "main.txt", "main\n", "main");
    rebase(root(&rebase_repo), "main", Some("topic")).expect("rebase topic onto main");
    assert_eq!(git(&rebase_repo, &["branch", "--show-current"]), "topic");
    assert_ne!(git(&rebase_repo, &["rev-parse", "HEAD"]), topic);

    let bisect_repo = area.repo("bisect");
    let good = commit_file(&bisect_repo, "state.txt", "good\n", "good state");
    commit_file(&bisect_repo, "step.txt", "one\n", "step one");
    let bad = commit_file(&bisect_repo, "state.txt", "bad\n", "bad state");
    bisect_start(root(&bisect_repo), &bad, Some(&good)).expect("start bisect");
    bisect_mark(root(&bisect_repo), BisectVerdict::Good, None)
        .expect("mark current bisect revision good");
    bisect_mark(root(&bisect_repo), BisectVerdict::Bad, Some(&bad)).expect("mark bad revision");
    bisect_reset(root(&bisect_repo)).expect("reset bisect state");
    assert!(git(&bisect_repo, &["rev-parse", "HEAD"]).starts_with(&bad[..8]));
}

#[test]
fn rebase_abort_continue_and_worktree_lifecycle_are_end_to_end() {
    let area = TestArea::new("rebase_worktree");
    let repo = area.repo("repo");
    commit_file(&repo, "shared.txt", "base\n", "base");
    create_branch(root(&repo), "topic", "HEAD", true).expect("create topic");
    commit_file(&repo, "shared.txt", "topic\n", "topic edit");
    checkout(root(&repo), "main").expect("checkout main");
    commit_file(&repo, "shared.txt", "main\n", "main edit");
    checkout(root(&repo), "topic").expect("checkout topic");

    assert!(rebase(root(&repo), "main", None).is_err());
    assert_eq!(
        assemble_repo_state(root(&repo), 1, None, None, &CtrlGitConfig::default())
            .expect("read paused rebase state")
            .operation
            .as_deref(),
        Some("rebase"),
        "the active rebase must be available to the toolbar"
    );
    rebase_abort(root(&repo)).expect("abort conflicted rebase");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "topic");
    assert_eq!(
        assemble_repo_state(root(&repo), 1, None, None, &CtrlGitConfig::default())
            .expect("read post-abort repository state")
            .operation,
        None
    );

    assert!(rebase(root(&repo), "main", None).is_err());
    assert_eq!(
        assemble_repo_state(root(&repo), 1, None, None, &CtrlGitConfig::default())
            .expect("read second paused rebase state")
            .operation
            .as_deref(),
        Some("rebase")
    );
    fs::write(repo.join("shared.txt"), "resolved\n").expect("resolve rebase conflict");
    stage_all(root(&repo)).expect("stage rebase resolution");
    rebase_continue(root(&repo)).expect("continue rebase");
    assert_eq!(
        assemble_repo_state(root(&repo), 1, None, None, &CtrlGitConfig::default())
            .expect("read post-continue repository state")
            .operation,
        None
    );
    assert_eq!(
        fs::read_to_string(repo.join("shared.txt")).expect("read rebased result"),
        "resolved\n"
    );

    let worktree = area.path().join("linked-worktree");
    worktree_add(
        root(&repo),
        worktree.to_str().unwrap(),
        "HEAD",
        Some("linked"),
    )
    .expect("add worktree with new branch");
    assert!(worktree.join(".git").exists());
    worktree_lock(root(&repo), worktree.to_str().unwrap(), Some("e2e lock"))
        .expect("lock worktree");
    assert!(git(&repo, &["worktree", "list", "--porcelain"]).contains("locked e2e lock"));
    worktree_unlock(root(&repo), worktree.to_str().unwrap()).expect("unlock worktree");
    worktree_prune(root(&repo)).expect("prune worktree metadata");
    worktree_remove(root(&repo), worktree.to_str().unwrap(), false).expect("remove worktree");
    assert!(!worktree.exists());

    update_submodules(root(&repo), Some(&[]), true).expect("recursive update with no submodules");
}

#[test]
fn rebase_toolbar_operation_remains_active_across_conflicted_commits() {
    let area = TestArea::new("rebase_multiple_conflicts");
    let repo = area.repo("repo");
    commit_file(&repo, "one.txt", "base one\n", "base one");
    commit_file(&repo, "two.txt", "base two\n", "base two");
    create_branch(root(&repo), "topic", "HEAD", true).expect("create topic");
    commit_file(&repo, "one.txt", "topic one\n", "topic first change");
    commit_file(&repo, "two.txt", "topic two\n", "topic second change");
    checkout(root(&repo), "main").expect("checkout main");
    fs::write(repo.join("one.txt"), "main one\n").expect("write main one");
    fs::write(repo.join("two.txt"), "main two\n").expect("write main two");
    git(&repo, &["add", "one.txt", "two.txt"]);
    git(&repo, &["commit", "-qm", "main changes"]);
    checkout(root(&repo), "topic").expect("checkout topic");

    assert!(rebase(root(&repo), "main", None).is_err());
    let config = CtrlGitConfig::default();
    let state = assemble_repo_state(root(&repo), 1, None, None, &config)
        .expect("inspect first paused rebase");
    assert_eq!(state.operation.as_deref(), Some("rebase"));
    assert_eq!(
        get_unresolved_conflict_paths(root(&repo)).expect("list first conflict"),
        ["one.txt"]
    );

    fs::write(repo.join("one.txt"), "resolved one\n").expect("resolve first commit conflict");
    stage_all(root(&repo)).expect("stage first commit resolution");
    assert!(
        rebase_continue(root(&repo)).is_err(),
        "the next topic commit should pause again with its own conflict"
    );

    let state = assemble_repo_state(root(&repo), 1, None, None, &config)
        .expect("inspect second paused rebase");
    assert_eq!(
        state.operation.as_deref(),
        Some("rebase"),
        "the toolbar operation must stay active when a later commit conflicts"
    );
    assert_eq!(
        get_unresolved_conflict_paths(root(&repo)).expect("list second conflict"),
        ["two.txt"]
    );

    fs::write(repo.join("two.txt"), "resolved two\n").expect("resolve second commit conflict");
    stage_all(root(&repo)).expect("stage second commit resolution");
    rebase_continue(root(&repo)).expect("finish rebase");
    assert_eq!(
        assemble_repo_state(root(&repo), 1, None, None, &config)
            .expect("inspect completed rebase")
            .operation,
        None
    );
    assert_eq!(
        fs::read_to_string(repo.join("one.txt")).expect("read first resolved file"),
        "resolved one\n"
    );
    assert_eq!(
        fs::read_to_string(repo.join("two.txt")).expect("read second resolved file"),
        "resolved two\n"
    );
}

#[test]
fn paused_rebase_is_detected_in_a_linked_worktree() {
    let area = TestArea::new("rebase_linked_worktree");
    let repo = area.repo("repo");
    commit_file(&repo, "shared.txt", "base\n", "base");
    create_branch(root(&repo), "topic", "HEAD", true).expect("create topic");
    commit_file(&repo, "shared.txt", "topic\n", "topic change");
    checkout(root(&repo), "main").expect("checkout main");
    commit_file(&repo, "shared.txt", "main\n", "main change");

    let worktree = area.path().join("topic-worktree");
    git_exec(
        root(&repo),
        &[
            "worktree",
            "add",
            worktree.to_str().expect("UTF-8 worktree path"),
            "topic",
        ],
    )
    .expect("create linked worktree for topic branch");
    assert!(
        worktree.join(".git").is_file(),
        "linked worktrees use a .git file rather than a directory"
    );

    assert!(rebase(root(&worktree), "main", None).is_err());
    assert_eq!(
        assemble_repo_state(root(&worktree), 1, None, None, &CtrlGitConfig::default())
            .expect("inspect linked worktree rebase state")
            .operation
            .as_deref(),
        Some("rebase"),
        "the toolbar must detect a rebase using the worktree-specific Git directory"
    );
    rebase_abort(root(&worktree)).expect("abort linked worktree rebase");
}

#[test]
fn bisect_optional_arguments_and_checkout_undo_are_supported() {
    let area = TestArea::new("history_edge_cases");
    let repo = area.repo("repo");
    commit_file(&repo, "file.txt", "first\n", "first");
    let first = git(&repo, &["rev-parse", "HEAD"]);
    commit_file(&repo, "file.txt", "second\n", "second");
    let second = git(&repo, &["rev-parse", "HEAD"]);

    bisect_start(root(&repo), &second, None).expect("start bisect with only a bad commit");
    bisect_mark(root(&repo), BisectVerdict::Good, Some(&first))
        .expect("mark an explicit good commit");
    bisect_reset(root(&repo)).expect("finish bisect");

    create_branch(root(&repo), "other", "HEAD", true).expect("checkout another branch");
    let undo_message = undo(root(&repo)).expect("undo branch checkout");
    assert_eq!(undo_message, "Undid branch checkout");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");

    let mut selected = HashSet::new();
    selected.insert((0, 0));
    assert!(
        ctrlgit_core::ops::build_selected_patch(
            "diff --git a/file.txt b/file.txt\n--- a/file.txt\n+++ b/file.txt\n@@ -1 +1 @@\n-old\n+new\n",
            "file.txt",
            &selected,
            ctrlgit_core::ops::SelectedPatchMode::Stage,
        )
        .is_some()
    );
}

#[test]
fn fast_forward_branch_moves_a_branch_that_is_not_checked_out() {
    let area = TestArea::new("fast_forward_branch");
    let repo = area.repo("repo");
    let base = commit_file(&repo, "a.txt", "a\n", "base");
    git(&repo, &["branch", "behind"]);
    git(&repo, &["checkout", "-q", "-b", "ahead"]);
    let tip = commit_file(&repo, "b.txt", "b\n", "ahead");
    git(&repo, &["checkout", "-q", "main"]);

    ctrlgit_core::ops::fast_forward_branch(root(&repo), "behind", "ahead")
        .expect("fast-forward a branch that is not checked out");
    assert_eq!(git(&repo, &["rev-parse", "behind"]), tip);
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD"]),
        base,
        "HEAD did not move"
    );

    // The checked-out branch goes through `merge --ff-only`, updating the working tree.
    ctrlgit_core::ops::fast_forward_branch(root(&repo), "main", "ahead")
        .expect("fast-forward the checked-out branch");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), tip);
    assert!(repo.join("b.txt").exists());
    assert_eq!(status(&repo), "");

    // A branch with its own commits is never moved.
    git(&repo, &["checkout", "-q", "-b", "diverged", &base]);
    let own = commit_file(&repo, "c.txt", "c\n", "diverged");
    git(&repo, &["checkout", "-q", "main"]);
    let error = ctrlgit_core::ops::fast_forward_branch(root(&repo), "diverged", "ahead")
        .expect_err("diverged branch cannot be fast-forwarded");
    assert!(error.to_string().contains("Cannot fast-forward"), "{error}");
    assert_eq!(git(&repo, &["rev-parse", "diverged"]), own);
}

/// A repository whose `origin/feat` and `upstream/feat` point at `base` + one commit, with a
/// local `feat` tracking `origin/feat`, checked out on `main`. Returns (repo, base, remote tip).
fn remote_branch_repo(area: &TestArea) -> (PathBuf, String, String) {
    let repo = area.repo("repo");
    let base = commit_file(&repo, "a.txt", "a\n", "base");
    git(&repo, &["checkout", "-q", "-b", "feat"]);
    let remote_tip = commit_file(&repo, "r.txt", "r\n", "remote work");
    for remote in ["origin", "upstream"] {
        git(
            &repo,
            &["remote", "add", remote, "https://example.invalid/repo.git"],
        );
        git(
            &repo,
            &[
                "update-ref",
                &format!("refs/remotes/{remote}/feat"),
                &remote_tip,
            ],
        );
    }
    git(&repo, &["reset", "-q", "--hard", &base]);
    git(&repo, &["branch", "-q", "--set-upstream-to=origin/feat"]);
    git(&repo, &["checkout", "-q", "main"]);
    (repo, base, remote_tip)
}

#[test]
fn checkout_of_a_remote_branch_says_when_the_local_one_has_diverged() {
    let area = TestArea::new("checkout_diverged");
    let (repo, _, remote_tip) = remote_branch_repo(&area);
    git(&repo, &["checkout", "-q", "feat"]);
    let own = commit_file(&repo, "l.txt", "l\n", "local work");
    git(&repo, &["checkout", "-q", "main"]);

    // It used to report a plain success, the failed fast-forward ignored.
    let message = checkout(root(&repo), "origin/feat").expect("checkout origin/feat");
    assert!(
        message.contains("diverged") && message.contains("1 ahead, 1 behind"),
        "{message}"
    );
    assert_eq!(git(&repo, &["branch", "--show-current"]), "feat");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), own);
    assert_ne!(own, remote_tip);
}

#[test]
fn reset_local_to_a_rewritten_remote_branch_keeps_changes_and_can_be_undone() {
    let area = TestArea::new("reset_local_to_remote");
    let (repo, _, remote_tip) = remote_branch_repo(&area);
    // Someone force-pushed origin/feat: the local feat has a commit the remote no longer has.
    git(&repo, &["checkout", "-q", "feat"]);
    let own = commit_file(&repo, "l.txt", "l\n", "local work");
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("a.txt"), "a\nmine\n").expect("uncommitted change");

    let message = ctrlgit_core::ops::reset_branch_to_remote(root(&repo), "origin/feat")
        .expect("reset feat to origin/feat");
    assert!(message.contains("dropping 1 commit"), "{message}");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "feat");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), remote_tip);
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "feat@{upstream}"]),
        "origin/feat",
        "still tracks it"
    );
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "a\nmine\n",
        "uncommitted changes are kept"
    );

    // Undo puts the dropped commit back.
    ctrlgit_core::ops::undo(root(&repo)).expect("undo the reset");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), own);
    assert_eq!(git(&repo, &["branch", "--show-current"]), "feat");
}

#[test]
fn reset_local_to_remote_refuses_to_overwrite_changes_unless_autostashed() {
    let area = TestArea::new("reset_local_autostash");
    let (repo, _, remote_tip) = remote_branch_repo(&area);
    git(&repo, &["checkout", "-q", "feat"]);
    let own = commit_file(&repo, "l.txt", "l\n", "local work");
    // l.txt does not exist on origin/feat: `reset --keep` would lose this change.
    fs::write(repo.join("l.txt"), "l\nmine\n").expect("uncommitted change");

    let refused =
        ctrlgit_core::ops::reset_branch_to_remote(root(&repo), "origin/feat").expect_err("refused");
    assert!(
        ctrlgit_core::ops::is_checkout_blocked_by_changes(&refused.to_string()),
        "{refused}"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), own, "not moved");

    let (message, note) =
        ctrlgit_core::ops::checkout_with_autostash(root(&repo), "origin/feat", || {
            ctrlgit_core::ops::reset_branch_to_remote(root(&repo), "origin/feat")
        })
        .expect("reset with autostash");
    assert!(message.contains("Reset 'feat'"), "{message}");
    assert!(note.is_some(), "the changes went through a stash");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), remote_tip);
    assert_eq!(
        fs::read_to_string(repo.join("l.txt")).unwrap(),
        "l\nmine\n",
        "the change is back"
    );

    // Not a remote branch, or nothing local to reset: refused / a plain checkout.
    assert!(ctrlgit_core::ops::reset_branch_to_remote(root(&repo), "origin/missing").is_err());
    assert!(ctrlgit_core::ops::reset_branch_to_remote(root(&repo), "--force").is_err());
}

#[test]
fn checkout_of_a_remote_branch_fast_forwards_only_the_branch_tracking_it() {
    let area = TestArea::new("checkout_tracking");
    let (repo, base, remote_tip) = remote_branch_repo(&area);

    // `feat` tracks origin/feat: clicking upstream/feat must not move it.
    let message = checkout(root(&repo), "upstream/feat").expect("checkout upstream/feat");
    assert!(message.contains("tracks 'origin/feat'"), "{message}");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);

    git(&repo, &["checkout", "-q", "main"]);
    let message = checkout(root(&repo), "origin/feat").expect("checkout origin/feat");
    assert!(message.contains("fast-forwarded"), "{message}");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), remote_tip);

    // A name that merely starts like a remote is not one.
    assert!(checkout(root(&repo), "origin/missing").is_err());
    assert_eq!(git(&repo, &["branch", "--show-current"]), "feat");
}

#[test]
fn redo_restores_what_undo_reverted() {
    let area = TestArea::new("undo_redo");
    let repo = area.repo("repo");
    let base = commit_file(&repo, "a.txt", "a\n", "base");
    let second = commit_file(&repo, "b.txt", "b\n", "second");

    // Nothing to redo before an undo.
    assert!(!ctrlgit_core::ops::can_redo(root(&repo)));
    ctrlgit_core::ops::redo(root(&repo)).expect_err("redo without undo");

    // Commit: undo moves HEAD back keeping the file, redo restores the commit.
    ctrlgit_core::ops::undo(root(&repo)).expect("undo commit");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
    assert!(repo.join("b.txt").exists(), "undo keeps the changes");
    ctrlgit_core::ops::undo(root(&repo)).expect_err("a second undo does not silently redo");
    assert!(ctrlgit_core::ops::can_redo(root(&repo)));
    ctrlgit_core::ops::redo(root(&repo)).expect("redo commit");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), second);
    assert_eq!(status(&repo), "");
    assert!(!ctrlgit_core::ops::can_redo(root(&repo)));

    // Checkout: undo returns to the previous branch, redo goes back.
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    ctrlgit_core::ops::undo(root(&repo)).expect("undo checkout");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
    ctrlgit_core::ops::redo(root(&repo)).expect("redo checkout");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "topic");
    // After a redo, undo works again.
    ctrlgit_core::ops::undo(root(&repo)).expect("undo after redo");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
}

#[test]
fn undo_refuses_during_a_merge_stopped_at_a_conflict() {
    // `reset HEAD@{1}` here used to delete MERGE_HEAD, drop the resolved files from the index
    // and move the branch one commit back (docs/reviews/GIT_SEMANTICS_AUDIT.md, 2).
    let area = TestArea::new("undo_in_merge");
    let repo = area.repo("repo");
    commit_file(&repo, "c.txt", "base\n", "base");
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    commit_file(&repo, "c.txt", "incoming\n", "incoming");
    git(&repo, &["checkout", "-q", "main"]);
    let head = commit_file(&repo, "c.txt", "current\n", "current");
    assert!(
        !git_output(&repo, &["merge", "incoming"]).status.success(),
        "the merge stops"
    );
    fs::write(repo.join("c.txt"), "resolved\n").expect("resolve");
    git(&repo, &["add", "c.txt"]);

    let error = undo(root(&repo)).expect_err("undo during a merge");
    assert!(
        error.to_string().contains("merge is in progress"),
        "{error}"
    );
    ctrlgit_core::ops::redo(root(&repo)).expect_err("redo during a merge");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert!(
        repo.join(".git/MERGE_HEAD").exists(),
        "the merge is still in progress"
    );
    assert_eq!(
        git(&repo, &["show", ":c.txt"]),
        "resolved",
        "the resolution stays staged"
    );
}

#[test]
fn undo_refuses_a_merge_a_pull_or_a_rebase() {
    // Moving HEAD back after them would leave the other side's changes in the working tree as
    // local edits, ready to be committed again as the user's own.
    let area = TestArea::new("undo_refusals");
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "base");
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "theirs.txt", "t\n", "theirs");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "mine.txt", "m\n", "mine");

    git(&repo, &["merge", "-q", "--no-edit", "side"]);
    let merged = git(&repo, &["rev-parse", "HEAD"]);
    let error = undo(root(&repo)).expect_err("undo of a merge");
    assert!(
        error.to_string().contains("Cannot undo \"merge side\""),
        "{error}"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), merged);
    assert_eq!(status(&repo), "");

    git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
    git(
        &repo,
        &["pull", "-q", "--no-rebase", "--no-edit", ".", "side"],
    );
    let pulled = git(&repo, &["rev-parse", "HEAD"]);
    undo(root(&repo)).expect_err("undo of a pull");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), pulled);
    assert_eq!(status(&repo), "");

    git(&repo, &["checkout", "-q", "side"]);
    git(&repo, &["rebase", "-q", "main"]);
    let rebased = git(&repo, &["rev-parse", "HEAD"]);
    undo(root(&repo)).expect_err("undo of a rebase");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), rebased);
    assert_eq!(status(&repo), "");
}

#[test]
fn undo_refuses_the_first_commit() {
    let area = TestArea::new("undo_initial");
    let repo = area.repo("repo");
    let first = commit_file(&repo, "a.txt", "a\n", "first");
    undo(root(&repo)).expect_err("the first commit has no HEAD@{1}");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), first);
}

#[test]
fn undo_of_a_commit_keeps_the_staging_area() {
    let area = TestArea::new("undo_soft");
    let repo = area.repo("repo");
    let base = commit_file(&repo, "a.txt", "a\n", "base");
    commit_file(&repo, "b.txt", "b\n", "second");
    fs::write(repo.join("c.txt"), "staged later\n").expect("write c.txt");
    git(&repo, &["add", "c.txt"]);

    let message = undo(root(&repo)).expect("undo the commit");
    assert!(message.contains("staged"), "{message}");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
    // The undone commit's file and the file staged afterwards are both still staged.
    assert_eq!(status(&repo), "A  b.txt\nA  c.txt");

    ctrlgit_core::ops::redo(root(&repo)).expect("redo the commit");
    assert_eq!(status(&repo), "A  c.txt");
}

#[test]
fn undo_passes_over_a_stash_an_unstage_or_a_discard_that_left_head_where_it_was() {
    // Each writes `reset: moving to HEAD` without moving HEAD: Undo said "Undid the reset",
    // changed nothing and then refused to undo the commit (docs/reviews/CODE_REVIEW_2026-11.md, 4.3).
    type Step = fn(&Path);
    let steps: [(&str, Step); 3] = [
        ("unstage all", |repo| {
            fs::write(repo.join("new.txt"), "new\n").expect("write");
            git(repo, &["add", "new.txt"]);
            unstage_all(root(repo)).expect("unstage all");
        }),
        ("stash", |repo| {
            fs::write(repo.join("a.txt"), "dirty\n").expect("write");
            stash_push(root(repo), None, false, None).expect("stash");
        }),
        ("discard all", |repo| {
            fs::write(repo.join("a.txt"), "dirty\n").expect("write");
            discard_all(root(repo)).expect("discard all");
        }),
    ];
    for (what, step) in steps {
        let area = TestArea::new("undo_in_place");
        let repo = area.repo("repo");
        let base = commit_file(&repo, "a.txt", "a\n", "base");
        let second = commit_file(&repo, "b.txt", "b\n", "second");
        step(&repo);
        let before = status(&repo);

        let message = undo(root(&repo)).unwrap_or_else(|e| panic!("undo after {what}: {e}"));
        assert!(
            message.contains("Undid the last commit"),
            "{what}: {message}"
        );
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base, "{what}");
        let after = status(&repo);
        assert!(after.contains("A  b.txt"), "{what}: {after}");

        ctrlgit_core::ops::redo(root(&repo)).unwrap_or_else(|e| panic!("redo after {what}: {e}"));
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]), second, "{what}");
        assert_eq!(status(&repo), before, "{what}");
    }
}

#[test]
fn reword_of_the_last_commit_changes_only_its_message() {
    // `commit --amend` alone also took what was staged (docs/reviews/CODE_REVIEW_2026-11.md, 4.2).
    let area = TestArea::new("reword_head_staged");
    let repo = area.repo("repo");
    let head = commit_file(&repo, "a.txt", "a\n", "first");
    let tree = git(&repo, &["rev-parse", "HEAD^{tree}"]);
    fs::write(repo.join("staged.txt"), "staged\n").expect("write");
    git(&repo, &["add", "staged.txt"]);
    fs::write(repo.join("a.txt"), "changed, not staged\n").expect("write");

    reword_commit(root(&repo), &head, "a better message").expect("reword HEAD");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%B"]),
        "a better message"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD^{tree}"]), tree);
    // Still staged, and the unstaged change still unstaged (`status` trims the first space).
    assert_eq!(status(&repo), "M a.txt\nA  staged.txt");
}

#[test]
fn commits_with_the_same_date_are_reverted_in_the_graph_order_whatever_the_selection() {
    // Dates alone left the order to the selection, a HashSet (docs/reviews/CODE_REVIEW_2026-11.md, 4.4).
    let area = TestArea::new("revert_same_date");
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "1\n", "base");
    let at_the_same_second = |content: &str, message: &str| {
        fs::write(repo.join("a.txt"), content).expect("write");
        git(&repo, &["add", "a.txt"]);
        let output = common::git()
            .args(["commit", "-qm", message])
            .current_dir(&repo)
            .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
            .output()
            .expect("run git");
        assert!(output.status.success());
        git(&repo, &["rev-parse", "HEAD"])
    };
    let c1 = at_the_same_second("1\n2\n", "add 2");
    let c2 = at_the_same_second("1\n2\n3\n", "add 3");
    let c3 = at_the_same_second("1\n2\n3\n4\n", "add 4");
    let tip = git(&repo, &["rev-parse", "HEAD"]);
    let orders = [
        [c1.clone(), c2.clone(), c3.clone()],
        [c2.clone(), c1.clone(), c3.clone()],
        [c3.clone(), c1.clone(), c2.clone()],
    ];
    for order in orders {
        revert_multiple(root(&repo), &order).unwrap_or_else(|e| panic!("revert of {order:?}: {e}"));
        assert_eq!(fs::read_to_string(repo.join("a.txt")).expect("read"), "1\n");
        assert_eq!(
            git(&repo, &["log", "--format=%s", "-3"]),
            "Revert \"add 2\"\nRevert \"add 3\"\nRevert \"add 4\""
        );
        git(&repo, &["reset", "-q", "--hard", &tip]);
    }
}

#[test]
fn stashing_selected_files_takes_exactly_those_files() {
    // Paths went to git as patterns: `a[1].txt` stashed `a1.txt` too
    // (docs/reviews/CODE_REVIEW_2026-11.md, 4.5).
    let area = TestArea::new("stash_literal");
    let repo = area.repo("repo");
    fs::write(repo.join("a[1].txt"), "x\n").expect("write");
    fs::write(repo.join("a1.txt"), "y\n").expect("write");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    fs::write(repo.join("a[1].txt"), "x2\n").expect("write");
    fs::write(repo.join("a1.txt"), "y2\n").expect("write");

    stash_push_with_options(
        root(&repo),
        Some(&["a[1].txt".to_string()]),
        false,
        true,
        None,
    )
    .expect("stash one file");
    assert_eq!(status(&repo), "M a1.txt");
    assert_eq!(
        git(&repo, &["stash", "show", "--name-only", "stash@{0}"]),
        "a[1].txt"
    );
}

#[test]
fn ignoring_a_file_ignores_that_file_and_no_other() {
    // `/pages/[id].tsx` ignored `pages/i.tsx` and `pages/d.tsx` and not the file itself
    // (docs/reviews/CODE_REVIEW_2026-11.md, 4.6).
    let area = TestArea::new("gitignore_literal");
    let repo = area.repo("repo");
    let mut names = vec!["pages/[id].tsx", "pages/i.tsx", "pages/d.tsx", "trailing"];
    // Windows has no file names ending with a space.
    if cfg!(unix) {
        names.push("trailing ");
    }
    for name in names {
        let path = repo.join(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, "x\n").expect("write");
    }
    let options = ctrlgit_core::GitignoreOptions::for_path("pages/[id].tsx");
    assert_eq!(options.file_pattern, "/pages/\\[id\\].tsx");
    let mut patterns = vec![options.file_pattern];
    if cfg!(unix) {
        patterns.push(ctrlgit_core::gitignore_path_pattern("trailing ", false));
    }
    ctrlgit_core::ops::add_patterns_to_gitignore(root(&repo), &patterns).expect("ignore");
    let untracked = git(&repo, &["ls-files", "--others", "--exclude-standard"]);
    assert_eq!(
        untracked.lines().collect::<Vec<_>>(),
        [".gitignore", "pages/d.tsx", "pages/i.tsx", "trailing"]
    );
}

#[test]
fn the_merge_tool_gets_the_versions_through_the_filters_and_sees_markers_in_any_encoding() {
    // The versions were the raw blobs: LF where the merged file has CRLF, an LFS pointer
    // instead of the content; a merged file not in UTF-8 read as empty, "no markers left"
    // (docs/reviews/CODE_REVIEW_2026-11.md, 4.9).
    // Here, not in test_conflict_ops.rs: a test there counts the merge folders of this process.
    let area = TestArea::new("merge_tool_filters");
    let repo = area.repo("repo");
    let path = repo.as_path();
    fs::write(path.join(".gitattributes"), "*.txt text eol=crlf\n").expect("attributes");
    fs::create_dir_all(path.join("sub dir")).expect("folder");
    fs::write(path.join("sub dir/x.txt"), "base\r\n").expect("write");
    fs::write(path.join("latin.dat"), b"base\n").expect("write");
    git(path, &["add", "-A"]);
    git(path, &["commit", "-qm", "base"]);
    git(path, &["checkout", "-qb", "other"]);
    fs::write(path.join("sub dir/x.txt"), "theirs\r\n").expect("write");
    fs::write(path.join("latin.dat"), b"caf\xe9 theirs\n").expect("write");
    git(path, &["commit", "-qam", "theirs"]);
    git(path, &["checkout", "-q", "main"]);
    fs::write(path.join("sub dir/x.txt"), "ours\r\n").expect("write");
    fs::write(path.join("latin.dat"), b"caf\xe9 ours\n").expect("write");
    git(path, &["commit", "-qam", "ours"]);
    let merge = common::git()
        .args(["merge", "other"])
        .current_dir(path)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at the conflicts");
    let root = path.to_str().expect("UTF-8 temp path");

    let files = ctrlgit_core::mergetool::prepare_merge_files(root, "sub dir/x.txt")
        .expect("the three versions");
    assert_eq!(fs::read(&files.base).expect("base"), b"base\r\n");
    assert_eq!(fs::read(&files.local).expect("local"), b"ours\r\n");
    assert_eq!(fs::read(&files.remote).expect("remote"), b"theirs\r\n");
    assert!(
        files
            .base
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("x.BASE")
    );
    drop(files);

    #[cfg(unix)]
    {
        // A "tool" that leaves the Latin-1 file as git wrote it, markers included.
        let outcome = ctrlgit_core::mergetool::run_merge_tool(root, "latin.dat", "true $MERGED")
            .expect("run the merge tool");
        assert!(
            outcome.markers_remain,
            "markers in a file that is not UTF-8"
        );
    }
}

#[test]
fn undo_of_an_amend_brings_back_the_amended_changes_staged() {
    let area = TestArea::new("undo_amend");
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "base");
    let before = commit_file(&repo, "b.txt", "b\n", "second");
    fs::write(repo.join("b.txt"), "b amended\n").expect("edit b.txt");
    git(&repo, &["commit", "-qa", "--amend", "--no-edit"]);

    undo(root(&repo)).expect("undo the amend");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), before);
    assert_eq!(status(&repo), "M  b.txt");
    assert_eq!(
        fs::read_to_string(repo.join("b.txt")).expect("read"),
        "b amended\n"
    );
}

#[test]
fn undo_of_a_hard_reset_restores_the_files() {
    let area = TestArea::new("undo_reset");
    let repo = area.repo("repo");
    let base = commit_file(&repo, "a.txt", "a\n", "base");
    let second = commit_file(&repo, "b.txt", "b\n", "second");
    hard_reset(root(&repo), &base).expect("hard reset");
    assert!(!repo.join("b.txt").exists());

    undo(root(&repo)).expect("undo the reset");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), second);
    assert_eq!(status(&repo), "", "the files are back as they were");

    // A mixed reset leaves the files alone; undoing it leaves them alone too.
    reset(root(&repo), &base, "mixed").expect("mixed reset");
    undo(root(&repo)).expect("undo the mixed reset");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), second);
    assert_eq!(status(&repo), "");
}

#[test]
fn reword_rewrites_an_older_commit_keeping_content_author_and_merges() {
    let area = TestArea::new("reword_older");
    let repo = area.repo("repo");
    let bare = area.path().join("origin.git");
    git(
        area.path(),
        &[
            "init",
            "--bare",
            "-q",
            "--initial-branch=main",
            bare.to_str().unwrap(),
        ],
    );
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);

    commit_file(&repo, "a.txt", "a\n", "base");
    // The commit to reword, by another author at a fixed date.
    fs::write(repo.join("b.txt"), "b\n").unwrap();
    git(&repo, &["add", "b.txt"]);
    git(
        &repo,
        &[
            "-c",
            "user.name=Ada",
            "-c",
            "user.email=ada@example.invalid",
            "commit",
            "-qm",
            "tpyo in subject",
            "--date=2001-02-03T04:05:06+01:00",
        ],
    );
    let target = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["push", "-q", "origin", "main"]);
    // After it: a side branch merged back with a merge commit, and one more commit.
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "side.txt", "side\n", "side work");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "c.txt", "c\n", "main work");
    git(
        &repo,
        &["merge", "-q", "--no-ff", "side", "-m", "merge side"],
    );
    commit_file(&repo, "d.txt", "d\n", "last");
    let trees_before = git(&repo, &["log", "--format=%T", &format!("{target}..HEAD")]);
    // An uncommitted change survives the rewrite.
    fs::write(repo.join("a.txt"), "a edited\n").unwrap();

    let impact = ctrlgit_core::ops::reword_impact(root(&repo), &target).expect("impact");
    assert_eq!(impact.commits_after, 4);
    assert!(impact.published, "the commit was pushed");

    reword_commit(
        root(&repo),
        &target[..10],
        "fix typo in subject\n\nwith a body",
    )
    .expect("reword an older commit");

    let reworded = git(&repo, &["rev-parse", "HEAD~3"]);
    assert_ne!(reworded, target, "the commit was recreated");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%B", "HEAD~2~1"]).trim(),
        "fix typo in subject\n\nwith a body"
    );
    assert_eq!(
        git(
            &repo,
            &[
                "log",
                "-1",
                "--format=%an <%ae> %ad",
                "--date=iso-strict",
                "HEAD~2~1"
            ]
        ),
        "Ada <ada@example.invalid> 2001-02-03T04:05:06+01:00"
    );
    assert_eq!(
        git(&repo, &["log", "--format=%T", "HEAD~2~1..HEAD"]),
        trees_before,
        "no content changed"
    );
    assert_eq!(
        git(&repo, &["rev-list", "--merges", "--count", "HEAD"]),
        "1",
        "the merge is kept"
    );
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "a edited\n",
        "uncommitted change restored"
    );
    assert!(ctrlgit_core::ops::commit_message(root(&repo), "HEAD").unwrap() == "last");

    // A commit outside the current branch is refused without touching anything.
    git(&repo, &["checkout", "-q", "-b", "other", "HEAD~1"]);
    commit_file(&repo, "o.txt", "o\n", "other only");
    let other_only = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-q", "main"]);
    let main_before = git(&repo, &["rev-parse", "main"]);
    let error = reword_commit(root(&repo), &other_only, "nope").expect_err("not on this branch");
    assert!(error.to_string().contains("not part of 'main'"), "{error}");
    assert_eq!(git(&repo, &["rev-parse", "main"]), main_before);
}

#[test]
fn reword_keeps_every_tree_across_an_ours_merge() {
    // The reword replayed the later commits with `rebase --rebase-merges`, which merges again:
    // a `-s ours` merge came out with the other side's changes (docs/reviews/GIT_SEMANTICS_AUDIT.md, 5).
    let area = TestArea::new("reword_ours");
    let repo = area.repo("repo");
    commit_file(&repo, "f.txt", "base\n", "base");
    let target = commit_file(&repo, "g.txt", "g\n", "target");
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "f.txt", "side change\n", "side");
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["merge", "-q", "-s", "ours", "--no-edit", "side"]);
    commit_file(&repo, "h.txt", "h\n", "after");
    let trees_before = git(
        &repo,
        &["log", "--format=%T %P", &format!("{target}~1..HEAD")],
    );
    let side = git(&repo, &["rev-parse", "side"]);

    reword_commit(root(&repo), &target, "target, reworded").expect("reword");

    assert_eq!(
        fs::read_to_string(repo.join("f.txt")).expect("read"),
        "base\n",
        "the ours merge kept main's f.txt"
    );
    // Sorted: `git log` orders by commit date, which the rewrite changes (commits made in the
    // same second came out in another order under load).
    let mut trees_after: Vec<String> =
        git(&repo, &["log", "--format=%T", &format!("{target}~1..HEAD")])
            .lines()
            .map(str::to_string)
            .collect();
    let mut trees_before_only: Vec<String> = trees_before
        .lines()
        .map(|l| l.split(' ').next().unwrap().to_string())
        .collect();
    trees_after.sort();
    trees_before_only.sort();
    assert_eq!(
        trees_after, trees_before_only,
        "every commit keeps its tree"
    );
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s", "HEAD~2"]),
        "target, reworded"
    );
    // `side` starts from the reworded commit, so its commit is rewritten too: same tree and
    // message, new parent. The `side` branch itself is not moved, as with a rebase.
    assert_ne!(git(&repo, &["rev-parse", "HEAD~1^2"]), side);
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD~1^2^{tree}"]),
        git(&repo, &["rev-parse", "side^{tree}"])
    );
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s", "HEAD~1^2"]),
        "side"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD~1^2~1"]),
        git(&repo, &["rev-parse", "HEAD~2"])
    );
    assert_eq!(
        git(&repo, &["rev-parse", "side"]),
        side,
        "other branches are left alone"
    );
    assert_eq!(status(&repo), "");
}

#[test]
fn reword_keeps_a_merge_resolved_by_hand_and_the_uncommitted_changes() {
    let area = TestArea::new("reword_resolved");
    let repo = area.repo("repo");
    commit_file(&repo, "c.txt", "base\n", "base");
    let target = commit_file(&repo, "t.txt", "t\n", "target");
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "c.txt", "side\n", "side");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "c.txt", "main\n", "main");
    assert!(
        !git_output(&repo, &["merge", "side"]).status.success(),
        "conflict"
    );
    fs::write(repo.join("c.txt"), "resolved by hand\n").expect("resolve");
    git(&repo, &["commit", "-qam", "merge side"]);
    let head_tree = git(&repo, &["rev-parse", "HEAD^{tree}"]);
    // An uncommitted change and a staged one stay exactly as they are.
    fs::write(repo.join("t.txt"), "staged\n").expect("edit");
    git(&repo, &["add", "t.txt"]);
    fs::write(repo.join("t.txt"), "staged\nunstaged\n").expect("edit again");

    reword_commit(root(&repo), &target, "target, reworded")
        .expect("reword across a resolved merge");

    assert_eq!(git(&repo, &["rev-parse", "HEAD^{tree}"]), head_tree);
    assert_eq!(
        fs::read_to_string(repo.join("c.txt")).expect("read"),
        "resolved by hand\n"
    );
    assert_eq!(git(&repo, &["show", ":t.txt"]), "staged");
    assert_eq!(
        fs::read_to_string(repo.join("t.txt")).expect("read"),
        "staged\nunstaged\n"
    );
    assert_eq!(
        git(&repo, &["log", "--format=%s", "-1", "HEAD~1~1"]),
        "target, reworded"
    );
    // The branch moved with a reflog entry; HEAD's reflog says it too.
    assert!(
        git(&repo, &["reflog", "-1", "--format=%gs", "main"])
            .starts_with("reword: target, reworded")
    );
    // Undo does not treat a reword as a commit to take back.
    undo(root(&repo)).expect_err("undo of a reword");
}

#[test]
fn reword_keeps_the_raw_message_of_the_other_commits() {
    let area = TestArea::new("reword_raw");
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "base");
    let target = commit_file(&repo, "b.txt", "b\n", "target");
    // A message git would clean up if it went through `commit -m`: comment-like lines, trailing
    // spaces, no final newline. A rewrite must copy it byte for byte.
    fs::write(repo.join("c.txt"), "c\n").expect("write");
    git(&repo, &["add", "c.txt"]);
    let tree = git(&repo, &["write-tree"]);
    let parent = git(&repo, &["rev-parse", "HEAD"]);
    let raw = "## Summary  \n#123 kept\n\n\nbody without final newline";
    let child = common::git()
        .args(["commit-tree", &tree, "-p", &parent])
        .current_dir(&repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(raw.as_bytes())?;
            child.wait_with_output()
        })
        .expect("commit-tree");
    let id = String::from_utf8_lossy(&child.stdout).trim().to_string();
    git(&repo, &["update-ref", "refs/heads/main", &id]);
    git(&repo, &["reset", "-q"]);

    reword_commit(root(&repo), &target, "target, reworded").expect("reword");
    let after = git_output(&repo, &["cat-file", "commit", "HEAD"]).stdout;
    let after = String::from_utf8_lossy(&after);
    assert!(after.ends_with(&format!("\n\n{raw}")), "{after}");
}

#[test]
fn reword_works_in_a_sha256_repository() {
    // Ids that aren't SHA-1 are not computed in process: each commit is written in turn.
    let area = TestArea::new("reword_sha256");
    let repo = area.path().join("repo");
    fs::create_dir_all(&repo).expect("create repo");
    if !git_output(
        &repo,
        &["init", "-q", "-b", "main", "--object-format=sha256"],
    )
    .status
    .success()
    {
        return; // a git without SHA-256 support
    }
    git(&repo, &["config", "user.name", "CtrlGit E2E"]);
    git(
        &repo,
        &["config", "user.email", "ctrlgit-e2e@example.invalid"],
    );
    git(&repo, &["config", "core.autocrlf", "false"]);
    commit_file(&repo, "a.txt", "a\n", "base");
    let target = commit_file(&repo, "b.txt", "b\n", "target");
    commit_file(&repo, "c.txt", "c\n", "after");
    let tree = git(&repo, &["rev-parse", "HEAD^{tree}"]);

    reword_commit(root(&repo), &target, "target, reworded").expect("reword");
    assert_eq!(
        git(&repo, &["log", "--format=%s"]),
        "after\ntarget, reworded\nbase"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD^{tree}"]), tree);
    git(&repo, &["fsck", "--no-progress"]);
}

/// Installs hooks like a company JIRA policy: the branch name must be readable (it is not on a
/// detached HEAD) and the message must carry the branch's issue id.
fn install_jira_hooks(repo: &Path) {
    let hooks = repo.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    let scripts = [
        (
            "prepare-commit-msg",
            "#!/bin/sh\ngit symbolic-ref HEAD >/dev/null || { echo 'No branch name...detached HEAD?'; exit 1; }\n",
        ),
        (
            "commit-msg",
            "#!/bin/sh\nid=$(git symbolic-ref --short HEAD | sed -n 's/.*\\(GEN-[0-9]*\\).*/\\1/p')\ngrep -q \"$id\" \"$1\" || { echo \"wrong JIRA id, the correct id is $id\"; exit 1; }\n",
        ),
    ];
    for (name, script) in scripts {
        let path = hooks.join(name);
        fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

#[test]
fn replaying_commits_runs_the_hooks_as_git_does_and_can_skip_them() {
    use ctrlgit_core::git::exec::set_skip_hooks_when_replaying;
    use ctrlgit_core::ops::{continue_operation, continue_operation_without_hooks};
    let area = TestArea::new("replay_hooks");
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "base");
    git(&repo, &["checkout", "-q", "-b", "feature/GEN-1"]);
    let first = commit_file(&repo, "b.txt", "b\n", "GEN-1: first");
    commit_file(&repo, "c.txt", "c\n", "GEN-1: second");
    git(&repo, &["checkout", "-q", "-b", "fix/GEN-2", "main"]);
    let other = commit_file(&repo, "d.txt", "d\n", "GEN-2: fix from another issue");
    let conflicting = commit_file(&repo, "c.txt", "theirs\n", "GEN-2: touches c");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "m.txt", "m\n", "main moves on");
    git(&repo, &["checkout", "-q", "feature/GEN-1"]);
    install_jira_hooks(&repo);
    // The hooks do apply to a commit made on the branch.
    fs::write(repo.join("e.txt"), "e\n").unwrap();
    git(&repo, &["add", "e.txt"]);
    assert!(
        !git_output(&repo, &["commit", "-qm", "no issue id"])
            .status
            .success(),
        "the hook is active"
    );
    git(&repo, &["reset", "-q", "--hard"]);

    // Rewording rewrites the commits without replaying them: no hook is involved.
    reword_commit(root(&repo), &first, "GEN-1: first, reworded").expect("reword despite the hooks");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s", "HEAD~1"]),
        "GEN-1: first, reworded"
    );
    assert_eq!(git(&repo, &["branch", "--show-current"]), "feature/GEN-1");

    // As with git, a rebase runs prepare-commit-msg, which fails on the detached HEAD. They used
    // to be skipped for every rebase (docs/reviews/GIT_SEMANTICS_AUDIT.md, 7).
    rebase(root(&repo), "main", None).expect_err("the hook stops the rebase");
    assert!(
        ctrlgit_core::git::gitdir::detect_operation(&repo).is_some(),
        "the rebase is in progress"
    );
    continue_operation(root(&repo), "rebase", None).expect_err("the hook stops it again");
    continue_operation_without_hooks(root(&repo), "rebase", None)
        .expect("continue without the hooks");
    assert!(
        ctrlgit_core::git::gitdir::detect_operation(&repo).is_none(),
        "the rebase finished"
    );
    assert_eq!(git(&repo, &["branch", "--show-current"]), "feature/GEN-1");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s", "HEAD~2"]),
        "main moves on"
    );

    // A clean cherry-pick runs no commit-msg hook in git either.
    cherry_pick(root(&repo), &other).expect("cherry-pick");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"]),
        "GEN-2: fix from another issue"
    );

    // Continuing after a conflict runs commit-msg, which rejects the other issue's id.
    cherry_pick(root(&repo), &conflicting).expect_err("conflicts in c.txt");
    fs::write(repo.join("c.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    continue_operation(root(&repo), "cherry-pick", None).expect_err("commit-msg rejects GEN-2");
    continue_operation_without_hooks(root(&repo), "cherry-pick", None)
        .expect("continue without the hooks");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"]),
        "GEN-2: touches c"
    );
    assert_eq!(status(&repo), "");

    // With the setting on, replays skip the hooks from the start. (Process-wide: the other
    // tests of this binary install no hooks, so it changes nothing for them.)
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "n.txt", "n\n", "main again");
    git(&repo, &["checkout", "-q", "feature/GEN-1"]);
    set_skip_hooks_when_replaying(true);
    let result = rebase(root(&repo), "main", None);
    set_skip_hooks_when_replaying(false);
    result.expect("rebase without the hooks");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "feature/GEN-1");
}

#[test]
fn a_rebase_step_rescheduled_by_an_older_git_continues_without_hooks() {
    use ctrlgit_core::ops::continue_operation_without_hooks;
    let area = TestArea::new("replay_hooks_rescheduled");
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "base");
    git(&repo, &["checkout", "-q", "-b", "feature/GEN-1"]);
    commit_file(&repo, "b.txt", "b\n", "GEN-1: first\n\nwith a body");
    commit_file(&repo, "c.txt", "c\n", "GEN-1: second");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "m.txt", "m\n", "main moves on");
    git(&repo, &["checkout", "-q", "feature/GEN-1"]);
    install_jira_hooks(&repo);
    rebase(root(&repo), "main", None).expect_err("the hook stops the rebase");

    // Git before 2.56 puts the refused step back on the todo list and writes neither its message
    // nor stopped-sha; the changes stay staged. A newer git's stop is turned into that state.
    let dir = repo.join(".git/rebase-merge");
    if dir.join("stopped-sha").exists() {
        let done = fs::read_to_string(dir.join("done")).unwrap();
        let step = done.lines().last().unwrap();
        let todo = fs::read_to_string(dir.join("git-rebase-todo")).unwrap();
        fs::write(dir.join("git-rebase-todo"), format!("{step}\n{todo}")).unwrap();
        for file in ["message", "stopped-sha", "patch"] {
            let _ = fs::remove_file(dir.join(file));
        }
    }
    assert_ne!(status(&repo), "", "the step's changes are staged");

    continue_operation_without_hooks(root(&repo), "rebase", None)
        .expect("continue without the hooks");
    assert!(
        ctrlgit_core::git::gitdir::detect_operation(&repo).is_none(),
        "the rebase finished"
    );
    assert_eq!(git(&repo, &["branch", "--show-current"]), "feature/GEN-1");
    assert_eq!(
        git(&repo, &["log", "--format=%s", "main~1..HEAD"]),
        "GEN-1: second\nGEN-1: first\nmain moves on"
    );
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%b", "HEAD~1"]),
        "with a body"
    );
    assert_eq!(status(&repo), "");
}

#[test]
fn history_shows_commits_replayed_on_a_detached_head() {
    let area = TestArea::new("detached_history");
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "base");
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    commit_file(&repo, "b.txt", "b\n", "topic one");
    commit_file(&repo, "a.txt", "topic\n", "topic two");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "a.txt", "main\n", "main change");
    git(&repo, &["checkout", "-q", "topic"]);

    // The rebase replays "topic one" on a detached HEAD, then stops at the conflict.
    rebase(root(&repo), "main", None).expect_err("conflicts in a.txt");
    let replayed = git(&repo, &["rev-parse", "HEAD"]);
    let state = assemble_repo_state(root(&repo), 100, None, None, &CtrlGitConfig::default())
        .expect("state");
    assert!(
        state.rows.iter().any(|row| row.hash == replayed),
        "the commit replayed so far is in the graph"
    );
    rebase_abort(root(&repo)).unwrap();
}

fn step(hash: &str, action: RebaseAction, message: Option<&str>) -> PlanStep {
    PlanStep {
        hash: hash.to_string(),
        action,
        message: message.map(Into::into),
        exec: None,
    }
}

#[test]
fn interactive_cherry_pick_reorders_rewords_squashes_and_drops_onto_head() {
    let area = TestArea::new("interactive_cherry_pick");
    let repo = area.repo("pick");
    commit_file(&repo, "base.txt", "base\n", "base");
    git(&repo, &["checkout", "-qb", "topic"]);
    let first = commit_file(&repo, "first.txt", "first\n", "first");
    let second = commit_file(&repo, "second.txt", "second\n", "second");
    let third = commit_file(&repo, "third.txt", "third\n", "third");
    let fourth = commit_file(&repo, "fourth.txt", "fourth\n", "fourth");
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("base.txt"), "uncommitted\n").unwrap();

    let plan = cherry_pick_plan(
        root(&repo),
        &[third.clone(), first.clone(), fourth.clone(), second.clone()],
    )
    .expect("plan the cherry-pick");
    let order: Vec<&str> = plan.iter().map(|commit| commit.subject()).collect();
    assert_eq!(
        order,
        ["first", "second", "third", "fourth"],
        "oldest first"
    );

    run_interactive_rebase(
        root(&repo),
        &RebaseTarget::OntoHead,
        &[
            step(
                &third,
                RebaseAction::Reword,
                Some("third, reworded\n\nwith a body"),
            ),
            step(&first, RebaseAction::Pick, None),
            step(&second, RebaseAction::Squash, None),
            step(&fourth, RebaseAction::Drop, None),
        ],
    )
    .expect("run the interactive cherry-pick");

    assert_eq!(git(&repo, &["symbolic-ref", "--short", "HEAD"]), "main");
    assert_eq!(
        git(&repo, &["log", "--format=%s", "main"]),
        "first\nthird, reworded\nbase"
    );
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%B", "HEAD~1"]),
        "third, reworded\n\nwith a body"
    );
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%B"]),
        "first\n\nsecond",
        "squash keeps both messages"
    );
    assert!(repo.join("second.txt").exists());
    assert!(!repo.join("fourth.txt").exists());
    assert_eq!(
        fs::read_to_string(repo.join("base.txt")).unwrap(),
        "uncommitted\n",
        "changes are restored"
    );
    let git_dir = git(&repo, &["rev-parse", "--absolute-git-dir"]);
    assert!(
        !Path::new(&git_dir).join("ctrlgit-rebase").exists(),
        "work files are removed"
    );
}

#[test]
fn branch_rebase_rewords_several_older_commits_and_keeps_their_content() {
    let area = TestArea::new("interactive_branch_rebase");
    let repo = area.repo("reword");
    let root_commit = commit_file(&repo, "a.txt", "a\n", "root");
    let second = commit_file(&repo, "b.txt", "b\n", "second");
    let third = commit_file(&repo, "c.txt", "c\n", "third");
    let tree = git(&repo, &["rev-parse", "HEAD^{tree}"]);

    let (base, plan) = branch_rebase_plan(root(&repo), &[second.clone(), third.clone()])
        .expect("plan from the oldest selected commit");
    assert_eq!(base.as_deref(), Some(root_commit.as_str()));
    assert_eq!(
        plan.iter().map(|c| c.hash.as_str()).collect::<Vec<_>>(),
        [second.as_str(), third.as_str()]
    );

    run_interactive_rebase(
        root(&repo),
        &RebaseTarget::Branch { base },
        &[
            step(&second, RebaseAction::Reword, Some("second, reworded")),
            step(&third, RebaseAction::Reword, Some("third, reworded")),
        ],
    )
    .expect("reword both commits");
    assert_eq!(
        git(&repo, &["log", "--format=%s"]),
        "third, reworded\nsecond, reworded\nroot"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD^{tree}"]), tree);

    // From the root commit, with nothing before it.
    let (base, plan) = branch_rebase_plan(root(&repo), std::slice::from_ref(&root_commit))
        .expect("plan from root");
    assert_eq!(base, None);
    assert_eq!(plan.len(), 3);
    let mut steps: Vec<PlanStep> = plan
        .iter()
        .map(|c| step(&c.hash, RebaseAction::Pick, None))
        .collect();
    steps[0] = step(&plan[0].hash, RebaseAction::Reword, Some("new root"));
    steps[2].action = RebaseAction::Squash;
    run_interactive_rebase(root(&repo), &RebaseTarget::Branch { base }, &steps)
        .expect("rebase from the root");
    assert_eq!(
        git(&repo, &["log", "--format=%s"]),
        "second, reworded\nnew root"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD^{tree}"]), tree);
}

#[test]
fn a_rebase_plan_made_before_the_branch_changed_is_refused() {
    let area = TestArea::new("interactive_rebase_stale_plan");
    let repo = area.repo("stale");
    commit_file(&repo, "a.txt", "a\n", "root");
    let second = commit_file(&repo, "b.txt", "b\n", "second");
    let (base, plan) =
        branch_rebase_plan(root(&repo), std::slice::from_ref(&second)).expect("plan");
    let steps: Vec<PlanStep> = plan
        .iter()
        .map(|c| step(&c.hash, RebaseAction::Reword, Some("second, reworded")))
        .collect();

    // A commit arrives while the plan is open: git would drop it, since the todo leaves it out.
    let late = commit_file(&repo, "late.txt", "late\n", "late commit");
    let error = run_interactive_rebase(
        root(&repo),
        &RebaseTarget::Branch { base: base.clone() },
        &steps,
    )
    .expect_err("a plan without the new commit is refused");
    assert!(
        error
            .to_string()
            .contains("1 commit(s) on it are not in the plan"),
        "{error}"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), late);
    assert_eq!(
        git(&repo, &["log", "--format=%s"]),
        "late commit\nsecond\nroot"
    );

    // Another branch checked out meanwhile is not rewritten with the plan's commits.
    git(&repo, &["checkout", "-qb", "other", "HEAD~2"]);
    let other = commit_file(&repo, "o.txt", "o\n", "other work");
    let error = run_interactive_rebase(
        root(&repo),
        &RebaseTarget::Branch { base: base.clone() },
        &steps,
    )
    .expect_err("the plan of another branch is refused");
    assert!(error.to_string().contains("branch changed"), "{error}");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), other);

    // A plan that matches the branch runs.
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["reset", "-q", "--hard", &second]);
    run_interactive_rebase(root(&repo), &RebaseTarget::Branch { base }, &steps)
        .expect("the plan fits the branch");
    assert_eq!(
        git(&repo, &["log", "--format=%s"]),
        "second, reworded\nroot"
    );
}

#[test]
fn interactive_rebase_stops_on_a_conflict_and_finishes_rewording_after_continue() {
    let area = TestArea::new("interactive_rebase_conflict");
    let repo = area.repo("conflict");
    commit_file(&repo, "file.txt", "base\n", "base");
    git(&repo, &["checkout", "-qb", "topic"]);
    let theirs = commit_file(&repo, "file.txt", "topic\n", "topic change");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "file.txt", "main\n", "main change");

    let error = run_interactive_rebase(
        root(&repo),
        &RebaseTarget::OntoHead,
        &[step(
            &theirs,
            RebaseAction::Reword,
            Some("resolved and reworded"),
        )],
    )
    .expect_err("the pick conflicts");
    assert!(error.to_string().contains("conflict"), "{error}");
    assert!(
        get_unresolved_conflict_paths(root(&repo))
            .expect("conflicts")
            .contains(&"file.txt".to_string())
    );

    fs::write(repo.join("file.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "file.txt"]);
    rebase_continue(root(&repo)).expect("continue after resolving");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"]),
        "resolved and reworded"
    );
    assert_eq!(git(&repo, &["symbolic-ref", "--short", "HEAD"]), "main");

    let merge_parent = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "-qb", "side", "HEAD~1"]);
    commit_file(&repo, "side.txt", "side\n", "side");
    git(&repo, &["checkout", "-q", "main"]);
    git(
        &repo,
        &["merge", "-q", "--no-ff", "-m", "merge side", "side"],
    );
    let error = branch_rebase_plan(root(&repo), &[merge_parent]).expect_err("merges are refused");
    assert!(error.to_string().contains("merge"), "{error}");
}

/// A whole search: the bad commit alone asks for a good one, then every answer narrows the
/// candidates until the commit that broke the file is found, and reset goes back to the branch.
#[test]
fn bisect_finds_the_first_bad_commit_step_by_step() {
    let area = TestArea::new("bisect_search");
    let repo = area.repo("repo");
    let mut commits = Vec::new();
    for i in 1..=8 {
        let content = format!("{}\nstep {i}\n", if i < 6 { "works" } else { "broken" });
        commits.push(commit_file(
            &repo,
            &format!("step{i}.txt"),
            "x\n",
            &format!("step {i}"),
        ));
        commit_file(
            &repo,
            "state.txt",
            &content,
            &format!("state after step {i}"),
        );
    }
    let head = git(&repo, &["rev-parse", "HEAD"]);
    // The first commit that writes "broken".
    let first_bad = git(
        &repo,
        &[
            "log",
            "--format=%H",
            "--reverse",
            "-S",
            "broken",
            "--",
            "state.txt",
        ],
    )
    .lines()
    .next()
    .expect("the breaking commit")
    .to_string();
    assert!(
        bisect_view(root(&repo)).expect("read").is_none(),
        "no bisect yet"
    );

    bisect_start(root(&repo), &head, None).expect("start with HEAD bad");
    let view = bisect_view(root(&repo))
        .expect("read")
        .expect("in progress");
    assert_eq!(view.phase, BisectPhase::NeedGood);
    assert_eq!(view.rows[0].1, BisectMark::Bad);
    assert!(
        view.rows[1..]
            .iter()
            .all(|(_, mark)| *mark == BisectMark::Pickable)
    );

    bisect_mark(root(&repo), BisectVerdict::Good, Some(&commits[0]))
        .expect("mark the first step good");
    let mut answers = 0;
    loop {
        let view = bisect_view(root(&repo))
            .expect("read")
            .expect("in progress");
        match view.phase {
            BisectPhase::Testing { remaining, steps } => {
                assert!(remaining > 0 && steps > 0);
                let current = view.current.expect("a commit checked out");
                assert!(
                    view.rows
                        .iter()
                        .any(|(c, mark)| c.hash == current.hash && *mark == BisectMark::Untested),
                    "the commit to test is an untested candidate"
                );
                let broken = fs::read_to_string(repo.join("state.txt"))
                    .unwrap_or_default()
                    .starts_with("broken");
                let verdict = if broken {
                    BisectVerdict::Bad
                } else {
                    BisectVerdict::Good
                };
                bisect_mark(root(&repo), verdict, None).expect("answer");
                answers += 1;
                assert!(answers < 10, "the search converges");
            }
            BisectPhase::Found { hash } => {
                assert_eq!(hash, first_bad);
                assert!(
                    view.rows
                        .iter()
                        .any(|(c, mark)| c.hash == first_bad && *mark == BisectMark::Bad)
                );
                break;
            }
            other => panic!("unexpected phase {other:?}"),
        }
    }
    assert!(answers <= 5, "{answers} answers for 16 commits");

    bisect_reset(root(&repo)).expect("reset");
    assert!(bisect_view(root(&repo)).expect("read").is_none());
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
}

/// The git commands run in `repo` since log entry `after`.
fn commands_since(repo: &Path, after: u64) -> Vec<String> {
    ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > after && Path::new(&entry.repo_path) == repo)
        .map(|entry| entry.command)
        .collect()
}

/// The highest id logged so far, not the last entry's: an id is taken before its entry goes
/// into the log, so under load another test's command can land after one of this test with a
/// lower id.
fn last_command_id() -> u64 {
    ctrlgit_core::get_git_command_log()
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(0)
}

#[test]
fn discarding_many_files_runs_a_few_git_commands() {
    // On Windows a git process can cost a second: discarding a selection must not start two
    // per file.
    let area = TestArea::new("discard_many");
    let repo = area.repo("repo");
    let root = root(&repo);
    for i in 0..40 {
        fs::create_dir_all(repo.join("src")).expect("create src");
        fs::write(repo.join(format!("src/tracked_{i}.txt")), "committed\n").expect("write tracked");
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);

    let mut selection = Vec::new();
    for i in 0..40 {
        fs::write(repo.join(format!("src/tracked_{i}.txt")), "edited\n").expect("edit tracked");
        selection.push(format!("src/tracked_{i}.txt"));
    }
    for i in 0..20 {
        fs::write(repo.join(format!("new_{i}.txt")), "new\n").expect("write untracked");
        selection.push(format!("new_{i}.txt"));
    }
    fs::create_dir_all(repo.join("new_dir/inner")).expect("create untracked dir");
    fs::write(repo.join("new_dir/inner/file.txt"), "new\n").expect("write untracked dir file");
    selection.push("new_dir/".to_string());
    fs::write(repo.join("staged new [x].txt"), "staged\n").expect("write staged new");
    git(&repo, &["add", "--", "staged new [x].txt"]);
    selection.push("staged new [x].txt".to_string());
    fs::write(repo.join("kept.txt"), "not selected\n").expect("write kept file");

    let before = last_command_id();
    discard_files(root, &selection).expect("discard the selection");
    let commands = commands_since(&repo, before);
    // `ls-files --stage` and `--with-tree`, the restore and the clean; and, for the untracked
    // folder among them, what is untracked and ignored in it (`ls-files --others`, twice): what
    // the discard reads it deletes before it runs (the restructuring's phase 2), as it did with
    // the bin on. A file given exactly costs none.
    assert!(
        commands.len() <= 6,
        "{} git commands: {commands:?}",
        commands.len()
    );

    assert_eq!(
        status(&repo),
        "?? kept.txt",
        "only the unselected file is left"
    );
    assert_eq!(
        fs::read_to_string(repo.join("src/tracked_7.txt")).expect("read restored file"),
        "committed\n"
    );
    assert!(!repo.join("new_3.txt").exists());
    assert!(!repo.join("new_dir").exists());
    assert!(!repo.join("staged new [x].txt").exists());
}

#[test]
fn discard_unstaged_keeps_the_staged_part() {
    // Discard from the unstaged list used to run `restore --source=HEAD --staged --worktree`,
    // throwing away what was staged as well (docs/reviews/GIT_SEMANTICS_AUDIT.md, 4).
    let area = TestArea::new("discard_unstaged");
    let repo = area.repo("repo");
    let root = root(&repo);
    commit_file(&repo, "f.txt", "one\n", "base");
    commit_file(&repo, "gone.txt", "gone\n", "gone");
    fs::write(repo.join("f.txt"), "one\nstaged\n").expect("edit");
    git(&repo, &["add", "f.txt"]);
    fs::write(repo.join("f.txt"), "one\nstaged\nunstaged\n").expect("edit again");
    // A new file staged and edited again goes back to its staged version.
    fs::write(repo.join("new.txt"), "staged new\n").expect("write new");
    git(&repo, &["add", "new.txt"]);
    fs::write(repo.join("new.txt"), "staged new\nedited\n").expect("edit new");
    // A file deleted from the folder only comes back; an untracked one is deleted.
    fs::remove_file(repo.join("gone.txt")).expect("delete");
    fs::write(repo.join("scratch.txt"), "scratch\n").expect("write untracked");
    fs::write(repo.join("kept.txt"), "kept\n").expect("write kept");

    let selection: Vec<String> = ["f.txt", "new.txt", "gone.txt", "scratch.txt"]
        .map(String::from)
        .to_vec();
    let before = last_command_id();
    discard_unstaged_files(root, &selection).expect("discard unstaged changes");
    assert!(
        commands_since(&repo, before).len() <= 3,
        "{:?}",
        commands_since(&repo, before)
    );

    assert_eq!(
        fs::read_to_string(repo.join("f.txt")).expect("read"),
        "one\nstaged\n"
    );
    assert_eq!(
        git(&repo, &["show", ":f.txt"]),
        "one\nstaged",
        "the staged change is kept"
    );
    assert_eq!(
        fs::read_to_string(repo.join("new.txt")).expect("read"),
        "staged new\n"
    );
    assert_eq!(
        fs::read_to_string(repo.join("gone.txt")).expect("read"),
        "gone\n"
    );
    assert!(!repo.join("scratch.txt").exists());
    assert_eq!(status(&repo), "M  f.txt\nA  new.txt\n?? kept.txt");
}

/// The list of unstaged files as the UI reads it, which *Discard all* there hands over.
fn unstaged_list(repo: &Path) -> Vec<ctrlgit_core::types::FileChange> {
    assemble_repo_state(root(repo), 1, None, None, &CtrlGitConfig::default())
        .expect("read the working changes")
        .working
        .unstaged
}

#[test]
fn discard_all_of_the_unstaged_list_keeps_what_is_staged() {
    // It used to run `reset HEAD`, `checkout -- .` and `clean -fd`, which threw the staged
    // changes away too (docs/reviews/GIT_SEMANTICS_AUDIT.md, 4b).
    let area = TestArea::new("discard_all_unstaged");
    let repo = area.repo("repo");
    commit_file(
        &repo, "f.txt", "one
", "base",
    );
    commit_file(
        &repo, "gone.txt", "gone
", "gone",
    );
    commit_file(
        &repo, "same.txt", "same
", "same",
    );
    // Staged, then changed again: the staged version stays.
    fs::write(
        repo.join("f.txt"),
        "one
staged
",
    )
    .expect("edit");
    git(&repo, &["add", "f.txt"]);
    fs::write(
        repo.join("f.txt"),
        "one
staged
unstaged
",
    )
    .expect("edit again");
    // Only staged: not in the list, left alone.
    fs::write(
        repo.join("only_staged.txt"),
        "staged only
",
    )
    .expect("write");
    git(&repo, &["add", "only_staged.txt"]);
    // Deleted from the folder: back. Untracked, a folder of them too: deleted.
    fs::remove_file(repo.join("gone.txt")).expect("delete");
    fs::write(
        repo.join("scratch.txt"),
        "scratch
",
    )
    .expect("write untracked");
    fs::create_dir_all(repo.join("new_dir/deeper")).expect("create dir");
    fs::write(
        repo.join("new_dir/deeper/n.txt"),
        "n
",
    )
    .expect("write untracked in dir");
    // Added with `git add -N`: all of it is unstaged, so it goes as an untracked file does.
    fs::write(
        repo.join("intent.txt"),
        "intent
",
    )
    .expect("write");
    git(&repo, &["add", "-N", "intent.txt"]);
    // A rename in the working tree: the new name was added with -N, the old one deleted.
    fs::rename(repo.join("same.txt"), repo.join("moved.txt")).expect("move");
    git(&repo, &["add", "-N", "moved.txt"]);

    let list = unstaged_list(&repo);
    assert!(
        list.iter()
            .any(|f| f.path == "intent.txt" && f.status == "A"),
        "{list:?}"
    );
    let before = last_command_id();
    discard_unstaged_changes(root(&repo), &list).expect("discard all unstaged");
    let commands = commands_since(&repo, before);
    // At most `rm --cached`, `restore`, `clean`, the look for the repositories it kept and,
    // as an untracked file is listed, the untracked folders where a broken repository could be
    // (plan after review 2026-11-25, phase 7); and, with the bin off, the one `git diff` of the
    // deleted files that tells what stands where git writes a file (code review 2026-11-26,
    // section 13, R1 and R2: with the bin on, the bin's own `git diff` tells).
    assert!(commands.len() <= 6, "{commands:?}");

    assert_eq!(
        status(&repo),
        "M  f.txt
A  only_staged.txt"
    );
    assert_eq!(
        git(&repo, &["show", ":f.txt"]),
        "one
staged",
        "staged change kept"
    );
    assert_eq!(
        fs::read_to_string(repo.join("f.txt")).expect("read"),
        "one
staged
"
    );
    assert_eq!(
        fs::read_to_string(repo.join("only_staged.txt")).expect("read"),
        "staged only
"
    );
    assert_eq!(
        fs::read_to_string(repo.join("gone.txt")).expect("read"),
        "gone
"
    );
    assert_eq!(
        fs::read_to_string(repo.join("same.txt")).expect("read"),
        "same
"
    );
    for gone in ["scratch.txt", "new_dir", "intent.txt", "moved.txt"] {
        assert!(!repo.join(gone).exists(), "{gone} is deleted");
    }
}

#[test]
fn discard_all_of_the_unstaged_list_leaves_conflicts_and_works_before_the_first_commit() {
    // A conflict is not in the list: `--ignore-unmerged` leaves it, markers and all.
    let area = TestArea::new("discard_all_unstaged_edges");
    let repo = area.repo("repo");
    commit_file(
        &repo, "c.txt", "base
", "base",
    );
    commit_file(
        &repo, "o.txt", "other
", "other",
    );
    git(&repo, &["checkout", "-qb", "side"]);
    commit_file(
        &repo, "c.txt", "side
", "side",
    );
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(
        &repo, "c.txt", "main
", "main",
    );
    assert!(
        common::git()
            .args(["merge", "side"])
            .current_dir(&repo)
            .output()
            .expect("run git merge")
            .status
            .code()
            != Some(0)
    );
    fs::write(
        repo.join("o.txt"),
        "other
edited
",
    )
    .expect("edit");
    discard_unstaged_changes(root(&repo), &unstaged_list(&repo)).expect("discard");
    assert_eq!(status(&repo), "UU c.txt");
    assert!(
        fs::read_to_string(repo.join("c.txt"))
            .expect("read")
            .contains("<<<<<<<")
    );
    assert_eq!(
        fs::read_to_string(repo.join("o.txt")).expect("read"),
        "other
"
    );

    // Before the first commit, with nothing in the index: only the untracked files go.
    let unborn = area.repo("unborn");
    fs::write(
        unborn.join("u.txt"),
        "u
",
    )
    .expect("write");
    discard_unstaged_changes(root(&unborn), &unstaged_list(&unborn)).expect("discard unborn");
    assert_eq!(status(&unborn), "");
    // And a staged file edited again goes back to what is staged.
    fs::write(
        unborn.join("s.txt"),
        "s
",
    )
    .expect("write");
    git(&unborn, &["add", "s.txt"]);
    fs::write(
        unborn.join("s.txt"),
        "s
more
",
    )
    .expect("edit");
    discard_unstaged_changes(root(&unborn), &unstaged_list(&unborn)).expect("discard unborn");
    assert_eq!(
        fs::read_to_string(unborn.join("s.txt")).expect("read"),
        "s
"
    );
    assert_eq!(status(&unborn), "A  s.txt");
}

#[test]
fn discard_all_of_the_unstaged_list_leaves_untracked_files_it_does_not_show() {
    // With `status.showUntrackedFiles=no` the list shows no untracked file: none is deleted,
    // but a file added with -N still goes.
    let area = TestArea::new("discard_all_unstaged_hidden");
    let repo = area.repo("repo");
    commit_file(
        &repo, "f.txt", "one
", "base",
    );
    git(&repo, &["config", "status.showUntrackedFiles", "no"]);
    fs::write(
        repo.join("f.txt"),
        "one
edited
",
    )
    .expect("edit");
    fs::write(
        repo.join("hidden.txt"),
        "hidden
",
    )
    .expect("write");
    fs::write(
        repo.join("intent.txt"),
        "intent
",
    )
    .expect("write");
    git(&repo, &["add", "-N", "intent.txt"]);
    let list = unstaged_list(&repo);
    assert!(!list.iter().any(|f| f.status == "?"), "{list:?}");
    discard_unstaged_changes(root(&repo), &list).expect("discard");
    assert_eq!(
        fs::read_to_string(repo.join("f.txt")).expect("read"),
        "one
"
    );
    assert!(
        repo.join("hidden.txt").exists(),
        "an untracked file not shown stays"
    );
    assert!(!repo.join("intent.txt").exists());
}

#[test]
fn discard_all_of_the_unstaged_list_refuses_a_file_with_staged_content() {
    // Listed as added with -N, then given content of its own in the index (by another tool,
    // while the dialog was open): `git rm --cached` refuses, and nothing is discarded.
    let area = TestArea::new("discard_all_unstaged_refused");
    let repo = area.repo("repo");
    commit_file(
        &repo, "f.txt", "one
", "base",
    );
    fs::write(
        repo.join("f.txt"),
        "one
unstaged
",
    )
    .expect("edit");
    fs::write(
        repo.join("intent.txt"),
        "intent
",
    )
    .expect("write");
    git(&repo, &["add", "-N", "intent.txt"]);
    let list = unstaged_list(&repo);
    git(&repo, &["add", "intent.txt"]);
    fs::write(
        repo.join("intent.txt"),
        "intent
more
",
    )
    .expect("edit");
    let before = status(&repo);

    assert!(discard_unstaged_changes(root(&repo), &list).is_err());
    assert_eq!(status(&repo), before, "nothing changed");
    assert_eq!(git(&repo, &["show", ":intent.txt"]), "intent");
    assert_eq!(
        fs::read_to_string(repo.join("f.txt")).expect("read"),
        "one
unstaged
"
    );
}

#[test]
fn discard_unstaged_works_before_the_first_commit() {
    let area = TestArea::new("discard_unstaged_unborn");
    let repo = area.repo("repo");
    fs::write(repo.join("a.txt"), "staged\n").expect("write");
    git(&repo, &["add", "a.txt"]);
    fs::write(repo.join("a.txt"), "staged\nmore\n").expect("edit");
    discard_unstaged_files(root(&repo), &["a.txt".to_string()]).expect("discard");
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).expect("read"),
        "staged\n"
    );
    assert_eq!(status(&repo), "A  a.txt");
}

#[test]
fn staging_thousands_of_long_paths_fits_the_command_line() {
    // Windows stops a command line at 32767 characters; these paths add up to about 100 000.
    let area = TestArea::new("stage_many");
    let repo = area.repo("repo");
    let root = root(&repo);
    commit_file(&repo, "base.txt", "base\n", "base");
    let dir = "a_rather_long_directory_name/with_a_nested_folder";
    fs::create_dir_all(repo.join(dir)).expect("create nested folder");
    let paths: Vec<String> = (0..1500)
        .map(|i| format!("{dir}/file_with_a_long_name_{i:05}.txt"))
        .collect();
    for path in &paths {
        fs::write(repo.join(path), "x\n").expect("write file");
    }

    stage_files(root, &paths).expect("stage every file");
    let staged = git(&repo, &["diff", "--cached", "--name-only"]);
    assert_eq!(staged.lines().count(), paths.len());

    unstage_files(root, &paths).expect("unstage every file");
    assert!(git(&repo, &["diff", "--cached", "--name-only"]).is_empty());
}

#[test]
fn marking_many_conflicts_resolved_runs_a_few_git_commands() {
    // Opening, saving and marking conflicts read in process; staging many files is one `git add`.
    let area = TestArea::new("mark_many_resolved");
    let repo = area.repo("repo");
    let root = root(&repo);
    for i in 0..30 {
        fs::write(repo.join(format!("c{i}.txt")), "base\n").expect("write base");
    }
    fs::write(repo.join("gone.txt"), "base\n").expect("write base");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    for i in 0..30 {
        fs::write(repo.join(format!("c{i}.txt")), "incoming\n").expect("write incoming");
    }
    fs::write(repo.join("gone.txt"), "incoming\n").expect("write incoming");
    git(&repo, &["commit", "-qam", "incoming"]);
    git(&repo, &["checkout", "-q", "main"]);
    for i in 0..30 {
        fs::write(repo.join(format!("c{i}.txt")), "current\n").expect("write current");
    }
    git(&repo, &["rm", "-q", "gone.txt"]);
    git(&repo, &["commit", "-qam", "current"]);
    assert!(
        !git_output(&repo, &["merge", "incoming"]).status.success(),
        "the merge stops at conflicts"
    );

    let before = last_command_id();
    let versions = get_conflict_versions(root, "c3.txt").expect("read the versions");
    assert_eq!(versions.incoming.as_deref(), Some("incoming\n"));
    let (current, incoming) = get_merge_side_labels(root);
    assert!(
        current.ends_with("on main") && incoming.ends_with("on incoming"),
        "{current} / {incoming}"
    );
    assert_eq!(
        commands_since(&repo, before),
        Vec::<String>::new(),
        "opening a conflict reads in process"
    );

    let mut paths: Vec<String> = (0..30).map(|i| format!("c{i}.txt")).collect();
    for path in &paths[..29] {
        fs::write(repo.join(path), "resolved\n").expect("resolve");
    }
    fs::remove_file(repo.join("gone.txt")).expect("resolve by deleting");
    paths.push("gone.txt".into());
    let before = last_command_id();
    let failures = mark_conflicts_resolved(root, &paths);
    let commands = commands_since(&repo, before);
    // `git add`, `git rm`, and one `git check-attr` for the marker size of the file that still
    // looks conflicted.
    assert!(
        commands.len() <= 3,
        "{} git commands: {commands:?}",
        commands.len()
    );
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_eq!(
        failures[0].0, "c29.txt",
        "its conflict markers are still there"
    );
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list"),
        vec!["c29.txt".to_string()]
    );
    assert!(
        !status(&repo).contains("gone.txt"),
        "the deletion is staged: {}",
        status(&repo)
    );
}

#[test]
fn unstaging_works_before_the_first_commit() {
    let area = TestArea::new("unstage_unborn");
    let repo = area.repo("repo");
    let root = root(&repo);
    fs::write(repo.join("a.txt"), "a\n").expect("write a");
    fs::write(repo.join("b.txt"), "b\n").expect("write b");

    stage_all(root).expect("stage in unborn repository");
    unstage_files(root, &["a.txt".to_string()]).expect("unstage one file without HEAD");
    assert_eq!(status(&repo), "A  b.txt\n?? a.txt");

    unstage_all(root).expect("unstage everything without HEAD");
    assert_eq!(status(&repo), "?? a.txt\n?? b.txt");
}

#[test]
fn stage_and_unstage_take_paths_literally() {
    // `[id].tsx` is a glob that also matches `i.tsx` and `d.tsx`.
    let area = TestArea::new("literal_paths");
    let repo = area.repo("repo");
    let root = root(&repo);
    commit_file(&repo, "base.txt", "base\n", "base");
    for name in ["[id].tsx", "i.tsx", "d.tsx"] {
        fs::write(repo.join(name), "x\n").expect("write file");
    }

    stage_files(root, &["[id].tsx".to_string()]).expect("stage the bracketed file");
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "[id].tsx");

    stage_all(root).expect("stage everything");
    unstage_files(root, &["[id].tsx".to_string()]).expect("unstage the bracketed file");
    assert_eq!(
        git(&repo, &["diff", "--cached", "--name-only"]),
        "d.tsx\ni.tsx"
    );
}

/// A repository whose index holds `old.txt` renamed to `new.txt` with one more line.
fn staged_rename_repo(area: &TestArea) -> PathBuf {
    let repo = area.repo("repo");
    commit_file(&repo, "old.txt", "one\ntwo\nthree\nfour\nfive\n", "base");
    git(&repo, &["mv", "old.txt", "new.txt"]);
    fs::write(repo.join("new.txt"), "one\ntwo\nthree\nfour\nfive\nsix\n")
        .expect("edit renamed file");
    git(&repo, &["add", "new.txt"]);
    assert_eq!(status(&repo), "R  old.txt -> new.txt");
    repo
}

fn renamed() -> ctrlgit_core::FileChange {
    ctrlgit_core::FileChange {
        status: "R".into(),
        path: "new.txt".into(),
        old_path: Some("old.txt".into()),
    }
}

#[test]
fn a_staged_rename_is_diffed_against_its_old_name() {
    let area = TestArea::new("rename_diff");
    let repo = staged_rename_repo(&area);
    let diff = ctrlgit_core::get_change_diff(root(&repo), &DiffSource::Staged, &renamed())
        .expect("diff the rename");
    let added: Vec<&str> = diff
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .collect();
    assert_eq!(added, ["+six"], "only the new line is added:\n{diff}");
    assert!(
        !diff.contains("--- /dev/null"),
        "not shown as a new file:\n{diff}"
    );

    // The same between two commits, as the Compare view and a multi-commit selection read it.
    let base = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["commit", "-qm", "rename"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let files = get_compare_files(root(&repo), &base, &head).expect("compare files");
    let file = files
        .iter()
        .find(|f| f.path == "new.txt")
        .expect("renamed file listed");
    assert_eq!(file.old_path.as_deref(), Some("old.txt"));
    let diff = ctrlgit_core::get_compare_change_diff(root(&repo), &base, &head, file)
        .expect("compare diff of the rename");
    assert!(diff.contains("+six") && !diff.contains("+one"), "{diff}");
}

#[test]
fn a_staged_rename_is_unstaged_and_discarded_with_both_names() {
    let area = TestArea::new("rename_unstage");
    let repo = staged_rename_repo(&area);
    let root = root(&repo);
    let both = ["new.txt".to_string(), "old.txt".to_string()];

    unstage_files(root, &both).expect("unstage the rename");
    assert!(
        git(&repo, &["diff", "--cached", "--name-only"]).is_empty(),
        "nothing stays staged"
    );
    assert_eq!(status(&repo), "D old.txt\n?? new.txt");

    git(&repo, &["add", "-A"]);
    discard_files(root, &both).expect("discard the rename");
    assert!(status(&repo).is_empty(), "back to HEAD: {}", status(&repo));
    assert_eq!(
        fs::read_to_string(repo.join("old.txt")).unwrap(),
        "one\ntwo\nthree\nfour\nfive\n"
    );
    assert!(!repo.join("new.txt").exists());
}

fn selected(lines: &[(usize, usize)]) -> HashSet<(usize, usize)> {
    lines.iter().copied().collect()
}

#[test]
fn some_lines_of_new_and_deleted_files_are_staged_unstaged_and_discarded() {
    use ctrlgit_core::ops::{SelectedPatchMode, build_selected_patch};
    let area = TestArea::new("partial_new_deleted");
    let repo = area.repo("repo");
    let root = root(&repo);
    commit_file(&repo, "gone.txt", "a\nb\nc\n", "base");

    // Unstage the middle line of a staged new file: the other two stay staged.
    fs::write(repo.join("new.txt"), "l1\nl2\nl3\n").expect("write new file");
    git(&repo, &["add", "new.txt"]);
    let diff = get_file_diff(root, &DiffSource::Staged, "new.txt", "A").expect("staged diff");
    let patch = build_selected_patch(
        &diff,
        "new.txt",
        &selected(&[(0, 1)]),
        SelectedPatchMode::Unstage,
    )
    .expect("patch");
    unstage_selected_patch(root, &patch).expect("unstage one line of a new file");
    assert_eq!(git(&repo, &["show", ":new.txt"]), "l1\nl3");
    assert_eq!(
        fs::read_to_string(repo.join("new.txt")).unwrap(),
        "l1\nl2\nl3\n"
    );

    // Discard the middle line of an untracked file.
    fs::write(repo.join("untracked.txt"), "u1\nu2\nu3\n").expect("write untracked file");
    let diff =
        get_file_diff(root, &DiffSource::Unstaged, "untracked.txt", "?").expect("untracked diff");
    let patch = build_selected_patch(
        &diff,
        "untracked.txt",
        &selected(&[(0, 1)]),
        SelectedPatchMode::Discard,
    )
    .expect("patch");
    discard_selected_patch(root, &patch).expect("discard one line of an untracked file");
    assert_eq!(
        fs::read_to_string(repo.join("untracked.txt")).unwrap(),
        "u1\nu3\n"
    );

    // Stage the first line of a deletion: the file stays with the others.
    fs::remove_file(repo.join("gone.txt")).expect("delete file");
    let diff = get_file_diff(root, &DiffSource::Unstaged, "gone.txt", "D").expect("deletion diff");
    let patch = build_selected_patch(
        &diff,
        "gone.txt",
        &selected(&[(0, 0)]),
        SelectedPatchMode::Stage,
    )
    .expect("patch");
    stage_selected_patch(root, &patch).expect("stage part of a deletion");
    assert_eq!(git(&repo, &["show", ":gone.txt"]), "b\nc");

    // Every line of it: the file is deleted, not left empty.
    let diff =
        get_file_diff(root, &DiffSource::Unstaged, "gone.txt", "D").expect("rest of the deletion");
    let patch = build_selected_patch(
        &diff,
        "gone.txt",
        &selected(&[(0, 0), (0, 1)]),
        SelectedPatchMode::Stage,
    )
    .expect("patch");
    stage_selected_patch(root, &patch).expect("stage the rest of the deletion");
    assert!(status(&repo).contains("D  gone.txt"), "{}", status(&repo));

    // Unstage one line of the staged deletion: the index gets that line back.
    let diff = get_file_diff(root, &DiffSource::Staged, "gone.txt", "D").expect("staged deletion");
    let patch = build_selected_patch(
        &diff,
        "gone.txt",
        &selected(&[(0, 0)]),
        SelectedPatchMode::Unstage,
    )
    .expect("patch");
    unstage_selected_patch(root, &patch).expect("unstage part of a deletion");
    assert_eq!(git(&repo, &["show", ":gone.txt"]), "a");
}

/// The index content of `path`, exactly (`\r` and the last newline included).
fn index_bytes(repo: &Path, path: &str) -> Vec<u8> {
    let spec = format!(":{path}");
    let output = git_output(repo, &["show", &spec]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// Applies `mode` to the lines `lines` of the diff of `f.txt`, which goes from `base`
/// (committed) to `work` (the working tree; staged first for `Unstage`), and gives back the
/// index and the working tree after it.
fn apply_selection(
    name: &str,
    base: &str,
    work: &str,
    lines: &[(usize, usize)],
    mode: ctrlgit_core::ops::SelectedPatchMode,
) -> (String, String) {
    use ctrlgit_core::ops::{SelectedPatchMode, build_selected_patch};
    let area = TestArea::new(name);
    let repo = area.repo("repo");
    let root = root(&repo);
    git(&repo, &["config", "core.autocrlf", "false"]);
    commit_file(&repo, "f.txt", base, "base");
    fs::write(repo.join("f.txt"), work).expect("edit file");
    let source = if mode == SelectedPatchMode::Unstage {
        git(&repo, &["add", "f.txt"]);
        DiffSource::Staged
    } else {
        DiffSource::Unstaged
    };
    let diff = get_file_diff(root, &source, "f.txt", "M").expect("diff");
    let patch = build_selected_patch(&diff, "f.txt", &selected(lines), mode).expect("patch");
    match mode {
        SelectedPatchMode::Stage => stage_selected_patch(root, &patch),
        SelectedPatchMode::Unstage => unstage_selected_patch(root, &patch),
        SelectedPatchMode::Discard => discard_selected_patch(root, &patch),
    }
    .unwrap_or_else(|e| panic!("{name}: {e:?}\n{patch}"));
    let index = String::from_utf8(index_bytes(&repo, "f.txt")).expect("UTF-8 index");
    (
        index,
        fs::read_to_string(repo.join("f.txt")).expect("read file"),
    )
}

#[test]
fn a_selected_row_of_a_modification_is_staged_unstaged_or_discarded_in_its_place() {
    use ctrlgit_core::ops::SelectedPatchMode::{Discard, Stage, Unstage};
    // The hunk: 0 ` a`, 1 `-b`, 2 `-c`, 3 `+B`, 4 `+C`, 5 ` d`. Side by side, its rows are
    // `-b | +B` and `-c | +C`: the k-th removed line beside the k-th added one.
    let (base, work) = ("a\nb\nc\nd\n", "a\nB\nC\nd\n");
    // (name, selected lines, action, index after it, working tree after it)
    type Case<'a> = (
        &'a str,
        &'a [(usize, usize)],
        ctrlgit_core::ops::SelectedPatchMode,
        &'a str,
        &'a str,
    );
    let cases: &[Case] = &[
        // Staging: the index changes, the working tree stays.
        (
            "stage_row_1",
            &[(0, 1), (0, 3)],
            Stage,
            "a\nB\nc\nd\n",
            work,
        ),
        (
            "stage_row_2",
            &[(0, 2), (0, 4)],
            Stage,
            "a\nb\nC\nd\n",
            work,
        ),
        (
            "stage_all",
            &[(0, 1), (0, 2), (0, 3), (0, 4)],
            Stage,
            work,
            work,
        ),
        ("stage_removed_only", &[(0, 1)], Stage, "a\nc\nd\n", work),
        (
            "stage_added_only",
            &[(0, 4)],
            Stage,
            "a\nb\nc\nC\nd\n",
            work,
        ),
        // Unstaging all was staged: the index goes back for the selected rows only.
        (
            "unstage_row_1",
            &[(0, 1), (0, 3)],
            Unstage,
            "a\nb\nC\nd\n",
            work,
        ),
        (
            "unstage_row_2",
            &[(0, 2), (0, 4)],
            Unstage,
            "a\nB\nc\nd\n",
            work,
        ),
        // Discarding: the working tree goes back for the selected rows, the index stays.
        (
            "discard_row_1",
            &[(0, 1), (0, 3)],
            Discard,
            base,
            "a\nb\nC\nd\n",
        ),
        (
            "discard_row_2",
            &[(0, 2), (0, 4)],
            Discard,
            base,
            "a\nB\nc\nd\n",
        ),
        ("discard_added_only", &[(0, 3)], Discard, base, "a\nC\nd\n"),
        (
            "discard_removed_only",
            &[(0, 2)],
            Discard,
            base,
            "a\nB\nc\nC\nd\n",
        ),
    ];
    for &(name, lines, mode, index, file) in cases {
        let (got_index, got_file) = apply_selection(name, base, work, lines, mode);
        assert_eq!(got_index, index, "{name}: index");
        assert_eq!(got_file, file, "{name}: working tree");
    }

    // More added lines than removed: `-b | +X`, then `+Y` and `+Z` with nothing on the left.
    let (base, work) = ("a\nb\nc\n", "a\nX\nY\nZ\nc\n");
    let (index, _) = apply_selection("uneven_row_1", base, work, &[(0, 1), (0, 2)], Stage);
    assert_eq!(index, "a\nX\nc\n");
    let (index, _) = apply_selection("uneven_last", base, work, &[(0, 4)], Stage);
    assert_eq!(index, "a\nb\nZ\nc\n");
    let (_, file) = apply_selection("uneven_discard", base, work, &[(0, 1), (0, 2)], Discard);
    assert_eq!(file, "a\nb\nY\nZ\nc\n");
}

#[test]
fn selected_lines_keep_their_line_endings_and_whitespace() {
    use ctrlgit_core::ops::SelectedPatchMode::{Discard, Stage};
    // A CRLF file: the staged line keeps its `\r\n`, the others are untouched.
    let (base, work) = ("a\r\nb\r\nc\r\n", "a\r\nB\r\nC\r\n");
    let (index, _) = apply_selection("crlf_stage", base, work, &[(0, 1), (0, 3)], Stage);
    assert_eq!(index, "a\r\nB\r\nc\r\n");
    let (_, file) = apply_selection("crlf_discard", base, work, &[(0, 2), (0, 4)], Discard);
    assert_eq!(file, "a\r\nB\r\nc\r\n");

    // An LF file with a line that only changed to CRLF, and one with trailing spaces: what is
    // staged is the line as it is in the file.
    let (base, work) = ("a\nb\nc\n", "a\r\nb  \nc\n");
    let (index, _) = apply_selection("eol_change", base, work, &[(0, 0), (0, 2)], Stage);
    assert_eq!(index, "a\r\nb\nc\n");
    let (index, _) = apply_selection("trailing_spaces", base, work, &[(0, 1), (0, 3)], Stage);
    assert_eq!(index, "a\nb  \nc\n");
}

#[test]
fn lines_that_look_like_file_headers_are_staged_and_discarded_like_the_others() {
    use ctrlgit_core::ops::{SelectedPatchMode, build_selected_patch};
    let area = TestArea::new("header_like_lines");
    let repo = area.repo("repo");
    let root = root(&repo);
    // Removing `-- old` and adding `++ new` print as `--- old` and `+++ new` in the hunk.
    commit_file(&repo, "q.sql", "a\n-- old\nb\n", "base");
    fs::write(repo.join("q.sql"), "a\n++ new\nb\n-- extra\n").expect("edit file");
    let diff = get_file_diff(root, &DiffSource::Unstaged, "q.sql", "M").expect("diff");
    assert!(diff.contains("\n--- old\n+++ new\n"), "{diff}");

    let patch = build_selected_patch(
        &diff,
        "q.sql",
        &selected(&[(0, 1), (0, 2)]),
        SelectedPatchMode::Stage,
    )
    .expect("patch");
    stage_selected_patch(root, &patch).expect("stage the replaced line");
    assert_eq!(git(&repo, &["show", ":q.sql"]), "a\n++ new\nb");

    let diff = get_file_diff(root, &DiffSource::Unstaged, "q.sql", "M").expect("rest of the diff");
    let patch = build_selected_patch(
        &diff,
        "q.sql",
        &selected(&[(0, 3)]),
        SelectedPatchMode::Discard,
    )
    .expect("patch");
    discard_selected_patch(root, &patch).expect("discard the added line");
    assert_eq!(
        fs::read_to_string(repo.join("q.sql")).unwrap(),
        "a\n++ new\nb\n"
    );
}

#[test]
fn a_selection_reaching_the_root_commit_compares_from_the_empty_tree() {
    let area = TestArea::new("root_compare");
    let repo = area.repo("repo");
    let root = root(&repo);
    commit_file(&repo, "first.txt", "first\n", "root");
    let head = commit_file(&repo, "second.txt", "second\n", "second");

    let base = ctrlgit_core::EMPTY_TREE_SHA1;
    let files = get_compare_files(root, base, &head).expect("files since the empty tree");
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["first.txt", "second.txt"]);
    let source = DiffSource::Compare {
        from: base.to_string(),
        to: head,
    };
    let diff = get_file_diff(root, &source, "first.txt", "A").expect("diff of a root file");
    assert!(diff.contains("+first"), "{diff}");
}

/// `main` with `feature` merged into it (a merge commit adding `feature.txt`), and the
/// merge's hash.
fn repo_with_a_merge(area: &TestArea) -> (PathBuf, String) {
    let repo = area.repo("repo");
    commit_file(&repo, "base.txt", "base\n", "base");
    git(&repo, &["checkout", "-qb", "feature"]);
    commit_file(&repo, "feature.txt", "feature\n", "feature");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "main.txt", "main\n", "main");
    git(&repo, &["merge", "-q", "--no-ff", "--no-edit", "feature"]);
    let merge = git(&repo, &["rev-parse", "HEAD"]);
    (repo, merge)
}

#[test]
fn a_merge_commit_is_reverted_or_cherry_picked_against_the_chosen_parent() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 15: git refuses a merge without -m.
    let area = TestArea::new("merge_mainline");
    let (repo, merge) = repo_with_a_merge(&area);
    let root = root(&repo);

    let error =
        revert_multiple(root, std::slice::from_ref(&merge)).expect_err("a merge needs a parent");
    assert!(error.to_string().contains("is a merge"), "{error}");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), merge, "nothing changed");
    let merges = ctrlgit_core::ops::merge_commits_among(
        root,
        &[merge.clone(), git(&repo, &["rev-parse", "main~1"])],
    )
    .expect("read merges");
    assert_eq!(merges.len(), 1);
    assert_eq!(merges[0].1.len(), 2, "both parents, first parent first");
    assert_eq!(merges[0].1[0], git(&repo, &["rev-parse", "main~1"]));
    ctrlgit_core::ops::revert_with_mainline(root, std::slice::from_ref(&merge), Some(3))
        .expect_err("there is no third parent");

    // Parent 1, the branch it was merged into: what the merge brought goes away.
    ctrlgit_core::ops::revert_with_mainline(root, std::slice::from_ref(&merge), Some(1))
        .expect("revert the merge");
    assert!(!repo.join("feature.txt").exists());
    assert!(repo.join("main.txt").exists());
    assert_eq!(status(&repo), "");

    // Cherry-picked on another branch with parent 1: the merged branch's changes arrive.
    git(
        &repo,
        &["checkout", "-q", "-b", "elsewhere", &format!("{merge}~2")],
    );
    ctrlgit_core::ops::cherry_pick_with_mainline(root, std::slice::from_ref(&merge), Some(1))
        .expect("cherry-pick the merge");
    assert_eq!(
        fs::read_to_string(repo.join("feature.txt")).unwrap(),
        "feature\n"
    );
    assert!(!repo.join("main.txt").exists());
    assert_eq!(
        git(&repo, &["rev-list", "--parents", "-1", "HEAD"])
            .split_whitespace()
            .count(),
        2,
        "an ordinary commit"
    );
}

#[test]
fn messages_typed_in_the_app_keep_their_lines_starting_with_hash() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 16, with a commit.cleanup meant for the editor.
    let area = TestArea::new("hash_lines");
    let repo = area.repo("repo");
    let root = root(&repo);
    git(&repo, &["config", "commit.cleanup", "strip"]);
    let message = "Squashed change\n\n## Summary\n#123 fixed";

    fs::write(repo.join("a.txt"), "a\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    commit_changes(root, message, false).expect("commit");
    assert_eq!(git(&repo, &["log", "-1", "--format=%B"]), message);

    reword_commit(root, "HEAD", "Reworded\n\n## Notes\n#456").expect("reword HEAD");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%B"]),
        "Reworded\n\n## Notes\n#456"
    );

    commit_file(&repo, "b.txt", "b\n", "second");
    let first = git(&repo, &["rev-parse", "HEAD~1"]);
    let (base, commits) = branch_rebase_plan(root, std::slice::from_ref(&first)).expect("plan");
    let steps: Vec<PlanStep> = commits
        .iter()
        .map(|commit| PlanStep {
            hash: commit.hash.clone(),
            action: if commit.hash == first {
                RebaseAction::Reword
            } else {
                RebaseAction::Pick
            },
            message: (commit.hash == first).then(|| "Reworded again\n\n## Notes\n#789".to_string()),
            exec: None,
        })
        .collect();
    run_interactive_rebase(root, &RebaseTarget::Branch { base }, &steps)
        .expect("interactive reword");
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%B", "HEAD~1"]),
        "Reworded again\n\n## Notes\n#789"
    );
}

#[test]
fn tags_go_to_the_remote_the_branch_pushes_to() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 19: a fork with no `origin`.
    let area = TestArea::new("tag_remote");
    let repo = area.repo("repo");
    let root = root(&repo);
    commit_file(&repo, "a.txt", "a\n", "base");
    let bare = area.path().join("upstream.git");
    git(
        area.path(),
        &["init", "--bare", "-q", bare.to_str().unwrap()],
    );
    git(
        &repo,
        &["remote", "add", "upstream", bare.to_str().unwrap()],
    );
    create_tag(root, "v1", "HEAD", None, false).expect("tag");

    assert_eq!(push_tag(root, "v1").expect("push the tag"), "upstream");
    assert!(git(&repo, &["ls-remote", "--tags", "upstream"]).contains("refs/tags/v1"));
    delete_remote_tag(root, "", "v1").expect("delete it from the same remote");
    assert!(git(&repo, &["ls-remote", "--tags", "upstream"]).is_empty());

    // Two remotes, neither `origin` nor chosen: said, not guessed.
    let other = area.path().join("other.git");
    git(
        area.path(),
        &["init", "--bare", "-q", other.to_str().unwrap()],
    );
    git(&repo, &["remote", "add", "mirror", other.to_str().unwrap()]);
    let error = push_tag(root, "v1").expect_err("which remote?");
    assert!(error.to_string().contains("several remotes"), "{error}");
    git(&repo, &["config", "remote.pushDefault", "mirror"]);
    assert_eq!(
        push_tag(root, "v1").expect("push to the chosen remote"),
        "mirror"
    );
    assert!(git(&repo, &["ls-remote", "--tags", "mirror"]).contains("refs/tags/v1"));
}

#[test]
fn a_diff_git_cannot_give_is_an_error_not_an_empty_diff() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 20.
    let area = TestArea::new("diff_error");
    let repo = area.repo("repo");
    let root = root(&repo);
    let head = commit_file(&repo, "a.txt", "a\n", "base");
    let source = DiffSource::Compare {
        from: "no-such-revision".to_string(),
        to: head,
    };
    get_file_diff(root, &source, "a.txt", "M").expect_err("git cannot read that revision");
}

#[cfg(unix)]
#[test]
fn lines_of_a_file_with_a_tab_in_its_name_are_staged() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 21: git reads an unquoted name only up to a tab.
    use ctrlgit_core::ops::{SelectedPatchMode, build_selected_patch};
    let area = TestArea::new("tab_path");
    let repo = area.repo("repo");
    let root = root(&repo);
    for name in ["tab\there.txt", "back\\slash.txt", "q\"uote.txt"] {
        commit_file(&repo, name, "one\ntwo\n", "add");
        fs::write(repo.join(name), "one\nTWO\nthree\n").unwrap();
        let diff = get_file_diff(root, &DiffSource::Unstaged, name, "M").expect("diff");
        let patch =
            build_selected_patch(&diff, name, &selected(&[(0, 3)]), SelectedPatchMode::Stage)
                .expect("patch");
        stage_selected_patch(root, &patch)
            .unwrap_or_else(|error| panic!("{name}: {error}\n{patch}"));
        assert_eq!(
            git(&repo, &["show", &format!(":{name}")]),
            "one\ntwo\nthree",
            "{name}"
        );
    }
}

#[test]
fn interactive_rebase_fixes_up_stops_to_edit_and_runs_commands() {
    // `fixup`, `edit` and `exec` were missing from the rebase editor
    // (docs/reviews/GIT_SEMANTICS_AUDIT.md, 24). git's own todo list is the reference.
    let area = TestArea::new("interactive_fixup_edit_exec");
    let repo = area.repo("steps");
    let root_commit = commit_file(&repo, "a.txt", "a\n", "root");
    let feature = commit_file(&repo, "b.txt", "b\n", "feature");
    let typo = commit_file(&repo, "b.txt", "b fixed\n", "fixup! feature");
    let later = commit_file(&repo, "c.txt", "c\n", "later");

    let (base, plan) =
        branch_rebase_plan(root(&repo), std::slice::from_ref(&feature)).expect("plan");
    assert_eq!(base.as_deref(), Some(root_commit.as_str()));
    assert_eq!(plan.len(), 3);
    // The command runs after the fixup: the fixup melds into the commit right before it.
    let mut fixup = step(&typo, RebaseAction::Fixup, None);
    fixup.exec =
        Some("echo ran > ran.txt && git add ran.txt && git commit -qm 'from exec'".to_string());
    let outcome = run_interactive_rebase(
        root(&repo),
        &RebaseTarget::Branch { base },
        &[
            step(&feature, RebaseAction::Edit, None),
            fixup,
            step(&later, RebaseAction::Pick, None),
        ],
    )
    .expect("the rebase stops to edit, without an error");
    let RebaseOutcome::StoppedToEdit(at) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(
        feature.starts_with(&at),
        "stopped at the commit to edit: {at}"
    );
    let detect_operation = |repo: &Path| ctrlgit_core::git::gitdir::detect_operation(repo);
    assert_eq!(detect_operation(&repo).as_deref(), Some("rebase"));
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "feature");

    // The commit is amended while stopped, then the rest of the plan runs.
    fs::write(repo.join("notes.txt"), "added while stopped\n").unwrap();
    git(&repo, &["add", "notes.txt"]);
    git(&repo, &["commit", "-q", "--amend", "--no-edit"]);
    rebase_continue(root(&repo)).expect("continue");
    assert_eq!(detect_operation(&repo), None);
    assert_eq!(
        git(&repo, &["log", "--format=%s"]),
        "later\nfrom exec\nfeature\nroot",
        "the fixup melded into the commit before it, keeping that message; exec ran after its commit"
    );
    assert_eq!(git(&repo, &["show", "HEAD~2:b.txt"]), "b fixed");
    assert_eq!(
        git(&repo, &["show", "HEAD~2:notes.txt"]),
        "added while stopped"
    );
    assert!(repo.join("ran.txt").exists());

    // A command that fails stops the rebase, and says it is not a conflict.
    let (base, plan) =
        branch_rebase_plan(root(&repo), &[git(&repo, &["rev-parse", "HEAD"])]).expect("plan");
    let mut failing = step(&plan[0].hash, RebaseAction::Pick, None);
    failing.exec = Some("exit 3".to_string());
    let error = run_interactive_rebase(root(&repo), &RebaseTarget::Branch { base }, &[failing])
        .expect_err("exec fails");
    assert!(
        error.to_string().contains("fix what made it stop"),
        "{error}"
    );
    assert_eq!(detect_operation(&repo).as_deref(), Some("rebase"));
    rebase_abort(root(&repo)).unwrap();

    let multi = PlanStep {
        exec: Some("echo a\necho b".into()),
        ..step(&later, RebaseAction::Pick, None)
    };
    assert!(validate_rebase_steps(&[multi], &RebaseTarget::OntoHead).is_some());
    let fixup_first = [step(&later, RebaseAction::Fixup, None)];
    assert!(validate_rebase_steps(&fixup_first, &RebaseTarget::OntoHead).is_some());
}

#[test]
fn an_amend_commit_is_melded_with_its_own_message_as_git_autosquash_does() {
    // `git commit --fixup=amend:<commit>` makes `amend! <subject>`, then the new message; git's
    // autosquash turns it into `fixup -C`: the changes melded, its message taken without the
    // `amend!` line (GIT_SEMANTICS_AUDIT.md).
    let area = TestArea::new("interactive_amend");
    let repo = area.repo("amend");
    let root_commit = commit_file(&repo, "a.txt", "a\n", "root");
    let feature = commit_file(&repo, "b.txt", "b\n", "feature");
    commit_file(
        &repo,
        "b.txt",
        "b better\n",
        "amend! feature\n\nfeature, reworded\n\nwith a body",
    );
    commit_file(&repo, "c.txt", "c\n", "later");

    let (base, plan) =
        branch_rebase_plan(root(&repo), std::slice::from_ref(&feature)).expect("plan");
    assert_eq!(base.as_deref(), Some(root_commit.as_str()));
    let steps = apply_autosquash(&plan);
    let actions: Vec<RebaseAction> = steps.iter().map(|s| s.action).collect();
    assert_eq!(
        actions,
        [
            RebaseAction::Pick,
            RebaseAction::FixupUseMessage,
            RebaseAction::Pick
        ]
    );
    run_interactive_rebase(root(&repo), &RebaseTarget::Branch { base }, &steps).expect("rebase");
    assert_eq!(
        git(&repo, &["log", "--format=%s"]),
        "later\nfeature, reworded\nroot"
    );
    assert_eq!(
        git(&repo, &["log", "-1", "--skip=1", "--format=%B"]).trim(),
        "feature, reworded\n\nwith a body"
    );
    assert_eq!(git(&repo, &["show", "HEAD~1:b.txt"]), "b better");
}

#[test]
fn file_history_follows_the_file_across_a_rename() {
    // The History of a file next to its Blame, as GitKraken has it (docs/reviews/UX_AUDIT.md, 6).
    let area = TestArea::new("file_history");
    let repo = area.repo("history");
    commit_file(&repo, "other.txt", "x\n", "unrelated");
    let created = commit_file(
        &repo,
        "old name.txt",
        "one\ntwo\nthree\nfour\nfive\n",
        "create",
    );
    commit_file(
        &repo,
        "old name.txt",
        "one\ntwo\nthree\nfour\nfive\nsix\n",
        "grow",
    );
    git(&repo, &["mv", "old name.txt", "new [name].txt"]);
    git(&repo, &["commit", "-qm", "rename"]);
    commit_file(
        &repo,
        "new [name].txt",
        "one\ntwo\nTHREE\nfour\nfive\nsix\n",
        "edit",
    );

    let history =
        ctrlgit_core::ops::file_history(root(&repo), "new [name].txt", None).expect("history");
    let summary: Vec<(&str, &str, &str)> = history
        .iter()
        .map(|e| (e.subject.as_str(), e.status.as_str(), e.path.as_str()))
        .collect();
    assert_eq!(
        summary,
        [
            ("edit", "M", "new [name].txt"),
            ("rename", "R", "new [name].txt"),
            ("grow", "M", "old name.txt"),
            ("create", "A", "old name.txt"),
        ],
        "newest first, each with the file's name then; the brackets are not a pattern"
    );
    assert_eq!(history[1].old_path.as_deref(), Some("old name.txt"));
    assert_eq!(history[3].hash, created);
    assert_eq!(history[0].parents.len(), 1);

    // Each entry gives the file's diff in that commit.
    let grow = &history[2];
    let source = ctrlgit_core::DiffSource::Commit {
        hash: grow.hash.clone(),
        parent: grow.parents.first().cloned(),
    };
    let file = ctrlgit_core::FileChange {
        status: grow.status.clone(),
        path: grow.path.clone(),
        old_path: grow.old_path.clone(),
    };
    let diff = ctrlgit_core::ops::get_change_diff(root(&repo), &source, &file).expect("diff");
    assert!(diff.contains("+six"), "{diff}");
}

fn history_subjects(repo: &Path, path: &str, at: Option<&str>) -> Vec<String> {
    let history = ctrlgit_core::ops::file_history(root(repo), path, at).expect("history");
    history.into_iter().map(|e| e.subject).collect()
}

/// `main` and, not checked out, `feature` whose three commits bring `new.txt`.
fn repo_with_a_file_only_on_another_branch(area: &TestArea) -> (PathBuf, [String; 3]) {
    let repo = area.repo("history");
    commit_file(&repo, "base.txt", "base\n", "base");
    git(&repo, &["checkout", "-qb", "feature"]);
    let first = commit_file(&repo, "new.txt", "one\n", "new one");
    let second = commit_file(&repo, "new.txt", "one\ntwo\n", "new two");
    let third = commit_file(&repo, "new.txt", "one\ntwo\nthree\n", "new three");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "main.txt", "main\n", "main work");
    (repo, [first, second, third])
}

#[test]
fn file_history_of_a_commit_on_another_branch_is_the_history_of_that_branch() {
    // Git walks from HEAD by default, where the file never existed: a diff on another branch
    // opened an empty history.
    let area = TestArea::new("file_history_branch");
    let (repo, [first, second, third]) = repo_with_a_file_only_on_another_branch(&area);
    assert!(
        history_subjects(&repo, "new.txt", None).is_empty(),
        "the file is not in HEAD"
    );

    let all = ["new three", "new two", "new one"];
    for commit in [&first, &second, &third] {
        assert_eq!(
            history_subjects(&repo, "new.txt", Some(commit)),
            all,
            "from any of its commits"
        );
    }

    // The diff of each entry can be read: this is what the history shows beside the list.
    let history = ctrlgit_core::ops::file_history(root(&repo), "new.txt", Some(&second)).unwrap();
    let entry = &history[1];
    assert_eq!(entry.hash, second);
    let source = DiffSource::Commit {
        hash: entry.hash.clone(),
        parent: entry.parents.first().cloned(),
    };
    let diff = ctrlgit_core::ops::get_change_diff(root(&repo), &source, &entry.file_change())
        .expect("diff");
    assert!(diff.contains("+two"), "{diff}");
}

#[test]
fn file_history_of_a_commit_only_a_remote_branch_or_nothing_holds() {
    let area = TestArea::new("file_history_refs");
    let (repo, [first, _, third]) = repo_with_a_file_only_on_another_branch(&area);
    git(
        &repo,
        &["update-ref", "refs/remotes/origin/feature", &third],
    );
    git(&repo, &["branch", "-qD", "feature"]);
    let all = ["new three", "new two", "new one"];
    assert_eq!(
        history_subjects(&repo, "new.txt", Some(&first)),
        all,
        "on a remote branch"
    );

    // The branch is gone and the commit lives on in the reflog: what it knows of its past.
    git(&repo, &["update-ref", "-d", "refs/remotes/origin/feature"]);
    assert_eq!(history_subjects(&repo, "new.txt", Some(&third)), all);
    assert_eq!(
        history_subjects(&repo, "new.txt", Some(&first)),
        ["new one"]
    );
}

#[test]
fn file_history_prefers_the_checked_out_history_and_a_local_branch() {
    let area = TestArea::new("file_history_prefers");
    let (repo, [first, _, third]) = repo_with_a_file_only_on_another_branch(&area);

    // A local branch behind a newer remote one, which has a commit it doesn't.
    git(
        &repo,
        &["update-ref", "refs/remotes/origin/feature", &third],
    );
    git(&repo, &["branch", "-qf", "feature", &first]);
    assert_eq!(
        history_subjects(&repo, "new.txt", Some(&first)),
        ["new one"]
    );

    // Merged into HEAD, a commit newer than the one on screen is listed from there.
    git(&repo, &["branch", "-qf", "feature", &third]);
    git(&repo, &["merge", "-q", "--no-edit", "feature"]);
    let merge = git(&repo, &["rev-parse", "HEAD"]);
    commit_file(&repo, "new.txt", "one\ntwo\nthree\nfour\n", "on main");
    let all = ["on main", "new three", "new two", "new one"];
    assert_eq!(history_subjects(&repo, "new.txt", Some(&first)), all);

    // A merge has no entry of its own, which is no reason to lose the commits after it.
    assert_eq!(history_subjects(&repo, "new.txt", Some(&merge)), all);
}

#[test]
fn file_history_of_a_commit_follows_the_name_it_had_there() {
    let area = TestArea::new("file_history_rename");
    let repo = area.repo("history");
    commit_file(&repo, "base.txt", "base\n", "base");
    git(&repo, &["checkout", "-qb", "feature"]);
    let created = commit_file(&repo, "old.txt", "one\ntwo\nthree\nfour\n", "create");
    git(&repo, &["mv", "old.txt", "new.txt"]);
    git(&repo, &["commit", "-qm", "rename"]);
    let renamed = git(&repo, &["rev-parse", "HEAD"]);
    let edited = commit_file(&repo, "new.txt", "one\ntwo\nthree\nfour\nfive\n", "edit");
    git(&repo, &["rm", "-q", "new.txt"]);
    git(&repo, &["commit", "-qm", "remove"]);
    let removed = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "-q", "main"]);

    for commit in [&renamed, &edited, &removed] {
        assert_eq!(
            history_subjects(&repo, "new.txt", Some(commit)),
            ["remove", "edit", "rename", "create"]
        );
    }
    // Under its first name it ends where the name did: the file is never left without history.
    assert_eq!(
        history_subjects(&repo, "old.txt", Some(&created)),
        ["rename", "create"]
    );
}

#[test]
fn file_history_from_a_name_and_what_is_no_revision() {
    let area = TestArea::new("file_history_at");
    let (repo, _) = repo_with_a_file_only_on_another_branch(&area);

    // A name is as good as a hash, as Compare has them.
    assert_eq!(
        history_subjects(&repo, "new.txt", Some("feature")),
        ["new three", "new two", "new one"]
    );

    // Not a revision: said so, not an empty history.
    assert!(ctrlgit_core::ops::file_history(root(&repo), "new.txt", Some("--all")).is_err());
    assert!(ctrlgit_core::ops::file_history(root(&repo), "new.txt", Some("no-such-rev")).is_err());
}

#[test]
fn file_history_start_says_where_it_reads_from_and_what_else_holds_the_commit() {
    use ctrlgit_core::ops::file_history_start;
    let area = TestArea::new("file_history_start");
    let (repo, [first, _, third]) = repo_with_a_file_only_on_another_branch(&area);
    let start = |at: Option<&str>| file_history_start(root(&repo), at).expect("start");

    // The working tree, and a commit on HEAD, whatever else holds it.
    assert_eq!(
        (start(None).rev.as_str(), start(None).branches.len()),
        ("HEAD", 0)
    );
    let base = git(&repo, &["rev-parse", "main~1"]);
    assert_eq!(
        (
            start(Some(&base)).rev.as_str(),
            start(Some(&base)).branches.len()
        ),
        ("HEAD", 0)
    );

    // Off HEAD: local branches before remote ones, without `origin/HEAD`, which only names one.
    git(&repo, &["branch", "-q", "fork", &first]);
    git(
        &repo,
        &["update-ref", "refs/remotes/origin/feature", &third],
    );
    git(
        &repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/feature",
        ],
    );
    let found = start(Some(&first));
    assert_eq!(found.branches.len(), 3, "{:?}", found.branches);
    assert_eq!(found.branches[2], "refs/remotes/origin/feature");
    assert!(found.branches[..2].contains(&"refs/heads/feature".to_string()));
    assert!(found.branches[..2].contains(&"refs/heads/fork".to_string()));
    assert_eq!(found.rev, found.branches[0]);

    // Another branch reads its own commits.
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut subjects = Vec::new();
    ctrlgit_core::ops::read_file_history(
        root(&repo),
        "refs/heads/fork",
        "new.txt",
        &cancel,
        &mut |entries| {
            subjects.extend(entries.into_iter().map(|e| e.subject));
        },
    )
    .expect("history");
    assert_eq!(subjects, ["new one"]);

    // On no branch: the commit itself.
    git(&repo, &["update-ref", "-d", "refs/remotes/origin/HEAD"]);
    for reference in [
        "refs/remotes/origin/feature",
        "refs/heads/feature",
        "refs/heads/fork",
    ] {
        git(&repo, &["update-ref", "-d", reference]);
    }
    let found = start(Some(&third));
    assert_eq!((found.rev, found.branches.len()), (third, 0));
}

#[test]
fn file_history_of_branches_made_in_the_same_second_starts_at_the_furthest() {
    // By date they tie, and by name the branch further back would win and hide a commit.
    let area = TestArea::new("file_history_tie");
    let repo = area.repo("history");
    commit_file(&repo, "base.txt", "base\n", "base");
    git(&repo, &["checkout", "-qb", "feature"]);
    let commit = |text: &str, message: &str| {
        fs::write(repo.join("new.txt"), text).expect("write");
        git(&repo, &["add", "-A"]);
        let status = common::git()
            .args(["commit", "-qm", message])
            .current_dir(&repo)
            .env("GIT_COMMITTER_DATE", "1700000000 +0000")
            .status()
            .expect("commit");
        assert!(status.success());
        git(&repo, &["rev-parse", "HEAD"])
    };
    let first = commit("one\n", "one");
    let second = commit("one\ntwo\n", "two");
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["branch", "-q", "aaa", &first]);
    git(&repo, &["branch", "-q", "zzz", &second]);
    git(&repo, &["branch", "-qD", "feature"]);

    let start = ctrlgit_core::ops::file_history_start(root(&repo), Some(&first)).expect("start");
    assert_eq!(start.rev, "refs/heads/zzz");
    assert_eq!(start.branches, ["refs/heads/zzz", "refs/heads/aaa"]);
    assert_eq!(
        history_subjects(&repo, "new.txt", Some(&first)),
        ["two", "one"]
    );

    // The same among remote branches, when no local one holds the commit.
    git(&repo, &["update-ref", "refs/remotes/origin/aaa", &first]);
    git(&repo, &["update-ref", "refs/remotes/origin/zzz", &second]);
    git(&repo, &["branch", "-qD", "aaa", "zzz"]);
    let start = ctrlgit_core::ops::file_history_start(root(&repo), Some(&first)).expect("start");
    assert_eq!(start.rev, "refs/remotes/origin/zzz");
}

/// A repository whose `long.txt` changes in each of `commits` commits, built in one process.
fn repo_with_a_long_file_history(area: &TestArea, commits: usize) -> PathBuf {
    use std::io::Write;
    let repo = area.repo("history");
    let mut import = String::new();
    for number in 1..=commits {
        let (text, message) = (format!("{number}\n"), format!("step {number}"));
        import.push_str(&format!(
            "commit refs/heads/main\ncommitter Test <test@example.invalid> {number} +0000\ndata {}\n{message}\nM 100644 inline long.txt\ndata {}\n{text}\n",
            message.len(),
            text.len(),
        ));
    }
    let mut child = common::git()
        .args(["fast-import", "--quiet", "--force"])
        .current_dir(&repo)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start fast-import");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(import.as_bytes())
        .expect("write the import");
    assert!(child.wait().expect("fast-import").success());
    git(&repo, &["reset", "-q", "--hard", "refs/heads/main"]);
    repo
}

#[test]
fn file_history_has_no_limit_and_starts_before_git_is_done() {
    // It stopped at the 2000 newest commits: those of a file changed all the time.
    let area = TestArea::new("file_history_long");
    let repo = repo_with_a_long_file_history(&area, 2500);
    let history = ctrlgit_core::ops::file_history(root(&repo), "long.txt", None).expect("history");
    assert_eq!(history.len(), 2500);
    assert_eq!(
        (history[0].subject.as_str(), history[2499].subject.as_str()),
        ("step 2500", "step 1")
    );
    assert_eq!(history[2499].status, "A");
    assert_eq!(history[0].status, "M");

    // The commits come in several times, not all at the end.
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut batches = 0;
    ctrlgit_core::ops::read_file_history(root(&repo), "HEAD", "long.txt", &cancel, &mut |_| {
        batches += 1
    })
    .expect("history");
    assert!(batches > 1, "{batches}");
}

#[test]
fn file_history_ends_when_it_is_cancelled() {
    let area = TestArea::new("file_history_cancel");
    let repo = repo_with_a_long_file_history(&area, 2500);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut read = 0;
    let result = ctrlgit_core::ops::read_file_history(
        root(&repo),
        "HEAD",
        "long.txt",
        &cancel,
        &mut |entries| {
            read += entries.len();
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        },
    );
    assert!(result.is_ok(), "stopping is not a failure: {result:?}");
    assert!(read > 0 && read < 2500, "{read}");

    // Already cancelled: nothing comes.
    let result =
        ctrlgit_core::ops::read_file_history(root(&repo), "HEAD", "long.txt", &cancel, &mut |_| {
            panic!("cancelled")
        });
    assert!(result.is_ok());
}

#[test]
fn a_file_history_that_fails_says_why() {
    let area = TestArea::new("file_history_fails");
    let repo = area.repo("history");
    commit_file(&repo, "a.txt", "a\n", "first");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let error = ctrlgit_core::ops::read_file_history(
        root(&repo),
        "no-such-rev",
        "a.txt",
        &cancel,
        &mut |_| {},
    )
    .expect_err("no such revision");
    assert!(error.to_string().contains("no-such-rev"), "{error}");
}

#[test]
fn blame_of_a_commit_is_the_file_as_that_commit_has_it() {
    use ctrlgit_core::ops::get_file_blame_at;
    let area = TestArea::new("blame_at");
    let (repo, [first, second, third]) = repo_with_a_file_only_on_another_branch(&area);

    // On a branch not checked out: the file isn't even in the working tree.
    let blame = get_file_blame_at(root(&repo), &second, "new.txt", false).expect("blame");
    assert_eq!(blame.content, ["one", "two"]);
    assert_eq!(
        blame
            .lines
            .iter()
            .map(|l| l.hash.as_str())
            .collect::<Vec<_>>(),
        [first.as_str(), second.as_str()]
    );
    assert_eq!(blame.revision.as_deref(), Some(second.as_str()));
    assert_eq!(blame.path, "new.txt");

    // A name resolves, and each commit has its own, in the working tree's spite.
    git(&repo, &["checkout", "-q", "feature"]);
    fs::write(repo.join("new.txt"), "changed on disk\n").expect("edit");
    let blame = get_file_blame_at(root(&repo), "feature~2", "new.txt", false).expect("blame");
    assert_eq!(blame.content, ["one"]);
    let blame = get_file_blame_at(root(&repo), &third, "new.txt", false).expect("blame");
    assert_eq!(blame.content, ["one", "two", "three"]);

    // Not there, and not a revision: said so.
    assert!(get_file_blame_at(root(&repo), &first, "no-such-file.txt", false).is_err());
    assert!(get_file_blame_at(root(&repo), "--all", "new.txt", false).is_err());
}

#[test]
fn blame_of_a_commit_keeps_a_line_that_looks_like_git_output() {
    use ctrlgit_core::ops::get_file_blame_at;
    let area = TestArea::new("blame_at_lines");
    let repo = area.repo("history");
    let fake = format!("{} 1 1 1", "a".repeat(40));
    let commit = commit_file(
        &repo,
        "tricky.txt",
        &format!("first\n{fake}\nauthor nobody\n\n"),
        "tricky",
    );
    let blame = get_file_blame_at(root(&repo), &commit, "tricky.txt", false).expect("blame");
    assert_eq!(blame.content, ["first", fake.as_str(), "author nobody", ""]);
    assert_eq!(blame.lines.len(), 4);
    assert!(
        blame.lines.iter().all(|l| l.hash == commit),
        "{:?}",
        blame.lines
    );
}

#[test]
fn file_history_of_a_copy_shows_the_copy_alone() {
    // `--follow` goes on through the file a new one was copied from.
    let area = TestArea::new("file_history_copy");
    let repo = area.repo("history");
    let text = "one\ntwo\nthree\nfour\nfive\nsix\n";
    commit_file(&repo, "original.txt", text, "original");
    fs::write(repo.join("copy.txt"), text).expect("copy");
    fs::write(
        repo.join("original.txt"),
        format!("{text}changed in the original\n"),
    )
    .expect("edit");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "copy"]);

    let history = ctrlgit_core::ops::file_history(root(&repo), "copy.txt", None).expect("history");
    let summary: Vec<(&str, &str, &str)> = history
        .iter()
        .map(|e| (e.subject.as_str(), e.status.as_str(), e.path.as_str()))
        .collect();
    assert_eq!(
        summary,
        [("copy", "C", "copy.txt"), ("original", "A", "original.txt")]
    );
    assert_eq!(history[0].old_path.as_deref(), Some("original.txt"));

    let entry = &history[0];
    let source = DiffSource::Commit {
        hash: entry.hash.clone(),
        parent: entry.parents.first().cloned(),
    };
    let diff = ctrlgit_core::ops::get_change_diff(root(&repo), &source, &entry.file_change())
        .expect("diff");
    assert!(diff.contains("+six"), "{diff}");
    assert!(
        !diff.contains("changed in the original"),
        "only this file: {diff}"
    );
}

#[test]
fn file_history_of_a_stash_has_what_the_stash_saved() {
    let area = TestArea::new("file_history_stash");
    let repo = area.repo("history");
    commit_file(&repo, "tracked.txt", "one\n", "tracked");
    fs::write(repo.join("tracked.txt"), "one\ntwo\n").expect("edit");
    fs::write(repo.join("added.txt"), "added\n").expect("add");
    git(&repo, &["add", "added.txt"]);
    fs::write(repo.join("untracked.txt"), "untracked\n").expect("untracked");
    git(&repo, &["stash", "push", "-q", "-u"]);
    let stash = git(&repo, &["rev-parse", "stash@{0}"]);
    let snapshot = git(&repo, &["rev-parse", "stash@{0}^3"]);

    // The stash is a merge, which has no entry of its own; the file's commits before it do.
    assert_eq!(
        history_subjects(&repo, "tracked.txt", Some(&stash)),
        ["tracked"]
    );
    assert_eq!(
        history_subjects(&repo, "added.txt", Some(&stash)).len(),
        1,
        "from the stash's index commit"
    );
    assert_eq!(
        history_subjects(&repo, "untracked.txt", Some(&snapshot)).len(),
        1,
        "from its untracked files"
    );
}

#[test]
fn stage_and_unstage_individual_hunk_workflow() {
    let area = TestArea::new("hunk_e2e");
    let repo = area.repo("repo");
    let r = root(&repo);

    let mut initial = String::from("header\nblock1_a\nblock1_b\n");
    for i in 0..15 {
        initial.push_str(&format!("context_line_{i}\n"));
    }
    initial.push_str("block2_a\nblock2_b\nfooter\n");
    commit_file(&repo, "multi.txt", &initial, "initial commit");

    let mut modified = String::from("header\nBLOCK1_A\nBLOCK1_B\n");
    for i in 0..15 {
        modified.push_str(&format!("context_line_{i}\n"));
    }
    modified.push_str("BLOCK2_A\nBLOCK2_B\nfooter\n");
    fs::write(repo.join("multi.txt"), modified).expect("write modified");

    let unstaged =
        get_file_diff(r, &DiffSource::Unstaged, "multi.txt", "M").expect("read unstaged diff");

    // Build patch for hunk 0 only
    let patch_hunk0 = build_hunk_patch(&unstaged, "multi.txt", 0, SelectedPatchMode::Stage)
        .expect("build patch for hunk 0");
    assert!(patch_hunk0.contains("+BLOCK1_A"));
    assert!(!patch_hunk0.contains("+BLOCK2_A"));

    // Stage hunk 0
    stage_hunk(r, &patch_hunk0).expect("stage hunk 0");

    // Verify index has hunk 0 staged and hunk 1 unstaged
    let staged_diff =
        get_file_diff(r, &DiffSource::Staged, "multi.txt", "M").expect("read staged diff");
    assert!(staged_diff.contains("+BLOCK1_A"));
    assert!(!staged_diff.contains("+BLOCK2_A"));

    let remaining_unstaged = get_file_diff(r, &DiffSource::Unstaged, "multi.txt", "M")
        .expect("read remaining unstaged diff");
    assert!(!remaining_unstaged.contains("+BLOCK1_A"));
    assert!(remaining_unstaged.contains("+BLOCK2_A"));

    // Now unstage hunk 0
    let unstage_hunk0 = build_hunk_patch(&staged_diff, "multi.txt", 0, SelectedPatchMode::Unstage)
        .expect("build unstage patch for hunk 0");
    unstage_hunk(r, &unstage_hunk0).expect("unstage hunk 0");

    let staged_after_unstage =
        get_file_diff(r, &DiffSource::Staged, "multi.txt", "M").unwrap_or_default();
    assert!(!staged_after_unstage.contains("+BLOCK1_A"));

    // Now discard hunk 0 from working tree
    let unstaged_again = get_file_diff(r, &DiffSource::Unstaged, "multi.txt", "M")
        .expect("read unstaged diff again");
    let discard_hunk0 =
        build_hunk_patch(&unstaged_again, "multi.txt", 0, SelectedPatchMode::Discard)
            .expect("build discard patch for hunk 0");
    discard_hunk(r, &discard_hunk0).expect("discard hunk 0");

    let content_after_discard = fs::read_to_string(repo.join("multi.txt")).expect("read file");
    assert!(content_after_discard.contains("block1_a")); // Reverted back to original
    assert!(content_after_discard.contains("BLOCK2_A")); // Hunk 1 still modified
}

#[test]
fn the_size_of_a_diff_is_known_before_it_is_read() {
    use ctrlgit_core::ops::{DIFF_SIZE_LIMIT, change_diff_size};
    use ctrlgit_core::types::FileChange;
    let area = TestArea::new("diff_size");
    let repo = area.repo("repo");
    let change = |path: &str, status: &str| FileChange {
        status: status.to_string(),
        path: path.to_string(),
        old_path: None,
    };

    // Between two commits: both versions, from the objects' headers.
    let parent = commit_file(&repo, "notes.txt", "hello\n", "first");
    let hash = commit_file(&repo, "notes.txt", "hello world\n", "second");
    let source = DiffSource::Commit {
        hash: hash.clone(),
        parent: Some(parent),
    };
    assert_eq!(
        change_diff_size(root(&repo), &source, &change("notes.txt", "M")),
        Some(6 + 12)
    );
    let first = DiffSource::Commit { hash, parent: None };
    assert_eq!(
        change_diff_size(root(&repo), &first, &change("notes.txt", "A")),
        Some(12)
    );

    // In the working tree: the file's size, read without its content (sparse here).
    let huge = fs::File::create(repo.join("huge.log")).expect("create huge.log");
    std::io::Write::write_all(&mut &huge, &b"a line of a log\n".repeat(600)).expect("write");
    huge.set_len(DIFF_SIZE_LIMIT + 1).expect("grow huge.log");
    drop(huge);
    assert_eq!(
        change_diff_size(root(&repo), &DiffSource::Unstaged, &change("huge.log", "?")),
        Some(DIFF_SIZE_LIMIT + 1)
    );

    // A binary file has no limit: git sums its diff up in a line.
    fs::write(repo.join("data.bin"), b"\0\x01\x02 binary").expect("write data.bin");
    fs::write(repo.join("picture.png"), b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        .expect("write picture.png");
    for path in ["data.bin", "picture.png"] {
        assert_eq!(
            change_diff_size(root(&repo), &DiffSource::Unstaged, &change(path, "?")),
            None,
            "{path}"
        );
    }
}

/// Linux only: macOS refuses such names, Windows names are UTF-16.
#[cfg(target_os = "linux")]
#[test]
fn a_file_name_not_in_utf8_gets_a_clear_message_and_stage_all_takes_it() {
    use std::os::unix::ffi::OsStrExt;
    let area = TestArea::new("name_not_utf8");
    let repo = area.repo("repo");
    commit_file(&repo, "ok.txt", "x\n", "first");
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
    fs::write(repo.join(name), "latin-1\n").expect("write caf\\xe9.txt");

    let listed = ctrlgit_core::repo::working_status(root(&repo)).expect("status");
    let working = ctrlgit_core::git::parse::parse_status(&listed);
    let path = working
        .unstaged
        .iter()
        .map(|file| file.path.clone())
        .find(|path| path.starts_with("caf"))
        .expect("listed");
    assert_eq!(path, "caf\u{FFFD}.txt");
    let error = stage_files(root(&repo), std::slice::from_ref(&path))
        .expect_err("git can't be given that name");
    assert!(error.to_string().contains("not valid UTF-8"), "{error}");
    assert!(error.to_string().contains("Stage All"), "{error}");
    let error = discard_files(root(&repo), &[path]).expect_err("nor to discard it");
    assert!(error.to_string().contains("not valid UTF-8"), "{error}");
    assert!(repo.join(name).exists(), "the file is still there");

    stage_all(root(&repo)).expect("stage all");
    assert_eq!(status(&repo), "A  \"caf\\351.txt\"");

    // A name that really holds U+FFFD is no such case.
    fs::write(repo.join("odd\u{FFFD}.txt"), "x\n").expect("write odd name");
    stage_files(root(&repo), &["odd\u{FFFD}.txt".to_string()]).expect("staged");
}

/// An untracked folder that is a repository of its own (`?? nested/`): `git clean -fd` skips it
/// and exits 0, so a Discard used to say "Discarded" while the folder stayed. It is refused
/// before git runs, with why and what to do, and nothing of the selection changes
/// (docs/reviews/GIT_SEMANTICS_AUDIT.md, 40).
#[test]
fn a_discard_of_a_nested_repository_is_refused_and_says_why() {
    let area = TestArea::new("discard_nested_repository");
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "one\n", "base");
    fs::write(repo.join("a.txt"), "one\nchanged\n").expect("edit");
    fs::write(repo.join("scratch.txt"), "scratch\n").expect("write untracked");
    let nested = area.repo("repo/nested");
    commit_file(&nested, "inner.txt", "inner\n", "inner");
    // A repository with no commit yet is listed the same way.
    let empty = area.repo("repo/empty");
    fs::write(empty.join("draft.txt"), "draft\n").expect("write in the empty repository");

    // The list shows each as one entry, the folder with a slash: what the UI hands over.
    let listed: Vec<(String, String)> = unstaged_list(&repo)
        .into_iter()
        .map(|file| (file.status, file.path))
        .collect();
    for path in ["nested/", "empty/"] {
        assert!(
            listed.contains(&("?".to_string(), path.to_string())),
            "{listed:?}"
        );
    }
    let before = status(&repo);

    for paths in [
        vec!["nested/"],
        vec!["nested"],
        vec!["a.txt", "scratch.txt", "nested/"],
        vec!["empty/"],
    ] {
        let paths: Vec<String> = paths.into_iter().map(String::from).collect();
        let unstaged =
            |root: &str, paths: &[String]| discard_unstaged_files(root, paths).map(|_| ());
        for discard in [&unstaged as &dyn Fn(&str, &[String]) -> _, &discard_files] {
            let error = discard(root(&repo), &paths)
                .expect_err("a nested repository is not discarded")
                .to_string();
            let name = if paths.iter().any(|p| p.starts_with("empty")) {
                "'empty/'"
            } else {
                "'nested/'"
            };
            assert!(
                // CtrlGit's refusal, said as it is: not "Git error: …".
                error.starts_with(&format!("{name} is a Git repository"))
                    && error.contains("CtrlGit does not delete repositories")
                    && error.contains("file manager"),
                "{paths:?}: {error}"
            );
            assert_eq!(
                error.contains("leave it out"),
                paths.len() > 1,
                "{paths:?}: {error}"
            );
            // Nothing of the selection was touched.
            assert_eq!(status(&repo), before, "{paths:?}");
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).expect("read"),
                "one\nchanged\n"
            );
            assert!(repo.join("scratch.txt").exists());
            assert_eq!(
                fs::read_to_string(nested.join("inner.txt")).expect("read"),
                "inner\n"
            );
            assert!(nested.join(".git").exists() && empty.join("draft.txt").exists());
        }
    }

    // The rest of the selection is discarded once the repository is left out.
    discard_unstaged_files(
        root(&repo),
        &["a.txt".to_string(), "scratch.txt".to_string()],
    )
    .expect("discard the rest");
    assert_eq!(status(&repo), "?? empty/\n?? nested/");
}
