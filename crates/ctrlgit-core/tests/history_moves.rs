//! Every git command that moves the history, or that puts the files of a stopped operation aside,
//! goes through the check of `ops/in_progress.rs` before it runs, or is listed here with its reason
//! (decision D32; plan by roots, R6). git ends a merge, a cherry-pick or a revert with a `reset`, a
//! `stash` or a `rebase` and says nothing, so a new action that forgets the check loses them in
//! silence. The test reads the sources of `ctrlgit-core`: in the function that writes one of
//! [`COMMANDS`] as a git command line, a call of one of [`CHECKS`] must come before it. A command
//! line built in one function and run by another is an exception, and the function that runs it is
//! in [`CHECKED`].
//!
//! It says that the check is there, not that its sentence is true: `tests/operation_in_progress.rs`
//! does that, and says when nothing is refused. Nor does it see a check that only some of the ways to
//! the command go through (inside an `if`), nor a git started without the helpers of `git::exec`,
//! nor a command held in a variable of another name than `kind` or `command`; `branch -f` and `submodule
//! update`, which move no history of the branch checked out, are not looked for.

mod common;

use std::path::{Path, PathBuf};

/// The git commands looked at. `commit`, which ends an operation as the user means to, only when
/// it amends or makes a commit for another (`--amend`, `--fixup`, `--squash`).
const COMMANDS: &[&str] = &[
    "reset",
    "merge",
    "rebase",
    "cherry-pick",
    "revert",
    "am",
    "pull",
    "stash",
    "checkout",
    "switch",
    "bisect",
    "commit",
    "update-ref",
    "read-tree",
];

/// What brings back the changes git set aside for a merge, a pull or a rebase that failed before it
/// began (`ops/hidden_autostash.rs`): the function that runs one calls it.
const BROUGHT_BACK: &[&str] = &[
    "with_the_changes_back(",
    "after_a_rebase(",
    "keeping_the_autostash(",
];

/// `(file, function, why)`: a merge, a pull or a rebase written with none of [`BROUGHT_BACK`].
const NOT_BROUGHT_BACK: &[(&str, &str, &str)] = &[
    (
        "ops/ended.rs",
        "clean_up",
        "`--quit` of one git had done, which puts them back itself",
    ),
    (
        "ops/hidden_autostash.rs",
        "list_the_autostash",
        "`merge --quit`: puts them in the list",
    ),
    (
        "ops/hidden_autostash.rs",
        "bring_back",
        "`merge --quit`: what brings them back",
    ),
    (
        "ops/hidden_autostash.rs",
        "end_a_rebase_never_begun",
        "`rebase --quit`: what brings them back",
    ),
    (
        "ops/operation.rs",
        "end_half_made_rebase",
        "`rebase --quit`, which puts them in the list, and says so",
    ),
    (
        "ops/pull_steps.rs",
        "in_steps",
        "the steps of `run_pull`, which brings them back",
    ),
    (
        "ops/remote.rs",
        "pull_args",
        "the arguments alone: `run_pull` runs them",
    ),
];

const CHECKS: &[&str] = &[
    "refuse_during_an_operation(",
    "refuse_a_stash_during_an_operation(",
    "refuse_but_at_an_applied_step(",
    "refuse_checkout_during_operation(",
    // Undo's and the bisect's own, with their words.
    "refuse_during_operation(",
    "detect_operation(Path::new(root)).is_some()",
];

/// `(file, function)`: those that run a command line made elsewhere, or one whose command is not
/// written in it. Each has a call of [`CHECKS`].
const CHECKED: &[(&str, &str)] = &[
    ("forge.rs", "checkout_pull_request"),
    ("ops/index.rs", "commit_with"),
    ("ops/remote.rs", "run_pull"),
    ("ops/replay.rs", "replay_commits"),
    ("ops/branch.rs", "checkout"),
    ("ops/undo.rs", "undo"),
    ("ops/undo.rs", "redo"),
    ("ops/working_tree_guard.rs", "plan_hard_reset"),
];

/// `(file, function, commands, why)`: written without the check on purpose.
const EXCEPTIONS: &[(&str, &str, usize, &str)] = &[
    (
        "ops/prune.rs",
        "forget_stale_branches",
        1,
        "deletes remote branches the remote no longer has: no operation holds one",
    ),
    // The way out: *Continue*, *Skip* and *Abort*.
    (
        "ops/operation.rs",
        "continue_operation_with",
        4,
        "*Continue* itself",
    ),
    (
        "ops/operation.rs",
        "amend_message_at_an_edit_stop",
        1,
        "part of *Continue*, only at an edit stop",
    ),
    (
        "ops/operation.rs",
        "end_half_made_rebase",
        1,
        "*Abort* of a rebase git stopped before it began",
    ),
    ("ops/operation.rs", "abort_now", 2, "*Abort* itself"),
    (
        "ops/operation.rs",
        "skip_now",
        2,
        "*Skip* itself; refused by `skip_operation_as`",
    ),
    ("ops/operation.rs", "merge_abort", 1, "*Abort* of a merge"),
    (
        "ops/hidden_autostash.rs",
        "list_the_autostash",
        1,
        "`merge --quit`, refused with a merge in progress",
    ),
    (
        "ops/hidden_autostash.rs",
        "bring_back",
        1,
        "`merge --quit` of a merge that never began",
    ),
    (
        "ops/operation.rs",
        "go_on_from_where_it_was_cut",
        1,
        "part of *Continue*: deletes the `CHERRY_PICK_HEAD` of the commit to apply again",
    ),
    (
        "ops/ended.rs",
        "clean_up",
        2,
        "part of *Continue*: `--quit` of a merge or a rebase git had done",
    ),
    (
        "ops/ended.rs",
        "move_the_stacked_branches",
        1,
        "part of *Continue* of a rebase git had done: where git was to move them",
    ),
    (
        "ops/stash.rs",
        "put_back_the_old_names",
        1,
        "the end of a stash of chosen files, refused while an operation is stopped: a deletion out of the index",
    ),
    (
        "ops/branch.rs",
        "already_in_the_files",
        1,
        "takes the files of an autostash off the index, as git does once it applied it",
    ),
    (
        "ops/hidden_autostash.rs",
        "keeping_the_autostash",
        1,
        "part of *Abort*: the autostash git forgot, where the merge finds it",
    ),
    (
        "ops/hidden_autostash.rs",
        "end_a_rebase_never_begun",
        1,
        "`rebase --quit` of a rebase that never began",
    ),
    (
        "ops/working_tree_guard.rs",
        "run_guarded",
        3,
        "*Discard all changes*, whose question says that it ends the operation (two), and the Hard \
         Reset, refused as its plan is read (`plan_hard_reset`)",
    ),
    (
        "ops/operation.rs",
        "commit_stopped_rebase_step",
        1,
        "part of *Continue*: the step stopped at",
    ),
    (
        "ops/index.rs",
        "discard_all_as",
        1,
        "*Discard all changes* ends the series of picks its question names (`--quit`)",
    ),
    // Run by a function that checked.
    (
        "forge.rs",
        "fetch_into_branch",
        1,
        "part of `checkout_pull_request`, which checks first",
    ),
    (
        "ops/branch.rs",
        "switched_to",
        4,
        "inside `checkout`, which checks first",
    ),
    (
        "ops/partial.rs",
        "checkout_name_step",
        1,
        "the one `git checkout <name>`: its callers check",
    ),
    (
        "ops/partial.rs",
        "moved_to",
        5,
        "patterns that read a command line, not one",
    ),
    (
        "ops/pull_steps.rs",
        "in_steps",
        2,
        "the steps of `run_pull`, which checks first",
    ),
    (
        "ops/remote.rs",
        "pull_args",
        1,
        "the arguments alone: `run_pull` checks and runs them",
    ),
    (
        "ops/undo.rs",
        "keep_reset",
        1,
        "Undo and Redo, which check first",
    ),
    ("ops/undo.rs", "run", 4, "Undo and Redo, which check first"),
    (
        "ops/undo.rs",
        "move_branches_back",
        1,
        "Undo and Redo; the other branches of a drop",
    ),
    (
        "ops/reword.rs",
        "reword_commit",
        1,
        "`last_commit_reword` says where the last commit is reworded during an operation, in its \
         words (decision D-B of the 0.34 plan)",
    ),
    // They leave the operation as it is.
    (
        "ops/index.rs",
        "unstage_all",
        1,
        "the bare reset, only with no operation stopped",
    ),
    (
        "ops/leaving.rs",
        "made_by_a_patch",
        1,
        "fills an index of its own, in a temporary file",
    ),
    (
        "ops/branch.rs",
        "pop_autostash",
        2,
        "`stash pop` moves no history and keeps the operation",
    ),
    (
        "ops/twin_blocks.rs",
        "stash_staged",
        1,
        "what `stash push --staged` does, called by `stash_push_with_options` after its check",
    ),
    (
        "ops/stash.rs",
        "stash_apply",
        1,
        "`stash apply` moves no history and keeps the operation",
    ),
    (
        "ops/stash.rs",
        "stash_pop",
        1,
        "`stash pop` moves no history and keeps the operation",
    ),
    (
        "ops/working_tree_guard.rs",
        "command",
        1,
        "a checkout of paths: files, not history",
    ),
    (
        "ops/working_tree_guard.rs",
        "keep_a_conflict_version",
        2,
        "a side of one file in conflict",
    ),
    (
        "ops/working_tree_guard.rs",
        "put_conflicts_back",
        1,
        "*Restart Conflicts*: files",
    ),
    (
        "ops/working_tree_guard.rs",
        "put_one_conflict_back",
        1,
        "*Restart Conflicts*: a file",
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
        let mut words = line.split_whitespace();
        let declared = words
            .by_ref()
            .take_while(|word| {
                ["pub", "const", "async", "unsafe", "extern", "fn"].contains(word)
                    || word.starts_with("pub(")
                    || *word == "super)"
            })
            .last();
        if declared == Some("fn") {
            let rest = line.split_once("fn ").map_or("", |(_, rest)| rest);
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            found.push((at, name));
        }
        at += line.len();
    }
    found
}

/// The commands of [`COMMANDS`] written in `code` as a git command line: the first string of an
/// array literal, after git's own `-c <setting>` options. Each with where it is.
fn commands(code: &str) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    for command in COMMANDS {
        for (at, word) in code.match_indices(&format!("\"{command}\"")) {
            let Some(open) = code[..at].rfind('[') else {
                continue;
            };
            let mut before = code[open + 1..at].split(',').map(str::trim);
            let mut is_first = true;
            while let Some(argument) = before.next().filter(|argument| !argument.is_empty()) {
                // git's own options, before the command: `-c` and `-C` take a value.
                if ["\"-c\"", "\"-C\""].contains(&argument) {
                    before.next();
                } else if !argument.starts_with("\"-") {
                    is_first = false;
                    break;
                }
            }
            let end = at + code[at..].find(']').unwrap_or(0);
            let (array, after) = (&code[open..end], &code[end + 1..]);
            // `matches!`, `["merge", "pull"].contains(…)`, an index: no command line.
            let a_list = after.starts_with(".contains") || after.starts_with(".iter()");
            // One of paths keeps the operation, as the reads of a stash's list do.
            let harmless = match *command {
                // Reads of the list, and what drops an entry of it.
                "stash" => [
                    "\"list\"",
                    "\"show\"",
                    "\"drop\"",
                    "\"clear\"",
                    "\"store\"",
                    "\"create\"",
                ]
                .iter()
                .any(|verb| array.contains(verb)),
                // The options may be added after: looked for in the whole function.
                "commit" => !["\"--amend\"", "\"--fixup\"", "\"--squash\""]
                    .iter()
                    .any(|option| function_around(code, at).contains(option)),
                "reset" => {
                    code[..open]
                        .trim_end_matches(['&', ' ', '\n', ','])
                        .ends_with("root")
                        && ["git_exec_paths(", "run_or_one_by_one("]
                            .iter()
                            .any(|helper| {
                                code[..open]
                                    .rfind(helper)
                                    .is_some_and(|call| !code[call..open].contains(';'))
                            })
                }
                "read-tree" => array.contains("\"-n\""),
                _ => false,
            };
            if is_first && !a_list && !harmless {
                found.push((at, *command));
                let _ = word;
            }
        }
    }
    // A command line whose command is a variable: `[kind, "--quit"]`.
    for (at, _) in code.match_indices(", \"--") {
        let open = code[..at].rfind('[').unwrap_or(0);
        let first = code[open + 1..at].trim().trim_end_matches(".as_str()");
        // As the code calls one: `kind`, `actual_kind`, `command`.
        let variable = ["kind", "actual_kind", "command"].contains(&first);
        let run = code[..open]
            .trim_end_matches(['&', ' ', '\n'])
            .ends_with([',', '(']);
        if variable && run {
            found.push((at, "<a variable>"));
        }
    }
    // A command added to a line begun before.
    for command in COMMANDS {
        for (at, _) in code.match_indices(&format!(".push(\"{command}\")")) {
            found.push((at, *command));
        }
    }
    found.sort();
    found.dedup();
    found
}

/// The text of the function of `code` that holds the byte at `at`.
fn function_around(code: &str, at: usize) -> &str {
    let functions = functions(code);
    let index = functions.partition_point(|(start, _)| *start <= at);
    let start = index.checked_sub(1).map_or(0, |index| functions[index].0);
    let end = functions.get(index).map_or(code.len(), |(end, _)| *end);
    &code[start..end]
}

#[test]
fn every_command_that_moves_the_history_goes_through_the_check_of_a_stopped_operation() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&sources, &mut files);
    files.sort();
    let mut problems = Vec::new();
    let mut excepted: std::collections::BTreeMap<(String, String), usize> = Default::default();
    let mut checked_seen = 0;
    for file in files {
        let name = file
            .strip_prefix(&sources)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
        if stem == "tests" || stem.ends_with("_tests") || stem == "test_isolation" {
            continue;
        }
        let code = code_of(&std::fs::read_to_string(&file).expect("read a source"));
        let functions = functions(&code);
        let function_at = |at: usize| {
            let index = functions.partition_point(|(start, _)| *start <= at);
            index.checked_sub(1).map(|index| functions[index].clone())
        };
        for (at, command) in commands(&code) {
            let (start, function) = function_at(at).unwrap_or_default();
            if CHECKS.iter().any(|check| code[start..at].contains(check)) {
                continue;
            }
            if EXCEPTIONS
                .iter()
                .any(|(in_file, in_function, _, _)| *in_file == name && *in_function == function)
            {
                *excepted.entry((name.clone(), function)).or_default() += 1;
                continue;
            }
            let line = code[..at].matches('\n').count() + 1;
            problems.push(format!("{name}:{line} `git {command}` in `{function}`"));
        }
        for (_, wanted) in CHECKED.iter().filter(|(in_file, _)| *in_file == name) {
            let Some(index) = functions
                .iter()
                .position(|(_, function)| function == wanted)
            else {
                problems.push(format!("{name}: `{wanted}` is gone: update CHECKED"));
                continue;
            };
            let end = functions.get(index + 1).map_or(code.len(), |(at, _)| *at);
            let body = &code[functions[index].0..end];
            if CHECKS.iter().any(|check| body.contains(check)) {
                checked_seen += 1;
            } else {
                problems.push(format!("{name}: `{wanted}` no longer checks"));
            }
        }
    }
    for (file, function, count, _) in EXCEPTIONS {
        let found = excepted
            .get(&(file.to_string(), function.to_string()))
            .copied()
            .unwrap_or_default();
        if found != *count {
            problems.push(format!(
                "{file} `{function}`: {found} commands, {count} listed"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "commands that move the history without the check of a stopped operation \
         (ops::refuse_during_an_operation), and exceptions out of date:\n{}",
        problems.join("\n")
    );
    assert_eq!(checked_seen, CHECKED.len());
}

/// A new merge, pull or rebase that forgets the changes git had set aside leaves them where nothing
/// shows them (phase 2 of the plan by roots, cause A). It says that the function calls what brings
/// them back, not that it does so on every way out: `tests/hidden_autostash.rs` does that.
#[test]
fn every_merge_pull_and_rebase_brings_back_the_changes_git_set_aside() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&sources, &mut files);
    files.sort();
    let mut problems = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut brought_back = 0;
    for file in files {
        let name = file
            .strip_prefix(&sources)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
        if stem == "tests" || stem.ends_with("_tests") || stem == "test_isolation" {
            continue;
        }
        let code = code_of(&std::fs::read_to_string(&file).expect("read a source"));
        let functions = functions(&code);
        for (at, command) in commands(&code) {
            if !["merge", "pull", "rebase"].contains(&command) {
                continue;
            }
            let index = functions.partition_point(|(start, _)| *start <= at);
            let function = index
                .checked_sub(1)
                .map_or_else(String::new, |index| functions[index].1.clone());
            let body = function_around(&code, at);
            if BROUGHT_BACK.iter().any(|call| body.contains(call)) {
                brought_back += 1;
            } else if NOT_BROUGHT_BACK
                .iter()
                .any(|(in_file, in_function, _)| *in_file == name && *in_function == function)
            {
                seen.insert((name.clone(), function));
            } else {
                problems.push(format!("{name}: `git {command}` in `{function}`"));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "run through `hidden_autostash::with_the_changes_back` (or `after_a_rebase`), or listed in \
         NOT_BROUGHT_BACK with the reason:\n{}",
        problems.join("\n")
    );
    assert_eq!(
        seen.len(),
        NOT_BROUGHT_BACK.len(),
        "an exception that is no longer one: {seen:?}"
    );
    assert!(brought_back >= 4, "{brought_back}");
}
