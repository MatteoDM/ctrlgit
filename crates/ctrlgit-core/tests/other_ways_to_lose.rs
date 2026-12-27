//! The ways to lose a user's work that `working_tree_rewrites.rs` does not look at (phase 5 of 0.36): the
//! git commands that write over files by another road than the guard's (`reset --keep`, `read-tree`,
//! `apply --3way`, `sparse-checkout`, a stash put back, `am`), those that delete references or objects
//! (`--prune`, `remote prune`, `lfs prune`), and what CtrlGit deletes by itself (`remove_file`,
//! `remove_dir_all`). Each place in the sources is counted, with what keeps the user's work there: one more
//! fails this test until someone says it. `remove_dir` is not looked at: it takes an empty folder only.
//!
//! Merges, rebases, cherry-picks, reverts, bisects, `git am` and stashes put back are looked at in one
//! place, for every git CtrlGit starts (`git/exec.rs`): that it still looks is checked too.
//!
//! Test code is not read (`#[cfg(test)] mod … {`, a file or a folder with `test` in its name), nor comments.

use std::path::{Path, PathBuf};

/// `(file of ctrlgit-core, argument of a git command, lines, what keeps the user's work)`.
const COMMANDS: &[(&str, &str, usize, &str)] = &[
    (
        "interactive_rebase.rs",
        "\"--keep\"",
        1,
        "a drop of the last commits: a checkout step (`checkout_step`), which looks first",
    ),
    (
        "ops/branch.rs",
        "\"--keep\"",
        1,
        "Reset Local to Here: refused over a repository, a submodule's work and, in a sparse checkout, a file git \
         does not track",
    ),
    (
        "ops/branch.rs",
        "\"stash\", \"pop\"",
        2,
        "the autostash of a checkout: looked at in git/exec.rs",
    ),
    (
        "ops/leaving.rs",
        "\"read-tree\"",
        1,
        "an index and a folder of its own, not the user's",
    ),
    (
        "ops/leaving.rs",
        "\"--3way\"",
        1,
        "an index and a folder of its own, not the user's",
    ),
    (
        "ops/lfs.rs",
        "\"prune\"",
        1,
        "Prune LFS Cache: each object only once the server says it has it",
    ),
    (
        "ops/operation.rs",
        "\"am\"",
        4,
        "Continue, Skip and Abort of a patch: looked at in git/exec.rs and by the operation's own plan",
    ),
    (
        "ops/partial.rs",
        "\"--keep\"",
        1,
        "read, not run: where the checkout step goes",
    ),
    (
        "ops/patch.rs",
        "\"--3way\"",
        4,
        "two are `--check --cached`, which writes nothing; Apply Patch refuses over a file git does not track; \
         Apply as Commit is looked at in git/exec.rs",
    ),
    (
        "ops/patch.rs",
        "\"am\"",
        1,
        "Apply as Commit: looked at in git/exec.rs",
    ),
    (
        "ops/prune.rs",
        "\"--prune\"",
        2,
        "the one place that says what a fetch may delete (`Pruning`)",
    ),
    (
        "ops/prune.rs",
        "\"prune\"",
        3,
        "two are settings read; `remote prune` of a remote that fetches branches alone",
    ),
    (
        "ops/pull_steps.rs",
        "\"--prune\"",
        1,
        "a pull the user asked for, with the settings of `Pruning`",
    ),
    (
        "ops/refused_merge.rs",
        "\"read-tree\"",
        1,
        "`-n`: asks git, writes nothing",
    ),
    (
        "ops/remote.rs",
        "\"--prune\"",
        1,
        "a pull the user asked for, with the settings of `Pruning`",
    ),
    (
        "ops/replay.rs",
        "\"--keep\"",
        1,
        "Soft, Mixed and Keep: Keep is refused as Reset Local to Here",
    ),
    (
        "ops/sparse.rs",
        "\"sparse-checkout\"",
        5,
        "`list` and `check-rules` read; `set` is refused over a repository or over marked changes; `add` and \
         `disable` only put files back",
    ),
    (
        "ops/stash.rs",
        "\"stash\", \"apply\"",
        1,
        "looked at in git/exec.rs, and by the preview of the stash's conflicts",
    ),
    (
        "ops/stash.rs",
        "\"stash\", \"pop\"",
        1,
        "looked at in git/exec.rs, and by the preview of the stash's conflicts",
    ),
    (
        "ops/stash.rs",
        "\"stash\", \"branch\"",
        1,
        "refused over a repository, then looked at in git/exec.rs",
    ),
    (
        "ops/stash.rs",
        "\"--3way\"",
        1,
        "Apply a file of a stash, one git knows: a new file is refused before",
    ),
    (
        "ops/undo.rs",
        "\"--keep\"",
        1,
        "Undo and Redo: a checkout step (`checkout_step`), which looks first",
    ),
    (
        "ops/working_tree_guard.rs",
        "\"read-tree\"",
        3,
        "the guard: `--empty` before the first commit writes the index alone, the others are `-n`",
    ),
    (
        "ops/worktree.rs",
        "\"prune\"",
        1,
        "Prune Worktrees: those with a submodule's commits sent nowhere are locked first",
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
        "ctrlgit-core/interactive_rebase.rs",
        4,
        "`ctrlgit-rebase` in the Git directory: the plan of a rebase that ended or never began",
    ),
    (
        "ctrlgit-core/mergetool.rs",
        2,
        "the versions written for a merge tool",
    ),
    (
        "ctrlgit-core/ops/clone.rs",
        3,
        "a cancelled clone: its Git directory and the files of its commit, by name, never the folder whole \
         while something else is in it",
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
        6,
        "copies of its own, and a new file that could not be written whole",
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

/// The lines of `code` that hand `argument` to git: not those that compare a word with it, nor the arms of
/// a `match` over git's commands. An argument written on lines of its own is put on one first.
fn handed_to_git(code: &str, argument: &str) -> usize {
    let one_line = code.replace(",\n\"", ", \"");
    one_line
        .lines()
        .filter(|line| line.contains(argument))
        .filter(|line| {
            // The left of an arm; on its right (`"keep" => "--keep"`) it is an argument.
            let left_of_an_arm = line
                .find(argument)
                .map(|at| line[at + argument.len()..].trim_start())
                .is_some_and(|after| after.starts_with("=>") || after.starts_with("if "));
            let compared = [
                "== ",
                "!= ",
                "return \"",
                "matches!",
                ".contains(",
                "Some(\"",
                "own(\"",
            ]
            .iter()
            .any(|word| line.contains(word));
            !compared && !left_of_an_arm && !line.starts_with('|') && !line.contains("\" | \"")
        })
        .count()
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
    let files = sources(&crate_sources("ctrlgit-core"));
    assert!(files.len() > 50, "the sources are found: {}", files.len());
    let mut arguments: Vec<&str> = COMMANDS.iter().map(|(_, argument, ..)| *argument).collect();
    arguments.sort_unstable();
    arguments.dedup();
    let mut found = Vec::new();
    for (name, code) in &files {
        for argument in &arguments {
            let count = handed_to_git(code, argument);
            if count > 0 {
                found.push((format!("{name} {argument}"), count));
            }
        }
    }
    let listed: Vec<(String, usize)> = COMMANDS
        .iter()
        .map(|(name, argument, count, _)| (format!("{name} {argument}"), *count))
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
fn the_scan_tells_a_command_from_a_word() {
    let code = |source: &str, argument: &str| handed_to_git(&code_of(source), argument);
    assert_eq!(
        code(
            "git_exec(root, &[\"reset\", \"--keep\", to])?;",
            "\"--keep\""
        ),
        1
    );
    assert_eq!(
        code(
            "&[\n    \"stash\",\n    \"pop\",\n    name,\n]",
            "\"stash\", \"pop\""
        ),
        1
    );
    assert_eq!(code("if kind == \"am\" {", "\"am\""), 0);
    assert_eq!(code("\"merge\" | \"am\" => true,", "\"am\""), 0);
    assert_eq!(code("\"keep\" => \"--keep\",", "\"--keep\""), 1);
    assert_eq!(code("// git_exec(root, &[\"am\"])", "\"am\""), 0);
    let tests =
        "fn a() {}\n#[cfg(test)]\n#[allow(non_snake_case)]\nmod tests {\n    remove_file(x);\n}\n";
    assert!(!code_of(tests).contains("remove_file"));
    assert!(code_of("#[cfg(test)]\nfn a() {}\nremove_file(x);\n").contains("remove_file"));
}
