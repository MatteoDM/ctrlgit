//! The ways to lose a user's work that `working_tree_rewrites.rs` does not look at (phase 5 of 0.36): the
//! git commands that write over files by another road than the guard's (`reset --keep`, `read-tree`,
//! `apply --3way`, `sparse-checkout`, anything with `--force`), those that delete references or objects
//! (`--prune`, `remote prune`, `lfs prune`, `gc`, `branch -D`), and what CtrlGit deletes by itself
//! (`remove_file`, `remove_dir_all`). Each place in the sources is counted, with what keeps the user's work
//! there: one more fails this test until someone says it. `remove_dir` is not looked at: it takes an empty
//! folder only; what writes a file is in `whole_files.rs`. A command put together from other pieces, or an
//! option not in [`LOOKED_FOR`], is not seen: a net for the next one written, no proof.
//!
//! What takes a name from commits (`branch -d`, `tag -d`, `remote remove`, `worktree remove` and `prune`, the
//! end of a bisect) or `HEAD` from them (every checkout, a bisect's step, `submodule update`) loses no
//! content, and leaves commits nobody finds again: each place is counted too, with who says what it leaves
//! (phase 6 of the plan by roots).
//!
//! Merges, rebases, cherry-picks, reverts, bisects, `git am` and stashes put back are looked at in one
//! place, for every git CtrlGit starts (`git/exec.rs`): that it still looks is checked too.
//!
//! Test code is not read (`#[cfg(test)] mod … {`, a file or a folder with `test` in its name), nor comments.

mod common;

use std::path::{Path, PathBuf};

/// The options and commands looked for, wherever they are written: how a line uses one is for the reason to
/// say, not for the scan to guess.
const LOOKED_FOR: &[&str] = &[
    "\"--keep\"",
    "\"--merge\"",
    "\"--prune\"",
    "\"--prune-tags\"",
    "--prune=",
    "--expire",
    "\"--3way\"",
    "\"-3\"",
    "\"--force\"",
    "\"-f\"",
    "\"-D\"",
    "\"--discard-changes\"",
    "\"read-tree\"",
    "\"sparse-checkout\"",
    "\"prune\"",
    "\"gc\"",
    "\"expire\"",
    "\"clear\"",
];

/// `(crate/file, what is written there, how many times, what keeps the user's work)`.
const COMMANDS: &[(&str, &str, usize, &str)] = &[
    (
        "ctrlgit-core/git/inproc.rs",
        "\"prune\"",
        1,
        "a setting read",
    ),
    (
        "ctrlgit-core/git/left_locks.rs",
        "\"read-tree\"",
        2,
        "a name compared: which git left a lock",
    ),
    (
        "ctrlgit-core/git/left_locks.rs",
        "\"sparse-checkout\"",
        1,
        "a name compared: which git left a lock",
    ),
    (
        "ctrlgit-core/interactive_rebase.rs",
        "\"--keep\"",
        1,
        "a drop of the last commits: a checkout step (`checkout_step`), which looks first",
    ),
    (
        "ctrlgit-core/ops/branch.rs",
        "\"--keep\"",
        1,
        "Reset Local to Here: refused over a repository, a submodule's work and, in a sparse checkout, a file git does not track",
    ),
    (
        "ctrlgit-core/ops/branch.rs",
        "\"-D\"",
        2,
        "Force Delete, and Clean Up Branches with one not merged: asked, with the commits only it has",
    ),
    (
        "ctrlgit-core/ops/conflict.rs",
        "\"-f\"",
        2,
        "`rm --cached`: the index alone",
    ),
    (
        "ctrlgit-core/ops/index.rs",
        "\"--force\"",
        1,
        "`rm --cached`: the index alone",
    ),
    (
        "ctrlgit-core/ops/leaving.rs",
        "\"--3way\"",
        1,
        "an index and a folder of its own, not the user's",
    ),
    (
        "ctrlgit-core/ops/leaving.rs",
        "\"read-tree\"",
        1,
        "an index and a folder of its own, not the user's",
    ),
    (
        "ctrlgit-core/ops/lfs.rs",
        "\"--force\"",
        1,
        "Force Unlock: a lock on the server, asked",
    ),
    (
        "ctrlgit-core/ops/lfs.rs",
        "\"prune\"",
        1,
        "Prune LFS Cache: each object only once the server says it has it",
    ),
    (
        "ctrlgit-core/ops/partial.rs",
        "\"--keep\"",
        1,
        "read, not run: where the checkout step goes",
    ),
    (
        "ctrlgit-core/ops/patch.rs",
        "\"--3way\"",
        4,
        "two are `--check --cached`, which writes nothing; Apply Patch refuses over a file git does not track; Apply as Commit is looked at in git/exec.rs",
    ),
    (
        "ctrlgit-core/ops/prune.rs",
        "\"--prune\"",
        1,
        "the one place that says what a fetch may delete (`Pruning`)",
    ),
    (
        "ctrlgit-core/ops/prune.rs",
        "\"prune\"",
        5,
        "three are settings; `remote prune` of a remote that fetches remote branches alone; and its `--dry-run`, \
         of whose list only what is under `refs/remotes/` is deleted",
    ),
    (
        "ctrlgit-core/ops/pull_steps.rs",
        "\"--prune\"",
        1,
        "a pull the user asked for, with the settings of `Pruning`",
    ),
    (
        "ctrlgit-core/ops/refused_merge.rs",
        "\"read-tree\"",
        1,
        "`-n`: asks git, writes nothing",
    ),
    (
        "ctrlgit-core/ops/remote.rs",
        "\"--force\"",
        4,
        "Force Push, asked",
    ),
    (
        "ctrlgit-core/ops/remote.rs",
        "\"--prune\"",
        1,
        "a pull the user asked for, with the settings of `Pruning`",
    ),
    (
        "ctrlgit-core/ops/replay.rs",
        "\"--keep\"",
        2,
        "Keep: refused as Reset Local to Here",
    ),
    (
        "ctrlgit-core/ops/sparse.rs",
        "\"sparse-checkout\"",
        5,
        "`list` and `check-rules` read; `set` is refused over a repository or over marked changes; `add` and `disable` only put files back",
    ),
    (
        "ctrlgit-core/ops/stash.rs",
        "\"--3way\"",
        1,
        "Apply a file of a stash, one git knows: a new file is refused before",
    ),
    (
        "ctrlgit-core/ops/stash.rs",
        "\"clear\"",
        1,
        "Clear All Stashes, asked",
    ),
    (
        "ctrlgit-core/ops/twin_blocks.rs",
        "\"-f\"",
        1,
        "`add`: into the index",
    ),
    (
        "ctrlgit-core/ops/undo.rs",
        "\"--keep\"",
        1,
        "Undo and Redo: a checkout step (`checkout_step`), which looks first",
    ),
    (
        "ctrlgit-core/ops/working_tree_guard.rs",
        "\"--force\"",
        2,
        "the guard (`working_tree_rewrites.rs`)",
    ),
    (
        "ctrlgit-core/ops/working_tree_guard.rs",
        "\"-f\"",
        5,
        "the guard (`working_tree_rewrites.rs`)",
    ),
    (
        "ctrlgit-core/ops/working_tree_guard.rs",
        "\"read-tree\"",
        3,
        "the guard: `--empty` before the first commit writes the index alone, the others are `-n`",
    ),
    (
        "ctrlgit-core/ops/worktree.rs",
        "\"--force\"",
        1,
        "Remove Worktree: its question names all that goes, read again before it runs",
    ),
    (
        "ctrlgit-core/ops/worktree.rs",
        "\"prune\"",
        3,
        "Prune Worktrees: every record git would forget that was not chosen is locked first, which a \
         `--dry-run` tells; and a word of a refusal",
    ),
    (
        "ctrlgit-core/over_repositories.rs",
        "\"--3way\"",
        1,
        "read, not run: whether a patch is merged",
    ),
    (
        "ctrlgit-core/over_repositories.rs",
        "\"-3\"",
        1,
        "read, not run: whether a patch is merged",
    ),
    (
        "ctrlgit-core/over_repositories.rs",
        "\"-f\"",
        1,
        "read, not run: the options of a rebase",
    ),
    (
        "ctrlgit-core/trust_nested.rs",
        "\"gc\"",
        1,
        "a name compared: what each command runs",
    ),
    (
        "ctrlgit-core/trust_nested.rs",
        "\"prune\"",
        1,
        "a name compared: what each command runs",
    ),
    (
        "ctrlgit-ui/app/prompt_modal.rs",
        "\"--force\"",
        1,
        "Force Push, asked in this dialog",
    ),
    (
        "ctrlgit-ui/settings/general.rs",
        "\"clear\"",
        1,
        "a word of the search in Settings",
    ),
    (
        "ctrlgit-ui/settings/general.rs",
        "\"prune\"",
        1,
        "a word of the search in Settings",
    ),
    (
        "ctrlgit-ui/settings/large_repos.rs",
        "\"gc\"",
        1,
        "a word of the search in Settings",
    ),
    (
        "ctrlgit-ui/settings/large_repos.rs",
        "\"sparse-checkout\"",
        1,
        "a word of the search in Settings",
    ),
    (
        "ctrlgit-ui/settings/lfs.rs",
        "\"prune\"",
        1,
        "a word of the search in Settings",
    ),
];

/// `(crate/file, calls of remove_file or remove_dir_all, what they delete)`.
const DELETIONS: &[(&str, usize, &str)] = &[
    (
        "ctrlgit-core/ai.rs",
        1,
        "the folder made for one run of the AI",
    ),
    ("ctrlgit-core/askpass.rs", 1, "its own socket"),
    ("ctrlgit-core/avatars.rs", 4, "the cache of pictures"),
    (
        "ctrlgit-core/config.rs",
        2,
        "the oldest dated copies of the settings, over the number kept, and a half-written one",
    ),
    ("ctrlgit-core/forge.rs", 1, "a temporary folder of its own"),
    (
        "ctrlgit-core/git/left_locks.rs",
        1,
        "the lock files of a git CtrlGit stopped, not one that another program holds",
    ),
    (
        "ctrlgit-core/git/gitdir.rs",
        1,
        "a link where a file of CtrlGit's own in the Git directory goes",
    ),
    (
        "ctrlgit-core/interactive_rebase.rs",
        2,
        "`ctrlgit-rebase` in the Git directory: the plan of a rebase that ended or never began",
    ),
    (
        "ctrlgit-core/mergetool.rs",
        2,
        "the versions written for a merge tool",
    ),
    (
        "ctrlgit-core/ops/commands_ahead.rs",
        2,
        "the options git kept for a stopped patch, when git did not write them, before Abort",
    ),
    (
        "ctrlgit-core/ops/clone.rs",
        3,
        "a cancelled clone: its Git directory, and the files git writes there, by name and never through a \
         link; the folder whole only when it is empty",
    ),
    (
        "ctrlgit-core/ops/held_files.rs",
        4,
        "a file git wrote before it failed, in whose place the one held from before comes back; its own folder",
    ),
    ("ctrlgit-core/ops/leaving.rs", 1, "a folder of its own"),
    (
        "ctrlgit-core/ops/operation.rs",
        2,
        "a marker of its own; Remove Lock File, asked, for a lock still stale",
    ),
    (
        "ctrlgit-core/ops/patch.rs",
        3,
        "a folder and an index of its own",
    ),
    ("ctrlgit-core/ops/remote.rs", 1, "a marker of its own"),
    (
        "ctrlgit-core/ops/reword.rs",
        2,
        "`ctrlgit-reword` in the Git directory",
    ),
    (
        "ctrlgit-core/ops/set_aside.rs",
        14,
        "the files set aside for a rebase: a copy goes only once the other is whole",
    ),
    ("ctrlgit-core/ops/stash.rs", 1, "a record of its own"),
    (
        "ctrlgit-core/ops/submodule.rs",
        1,
        "Delete Submodule: the folder of its clone, once its question named what is sent nowhere",
    ),
    (
        "ctrlgit-core/ops/worktree.rs",
        1,
        "the lock it put for a prune",
    ),
    (
        "ctrlgit-core/ssh/keys.rs",
        2,
        "the key it was making, half saved",
    ),
    ("ctrlgit-core/ssh/known_hosts.rs", 1, "a copy of its own"),
    (
        "ctrlgit-core/whole_files.rs",
        7,
        "copies of its own, a new file that could not be written whole, and the file a long commit message \
         was given to git in, once git has ended",
    ),
];

/// The commands that take a name, or `HEAD`, from commits, as they are written on one line of code; and the
/// functions every checkout and every submodule update go through.
const TAKES_A_NAME: &[&str] = &[
    "\"branch\", flag",
    "\"branch\", \"-d\"",
    "\"branch\", \"-D\"",
    "\"branch\", \"--delete\"",
    "\"tag\", \"-d\"",
    "\"tag\", \"--delete\"",
    "\"update-ref\", \"-d\"",
    "\"remote\", \"remove\"",
    "\"remote\", \"rm\"",
    "\"worktree\", \"remove\"",
    "\"worktree\", \"prune\"",
    "\"bisect\", ",
    "\"stash\", \"branch\"",
    "\"submodule\", \"update\"",
    "\"switch\", ",
    "\"checkout\", \"-",
    "\"checkout\", &id_str",
    "[\"checkout\", ",
    "checkout_step(",
    "checkout_name_step(",
    "submodule_update_step(",
];

/// `(crate/file, what is written there, how many times, who says the commits it leaves)`.
const NAMES: &[(&str, &str, usize, &str)] = &[
    (
        "ctrlgit-core/bisect.rs",
        "\"bisect\", ",
        3,
        "start, the answers and the end: `by_the_bisect`, as git is silent",
    ),
    (
        "ctrlgit-core/bisect.rs",
        "checkout_step(",
        2,
        "the same: what it left is added to git's line, and returned at the end",
    ),
    (
        "ctrlgit-core/types.rs",
        "\"bisect\", ",
        1,
        "a word: what holds a branch in another worktree",
    ),
    (
        "ctrlgit-core/forge.rs",
        "\"checkout\", &id_str",
        2,
        "gh and glab run git's checkout: its warning is read",
    ),
    (
        "ctrlgit-core/forge.rs",
        "\"checkout\", \"-",
        1,
        "az, as the two above",
    ),
    (
        "ctrlgit-core/interactive_rebase.rs",
        "checkout_step(",
        1,
        "a drop of the last commits, which its question names",
    ),
    (
        "ctrlgit-core/ops/branch.rs",
        "\"branch\", flag",
        2,
        "one branch: where it was, and the one other branch with its commits; several: the forced ones are \
         those not merged, which the question says. With no branch checked out `only_head_has_them` looks first",
    ),
    (
        "ctrlgit-core/ops/branch.rs",
        "\"checkout\", \"-",
        3,
        "arguments of a `checkout_step`",
    ),
    (
        "ctrlgit-core/ops/branch.rs",
        "[\"checkout\", ",
        4,
        "arguments of a `checkout_step`",
    ),
    (
        "ctrlgit-core/ops/operation.rs",
        "\"update-ref\", \"-d\"",
        1,
        "`CHERRY_PICK_HEAD`: a commit of the branch it came from",
    ),
    (
        "ctrlgit-core/ops/partial.rs",
        "[\"checkout\", ",
        5,
        "`checkout_name_step`, and the arguments `moved_to` reads",
    ),
    (
        "ctrlgit-core/ops/working_tree_guard.rs",
        "[\"checkout\", ",
        5,
        "files of a conflict, and files put back: `HEAD` stays",
    ),
    (
        "ctrlgit-core/ops/branch.rs",
        "checkout_name_step(",
        3,
        "a checkout and Reset Local to Here: added to the status line",
    ),
    (
        "ctrlgit-core/ops/branch.rs",
        "checkout_step(",
        3,
        "a checkout and a new branch: added to the status line",
    ),
    (
        "ctrlgit-core/ops/partial.rs",
        "\"checkout\", \"-",
        3,
        "`checkout_name_step`, and the arguments `moved_to` reads",
    ),
    (
        "ctrlgit-core/ops/partial.rs",
        "checkout_name_step(",
        1,
        "the function itself",
    ),
    (
        "ctrlgit-core/ops/partial.rs",
        "checkout_step(",
        2,
        "the function itself, which reads git's warning, and `checkout_name_step`",
    ),
    (
        "ctrlgit-core/ops/partial.rs",
        "submodule_update_step(",
        1,
        "the function itself",
    ),
    (
        "ctrlgit-core/ops/remote.rs",
        "\"remote\", \"remove\"",
        1,
        "its question: `commits_only_in`",
    ),
    (
        "ctrlgit-core/ops/stash.rs",
        "\"stash\", \"branch\"",
        1,
        "git's warning is read",
    ),
    (
        "ctrlgit-core/ops/tag.rs",
        "\"tag\", \"-d\"",
        1,
        "its question (`commits_only_in`), and the command that brings the tag back",
    ),
    (
        "ctrlgit-core/ops/undo.rs",
        "checkout_name_step(",
        1,
        "Undo and Redo of a checkout: added to the status line",
    ),
    (
        "ctrlgit-core/ops/undo.rs",
        "checkout_step(",
        1,
        "`reset --keep` of Undo, which Redo does again",
    ),
    (
        "ctrlgit-core/ops/working_tree_guard.rs",
        "\"checkout\", \"-",
        4,
        "files of a conflict: `HEAD` stays",
    ),
    (
        "ctrlgit-core/ops/working_tree_guard.rs",
        "\"submodule\", \"update\"",
        2,
        "a discard, refused with commits on no branch (`why_a_submodule_stays`) or naming them; every other \
         update: `HeadsAt`",
    ),
    (
        "ctrlgit-core/ops/working_tree_guard.rs",
        "submodule_update_step(",
        2,
        "the two above",
    ),
    (
        "ctrlgit-core/ops/worktree.rs",
        "\"worktree\", \"prune\"",
        2,
        "its question: `forgotten_worktrees`, read again before it runs; and a `--dry-run`",
    ),
    (
        "ctrlgit-core/ops/worktree.rs",
        "\"worktree\", \"remove\"",
        1,
        "its question: `worktree_loss`, read again before it runs",
    ),
];

/// Every source under `dir` that is not test code, by its name from `dir`.
fn sources(dir: &Path) -> Vec<(String, String)> {
    let mut folders = vec![dir.to_path_buf()];
    let mut found: Vec<(String, String)> = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)
            .expect("read the sources")
            .flatten()
        {
            let path: PathBuf = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.contains("test") {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else if name.ends_with(".rs") {
                let from = path.strip_prefix(dir).expect("under it").to_string_lossy();
                let text = std::fs::read_to_string(&path).expect("read a source");
                found.push((from.replace('\\', "/"), code_of(&text)));
            }
        }
    }
    found.sort();
    found
}

/// `source` without comments and without its test module: `#[cfg(test)]`, its attributes, `mod … {`.
fn code_of(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut code = String::new();
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line == "#[cfg(test)]" {
            let next = lines[at + 1..]
                .iter()
                .map(|line| line.trim())
                .find(|line| !line.starts_with("#["));
            if next.is_some_and(|next| next.starts_with("mod ") && next.ends_with('{')) {
                break;
            }
        }
        if !line.starts_with("//") {
            code.push_str(line);
            code.push('\n');
        }
    }
    code
}

fn against(listed: &[(String, usize)], found: &[(String, usize)]) -> Vec<String> {
    let mut problems = Vec::new();
    for (what, count) in found {
        match listed.iter().find(|(known, _)| known == what) {
            None => problems.push(format!("{what}: {count} found, none listed")),
            Some((_, known)) if known != count => {
                problems.push(format!("{what}: {count} found, {known} listed"));
            }
            Some(_) => {}
        }
    }
    for (what, _) in listed {
        if !found.iter().any(|(known, _)| known == what) {
            problems.push(format!("{what}: listed, none found any more"));
        }
    }
    problems
}

fn crate_sources(name: &str) -> PathBuf {
    let core = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = core.parent().and_then(Path::parent).expect("the workspace");
    match name {
        "ctrlgit" => root.join("apps").join(name).join("src"),
        _ => root.join("crates").join(name).join("src"),
    }
}

#[test]
fn every_other_command_that_writes_over_files_or_deletes_references_is_known() {
    let mut found = Vec::new();
    for name in ["ctrlgit-core", "ctrlgit-ui", "ctrlgit"] {
        for (file, code) in sources(&crate_sources(name)) {
            for word in LOOKED_FOR {
                let count = code.matches(word).count();
                if count > 0 {
                    found.push((format!("{name}/{file} {word}"), count));
                }
            }
        }
    }
    assert!(found.len() > 20, "the sources are found: {}", found.len());
    let listed: Vec<(String, usize)> = COMMANDS
        .iter()
        .map(|(file, word, count, _)| (format!("{file} {word}"), *count))
        .collect();
    let problems = against(&listed, &found);
    assert!(
        problems.is_empty(),
        "a git command that can write over the user's files, or delete references or objects, is new or gone. \
         Look at what it does to work no commit holds, then list it with what keeps that work:\n{}",
        problems.join("\n")
    );
}

#[test]
fn every_file_ctrlgit_deletes_by_itself_is_known() {
    let mut found = Vec::new();
    for name in ["ctrlgit-core", "ctrlgit-ui", "ctrlgit"] {
        for (file, code) in sources(&crate_sources(name)) {
            let count =
                code.matches("remove_file").count() + code.matches("remove_dir_all").count();
            if count > 0 {
                found.push((format!("{name}/{file}"), count));
            }
        }
    }
    let listed: Vec<(String, usize)> = DELETIONS
        .iter()
        .map(|(name, count, _)| (name.to_string(), *count))
        .collect();
    let problems = against(&listed, &found);
    assert!(
        problems.is_empty(),
        "CtrlGit deletes files itself in a new place, or in one less. A file of the user goes through \
         ops/working_tree_guard.rs; one of CtrlGit's own is listed here with what it is:\n{}",
        problems.join("\n")
    );
}

#[test]
fn every_command_that_takes_a_name_from_commits_says_what_it_leaves() {
    let mut found = Vec::new();
    for name in ["ctrlgit-core", "ctrlgit-ui", "ctrlgit"] {
        for (file, code) in sources(&crate_sources(name)) {
            // The words of the settings' search are none.
            if name == "ctrlgit-ui" && file.starts_with("settings/") {
                continue;
            }
            // On one line, as rustfmt may break a call anywhere.
            let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
            for word in TAKES_A_NAME {
                let count = code.matches(word).count();
                if count > 0 {
                    found.push((format!("{name}/{file} {word}"), count));
                }
            }
        }
    }
    let listed: Vec<(String, usize)> = NAMES
        .iter()
        .map(|(file, word, count, _)| (format!("{file} {word}"), *count))
        .collect();
    let problems = against(&listed, &found);
    assert!(
        problems.is_empty(),
        "a git command that takes a branch, a tag, a worktree or HEAD away from commits is new or gone. Say \
         the commits it leaves that nothing names (ops/left_behind.rs), then list it with who says it:\n{}",
        problems.join("\n")
    );
}

/// The one place every git is started from still looks first at what a merge, a pick or a stash put back
/// would delete or write over.
#[test]
fn every_git_started_is_looked_at_first() {
    let files = sources(&crate_sources("ctrlgit-core"));
    let (_, code) = files
        .iter()
        .find(|(name, _)| name == "git/exec.rs")
        .expect("git/exec.rs");
    let start = code
        .find("fn git_exec_raw<")
        .expect("the function that starts git");
    let body = &code[start..];
    let body = &body[..body[1..].find("\nfn ").map_or(body.len(), |end| end + 1)];
    let spawned = body.find("spawn").expect("it starts git");
    for look in ["over_repositories::before(", "sparse_untracked::before("] {
        let at = body.find(look);
        assert!(
            at.is_some_and(|at| at < spawned),
            "git_exec_raw no longer calls {look} before it starts git"
        );
    }
}

#[test]
fn the_scan_leaves_out_comments_and_tests_alone() {
    let tests =
        "fn a() {}\n#[cfg(test)]\n#[allow(non_snake_case)]\nmod tests {\n    remove_file(x);\n}\n";
    assert!(!code_of(tests).contains("remove_file"));
    assert!(code_of("#[cfg(test)]\nfn a() {}\nremove_file(x);\n").contains("remove_file"));
    assert!(!code_of("    // git gc --prune=now\n").contains("--prune="));
}
