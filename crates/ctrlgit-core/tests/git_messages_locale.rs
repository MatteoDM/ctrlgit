//! git runs with its messages in English whatever the user's language
//! (docs/reviews/GIT_SEMANTICS_AUDIT.md, 14). A file of its own: the test sets the locale of the whole
//! process, which other tests running alongside in the same binary would see.

use ctrlgit_core::git::exec::git_exec;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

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

#[test]
fn git_speaks_english_to_ctrlgit_in_an_italian_session() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let area = std::env::temp_dir().join(format!(
        "ctrlgit_messages_locale_{}_{nanos}",
        std::process::id()
    ));
    let repo = area.as_path();
    fs::create_dir_all(repo).expect("create repository folder");
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "Test"]);
    git(repo, &["config", "user.email", "test@example.com"]);
    fs::write(repo.join("a.txt"), "a\n").expect("write");
    git(repo, &["add", "a.txt"]);
    git(repo, &["commit", "-qm", "base"]);
    git(repo, &["checkout", "-qb", "feature"]);
    git(
        repo,
        &["commit", "-q", "--allow-empty", "-m", "feature only"],
    );
    git(repo, &["checkout", "-q", "main"]);
    let root = repo.to_str().expect("UTF-8 path");

    // SAFETY: set before any other thread of this test binary starts a process.
    unsafe {
        std::env::set_var("LC_ALL", "it_IT.UTF-8");
        std::env::set_var("LC_CTYPE", "it_IT.UTF-8");
        std::env::set_var("LANGUAGE", "it:en");
    }

    // What git and the programs it starts (hooks, aliases) see.
    let env = git_exec(root, &["-c", "alias.show-env=!env", "show-env"]).expect("run alias");
    let vars: Vec<&str> = env.lines().collect();
    assert!(vars.contains(&"LC_MESSAGES=C"), "{env}");
    assert!(
        vars.contains(&"LANG=it_IT.UTF-8"),
        "the rest of the locale stays Italian: {env}"
    );
    assert!(
        !vars
            .iter()
            .any(|var| var.starts_with("LC_ALL=") || var.starts_with("LC_CTYPE=")),
        "{env}"
    );
    assert!(
        !vars.iter().any(|var| var.starts_with("LANGUAGE=")),
        "{env}"
    );

    // The text the UI recognises to offer a forced delete.
    let error = ctrlgit_core::ops::delete_branch(root, "feature", false).expect_err("not merged");
    assert!(error.to_string().contains("not fully merged"), "{error}");
    let _ = fs::remove_dir_all(&area);
}
