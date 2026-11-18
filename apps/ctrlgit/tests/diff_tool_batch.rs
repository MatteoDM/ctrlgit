//! A `.cmd` diff tool (VS Code's `code.cmd`) is started through the real `ctrlgit` executable
//! (`ctrlgit_core::difftool::run_as_tool_launcher`), which quotes its arguments for `cmd.exe`.
//! Started by git's shell, a file named `x&md,pwned&.txt` ran `md pwned` in the repository
//! (review 2026-11-18, W1).
#![cfg(windows)]

use ctrlgit_core::difftool::{DiffToolRange, run_diff_tool, set_tool_launcher};
use std::path::{Path, PathBuf};
use std::process::Command;

const NAME: &str = "x&md,pwned&.txt";

fn git(root: &Path, args: &[&str]) {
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
}

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_batch_diff_tool_gets_a_file_name_cmd_would_run_as_a_command() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let area = Area(
        std::env::temp_dir().join(format!("cg_diff_tool_batch_{}_{nanos}", std::process::id())),
    );
    let repo = area.0.join("repo");
    let tools = area.0.join("my tools");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&tools).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join(NAME), "one\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "first"]);
    std::fs::write(repo.join(NAME), "two\n").unwrap();

    // Writes its two arguments, one a line, without cmd.exe reading them again.
    let calls = tools.join("calls.txt");
    std::fs::write(
        tools.join("record.cmd"),
        "@echo off\r\nsetlocal EnableDelayedExpansion\r\nset \"one=%~1\"\r\nset \"two=%~2\"\r\n\
         >>\"%~dp0calls.txt\" echo(!one!\r\n>>\"%~dp0calls.txt\" echo(!two!\r\n",
    )
    .unwrap();
    let command = format!("\"{}\" $LOCAL $REMOTE", tools.join("record.cmd").display());
    let root = repo.to_string_lossy().into_owned();
    let paths = [NAME.to_string()];

    // Without the launcher a batch file is refused, and nothing runs.
    set_tool_launcher(None);
    let refused = run_diff_tool(&root, &command, &DiffToolRange::Unstaged, &paths, false)
        .expect_err("a batch file without the launcher");
    assert!(refused.to_string().contains("batch file"), "{refused}");
    assert!(!calls.exists());

    set_tool_launcher(Some(PathBuf::from(env!("CARGO_BIN_EXE_ctrlgit"))));
    run_diff_tool(&root, &command, &DiffToolRange::Unstaged, &paths, false)
        .expect("open the file in the diff tool");
    set_tool_launcher(None);

    assert!(
        !repo.join("pwned").exists(),
        "cmd.exe ran a command from the file's name"
    );
    let recorded = std::fs::read_to_string(&calls).expect("the tool ran");
    let lines: Vec<&str> = recorded.lines().collect();
    assert_eq!(lines.len(), 2, "{recorded}");
    assert!(lines[0].ends_with(NAME), "{recorded}");
    assert_eq!(lines[1], NAME);
}
