mod common;
use ctrlgit_core::config::AppConfig;
use ctrlgit_core::ops::*;
use ctrlgit_core::repo::{assemble_repo_state, get_commit_detail};
use ctrlgit_core::types::DiffSource;
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::fs;
use std::process::Command;

fn run_cmd(dir: &str, cmd: &str, args: &[&str]) {
    let status = Command::new(cmd)
        .args(args)
        .current_dir(dir)
        .status()
        .expect("command should run");
    assert!(status.success(), "Command failed: {} {:?}", cmd, args);
}

#[test]
fn test_live_git_operations_and_diagnostics() {
    let temp_root = std::env::temp_dir().join(format!("ctrlgit_live_test_{}", std::process::id()));
    if temp_root.exists() {
        let _ = fs::remove_dir_all(&temp_root);
    }
    fs::create_dir_all(&temp_root).expect("create temp dir");
    let repo_dir = temp_root.to_str().unwrap();

    println!("Initializing test repo at: {}", repo_dir);

    // 1. Initialize git repo
    run_cmd(repo_dir, "git", &["init", "-b", "main"]);
    run_cmd(repo_dir, "git", &["config", "user.name", "CtrlGit Tester"]);
    run_cmd(
        repo_dir,
        "git",
        &["config", "user.email", "tester@ctrlgit.app"],
    );
    run_cmd(repo_dir, "git", &["config", "commit.gpgsign", "false"]);

    // 2. Commit 1: Initial commit
    fs::write(
        temp_root.join("README.md"),
        "# CtrlGit Test Repo\nInitial line\n",
    )
    .unwrap();
    run_cmd(repo_dir, "git", &["add", "README.md"]);
    run_cmd(repo_dir, "git", &["commit", "-m", "Initial commit on main"]);

    // 3. Commit 2: Add code
    fs::create_dir_all(temp_root.join("src")).unwrap();
    fs::write(
        temp_root.join("src/main.rs"),
        "fn main() {\n    println!(\"Hello CtrlGit!\");\n}\n",
    )
    .unwrap();
    run_cmd(repo_dir, "git", &["add", "src/main.rs"]);
    run_cmd(repo_dir, "git", &["commit", "-m", "feat: add main.rs"]);
    run_cmd(repo_dir, "git", &["tag", "v0.1.0"]);

    // 4. Branch out: feature/alpha
    run_cmd(repo_dir, "git", &["checkout", "-b", "feature/alpha"]);
    fs::write(
        temp_root.join("src/utils.rs"),
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n",
    )
    .unwrap();
    fs::write(
        temp_root.join("src/main.rs"),
        "mod utils;\nfn main() {\n    println!(\"Result: {}\", utils::add(2, 3));\n}\n",
    )
    .unwrap();
    run_cmd(repo_dir, "git", &["add", "."]);
    run_cmd(
        repo_dir,
        "git",
        &["commit", "-m", "feat(alpha): implement add utility"],
    );

    // 5. Back to main, make commit on main
    run_cmd(repo_dir, "git", &["checkout", "main"]);
    fs::write(
        temp_root.join("README.md"),
        "# CtrlGit Test Repo\nUpdated on main\n",
    )
    .unwrap();
    run_cmd(repo_dir, "git", &["add", "README.md"]);
    run_cmd(
        repo_dir,
        "git",
        &["commit", "-m", "docs: update readme on main"],
    );

    // 6. Merge feature/alpha into main
    run_cmd(
        repo_dir,
        "git",
        &[
            "merge",
            "--no-ff",
            "-m",
            "Merge branch 'feature/alpha' into main",
            "feature/alpha",
        ],
    );
    run_cmd(
        repo_dir,
        "git",
        &["tag", "-a", "v1.0.0", "-m", "Release v1.0.0"],
    );

    // 7. Stash with untracked file
    fs::write(
        temp_root.join("src/main.rs"),
        "// Work in progress\nfn main() {}\n",
    )
    .unwrap();
    fs::write(temp_root.join("untracked_scratch.tmp"), "scratchpad\n").unwrap();
    run_cmd(
        repo_dir,
        "git",
        &["stash", "push", "-u", "-m", "WIP stash with untracked"],
    );

    // 8. Working changes: staged file, unstaged modified file, untracked file
    fs::write(
        temp_root.join("README.md"),
        "# CtrlGit Test Repo\nStaged changes ready to commit\n",
    )
    .unwrap();
    run_cmd(repo_dir, "git", &["add", "README.md"]);

    fs::write(
        temp_root.join("src/main.rs"),
        "// Final changes before test\nfn main() {\n    println!(\"Tested\");\n}\n",
    )
    .unwrap();
    fs::write(
        temp_root.join("new_file.txt"),
        "A newly added untracked file\n",
    )
    .unwrap();

    // ==========================================================
    // NOW RUN CTRLGIT-CORE OPERATIONS & VERIFY COMMAND LOG
    // ==========================================================
    clear_git_command_log();

    let config = AppConfig::default();
    let state = assemble_repo_state(repo_dir, 50, None, None, &config)
        .expect("assemble_repo_state should succeed");

    println!(
        "Assembled repo: {} commits, {} changes ({} staged, {} unstaged), {} stashes",
        state.rows.len(),
        state.changes,
        state.working.staged.len(),
        state.working.unstaged.len(),
        state.stashes.len()
    );

    assert_eq!(state.branch.as_deref(), Some("main"));
    assert!(
        state.rows.len() >= 4,
        "Should have at least 4 commits (initial, feat, docs, merge)"
    );
    assert_eq!(state.stashes.len(), 1, "Should have 1 stash");
    assert_eq!(state.working.staged.len(), 1, "Should have 1 staged file");
    assert_eq!(
        state.working.unstaged.len(),
        2,
        "Should have 2 unstaged files (main.rs modified + new_file.txt untracked)"
    );

    // Test commit detail and diff on EVERY commit in the repository
    for row in &state.rows {
        let detail = get_commit_detail(repo_dir, &row.hash)
            .expect("get_commit_detail should not fail")
            .expect("detail should exist");

        println!(
            "Commit: {} - {} (parents: {})",
            &row.hash[..7],
            row.subject,
            detail.parents.len()
        );

        let _patches =
            get_commit_diff(repo_dir, &row.hash).expect("get_commit_diff should succeed");
        for file in &detail.files {
            let diff_source = DiffSource::Commit {
                hash: row.hash.clone(),
                parent: detail.parents.first().cloned(),
            };
            let file_diff = get_file_diff(repo_dir, &diff_source, &file.path, &file.status)
                .expect("get_file_diff should succeed");
            assert!(
                !file_diff.is_empty(),
                "Diff should not be empty for changed file"
            );
        }
    }

    // Test staged and unstaged file diffs
    let staged_file = &state.working.staged[0];
    let staged_diff = get_file_diff(
        repo_dir,
        &DiffSource::Staged,
        &staged_file.path,
        &staged_file.status,
    )
    .expect("staged file diff should succeed");
    assert!(!staged_diff.is_empty(), "Staged diff should have content");

    let unstaged_file = &state.working.unstaged[0];
    let unstaged_diff = get_file_diff(
        repo_dir,
        &DiffSource::Unstaged,
        &unstaged_file.path,
        &unstaged_file.status,
    )
    .expect("unstaged file diff should succeed");
    assert!(
        !unstaged_diff.is_empty(),
        "Unstaged diff should have content"
    );

    // Test staging, unstaging, and committing through CtrlGit
    unstage_files(repo_dir, std::slice::from_ref(&staged_file.path))
        .expect("unstage should succeed");
    let after_unstage = assemble_repo_state(repo_dir, 50, None, None, &config).unwrap();
    assert_eq!(after_unstage.working.staged.len(), 0);

    stage_files(repo_dir, &["new_file.txt".to_string()]).expect("stage new file should succeed");
    let after_stage = assemble_repo_state(repo_dir, 50, None, None, &config).unwrap();
    assert_eq!(after_stage.working.staged.len(), 1);

    commit_changes(repo_dir, "feat: commit new_file.txt via ctrlgit", false)
        .expect("commit should succeed");
    let after_commit = assemble_repo_state(repo_dir, 50, None, None, &config).unwrap();
    assert_eq!(after_commit.working.staged.len(), 0);

    // Test compare diff between main and feature/alpha
    let compare_diff =
        get_compare_diff(repo_dir, "feature/alpha", "main").expect("compare diff should succeed");
    assert!(
        !compare_diff.is_empty(),
        "Compare diff should contain differences"
    );

    // ==========================================================
    // INSPECT COMMAND LOG FOR ANY FAILURES (exit != 0)
    // ==========================================================
    let command_logs = get_git_command_log();
    println!(
        "\n=== CtrlGit Command Log (Total {} executed) ===",
        command_logs.len()
    );
    let mut failures = Vec::new();
    for entry in &command_logs {
        if !entry.success {
            failures.push(entry.clone());
            println!(
                "❌ FAILED: {} -> Exit {:?} | STDERR: {}",
                entry.command, entry.exit_code, entry.stderr
            );
        } else {
            println!("✔ [{}ms] {}", entry.duration_ms, entry.command);
        }
    }

    // Clean up temp dir
    let _ = fs::remove_dir_all(&temp_root);

    assert!(
        failures.is_empty(),
        "Expected 0 git command failures, but found {}: {:?}",
        failures.len(),
        failures
    );
    println!(
        "✅ All CtrlGit operations completed with 100% success and 0 errors in Git console log!"
    );
}
