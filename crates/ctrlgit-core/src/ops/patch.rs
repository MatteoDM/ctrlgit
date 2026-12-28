//! Patches and archives exported and applied.

use super::held_files::HELD;
use super::picked_lines::is_commit_line;
use super::*;

/// Whether `diff` (one path's, as git or the in-process reader writes it) is the diff of a
/// gitlink: every section's header says mode `160000` (`index a..b 160000`, `new file mode
/// 160000`, `deleted file mode 160000`) and every changed line is a commit. A submodule's entry,
/// or an embedded repository's, declared in `.gitmodules` or not; not a type change between a
/// gitlink and a file, whose file part is text. Such a diff is a few hundred bytes: a longer one
/// is not looked into, so drawing a large diff costs nothing here.
pub fn is_gitlink_diff(diff: &str) -> bool {
    if diff.len() > 4096 {
        return false;
    }
    let mut sections = 0usize;
    let mut header_is_gitlink = false;
    let mut in_header = false;
    for line in diff.lines() {
        if line.starts_with("diff ") {
            if sections > 0 && !header_is_gitlink {
                return false;
            }
            sections += 1;
            header_is_gitlink = false;
            in_header = true;
        } else if in_header {
            if line.starts_with("@@") {
                in_header = false;
            } else if line.ends_with(" 160000") || line.contains(" mode 160000") {
                header_is_gitlink = true;
            }
        } else if let Some(rest) = line.strip_prefix(['+', '-', ' '])
            && !is_commit_line(rest)
        {
            return false;
        }
    }
    sections > 0 && header_is_gitlink
}

/// Options that make the patch git writes the same whatever the user's configuration: binary
/// changes included, no colors (`color.ui=always`), no external diff program or textconv
/// filter, the `a/` and `b/` prefixes `git apply` expects (not `diff.noprefix` or
/// `diff.mnemonicPrefix`), paths from the top of the repository (not `diff.relative`), a
/// submodule as the commit it points to (not `diff.submodule=log`, which nothing applies), and
/// three lines around each change (not `diff.context`: `git apply` refuses a patch with none).
pub(super) const PATCH_OPTIONS: [&str; 9] = [
    "-U3",
    "--binary",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "--no-relative",
    "--submodule=short",
];

/// What a commit is, which decides what its patch is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitPatchKind {
    /// One parent, or none: `git format-patch`, a mail `git am` commits again.
    Commit,
    /// A stash, which git saves as a merge of HEAD, the index and the untracked files: its
    /// changes against HEAD as `git stash show` gives them, untracked files included. A plain
    /// diff, applied to the working copy.
    Stash,
    /// A merge: its changes against its first parent, a plain diff. `git format-patch` skips
    /// merges, and wrote the commit before the merge instead.
    Merge,
}

/// `path`, relative to the repository's top folder when it isn't absolute: git runs there, the
/// app may not.
pub(super) fn in_repository(root: &str, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(root).join(path)
    }
}

/// The full hash of the commit `rev` names and its parents' (`git rev-list --no-walk --parents`).
fn commit_and_parents(root: &str, rev: &str) -> AppResult<(String, Vec<String>)> {
    let line = git_exec(root, &["rev-list", "--no-walk", "--parents", rev, "--"])?;
    let mut ids = line.split_whitespace().map(str::to_string);
    let hash = ids
        .next()
        .ok_or_else(|| AppError::General(format!("'{rev}' names no commit")))?;
    Ok((hash, ids.collect()))
}

/// The kind of a commit with these parents. A stash is a merge of two or three parents whose
/// second is the index `git stash` saved, `index on <branch>: …`.
fn patch_kind(root: &str, parents: &[String]) -> AppResult<CommitPatchKind> {
    if parents.len() < 2 {
        return Ok(CommitPatchKind::Commit);
    }
    if parents.len() <= 3 {
        // rev-list, not log: `log.showSignature` would add gpg's lines to the subject.
        let second = git_exec(root, &["rev-list", "--no-walk", "--format=%s", &parents[1]])?;
        if second
            .lines()
            .nth(1)
            .is_some_and(|subject| subject.starts_with("index on "))
        {
            return Ok(CommitPatchKind::Stash);
        }
    }
    Ok(CommitPatchKind::Merge)
}

/// What the commit `rev` names is, as [`export_commit_patch`] exports it.
pub fn commit_patch_kind(root: &str, rev: &str) -> AppResult<CommitPatchKind> {
    let rev = not_an_option(rev.trim(), "revision")?;
    let (_, parents) = commit_and_parents(root, rev)?;
    patch_kind(root, &parents)
}

/// `git format-patch` of one commit, with the options that keep it a patch whatever the
/// configuration (`format.coverLetter`, `format.attach`, [`PATCH_OPTIONS`]), and then `out`
/// (`--stdout`, or `-o <folder>`).
fn format_patch_args<'a>(hash: &'a str, out: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["format-patch", "-1", "--no-cover-letter", "--no-attach"];
    args.extend(PATCH_OPTIONS);
    args.extend(out);
    args.push(hash);
    args
}

/// Writes `patch` to `path`, creating its folder.
fn write_patch(path: &Path, patch: &[u8]) -> AppResult<PathBuf> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    crate::whole_files::export(path, patch)?;
    Ok(path.to_path_buf())
}

/// Exports a commit as a patch file, and says where it wrote it. A commit with one parent (or
/// none) is a mail of `git format-patch -1`, which `git am` commits again. A stash is a plain
/// diff of its changes against the commit it was made on, untracked files included (`git stash
/// show -p --include-untracked`); a merge, a plain diff against its first parent: both are
/// applied to the working copy (`git apply`). `git format-patch` skips merges, and exported the
/// commit before the stash or the merge instead.
///
/// If `output_path` is a folder, the file is written into it, else to that file. A relative
/// path is relative to the repository's top folder.
pub fn export_commit_patch(root: &str, rev: &str, output_path: &Path) -> AppResult<PathBuf> {
    let rev = not_an_option(rev.trim(), "revision")?;
    if rev.is_empty() {
        return Err(AppError::General(
            "Commit revision cannot be empty".to_string(),
        ));
    }
    let output_path = in_repository(root, output_path);
    let (hash, parents) = commit_and_parents(root, rev)?;
    let short = &hash[..hash.len().min(8)];
    let (patch, file_name) = match patch_kind(root, &parents)? {
        CommitPatchKind::Commit => {
            if output_path.is_dir() {
                return export_named_by_git(root, &hash, &output_path)?.ok_or_else(|| {
                    AppError::General(format!("git format-patch wrote no patch of {short}"))
                });
            }
            let patch = git_exec_bytes(root, &format_patch_args(&hash, &["--stdout"]))?;
            (patch, format!("{short}.patch"))
        }
        CommitPatchKind::Stash => {
            let mut args = vec!["stash", "show", "--patch", "--include-untracked"];
            args.extend(PATCH_OPTIONS);
            args.push(&hash);
            let patch = git_exec_bytes(root, &args).map_err(|error| {
                needs_newer_git(
                    root,
                    error,
                    "include-untracked",
                    "2.32",
                    "Exporting a stash with its untracked files",
                )
            })?;
            if patch.is_empty() {
                return Err(AppError::General(format!(
                    "The stash {short} changes nothing: there is no patch to write"
                )));
            }
            (patch, format!("stash-{short}.patch"))
        }
        CommitPatchKind::Merge => {
            let mut args = vec!["diff"];
            args.extend(PATCH_OPTIONS);
            args.extend([parents[0].as_str(), hash.as_str(), "--"]);
            let patch = git_exec_bytes(root, &args)?;
            if patch.is_empty() {
                return Err(AppError::General(format!(
                    "The merge {short} changes nothing against its first parent: there is no \
                     patch to write"
                )));
            }
            (patch, format!("{short}-merge.patch"))
        }
    };
    let target = if output_path.is_dir() {
        output_path.join(file_name)
    } else {
        output_path
    };
    write_patch(&target, &patch)
}

/// The patch of `hash` in `folder`, under the name `git format-patch -o` gives it: written by git in a
/// folder of its own there, as git empties a file of that name before it writes it. `None` when git
/// wrote none.
fn export_named_by_git(root: &str, hash: &str, folder: &Path) -> AppResult<Option<PathBuf>> {
    let own = folder.join(format!(".ctrlgit-patch-{}", std::process::id()));
    let written = (|| {
        std::fs::create_dir_all(&own)?;
        let out = own.to_string_lossy();
        let written = git_exec(root, &format_patch_args(hash, &["-o", &out]))?;
        let Some(name) = written
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .and_then(|line| Path::new(line).file_name())
        else {
            return Ok(None);
        };
        let target = folder.join(name);
        crate::whole_files::export(&target, &std::fs::read(own.join(name))?)?;
        Ok(Some(target))
    })();
    let _ = std::fs::remove_dir_all(&own);
    written
}

/// A copy of the index for a git command that may change it, deleted when dropped: the user's
/// index (what they staged) is never touched.
pub(super) struct ScratchIndex(pub(super) PathBuf);

impl ScratchIndex {
    /// The name of a new one, beside `index`: git makes it, empty.
    pub(super) fn empty(index: &Path) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("index.ctrlgit-merge-{}-{n}", std::process::id());
        Self(index.with_file_name(name))
    }

    /// A copy of `index`, beside it (git finds a split index's shared part there), or a new,
    /// empty index when there is none yet (a repository where nothing was ever staged).
    pub(super) fn copy_of(index: &Path) -> AppResult<Self> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("index.ctrlgit-patch-{}-{n}", std::process::id());
        let scratch = Self(index.with_file_name(name));
        match std::fs::copy(index, &scratch.0) {
            Ok(_) => Ok(scratch),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(scratch),
            Err(error) => Err(error.into()),
        }
    }
}

impl Drop for ScratchIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let mut lock = self.0.clone().into_os_string();
        lock.push(".lock");
        let _ = std::fs::remove_file(lock);
    }
}

/// Which uncommitted changes [`export_working_patch`] exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkingPatch {
    /// What is staged (`git diff --cached`).
    Staged,
    /// The changes to tracked files, staged or not, against HEAD (`git diff HEAD`).
    Tracked,
    /// The changes to tracked files and the untracked files (not the ignored ones) as new
    /// files, as `git stash --include-untracked` would save them.
    WithUntracked,
}

/// The untracked folders that are Git repositories of their own (`nested/`, as git lists
/// them): `git ls-files --others` lists such a folder, never what is inside, and a probe of its
/// `.git` says so for certain, as the refresh does. One git command and a probe per such folder.
fn untracked_nested_repositories(root: &str) -> AppResult<Vec<String>> {
    let listed = git_exec_bytes(root, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    Ok(listed
        .split(|byte| *byte == 0)
        .filter(|path| path.ends_with(b"/"))
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .filter(|path| std::fs::symlink_metadata(Path::new(root).join(path).join(".git")).is_ok())
        .collect())
}

/// The working tree's changes against HEAD as a patch, with `untracked` the untracked files
/// (not the ignored ones) as new files: they are marked intent-to-add (`git add -N`) in a copy
/// of the index, so that `git diff HEAD` shows them and nothing the user staged changes.
/// `output`, the patch being written, is left out when it is in the working tree. So are the
/// nested repositories (code review 2026-11-25, M8): `git add` would record one as a gitlink no
/// `git apply` uses, and refuses one with no commit, failing the whole export; `git stash -u`
/// leaves them out too ("Ignoring path …"). Returns the patch and the repositories left out.
fn working_tree_patch(
    root: &str,
    untracked: bool,
    output: &Path,
) -> AppResult<(Vec<u8>, Vec<String>)> {
    let diff_against = |base: &str, env: &[(&str, &str)]| {
        let mut args = vec!["diff"];
        args.extend(PATCH_OPTIONS);
        args.extend([base, "--"]);
        crate::git::exec::git_exec_bytes_env(root, &args, env)
    };
    let diff = |env: &[(&str, &str)]| match diff_against("HEAD", env) {
        Ok(patch) => Ok(patch),
        // No commit yet: everything is new, against the empty tree (its id differs in a SHA-256
        // repository).
        Err(error) if commit_checked_out(root, "Nothing was exported")?.is_none() => {
            let empty_tree = git_exec_stdin(root, &["hash-object", "-t", "tree", "--stdin"], "")
                .map_err(|_| error)?;
            diff_against(empty_tree.trim(), env)
        }
        Err(error) => Err(error),
    };
    if !untracked {
        return Ok((diff(&[])?, Vec::new()));
    }

    let index = git_exec(root, &["rev-parse", "--git-path", "index"])?;
    let scratch = ScratchIndex::copy_of(&in_repository(root, Path::new(index.trim())))?;
    let scratch_path = scratch.0.to_string_lossy().to_string();
    let env = [("GIT_INDEX_FILE", scratch_path.as_str())];

    let exclude = output
        .strip_prefix(root)
        .ok()
        .map(|inside| {
            format!(
                ":(exclude,literal){}",
                inside.to_string_lossy().replace('\\', "/")
            )
        })
        .filter(|pathspec| !pathspec.ends_with(')'));
    let nested = untracked_nested_repositories(root)?;
    let left_out: Vec<String> = nested
        .iter()
        .map(|path| format!(":(exclude,literal){}", path.trim_end_matches('/')))
        .collect();
    let mut add = vec!["add", "--intent-to-add", "--", "."];
    add.extend(exclude.as_deref());
    add.extend(left_out.iter().map(String::as_str));
    git_exec_env(root, &add, &env)?;
    Ok((diff(&env)?, nested))
}

/// Exports the uncommitted changes `which` names as a plain patch (`git apply` applies it), and
/// says where it wrote it. Nothing to export is an error, not an empty file. A relative
/// `output_path` is relative to the repository's top folder; a folder gets `staged.patch` or
/// `working.patch`.
pub fn export_working_patch(
    root: &str,
    which: WorkingPatch,
    output_path: &Path,
) -> AppResult<PathBuf> {
    let mut output_path = in_repository(root, output_path);
    if output_path.is_dir() {
        output_path.push(match which {
            WorkingPatch::Staged => "staged.patch",
            WorkingPatch::Tracked | WorkingPatch::WithUntracked => "working.patch",
        });
    }
    let (patch, nested) = match which {
        WorkingPatch::Staged => {
            let mut args = vec!["diff", "--cached"];
            args.extend(PATCH_OPTIONS);
            args.push("--");
            (git_exec_bytes(root, &args)?, Vec::new())
        }
        WorkingPatch::Tracked => working_tree_patch(root, false, &output_path)?,
        WorkingPatch::WithUntracked => working_tree_patch(root, true, &output_path)?,
    };
    if patch.is_empty() && !nested.is_empty() {
        return Err(AppError::General(format!(
            "There is no change to export: the only untracked {} {}, left out as a \
             Git repository of its own",
            if nested.len() == 1 {
                "folder is"
            } else {
                "folders are"
            },
            nested.join(", ")
        )));
    }
    if patch.is_empty() {
        return Err(AppError::General(
            match which {
                WorkingPatch::Staged => "Nothing is staged: there is no change to export",
                WorkingPatch::Tracked => {
                    "No tracked file changed: there is no change to export (untracked files \
                     were left out)"
                }
                WorkingPatch::WithUntracked => {
                    "The working tree is clean: there is no change to export"
                }
            }
            .to_string(),
        ));
    }
    write_patch(&output_path, &patch)
}

/// The files of the patch at `patch` that has their Git LFS pointer in place of their content, which
/// whoever keeps it as a copy of their work would not have.
pub fn lfs_files_in_patch(patch: &Path) -> Vec<String> {
    const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/";
    let patch = std::fs::read(patch).unwrap_or_default();
    if !patch.windows(POINTER.len()).any(|there| there == POINTER) {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&patch);
    let mut starts: Vec<usize> = text
        .match_indices("diff --git ")
        .map(|(at, _)| at)
        .collect();
    starts.retain(|at| *at == 0 || text.as_bytes()[at - 1] == b'\n');
    starts.push(text.len());
    let name = |file: &str| {
        let header = file.lines().take_while(|line| !line.starts_with("@@"));
        // The new name last: of a deleted file, the old one.
        header
            .filter_map(|line| line.strip_prefix("--- ").or(line.strip_prefix("+++ ")))
            .filter_map(|name| {
                let name = super::sparse::c_unquoted(name.trim_end_matches('\t'));
                let name = name.strip_prefix("a/").or(name.strip_prefix("b/"))?;
                Some(name.to_string())
            })
            .last()
    };
    let files = starts.windows(2).map(|ends| &text[ends[0]..ends[1]]);
    files
        .filter(|file| crate::hex_diff::is_lfs_pointer_diff(file))
        .filter_map(name)
        .collect()
}

/// How a patch file is applied: the choices of the Apply Patch dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PatchApply {
    /// As a commit, with its author and message (`git am`), not to the working copy.
    pub as_commit: bool,
    /// When the patch doesn't apply as it is, merge it with the versions it was made from
    /// (`--3way`).
    pub three_way: bool,
    /// Stage what is applied to the working copy too (`git apply --index`).
    pub index: bool,
}

/// Refuses, before git does, a plain diff applied as a commit: it has no author or message for
/// `git am`, which would only say "Patch format detection failed".
fn refuse_plain_diff_as_commit(patch: &Path) -> AppResult<()> {
    use std::io::Read;
    let mut head = Vec::with_capacity(1024);
    std::fs::File::open(patch)
        .and_then(|file| file.take(1024).read_to_end(&mut head))
        .map_err(|error| {
            AppError::General(format!(
                "Cannot read the patch file {}: {error}",
                patch.display()
            ))
        })?;
    let head = String::from_utf8_lossy(&head);
    let first = head.lines().find(|line| !line.trim().is_empty());
    let plain = first.is_some_and(|line| {
        ["diff ", "--- ", "Index: ", "@@ "]
            .iter()
            .any(|start| line.starts_with(start))
    });
    if plain {
        return Err(AppError::General(
            "This patch has no author or commit message: it is a plain diff (git diff, a stash or \
             the working changes exported), not a commit exported with git format-patch. Apply \
             it to the working tree instead."
                .to_string(),
        ));
    }
    Ok(())
}

/// Refuses, before git does, `git am` with changes staged: it dies with "Dirty index", and
/// leaves an am in progress behind it (`.git/rebase-apply`) for the user to abort.
fn refuse_staged_changes_for_am(root: &str) -> AppResult<()> {
    let staged = git_exec(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-ext-diff",
            "--no-relative",
        ],
    )?;
    let staged: Vec<&str> = staged.lines().filter(|line| !line.is_empty()).collect();
    if staged.is_empty() {
        return Ok(());
    }
    let shown = staged
        .iter()
        .take(3)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    let more = if staged.len() > 3 {
        format!(" and {} more", staged.len() - 3)
    } else {
        String::new()
    };
    Err(AppError::General(format!(
        "Staged changes stop git am ({shown}{more}): commit, unstage or stash them, then apply \
         the patch as a commit."
    )))
}

/// Refuses, before git does, `git am` of a patch that changes a file with changes of the user's: git
/// applies none of it ("does not match index") and leaves the am in progress, whose *Continue* then
/// commits whatever is staged as the patch, with its author. Two git processes.
fn refuse_changed_files_for_am(root: &str, patch: &Path) -> AppResult<()> {
    let patch = patch.to_string_lossy();
    // A patch git cannot read is refused by the am, in its words.
    let Ok(listed) = git_exec(root, &["apply", "--numstat", "-z", "--", &patch]) else {
        return Ok(());
    };
    // `<added>\t<deleted>\t<path>`; of a rename git gives the new name alone.
    let touched: std::collections::HashSet<&str> = listed
        .split('\0')
        .filter_map(|line| line.splitn(3, '\t').nth(2))
        .collect();
    let changed = git_exec(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-ext-diff",
            "--no-relative",
            "--ignore-submodules=all",
        ],
    )?;
    let changed: Vec<String> = super::index::nul_separated(&changed)
        .into_iter()
        .filter(|path| touched.contains(path.as_str()))
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let names: Vec<&String> = changed.iter().collect();
    let (has, them) = match changed.len() {
        1 => ("has", "it"),
        _ => ("have", "them"),
    };
    Err(AppError::Refused(format!(
        "Nothing was applied: {} {has} changes of yours that are not committed, and the patch \
         changes {them} too. Commit, stash or discard {them}, then apply the patch as a commit.",
        super::working_tree_guard::quoted_names(&names)
    )))
}

/// Where a patch is checked as already applied: the files of the working tree, those and the
/// index (*Stage changes into index*), or the index alone, which is HEAD for a patch applied as
/// a commit (staged changes are refused before `git am`).
#[derive(Clone, Copy)]
enum AppliedIn {
    WorkingTree,
    WorkingTreeAndIndex,
    Index,
}

/// Whether `patch`'s changes are all already where it would be applied: it applies in reverse
/// there (`git apply --reverse --check`, with `--index` or `--cached` as the apply works), as
/// `git am --3way` finds a patch already applied. One git command, only after the patch did not
/// apply as it is.
fn already_applied_in(root: &str, patch: &str, place: AppliedIn) -> bool {
    let mut args = vec!["-c", HELD, "apply", "--reverse", "--check"];
    match place {
        AppliedIn::WorkingTree => {}
        AppliedIn::WorkingTreeAndIndex => args.push("--index"),
        AppliedIn::Index => args.push("--cached"),
    }
    args.push(patch);
    git_exec(root, &args).is_ok()
}

/// What a 3-way application that leaves conflicts writes.
fn left_conflicts(said: &str) -> bool {
    said.contains("with conflicts")
}

/// The refusal of `git apply --3way` (`three_way`) after the patch did not apply as it is
/// (`direct`): why it did not apply, and what to do when git would not even try the merge.
fn three_way_refusal(direct: AppError, three_way: AppError) -> AppError {
    let said = three_way.to_string();
    if said.contains("does not match index") {
        // The 3-way merge works in the index: a file with changes not staged stops it.
        return AppError::GitError(format!(
            "{direct}\n{said}\nThe 3-way merge was not tried: it needs the files the patch \
             changes without unstaged changes. Stage or stash them, then apply the patch again."
        ));
    }
    AppError::GitError(said)
}

/// Refuses the 3-way merge of a patch that writes where a file is that git does not track: it would write over
/// it, and say that it applied, where the patch renames another one there (PICKAPPLY-4 of the search for lost
/// work), also when the user renamed it by hand first. A file git tracks is merged. One `git ls-files`, only
/// with a file there.
fn refuse_over_an_untracked_file(root: &str, patch: &Path) -> AppResult<()> {
    let there: Vec<String> = crate::over_repositories::written_by_a_patch(&std::fs::read(patch)?)
        .into_iter()
        .filter(|path| std::fs::symlink_metadata(Path::new(root).join(path)).is_ok())
        .collect();
    let mut tracked = std::collections::HashSet::new();
    for batch in super::index::command_line_batches(&super::index::literal_pathspecs(&there)) {
        let mut args = vec!["ls-files", "-z", "--"];
        args.extend(batch.iter().map(String::as_str));
        tracked.extend(super::index::nul_separated(&git_exec(root, &args)?));
    }
    let untracked: Vec<&String> = there
        .iter()
        .filter(|path| !tracked.contains(*path))
        .collect();
    if untracked.is_empty() {
        return Ok(());
    }
    let (is, it) = match untracked.len() {
        1 => ("is", "it"),
        _ => ("are", "them"),
    };
    Err(AppError::Refused(format!(
        "Nothing was applied: {} {is} there and not tracked, and the patch writes a file in its place. \
         Move {it} away, or commit {it}, then apply the patch again.",
        super::working_tree_guard::quoted_names(&untracked)
    )))
}

/// What git says of the files the patch touches, or writes, that have changes not staged: the 3-way merge
/// refuses over them, but over the one it renames another to, whose changes it takes away while it says that it
/// applied. One `git diff-files`, and the files marked *Assume Unchanged* or *Skip Worktree*.
fn changes_the_merge_would_take(root: &str, patch: &Path) -> AppResult<Option<AppError>> {
    let touched: Vec<String> = super::held_files::paths_of(&std::fs::read(patch)?)
        .iter()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect();
    let mut changed = changed_on_disk(root, &touched, "AMT")?;
    // Those marked, which git compares too as it applies.
    let (assumed, skipped) = super::working_tree_guard::locally_marked_files(root)?;
    if touched
        .iter()
        .any(|path| assumed.contains(path) || skipped.contains(path))
    {
        let marked = super::working_tree_guard::marked_with_changes_on_disk(root)?;
        changed.extend(marked.into_iter().filter(|path| touched.contains(path)));
    }
    if changed.is_empty() {
        return Ok(None);
    }
    let said: Vec<String> = changed
        .iter()
        .map(|path| format!("error: {path}: does not match index"))
        .collect();
    Ok(Some(AppError::GitError(said.join("\n"))))
}

/// Of `paths`, those `git diff-files` lists with one of the letters `kinds`.
fn changed_on_disk(root: &str, paths: &[String], kinds: &str) -> AppResult<Vec<String>> {
    let kinds = format!("--diff-filter={kinds}");
    let mut changed = Vec::new();
    for batch in super::index::command_line_batches(&super::index::literal_pathspecs(paths)) {
        // The files held for the apply have another ctime: no change (`held_files`).
        let mut args = vec!["-c", HELD, "diff-files", "--name-only", "-z", &kinds, "--"];
        args.extend(batch.iter().map(String::as_str));
        changed.extend(super::index::nul_separated(&git_exec(root, &args)?));
    }
    Ok(changed)
}

/// Checks whether a patch applies, changing nothing, as [`apply_patch`] or [`am_patch`] would
/// apply it with these choices, and says how: as it is, or with a 3-way merge. A patch that
/// would leave conflicts, or not apply, is an error saying why. git's exit status decides:
/// warnings it prints (trailing whitespace) don't stop a patch.
pub fn check_patch(root: &str, patch_path: &Path, how: PatchApply) -> AppResult<String> {
    let patch = in_repository(root, patch_path);
    if how.as_commit {
        refuse_during_an_operation(root, "apply the patch")?;
        refuse_plain_diff_as_commit(&patch)?;
        refuse_staged_changes_for_am(root)?;
        refuse_changed_files_for_am(root, &patch)?;
    }
    let patch_str = patch.to_string_lossy();
    // `git am` applies through the index: a changed file it touches stops it.
    let mut args = vec!["-c", HELD, "apply", "--check"];
    let mut deleted = false;
    if how.index || how.as_commit {
        // `--index` puts back a file deleted by hand as it looks: the index alone then, as the apply too
        // starts by putting it back.
        let touched: Vec<String> = super::held_files::paths_of(&std::fs::read(&patch)?)
            .iter()
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .collect();
        deleted = !changed_on_disk(root, &touched, "D")?.is_empty();
        args.push(if deleted { "--cached" } else { "--index" });
    }
    args.push(&patch_str);
    let direct = match git_exec(root, &args) {
        Ok(_) if deleted => {
            // The index alone does not say what stops the apply on disk.
            refuse_over_an_untracked_file(root, &patch)?;
            return match changes_the_merge_would_take(root, &patch)? {
                Some(changed) => Err(changed),
                None => Ok("The patch applies cleanly.".to_string()),
            };
        }
        Ok(_) => return Ok("The patch applies cleanly.".to_string()),
        Err(error) => error,
    };
    let place = if how.as_commit || deleted {
        AppliedIn::Index
    } else if how.index {
        AppliedIn::WorkingTreeAndIndex
    } else {
        AppliedIn::WorkingTree
    };
    if already_applied_in(root, &patch_str, place) {
        if how.as_commit {
            if !how.three_way {
                return Err(AppError::GitError(format!(
                    "{direct}\nThe branch already has the patch's changes (it applies in \
                     reverse): git am stops on it without the 3-way fallback, which skips it."
                )));
            }
            // `git am --3way` skips each patch whose own 3-way merge comes out as the branch
            // (`am_patch`): not one whose versions the repository lacks, nor a series whose
            // first patch conflicts with what the later ones made (counter-review of M6). Said
            // only when that merge goes through; else as below.
            if matches!(
                crate::git::exec::git_exec_with_stderr(
                    root,
                    &["apply", "--check", "--3way", "--cached", &patch_str],
                ),
                Ok((stdout, stderr)) if !left_conflicts(&stdout) && !left_conflicts(&stderr)
            ) {
                return Ok(
                    "Nothing to commit: the branch already has the patch's changes (it applies \
                     in reverse; git am skips it)."
                        .to_string(),
                );
            }
        } else {
            return Ok(
                "Nothing to apply: the files already have the patch's changes (it applies in \
                 reverse)."
                    .to_string(),
            );
        }
    }
    if !how.three_way {
        return Err(direct);
    }
    refuse_over_an_untracked_file(root, &patch)?;
    if let Some(changed) = changes_the_merge_would_take(root, &patch)? {
        return Err(three_way_refusal(direct, changed));
    }
    // In the index alone: `git apply --check --3way` puts back on disk a file deleted or renamed by hand
    // (PICKAPPLY-X1 of the search for lost work). What it says of the files first was read apart.
    let args = [
        "-c", HELD, "apply", "--check", "--3way", "--cached", &patch_str,
    ];
    match crate::git::exec::git_exec_with_stderr(root, &args) {
        Ok((stdout, stderr)) if left_conflicts(&stdout) || left_conflicts(&stderr) => {
            Err(AppError::GitError(format!(
                "The patch applies only with conflicts to resolve:\n{}",
                stderr.trim()
            )))
        }
        Ok(_) if how.index || how.as_commit => {
            Ok("The patch applies with a 3-way merge.".to_string())
        }
        Ok(_) => Ok(
            "The patch applies with a 3-way merge, which stages it: the merge works in the index."
                .to_string(),
        ),
        Err(error) => Err(three_way_refusal(direct, error)),
    }
}

/// What git said about a patch it applied: its output, or `done` when it said nothing.
fn patch_outcome(stdout: &str, stderr: &str, done: String) -> String {
    let said: Vec<&str> = [stdout.trim(), stderr.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if said.is_empty() {
        done
    } else {
        said.join("\n")
    }
}

/// Applies a patch to the working copy, or (`index`) to the index too (`git apply [--index]`).
/// With `three_way`, a patch that doesn't apply as it is is merged with the versions it was made
/// from (`git apply --3way`), as git 2.32 and newer do: tried first, the 3-way merge would
/// refuse every file with changes not staged, and stage the patch even without `index`. A merge
/// that leaves conflicts is applied, and says so: the conflicts are in the working tree to
/// resolve.
pub fn apply_patch(
    root: &str,
    patch_path: &Path,
    three_way: bool,
    index: bool,
) -> AppResult<String> {
    let patch = in_repository(root, patch_path);
    let patch_str = patch.to_string_lossy();
    let done = format!("Patch applied from {}", patch.display());
    let mut args = vec!["-c", HELD, "apply"];
    if index {
        args.push("--index");
    }
    args.push(&patch_str);
    // The files it touches, held: git deletes them all before it writes the first one.
    const NOTHING_DONE: &str = "Nothing was applied";
    let text = std::fs::read(&patch).unwrap_or_default();
    let paths = super::held_files::paths_of(&text);
    let mut held = super::held_files::hold(root, &paths, NOTHING_DONE)?;
    let direct = match super::held_files::applying(&mut held, NOTHING_DONE, || {
        crate::git::exec::git_exec_with_stderr(root, &args)
    }) {
        Ok((stdout, stderr)) => return Ok(patch_outcome(&stdout, &stderr, done)),
        // It applies: what stopped it is a file it could not write, and would stop the merge too.
        Err(failed) if failed.had_begun => return Err(failed.error),
        Err(failed) => failed.error,
    };
    // `--3way` would say "Applied patch to 'x' cleanly." and change nothing (code review
    // 2026-11-26, M6).
    let place = if index {
        AppliedIn::WorkingTreeAndIndex
    } else {
        AppliedIn::WorkingTree
    };
    if already_applied_in(root, &patch_str, place) {
        return Ok(format!(
            "Nothing was applied from {}: the files already have its changes (it applies in \
             reverse)",
            patch.display()
        ));
    }
    if !three_way {
        return Err(direct);
    }
    refuse_over_an_untracked_file(root, &patch)?;
    if let Some(changed) = changes_the_merge_would_take(root, &patch)? {
        return Err(three_way_refusal(direct, changed));
    }
    // `--3way` reports "Applied patch to 'x' cleanly." on stderr: only the exit status fails.
    // The 3-way merge works in the index: what it applies is staged, `index` or not.
    let staged = if index {
        ""
    } else {
        "\nIt is staged: the 3-way merge works in the index."
    };
    // The files in conflict before: a conflict git reports is one of this patch only when it is
    // new (git refuses a patch on a path already in conflict, "does not exist in index").
    // A read that failed clears nothing, as in `stash.rs` (the release review of 0.30.1, minor
    // 8).
    let unmerged_read = unmerged_paths(root);
    let forget = super::conflict::may_forget_old_resolutions(
        root,
        unmerged_read.as_ref().is_ok_and(|paths| paths.is_empty()),
    );
    let unmerged_before = unmerged_read.unwrap_or_default();
    let args = ["-c", HELD, "apply", "--3way", &patch_str];
    match crate::git::exec::git_exec_with_stderr(root, &args) {
        Ok((stdout, stderr)) => {
            held.keep_permissions();
            if forget {
                super::conflict::forget_old_resolutions(root);
            }
            Ok(format!("{}{staged}", patch_outcome(&stdout, &stderr, done)))
        }
        Err(error)
            if applied_with_conflicts(root, &patch_str, &git_message(&error), &unmerged_before) =>
        {
            held.keep_permissions();
            if forget {
                super::conflict::forget_old_resolutions(root);
            }
            let staged = if index {
                ""
            } else {
                " What merged cleanly is staged: the 3-way merge works in the index."
            };
            Ok(format!(
                "{}\nResolve the conflicts, then stage the files.{staged}",
                git_message(&error).trim()
            ))
        }
        Err(error) => Err(
            match super::held_files::applying(&mut held, NOTHING_DONE, || Err::<(), _>(error)) {
                Err(failed) if !failed.had_begun => three_way_refusal(direct, failed.error),
                Err(failed) => failed.error,
                Ok(()) => direct,
            },
        ),
    }
}

/// The paths with unmerged entries in the index (`git ls-files -u`), as git writes them.
pub(super) fn unmerged_paths(root: &str) -> AppResult<std::collections::HashSet<Vec<u8>>> {
    let unmerged = git_exec_bytes(root, &["ls-files", "-u", "-z"])?;
    // `<mode> <object> <stage>\t<path>\0`
    Ok(unmerged
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let tab = entry.iter().position(|byte| *byte == b'\t')?;
            Some(entry[tab + 1..].to_vec())
        })
        .collect())
}

/// Whether a `git apply --3way` that failed (`said`, its message) applied the patch, leaving
/// conflicts. git writes "Applied patch to 'x' with conflicts." while it checks each file, and
/// still applies nothing when another file stops it ("does not match index", "patch does not
/// apply", "does not exist in index"): only unmerged entries the apply left on the patch's
/// paths, not there before (`unmerged_before`), say it applied (code review 2026-11-25, A9).
/// Two git commands, only after such a failure.
fn applied_with_conflicts(
    root: &str,
    patch: &str,
    said: &str,
    unmerged_before: &std::collections::HashSet<Vec<u8>>,
) -> bool {
    if !left_conflicts(said)
        || said.contains("does not match index")
        || said.contains("patch does not apply")
    {
        return false;
    }
    let Ok(touched) = git_exec_bytes(root, &["apply", "--numstat", "-z", patch]) else {
        return false;
    };
    // `<added>\t<deleted>\t<path>\0`, the path as it is (a tab in it too), one name for a
    // rename or a copy as well.
    let touched: std::collections::HashSet<&[u8]> = touched
        .split(|byte| *byte == 0)
        .filter_map(|record| record.splitn(3, |byte| *byte == b'\t').nth(2))
        .filter(|path| !path.is_empty())
        .collect();
    let Ok(unmerged) = unmerged_paths(root) else {
        return false;
    };
    unmerged
        .iter()
        .any(|path| touched.contains(path.as_slice()) && !unmerged_before.contains(path))
}

/// Applies a mailbox/format-patch patch as a commit (`git am [--3way] <patch>`). A plain diff,
/// which has no author or message, and staged changes, which git refuses after starting the am,
/// are refused before git runs. A patch whose changes the branch already has is skipped by the
/// 3-way merge, git exiting 0 ("No changes -- Patch already applied."): said as nothing
/// committed, not as git's "Applying: …" (plan after review 2026-11-25, phase 7).
pub fn am_patch(root: &str, patch_path: &Path, three_way: bool) -> AppResult<String> {
    let patch = in_repository(root, patch_path);
    refuse_during_an_operation(root, "apply the patch")?;
    refuse_plain_diff_as_commit(&patch)?;
    refuse_staged_changes_for_am(root)?;
    refuse_changed_files_for_am(root, &patch)?;
    let mut args = vec!["am".to_string()];
    if three_way {
        args.push("--3way".to_string());
    }
    args.push(patch.to_string_lossy().to_string());
    let (stdout, stderr) = crate::git::exec::git_exec_with_stderr(root, &args)?;
    if let Some(said) = already_applied(&stdout, &patch) {
        return Ok(said);
    }
    Ok(patch_outcome(
        &stdout,
        &stderr,
        format!("Patch committed from {}", patch.display()),
    ))
}

/// What a `git am` that skipped patches whose changes were already there says, from its output
/// (`LC_MESSAGES=C`): an `Applying: <subject>` line for each patch, and `No changes -- Patch
/// already applied.` after each one skipped. `None` when none was skipped.
fn already_applied(stdout: &str, patch: &Path) -> Option<String> {
    let tried = stdout
        .lines()
        .filter(|line| line.starts_with("Applying: "))
        .count();
    let skipped = stdout
        .lines()
        .filter(|line| line.trim() == "No changes -- Patch already applied.")
        .count();
    if skipped == 0 {
        return None;
    }
    let from = patch.display();
    Some(if skipped >= tried {
        let its = if skipped == 1 {
            "the patch's changes are"
        } else {
            "the changes of its patches are"
        };
        format!(
            "Nothing was committed from {from}: {its} already in this branch (git: No changes \
             -- Patch already applied)"
        )
    } else {
        let others = if skipped == 1 {
            "the other one was".to_string()
        } else {
            format!("the other {skipped} were")
        };
        format!(
            "Committed {} of the {tried} patches from {from}: {others} already in this branch \
             (git: No changes -- Patch already applied)",
            tried - skipped
        )
    })
}

/// Exports a repository commit or tree-ish as a compressed archive (`git archive`).
/// Supports `.zip`, `.tar.gz`, `.tgz`, `.tar`. A relative `output_path` is under the repository
/// at `root`; the path written is returned.
pub fn export_archive(
    root: &str,
    tree_ish: &str,
    output_path: &Path,
    prefix: Option<&str>,
) -> AppResult<PathBuf> {
    let tree_ish = not_an_option(tree_ish.trim(), "revision")?;
    if tree_ish.is_empty() {
        return Err(AppError::General(
            "Tree-ish revision cannot be empty".to_string(),
        ));
    }
    // Relative to the repository's top folder, as git reads `--output` there and as a patch's
    // destination is (M1, plan 0.34 phase 2): never where CtrlGit was started.
    let output_path = in_repository(root, output_path);
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let out_str = output_path.to_string_lossy();
    let fmt = if out_str.ends_with(".tar.gz") || out_str.ends_with(".tgz") {
        "tar.gz"
    } else if out_str.ends_with(".tar") {
        "tar"
    } else {
        "zip"
    };

    let mut args = vec!["archive".to_string(), format!("--format={fmt}")];
    if let Some(pfx) = prefix {
        let p = pfx.trim();
        if !p.is_empty() {
            let normalized = if p.ends_with("/") {
                p.to_string()
            } else {
                format!("{p}/")
            };
            args.push(format!("--prefix={normalized}"));
        }
    }
    // A branch is the branch, not a tag of its name, which `git archive b` takes first.
    args.push(super::named_revision(root, tree_ish));

    // git empties the file it is given before it looks at the revision (EDITOR-5).
    crate::whole_files::export_with(&output_path, |beside| {
        args.insert(1, format!("--output={}", beside.to_string_lossy()));
        git_exec(root, &args).map(|_| ())
    })?;
    Ok(output_path)
}
