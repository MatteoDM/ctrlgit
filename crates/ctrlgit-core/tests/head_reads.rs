//! Whether there is a commit yet is asked in one place, `git::head::commit_checked_out`, which tells
//! *no* from *it could not be read* (plan by roots, R2). Every other point of the sources of
//! `ctrlgit-core` that would decide it by itself, where a failure reads as "no commit", fails here or
//! is listed with its count and its reason: a `git rev-parse … HEAD` whose failure is not passed on
//! (`?`), or one of [`READS`]. Before the first commit a discard deletes every file of the index, so a
//! new one that takes a branch it can't read for that deletes what was committed (ALTRUI-14).
//!
//! It says who asks, not what they do with the answer: `tests/read_before_discarding.rs` does that,
//! and says when nothing is refused. Nor does it see a `git diff HEAD` whose failure is dropped.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The reads that give no commit for one they could not read, or leave it to who calls them.
const READS: &[&str] = &[
    "head_commit(",
    "is_unborn(",
    "head_tree_id_or_empty(",
    "head_of(",
    "has_no_commit_yet(",
    "has_no_commit_yet_with(",
    "branch_in_files(",
    "head_id(",
];

/// `(file, function, how many, why)`: asked elsewhere on purpose.
const EXCEPTIONS: &[(&str, &str, usize, &str)] = &[
    // What the window shows: phase 11 of the plan.
    (
        "repo.rs",
        "assemble_repo_state_with_status",
        1,
        "the refresh: the commit the graph and the list start from",
    ),
    ("bisect.rs", "step", 1, "the short id its message names"),
    (
        "git/parse.rs",
        "submodule_position",
        1,
        "the commit a submodule's row shows",
    ),
    (
        "ops/nested.rs",
        "read_nested_in",
        1,
        "the panel of a nested repository",
    ),
    ("ops/nested.rs", "head_of", 1, "what that panel reads"),
    (
        "ops/working_tree_guard.rs",
        "no_longer_ignored",
        1,
        "a note of the question: nothing more goes without it",
    ),
    // They say "certainly none" only when the files say so, an error or `false` otherwise.
    (
        "git/gitdir.rs",
        "has_no_commit_yet",
        1,
        "`true` only for a branch found nowhere",
    ),
    ("git/gitdir.rs", "has_no_commit_yet_with", 1, "the same"),
    (
        "ops/diff.rs",
        "file_diff_cli_bytes",
        1,
        "against the empty tree only when there is certainly none; else git's own error",
    ),
    (
        "git/inproc.rs",
        "first_parent_count_since",
        1,
        "passed on: git is asked then",
    ),
    (
        "git/inproc_push.rs",
        "submodule_commits",
        1,
        "a submodule's `HEAD`, one more place its commits may be in",
    ),
    (
        "repo.rs",
        "mark_nested_repositories",
        1,
        "the same: a row's note",
    ),
    (
        "ops/nested.rs",
        "repositories_without_commit",
        1,
        "the same: left out of a `git add`, which would refuse them",
    ),
    (
        "git/inproc_state.rs",
        "unborn",
        2,
        "gitoxide's answer, looked for again in the files",
    ),
    (
        "git/inproc.rs",
        "commit_checked_out",
        1,
        "a submodule's, its branch looked for in the files first",
    ),
    (
        "git/inproc.rs",
        "nested_head_resolves",
        1,
        "as git's own `resolve_gitlink_ref`, for the status",
    ),
    // Without a commit they do less, or look at more.
    (
        "git/inproc_cache.rs",
        "blame_key",
        1,
        "none: the blame is not kept",
    ),
    (
        "interactive_rebase.rs",
        "run_interactive_rebase_as",
        1,
        "the short id its message names",
    ),
    (
        "ops/leaving.rs",
        "goes_back",
        1,
        "unread, `HEAD` has not moved: what goes is then read against it, and refused",
    ),
    (
        "ops/operation.rs",
        "checked_out",
        2,
        "what an action ran on, compared with what is checked out after it",
    ),
    (
        "ops/pull_steps.rs",
        "in_steps",
        2,
        "none: git's own pull runs instead",
    ),
    (
        "ops/reword.rs",
        "is_head",
        1,
        "`false`: the reword asks again, and passes the failure on",
    ),
    ("ops/reword.rs", "at_edit_stop", 1, "`false`: refused"),
    (
        "ops/stash.rs",
        "applying_stash",
        1,
        "none: its undo is not offered",
    ),
    (
        "ops/submodule.rs",
        "level",
        1,
        "none: the submodule counts as moved, and is looked at",
    ),
    ("ops/submodule.rs", "head_of", 2, "what `level` reads"),
    (
        "ops/undo.rs",
        "files_have_their_content_at",
        1,
        "`false`: the files are not as before, and Undo refuses",
    ),
    (
        "ops/working_tree_guard.rs",
        "update_submodules_level",
        1,
        "none: the submodule was not updated",
    ),
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read the sources").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// `source` up to its test module, its comment lines blanked.
fn code_of(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut code = String::new();
    for (at, line) in lines.iter().enumerate() {
        let next = lines[at + 1..]
            .iter()
            .map(|next| next.trim_start())
            .find(|next| !next.starts_with("#["))
            .unwrap_or_default();
        if line.trim() == "#[cfg(test)]" && next.starts_with("mod ") && !next.ends_with(';') {
            break;
        }
        if !line.trim_start().starts_with("//") {
            code.push_str(line);
        }
        code.push('\n');
    }
    code
}

/// Where each function of `code` begins, and its name.
fn functions(code: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut at = 0;
    for line in code.split_inclusive('\n') {
        let before = line.split_once("fn ").map(|(before, _)| before);
        if before.is_some_and(|before| {
            before.split_whitespace().all(|word| {
                ["pub", "const", "async", "unsafe", "super)"].contains(&word)
                    || word.starts_with("pub(")
            })
        }) {
            let name = line.split_once("fn ").map_or("", |(_, rest)| rest);
            let name = name
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            found.push((at, name));
        }
        at += line.len();
    }
    found
}

/// Where `code` asks by itself whether there is a commit.
fn asks(code: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, _) in code.match_indices("\"rev-parse\"") {
        let end = at + code[at..].find(']').unwrap_or(0);
        let head = code[at..end].split(',').map(str::trim).any(|argument| {
            ["\"HEAD\"", "\"@\""].contains(&argument)
                || ["\"HEAD^", "\"HEAD~", "\"@^", "\"@~"]
                    .iter()
                    .any(|start| argument.starts_with(start))
        });
        // `git_exec(root, &["rev-parse", "HEAD"])?`: the failure goes up as it is.
        let after = code[end + 1..].trim_start().trim_start_matches(',');
        let passed_on = after
            .trim_start()
            .strip_prefix(')')
            .is_some_and(|after| after.trim_start().starts_with('?'));
        if head && !passed_on {
            found.push(at);
        }
    }
    for read in READS {
        for (at, _) in code.match_indices(read) {
            let before = &code[..at];
            let another_name = before.ends_with(|c: char| c.is_alphanumeric() || c == '_');
            if !another_name && !before.ends_with("fn ") {
                found.push(at);
            }
        }
    }
    // The one place itself, its third answer dropped: passed on, or told apart in a `match`.
    for (at, name) in code.match_indices("commit_checked_out(") {
        let open = at + name.len();
        let mut depth = 1;
        let close = code[open..].find(|c| {
            depth += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            depth == 0
        });
        let after = close.map_or("", |close| code[open + close + 1..].trim_start());
        let matched = code[..at]
            .trim_end_matches(|c: char| c.is_alphanumeric() || c == '_' || c == ':')
            .ends_with("match ");
        if !code[..at].ends_with("fn ") && !after.starts_with('?') && !matched {
            found.push(at);
        }
    }
    found.sort_unstable();
    found
}

#[test]
fn whether_there_is_a_commit_is_asked_in_one_place() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&sources, &mut files);
    files.sort();
    let mut problems = Vec::new();
    let mut excepted: BTreeMap<(String, String), usize> = Default::default();
    for file in files {
        let name = file
            .strip_prefix(&sources)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
        if stem == "tests" || stem.ends_with("_tests") || name == "git/head.rs" {
            continue;
        }
        let code = code_of(&std::fs::read_to_string(&file).expect("read a source"));
        let functions = functions(&code);
        for at in asks(&code) {
            let index = functions.partition_point(|(start, _)| *start <= at);
            let function = index
                .checked_sub(1)
                .map(|index| functions[index].1.clone())
                .unwrap_or_default();
            if EXCEPTIONS
                .iter()
                .any(|(in_file, in_function, ..)| *in_file == name && *in_function == function)
            {
                *excepted.entry((name.clone(), function)).or_default() += 1;
                continue;
            }
            let line = code[..at].matches('\n').count() + 1;
            problems.push(format!("{name}:{line} in `{function}`"));
        }
    }
    for (file, function, count, _) in EXCEPTIONS {
        let found = excepted
            .get(&(file.to_string(), function.to_string()))
            .copied()
            .unwrap_or_default();
        if found != *count {
            problems.push(format!(
                "{file} `{function}`: {found} reads, {count} listed"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "whether there is a commit is asked with git::head::commit_checked_out, which tells \"no\" \
         from \"it could not be read\"; elsewhere only with a reason in EXCEPTIONS:\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_guardian_sees_a_read_that_decides_by_itself() {
    for (code, seen) in [
        (
            "git_exec(root, &[\"rev-parse\", \"--verify\", \"HEAD\"]).is_ok()",
            1,
        ),
        (
            "git_exec(\n root,\n &[\"rev-parse\", \"-q\", \"HEAD\"],\n)\n.ok()",
            1,
        ),
        ("let id = git_exec(root, &[\"rev-parse\", \"HEAD\"])?;", 0),
        (
            "let id = git_exec(root, &[\"rev-parse\", \"--verify\", &name]).ok();",
            0,
        ),
        ("inproc_state::head_commit(root)", 1),
        ("fn head_of(root: &str)", 0),
        ("read_ahead_of(root)", 0),
        ("commit_checked_out(root, \"Nothing was reset\")?", 0),
        ("match commit_checked_out(&at(root), \"x\") {", 0),
        (
            "commit_checked_out(root, \"x\").ok().flatten().is_some()",
            1,
        ),
        ("matches!(commit_checked_out(root, \"x\"), Ok(Some(_)))", 1),
        (
            "git_exec(root, &[\"rev-parse\", \"-q\", \"HEAD^{tree}\"]).is_ok()",
            1,
        ),
        ("git_exec(root, &[\"rev-parse\", \"@\"]).ok()", 1),
    ] {
        assert_eq!(asks(code).len(), seen, "{code}");
    }
}
