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

/// How the diff of a file is read.
#[derive(Clone, Copy)]
struct Reading {
    context: u32,
    /// What a program the user configured makes of the file (`textconv`), not the file.
    converted: bool,
}

impl Reading {
    /// To show it.
    fn shown() -> Self {
        Self {
            context: diff_context_lines(),
            converted: true,
        }
    }

    /// To change the index or the file with it: the file's own bytes.
    const FOR_LINES: Self = Self {
        context: 5,
        converted: false,
    };

    /// The options of `git diff` that say so.
    fn flags(self) -> (String, Option<&'static str>) {
        let textconv = (!self.converted).then_some("--no-textconv");
        (format!("-U{}", self.context), textconv)
    }
}

/// `path` as a pathspec that names that file alone: `x[1].txt` is a pattern for git, which `x1.txt`
/// matches too.
fn only(path: &str) -> String {
    format!(":(literal){path}")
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
        return renamed_file_diff_cli(root, source, old_path, file);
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
    use crate::git::inproc;
    let between = match source {
        DiffSource::Commit { hash, parent } => Some((parent.as_deref(), hash)),
        DiffSource::Compare { from, to } => Some((Some(from.as_str()), to)),
        _ => None,
    };
    let Some((from, to)) = between else {
        return worktree_diff_bytes(root, source, file_path, status, Reading::shown())
            .map(|(diff, _)| lossy_utf8(diff));
    };
    if inproc::enabled() {
        match inproc::tree_file_diff(root, from, to, file_path) {
            Ok(diff) => return Ok(diff),
            Err(e) => log::debug!("in-process diff of {file_path} fell back to git: {e}"),
        }
    }
    get_file_diff_cli(root, source, file_path, status)
}

/// The diff of a file in the working tree or the index, in its own bytes, and whether `git` read it:
/// in process when it can.
fn worktree_diff_bytes(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
    reading: Reading,
) -> AppResult<(Vec<u8>, bool)> {
    use crate::git::inproc::{self, WorktreeDiff};
    let which = match source {
        DiffSource::Staged => Some(WorktreeDiff::Staged),
        DiffSource::Unstaged if status == "?" => Some(WorktreeDiff::Untracked),
        DiffSource::Unstaged => Some(WorktreeDiff::Unstaged),
        DiffSource::Worktree => Some(WorktreeDiff::Head),
        _ => None,
    };
    if let Some(which) = which.filter(|_| inproc::enabled()) {
        match inproc::worktree_file_diff_bytes(root, which, file_path, reading.context) {
            Ok(diff) => return Ok((diff, false)),
            Err(e) => log::debug!("in-process diff of {file_path} fell back to git: {e}"),
        }
    }
    // A new file whose last lines were just discarded: `git diff --no-index` can't open it.
    let on_disk = std::fs::symlink_metadata(Path::new(root).join(file_path));
    if status == "?" && on_disk.is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return Ok((Vec::new(), false));
    }
    file_diff_cli_bytes(root, source, file_path, status, reading).map(|diff| (diff, true))
}

/// The status of `file` as it was listed, but of a new file some lines of which were put in the index since:
/// its changes are what is not there, not the whole file. A git process only where gitoxide can't read the
/// repository.
fn status_now<'a>(root: &str, file: &'a FileChange) -> AppResult<&'a str> {
    use crate::git::inproc;
    if file.status != "?" {
        return Ok(&file.status);
    }
    let read = inproc::enabled().then(|| inproc::is_tracked(root, &file.path));
    let tracked = match read {
        Some(Ok(tracked)) => tracked,
        _ => !git_exec_bytes(root, &["ls-files", "-z", "--", &only(&file.path)])?.is_empty(),
    };
    Ok(if tracked { "A" } else { "?" })
}

/// The changes of `file` its lines are staged, unstaged or discarded from, read again in the bytes of
/// the file: `source` is [`DiffSource::Unstaged`] or [`DiffSource::Staged`].
pub(super) fn diff_for_lines(
    root: &str,
    source: &DiffSource,
    file: &FileChange,
) -> AppResult<Vec<u8>> {
    let reading = Reading::FOR_LINES;
    crate::git::inproc::config_checked_once(|| {
        if let Some(old_path) = file.old_path.as_deref() {
            return renamed_file_diff_cli_bytes(root, source, old_path, file, reading);
        }
        let status = status_now(root, file)?;
        worktree_diff_bytes(root, source, &file.path, status, reading).map(|(diff, _)| diff)
    })
}

/// A file's diff as the window shows it.
#[derive(Debug, Clone, Default)]
pub struct ShownDiff {
    pub text: String,
    /// What git gave, when `text` is not it: the file is not UTF-8, or is read in another encoding.
    /// Only of a diff whose lines can be staged, unstaged or discarded, which are found in it.
    pub bytes: Option<std::sync::Arc<[u8]>>,
    /// The encoding it was read in, when one was asked for.
    pub read_in: Option<&'static str>,
    /// Read as UTF-8, it has bytes that are not: `text` shows U+FFFD for them.
    pub not_utf8: bool,
    /// Why no line nor hunk of it can be staged, unstaged or discarded.
    pub lines_off: Option<&'static str>,
}

impl ShownDiff {
    /// A diff between commits, whose lines are only read. A file may also hold U+FFFD itself: there it
    /// is taken for one that is not UTF-8, which only marks the encoding's list.
    pub fn only_read(text: String, read_in: Option<&'static str>) -> Self {
        Self {
            not_utf8: read_in.is_none() && text.contains(char::REPLACEMENT_CHARACTER),
            text,
            read_in,
            ..Default::default()
        }
    }
}

/// Why the lines of a diff are off: what they show is not a line of the file.
pub const LINES_CONVERTED: &str = "Single lines and hunks are off: this diff shows what the file's textconv program makes of it, not the file's own lines. Use Stage, Unstage or Discard of the whole file";
pub const LINES_SHIFTED: &str = "Single lines and hunks are off: read in this encoding, the lines are not the ones git sees in the file. Use Stage, Unstage or Discard of the whole file, or read the diff as UTF-8";
pub const LINES_OF_TWO_KINDS: &str = "Single lines and hunks are off: a file became a link, or a link a file, which is one change. Use Stage, Unstage or Discard of the whole file";

/// [`get_change_diff`], or with `encoding` [`get_change_diff_in_encoding`], with what staging,
/// unstaging or discarding its lines needs.
pub fn read_shown_diff(
    root: &str,
    source: &DiffSource,
    file: &FileChange,
    encoding: Option<&str>,
) -> AppResult<ShownDiff> {
    if !matches!(source, DiffSource::Staged | DiffSource::Unstaged) {
        let (text, read_in) = match encoding {
            Some(encoding) => get_change_diff_in_encoding(root, source, file, encoding)
                .map(|(text, name)| (text, Some(name)))?,
            None => (get_change_diff(root, source, file)?, None),
        };
        return Ok(ShownDiff::only_read(text, read_in));
    }
    crate::git::inproc::config_checked_once(|| {
        let reading = Reading::shown();
        let (bytes, by_git) = match file.old_path.as_deref() {
            Some(old) => (
                renamed_file_diff_cli_bytes(root, source, old, file, reading)?,
                true,
            ),
            None => {
                worktree_diff_bytes(root, source, &file.path, status_now(root, file)?, reading)?
            }
        };
        // Such a file is always git's to read: a named driver.
        let converted = by_git
            && !bytes.is_empty()
            // Of a file renamed, each name converts its own side.
            && std::iter::once(&file.path)
                .chain(&file.old_path)
                .any(|path| crate::git::inproc::shown_converted(root, path).unwrap_or(false));
        let two_kinds = by_git && super::picked_lines::sections(&bytes) > 1;
        let (text, read_in) = match encoding {
            Some(encoding) => {
                let (text, name) = crate::encoding::decode_diff(&bytes, encoding);
                (text, Some(name))
            }
            None => match String::from_utf8(bytes) {
                Ok(text) => {
                    return Ok(ShownDiff {
                        text,
                        lines_off: why_off(converted, two_kinds, false),
                        ..Default::default()
                    });
                }
                Err(error) => {
                    let bytes = error.into_bytes();
                    return Ok(ShownDiff {
                        text: String::from_utf8_lossy(&bytes).into_owned(),
                        bytes: Some(bytes.into()),
                        read_in: None,
                        not_utf8: true,
                        lines_off: why_off(converted, two_kinds, false),
                    });
                }
            },
        };
        let shifted = !super::picked_lines::same_lines(&bytes, &text);
        Ok(ShownDiff {
            bytes: (text.as_bytes() != &bytes[..]).then(|| bytes.into()),
            text,
            read_in,
            not_utf8: false,
            lines_off: why_off(converted, two_kinds, shifted),
        })
    })
}

fn why_off(converted: bool, two_kinds: bool, shifted: bool) -> Option<&'static str> {
    if converted {
        Some(LINES_CONVERTED)
    } else if two_kinds {
        Some(LINES_OF_TWO_KINDS)
    } else {
        shifted.then_some(LINES_SHIFTED)
    }
}

/// [`get_file_diff`] through `git diff`; tests compare both paths.
#[doc(hidden)]
pub fn get_file_diff_cli(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<String> {
    file_diff_cli_bytes(root, source, file_path, status, Reading::shown()).map(lossy_utf8)
}

/// `git diff` of a file as git printed it, in the file's own encoding.
fn file_diff_cli_bytes(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
    reading: Reading,
) -> AppResult<Vec<u8>> {
    let (context, textconv) = reading.flags();
    let pathspec = only(file_path);
    let mut args = vec![
        "diff",
        &context,
        "--no-color",
        "--no-ext-diff",
        "--submodule=short",
    ];
    args.extend(textconv);
    push_diff_revisions(&mut args, source);
    args.push("--");
    args.push(&pathspec);

    if status == "?" {
        // Two files, not a pathspec.
        let mut two_files = vec![
            "diff",
            &context,
            "--no-color",
            "--no-ext-diff",
            "--no-index",
        ];
        two_files.extend(textconv);
        two_files.extend(["--", "/dev/null", file_path]);
        let untracked_diff = git_exec_bytes(root, &two_files);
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
            || !matches!(commit_checked_out(root, "No diff"), Ok(None))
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
    let reading = Reading::shown();
    let bytes = match file.old_path.as_deref() {
        Some(old_path) => renamed_file_diff_cli_bytes(root, source, old_path, file, reading)?,
        None => file_diff_cli_bytes(root, source, &file.path, &file.status, reading)?,
    };
    Ok(crate::encoding::decode_diff(&bytes, encoding))
}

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

/// The diff of `file`, renamed or copied from `old_path`, as one change: `git diff -M` (`-C`)
/// limited to both names pairs them.
fn renamed_file_diff_cli(
    root: &str,
    source: &DiffSource,
    old_path: &str,
    file: &FileChange,
) -> AppResult<String> {
    renamed_file_diff_cli_bytes(root, source, old_path, file, Reading::shown()).map(lossy_utf8)
}

fn renamed_file_diff_cli_bytes(
    root: &str,
    source: &DiffSource,
    old_path: &str,
    file: &FileChange,
    reading: Reading,
) -> AppResult<Vec<u8>> {
    let (context, textconv) = reading.flags();
    let (old, new) = (only(old_path), only(&file.path));
    let copied = file.status.starts_with('C');
    let mut args = vec![
        "diff",
        &context,
        if copied { "-C" } else { "-M" },
        "--no-color",
        "--no-ext-diff",
        "--submodule=short",
    ];
    args.extend(textconv);
    push_diff_revisions(&mut args, source);
    args.extend(["--", &old, &new]);
    let diff = git_exec_bytes(root, &args)?;
    // git finds a copy of a file that changed too, whose own change comes with it.
    match copied {
        true => Ok(super::picked_lines::section_of_the_copy(&diff).to_vec()),
        false => Ok(diff),
    }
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
            "--",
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
    let (old, new) = (file.old_path.as_deref().map(only), only(&file.path));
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
    args.extend(old.as_deref());
    args.push(&new);
    git_exec(root, &args)
}

fn compare_files(root: &str, base: &str, target: &str) -> AppResult<Vec<FileChange>> {
    use crate::git::inproc_cache;
    if let Some(files) = inproc_cache::compare_files(root, base, target) {
        return Ok(files);
    }
    let mode = inproc_cache::read_mode();
    let output = git_exec(root, &["diff", "--name-status", "-z", base, target, "--"])?;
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
            renamed_file_diff_cli(root, &source, old_path, file)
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
            &only(path),
        ],
    )?;
    Ok(output)
}
