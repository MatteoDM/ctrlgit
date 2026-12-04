//! The table of the keys that run commands (`ctrlgit_core::trust_keys`) names every key the git
//! installed knows: `git help --config` prints them (with placeholders such as `<name>`), and
//! a key the table does not classify fails this test. A new version of git that adds a key is
//! noticed here, and the key is classified by hand (what git does with it, from its
//! documentation) before CtrlGit opens repositories without asking with it.
//!
//! It is a floor, not the whole list: git does not print the keys documented in other pages
//! (`filter.<driver>.process`, `tar.<format>.command`) nor those of Git LFS and Git Credential
//! Manager, which the table keeps by hand. To check another git than the one on `PATH` (the
//! table was made from Git 2.35 and Git 2.56.1), put its folder first on `PATH`:
//! `PATH=<git>/bin:$PATH cargo test -p ctrlgit-core --test trust_keys_cover_git`.

mod common;

use ctrlgit_core::trust_keys::is_classified;

/// `git help --config`'s keys, with git's placeholders (`<name>`, `<driver>`, `<url>`,
/// `<friendly-name>`, `<key-alias>`, ...) written as `*`.
fn keys_git_knows() -> Vec<String> {
    let output = common::git()
        .args(["help", "--config"])
        .output()
        .expect("run git help --config");
    assert!(
        output.status.success(),
        "git help --config: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        // The last line says where to read more ("'git help config' for more information").
        .filter(|line| !line.is_empty() && !line.contains(char::is_whitespace))
        .map(without_placeholders)
        .collect()
}

/// `diff.<driver>.textconv` as `diff.*.textconv`.
fn without_placeholders(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    let mut inside = false;
    for c in key.chars() {
        match c {
            '<' => {
                inside = true;
                out.push('*');
            }
            '>' if inside => inside = false,
            _ if inside => {}
            _ => out.push(c),
        }
    }
    out
}

#[test]
fn the_table_classifies_every_key_the_installed_git_knows() {
    let version = common::git()
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let keys = keys_git_knows();
    // Git 2.35 prints about 900 keys, Git 2.56 about 1 000: far fewer means the output was not
    // read as a list of keys, and the test would pass on nothing.
    assert!(
        keys.len() > 500,
        "{version}: only {} keys read from git help --config",
        keys.len()
    );
    let missing: Vec<&String> = keys.iter().filter(|key| !is_classified(key)).collect();
    assert!(
        missing.is_empty(),
        "{version} knows keys the table of crates/ctrlgit-core/src/trust_keys.rs does not \
         classify. Read what git does with each (git help config) and add it with its class:\n{}",
        missing
            .iter()
            .map(|key| format!("  {key}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn placeholders_become_wildcards() {
    assert_eq!(
        without_placeholders("diff.<driver>.textconv"),
        "diff.*.textconv"
    );
    assert_eq!(without_placeholders("credential.<url>.*"), "credential.*.*");
    assert_eq!(
        without_placeholders("hook.<friendly-name>.command"),
        "hook.*.command"
    );
    assert_eq!(
        without_placeholders("sendemail.<identity>.<config>"),
        "sendemail.*.*"
    );
    assert_eq!(without_placeholders("core.editor"), "core.editor");
}
