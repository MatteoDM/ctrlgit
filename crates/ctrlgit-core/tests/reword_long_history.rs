//! Rewording a commit far back in a long history: the commits after it are read and written
//! with one git command each, fed on stdin, more than a pipe holds.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A repository with `count` commits in a line, made in one `git fast-import`.
fn long_history(count: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ctrlgit_reword_long_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Test"]);
    git(&dir, &["config", "user.email", "test@example.com"]);
    git(&dir, &["config", "commit.gpgsign", "false"]);
    let mut stream = String::new();
    for i in 0..count {
        let message = format!("commit {i}\n");
        let content = format!("{i}\n");
        stream.push_str(&format!(
            "commit refs/heads/main\ncommitter Test <test@example.com> {} +0000\ndata {}\n{message}M 644 inline f.txt\ndata {}\n{content}\n",
            1_700_000_000 + i,
            message.len(),
            content.len()
        ));
    }
    let mut import = Command::new("git")
        .current_dir(&dir)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(import.wait().unwrap().success());
    git(&dir, &["reset", "-q", "--hard", "main"]);
    dir
}

#[test]
fn rewording_a_commit_with_thousands_after_it_finishes() {
    let dir = long_history(3_000);
    let first = git(&dir, &["rev-list", "--max-parents=0", "HEAD"])
        .trim()
        .to_string();
    let root = dir.to_string_lossy().to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(
            ctrlgit_core::ops::reword_commit(&root, &first, "reworded").map_err(|e| e.to_string()),
        );
    });
    rx.recv_timeout(Duration::from_secs(120))
        .expect("the reword finishes")
        .expect("the reword works");
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s", "main~2999"]).trim(),
        "reworded"
    );
    assert_eq!(git(&dir, &["rev-list", "--count", "main"]).trim(), "3000");
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s", "main"]).trim(),
        "commit 2999"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
