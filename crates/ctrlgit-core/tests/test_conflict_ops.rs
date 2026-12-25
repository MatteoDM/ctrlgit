mod common;

use ctrlgit_core::conflict_text::{ConflictPiece, parse_conflict_pieces, widen_conflicts};
use ctrlgit_core::git::parse::detect_submodules;
use ctrlgit_core::ops::{
    get_conflict_versions, get_merge_side_labels, get_unresolved_conflict_paths,
    mark_conflict_resolved, merge_abort, merge_continue, resolve_conflict_with_base,
    resolve_conflict_with_side, save_conflict_resolution, stash_push,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_conflict_ops_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary repository");
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn repo_with_merge_conflict() -> TestRepo {
    let repo = TestRepo::new();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.name", "CtrlGit Test"]);
    git(
        repo.path(),
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    git(repo.path(), &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.path().join("conflict.txt"), "base\n").expect("write base");
    git(repo.path(), &["add", "conflict.txt"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    git(repo.path(), &["checkout", "-qb", "incoming"]);
    std::fs::write(repo.path().join("conflict.txt"), "incoming\n").expect("write incoming");
    git(repo.path(), &["commit", "-qam", "incoming change"]);
    git(repo.path(), &["checkout", "-q", "main"]);
    std::fs::write(repo.path().join("conflict.txt"), "current\n").expect("write current");
    git(repo.path(), &["commit", "-qam", "current change"]);

    let output = common::git()
        .args(["merge", "incoming"])
        .current_dir(repo.path())
        .output()
        .expect("start conflicting merge");
    assert!(!output.status.success(), "merge should have a conflict");
    repo
}

fn repo_with_delete_modify_conflict() -> TestRepo {
    let repo = TestRepo::new();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.name", "CtrlGit Test"]);
    git(
        repo.path(),
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    git(repo.path(), &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.path().join("conflict.txt"), "base\n").expect("write base");
    git(repo.path(), &["add", "conflict.txt"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    git(repo.path(), &["checkout", "-qb", "incoming"]);
    std::fs::write(repo.path().join("conflict.txt"), "incoming\n").expect("write incoming");
    git(repo.path(), &["commit", "-qam", "incoming change"]);
    git(repo.path(), &["checkout", "-q", "main"]);
    git(repo.path(), &["rm", "-q", "conflict.txt"]);
    git(repo.path(), &["commit", "-qm", "delete file"]);

    let output = common::git()
        .args(["merge", "incoming"])
        .current_dir(repo.path())
        .output()
        .expect("start delete/modify merge");
    assert!(!output.status.success(), "merge should have a conflict");
    repo
}

fn repo_with_submodule_conflict() -> (TestRepo, PathBuf, String, String) {
    let area = TestRepo::new();
    let repo = area.path().join("superproject");
    std::fs::create_dir_all(&repo).expect("create superproject");
    let submodule = area.path().join("submodule-source");
    std::fs::create_dir_all(&submodule).expect("create submodule source");
    git(&submodule, &["init", "-q", "-b", "main"]);
    git(&submodule, &["config", "user.name", "CtrlGit Test"]);
    git(
        &submodule,
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    std::fs::write(submodule.join("file.txt"), "base\n").expect("write submodule base");
    git(&submodule, &["add", "file.txt"]);
    git(&submodule, &["commit", "-qm", "submodule base"]);
    let base = git(&submodule, &["rev-parse", "HEAD"]).trim().to_string();

    git(&submodule, &["checkout", "-qb", "incoming"]);
    std::fs::write(submodule.join("file.txt"), "incoming\n").expect("write incoming version");
    git(&submodule, &["commit", "-qam", "incoming submodule change"]);
    let incoming = git(&submodule, &["rev-parse", "HEAD"]).trim().to_string();

    git(&submodule, &["checkout", "-q", "main"]);
    std::fs::write(submodule.join("file.txt"), "current\n").expect("write current version");
    git(&submodule, &["commit", "-qam", "current submodule change"]);
    let current = git(&submodule, &["rev-parse", "HEAD"]).trim().to_string();

    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            submodule.to_str().expect("UTF-8 submodule path"),
            "deps/example",
        ],
    );
    git(
        &repo.join("deps/example"),
        &["config", "user.name", "CtrlGit Test"],
    );
    git(
        &repo.join("deps/example"),
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    git(&repo, &["-C", "deps/example", "checkout", "-q", &base]);
    git(&repo, &["add", "deps/example"]);
    git(&repo, &["commit", "-qm", "add submodule"]);

    git(&repo, &["checkout", "-qb", "incoming"]);
    git(&repo.join("deps/example"), &["checkout", "-q", &incoming]);
    git(&repo, &["add", "deps/example"]);
    git(&repo, &["commit", "-qm", "incoming gitlink"]);

    git(&repo, &["checkout", "-q", "main"]);
    git(&repo.join("deps/example"), &["checkout", "-q", &current]);
    git(&repo, &["add", "deps/example"]);
    git(&repo, &["commit", "-qm", "current gitlink"]);

    let merge = common::git()
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start submodule conflict merge");
    assert!(
        !merge.status.success(),
        "submodule merge should have a gitlink conflict"
    );
    (area, repo, current, incoming)
}

#[test]
fn conflict_versions_can_be_selected_and_stash_explains_blocker() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list conflicts"),
        vec!["conflict.txt".to_string()]
    );
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict versions");
    let (current_label, incoming_label) = get_merge_side_labels(root);
    assert!(current_label.contains("main"));
    assert!(incoming_label.contains("incoming"));
    assert_eq!(versions.base.as_deref(), Some("base\n"));
    assert_eq!(versions.current.as_deref(), Some("current\n"));
    assert_eq!(versions.incoming.as_deref(), Some("incoming\n"));
    assert!(versions.working.as_deref().unwrap().contains("<<<<<<<"));

    let stash_error = stash_push(root, None, false, Some("blocked stash"))
        .expect_err("cannot stash unresolved conflicts");
    assert_eq!(
        stash_error.to_string(),
        "A merge is in progress: Continue or Abort it first, then stash. Nothing was changed."
    );

    resolve_conflict_with_side(root, "conflict.txt", true).expect("choose current side");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("conflict.txt")).expect("read resolved file"),
        "current\n"
    );
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
}

#[test]
fn edited_conflict_resolution_is_written_and_staged() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");

    save_conflict_resolution(root, "conflict.txt", "combined resolution\n")
        .expect("save and stage resolution");

    assert_eq!(
        std::fs::read_to_string(repo.path().join("conflict.txt")).expect("read resolved file"),
        "combined resolution\n"
    );
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
    merge_continue(root).expect("finish resolved merge");
    assert_eq!(
        git(repo.path(), &["rev-list", "--parents", "-n", "1", "HEAD"])
            .split_whitespace()
            .count(),
        3,
        "merge commit should have two parents"
    );
}

#[test]
fn refuses_to_mark_file_resolved_while_markers_remain() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");

    let error =
        mark_conflict_resolved(root, "conflict.txt").expect_err("markers must be removed first");

    assert!(error.to_string().contains("Conflict markers remain"));
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list unresolved"),
        vec!["conflict.txt".to_string()]
    );
}

#[test]
fn merge_can_be_aborted_after_conflicts() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");

    merge_abort(root).expect("abort merge");

    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("conflict.txt")).expect("read restored file"),
        "current\n"
    );
}

#[test]
fn keeping_the_base_of_a_deleted_file_writes_and_stages_stage_one() {
    let repo = repo_with_delete_modify_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    let base = git(repo.path(), &["rev-parse", ":1:conflict.txt"]);

    resolve_conflict_with_base(root, "conflict.txt").expect("keep the base");

    assert_eq!(
        std::fs::read_to_string(repo.path().join("conflict.txt")).expect("read file"),
        "base\n"
    );
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list conflicts")
            .is_empty()
    );
    assert_eq!(
        git(repo.path(), &["rev-parse", ":0:conflict.txt"]),
        base,
        "stage 1 is now in the index"
    );
    assert_eq!(
        git(
            repo.path(),
            &["status", "--porcelain", "--", "conflict.txt"]
        )
        .trim(),
        "A  conflict.txt"
    );

    ctrlgit_core::ops::restart_conflict_resolution(root, Some(&["conflict.txt".to_string()]))
        .expect("restart");
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list conflicts"),
        ["conflict.txt"],
        "and it can be undone"
    );
}

/// As `git checkout-index --stage=1`: the file as a checkout would write it, not the blob's bytes.
#[test]
fn keeping_the_base_goes_through_the_filters_and_keeps_the_mode() {
    let repo = TestRepo::new();
    let path = repo.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "CtrlGit Test"]);
    git(path, &["config", "user.email", "ctrlgit@example.invalid"]);
    // As `git init` sets it: where files have no executable bit, git keeps the index's mode.
    git(
        path,
        &[
            "config",
            "core.fileMode",
            if cfg!(unix) { "true" } else { "false" },
        ],
    );
    git(path, &["config", "core.autocrlf", "false"]);
    std::fs::create_dir(path.join("dir")).expect("create a folder");
    std::fs::write(path.join(".gitattributes"), "dir/*.txt text eol=crlf\n")
        .expect("write attributes");
    std::fs::write(path.join("dir/text.txt"), "base\r\n").expect("write base");
    std::fs::write(path.join("dir/run.sh"), "base\n").expect("write base");
    git(path, &["add", "-A"]);
    git(path, &["update-index", "--chmod=+x", "dir/run.sh"]);
    git(path, &["commit", "-qm", "base"]);
    git(path, &["checkout", "-qb", "incoming"]);
    std::fs::write(path.join("dir/text.txt"), "incoming\r\n").expect("write incoming");
    std::fs::write(path.join("dir/run.sh"), "incoming\n").expect("write incoming");
    git(path, &["add", "-A"]);
    git(path, &["commit", "-qm", "incoming"]);
    git(path, &["checkout", "-q", "main"]);
    // Forced: where files have no executable bit, `run.sh` differs from the index in its mode.
    git(path, &["rm", "-qrf", "dir"]);
    git(path, &["commit", "-qm", "delete"]);
    let merge = common::git()
        .args(["merge", "incoming"])
        .current_dir(path)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at the conflicts");
    let root = path.to_str().expect("UTF-8 temp path");

    resolve_conflict_with_base(root, "dir/text.txt").expect("keep the base");
    resolve_conflict_with_base(root, "dir/run.sh").expect("keep the base");

    assert_eq!(
        std::fs::read(path.join("dir/text.txt")).expect("read file"),
        b"base\r\n"
    );
    assert!(
        git(path, &["ls-files", "--stage", "--", "dir/run.sh"]).starts_with("100755 "),
        "still executable"
    );
}

#[test]
fn a_conflict_without_a_base_refuses_to_keep_it() {
    let repo = TestRepo::new();
    let path = repo.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "CtrlGit Test"]);
    git(path, &["config", "user.email", "ctrlgit@example.invalid"]);
    std::fs::write(path.join("start.txt"), "start\n").expect("write start");
    git(path, &["add", "-A"]);
    git(path, &["commit", "-qm", "start"]);
    git(path, &["checkout", "-qb", "incoming"]);
    std::fs::write(path.join("new.txt"), "incoming\n").expect("write incoming");
    git(path, &["add", "-A"]);
    git(path, &["commit", "-qm", "incoming"]);
    git(path, &["checkout", "-q", "main"]);
    std::fs::write(path.join("new.txt"), "current\n").expect("write current");
    git(path, &["add", "-A"]);
    git(path, &["commit", "-qm", "current"]);
    let merge = common::git()
        .args(["merge", "incoming"])
        .current_dir(path)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "add/add stops at a conflict");
    let root = path.to_str().expect("UTF-8 temp path");
    let working = std::fs::read(path.join("new.txt")).expect("read file");

    let error = resolve_conflict_with_base(root, "new.txt").expect_err("there is no base");

    assert!(error.to_string().contains("no base version"), "{error}");
    assert_eq!(
        std::fs::read(path.join("new.txt")).expect("read file"),
        working,
        "nothing changed"
    );
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list conflicts"),
        ["new.txt"]
    );
}

#[test]
fn choosing_deleted_side_stages_file_deletion() {
    let repo = repo_with_delete_modify_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict versions");

    assert!(versions.current.is_none());
    assert_eq!(versions.incoming.as_deref(), Some("incoming\n"));
    resolve_conflict_with_side(root, "conflict.txt", true).expect("choose deleted current side");

    assert!(!repo.path().join("conflict.txt").exists());
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
    assert_eq!(
        git(repo.path(), &["ls-files", "--stage", "--", "conflict.txt"]),
        ""
    );
}

#[test]
fn submodule_gitlink_conflict_can_choose_either_commit() {
    for use_current in [true, false] {
        let (_area, repo, current, incoming) = repo_with_submodule_conflict();
        let root = repo.to_str().expect("UTF-8 temp path");
        let submodule = detect_submodules(root)
            .into_iter()
            .find(|submodule| submodule.path == "deps/example")
            .expect("detect conflicted submodule");
        assert!(
            submodule.conflicted,
            "the submodule badge data should retain the gitlink conflict state"
        );
        if !use_current {
            std::fs::remove_dir_all(repo.join("deps/example"))
                .expect("remove uninitialized submodule worktree");
        }
        let versions =
            get_conflict_versions(root, "deps/example").expect("read submodule conflict stages");
        assert_eq!(versions.current.as_deref(), Some(current.as_str()));
        assert_eq!(versions.incoming.as_deref(), Some(incoming.as_str()));
        assert!(versions.working.is_none());
        assert!(versions.working_error.is_some());

        resolve_conflict_with_side(root, "deps/example", use_current)
            .expect("select a submodule commit");

        let expected = if use_current { &current } else { &incoming };
        let index_entry = git(&repo, &["ls-files", "--stage", "--", "deps/example"]);
        assert_eq!(
            index_entry
                .split_whitespace()
                .nth(1)
                .expect("gitlink object id"),
            expected
        );
        assert!(
            get_unresolved_conflict_paths(root)
                .expect("list remaining conflicts")
                .is_empty()
        );
        assert_eq!(
            git(&repo.join("deps/example"), &["rev-parse", "HEAD"]).trim(),
            expected
        );
    }
}

#[test]
fn submodule_status_counts_commits_ahead_and_behind_the_parent_gitlink() {
    let (_area, repo, current, _incoming) = repo_with_submodule_conflict();
    let root = repo.to_str().expect("UTF-8 temp path");
    resolve_conflict_with_side(root, "deps/example", true).expect("resolve gitlink conflict");
    merge_continue(root).expect("finish parent merge");

    let submodule_path = repo.join("deps/example");
    for (name, content) in [("ahead-one", "one\n"), ("ahead-two", "two\n")] {
        std::fs::write(submodule_path.join("progress.txt"), content)
            .expect("write submodule progress");
        git(&submodule_path, &["add", "progress.txt"]);
        git(&submodule_path, &["commit", "-qm", name]);
    }
    let ahead = detect_submodules(root)
        .into_iter()
        .find(|submodule| submodule.path == "deps/example")
        .expect("detect ahead submodule");
    assert_eq!(ahead.ahead, Some(2));
    assert_eq!(ahead.behind, Some(0));
    assert!(!ahead.conflicted);

    git(&repo, &["add", "deps/example"]);
    let staged_ahead = detect_submodules(root)
        .into_iter()
        .find(|submodule| submodule.path == "deps/example")
        .expect("detect staged gitlink update");
    assert_eq!(staged_ahead.ahead, Some(2));
    assert_eq!(staged_ahead.behind, Some(0));
    git(&repo, &["commit", "-qm", "record advanced submodule"]);
    git(&submodule_path, &["checkout", "-q", &current]);

    let behind = detect_submodules(root)
        .into_iter()
        .find(|submodule| submodule.path == "deps/example")
        .expect("detect behind submodule");
    assert_eq!(behind.ahead, Some(0));
    assert_eq!(behind.behind, Some(2));
    assert!(!behind.conflicted);
}

#[test]
fn merge_detail_names_both_branches_and_continue_commits_the_given_message() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    let detail = ctrlgit_core::ops::operation_detail(root, "merge").expect("merge detail");
    assert_eq!(
        (detail.source.as_str(), detail.target.as_str()),
        ("incoming", "main")
    );
    assert!(
        detail
            .message
            .as_deref()
            .is_some_and(|m| m.contains("Merge branch 'incoming'") && !m.contains('#')),
        "{detail:?}"
    );
    // The refreshed state carries it too, for the conflict panel.
    let state = ctrlgit_core::repo::assemble_repo_state(root, 50, None, None, &Default::default())
        .expect("assemble state");
    assert_eq!(state.operation_detail.as_ref(), Some(&detail));

    ctrlgit_core::ops::continue_operation(root, "merge", Some("Merged by hand"))
        .expect_err("conflicts still unresolved");
    resolve_conflict_with_side(root, "conflict.txt", false).expect("take incoming");
    ctrlgit_core::ops::continue_operation(root, "merge", Some("Merged by hand\n\nwith details"))
        .expect("commit the merge");
    assert_eq!(
        git(repo.path(), &["log", "-1", "--format=%B"]).trim(),
        "Merged by hand\n\nwith details"
    );
    assert_eq!(
        git(repo.path(), &["rev-list", "--parents", "-1", "HEAD"])
            .split_whitespace()
            .count(),
        3
    );
}

#[test]
fn rebase_conflict_is_described_labelled_and_can_be_continued_or_aborted() {
    let repo = TestRepo::new();
    let path = repo.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "CtrlGit Test"]);
    git(path, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(path, &["config", "core.autocrlf", "false"]);
    git(path, &["config", "rerere.enabled", "false"]);
    std::fs::write(path.join("f.txt"), "base\n").unwrap();
    git(path, &["add", "f.txt"]);
    git(path, &["commit", "-qm", "base"]);
    git(path, &["checkout", "-qb", "feature"]);
    std::fs::write(path.join("f.txt"), "feature\n").unwrap();
    git(path, &["commit", "-qam", "feature change"]);
    git(path, &["checkout", "-q", "main"]);
    std::fs::write(path.join("f.txt"), "main\n").unwrap();
    git(path, &["commit", "-qam", "main change"]);
    git(path, &["checkout", "-q", "feature"]);
    let before = git(path, &["rev-parse", "feature"]);
    let rebase = common::git()
        .args(["rebase", "main"])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!rebase.status.success(), "rebase should stop at a conflict");
    let root = path.to_str().unwrap();

    let detail = ctrlgit_core::ops::operation_detail(root, "rebase").expect("rebase detail");
    assert_eq!(
        (detail.source.as_str(), detail.target.as_str()),
        ("feature", "main")
    );
    let (current, incoming) = get_merge_side_labels(root);
    assert!(current.ends_with("on main"), "{current}");
    assert!(incoming.ends_with("from feature"), "{incoming}");

    ctrlgit_core::ops::abort_operation(root, "rebase").expect("abort the rebase");
    assert_eq!(git(path, &["rev-parse", "feature"]), before);
    assert_eq!(git(path, &["branch", "--show-current"]).trim(), "feature");

    // Again, resolving and continuing without an editor.
    let rebase = common::git()
        .args(["rebase", "main"])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!rebase.status.success());
    save_conflict_resolution(root, "f.txt", "main and feature\n").expect("resolve");
    ctrlgit_core::ops::continue_operation(root, "rebase", None).expect("continue the rebase");
    assert_eq!(git(path, &["branch", "--show-current"]).trim(), "feature");
    assert_eq!(
        std::fs::read_to_string(path.join("f.txt")).unwrap(),
        "main and feature\n"
    );
    assert_eq!(
        git(path, &["log", "-1", "--format=%s"]).trim(),
        "feature change"
    );
}

#[cfg(unix)]
#[test]
fn merge_tool_gets_base_ours_and_theirs_and_is_waited_for() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    // A "merge tool" that writes base, ours and theirs into the merged file.
    let command = r#"sh -c 'cat "$1" "$2" "$3" > "$4"' tool $BASE $LOCAL $REMOTE $MERGED"#;
    let outcome = ctrlgit_core::mergetool::run_merge_tool(root, "conflict.txt", command)
        .expect("run the merge tool");
    assert!(outcome.exit_success);
    assert!(!outcome.markers_remain);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("conflict.txt")).unwrap(),
        "base\ncurrent\nincoming\n"
    );
    // The temporary copies are removed once the tool has closed.
    let leftovers = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(&format!("ctrlgit-merge-{}-", std::process::id()))
        })
        .count();
    assert_eq!(leftovers, 0);
}

#[test]
fn a_missing_merge_tool_is_reported_with_where_to_choose_another() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    let error = ctrlgit_core::mergetool::run_merge_tool(
        root,
        "conflict.txt",
        "ctrlgit-no-such-merge-tool $MERGED",
    )
    .expect_err("tool is not installed");
    assert!(error.to_string().contains("Settings"), "{error}");
    assert!(
        std::fs::read_to_string(repo.path().join("conflict.txt"))
            .unwrap()
            .contains("<<<<<<<"),
        "the conflict is left untouched"
    );
}

#[test]
fn the_message_can_be_edited_at_each_rebase_and_cherry_pick_stop() {
    let repo = TestRepo::new();
    let path = repo.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "CtrlGit Test"]);
    git(path, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(path, &["config", "core.autocrlf", "false"]);
    git(path, &["config", "rerere.enabled", "false"]);
    std::fs::write(path.join("f.txt"), "base\n").unwrap();
    git(path, &["add", "f.txt"]);
    git(path, &["commit", "-qm", "base"]);
    git(path, &["checkout", "-qb", "feature"]);
    std::fs::write(path.join("f.txt"), "feature\n").unwrap();
    git(
        path,
        &[
            "-c",
            "user.name=Ada",
            "commit",
            "-qam",
            "feature change\n\nwhy it changed",
        ],
    );
    std::fs::write(path.join("g.txt"), "g\n").unwrap();
    git(path, &["add", "g.txt"]);
    git(path, &["commit", "-qm", "second feature commit"]);
    git(path, &["checkout", "-q", "main"]);
    std::fs::write(path.join("f.txt"), "main\n").unwrap();
    git(path, &["commit", "-qam", "main change"]);
    let root = path.to_str().unwrap();

    git(path, &["checkout", "-q", "feature"]);
    let rebase = common::git()
        .args(["rebase", "main"])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!rebase.status.success());
    let detail = ctrlgit_core::ops::operation_detail(root, "rebase").expect("rebase detail");
    assert_eq!(
        detail.message.as_deref(),
        Some("feature change\n\nwhy it changed"),
        "the stopped commit's own message"
    );
    assert!(
        detail.commit.is_some(),
        "which commit the rebase stopped at"
    );
    save_conflict_resolution(root, "f.txt", "main and feature\n").unwrap();
    ctrlgit_core::ops::continue_operation(
        root,
        "rebase",
        Some("feature change, rebased\n\nnew body"),
    )
    .expect("continue with an edited message");
    assert_eq!(
        git(path, &["log", "-1", "--format=%B", "HEAD~1"]).trim(),
        "feature change, rebased\n\nnew body"
    );
    assert_eq!(
        git(path, &["log", "-1", "--format=%an", "HEAD~1"]).trim(),
        "Ada",
        "author kept"
    );
    assert_eq!(
        git(path, &["log", "-1", "--format=%s"]).trim(),
        "second feature commit",
        "later commits untouched"
    );

    // Cherry-pick: MERGE_MSG carries the message.
    git(path, &["checkout", "-q", "-b", "other", "main~1"]);
    std::fs::write(path.join("f.txt"), "other\n").unwrap();
    git(path, &["commit", "-qam", "other change"]);
    git(path, &["checkout", "-q", "-b", "pick", "main"]);
    let pick = common::git()
        .args(["cherry-pick", "other"])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!pick.status.success());
    save_conflict_resolution(root, "f.txt", "picked\n").unwrap();
    ctrlgit_core::ops::continue_operation(root, "cherry-pick", Some("picked with a new message"))
        .expect("continue the cherry-pick");
    assert_eq!(
        git(path, &["log", "-1", "--format=%s"]).trim(),
        "picked with a new message"
    );
}

#[test]
fn restart_conflict_resolution_restores_staged_three_way_and_delete_modify_conflicts() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    save_conflict_resolution(root, "conflict.txt", "resolved too early\n")
        .expect("save and stage resolution");
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list unresolved after save")
            .is_empty()
    );

    let count = ctrlgit_core::ops::restart_conflict_resolution(root, None)
        .expect("restart conflict resolution");
    assert_eq!(count.files, 1);
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list unresolved after restart"),
        vec!["conflict.txt".to_string()]
    );
    let working = std::fs::read_to_string(repo.path().join("conflict.txt"))
        .expect("read recreated conflict file");
    assert!(
        working.contains("<<<<<<<"),
        "conflict markers restored: {working}"
    );

    // Delete/modify conflict resolved by deleting the file can also be restarted from REUC.
    let dm_repo = repo_with_delete_modify_conflict();
    let dm_root = dm_repo.path().to_str().expect("UTF-8 temp path");
    resolve_conflict_with_side(dm_root, "conflict.txt", true)
        .expect("resolve delete/modify conflict with deletion");
    assert!(
        get_unresolved_conflict_paths(dm_root)
            .expect("no unresolved conflicts")
            .is_empty()
    );
    let dm_count = ctrlgit_core::ops::restart_conflict_resolution(dm_root, None)
        .expect("restart delete/modify conflict");
    assert_eq!(dm_count.files, 1);
    assert_eq!(
        get_unresolved_conflict_paths(dm_root).expect("unresolved after restart"),
        vec!["conflict.txt".to_string()]
    );
    let versions = get_conflict_versions(dm_root, "conflict.txt").expect("versions after restart");
    assert!(versions.current.is_none());
    assert_eq!(versions.incoming.as_deref(), Some("incoming\n"));
    // The side that has the file is back on disk, as git's merge left it (`git checkout` has no
    // `--stage=`: it used to fail unnoticed and leave the file deleted).
    assert_eq!(
        std::fs::read_to_string(dm_repo.path().join("conflict.txt")).expect("the file is back"),
        "incoming\n"
    );
}

#[test]
fn operation_detail_tracks_commit_step_counter_across_rebase_and_cherry_pick() {
    let repo = TestRepo::new();
    let path = repo.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "CtrlGit Test"]);
    git(path, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(path, &["config", "core.autocrlf", "false"]);
    git(path, &["config", "rerere.enabled", "false"]);
    std::fs::write(path.join("f.txt"), "base\n").unwrap();
    git(path, &["add", "f.txt"]);
    git(path, &["commit", "-qm", "base"]);

    git(path, &["checkout", "-qb", "feature"]);
    std::fs::write(path.join("f.txt"), "feature 1\n").unwrap();
    git(path, &["commit", "-qam", "feature commit 1"]);
    let c1 = git(path, &["rev-parse", "HEAD"]).trim().to_string();
    std::fs::write(path.join("f.txt"), "feature 2\n").unwrap();
    git(path, &["commit", "-qam", "feature commit 2"]);
    let c2 = git(path, &["rev-parse", "HEAD"]).trim().to_string();
    std::fs::write(path.join("g.txt"), "clean 3\n").unwrap();
    git(path, &["add", "g.txt"]);
    git(path, &["commit", "-qm", "feature commit 3"]);

    git(path, &["checkout", "-q", "main"]);
    std::fs::write(path.join("f.txt"), "main\n").unwrap();
    git(path, &["commit", "-qam", "main change"]);
    git(path, &["checkout", "-q", "feature"]);

    let rebase = common::git()
        .args(["rebase", "main"])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!rebase.status.success());
    let root = path.to_str().unwrap();

    let step1 = ctrlgit_core::ops::operation_detail(root, "rebase").expect("rebase step 1");
    assert_eq!((step1.current_step, step1.total_steps), (Some(1), Some(3)));

    save_conflict_resolution(root, "f.txt", "resolved 1\n").unwrap();
    let cont = ctrlgit_core::ops::continue_operation(root, "rebase", None);
    assert!(cont.is_err(), "stops at second conflicting commit");

    let step2 = ctrlgit_core::ops::operation_detail(root, "rebase").expect("rebase step 2");
    assert_eq!((step2.current_step, step2.total_steps), (Some(2), Some(3)));

    save_conflict_resolution(root, "f.txt", "resolved 2\n").unwrap();
    ctrlgit_core::ops::continue_operation(root, "rebase", None).expect("finishes commit 2 and 3");
    assert!(!path.join(".git/rebase-merge").exists());
    let done = ctrlgit_core::ops::operation_detail(root, "rebase").expect("post-rebase detail");
    assert_eq!((done.current_step, done.total_steps), (None, None));

    // Multi-commit cherry-pick counter matches both with in-process reads enabled and with git CLI fallback.
    git(path, &["checkout", "-qb", "pick-target", "main"]);
    let pick = common::git()
        .args(["cherry-pick", &c1, &c2])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!pick.status.success());
    let reads = common::in_process_reads();
    for enabled in [true, false] {
        reads.set(enabled);
        let d =
            ctrlgit_core::ops::operation_detail(root, "cherry-pick").expect("cherry-pick step 1");
        assert_eq!((d.current_step, d.total_steps), (Some(1), Some(2)));
    }
    reads.set(true);
    save_conflict_resolution(root, "f.txt", "picked 1\n").unwrap();
    let cont_pick = ctrlgit_core::ops::continue_operation(root, "cherry-pick", None);
    assert!(cont_pick.is_err(), "stops at second cherry-picked commit");
    for enabled in [true, false] {
        reads.set(enabled);
        let d =
            ctrlgit_core::ops::operation_detail(root, "cherry-pick").expect("cherry-pick step 2");
        assert_eq!((d.current_step, d.total_steps), (Some(2), Some(2)));
    }
}

/// `git am` says which patch it stopped at, as a rebase its commit: without it two patches that
/// stop on one file look like one step.
#[test]
#[allow(non_snake_case)]
fn operation_panel__a_stopped_patch_has_its_number() {
    let repo = TestRepo::new();
    let path = repo.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "CtrlGit Test"]);
    git(path, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(path, &["config", "core.autocrlf", "false"]);
    let commit = |content: &str| {
        std::fs::write(path.join("f.txt"), content).unwrap();
        git(path, &["add", "f.txt"]);
        git(path, &["commit", "-qm", content.trim()]);
    };
    commit("base\n");
    git(path, &["checkout", "-qb", "topic"]);
    commit("first\n");
    commit("second\n");
    let patches = git(path, &["format-patch", "--stdout", "main..topic"]);
    git(path, &["checkout", "-q", "main"]);
    commit("main\n");
    let mailbox = path.join(".git/patches.mbox");
    std::fs::write(&mailbox, patches + "\n").unwrap();
    let run = |args: &[&str]| {
        common::git()
            .args(args)
            .current_dir(path)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(!run(&["am", "-q", "-3", mailbox.to_str().unwrap()]));
    let root = path.to_str().unwrap();
    let step = || {
        let detail = ctrlgit_core::ops::operation_detail(root, "am").expect("the patch");
        (detail.current_step, detail.total_steps)
    };
    assert_eq!(step(), (Some(1), Some(2)));
    let first = ctrlgit_core::ops::operation_step(root);
    assert!(!run(&["am", "--skip"]));
    assert_eq!(step(), (Some(2), Some(2)));
    assert_ne!(ctrlgit_core::ops::operation_step(root), first);
}

/// A conflicted `README.md` on `main`: both sides changed its first line, and `extra` (a
/// heading underlined with seven `=`, for instance) sits below the conflict.
fn repo_with_markdown_conflict(extra: &str) -> TestRepo {
    let repo = TestRepo::new();
    let path = repo.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "CtrlGit Test"]);
    git(path, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(path, &["config", "core.autocrlf", "false"]);
    git(path, &["config", "rerere.enabled", "false"]);
    std::fs::write(path.join("README.md"), format!("base\n\n{extra}")).unwrap();
    git(path, &["add", "README.md"]);
    git(path, &["commit", "-qm", "base"]);
    git(path, &["checkout", "-qb", "incoming"]);
    std::fs::write(path.join("README.md"), format!("incoming\n\n{extra}")).unwrap();
    git(path, &["commit", "-qam", "incoming"]);
    git(path, &["checkout", "-q", "main"]);
    std::fs::write(path.join("README.md"), format!("current\n\n{extra}")).unwrap();
    git(path, &["commit", "-qam", "current"]);
    let merge = common::git()
        .args(["merge", "incoming"])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge should conflict");
    repo
}

#[test]
fn a_heading_underline_or_an_indented_marker_is_not_a_conflict() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 17: seven `=` under a seven-letter heading, and markers
    // quoted in an indented example, used to block "Mark resolved".
    let text = "Install\n=======\n\n    <<<<<<< HEAD\n    =======\n    >>>>>>> topic\n";
    let repo = repo_with_markdown_conflict(text);
    let root = repo.path().to_str().unwrap();
    std::fs::write(repo.path().join("README.md"), format!("resolved\n\n{text}")).unwrap();
    mark_conflict_resolved(root, "README.md").expect("no conflict left");
    assert!(get_unresolved_conflict_paths(root).unwrap().is_empty());
    assert_eq!(
        git(repo.path(), &["show", ":README.md"]),
        format!("resolved\n\n{text}")
    );
}

#[test]
fn leftover_markers_block_mark_resolved_until_confirmed() {
    let repo = repo_with_markdown_conflict("");
    let root = repo.path().to_str().unwrap();
    let paths = vec!["README.md".to_string()];

    // The marker lines git wrote, without the `=======` (deleted by hand): still a conflict.
    let content = std::fs::read_to_string(repo.path().join("README.md")).unwrap();
    let without_separator: String = content
        .lines()
        .filter(|line| *line != "=======")
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(repo.path().join("README.md"), &without_separator).unwrap();
    let failures = ctrlgit_core::ops::mark_conflicts_resolved(root, &paths);
    assert_eq!(failures.len(), 1);
    assert!(
        ctrlgit_core::ops::is_conflict_markers_error(&failures[0].1),
        "{:?}",
        failures[0].1
    );
    assert_eq!(
        get_unresolved_conflict_paths(root).unwrap(),
        paths,
        "nothing staged"
    );

    // Confirmed in the dialog: staged as it is, like `git add`.
    assert!(ctrlgit_core::ops::mark_conflicts_resolved_with_markers(root, &paths).is_empty());
    assert!(get_unresolved_conflict_paths(root).unwrap().is_empty());
    assert_eq!(git(repo.path(), &["show", ":README.md"]), without_separator);
}

#[test]
fn markers_follow_the_conflict_marker_size_attribute() {
    let repo = repo_with_markdown_conflict("");
    let root = repo.path().to_str().unwrap();
    std::fs::write(
        repo.path().join(".gitattributes"),
        "*.md conflict-marker-size=10\n",
    )
    .unwrap();
    // Seven `<` are text in a file whose markers are ten long; ten are a conflict.
    std::fs::write(repo.path().join("README.md"), "<<<<<<< not a marker here\n").unwrap();
    mark_conflict_resolved(root, "README.md").expect("seven < with a marker size of 10");

    let repo = repo_with_markdown_conflict("");
    let root = repo.path().to_str().unwrap();
    std::fs::write(
        repo.path().join(".gitattributes"),
        "*.md conflict-marker-size=10\n",
    )
    .unwrap();
    std::fs::write(
        repo.path().join("README.md"),
        "<<<<<<<<<< HEAD\nx\n>>>>>>>>>> incoming\n",
    )
    .unwrap();
    mark_conflict_resolved(root, "README.md").expect_err("ten < with a marker size of 10");
}

#[test]
fn lines_starting_with_hash_stay_in_the_messages_written_in_the_app() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 16: `## Summary` and `#123` used to be cut as comments.
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().unwrap();
    resolve_conflict_with_side(root, "conflict.txt", false).expect("take incoming");
    ctrlgit_core::ops::continue_operation(
        root,
        "merge",
        Some("Merge incoming\n\n## Summary\n#123 fixed"),
    )
    .expect("commit the merge");
    assert_eq!(
        git(repo.path(), &["log", "-1", "--format=%B"]).trim(),
        "Merge incoming\n\n## Summary\n#123 fixed"
    );

    // A cherry-pick stopped on a conflict: the message shown keeps the commit's own `#` lines
    // and drops only git's `# Conflicts:` block; continued, the commit keeps them.
    let path = repo.path();
    git(path, &["checkout", "-q", "-b", "other", "main~1"]);
    std::fs::write(path.join("conflict.txt"), "other\n").unwrap();
    git(
        path,
        &["commit", "-qam", "other change\n\n## Summary\n#123 fixed"],
    );
    git(path, &["checkout", "-q", "main"]);
    let pick = common::git()
        .args(["cherry-pick", "other"])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!pick.status.success());
    let detail =
        ctrlgit_core::ops::operation_detail(root, "cherry-pick").expect("cherry-pick detail");
    assert_eq!(
        detail.message.as_deref(),
        Some("other change\n\n## Summary\n#123 fixed")
    );
    save_conflict_resolution(root, "conflict.txt", "picked\n").unwrap();
    ctrlgit_core::ops::continue_operation(root, "cherry-pick", detail.message.as_deref())
        .expect("continue");
    assert_eq!(
        git(path, &["log", "-1", "--format=%B"]).trim(),
        "other change\n\n## Summary\n#123 fixed"
    );

    // Two commits picked, stopped on the first: continued, the second is picked too.
    git(path, &["checkout", "-q", "-b", "two", "main~2"]);
    std::fs::write(path.join("conflict.txt"), "two\n").unwrap();
    git(path, &["commit", "-qam", "first of two"]);
    std::fs::write(path.join("later.txt"), "later\n").unwrap();
    git(path, &["add", "later.txt"]);
    git(path, &["commit", "-qm", "second of two"]);
    git(path, &["checkout", "-q", "main"]);
    let pick = common::git()
        .args(["cherry-pick", "two~1", "two"])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!pick.status.success());
    save_conflict_resolution(root, "conflict.txt", "both\n").unwrap();
    ctrlgit_core::ops::continue_operation(root, "cherry-pick", Some("first of two\n\n#7"))
        .expect("continue");
    assert_eq!(
        git(path, &["log", "-2", "--format=%B"]).trim(),
        "second of two\n\nfirst of two\n\n#7"
    );
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(path),
        None,
        "the sequence is over"
    );
}

#[test]
fn test_am_conflict_detection_abort_and_continue() {
    let repo = TestRepo::new();
    let path = repo.path();
    let root = path.to_str().unwrap();

    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "Test User"]);
    git(path, &["config", "user.email", "test@example.com"]);
    git(path, &["config", "commit.gpgsign", "false"]);

    std::fs::write(path.join("file.txt"), "line 1\n").unwrap();
    git(path, &["add", "file.txt"]);
    git(path, &["commit", "-qm", "initial commit"]);

    std::fs::write(path.join("file.txt"), "feature line\n").unwrap();
    git(path, &["commit", "-qam", "add feature"]);

    let patch = common::git()
        .args(["format-patch", "-1", "HEAD", "--stdout"])
        .current_dir(path)
        .output()
        .unwrap()
        .stdout;
    let patch_path = path.join("test.patch");
    std::fs::write(&patch_path, patch).unwrap();

    // Reset to initial and create conflicting change
    git(path, &["reset", "--hard", "HEAD~1"]);
    std::fs::write(path.join("file.txt"), "conflicting change\n").unwrap();
    git(path, &["commit", "-qam", "main conflicting commit"]);

    // 1. Run git am which fails with conflict
    let am_res = common::git()
        .args(["am", patch_path.to_str().unwrap()])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!am_res.status.success(), "am should conflict");

    // 2. Detection
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(path),
        Some("am".to_string()),
        "detect_operation should identify in-progress am"
    );

    let detail = ctrlgit_core::ops::operation_detail(root, "am").expect("am detail");
    assert_eq!(detail.kind, "am");
    assert!(detail.source.contains("add feature"));

    // 3. Test aborting (test both passing 'am' and fallback when 'rebase' was passed from stale UI)
    ctrlgit_core::ops::abort_operation(root, "rebase")
        .expect("fallback abort rebase->am must succeed");
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(path),
        None,
        "operation must be cleared after abort"
    );

    // 4. Re-run git am to test conflict resolution and continue
    let am_res2 = common::git()
        .args(["am", patch_path.to_str().unwrap()])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!am_res2.status.success());
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(path),
        Some("am".to_string())
    );

    // Resolve conflict
    std::fs::write(path.join("file.txt"), "resolved content\n").unwrap();
    git(path, &["add", "file.txt"]);

    // Continue operation
    ctrlgit_core::ops::continue_operation(root, "am", Some("add feature (resolved)"))
        .expect("continue am must succeed");
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(path),
        None,
        "am must be finished after continue"
    );

    let last_msg = git(path, &["log", "-1", "--format=%B"]);
    assert!(last_msg.contains("add feature (resolved)"));
    assert_eq!(
        std::fs::read_to_string(path.join("file.txt")).unwrap(),
        "resolved content\n"
    );
}

/// A merge of `current` and `incoming` (`None`: the file is added by both), stopped at its
/// conflict in `a.txt`.
fn merge_of(
    base: Option<&str>,
    current: &str,
    incoming: &str,
    config: &[(&str, &str)],
) -> TestRepo {
    let repo = TestRepo::new();
    let root = repo.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "CtrlGit Test"]);
    git(root, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(root, &["config", "core.autocrlf", "false"]);
    for (key, value) in config {
        git(root, &["config", key, value]);
    }
    std::fs::write(root.join("seed.txt"), "seed\n").expect("write seed");
    if let Some(base) = base {
        std::fs::write(root.join("a.txt"), base).expect("write base");
    }
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["checkout", "-qb", "incoming"]);
    std::fs::write(root.join("a.txt"), incoming).expect("write incoming");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "incoming"]);
    git(root, &["checkout", "-q", "main"]);
    std::fs::write(root.join("a.txt"), current).expect("write current");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "current"]);
    let merge = common::git()
        .args(["merge", "incoming"])
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(!merge.status.success(), "the merge stops at a conflict");
    repo
}

fn whole_sides(repo: &TestRepo) -> Vec<(String, String)> {
    let root = repo.path().to_str().expect("UTF-8 path");
    get_conflict_versions(root, "a.txt")
        .expect("read conflict versions")
        .whole_conflicts
        .expect("the conflicts with each side whole")
        .into_iter()
        .filter_map(|piece| match piece {
            ConflictPiece::Conflict {
                current, incoming, ..
            } => Some((current.concat(), incoming.concat())),
            ConflictPiece::Context(_) => None,
        })
        .collect()
}

#[test]
fn a_long_shared_stretch_does_not_split_two_functions_added_together() {
    let shared = "    let a = 1;\n    let b = 2;\n    let c = 3;\n    let d = 4;\n    let e = 5;\n";
    let current = format!("top\nfn current() {{\n{shared}    current();\n}}\n");
    let incoming = format!("top\nfn incoming() {{\n{shared}    incoming();\n}}\n");
    let repo = merge_of(Some("top\n"), &current, &incoming, &[]);
    let written = std::fs::read_to_string(repo.path().join("a.txt")).expect("read the conflict");
    assert_eq!(
        written.matches("<<<<<<<").count(),
        2,
        "git splits them around what they share: {written}"
    );
    assert_eq!(
        whole_sides(&repo),
        vec![(
            current["top\n".len()..].to_string(),
            incoming["top\n".len()..].to_string()
        )]
    );
}

#[test]
fn a_file_added_by_both_sides_is_one_conflict_of_both_files() {
    let repo = merge_of(None, "same\nours\nend\n", "same\ntheirs\nend\n", &[]);
    assert_eq!(
        whole_sides(&repo),
        vec![(
            "same\nours\nend\n".to_string(),
            "same\ntheirs\nend\n".to_string()
        )]
    );
}

#[test]
fn whole_conflicts_do_not_depend_on_the_conflict_style_configured() {
    let repo = merge_of(
        Some("top\nmiddle\n"),
        "top\nmiddle\nours\nend\n",
        "top\nmiddle\ntheirs\nend\n",
        &[("merge.conflictStyle", "zdiff3")],
    );
    assert_eq!(
        whole_sides(&repo),
        vec![("ours\nend\n".to_string(), "theirs\nend\n".to_string())]
    );
}

#[test]
fn parts_git_merged_by_itself_stay_merged_around_a_whole_conflict() {
    let base = "1\n2\n3\n4\n5\n6\n7\n8\n";
    let repo = merge_of(
        Some(base),
        "1 ours\n2\n3\n4\n5\n6\n7\n8\nours\nend\n",
        "1\n2\n3\n4\n5\n6\n7\n8 theirs\ntheirs\nend\n",
        &[],
    );
    let root = repo.path().to_str().expect("UTF-8 path");
    let versions = get_conflict_versions(root, "a.txt").expect("read conflict versions");
    let pieces = versions
        .whole_conflicts
        .expect("the conflicts with each side whole");
    assert_eq!(
        pieces[0],
        ConflictPiece::Context("1 ours\n2\n3\n4\n5\n6\n7\n".to_string())
    );
}

#[test]
fn a_file_edited_after_git_wrote_its_conflict_keeps_what_was_edited() {
    let repo = merge_of(Some("top\n"), "top\nours\nend\n", "top\ntheirs\nend\n", &[]);
    let file = repo.path().join("a.txt");
    let written = std::fs::read_to_string(&file).expect("read the conflict");
    std::fs::write(&file, written.replace("top\n", "edited top\n")).expect("edit the file");
    let root = repo.path().to_str().expect("UTF-8 path");
    let versions = get_conflict_versions(root, "a.txt").expect("read conflict versions");
    assert_eq!(versions.whole_conflicts, None, "the working tree wins");
}

#[test]
fn crlf_in_the_working_tree_is_kept_in_whole_conflicts() {
    let repo = merge_of(Some("top\n"), "top\nours\nend\n", "top\ntheirs\nend\n", &[]);
    let file = repo.path().join("a.txt");
    let written = std::fs::read_to_string(&file).expect("read the conflict");
    std::fs::write(&file, written.replace('\n', "\r\n")).expect("write CRLF");
    assert_eq!(
        whole_sides(&repo),
        vec![(
            "ours\r\nend\r\n".to_string(),
            "theirs\r\nend\r\n".to_string()
        )]
    );
}

/// A small pseudo-random generator: the same cases on every run and every platform.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % limit.max(1)
    }

    fn file(&mut self, lines: usize) -> Vec<String> {
        (0..lines)
            .map(|_| format!("line {}\n", self.below(6)))
            .collect()
    }

    fn edited(&mut self, base: &[String]) -> Vec<String> {
        let mut lines = base.to_vec();
        for _ in 0..=self.below(4) {
            let at = self.below(lines.len() + 1);
            match self.below(3) {
                0 => lines.insert(at, format!("new {}\n", self.below(3))),
                1 if at < lines.len() => {
                    lines.remove(at);
                }
                _ if at < lines.len() => lines[at] = format!("changed {}\n", self.below(3)),
                _ => lines.push("last\n".to_string()),
            }
        }
        lines
    }
}

fn merge_file(dir: &Path, extra: &[&str]) -> String {
    let output = common::git()
        .args(["merge-file", "-p", "--diff-algorithm=histogram"])
        .args(extra)
        .args(["current", "base", "incoming"])
        .current_dir(dir)
        .output()
        .expect("start git");
    assert!(
        output
            .status
            .code()
            .is_some_and(|code| (0..128).contains(&code)),
        "git merge-file failed"
    );
    String::from_utf8(output.stdout).expect("UTF-8 output")
}

fn sides(pieces: &[ConflictPiece]) -> (String, String) {
    let mut sides = (String::new(), String::new());
    for piece in pieces {
        match piece {
            ConflictPiece::Context(text) => {
                sides.0.push_str(text);
                sides.1.push_str(text);
            }
            ConflictPiece::Conflict {
                current, incoming, ..
            } => {
                sides.0.push_str(&current.concat());
                sides.1.push_str(&incoming.concat());
            }
        }
    }
    sides
}

/// Against git itself, on lines that repeat far more than code does, where two histogram
/// diffs can see different changes: `widen_conflicts` then gives up and git's text stands.
/// What it does give is always the same merge as git's.
#[test]
fn whole_conflicts_agree_with_git_on_random_merges() {
    let repo = TestRepo::new();
    let dir = repo.path();
    // `git merge-file` takes `--diff-algorithm` from 2.44 on; before, it has only Myers, while
    // a merge (ort, every git CtrlGit runs) diffs with histogram, which is what is compared here.
    let root = dir.to_str().expect("UTF-8 temp path");
    if !ctrlgit_core::ops::git_version(root)
        .is_some_and(|(major, minor, _)| (major, minor) >= (2, 44))
    {
        eprintln!("skipped: git merge-file takes --diff-algorithm from git 2.44");
        return;
    }
    let mut random = Random(0x5eed);
    let (mut conflicted, mut same_as_git, mut gave_up) = (0, 0, 0);
    for _ in 0..600 {
        let lines = 4 + random.below(30);
        let base = random.file(lines);
        let (current, incoming) = (random.edited(&base), random.edited(&base));
        let (base, current, incoming) = (base.concat(), current.concat(), incoming.concat());
        for (name, text) in [
            ("base", &base),
            ("current", &current),
            ("incoming", &incoming),
        ] {
            std::fs::write(dir.join(name), text).expect("write a version");
        }
        let written = merge_file(dir, &[]);
        if !written.contains("<<<<<<<") {
            continue;
        }
        conflicted += 1;
        let Some(pieces) = widen_conflicts(&written, &base, &current, &incoming) else {
            gave_up += 1;
            continue;
        };
        assert_eq!(
            sides(&pieces),
            sides(&parse_conflict_pieces(&written)),
            "base {base:?}\nA {current:?}\nB {incoming:?}"
        );
        let diff3 = parse_conflict_pieces(&merge_file(dir, &["--diff3"]));
        if pieces == diff3 {
            same_as_git += 1;
        }
    }
    let summary = format!(
        "{conflicted} conflicted, {same_as_git} as git merge-file --diff3, {gave_up} left to git"
    );
    assert!(conflicted > 200, "the cases are worth something: {summary}");
    assert!(same_as_git * 10 >= conflicted * 9, "{summary}");
}

/// *Mark Resolved* looks for conflict markers in the file's bytes: a file not in UTF-8 (Latin-1
/// here) still has the markers git wrote in it, and was staged unchecked; a binary file (a NUL
/// in its first 8000 bytes, as git tells one) never gets markers from git, so marker-like lines
/// in it are its content.
#[test]
fn markers_are_found_in_a_file_not_in_utf8_and_not_looked_for_in_a_binary_one() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    let file = repo.path().join("conflict.txt");
    std::fs::write(
        &file,
        b"caf\xe9\n<<<<<<< HEAD\ncurrent\n=======\nincoming\n>>>>>>> incoming\n",
    )
    .unwrap();
    let error = mark_conflict_resolved(root, "conflict.txt").expect_err("markers remain");
    assert!(
        ctrlgit_core::ops::is_conflict_markers_error(&error),
        "{error}"
    );
    std::fs::write(
        &file,
        b"\0binary\n<<<<<<< HEAD\n=======\n>>>>>>> incoming\n",
    )
    .unwrap();
    mark_conflict_resolved(root, "conflict.txt").expect("a binary file is staged");
    assert!(git(repo.path(), &["ls-files", "-u"]).is_empty());
}
