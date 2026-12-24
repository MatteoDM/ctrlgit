//! Diffs of the working tree, of commits and of a comparison.

use super::*;

static DIFF_FULL_CONTEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Follows the "Collapse unchanged regions" setting (`ctrlgit.flowDiff.collapseUnchanged`):
/// collapsed, diffs show 5 lines around each change; expanded, the whole file.
pub fn set_collapse_unchanged(collapse: bool) {
    DIFF_FULL_CONTEXT.store(!collapse, std::sync::atomic::Ordering::Relaxed);
}

/// Lines of context around each change in the diffs CtrlGit shows.
pub fn diff_context_lines() -> u32 {
    if DIFF_FULL_CONTEXT.load(std::sync::atomic::Ordering::Relaxed) {
        // More than any file a diff is shown for: every unchanged line stays.
        1_000_000
    } else {
        5
    }
}

/// `-U<context>` for the `git diff` commands, matching [`diff_context_lines`].
fn context_flag() -> String {
    format!("-U{}", diff_context_lines())
}

/// The two commits a diff of `source` compares, when both are fixed (full object ids) and its
/// result can be cached: `(from, to)`, `from` being `None` for the empty tree.
fn fixed_revisions(source: &DiffSource) -> Option<(Option<&str>, &str)> {
    use crate::git::inproc_cache::is_object_id;
    let (from, to) = match source {
        DiffSource::Commit { hash, parent } => (parent.as_deref(), hash.as_str()),
        DiffSource::Compare { from, to } => (Some(from.as_str()), to.as_str()),
        _ => return None,
    };
    (is_object_id(to) && from.is_none_or(is_object_id)).then_some((from, to))
}

/// A file's diff. Diffs between two commits are remembered, so opening a file seen before, or
/// one [`prefetch_file_diff`] read, is instant.
pub fn get_file_diff(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<String> {
    get_change_diff(
        root,
        source,
        &FileChange {
            status: status.to_string(),
            path: file_path.to_string(),
            old_path: None,
        },
    )
}

/// [`get_file_diff`] of a listed change: a rename (`old_path`) is diffed against its old
/// name, not shown as a new file.
pub fn get_change_diff(root: &str, source: &DiffSource, file: &FileChange) -> AppResult<String> {
    crate::git::inproc::config_checked_once(|| change_diff(root, source, file))
}

fn change_diff(root: &str, source: &DiffSource, file: &FileChange) -> AppResult<String> {
    if let Some(old_path) = file.old_path.as_deref() {
        // Read by git (the in-process reader looks a path up under one name), never cached:
        // the same commits list the new name as an added file where renames aren't detected.
        return renamed_file_diff_cli(root, source, old_path, &file.path);
    }
    let (file_path, status) = (file.path.as_str(), file.status.as_str());
    use crate::git::inproc_cache;
    let fixed = fixed_revisions(source).filter(|_| status != "?");
    if let Some((from, to)) = fixed
        && let Some(diff) = inproc_cache::file_diff(root, from, to, file_path)
    {
        return Ok(diff);
    }
    let mode = inproc_cache::read_mode();
    let diff = read_file_diff(root, source, file_path, status)?;
    // An empty result may be git failing to start; it is cheap to read again anyway.
    if let Some((from, to)) = fixed
        && !diff.is_empty()
    {
        inproc_cache::put_file_diff(root, mode, from, to, file_path, &diff);
    }
    Ok(diff)
}

/// A diff reading more than this is not read unless asked ([`change_diff_size`]): its lines
/// take several times their size in memory, in the reader and again in the view.
pub const DIFF_SIZE_LIMIT: u64 = 50 * 1024 * 1024;

/// What the diff of `file` would read, as far as it can be known without reading it: the file
/// in the working tree for a diff against it (the staged version is the same file most of the
/// time), the two versions in the commits otherwise. `None` when it can't be known cheaply, and
/// for a binary file, whose diff git sums up in a line (the hex view has its own limit).
pub fn change_diff_size(root: &str, source: &DiffSource, file: &FileChange) -> Option<u64> {
    if crate::hex_diff::is_binary_path(&file.path) {
        return None;
    }
    let in_commits = |from: Option<&str>, to: &str| {
        let path = file.path.as_str();
        crate::git::inproc::enabled()
            .then(|| crate::git::inproc::tree_file_sizes(root, from, to, path).ok())
            .flatten()
    };
    match source {
        DiffSource::Commit { hash, parent } => in_commits(parent.as_deref(), hash),
        DiffSource::Compare { from, to } => in_commits(Some(from), to),
        DiffSource::Worktree | DiffSource::Unstaged | DiffSource::Staged | DiffSource::Conflict => {
            // A regular file inside the repository: a symbolic link out of it is not looked at
            // (its diff is the link's target, a line). Opened as the walk found it, never
            // through a link put in its place since, nor waiting on a FIFO (code review
            // 2026-11-26, B15, merge of wave 1).
            let (opened, metadata) =
                crate::contained::open_regular_file_within(root, &file.path).ok()?;
            let size = metadata.len();
            // Its first bytes tell a binary file, as git tells it.
            use std::io::Read;
            let mut head = Vec::with_capacity(8192);
            opened.take(8192).read_to_end(&mut head).ok()?;
            (!crate::hex_diff::is_binary_content(&head)).then_some(size)
        }
    }
}

/// The diff of a file between two commits if it is already cached; never reads the repository.
pub fn cached_file_diff(root: &str, source: &DiffSource, file_path: &str) -> Option<String> {
    let (from, to) = fixed_revisions(source)?;
    crate::git::inproc_cache::file_diff(root, from, to, file_path)
}

/// [`cached_file_diff`] of a listed change; renames are never cached.
pub fn cached_change_diff(root: &str, source: &DiffSource, file: &FileChange) -> Option<String> {
    if file.old_path.is_some() {
        return None;
    }
    cached_file_diff(root, source, &file.path)
}

/// Reads and caches the diff of a file between two commits in process, for a later click;
/// does nothing for other sources or when that would take a `git` process.
pub fn prefetch_file_diff(root: &str, source: &DiffSource, file_path: &str) {
    use crate::git::{inproc, inproc_cache};
    let Some((from, to)) = fixed_revisions(source) else {
        return;
    };
    let mode = inproc_cache::read_mode();
    if !inproc::enabled() || inproc_cache::has_file_diff(root, from, to, file_path) {
        return;
    }
    if let Ok(diff) = inproc::tree_file_diff(root, from, to, file_path)
        && !diff.is_empty()
    {
        inproc_cache::put_file_diff(root, mode, from, to, file_path, &diff);
    }
}

fn read_file_diff(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<String> {
    // Everything but a conflicted file's combined diff runs in process when it can.
    use crate::git::inproc::{self, WorktreeDiff};
    if inproc::enabled() {
        let diff = match source {
            DiffSource::Commit { hash, parent } => Some(inproc::tree_file_diff(
                root,
                parent.as_deref(),
                hash,
                file_path,
            )),
            DiffSource::Compare { from, to } => {
                Some(inproc::tree_file_diff(root, Some(from), to, file_path))
            }
            DiffSource::Staged => Some(inproc::worktree_file_diff(
                root,
                WorktreeDiff::Staged,
                file_path,
            )),
            DiffSource::Unstaged => {
                let which = if status == "?" {
                    WorktreeDiff::Untracked
                } else {
                    WorktreeDiff::Unstaged
                };
                Some(inproc::worktree_file_diff(root, which, file_path))
            }
            DiffSource::Worktree => Some(inproc::worktree_file_diff(
                root,
                WorktreeDiff::Head,
                file_path,
            )),
            DiffSource::Conflict => None,
        };
        match diff {
            Some(Ok(diff)) => return Ok(diff),
            Some(Err(e)) => log::debug!("in-process diff of {file_path} fell back to git: {e}"),
            None => {}
        }
    }
    get_file_diff_cli(root, source, file_path, status)
}

/// [`get_file_diff`] through `git diff`; tests compare both paths.
#[doc(hidden)]
pub fn get_file_diff_cli(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<String> {
    file_diff_cli_bytes(root, source, file_path, status).map(lossy_utf8)
}

/// `git diff` of a file as git printed it, in the file's own encoding.
fn file_diff_cli_bytes(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<Vec<u8>> {
    let context_arg = context_flag();
    let mut args = vec![
        "diff",
        &context_arg,
        "--no-color",
        "--no-ext-diff",
        "--submodule=short",
    ];

    push_diff_revisions(&mut args, source);
    args.push("--");
    args.push(file_path);

    if status == "?" {
        let untracked_diff = git_exec_bytes(
            root,
            &[
                "diff",
                &context_arg,
                "--no-color",
                "--no-ext-diff",
                "--no-index",
                "--",
                "/dev/null",
                file_path,
            ],
        );
        match untracked_diff {
            Ok(diff) => return Ok(diff),
            // Added to the index since the list was read: its diff is the staged one below.
            Err(error) => {
                let output = git_exec_bytes(root, &args)?;
                return if output.is_empty() {
                    Err(error)
                } else {
                    Ok(output)
                };
            }
        }
    }

    // An error (a path git refuses, a repository it cannot read) is not "no differences".
    git_exec_bytes(root, &args).or_else(|error| {
        // Against HEAD on a branch with no commit yet: against the empty tree, which is what
        // HEAD holds (`git diff HEAD` says "bad revision").
        if !matches!(source, DiffSource::Worktree)
            || git_exec(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok()
        {
            return Err(error);
        }
        let empty_tree = git_exec_stdin(root, &["hash-object", "-t", "tree", "--stdin"], "")?;
        let args: Vec<&str> = args
            .iter()
            .map(|arg| {
                if *arg == "HEAD" {
                    empty_tree.trim()
                } else {
                    arg
                }
            })
            .collect();
        git_exec_bytes(root, &args)
    })
}

/// [`get_change_diff`] read in another encoding than UTF-8: `encoding` names it, or is
/// [`crate::encoding::GUESS`] to guess it from the changed lines. Returns the diff and the name
/// of the encoding it was read in. Always runs `git diff`, which hands over the file's bytes.
pub fn get_change_diff_in_encoding(
    root: &str,
    source: &DiffSource,
    file: &FileChange,
    encoding: &str,
) -> AppResult<(String, &'static str)> {
    let bytes = match file.old_path.as_deref() {
        Some(old_path) => renamed_file_diff_cli_bytes(root, source, old_path, &file.path)?,
        None => file_diff_cli_bytes(root, source, &file.path, &file.status)?,
    };
    Ok(crate::encoding::decode_diff(&bytes, encoding))
}

/// Whether the change of `file` has bytes that are not UTF-8, `diff` being what [`get_change_diff`]
/// gave of it: its letters there are not the file's, so a patch made from them would write others
/// (U+FFFD, `EF BF BD`) in the index or the file. A file may also hold that very character, in good
/// UTF-8: only a diff that shows one is asked of `git diff` again, for its bytes.
pub fn change_is_not_utf8(root: &str, source: &DiffSource, file: &FileChange, diff: &str) -> bool {
    if !diff.contains(char::REPLACEMENT_CHARACTER) {
        return false;
    }
    let bytes = match file.old_path.as_deref() {
        Some(old_path) => renamed_file_diff_cli_bytes(root, source, old_path, &file.path),
        None => file_diff_cli_bytes(root, source, &file.path, &file.status),
    };
    // Not read: taken as not, which only keeps the lines from being staged one by one.
    bytes.map_or(true, |bytes| std::str::from_utf8(&bytes).is_err())
}

/// Refuses a patch of single lines or of a hunk of a file that is not UTF-8
/// ([`change_is_not_utf8`]): the window offers none there, and whatever asks for one all the same
/// must not write bytes the file never had. `staged`: a patch of the staged changes.
pub(super) fn refuse_patch_of_other_bytes(root: &str, patch: &str, staged: bool) -> AppResult<()> {
    if !patch.contains(char::REPLACEMENT_CHARACTER) {
        return Ok(());
    }
    let Some(path) = super::patch::patched_path(patch) else {
        return Ok(());
    };
    let source = if staged {
        DiffSource::Staged
    } else {
        DiffSource::Unstaged
    };
    let not_utf8 = |status: &str| {
        file_diff_cli_bytes(root, &source, &path, status).map_or(Some(true), |bytes| {
            (!bytes.is_empty()).then(|| std::str::from_utf8(&bytes).is_err())
        })
    };
    // No difference from the index: a file git does not track yet.
    if not_utf8("").or_else(|| not_utf8("?")).unwrap_or(false) {
        return Err(AppError::Refused(format!(
            "Nothing was changed: '{path}' is not UTF-8. {LINES_NEED_UTF8}"
        )));
    }
    Ok(())
}

/// Why single lines and hunks of a file in another encoding are not staged, unstaged nor
/// discarded, and what is there instead.
pub const LINES_NEED_UTF8: &str = "Staging, unstaging or discarding single lines or hunks needs a UTF-8 file: use Stage, Unstage or Discard of the whole file";

pub(super) fn lossy_utf8(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// The revisions (or `--cached`) `git diff` compares for `source`.
fn push_diff_revisions<'a>(args: &mut Vec<&'a str>, source: &'a DiffSource) {
    match source {
        DiffSource::Commit { hash, parent } => {
            // A root commit is compared against the empty tree.
            args.push(parent.as_deref().unwrap_or(EMPTY_TREE_SHA1));
            args.push(hash);
        }
        DiffSource::Worktree => args.push("HEAD"),
        DiffSource::Staged => args.push("--cached"),
        // The index against the working tree.
        DiffSource::Unstaged | DiffSource::Conflict => {}
        DiffSource::Compare { from, to } => {
            args.push(from);
            args.push(to);
        }
    }
}

/// The diff of a file renamed from `old_path` to `new_path`, as one change: `git diff -M`
/// limited to both names pairs them.
fn renamed_file_diff_cli(
    root: &str,
    source: &DiffSource,
    old_path: &str,
    new_path: &str,
) -> AppResult<String> {
    renamed_file_diff_cli_bytes(root, source, old_path, new_path).map(lossy_utf8)
}

fn renamed_file_diff_cli_bytes(
    root: &str,
    source: &DiffSource,
    old_path: &str,
    new_path: &str,
) -> AppResult<Vec<u8>> {
    let context_arg = context_flag();
    let mut args = vec![
        "diff",
        &context_arg,
        "-M",
        "--no-color",
        "--no-ext-diff",
        "--submodule=short",
    ];
    push_diff_revisions(&mut args, source);
    args.extend(["--", old_path, new_path]);
    git_exec_bytes(root, &args)
}

pub fn get_commit_diff(root: &str, hash: &str) -> AppResult<Vec<FilePatch>> {
    not_an_option(hash, "revision")?;
    let context_arg = context_flag();
    let files_out = git_exec(
        root,
        &[
            "diff-tree",
            "-r",
            "--root",
            "--no-commit-id",
            "--name-status",
            "-z",
            "-m",
            "--first-parent",
            hash,
        ],
    )?;

    let files = parse_diff_stat(&files_out);

    let patch_out = git_exec(
        root,
        &[
            "show",
            "--patch",
            &context_arg,
            "-m",
            "--first-parent",
            "--no-color",
            "--submodule=short",
            hash,
        ],
    )?;

    let patches = parse_patch(&files, &patch_out, 5000).unwrap_or_default();
    Ok(patches)
}

pub fn get_compare_diff(root: &str, base: &str, target: &str) -> AppResult<String> {
    not_an_option(base, "revision")?;
    not_an_option(target, "revision")?;
    let context_arg = context_flag();
    let output = git_exec(
        root,
        &[
            "diff",
            &context_arg,
            "--stat",
            "--patch",
            "--no-color",
            base,
            target,
        ],
    )?;
    Ok(output)
}

/// The full id of the commit `rev` names. A comparison resolves its two sides once, so the
/// diff of each file neither looks them up again nor shows a branch that moved meanwhile, and
/// its results are cached by commit (see `inproc_cache`).
pub fn resolve_commit(root: &str, rev: &str) -> AppResult<String> {
    not_an_option(rev, "revision")?;
    if crate::git::inproc::enabled() {
        match crate::git::inproc::resolve_commit(root, rev) {
            Ok(id) => return Ok(id),
            Err(e) => log::debug!("in-process rev-parse of {rev} fell back to git: {e}"),
        }
    }
    let output = git_exec(
        root,
        &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
    )?;
    Ok(output.trim().to_string())
}

/// The files on disk as a side of a comparison (the Compare tab's *Working Tree*): never a
/// revision, as a reference name can't hold a space.
pub const WORKING_TREE: &str = "Working Tree";

/// The revision compared with the working tree, and whether the working tree is the older side
/// (`git diff -R`); `None` when neither side is the working tree.
fn working_tree_side<'a>(base: &'a str, target: &'a str) -> Option<(&'a str, bool)> {
    if target == WORKING_TREE {
        Some((base, false))
    } else if base == WORKING_TREE {
        Some((target, true))
    } else {
        None
    }
}

/// The files changed between `base` and `target`, with renames as `git diff` detects them;
/// remembered when both are full commit ids.
pub fn get_compare_files(root: &str, base: &str, target: &str) -> AppResult<Vec<FileChange>> {
    not_an_option(base, "revision")?;
    not_an_option(target, "revision")?;
    if let Some((rev, reverse)) = working_tree_side(base, target) {
        // Tracked files only, as `git diff <rev>`: the files on disk change, nothing is cached.
        if rev == WORKING_TREE {
            return Ok(Vec::new());
        }
        let mut args = vec!["diff", "--name-status", "-z"];
        if reverse {
            args.push("-R");
        }
        args.extend([rev, "--"]);
        return Ok(parse_diff_stat(&git_exec(root, &args)?));
    }
    crate::git::inproc::config_checked_once(|| compare_files(root, base, target))
}

/// A file's diff between a revision and the working tree (either way round).
fn working_tree_change_diff(
    root: &str,
    rev: &str,
    reverse: bool,
    file: &FileChange,
) -> AppResult<String> {
    let context_arg = context_flag();
    let mut args = vec![
        "diff",
        &context_arg,
        "--no-color",
        "--no-ext-diff",
        "--submodule=short",
    ];
    if reverse {
        args.push("-R");
    }
    if file.old_path.is_some() {
        args.push("-M");
    }
    args.extend([rev, "--"]);
    if let Some(old_path) = file.old_path.as_deref() {
        args.push(old_path);
    }
    args.push(&file.path);
    git_exec(root, &args)
}

fn compare_files(root: &str, base: &str, target: &str) -> AppResult<Vec<FileChange>> {
    use crate::git::inproc_cache;
    if let Some(files) = inproc_cache::compare_files(root, base, target) {
        return Ok(files);
    }
    let mode = inproc_cache::read_mode();
    let output = git_exec(root, &["diff", "--name-status", "-z", base, target])?;
    let files = parse_diff_stat(&output);
    inproc_cache::put_compare_files(root, mode, base, target, &files);
    Ok(files)
}

/// [`get_compare_file_diff`] of a listed change: a rename is diffed against its old name.
pub fn get_compare_change_diff(
    root: &str,
    base: &str,
    target: &str,
    file: &FileChange,
) -> AppResult<String> {
    not_an_option(base, "revision")?;
    not_an_option(target, "revision")?;
    if let Some((rev, reverse)) = working_tree_side(base, target) {
        return working_tree_change_diff(root, rev, reverse, file);
    }
    match file.old_path.as_deref() {
        Some(old_path) => {
            let source = DiffSource::Compare {
                from: base.to_string(),
                to: target.to_string(),
            };
            renamed_file_diff_cli(root, &source, old_path, &file.path)
        }
        None => get_compare_file_diff(root, base, target, &file.path),
    }
}

/// The diff of `path` between `base` and `target`; remembered when both are full commit ids.
pub fn get_compare_file_diff(
    root: &str,
    base: &str,
    target: &str,
    path: &str,
) -> AppResult<String> {
    not_an_option(base, "revision")?;
    not_an_option(target, "revision")?;
    crate::git::inproc::config_checked_once(|| compare_file_diff(root, base, target, path))
}

fn compare_file_diff(root: &str, base: &str, target: &str, path: &str) -> AppResult<String> {
    use crate::git::inproc_cache;
    if let Some(diff) = inproc_cache::compare_file_diff(root, base, target, path) {
        return Ok(diff);
    }
    let mode = inproc_cache::read_mode();
    let diff = read_compare_file_diff(root, base, target, path)?;
    if !diff.is_empty() {
        inproc_cache::put_compare_file_diff(root, mode, base, target, path, &diff);
    }
    Ok(diff)
}

fn read_compare_file_diff(root: &str, base: &str, target: &str, path: &str) -> AppResult<String> {
    let context_arg = context_flag();
    if crate::git::inproc::enabled() {
        match crate::git::inproc::tree_file_diff(root, Some(base), target, path) {
            Ok(diff) => return Ok(diff),
            Err(e) => log::debug!("in-process compare diff of {path} fell back to git: {e}"),
        }
    }
    // The same command as the commit view's (`get_file_diff_cli`), so both print the same diff.
    let output = git_exec(
        root,
        &[
            "diff",
            &context_arg,
            "--no-color",
            "--no-ext-diff",
            "--submodule=short",
            base,
            target,
            "--",
            path,
        ],
    )?;
    Ok(output)
}
