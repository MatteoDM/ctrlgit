//! The stash.

use super::*;

pub fn stash_push(
    root: &str,
    paths: Option<&[String]>,
    staged: bool,
    message: Option<&str>,
) -> AppResult<()> {
    stash_push_with_options(root, paths, staged, !staged, message)
}

pub fn stash_push_with_options(
    root: &str,
    paths: Option<&[String]>,
    staged: bool,
    include_untracked: bool,
    message: Option<&str>,
) -> AppResult<()> {
    refuse_a_stash_during_an_operation(root)?;
    let unresolved = get_unresolved_conflict_paths(root)?;
    if !unresolved.is_empty() {
        return Err(AppError::GitError(format!(
            "Cannot stash while {} file(s) have unresolved conflicts. Resolve or abort the current operation first.",
            unresolved.len()
        )));
    }

    crate::git::head::refuse_a_stash_list_cut(root, "Nothing was stashed")?;

    let has_paths = paths.is_some_and(|p| !p.is_empty());
    if staged && !has_paths && super::twin_blocks::stash_staged(root, message)?.is_some() {
        return Ok(());
    }
    let mut args = vec!["stash", "push"];
    if staged && !has_paths {
        args.push("--staged");
    } else if include_untracked {
        args.push("--include-untracked");
    }

    if let Some(msg) = message {
        args.push("-m");
        args.push(msg);
    }

    // `:(literal)`: `a[1].txt` names that file, not `a1.txt` too. Hundreds of them go on git's
    // standard input (a Windows command line holds 32,767 characters), never over several
    // commands: each would make a stash of its own.
    let literal = paths.map(literal_pathspecs).unwrap_or_default();
    // git leaves such a file out of the stash, then deletes it with the others.
    let refused: Vec<&String> = paths
        .into_iter()
        .flatten()
        .filter(|path| super::git_refuses_the_name(path))
        .collect();
    if !refused.is_empty() {
        return Err(AppError::Refused(format!(
            "Nothing was stashed: git keeps no file with a name such as {} in a stash, and would delete it \
             without saving it. Leave it out, or rename it.",
            super::working_tree_guard::quoted_names(&refused)
        )));
    }
    if !stash_paths_fit(&literal, THIS_SYSTEM_LINE) {
        return Err(AppError::GitError(format!(
            "Nothing was stashed: {} files are more than git can stash by name, \
             as the commands git runs for them could not start with so many names. \
             Stash all the changes, or fewer files at a time.",
            literal.len()
        )));
    }

    let old_names = match paths {
        Some(paths) if has_paths => renamed_from(root, paths)?,
        _ => Vec::new(),
    };
    let previous_stash = latest_stash(root)?;
    let stashed = if literal.is_empty() {
        git_exec(root, &args).map(drop)
    } else {
        super::index::git_exec_pathspecs(root, &args, &literal)
    };
    if let Err(error) = stashed {
        // Saved, then the files could not be cleaned (one in use by another program): said, so
        // that trying again does not stash the changes twice.
        if latest_stash(root).is_ok_and(|now| now.trim() != previous_stash.trim()) {
            return Err(stash_saved_but_not_cleaned(
                &git_message(&error),
                !has_paths && !staged && include_untracked,
            ));
        }
        return Err(needs_newer_git(
            root,
            error,
            "staged",
            "2.35",
            "Stashing only the staged changes",
        ));
    }
    let current_stash = latest_stash(root)?;
    if current_stash.trim() == previous_stash.trim() {
        return Err(AppError::GitError(
            "Git reported success but did not create a stash; there may be no stashable changes."
                .to_string(),
        ));
    }
    put_back_the_old_names(root, &old_names)
}

/// The names the files at `paths` had in `HEAD`, for those the index has renamed: the list shows such a
/// file in one row, by its new name. One `git diff --cached`.
fn renamed_from(root: &str, paths: &[String]) -> AppResult<Vec<String>> {
    let listed = git_exec(
        root,
        &[
            "diff",
            "--cached",
            "--name-status",
            "-z",
            "--find-renames",
            "--diff-filter=R",
            "--no-ext-diff",
            "--ignore-submodules=all",
        ],
    )?;
    let chosen: std::collections::HashSet<&String> = paths.iter().collect();
    let mut fields = listed.split('\0');
    let mut old_names = Vec::new();
    while let (Some(_), Some(old), Some(new)) = (fields.next(), fields.next(), fields.next()) {
        if chosen.contains(&new.to_string()) {
            old_names.push(old.to_string());
        }
    }
    Ok(old_names)
}

/// Puts back the file a rename stashed under its new name had before: git's stash takes the new name
/// alone, and left the old one deleted and staged, so that neither was on disk and the next commit deleted
/// it (STASHSAVE-6 of the search for lost work). git can't be given the old name: it makes the stash, then
/// stops ("did not match any files"). The rename is in the stash, which brings it back. Where something else
/// is at the old name now, or where its folder goes, that stays, and the deletion is only taken out of the
/// staged changes.
fn put_back_the_old_names(root: &str, old_names: &[String]) -> AppResult<()> {
    let there = |old: &String| std::fs::symlink_metadata(Path::new(root).join(old)).is_ok();
    let gone: Vec<String> = old_names
        .iter()
        .filter(|old| !there(old))
        .cloned()
        .collect();
    let mut failure = None;
    if !gone.is_empty() {
        // Through the guard, which keeps out what is where a folder of an old name goes.
        let mut guard = super::working_tree_guard::Guard::new(root);
        guard.names_from_git(&gone);
        let restored = guard.restore(
            super::working_tree_guard::Restore::From("HEAD"),
            &literal_pathspecs(&gone),
        );
        failure = guard.finish(restored).err();
    }
    let blocked: Vec<String> = old_names
        .iter()
        .filter(|old| !gone.contains(old) || !there(old))
        .cloned()
        .collect();
    if !blocked.is_empty() {
        let unstaged = super::index::git_exec_pathspecs(
            root,
            &["reset", "-q", "HEAD"],
            &literal_pathspecs(&blocked),
        );
        failure = failure.or(unstaged.err());
    }
    match failure {
        None => Ok(()),
        Some(error) => {
            let names: Vec<&String> = old_names.iter().collect();
            Err(AppError::PartlyDone(format!(
                "The files are in the stash, but {} could not be put back: {}",
                super::working_tree_guard::quoted_names(&names),
                git_message(&error)
            )))
        }
    }
}

/// The line of each system, `(characters per spec, budget)` ([`stash_paths_fit`]).
/// - **Windows**: one line of at most 32,767 characters. Git for Windows writes `git add --
///   …` (55 characters around the specs) and each spec with a space, in quotes when the path has
///   a space, a tab, `*`, `?`, `{` or `'`: spec + 12 at most, within 32,000 (288 paths of 89
///   characters fit, 301 do not; measured on the Windows node with Git for Windows 2.56.1).
/// - **Linux and macOS**: `ARG_MAX` counts each argument, its ending zero and its pointer (spec +
///   18), with the environment: 1.5 MiB of Linux's 2 MiB (git 2.56.1 stashed 15,500 paths of 99
///   characters there, the counter-review of 0.31's phase 5b), 768 KiB of macOS's 1 MiB and of
///   any other system's.
const WINDOWS_LINE: (usize, usize) = (12, 32_000);
const LINUX_LINE: (usize, usize) = (18, 1536 * 1024);
const OTHER_LINE: (usize, usize) = (18, 768 * 1024);
const THIS_SYSTEM_LINE: (usize, usize) = if cfg!(windows) {
    WINDOWS_LINE
} else if cfg!(target_os = "linux") {
    LINUX_LINE
} else {
    OTHER_LINE
};

/// Whether `git stash push` can stash the `pathspecs` on this system: it reads them from its
/// standard input, but hands them on the command line to the commands it runs itself (`git
/// add`, `git diff-index`, `git checkout`: `add_pathspecs` in `builtin/stash.c`), each as
/// `:(literal,prefix:0)<path>`, 9 characters more than the spec. Past what such a command line
/// holds git saved the stash and then could not clean the files, leaving the changes in both
/// (the Windows suite of 0.31's phase 4; Linux past about 18,000 files, the release review of
/// 0.31, minors 1 and 2): said before anything is done.
fn stash_paths_fit(pathspecs: &[String], (per_spec, budget): (usize, usize)) -> bool {
    pathspecs
        .iter()
        .map(|spec| spec.len() + per_spec)
        .sum::<usize>()
        <= budget
}

/// What a stash of the whole working tree (`git stash push`, with `include_untracked`
/// `--include-untracked`) would delete without saving it in the repository at `root`, read now
/// without changing anything (the restructuring's residues, phase 4): what stands where the last
/// commit has a file (with the untracked files: a folder there holding an ignored file, an
/// ignored file where a folder goes; without them: anything there, untracked files too), a file
/// where a submodule goes, the changes of a file marked *Assume Unchanged*. Empty `lost`: nothing
/// to ask. A repository the stash would delete (there, or broken or bare in an untracked folder
/// the stash cleans) is the preview's refusal, starting with `nothing_done`. With the bin on,
/// [`WorkingTreePreview::to_trash`] is what *Stash Anyway* puts there first. A stash of paths or
/// of the staged changes loses none of this: no read for them.
pub fn stash_preview(
    root: &str,
    include_untracked: bool,
    nothing_done: &str,
) -> AppResult<WorkingTreePreview> {
    if let Err(error) = crate::git::head::refuse_a_stash_list_cut(root, nothing_done) {
        return Ok(WorkingTreePreview::refused(error.to_string()));
    }
    super::working_tree_guard::stash_preview(root, include_untracked, nothing_done).map(|preview| {
        super::working_tree_preview::with_unknown_extensions(
            root,
            super::working_tree_preview::refused_by_the_bin(root, preview),
        )
    })
}

/// Whether `git stash push` of the whole working tree of `root` (with `include_untracked`,
/// `--include-untracked`) would save something, read now: a change of a tracked file, staged or
/// not, or with `include_untracked` an untracked file. Changes of submodules don't count, as git's
/// stash ignores them, nor does a file marked *Assume Unchanged*. Without any, git says "No local
/// changes to save" and resets nothing, so its reset deletes nothing either. For a list of
/// changes that may be older than the disk (the release review of 2026-12-07, minor 9): one
/// `git status`.
pub fn stash_saves_something(root: &str, include_untracked: bool) -> AppResult<bool> {
    let untracked = if include_untracked {
        "--untracked-files=normal"
    } else {
        "--untracked-files=no"
    };
    let listed = git_exec(
        root,
        &[
            "status",
            "--porcelain",
            "-z",
            "--ignore-submodules=all",
            untracked,
        ],
    )?;
    Ok(!listed.is_empty())
}

/// *Stash Anyway* of the question that showed `shown` ([`stash_preview`]), before the stash:
/// reads again and refuses, starting with `nothing_done`, when something the question did not
/// name would now go; then the bin takes what goes, with the bin as the question said. Returns
/// what the bin took (a folder ends in `/`), empty with the bin off.
pub fn stash_asked(
    root: &str,
    include_untracked: bool,
    shown: &WorkingTreePreview,
    nothing_done: &str,
) -> AppResult<Vec<String>> {
    crate::git::head::refuse_a_stash_list_cut(root, nothing_done)?;
    super::working_tree_guard::stash_asked(root, include_untracked, shown, nothing_done)
}

/// A stash as the user picked it on screen. `stash@{N}` is a place in the list, which every
/// push, pop or drop moves; the stash's commit does not: the action finds it again just before
/// it runs (review of the 0.34, I3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedStash {
    /// `stash@{N}` as the list showed it.
    pub shown: String,
    /// The stash's commit; empty when the list did not have it (then `shown` is used as is).
    pub id: String,
    /// Its message, as the list showed it.
    pub message: String,
}

impl PickedStash {
    /// `stash@{N}` with the stash picked's place in the list now. Refused when it is no longer
    /// listed: `nothing_done` says what did not happen ("nothing was dropped").
    pub fn now(&self, root: &str, nothing_done: &str) -> AppResult<String> {
        if self.id.is_empty() {
            return Ok(self.shown.clone());
        }
        let list = || git_exec(root, &["stash", "list", "--format=%H"]);
        let lost = |listed: &str| {
            crate::git::head::stash_list_lost(root, listed.lines().next().map(str::trim))
        };
        let mut listed = list()?;
        // Again after a moment: another git that drops one writes the list first, then the reference.
        if lost(&listed).is_some() {
            std::thread::sleep(std::time::Duration::from_millis(50));
            listed = list()?;
        }
        if let Some(why) = lost(&listed) {
            let (nothing, done) = nothing_done.split_at(1);
            let nothing = nothing.to_uppercase();
            return Err(AppError::Refused(format!("{nothing}{done}. {why}")));
        }
        match listed.lines().position(|id| id.trim() == self.id) {
            Some(at) => Ok(format!("stash@{{{at}}}")),
            None => Err(AppError::Refused(format!(
                "The stash '{}' is no longer in the list: {nothing_done}.",
                self.message
            ))),
        }
    }

    /// How the questions name it: `stash@{1} (On main: work in progress)`.
    pub fn named(&self) -> String {
        if self.message.is_empty() {
            self.shown.clone()
        } else {
            format!("{} ({})", self.shown, self.message)
        }
    }
}

/// Applies (or with `pop`, pops) the stash picked, where it is listed now.
pub fn apply_picked_stash(root: &str, stash: &PickedStash, pop: bool) -> AppResult<()> {
    if pop {
        stash_pop(root, &stash.now(root, "nothing was popped")?)
    } else {
        stash_apply(root, &stash.now(root, "nothing was applied")?)
    }
}

/// Drops the stash picked, where it is listed now; returns the place it had.
pub fn drop_picked_stash(root: &str, stash: &PickedStash) -> AppResult<String> {
    let at = stash.now(root, "nothing was dropped")?;
    stash_drop(root, &at)?;
    Ok(at)
}

/// `git stash branch` of the stash picked, where it is listed now.
pub fn branch_from_picked_stash(
    root: &str,
    branch_name: &str,
    stash: &PickedStash,
) -> AppResult<Option<String>> {
    stash_branch(
        root,
        branch_name,
        &stash.now(root, "no branch was created")?,
    )
}

pub fn stash_apply(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "stash")?;
    applying_stash(root, ref_name, || {
        git_exec(root, &["stash", "apply", ref_name])
    })
}

pub fn stash_pop(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "stash")?;
    applying_stash(root, ref_name, || {
        git_exec(root, &["stash", "pop", ref_name])
    })
}

/// The file in the git dir that remembers a stash CtrlGit applied whose files git left in
/// conflict ([`StashApplied`]), for [`undo_stash_apply`].
const STASH_APPLIED_FILE: &str = "ctrlgit-stash-applied";

/// The first field of that file. A record without it was written by an earlier CtrlGit, which
/// did not keep what the files held after the apply: it is not read, and its undo is not
/// offered (decision of 2026-11-26, review 2026-11-25 A5).
const STASH_APPLIED_VERSION: &str = "ctrlgit-stash-applied 3";

/// The version before, which did not keep the folders the apply created: read, with none.
const STASH_APPLIED_VERSION_2: &str = "ctrlgit-stash-applied 2";

/// Beyond this many files, a stash's are not checked before each apply (one `git status` of a
/// few batches of paths, never hundreds) and its undo is not offered.
const MAX_UNDOABLE_PATHS: usize = 2000;

/// A stash CtrlGit applied (Apply, Pop, the changes put back after a checkout) that git left in
/// conflict. git has nothing to abort then (no operation is in progress, and the stash stays in
/// the list), so CtrlGit keeps what is needed to undo it: the stash, `HEAD` when it was applied,
/// the files it brings, what git put in conflict, and what the other files held right after
/// the apply. Remembered only when none of the stash's files differed from `HEAD` before
/// (changed, staged, or there untracked): putting them back as in `HEAD` is then putting them
/// back as they were.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StashApplied {
    /// The stash's commit.
    pub stash: String,
    /// Its subject: `On main: wip`.
    pub subject: String,
    /// `HEAD` when it was applied.
    pub head: String,
    /// The files git left in conflict then, each with the blob of its stash side (stage 3,
    /// empty when the stash deleted it): conflicts that are not exactly these are not that
    /// apply's.
    pub conflicted: Vec<(String, String)>,
    /// Every file the stash brings (its changes, its staged changes, its untracked files).
    pub paths: Vec<String>,
    /// Each of `paths` git did not leave in conflict, with what it held right after the apply:
    /// one changed or staged since is the user's work, which the undo keeps.
    pub applied: Vec<AppliedFile>,
    /// The folders above `paths` that were not there before the apply: the stash's, which the
    /// undo removes once they are empty, as `git reset --merge` does.
    pub created: Vec<String>,
}

/// A file of a stash applied that git did not leave in conflict, as the apply left it
/// ([`file_states`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppliedFile {
    pub path: String,
    /// Its index entry, `<mode> <blob>`; empty when the index has none.
    pub index: String,
    /// Its working tree file: the blob of its bytes as they are (no filter), `x ` before it
    /// when executable; `link:<target>`, `dir`, or empty when there is none.
    pub worktree: String,
}

/// What each of `paths` holds now in the index and in the working tree, as [`AppliedFile`]
/// keeps it: whether it changed since is told by comparing the two. One `git ls-files -s` per
/// command line, and one `git hash-object --no-filters --stdin-paths` for all the regular files
/// (their bytes as they are: no filter runs, and line endings count), whatever their number.
fn file_states(root: &str, paths: &[String]) -> AppResult<Vec<(String, String)>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let wanted: std::collections::HashSet<&str> = paths.iter().map(String::as_str).collect();
    let mut index: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for batch in command_line_batches(&literal_pathspecs(paths)) {
        let mut args = vec!["ls-files", "-s", "-z", "--"];
        args.extend(batch.iter().map(String::as_str));
        for entry in git_exec(root, &args)?.split('\0') {
            // "<mode> <blob> <stage>\t<path>"; a folder's pathspec lists the files under it,
            // which are not asked for.
            let Some((info, path)) = entry.split_once('\t') else {
                continue;
            };
            let mut info = info.split_whitespace();
            if let (Some(mode), Some(blob), Some("0")) = (info.next(), info.next(), info.next())
                && wanted.contains(path)
            {
                index.insert(path.to_string(), format!("{mode} {blob}"));
            }
        }
    }
    let mut worktree: Vec<String> = Vec::with_capacity(paths.len());
    let mut regular: Vec<usize> = Vec::new();
    for (at, path) in paths.iter().enumerate() {
        let full = Path::new(root).join(path);
        worktree.push(match std::fs::symlink_metadata(&full) {
            Ok(meta) if meta.file_type().is_symlink() => match std::fs::read_link(&full) {
                Ok(target) => format!("link:{}", target.to_string_lossy()),
                Err(_) => "link".to_string(),
            },
            Ok(meta) if meta.is_dir() => "dir".to_string(),
            Ok(meta) if meta.is_file() => {
                regular.push(at);
                if is_executable(&meta) {
                    "x ".to_string()
                } else {
                    String::new()
                }
            }
            Ok(_) => "other".to_string(),
            // Gone, or a file where a folder of its path was.
            Err(_) => String::new(),
        });
    }
    if !regular.is_empty() {
        // One path a line, C-quoted as git writes them when they need it: a name starting with
        // `"` or holding a newline is read back as it is.
        let list: String = regular
            .iter()
            .map(|&at| format!("{}\n", super::patch_path("", &paths[at])))
            .collect();
        let hashed = git_exec_stdin(
            root,
            &["hash-object", "--no-filters", "--stdin-paths"],
            &list,
        )?;
        let hashes: Vec<&str> = hashed.lines().map(str::trim).collect();
        if hashes.len() != regular.len() {
            return Err(AppError::GitError(format!(
                "git hash-object gave {} hashes for {} files",
                hashes.len(),
                regular.len()
            )));
        }
        for (&at, hash) in regular.iter().zip(hashes) {
            worktree[at].push_str(hash);
        }
    }
    Ok(paths
        .iter()
        .zip(worktree)
        .map(|(path, file)| (index.remove(path).unwrap_or_default(), file))
        .collect())
}

#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &std::fs::Metadata) -> bool {
    false
}

fn stash_applied_path(root: &str) -> Option<std::path::PathBuf> {
    crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .map(|dirs| dirs.git_dir.join(STASH_APPLIED_FILE))
}

/// The files `stash` (a stash's commit with its `parents` count) brings: its changes, its
/// staged changes and its untracked files. Reads of git's objects only.
fn stash_paths(root: &str, stash: &str, parents: usize) -> AppResult<Vec<String>> {
    let mut paths: Vec<String> = Vec::new();
    let mut list = |args: &[&str]| -> AppResult<()> {
        for path in git_exec(root, args)?
            .split('\0')
            .filter(|path| !path.is_empty())
        {
            if !paths.iter().any(|known| known == path) {
                paths.push(path.to_string());
            }
        }
        Ok(())
    };
    let (base, index, untracked) = (
        format!("{stash}^1"),
        format!("{stash}^2"),
        format!("{stash}^3"),
    );
    list(&[
        "diff-tree",
        "-r",
        "--name-only",
        "-z",
        "--no-renames",
        &base,
        stash,
    ])?;
    if parents >= 2 {
        list(&[
            "diff-tree",
            "-r",
            "--name-only",
            "-z",
            "--no-renames",
            &base,
            &index,
        ])?;
    }
    if parents >= 3 {
        list(&["ls-tree", "-r", "--name-only", "-z", &untracked])?;
    }
    Ok(paths)
}

/// The files in conflict with the blob of their stage 3 (empty when there is none):
/// `git ls-files --unmerged`.
fn unmerged_theirs(root: &str) -> AppResult<Vec<(String, String)>> {
    let out = git_exec(root, &["ls-files", "--unmerged", "-z"])?;
    let mut files: Vec<(String, String)> = Vec::new();
    for entry in out.split('\0').filter(|entry| !entry.is_empty()) {
        // "<mode> <blob> <stage>\t<path>"
        let Some((info, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut info = info.split_whitespace();
        let (_, blob, stage) = (info.next(), info.next(), info.next());
        let at = match files.iter().position(|(known, _)| known == path) {
            Some(at) => at,
            None => {
                files.push((path.to_string(), String::new()));
                files.len() - 1
            }
        };
        if stage == Some("3") {
            files[at].1 = blob.unwrap_or_default().to_string();
        }
    }
    Ok(files)
}

/// Which of `paths` (files `HEAD` doesn't have) hold exactly what `stash` has for them, in its
/// changes or its untracked files: `git ls-tree` of both and one `git hash-object` of the files.
fn stash_files_matching(root: &str, stash: &str, paths: &[String]) -> AppResult<Vec<String>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let pathspecs = literal_pathspecs(paths);
    let mut blobs: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for tree in [format!("{stash}^3"), stash.to_string()] {
        if git_exec(
            root,
            &["rev-parse", "--verify", "-q", &format!("{tree}^{{tree}}")],
        )
        .is_err()
        {
            continue;
        }
        for batch in command_line_batches(&pathspecs) {
            let mut args = vec!["ls-tree", "-r", "-z", tree.as_str(), "--"];
            args.extend(batch.iter().map(String::as_str));
            for entry in git_exec(root, &args)?.split('\0').filter(|e| !e.is_empty()) {
                // "<mode> blob <oid>\t<path>"
                if let Some((info, path)) = entry.split_once('\t')
                    && let Some(oid) = info.split_whitespace().nth(2)
                {
                    blobs.insert(path.to_string(), oid.to_string());
                }
            }
        }
    }
    // Files only, never a link (hashed, it would be its target's content).
    let present: Vec<String> = paths
        .iter()
        .filter(|path| {
            std::fs::symlink_metadata(Path::new(root).join(path.as_str()))
                .is_ok_and(|meta| meta.is_file())
        })
        .cloned()
        .collect();
    let mut hashes: Vec<String> = Vec::new();
    // As arguments: `--stdin-paths` would unquote a name starting with `"`.
    for batch in command_line_batches(&present) {
        let mut args = vec!["hash-object", "--"];
        args.extend(batch.iter().map(String::as_str));
        hashes.extend(git_exec(root, &args)?.lines().map(str::to_string));
    }
    if hashes.len() != present.len() {
        return Ok(Vec::new());
    }
    Ok(present
        .iter()
        .zip(hashes.iter())
        .filter(|(path, hash)| {
            blobs
                .get(path.as_str())
                .is_some_and(|blob| blob == hash.trim())
        })
        .map(|(path, _)| path.clone())
        .collect())
}

/// Whether `HEAD` renamed one of `paths`, or the folder of one, since the commit `stash` was
/// made on (`git diff -M` of the two trees): git then applied the stash's change to the new
/// name, which putting the stash's files back would leave. `true` when it can't be read.
fn renamed_since(root: &str, stash: &str, paths: &[String]) -> bool {
    let Ok(out) = git_exec(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "-z",
            "--name-status",
            "-M",
            "--diff-filter=R",
            &format!("{stash}^1"),
            "HEAD",
            "--",
        ],
    ) else {
        return true;
    };
    let folder = |path: &str| path.rsplit_once('/').map(|(folder, _)| folder.to_string());
    let folders: std::collections::HashSet<String> =
        paths.iter().filter_map(|path| folder(path)).collect();
    let mut fields = out.split('\0').filter(|field| !field.is_empty());
    // "R<score>", then the old name and the new one.
    while let (Some(_), Some(from), Some(_)) = (fields.next(), fields.next(), fields.next()) {
        if paths.iter().any(|path| path == from)
            || folder(from).is_some_and(|parent| folders.contains(&parent))
        {
            return true;
        }
    }
    false
}

/// Runs `apply` (a `git stash apply` or `pop` of `stash`) and, when git leaves files in conflict,
/// remembers what [`undo_stash_apply`] needs. A record of an earlier apply goes either way.
pub(super) fn applying_stash(
    root: &str,
    stash: &str,
    apply: impl FnOnce() -> AppResult<String>,
) -> AppResult<()> {
    forget_stash_apply(root);
    // Before git runs: HEAD, the stash and its files, and whether one of them already differs
    // from HEAD (git status of those files only). Nothing is remembered when one can't be read,
    // or when one differs: undoing could not put it back as it was.
    let before = (|| {
        let head = git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"]).ok()?;
        let line = git_exec(root, &["log", "-1", "--format=%H%x00%P%x00%s", stash, "--"]).ok()?;
        let mut fields = line.trim_end_matches(['\r', '\n']).split('\0');
        let (id, parents, subject) = (fields.next()?, fields.next()?, fields.next()?);
        let paths = stash_paths(root, id, parents.split_whitespace().count()).ok()?;
        // A stash of a whole build folder (`git stash -a`) is not checked file by file before
        // each apply: its undo is not offered.
        if paths.is_empty() || paths.len() > MAX_UNDOABLE_PATHS {
            return None;
        }
        let pathspecs = literal_pathspecs(&paths);
        for batch in command_line_batches(&pathspecs) {
            let mut args = vec![
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignored=matching",
                "--ignore-submodules=all",
                "--",
            ];
            args.extend(batch.iter().map(String::as_str));
            if !git_exec(root, &args).ok()?.is_empty() {
                return None;
            }
        }
        let created = missing_folders(root, &paths);
        Some((
            head.trim().to_string(),
            id.to_string(),
            subject.to_string(),
            paths,
            created,
        ))
    })();
    let result = apply();
    // A conflict on a file the stash doesn't name (git followed a rename to it): putting the
    // stash's files back would leave that one as git left it.
    if result.is_err()
        && let Some((head, id, subject, paths, created)) = before
        && let Ok(conflicted) = unmerged_theirs(root)
        && !conflicted.is_empty()
        && conflicted.iter().all(|(path, _)| paths.contains(path))
        && !renamed_since(root, &id, &paths)
        && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
    {
        // What the files git applied without conflict hold now: one changed or staged after
        // this is the user's work, which the undo keeps. Nothing is remembered when it can't
        // be read.
        let others: Vec<String> = paths
            .into_iter()
            .filter(|path| !conflicted.iter().any(|(known, _)| known == path))
            .collect();
        match file_states(root, &others) {
            Ok(states) => {
                let count = conflicted.len().to_string();
                let folders = created.len().to_string();
                let record = [STASH_APPLIED_VERSION.to_string(), id, head, subject, count]
                    .into_iter()
                    .chain(conflicted.into_iter().flat_map(|(path, blob)| [path, blob]))
                    .chain(std::iter::once(folders))
                    .chain(created)
                    .chain(
                        others
                            .into_iter()
                            .zip(states)
                            .flat_map(|(path, (index, worktree))| [path, index, worktree]),
                    )
                    .collect::<Vec<_>>()
                    .join("\0");
                if let Err(e) =
                    crate::git::gitdir::write_own_file(&dirs.git_dir, STASH_APPLIED_FILE, &record)
                {
                    log::debug!("could not remember the stash applied: {e}");
                }
            }
            Err(e) => log::debug!("could not read the files of the stash applied: {e}"),
        }
    }
    result.map(|_| ())
}

/// The folders above `paths` (files of the working tree, from its top with `/`) that are not
/// there now, the deepest first: the ones an apply of them would create. One look at the disk
/// per folder, read up from each file only until one is there.
fn missing_folders(root: &str, paths: &[String]) -> Vec<String> {
    let mut missing: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut there: std::collections::HashSet<String> = std::collections::HashSet::new();
    for path in paths {
        let mut folder = path.as_str();
        while let Some((above, _)) = folder.rsplit_once('/') {
            folder = above;
            if missing.contains(folder) {
                continue;
            }
            if there.contains(folder) {
                break;
            }
            if std::fs::symlink_metadata(Path::new(root).join(folder)).is_ok() {
                there.insert(folder.to_string());
                break;
            }
            missing.insert(folder.to_string());
        }
    }
    let mut missing: Vec<String> = missing.into_iter().collect();
    missing.sort_by(|a, b| {
        b.matches('/')
            .count()
            .cmp(&a.matches('/').count())
            .then(a.cmp(b))
    });
    missing
}

/// The stash CtrlGit applied here that git left in conflict, if one is remembered and the
/// files in conflict now, `conflicted`, were all its conflicts. Read with the state only while
/// files are in conflict and no operation is in progress: one small file, no git. That they
/// are still its conflicts (not ones made since on the same files) is checked by
/// [`undo_stash_apply`].
pub fn stash_applied_with(root: &str, conflicted: &[String]) -> Option<StashApplied> {
    if conflicted.is_empty() {
        return None;
    }
    let text = crate::git::gitdir::state_text(&stash_applied_path(root)?).ok()?;
    let mut fields = text.split('\0');
    // A record of an earlier CtrlGit has no version (it starts with the stash's id).
    let with_folders = match fields.next()? {
        STASH_APPLIED_VERSION => true,
        STASH_APPLIED_VERSION_2 => false,
        _ => return None,
    };
    let stash = fields.next()?.to_string();
    let head = fields.next()?.to_string();
    let subject = fields.next()?.to_string();
    let count: usize = fields.next()?.parse().ok()?;
    // Never more files than an apply remembers: a damaged file can't ask for a huge vector.
    if count > MAX_UNDOABLE_PATHS {
        return None;
    }
    let mut then = Vec::with_capacity(count);
    for _ in 0..count {
        then.push((fields.next()?.to_string(), fields.next()?.to_string()));
    }
    let mut created = Vec::new();
    if with_folders {
        let folders: usize = fields.next()?.parse().ok()?;
        // Never more than one folder per level of each path: a damaged file can't ask for a
        // huge vector.
        if folders > MAX_UNDOABLE_PATHS * 64 {
            return None;
        }
        for _ in 0..folders {
            created.push(fields.next()?.to_string());
        }
    }
    let mut applied = Vec::new();
    while let Some(path) = fields.next() {
        applied.push(AppliedFile {
            path: path.to_string(),
            index: fields.next()?.to_string(),
            worktree: fields.next()?.to_string(),
        });
    }
    let record = StashApplied {
        stash,
        head,
        subject,
        paths: then
            .iter()
            .map(|(path, _)| path.clone())
            .chain(applied.iter().map(|file| file.path.clone()))
            .collect(),
        conflicted: then,
        applied,
        created,
    };
    // Only what an apply writes: the undo deletes and puts back what is named here.
    let mut named = record.paths.iter().chain(&record.created);
    if !named.all(|path| super::is_a_path_of_the_working_tree(path)) {
        return None;
    }
    conflicted
        .iter()
        .all(|path| record.conflicted.iter().any(|(known, _)| known == path))
        .then_some(record)
}

/// Forgets the stash applied ([`applying_stash`]): its conflicts are resolved, or undone.
pub fn forget_stash_apply(root: &str) {
    if let Some(file) = stash_applied_path(root)
        && file.exists()
    {
        let _ = std::fs::remove_file(file);
    }
}

/// What [`undo_stash_apply`] would do now to a stash CtrlGit applied that git left in conflict
/// ([`StashApplied`]), read before asking: which files go back as in `HEAD`, which go, and which
/// are kept. Refused when `HEAD` moved since, when a file is in conflict that was not, or not
/// so, after that apply (a conflict made since on the same file), or when the stash is no
/// longer in the list, or when a file it would put back as in `HEAD` is a folder now. A few git
/// commands whatever the number of files (one `hash-object` for all of them); it changes
/// nothing, but forgets the record of an apply whose conflicts are no longer its own.
pub fn stash_apply_undo_plan(root: &str) -> AppResult<StashApplyUndoPlan> {
    undo_plan(root, true)
}

/// [`stash_apply_undo_plan`]; with `forget` false the record of an apply whose conflicts are no
/// longer its own is kept (a preview changes nothing).
fn undo_plan(root: &str, forget: bool) -> AppResult<StashApplyUndoPlan> {
    let conflicted = unmerged_theirs(root)?;
    let paths: Vec<String> = conflicted.iter().map(|(path, _)| path.clone()).collect();
    let record = stash_applied_with(root, &paths).ok_or_else(|| {
        AppError::Refused(
            "Nothing to undo: no stash applied here by CtrlGit has its files in conflict."
                .to_string(),
        )
    })?;
    let head = git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"])?;
    if head.trim() != record.head {
        return Err(AppError::Refused(
            "HEAD moved since the stash was applied: undoing it now would take back other changes. Resolve the conflicts instead.".to_string(),
        ));
    }
    if conflicted
        .iter()
        .any(|file| !record.conflicted.contains(file))
    {
        if forget {
            forget_stash_apply(root);
        }
        return Err(AppError::Refused(format!(
            "These conflicts are no longer those the stash '{}' left: undoing it would take back other changes. Resolve them instead.",
            record.subject
        )));
    }
    let listed = git_exec(root, &["stash", "list", "--format=%H"])?;
    if !listed.lines().any(|line| line.trim() == record.stash) {
        return Err(AppError::Refused(format!(
            "The stash '{}' is no longer in the stash list: undoing its apply would lose its changes. Resolve the conflicts instead.",
            record.subject
        )));
    }
    // What HEAD has at each of the stash's files: `<mode>` by path (`160000` for a submodule).
    let mut head_modes: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    {
        let asked: std::collections::HashSet<&str> =
            record.paths.iter().map(String::as_str).collect();
        for batch in command_line_batches(&literal_pathspecs(&record.paths)) {
            let mut args = vec!["ls-tree", "-r", "-z", "HEAD", "--"];
            args.extend(batch.iter().map(String::as_str));
            for entry in git_exec(root, &args)?.split('\0') {
                // "<mode> <type> <blob>\t<path>"
                if let Some((info, path)) = entry.split_once('\t')
                    && let Some(mode) = info.split_whitespace().next()
                    && asked.contains(path)
                {
                    head_modes.insert(path.to_string(), mode.to_string());
                }
            }
        }
    }
    // A file git applied without conflict that holds something else now, in the index or the
    // working tree, is the user's work since: it stays as it is. Unless it is one HEAD doesn't
    // have that the user deleted, its index entry still the apply's (or gone too): HEAD and
    // the user's work agree then (no file), and only the stash's entry is left, which goes, as
    // `git reset --merge` takes it (it was kept, and staged: `AD`).
    let applied: Vec<String> = record.applied.iter().map(|f| f.path.clone()).collect();
    let changed: std::collections::HashSet<String> = record
        .applied
        .iter()
        .zip(file_states(root, &applied)?)
        .filter(|(then, (index, worktree))| then.index != *index || then.worktree != *worktree)
        .filter(|(then, (index, worktree))| {
            let deleted_since = worktree.is_empty()
                && !then.worktree.is_empty()
                && (index.is_empty() || *index == then.index)
                && !head_modes.contains_key(&then.path);
            !deleted_since
        })
        .map(|(then, _)| then.path.clone())
        .collect();
    let going: Vec<String> = record
        .paths
        .iter()
        .filter(|path| !changed.contains(*path))
        .cloned()
        .collect();
    let in_head: Vec<(String, String)> = going
        .iter()
        .filter_map(|path| Some((path.clone(), head_modes.get(path)?.clone())))
        .collect();
    let restored: Vec<String> = in_head.iter().map(|(path, _)| path.clone()).collect();
    let added: Vec<String> = going
        .iter()
        .filter(|path| !restored.contains(path))
        .cloned()
        .collect();
    // A file HEAD doesn't have goes when it is still what the apply wrote (unchanged since), or
    // the stash's byte for byte (one git left in conflict); one gone already leaves the index
    // only. Any other (a folder, the user's version of a conflict) leaves the index and stays,
    // untracked.
    let matching = stash_files_matching(root, &record.stash, &added)?;
    let (removed, untracked): (Vec<String>, Vec<String>) =
        added.iter().cloned().partition(|path| {
            let unchanged = record.applied.iter().any(|file| &file.path == path);
            match std::fs::symlink_metadata(Path::new(root).join(path.as_str())) {
                Err(_) => true,
                Ok(meta) if meta.is_dir() => false,
                Ok(_) => unchanged || matching.contains(path),
            }
        });
    // `restore` of a file of HEAD deletes what stands in its way (the module's rule,
    // `working_tree_guard::in_the_way`): a folder at its path (a conflict replaced with one), or
    // a file or link where one of its folders was (the stash's, or the user's). Refused, unless
    // all of that is the stash's and goes anyway.
    let going_anyway = |path: &str| removed.iter().any(|gone| gone == path);
    let written: Vec<(&str, bool)> = in_head
        .iter()
        .map(|(path, mode)| (path.as_str(), mode == "160000"))
        .collect();
    for way in super::working_tree_guard::in_the_way(root, &written) {
        match way {
            super::working_tree_guard::InTheWay::File { at, file } if !going_anyway(&at) => {
                return Err(AppError::Refused(format!(
                    "'{at}' is a file now, where the folder of '{file}' was: undoing the apply would delete it. Move it away, then undo again, or resolve the conflicts instead."
                )));
            }
            super::working_tree_guard::InTheWay::Folder { file }
                if !files_under(root, &file)
                    .iter()
                    .all(|inside| going_anyway(inside)) =>
            {
                return Err(AppError::Refused(format!(
                    "'{file}' is a folder now, where the stash's file was: undoing the apply would delete what is in it. Move the folder away, then undo again, or resolve the conflicts instead."
                )));
            }
            _ => {}
        }
    }
    let kept: Vec<String> = record
        .paths
        .iter()
        .filter(|path| changed.contains(*path))
        .cloned()
        .collect();
    Ok(StashApplyUndoPlan {
        subject: record.subject,
        stash: record.stash,
        conflicted: record
            .conflicted
            .into_iter()
            .map(|(path, _)| path)
            .collect(),
        restored,
        removed,
        untracked,
        kept,
        unindexed: added,
        created: record.created,
    })
}

/// Every file and link under the folder `dir` of the working tree, paths from its top with `/`
/// (an unreadable folder counts as one entry that is not a file of the stash). Walked only
/// when a file of `HEAD` has become a folder.
fn files_under(root: &str, dir: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_string()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(Path::new(root).join(&folder)) else {
            found.push(format!("{folder}/"));
            continue;
        };
        for entry in entries.flatten() {
            let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

/// What [`stash_apply_undo_plan`] found: what the undo of a stash applied in conflict does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StashApplyUndoPlan {
    /// The stash's subject: `On main: wip`.
    pub subject: String,
    /// The stash's commit.
    pub stash: String,
    /// The files git left in conflict at the apply: what was resolved of those among
    /// `restored` and `removed` is lost.
    pub conflicted: Vec<String>,
    /// Files that go back as `HEAD` has them, in the index and the working tree: the stash's
    /// changes to them, and what was resolved of its conflicts, go. A submodule's commit goes
    /// back in the index only: nothing inside the submodule changes.
    pub restored: Vec<String>,
    /// Files `HEAD` doesn't have that go: still as the apply wrote them, exactly the stash's,
    /// or deleted since with the stash's entry still in the index (the file goes from it).
    pub removed: Vec<String>,
    /// Files `HEAD` doesn't have that leave the index and stay as untracked files: no longer
    /// the stash's (your version of a conflict), or a folder.
    pub untracked: Vec<String>,
    /// Files changed or staged since the apply, left exactly as they are.
    pub kept: Vec<String>,
    /// The files `HEAD` doesn't have that leave the index: `removed` and `untracked`.
    unindexed: Vec<String>,
    /// The folders the apply created ([`StashApplied::created`]), the deepest first: each goes
    /// once the files are taken back, if it is empty then.
    created: Vec<String>,
}

/// Takes back a stash CtrlGit applied that git left in conflict ([`StashApplied`]), as
/// [`stash_apply_undo_plan`] reads it now: its files go back as in `HEAD`, as they were before
/// (index and working tree; the ones `HEAD` doesn't have removed), the ones changed or staged
/// since the apply are kept, and every other change stays. With *Move discarded files to the
/// bin* on, the files that differ from `HEAD` go there first, as a discard's. A submodule is
/// never touched inside (`--no-recurse-submodules`). The stash stays in the list, so nothing of
/// it is lost.
pub fn undo_stash_apply(root: &str) -> AppResult<StashApplyUndone> {
    let plan = stash_apply_undo_plan(root)?;
    undo_as_planned(root, plan)
}

/// [`undo_stash_apply`] after a question that showed `asked`: refused, with nothing changed,
/// when a file the question did not say would go back or go would now (the files changed
/// since); a file changed since and kept now is only good news, and a file left untracked
/// keeps its content.
pub fn undo_stash_apply_asked(
    root: &str,
    asked: &StashApplyUndoPlan,
) -> AppResult<StashApplyUndone> {
    let plan = stash_apply_undo_plan(root)?;
    let named = |path: &String| asked.restored.contains(path) || asked.removed.contains(path);
    if plan.stash != asked.stash || !plan.restored.iter().chain(&plan.removed).all(named) {
        return Err(AppError::Refused(
            "The stash's files changed since you were asked: nothing was undone. Undo the stash apply again to see what it does now.".to_string(),
        ));
    }
    undo_as_planned(root, plan)
}

fn undo_as_planned(root: &str, plan: StashApplyUndoPlan) -> AppResult<StashApplyUndone> {
    let going: Vec<String> = plan.restored.iter().chain(&plan.removed).cloned().collect();
    // Through the guard, as every discard: what stands in the way checked, the bin first,
    // `--no-recurse-submodules` (with `submodule.recurse=true` a checkout would force a submodule
    // back to the commit recorded and lose the work inside), each file given exactly.
    let mut guard = super::working_tree_guard::Guard::new(root);
    guard.plan_a_restore("HEAD", &going, "Nothing was undone")?;
    // The guard looks at them for the bin only. Stopped halfway the undo has nothing left to undo: the
    // conflict is gone from the index, and a file stays.
    super::working_tree_guard::refuse_held_open(
        root,
        &going,
        "Nothing was undone",
        "the undo would stop at it halfway",
    )?;
    let done = guard
        .bin_planned("Nothing was undone")
        .and_then(|()| undo_guarded(root, plan, &mut guard));
    guard.finish(done)
}

/// What the system's bin would make of what the undo of `plan` gives it ([`super::bin_read`]),
/// read from the plan its question shows without reading it again: the files that go back or go
/// through the restore's guard, as [`undo_stash_apply_asked`] gives them to it. With the bin off,
/// or one that never refuses, nothing is read; a refusal of the guard is the undo's own, said at
/// the click; a read that fails keeps *Undo Apply* off ([`super::BinRead::not_checked`]) and the
/// question still opens.
pub fn undo_stash_apply_bin(
    root: &str,
    plan: &StashApplyUndoPlan,
) -> super::working_tree_preview::BinRead {
    use super::working_tree_preview::{BinRead, as_preview, bin_read_of, refused_by_the_bin};
    if !super::working_tree_preview::the_bin_is_read() {
        return BinRead::default();
    }
    let going: Vec<String> = plan.restored.iter().chain(&plan.removed).cloned().collect();
    let mut guard = super::working_tree_guard::Guard::new(root);
    match as_preview(
        guard
            .plan_a_restore("HEAD", &going, "Nothing was undone")
            .map(|()| guard.preview()),
    ) {
        Ok(preview) => bin_read_of(root, refused_by_the_bin(root, preview)),
        Err(error) => BinRead::not_checked(&error.to_string()),
    }
}

/// What [`undo_stash_apply`] would do now, changing nothing: what goes back as in `HEAD` and what
/// goes ([`StashApplyUndoPlan`], and what the restore's guard reads of them), and what stays: the
/// files changed since the apply, and those that leave the index and stay untracked.
pub(crate) fn undo_stash_apply_preview(
    root: &str,
) -> AppResult<super::working_tree_preview::WorkingTreePreview> {
    use super::working_tree_preview::{KeptPath, KeptWhy};
    let plan = undo_plan(root, false)?;
    let going: Vec<String> = plan.restored.iter().chain(&plan.removed).cloned().collect();
    let mut guard = super::working_tree_guard::Guard::new(root);
    guard.plan_a_restore("HEAD", &going, "Nothing was undone")?;
    let mut preview = guard.preview();
    preview.kept.extend(
        plan.kept
            .iter()
            .map(|path| KeptPath {
                path: path.clone(),
                why: KeptWhy::ChangedSince,
            })
            .chain(plan.untracked.iter().map(|path| KeptPath {
                path: path.clone(),
                why: KeptWhy::LeftUntracked,
            })),
    );
    preview.kept.sort();
    preview.kept.dedup();
    Ok(preview)
}

/// [`undo_as_planned`] once the bin took what goes, with its `guard`.
fn undo_guarded(
    root: &str,
    plan: StashApplyUndoPlan,
    guard: &mut super::working_tree_guard::Guard<'_>,
) -> AppResult<StashApplyUndone> {
    guard.restore(
        super::working_tree_guard::Restore::From("HEAD"),
        &literal_pathspecs(&plan.restored),
    )?;
    if !plan.unindexed.is_empty() {
        git_exec_paths(
            root,
            &["reset", "-q", "HEAD"],
            &literal_pathspecs(&plan.unindexed),
        )?;
    }
    // `-x`: one ignored since goes too. Files only, never a folder.
    guard.clean(
        super::working_tree_guard::Clean::FilesEvenIgnored,
        &literal_pathspecs(&plan.removed),
    )?;
    // The folders the stash created, left empty: they go, as `git reset --merge` takes them.
    // One with anything in it (a file kept, one of the user's) stays; and one reached through
    // a link (a folder above it replaced with one since) is never touched: it is not the
    // repository's. One look at the disk per folder of its path, each looked at once.
    let mut real_folders: std::collections::HashMap<String, bool> =
        std::collections::HashMap::new();
    for folder in &plan.created {
        let mut path = String::new();
        let mut inside = true;
        for part in folder.split('/') {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
            let real = *real_folders.entry(path.clone()).or_insert_with(|| {
                std::fs::symlink_metadata(Path::new(root).join(&path))
                    .is_ok_and(|meta| meta.is_dir())
            });
            if !real {
                inside = false;
                break;
            }
        }
        if !inside {
            continue;
        }
        match std::fs::remove_dir(Path::new(root).join(folder)) {
            Ok(()) => {
                real_folders.insert(folder.clone(), false);
            }
            Err(e) => log::debug!("the folder '{folder}' the stash created stays: {e}"),
        }
    }
    forget_stash_apply(root);
    Ok(StashApplyUndone {
        subject: plan.subject,
        kept: plan.kept,
        untracked: plan.untracked,
    })
}

/// What [`undo_stash_apply`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashApplyUndone {
    /// The stash's subject: `On main: wip`.
    pub subject: String,
    /// Files changed or staged since the apply, left as they are ([`StashApplyUndoPlan::kept`]).
    pub kept: Vec<String>,
    /// Files the stash added that stayed, untracked ([`StashApplyUndoPlan::untracked`]).
    pub untracked: Vec<String>,
}

/// Brings one file of a stash back into the working tree, as `git stash apply` does for every
/// file, and leaves the stash as it is. `stash` is the stash's commit; `untracked` says the file
/// is one of its untracked files (`git stash -u`, in its third parent). A file the stash added
/// is added to the index again, as `git stash apply` does. When the change does not apply to the
/// file as it is now, git merges it in three ways (`git apply --3way`) and may leave the file in
/// conflict. Returns whether it did.
pub fn stash_apply_file(
    root: &str,
    stash: &str,
    file: &FileChange,
    untracked: bool,
) -> AppResult<bool> {
    not_an_option(stash, "stash")?;
    // Plumbing: the patch git apply reads, whatever the user's diff settings (prefixes, external
    // diffs). A rename is its old path's deletion and its new path's creation.
    let (from, to) = (format!("{stash}^1"), format!("{stash}^3"));
    let mut args = vec![
        "diff-tree",
        "-p",
        "--binary",
        "--full-index",
        "--no-commit-id",
        "--no-renames",
    ];
    if untracked {
        args.extend(["--root", to.as_str()]);
    } else {
        args.extend([from.as_str(), stash]);
    }
    let pathspecs: Vec<String> = std::iter::once(file.path.as_str())
        .chain(file.old_path.as_deref())
        .map(|path| format!(":(literal){path}"))
        .collect();
    args.push("--");
    args.extend(pathspecs.iter().map(String::as_str));
    let patch = git_exec_bytes(root, &args)?;
    if patch.is_empty() {
        return Err(AppError::GitError(format!(
            "'{}' has no changes in this stash",
            file.path
        )));
    }

    let added = !untracked && file.status.starts_with('A');
    let apply = super::picked_lines::own_apply(if added { &["--index"] } else { &[] });
    const NOTHING_DONE: &str = "Nothing was applied";
    let paths: Vec<PathBuf> = std::iter::once(&file.path)
        .chain(&file.old_path)
        .map(PathBuf::from)
        .collect();
    use super::twin_blocks::{Placed, place};
    let mut placed = match added || untracked {
        true => Placed::AsItIs { can_merge: false },
        false => place(root, &file.path, &patch, false)?,
    };
    let mut held = super::held_files::hold(root, &paths, NOTHING_DONE)?;
    if let Placed::AsItIs { can_merge } = placed {
        match super::held_files::applying(&mut held, NOTHING_DONE, || {
            git_exec_stdin_raw(root, &apply, &patch)
        }) {
            Ok(_) => return Ok(false),
            // The change applies to the file: it could not be written (a full disk).
            Err(failed) if failed.had_begun => return Err(failed.error),
            // A new file has nothing to merge with: it already exists, or the index differs.
            Err(failed) if added || untracked => return Err(failed.error),
            Err(_) if can_merge => placed = place(root, &file.path, &patch, true)?,
            Err(_) => {}
        }
    }
    // git keeps the resolve-undo records of resolutions already committed: cleared once the
    // 3-way merge applied, so *Restart Conflict Resolution* restarts this apply's conflict alone
    // (I3 of 2026-12-07); never when it refused (the release review of 0.30.1, minor 5).
    let forget = super::conflict::may_forget_old_resolutions(
        root,
        super::patch::unmerged_paths(root).is_ok_and(|paths| paths.is_empty()),
    );
    match placed {
        Placed::At(patch) => {
            return super::held_files::applying(&mut held, NOTHING_DONE, || {
                git_exec_stdin_raw(root, &apply, &patch)
            })
            .map(|_| false)
            .map_err(|failed| failed.error);
        }
        Placed::Clash(clash) => {
            clash.leave(root, NOTHING_DONE)?;
            if forget {
                super::conflict::forget_old_resolutions(root);
            }
            return Ok(true);
        }
        // A file gone from the disk, or a Git older than 2.38.
        Placed::AsItIs { .. } => {}
    }
    let three_way = super::picked_lines::own_apply(&["--3way"]);
    match git_exec_stdin_raw(root, &three_way, &patch) {
        Ok(_) => {
            held.keep_permissions();
            if forget {
                super::conflict::forget_old_resolutions(root);
            }
            Ok(false)
        }
        Err(merge_error) => {
            let unmerged = git_exec(root, &["ls-files", "--unmerged", "--", &pathspecs[0]])?;
            if unmerged.trim().is_empty() {
                let failed = super::held_files::applying(&mut held, NOTHING_DONE, || {
                    Err::<(), _>(merge_error)
                });
                let merge_error = match failed {
                    Err(failed) if failed.had_begun => return Err(failed.error),
                    Err(failed) => failed.error,
                    Ok(()) => return Ok(false),
                };
                Err(AppError::GitError(format!(
                    "The stashed changes of '{}' do not apply to the file as it is now. {merge_error}",
                    file.path
                )))
            } else {
                held.keep_permissions();
                if forget {
                    super::conflict::forget_old_resolutions(root);
                }
                Ok(true)
            }
        }
    }
}

/// The newest stash's commit, empty when there is none: `git stash list -1 --format=%H`.
fn latest_stash(root: &str) -> AppResult<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::reference_target(root, "refs/stash") {
            Ok(id) => return Ok(id.unwrap_or_default()),
            Err(e) => log::debug!("in-process stash lookup fell back to git: {e}"),
        }
    }
    git_exec(root, &["stash", "list", "-1", "--format=%H"])
}

pub fn stash_drop(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "stash")?;
    git_exec(root, &["stash", "drop", ref_name])?;
    Ok(())
}

/// Puts a stash commit back at the top of the stash list (`git stash store`), as
/// `git stash drop` left it: a dropped stash found again. git refuses a commit that is not a
/// stash.
pub fn stash_store(root: &str, commit: &str, message: &str) -> AppResult<()> {
    not_an_option(commit, "commit")?;
    // What git 2.43 checks before storing (`assert_stash_like`): a commit with a first and a
    // second parent, the working tree and the index of a stash. An older git stored any commit,
    // which then failed at every apply.
    // One `rev-parse` of the four, which fails when one is not there (`--`: revisions only).
    let stash_like = [
        format!("{commit}^1"),
        format!("{commit}:"),
        format!("{commit}^1:"),
        format!("{commit}^2:"),
    ];
    let mut check = vec!["rev-parse", "--end-of-options"];
    check.extend(stash_like.iter().map(String::as_str));
    check.push("--");
    if git_exec(root, &check).is_err() {
        return Err(AppError::Refused(format!(
            "'{commit}' is not a stash-like commit"
        )));
    }
    crate::git::head::refuse_a_stash_list_cut(root, "Nothing was put back")?;
    // Of the one `refs/stash` names git does nothing, and says nothing, though its list lost it.
    let listed = git_exec(root, &["stash", "list", "-1", "--format=%H"])?;
    let first = listed.lines().next().map(str::trim);
    if let Some(why) = crate::git::head::stash_list_lost(root, first) {
        return Err(AppError::Refused(format!("Nothing was put back. {why}")));
    }
    git_exec(root, &["stash", "store", "-m", message, commit])?;
    Ok(())
}

/// `git stash branch <branch> <stash>`: a branch at the commit the stash was made on, checked
/// out, and the stash popped there. Not over a repository the checkout would delete (where
/// `HEAD` has a submodule and that commit a file at its path), refused first as every checkout
/// of CtrlGit's is (review of the 0.34, I5), nor while an operation is stopped
/// ([`refuse_checkout_during_operation`]).
///
/// Returns what that checkout left on no branch, to say, as git warns of it.
pub fn stash_branch(root: &str, branch_name: &str, ref_name: &str) -> AppResult<Option<String>> {
    not_an_option(branch_name, "branch name")?;
    not_an_option(ref_name, "stash")?;
    refuse_checkout_during_operation(root)?;
    super::working_tree_guard::refuse_repositories_a_move_deletes(
        root,
        &format!("{ref_name}^1"),
        false,
    )?;
    super::letter_case::refuse_taken_in_another_case(root, "refs/heads/", branch_name, None)?;
    let args = ["stash", "branch", branch_name, ref_name];
    let (_, stderr) = crate::git::exec::git_exec_env_with_stderr(root, &args, &[])?;
    Ok(super::by_a_checkout(root, &stderr))
}

pub fn stash_clear(root: &str) -> AppResult<()> {
    git_exec(root, &["stash", "clear"])?;
    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    /// The budget of each system, as the release review of 0.31 measured it (minors 1 and 2): on
    /// Windows 288 paths of 89 characters fit and 301 do not, where git's own commands could not
    /// start; elsewhere 1 500 files of a folder fit, and 26 000 files of a deep one (2.2 MB) do
    /// not.
    #[test]
    fn stash_save_files__fits_each_systems_command_line() {
        let of = |count: usize, length: usize| -> Vec<String> {
            let paths: Vec<String> = (0..count)
                .map(|n| {
                    let name = format!("/f{n:05}.txt");
                    format!("{}{name}", "d".repeat(length - name.len()))
                })
                .collect();
            assert!(paths.iter().all(|path| path.len() == length));
            literal_pathspecs(&paths)
        };
        assert!(stash_paths_fit(&of(288, 89), WINDOWS_LINE));
        assert!(!stash_paths_fit(&of(301, 89), WINDOWS_LINE));
        assert!(stash_paths_fit(&of(50, 89), WINDOWS_LINE));
        assert!(!stash_paths_fit(&of(1500, 50), WINDOWS_LINE));
        for elsewhere in [LINUX_LINE, OTHER_LINE] {
            assert!(stash_paths_fit(&of(1500, 50), elsewhere));
            assert!(stash_paths_fit(&of(5_000, 85), elsewhere));
            assert!(!stash_paths_fit(&of(26_000, 85), elsewhere));
        }
        // What git stashed on Linux fits there, not on macOS.
        assert!(stash_paths_fit(&of(12_000, 99), LINUX_LINE));
        assert!(!stash_paths_fit(&of(12_000, 99), OTHER_LINE));
    }
}
