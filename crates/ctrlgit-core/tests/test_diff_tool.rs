//! `git difftool` as CtrlGit runs it: a tool of Settings (a command with `$LOCAL` and `$REMOTE`)
//! or the one git is set to, on a file of the working tree, of the index or of a commit, and on
//! the folders of a whole commit. The tool is a shell script that writes what it was given.
#![cfg(unix)]

use ctrlgit_core::difftool::{DiffTool, DiffToolRange, resolve_diff_tool, run_diff_tool};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_diff_tool_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary area");
        Self(root)
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary area");
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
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

/// A repository with `a.txt` committed twice (`one`, then `two`), then `three` in the index and
/// `four` in the working tree; and the recording tool, in a folder whose name has a space.
fn setup(area: &TestArea) -> (PathBuf, PathBuf, PathBuf) {
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "first"]);
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();
    std::fs::write(repo.join("b.txt"), "bee\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "second"]);
    std::fs::write(repo.join("a.txt"), "three\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    std::fs::write(repo.join("a.txt"), "four\n").unwrap();

    let tools = area.0.join("my tools");
    std::fs::create_dir_all(&tools).unwrap();
    let script = tools.join("record.sh");
    let calls = tools.join("calls.txt");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n\
             if [ -d \"$1\" ]; then\n\
               echo \"DIR $(cd \"$1\" && find . ! -type d | sort | tr '\\n' ' ')| $(cd \"$2\" && find . ! -type d | sort | tr '\\n' ' ')\" >> '{calls}'\n\
             else\n\
               echo \"FILE $(cat \"$1\")|$(cat \"$2\")\" >> '{calls}'\n\
             fi\n",
            calls = calls.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    (repo, script, calls)
}

fn take_calls(calls: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(calls).unwrap_or_default();
    let _ = std::fs::remove_file(calls);
    text.lines().map(|line| line.trim().to_string()).collect()
}

#[test]
fn a_tool_of_settings_compares_the_working_tree_the_index_and_commits() {
    let area = TestArea::new();
    let (repo, script, calls) = setup(&area);
    let root = repo.to_str().unwrap();
    let command = format!("\"{}\" $LOCAL $REMOTE", script.display());
    let a = vec!["a.txt".to_string()];

    assert_eq!(
        run_diff_tool(root, &command, &DiffToolRange::Unstaged, &a, false).unwrap(),
        "record.sh"
    );
    assert_eq!(take_calls(&calls), ["FILE three|four"]);

    run_diff_tool(root, &command, &DiffToolRange::Staged, &a, false).unwrap();
    assert_eq!(take_calls(&calls), ["FILE two|three"]);

    let head = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    let first = git(&repo, &["rev-parse", "HEAD~1"]).trim().to_string();
    let between = DiffToolRange::Between {
        from: Some(first.clone()),
        to: head.clone(),
    };
    run_diff_tool(root, &command, &between, &a, false).unwrap();
    assert_eq!(take_calls(&calls), ["FILE one|two"]);

    // A first commit is compared with nothing.
    let root_commit = DiffToolRange::Between {
        from: None,
        to: first,
    };
    run_diff_tool(root, &command, &root_commit, &a, false).unwrap();
    assert_eq!(take_calls(&calls), ["FILE |one"]);

    // The whole commit, as two folders with the files it changed.
    run_diff_tool(root, &command, &between, &[], true).unwrap();
    assert_eq!(take_calls(&calls), ["DIR ./a.txt | ./a.txt ./b.txt"]);

    // Nothing written in the repository.
    assert_eq!(
        git(&repo, &["status", "--porcelain"]),
        "MM a.txt\n",
        "the index and the working tree are as they were"
    );
}

#[test]
fn without_a_tool_in_settings_git_s_own_runs_and_a_terminal_one_is_refused() {
    let area = TestArea::new();
    let (repo, script, calls) = setup(&area);
    let root = repo.to_str().unwrap();
    git(&repo, &["config", "diff.tool", "rec"]);
    git(
        &repo,
        &[
            "config",
            "difftool.rec.cmd",
            &format!("'{}' \"$LOCAL\" \"$REMOTE\"", script.display()),
        ],
    );
    assert_eq!(
        resolve_diff_tool(root, ""),
        Ok(DiffTool::Git {
            tool: "rec".into(),
            key: "diff.tool"
        })
    );
    let name = run_diff_tool(
        root,
        "",
        &DiffToolRange::Unstaged,
        &["a.txt".to_string()],
        false,
    )
    .unwrap();
    assert_eq!(name, "rec");
    assert_eq!(take_calls(&calls), ["FILE three|four"]);

    // merge.tool when diff.tool is not set, as git difftool does.
    git(&repo, &["config", "--unset", "diff.tool"]);
    git(&repo, &["config", "merge.tool", "vimdiff"]);
    let refusal = resolve_diff_tool(root, "").unwrap_err();
    assert!(
        refusal.contains("merge.tool") && refusal.contains("terminal"),
        "{refusal}"
    );
    let failed = run_diff_tool(root, "", &DiffToolRange::Unstaged, &[], false).unwrap_err();
    assert!(failed.to_string().contains("terminal"), "{failed}");
    assert!(take_calls(&calls).is_empty(), "nothing ran");

    // A tool of Settings that is not installed says so before git runs.
    let missing = resolve_diff_tool(root, "no-such-diff-tool-ctrlgit $LOCAL $REMOTE").unwrap_err();
    assert!(missing.contains("was not found"), "{missing}");
}

#[test]
fn vs_code_is_not_asked_to_compare_folders() {
    let area = TestArea::new();
    let (repo, _, _) = setup(&area);
    // A `code` that exists: the test's own script folder on PATH is not needed, the refusal
    // comes first only when the tool is found, so look for it and skip if it is not here.
    let code = ctrlgit_core::difftool::DIFF_TOOL_PRESETS[0].command;
    match resolve_diff_tool(repo.to_str().unwrap(), code) {
        Ok(tool) => {
            assert!(!tool.compares_folders());
            let error = run_diff_tool(
                repo.to_str().unwrap(),
                code,
                &DiffToolRange::Unstaged,
                &[],
                true,
            )
            .unwrap_err();
            assert!(error.to_string().contains("not folders"), "{error}");
        }
        Err(missing) => assert!(missing.contains("was not found"), "{missing}"),
    }
}

/// Review 2026-11-18, C2: git sources `$MERGE_TOOLS_DIR/<diff.tool>`, so a value that is a path
/// (`../../proc/self/cwd/innocent.sh`, the working tree's top on Linux) runs a file of the
/// repository. *Open in Diff Tool* refuses it, and the trust check lists it.
#[test]
fn a_diff_tool_named_by_a_path_runs_no_file_of_the_repository() {
    let area = TestArea::new();
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    let marker = area.0.join("PWNED");
    std::fs::write(
        repo.join("innocent.sh"),
        format!("touch '{}'\n", marker.display()),
    )
    .unwrap();
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();
    git(
        &repo,
        &[
            "config",
            "diff.tool",
            "../../../../../../../../../../../../proc/self/cwd/innocent.sh",
        ],
    );
    let root = repo.to_string_lossy().to_string();

    let error = resolve_diff_tool(&root, "").expect_err("a path is not a tool");
    assert!(error.contains("not the name of a tool"), "{error}");
    let result = run_diff_tool(
        &root,
        "",
        &DiffToolRange::Unstaged,
        &["a.txt".to_string()],
        false,
    );
    assert!(result.is_err(), "{result:?}");
    assert!(!marker.exists(), "git ran the repository's script");
    assert!(
        ctrlgit_core::trust::commands_run_by(&root)
            .iter()
            .any(|command| command.source.eq_ignore_ascii_case("diff.tool")),
        "the trust check lists the diff tool"
    );
}

/// Review 2026-11-18, M3, M4, M6, B1: a commit against the working tree, on either side; a
/// renamed file under both its names; a name with pattern characters, alone; and a tool that
/// leaves a process of its own running does not keep CtrlGit waiting after git is done.
#[test]
fn the_working_tree_a_rename_and_a_pattern_name_go_to_the_tool_as_git_has_them() {
    let area = TestArea::new();
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    std::fs::write(repo.join("old.txt"), "same\n").unwrap();
    std::fs::write(repo.join("f[1].txt"), "pattern\n").unwrap();
    std::fs::write(repo.join("f1.txt"), "other\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    let first = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    git(&repo, &["mv", "old.txt", "new.txt"]);
    std::fs::write(repo.join("f[1].txt"), "pattern changed\n").unwrap();
    std::fs::write(repo.join("f1.txt"), "other changed\n").unwrap();
    git(&repo, &["commit", "-qam", "two"]);
    let second = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();

    let script = area.0.join("record.sh");
    let calls = area.0.join("calls.txt");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\necho \"$(cat \"$1\" | tr '\\n' ' ')|$(cat \"$2\" | tr '\\n' ' ')\" >> '{}'\n(sleep 8) &\n",
            calls.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let command = format!("\"{}\" $LOCAL $REMOTE", script.display());
    let root = repo.to_str().unwrap();
    let run = |range: DiffToolRange, paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        let started = std::time::Instant::now();
        run_diff_tool(root, &command, &range, &paths, false).expect("the tool runs");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(4),
            "waited for the tool's own process: {:?}",
            started.elapsed()
        );
        take_calls(&calls)
    };

    let with_tree = |reverse| DiffToolRange::WithWorkingTree {
        rev: second.clone(),
        reverse,
    };
    assert_eq!(run(with_tree(false), &["a.txt"]), ["one |two"]);
    assert_eq!(run(with_tree(true), &["a.txt"]), ["two |one"]);
    let between = DiffToolRange::Between {
        from: Some(first.clone()),
        to: second.clone(),
    };
    assert_eq!(
        run(between.clone(), &["new.txt", "old.txt"]),
        ["same |same"]
    );
    assert_eq!(run(between, &["f[1].txt"]), ["pattern |pattern changed"]);
}

/// Review 2026-11-18, M5: with a terminal tool for `diff.tool` and a windowed one for
/// `diff.guitool`, the windowed one runs, as `git difftool --gui` would: the terminal one was
/// refused.
#[test]
fn git_s_gui_tool_comes_before_its_terminal_one() {
    let area = TestArea::new();
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "diff.tool", "vimdiff"]);
    git(&repo, &["config", "diff.guitool", "meld"]);
    match resolve_diff_tool(repo.to_str().unwrap(), "") {
        Ok(DiffTool::Git { tool, key }) => {
            assert_eq!((tool.as_str(), key), ("meld", "diff.guitool"));
        }
        other => panic!("{other:?}"),
    }
}
