//! What the diff on screen shows is letters: a patch made from it would write other bytes, forget a
//! permission, land in another block. Lines are staged, unstaged and discarded in one place,
//! `ops::apply_picked_lines`, from the bytes of the file, and every `git apply` CtrlGit runs for itself
//! has the options of `ops::picked_lines::own_apply`, whatever `apply.*` says (plan by roots, phase 4).
//! Every other `git apply` of the sources, and every other text written as a patch, fails here or is
//! listed with its count and its reason.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// `(file, function, how many, why)`: a `git apply` with other options on purpose.
const APPLIED: &[(&str, &str, usize, &str)] = &[
    (
        "ops/picked_lines.rs",
        "own_apply",
        1,
        "the one place: its bytes as they are",
    ),
    // *Apply Patch from File…*: the patch is the user's, and so are the settings it is applied with.
    (
        "ops/patch.rs",
        "refuse_changed_files_for_am",
        1,
        "the names of the user's patch",
    ),
    ("ops/patch.rs", "already_applied_in", 1, "the user's patch"),
    ("ops/patch.rs", "check_patch", 3, "the user's patch"),
    ("ops/patch.rs", "apply_patch", 2, "the user's patch"),
    (
        "ops/patch.rs",
        "applied_with_conflicts",
        1,
        "the names of the user's patch",
    ),
    (
        "ops/leaving.rs",
        "made_by_a_patch",
        1,
        "what a stopped `git am` did, which followed the user's settings",
    ),
    // Not `git apply`: the word after `stash`, and a list of commands that change the repository.
    ("ops/stash.rs", "stash_apply", 1, "`git stash apply`"),
    ("over_repositories.rs", "*", 1, "`git stash apply`"),
    ("git/left_locks.rs", "*", 1, "the commands that write"),
];

/// What only a patch being written has. `(file, function, how many, why)`.
const WRITTEN: &[(&str, &str, usize, &str)] = &[
    (
        "ops/picked_lines.rs",
        "patch_of",
        3,
        "the one place, from the bytes of the file",
    ),
    // Diffs to show, as git prints them: no `git apply` is given one.
    ("git/inproc.rs", "side_lines", 2, "the diff shown"),
    ("git/inproc.rs", "submodule_diff", 1, "the diff shown"),
    ("git/inproc.rs", "consume_hunk", 1, "the diff shown"),
];

/// The beginnings of the lines of a patch, in a text with something put in it (`{`).
const PATCH_LINES: &[&str] = &[
    "\"--- {",
    "\"+++ {",
    "\"@@ -{",
    "\\n+++ {",
    "\\n@@ -{",
    "push_str(\"--- ",
    "push_str(\"+++ ",
];

/// A path of the sources, without its comments and its tests.
fn code_of(text: &str) -> String {
    let mut code = String::new();
    for line in text.split_inclusive('\n') {
        if line.starts_with("mod tests") || line.starts_with("mod test ") {
            break;
        }
        match line.trim_start().starts_with("//") {
            true => code.push('\n'),
            false => code.push_str(line),
        }
    }
    code
}

/// The name of the function `at` is in.
fn function_at(code: &str, at: usize) -> String {
    let mut name = String::new();
    for line in code[..at].lines() {
        let Some((before, after)) = line.split_once("fn ") else {
            continue;
        };
        if before.split_whitespace().all(|word| {
            ["pub", "const", "async", "unsafe", "super)"].contains(&word)
                || word.starts_with("pub(")
        }) {
            name = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
        }
    }
    name
}

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("read a source folder") {
        let path = entry.expect("read a source folder").path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// Every place of `ctrlgit-core` and `ctrlgit-ui` that `finds` finds, against `listed`.
fn against(
    listed: &[(&str, &str, usize, &str)],
    finds: impl Fn(&str) -> Vec<usize>,
) -> Vec<String> {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ctrlgit-ui/src");
    let mut problems = Vec::new();
    let mut known: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for sources in [core, ui] {
        let mut files = Vec::new();
        rust_files(&sources, &mut files);
        files.sort();
        for file in files {
            let name = file.strip_prefix(&sources).unwrap();
            let name = name.to_string_lossy().replace('\\', "/");
            if name.split('/').any(|part| part.contains("tests")) {
                continue;
            }
            let code = code_of(&std::fs::read_to_string(&file).expect("read a source"));
            for at in finds(&code) {
                let function = function_at(&code, at);
                let entry = listed.iter().find(|(in_file, in_function, ..)| {
                    *in_file == name && (*in_function == "*" || *in_function == function)
                });
                match entry {
                    Some((file, function, ..)) => *known.entry((file, function)).or_default() += 1,
                    None => {
                        let line = code[..at].matches('\n').count() + 1;
                        problems.push(format!("{name}:{line} in `{function}`"));
                    }
                }
            }
        }
    }
    for (file, function, count, _) in listed {
        let found = known.get(&(*file, *function)).copied().unwrap_or_default();
        if found != *count {
            problems.push(format!(
                "{file} `{function}`: {found} found, {count} listed"
            ));
        }
    }
    problems
}

fn applies(code: &str) -> Vec<usize> {
    let written = ["\"apply\"", "\"apply -"];
    let mut found: Vec<usize> = (written.iter())
        .flat_map(|apply| code.match_indices(apply).map(|(at, _)| at))
        .collect();
    found.sort_unstable();
    found
}

fn writes_a_patch(code: &str) -> Vec<usize> {
    let mut found: Vec<usize> = PATCH_LINES
        .iter()
        .flat_map(|line| code.match_indices(line).map(|(at, _)| at))
        .collect();
    found.sort_unstable();
    found
}

#[test]
fn every_git_apply_of_ctrlgit_has_the_common_options() {
    let problems = against(APPLIED, applies);
    assert!(
        problems.is_empty(),
        "a patch CtrlGit made is applied with ops::picked_lines::own_apply, which keeps its bytes \
         whatever apply.whitespace and apply.ignoreWhitespace say; a user's patch only with a reason \
         in APPLIED:\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_common_options_keep_the_bytes() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ops/picked_lines.rs");
    let code = code_of(&std::fs::read_to_string(source).expect("read a source"));
    for option in ["\"--whitespace=nowarn\"", "\"--no-ignore-whitespace\""] {
        let at = code.find(option).unwrap_or_else(|| panic!("no {option}"));
        assert_eq!(function_at(&code, at), "own_apply", "{option}");
    }
}

#[test]
fn a_patch_is_made_in_one_place() {
    let problems = against(WRITTEN, writes_a_patch);
    assert!(
        problems.is_empty(),
        "lines are staged, unstaged or discarded with ops::apply_picked_lines, never with a patch made \
         from the text shown; elsewhere only with a reason in WRITTEN:\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_guardian_sees_a_new_patch() {
    for (code, applied, written) in [
        (
            "git_exec_stdin(root, &[\"apply\", \"--cached\", \"-\"], patch)",
            1,
            0,
        ),
        ("let args = vec![\n \"-c\",\n X,\n \"apply\",\n];", 1, 0),
        ("format!(\"--- {old}\\n+++ {new}\\n\")", 0, 2),
        ("format!(\"@@ -{},{} +{},{} @@\", a, b, c, d)", 0, 1),
        ("own_apply(&[\"--cached\"])", 0, 0),
        ("\"apply --cached -\".split(' ')", 1, 0),
        ("patch.push_str(\"--- a/\"); patch.push_str(name);", 0, 1),
        ("line.starts_with(\"@@\")", 0, 0),
    ] {
        assert_eq!(applies(code).len(), applied, "{code}");
        assert_eq!(writes_a_patch(code).len(), written, "{code}");
    }
}
