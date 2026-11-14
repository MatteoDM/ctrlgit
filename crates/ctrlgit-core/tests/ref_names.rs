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
