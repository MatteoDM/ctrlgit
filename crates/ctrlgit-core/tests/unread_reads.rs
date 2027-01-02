//! A read that fails is not an empty answer (plan by roots, R2; phase 2 of 0.37): the window showed
//! *Working tree clean* over changes, no branch, no stash. Every point of the sources of
//! `ctrlgit-core` that runs git, or reads the repository in its place, and drops the failure
//! (`.ok()`, `unwrap_or…`, `is_ok…`, `if let Ok`) is counted here with its reason; a new one fails.
//!
//! What the window shows ([`WINDOW`]) is listed function by function, each one looked at: a part that
//! can't be read goes in `RepoState::unread` (`src/unread.rs`). The other files ([`ELSEWHERE`]) are
//! counted whole, with what they drop in a word: they were not judged one by one here, the plan's
//! other phases do that; the count is there for the next one to be seen.
//!
//! It sees the failure dropped where the read is. Not one passed to another function that drops it, nor
//! a folder or a file read without git.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What runs git and gives what it wrote, or reads the same in process.
const READS: &[&str] = &[
    "git_exec",
    "git_exec_bytes",
    "git_exec_bytes_env",
    "git_exec_bytes_within",
    "git_exec_env",
    "git_exec_env_with_stderr",
    "git_exec_stdin",
    "git_exec_stdin_bytes",
    "git_exec_stdin_env",
    "git_exec_stdin_raw",
    "git_exec_stdin_with_stderr",
    "git_exec_stdin_within",
    "git_exec_stream",
    "git_exec_stream_until",
    "git_exec_withholding_secrets",
    "git_exec_with_stderr",
    "git_exec_without_prompts",
    "gitmodules_listing",
    "gitmodules_read",
    "list_locally_ignored_files",
    "local_branches",
    "operation_or_unread",
    "read_ids_in",
    "read_in",
    "read_or",
    "read_or_git",
    "read_worktrees",
    "refs_with_git",
    "refs_with_git_and_left_out",
    "working_status",
    "working_status_with_git",
    "worktree_list_with_git",
    "worktree_listing",
];

/// The files a refresh reads the window's state with: `(file, function, how many, why)`.
const WINDOW: &[(&str, &str, usize, &str)] = &[
    (
        "git/head.rs",
        "exists_in_reftable",
        2,
        "unread is there: refused",
    ),
    (
        "git/parse.rs",
        "detect_submodules",
        1,
        "for the tests: the window reads `read_submodules_and_unlisted`",
    ),
    (
        "git/parse.rs",
        "submodule_worktree_status",
        1,
        "unknown in its row, not clean (`Submodule::changes`)",
    ),
    (
        "git/parse.rs",
        "with_nested_work",
        1,
        "the same, of a nested one",
    ),
    (
        "git/parse.rs",
        "declared_submodules",
        1,
        "none known: the caller asks git",
    ),
    (
        "git/parse.rs",
        "gitmodules_listing",
        1,
        "`None`, told apart from none; the window's read is `gitmodules_read`",
    ),
    (
        "git/parse.rs",
        "declared_names_and_paths",
        1,
        "for the palette's lists",
    ),
    (
        "git/parse.rs",
        "declared_paths_in_process",
        1,
        "the same, on the window's thread",
    ),
    (
        "git/parse.rs",
        "declared_names_and_paths_at",
        1,
        "another commit's, for a checkout that looks again",
    ),
    (
        "git/parse.rs",
        "submodule_config",
        1,
        "settings: exit code 1 is none set",
    ),
    (
        "repo.rs",
        "assemble_repo_state_with_status",
        2,
        "the branch's name, then read from `HEAD`; the repository above, for a link back",
    ),
    (
        "repo.rs",
        "get_commits",
        1,
        "which rows are stashes, for the tests",
    ),
    (
        "repo.rs",
        "peel_to_the_end",
        1,
        "a tag of a tag shows the inner one, as git does",
    ),
    (
        "repo.rs",
        "untracked_files_hidden",
        1,
        "a setting: exit code 1 is not set",
    ),
    (
        "repo.rs",
        "get_commit_detail_cli",
        3,
        "a commit whose files can't be read shows its message (roadmap, phase 16)",
    ),
    (
        "repo.rs",
        "shows_a_commit",
        1,
        "a file's text, shown as it is",
    ),
    ("repo.rs", "with_lfs_content", 1, "the pointer is shown"),
    (
        "git/head.rs",
        "stash_list_lost",
        1,
        "whether it is a mirror: unread is no, and the list is said missing",
    ),
];

/// `(file, how many, what they drop)`.
const ELSEWHERE: &[(&str, usize, &str)] = &[
    (
        "ai.rs",
        7,
        "what the prompt says of the repository: it says less",
    ),
    ("avatars.rs", 1, "a setting: none is none"),
    ("bisect.rs", 1, "the short id its message names"),
    (
        "commit_message.rs",
        1,
        "where the working tree starts: the template is then said unread",
    ),
    (
        "forge.rs",
        2,
        "a setting, and a branch of the pull request git itself refuses then",
    ),
    (
        "git/discover.rs",
        1,
        "no working tree: the folder is refused",
    ),
    ("git/exec.rs", 2, "hooks to turn off: the others still are"),
    (
        "git/mailmap.rs",
        1,
        "the names of the commits stay as they are",
    ),
    ("hooks.rs", 2, "settings of hooks, for a note"),
    (
        "interactive_rebase.rs",
        8,
        "names and notes of a plan, whose commits are read apart, with their failure",
    ),
    ("mergetool.rs", 1, "the size of the marks: git's own"),
    ("ops/branch.rs", 19, "looks before and after a checkout"),
    ("ops/clone.rs", 1, "a setting"),
    ("ops/conflict.rs", 4, "looks at one conflict, and a setting"),
    (
        "ops/ended.rs",
        5,
        "whether git had done an operation: unread is no",
    ),
    (
        "ops/hidden_autostash.rs",
        6,
        "what follows a failure already said",
    ),
    ("ops/history.rs", 6, "one file's history and sizes"),
    (
        "ops/index.rs",
        3,
        "settings, and looks around a discard whose guard passes its failure on",
    ),
    ("ops/init.rs", 1, "a setting"),
    (
        "ops/leaving.rs",
        5,
        "what leaves with an *Abort*: unread is listed",
    ),
    (
        "ops/head_moves.rs",
        3,
        "the user's address, none set: the reflog has those it was; what a branch had, and a commit is named; how \
         far back to look",
    ),
    (
        "ops/left_behind.rs",
        3,
        "unread, a commit counts as the user's, and is said; and what a pull adds to its message",
    ),
    ("ops/letter_case.rs", 1, "a setting"),
    ("ops/lfs.rs", 5, "what Git LFS says of itself"),
    ("ops/mod.rs", 2, "a setting, a version"),
    ("ops/nested.rs", 3, "the panel of a nested repository"),
    (
        "ops/operation.rs",
        18,
        "what an operation's panel says of its step, and settings",
    ),
    ("ops/patch.rs", 3, "looks around `git apply`"),
    ("ops/permissions.rs", 1, "a mode, said in a note"),
    ("ops/prune.rs", 1, "a list of remotes to prune: fewer are"),
    ("ops/pull_steps.rs", 5, "git's own pull runs then"),
    ("ops/refused_merge.rs", 2, "unread counts as at risk"),
    (
        "ops/remote.rs",
        17,
        "settings of a pull and a push, and words of a refusal",
    ),
    (
        "ops/replay.rs",
        4,
        "a version, a setting, an order of commits",
    ),
    ("ops/restore.rs", 1, "whether a file was written"),
    (
        "ops/reword.rs",
        5,
        "notes of the dialog; the rewrite reads again, and passes its failure on",
    ),
    ("ops/set_aside.rs", 1, "files set aside for a rebase"),
    (
        "ops/sparse.rs",
        3,
        "whether the checkout is sparse, and looks at its files",
    ),
    ("ops/sparse_untracked.rs", 2, "the same"),
    ("ops/speedups.rs", 2, "what *Large Repositories* says"),
    (
        "ops/stash.rs",
        6,
        "what an apply records for its undo: not offered then",
    ),
    ("ops/submodule.rs", 19, "settings and looks at submodules"),
    ("ops/submodule_fetch.rs", 5, "settings of a fetch"),
    (
        "ops/submodule_push.rs",
        8,
        "settings, and looks before a push",
    ),
    ("ops/tag.rs", 1, "a remote's list"),
    ("ops/twin_blocks.rs", 1, "a look after a stash"),
    (
        "ops/undo.rs",
        8,
        "what the reflog says: unread, Undo refuses",
    ),
    (
        "ops/working_tree_guard.rs",
        8,
        "notes of the questions, and what follows a git that failed",
    ),
    (
        "ops/worktree.rs",
        1,
        "a remote branch gone: it is then kept",
    ),
    (
        "ops/worktree_loss.rs",
        3,
        "where a submodule's work is sent from, and how: its clone is named instead",
    ),
    ("over_repositories.rs", 10, "unread, git is left to refuse"),
    ("perf_report.rs", 1, "a number of the report"),
    ("remote_tags.rs", 1, "a setting of a remote"),
    ("trust.rs", 2, "read by git too, or asked about"),
    ("trust_batch.rs", 3, "the same"),
    ("trust_nested.rs", 1, "unread counts as may move"),
];

const WINDOW_FILES: &[&str] = &["repo.rs", "unread.rs", "git/parse.rs", "git/head.rs"];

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

/// The name of the function `code` is in at `at`.
fn function_at(code: &str, at: usize) -> String {
    let mut name = String::new();
    let mut start = 0;
    for line in code.split_inclusive('\n') {
        if start > at {
            break;
        }
        start += line.len();
        let Some((before, rest)) = line.split_once("fn ") else {
            continue;
        };
        let declares = before.split_whitespace().all(|word| {
            ["pub", "const", "async", "unsafe", "super)"].contains(&word)
                || word.starts_with("pub(")
        });
        if declares {
            let ident = |c: &char| c.is_alphanumeric() || *c == '_';
            name = rest.chars().take_while(ident).collect();
        }
    }
    name
}

/// The end of the parentheses opened at `open` (the byte after the `(`).
fn closed(code: &str, open: usize) -> usize {
    let mut depth = 1;
    code[open..]
        .find(|c| {
            depth += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            depth == 0
        })
        .map_or(code.len(), |close| open + close + 1)
}

/// Where `code` drops the failure of a read.
fn drops(code: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for read in READS {
        for (at, _) in code.match_indices(read) {
            let word = |c: char| c.is_alphanumeric() || c == '_';
            let name_ends = at + read.len();
            if code[..at].ends_with(word) || !code[name_ends..].starts_with('(') {
                continue;
            }
            if code[..at].ends_with("fn ") {
                continue;
            }
            // Past what keeps the error: `.map(…)`, `.inspect_err(…)`.
            let mut after = closed(code, name_ends + 1);
            loop {
                let rest = code[after..].trim_start();
                let Some(call) = [".map(", ".map_err(", ".inspect_err(", ".and_then("]
                    .iter()
                    .find(|call| rest.starts_with(**call))
                else {
                    break;
                };
                after = closed(code, code.len() - rest.len() + call.len());
            }
            let rest = code[after..].trim_start();
            let dropped = [".ok()", ".unwrap_or", ".is_ok", ".is_err", ".map_or"]
                .iter()
                .any(|end| rest.starts_with(end))
                || rest.starts_with(".or_else(|_");
            // `if let Ok(out) = git_exec(…)`, `let Ok(out) = crate::git::exec::git_exec(…) else`.
            let before = code[..at].trim_end_matches(|c: char| word(c) || c == ':');
            let bound = before.trim_end().strip_suffix('=').is_some_and(|before| {
                let line = before.rfind("let ").map_or("", |start| &before[start..]);
                line.starts_with("let Ok(") && !line.contains(';')
            });
            if dropped || bound {
                found.push(at);
            }
        }
    }
    found.sort_unstable();
    found
}

#[test]
fn a_read_that_fails_is_not_an_empty_answer() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&sources, &mut files);
    files.sort();
    let mut in_window: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut elsewhere: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in files {
        let name = file
            .strip_prefix(&sources)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
        if stem == "tests" || stem.ends_with("_tests") {
            continue;
        }
        let code = code_of(&std::fs::read_to_string(&file).expect("read a source"));
        for at in drops(&code) {
            let function = function_at(&code, at);
            if WINDOW_FILES.contains(&name.as_str()) {
                *in_window.entry((name.clone(), function)).or_default() += 1;
            } else {
                let line = code[..at].matches('\n').count() + 1;
                let points = elsewhere.entry(name.clone()).or_default();
                points.push(format!("{function}:{line}"));
            }
        }
    }
    let mut problems = Vec::new();
    for ((file, function), found) in &in_window {
        let listed = WINDOW
            .iter()
            .find(|(in_file, in_function, ..)| in_file == file && in_function == function)
            .map_or(0, |(_, _, count, _)| *count);
        if *found != listed {
            problems.push(format!(
                "{file} `{function}`: {found} reads, {listed} listed"
            ));
        }
    }
    for (file, function, ..) in WINDOW {
        if !in_window.contains_key(&(file.to_string(), function.to_string())) {
            problems.push(format!("{file} `{function}`: listed, and there is none"));
        }
    }
    for (file, points) in &elsewhere {
        let listed = ELSEWHERE.iter().find(|(in_file, ..)| in_file == file);
        let listed = listed.map_or(0, |(_, count, _)| *count);
        if points.len() != listed {
            problems.push(format!(
                "{file}: {} reads, {listed} listed: {}",
                points.len(),
                points.join(" ")
            ));
        }
    }
    for (file, ..) in ELSEWHERE {
        if !elsewhere.contains_key(*file) {
            problems.push(format!("{file}: listed, and there is none"));
        }
    }
    assert!(
        problems.is_empty(),
        "a read whose failure is dropped shows as empty what could not be read. Pass it on (`?`), or, \
         for what the window shows, name the part (`src/unread.rs`); else count it here with its \
         reason:\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_guardian_sees_a_read_that_becomes_empty() {
    for (code, seen) in [
        ("git_exec(root, &[\"status\"]).unwrap_or_default()", 1),
        ("git_exec(root, &[\"status\"])\n    .ok()", 1),
        ("git_exec(root, &[&f(a)]).map(|s| s.len()).unwrap_or(0)", 1),
        (
            "if let Ok(out) = crate::git::exec::git_exec(root, args) {",
            1,
        ),
        ("let Ok(out) = working_status(root) else {", 1),
        ("read_worktrees(root).is_ok_and(|w| w.len() > 1)", 1),
        ("let out = git_exec(root, args)?;", 0),
        ("git_exec(root, args).map_err(why_of)?", 0),
        ("match git_exec(root, args) {", 0),
        (
            "pub fn working_status(root: &str) -> AppResult<String> {",
            0,
        ),
        (
            "let Ok(id) = parse(x) else { return }; git_exec(root, a)?;",
            0,
        ),
    ] {
        assert_eq!(drops(code).len(), seen, "{code}");
    }
}
