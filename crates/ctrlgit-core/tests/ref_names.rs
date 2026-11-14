//! `ops::ref_name_problem`, the check a dialog makes while a name is typed, agrees with
//! `git check-ref-format`, which decides when the branch or tag is made.

use std::process::Command;

fn git_takes(name: &str) -> bool {
    Command::new("git")
        .args(["check-ref-format", &format!("refs/heads/{name}")])
        .output()
        .expect("git runs")
        .status
        .success()
}

#[test]
fn the_names_refused_while_typing_are_the_ones_git_refuses() {
    let names = [
        "main",
        "feature/login-form",
        "v1.0.0",
        "fix_#42",
        "a.b",
        "release-2026.11",
        "naïve",
        "with space",
        " leading",
        "tab\tinside",
        "a..b",
        "a~1",
        "a^",
        "a:b",
        "what?",
        "star*",
        "open[",
        "back\\slash",
        "at@{now}",
        "/start",
        "end/",
        "double//slash",
        "ends.",
        ".hidden",
        "dir/.hidden",
        "name.lock",
        "dir.lock/name",
        "del\u{7f}",
        "user@host",
        "a@",
        "{braces}",
        "semi;colon",
        "quote\"d",
        "a.lock.b",
    ];
    for name in names {
        assert_eq!(
            ctrlgit_core::ops::ref_name_problem(name).is_none(),
            git_takes(name),
            "{name:?}: {:?}",
            ctrlgit_core::ops::ref_name_problem(name)
        );
    }
}

/// What `check-ref-format` allows under `refs/heads/` and git still refuses as a name typed
/// in a dialog: an option, and `HEAD`'s own shorthand.
#[test]
fn a_name_that_reads_as_an_option_or_as_head_is_refused_too() {
    assert!(ctrlgit_core::ops::ref_name_problem("-force").is_some());
    assert!(ctrlgit_core::ops::ref_name_problem("@").is_some());
    assert_eq!(ctrlgit_core::ops::ref_name_problem(""), None);
}

/// A name below an existing branch, or above one, is refused as git refuses it: `feature`
/// is a file where `feature/x` needs a folder.
#[test]
fn a_branch_beside_a_folder_of_the_same_name_is_refused_as_git_refuses_it() {
    let dir = std::env::temp_dir().join(format!("ctrlgit_ref_clash_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temporary repository");
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(&dir)
            .output()
            .expect("git runs")
    };
    assert!(git(&["init", "-q", "-b", "main"]).status.success());
    git(&["config", "user.name", "T"]);
    git(&["config", "user.email", "t@example.invalid"]);
    assert!(
        git(&["commit", "-q", "--allow-empty", "-m", "base"])
            .status
            .success()
    );
    assert!(git(&["branch", "feature"]).status.success());
    assert!(git(&["branch", "fix/ui"]).status.success());
    let existing = ["main", "feature", "fix/ui"];
    for (name, refused) in [
        ("feature/x", true),
        ("fix", true),
        ("feature-2", false),
        ("fix/other", false),
        ("features/x", false),
    ] {
        let clash = ctrlgit_core::ops::ref_folder_clash(name, existing);
        assert_eq!(clash.is_some(), refused, "{name}: {clash:?}");
        assert_eq!(
            !git(&["branch", name]).status.success(),
            refused,
            "{name}: git agrees"
        );
    }
    std::fs::remove_dir_all(&dir).expect("remove the temporary repository");
}
