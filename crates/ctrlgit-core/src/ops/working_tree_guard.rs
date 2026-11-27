//! The one place that throws away or rewrites files of the working tree: every `git clean`,
//! every `git restore` and `git checkout -- <paths>` of a discard or a restore, the stash that
//! cleans the untracked files (the checkout's autostash) and the moves to the bin go through here
//! (code review 2026-11-26, section 12, step 1 of the restructuring; decided by Matteo on
//! 2026-11-27). Each protection used to live in the action that needed it, and every review found
//! the action that skipped one; here a [`Guard`] reads once what the action must keep and every
//! command it runs gets the arguments that keep it:
//!
//! - the repositories `git clean -fd` deletes although CtrlGit never deletes a repository
//!   (decided by Matteo on 2026-11-26 and 2026-11-27): a folder whose `.git` git does not open
//!   (a broken or half-copied clone, a worktree whose record was pruned) and a bare repository
//!   (a local remote): kept out of the clean (`-e`, [`clean_batches`]) and of the bin, and named
//!   ([`KeptRepository`]); the valid ones `clean` keeps by itself are named after it
//!   ([`repositories_left`]);
//! - the files marked *Assume Unchanged*: `git diff` and `git status` never list them, but
//!   `restore` and `checkout` of a folder or of `.` overwrite them (code review 2026-11-26, C4):
//!   left out of those commands (`:(exclude,literal)`, [`Guard::restore`]);
//! - the ignored files, which `git clean` keeps: never in the bin, and the walk for repositories
//!   does not go into an ignored folder (B2);
//! - the submodules, never recursed into (`--no-recurse-submodules`).
//!
//! A test (`tests/working_tree_rewrites.rs`) reads the sources of the crate and fails when one of
//! these commands is written anywhere else, but in the exceptions it lists with their reasons.

use super::index::{
    command_line_batches, command_line_budget, git_exec_paths, git_exec_pathspecs,
    literal_pathspecs, nul_separated, refuse_names_not_utf8,
};
use super::*;
use std::collections::{BTreeSet, HashSet};

/// Given to every `restore` and `checkout` that discards or restores: with `submodule.recurse=true`
/// git would force each submodule back to the commit recorded (`read-tree --reset` inside it),
/// throwing away the uncommitted work there with nothing in the bin. A submodule at another
/// commit is moved back by `put_back_discarded_submodules_in`, only when that costs none of its work.
pub(crate) const NO_RECURSE_SUBMODULES: &str = "--no-recurse-submodules";

/// A folder holding a repository that `git clean -fd` would delete with all its history, kept
/// out of the clean and of the bin, and named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeptRepository {
    /// From the top of the working tree, ending in `/`.
    pub path: String,
    /// A bare repository (no `.git`: the folder is the Git directory), not a broken one.
    pub bare: bool,
}

/// How a [`Guard`] rewrites tracked files.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Restore<'a> {
    /// `git restore --worktree`: back to the index, which stays as it is.
    Worktree,
    /// [`Restore::Worktree`] with `--ignore-unmerged`: a file in conflict stays as it is.
    WorktreeKeepingConflicts,
    /// `git restore --source=<rev> --staged --worktree`: back to a revision, in the index too.
    From(&'a str),
    /// `git checkout -- <paths>`: the working tree as the index has it (after a `reset`).
    CheckoutIndex,
}

impl Restore<'_> {
    fn command(self) -> Vec<String> {
        let mut command = match self {
            Restore::Worktree => vec!["restore", NO_RECURSE_SUBMODULES, "--worktree"],
            Restore::WorktreeKeepingConflicts => vec![
                "restore",
                NO_RECURSE_SUBMODULES,
                "--worktree",
                "--ignore-unmerged",
            ],
            Restore::From(_) => vec!["restore", NO_RECURSE_SUBMODULES],
            Restore::CheckoutIndex => vec!["checkout", NO_RECURSE_SUBMODULES],
        }
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
        if let Restore::From(rev) = self {
            command.extend([
                format!("--source={rev}"),
                "--staged".into(),
                "--worktree".into(),
            ]);
        }
        command
    }
}

/// How a [`Guard`] deletes untracked files.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Clean {
    /// `git clean -fd`: files and folders, the ignored ones and the repositories kept.
    Untracked,
    /// `git clean -f`: the files named, no folder.
    Files,
    /// `git clean -f -x`: the files named, an ignored one too (one added with `git add -f`).
    FilesEvenIgnored,
}

impl Clean {
    fn command(self) -> &'static [&'static str] {
        match self {
            Clean::Untracked => &["clean", "-fd"],
            Clean::Files => &["clean", "-f"],
            Clean::FilesEvenIgnored => &["clean", "-f", "-x"],
        }
    }
}

/// What one discard, restore or put back keeps, read once, and the commands that keep it. Made
/// for one action and dropped with it.
pub(crate) struct Guard<'r> {
    root: &'r str,
    /// The repositories `git clean` would delete ([`Guard::keep_repositories_under`]).
    kept: Vec<KeptRepository>,
    /// The files marked *Assume Unchanged*, read the first time a folder or `.` is rewritten.
    assumed: Option<BTreeSet<String>>,
    /// Whether the bin took anything ([`Guard::bin_first`]).
    binned: bool,
}

impl<'r> Guard<'r> {
    pub(crate) fn new(root: &'r str) -> Self {
        Self {
            root,
            kept: Vec::new(),
            assumed: None,
            binned: false,
        }
    }

    /// Finds the repositories in the untracked folders under `pathspecs` (`:(literal)` ones, `.`
    /// for the whole tree) that `git clean -fd` would delete ([`kept_repositories`]); every
    /// clean and move to the bin after this keeps them out. Read when the folders are untracked:
    /// after a `reset` for those whose files it took out of the index.
    pub(crate) fn keep_repositories_under(&mut self, pathspecs: &[String]) -> AppResult<()> {
        for found in kept_repositories(self.root, pathspecs)? {
            if !self.kept.contains(&found) {
                self.kept.push(found);
            }
        }
        self.kept.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(())
    }

    /// Finds the repositories `git clean` would delete that hold one of `files` (paths from the
    /// top, files of the index): a file of a broken repository's folder staged with `git add -A`
    /// (which takes its files, not its `.git`) is in no untracked folder before the `reset` that
    /// unstages it, and a discard must not put it in the bin nor delete it. Two looks at the disk
    /// per folder above those files, each folder once; nothing without files.
    pub(crate) fn keep_repositories_holding(&mut self, files: &[String]) {
        let mut seen = HashSet::new();
        for file in files {
            for (at, _) in file.match_indices('/') {
                let folder = &file[..=at];
                if !seen.insert(folder.to_string()) {
                    continue;
                }
                let dir = Path::new(self.root).join(folder);
                let found = if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
                    (!git_keeps_as_a_repository(&dir)).then_some(false)
                } else if std::fs::symlink_metadata(dir.join("HEAD")).is_ok() {
                    is_git_directory(&dir).then_some(true)
                } else {
                    None
                };
                if let Some(bare) = found {
                    let kept = KeptRepository {
                        path: folder.to_string(),
                        bare,
                    };
                    if !self.kept.contains(&kept) {
                        self.kept.push(kept);
                    }
                    break;
                }
            }
        }
        self.kept.sort_by(|a, b| a.path.cmp(&b.path));
    }

    /// Whether `path` (from the top) is in a kept repository.
    fn in_kept(&self, path: &str) -> bool {
        self.kept
            .iter()
            .any(|kept| path.starts_with(kept.path.as_str()) || kept.path == format!("{path}/"))
    }

    /// The kept repositories ([`Guard::keep_repositories_under`]), as paths ending in `/`.
    pub(crate) fn kept_paths(&self) -> Vec<String> {
        self.kept.iter().map(|kept| kept.path.clone()).collect()
    }

    /// The sentence that names the kept repositories and says why they stayed, `None` without
    /// any ([`kept_repositories_sentence`]).
    pub(crate) fn kept_note(&self) -> Option<String> {
        kept_repositories_sentence(&self.kept)
    }

    /// Whether the bin took anything in this action.
    pub(crate) fn binned(&self) -> bool {
        self.binned
    }

    /// With *Move discarded files to the bin* on, moves to the bin in one operation what the
    /// discard is about to throw away: the `changed` files as they are, the files of `tracked`
    /// (`:(literal)` pathspecs given exactly) marked *Assume Unchanged*, which `git diff` does
    /// not list but a restore of them overwrites, and the untracked files under `untracked` that
    /// `git clean -fd` deletes ([`untracked_files`]: not an ignored one, nothing of a repository).
    /// When the bin refuses them git does not run; the error names what it took before it
    /// refused ([`bin_refused`]). Off: nothing.
    pub(crate) fn bin_first(
        &mut self,
        changed: Vec<String>,
        tracked: &[String],
        untracked: &[String],
        nothing_done: &str,
    ) -> AppResult<()> {
        if !crate::trash::discards_go_to_trash() {
            return Ok(());
        }
        let mut files = changed;
        files.extend(self.assumed_given(tracked)?);
        if !untracked.is_empty() {
            files.extend(untracked_files(self.root, untracked, &self.kept_paths())?);
        }
        files.retain(|file| !self.in_kept(file));
        files.sort_unstable();
        files.dedup();
        self.binned |= move_to_bin(self.root, &files, nothing_done)?;
        Ok(())
    }

    /// Rewrites the tracked files under `pathspecs` as `how` says, in as few commands as fit
    /// (one at a time for the paths of a command that failed), each with the files marked
    /// *Assume Unchanged* that a folder or `.` of it covers left out (`:(exclude,literal)`): git
    /// would overwrite them, and their changes are listed nowhere (C4). A file given exactly is
    /// rewritten: the user chose it.
    pub(crate) fn restore(&mut self, how: Restore<'_>, pathspecs: &[String]) -> AppResult<()> {
        if pathspecs.is_empty() {
            return Ok(());
        }
        let command = how.command();
        let command: Vec<&str> = command.iter().map(String::as_str).collect();
        // Nothing of a kept repository is rewritten (a file of a broken one staged with `git
        // add -A`, which a restore to `HEAD` deletes).
        let pathspecs: Vec<String> = pathspecs
            .iter()
            .filter(|pathspec| !self.in_kept(plain(pathspec)))
            .cloned()
            .collect();
        let pathspecs = &pathspecs[..];
        if pathspecs.is_empty() {
            return Ok(());
        }
        let folders = pathspecs
            .iter()
            .any(|pathspec| covers_others(self.root, pathspec));
        if !folders || (self.assumed()?.is_empty() && self.kept.is_empty()) {
            return run_or_one_by_one(self.root, &command, pathspecs);
        }
        let mut assumed = self.assumed.clone().unwrap_or_default();
        // The kept repositories go out as the files marked Assume Unchanged do: a folder's
        // exclusion leaves out everything under it.
        assumed.extend(
            self.kept
                .iter()
                .map(|kept| kept.path.trim_end_matches('/').to_string()),
        );
        let run = |batch: &[String]| -> AppResult<()> {
            let excluded = excluded_under(batch, &assumed);
            if excluded.is_empty() {
                return git_exec_paths(self.root, &command, batch);
            }
            refuse_names_not_utf8(self.root, batch)?;
            let mut all = batch.to_vec();
            all.extend(excluded);
            git_exec_pathspecs(self.root, &command, &all)
        };
        for batch in command_line_batches(pathspecs) {
            if run(batch).is_err() {
                for path in batch {
                    run(std::slice::from_ref(path))?;
                }
            }
        }
        Ok(())
    }

    /// `git clean` of `pathspecs` as `how` says, the kept repositories left out ([`clean_batches`]);
    /// whether it removed anything. A clean of no paths runs nothing.
    pub(crate) fn clean(&self, how: Clean, pathspecs: &[String]) -> AppResult<bool> {
        // A path in a kept repository (a file of a bare one, listed file by file) is never
        // handed to `clean`; nor, to a clean of files, a path that is a folder now: with a
        // pathspec `git clean -f` deletes every file of a folder, ignored ones under `-x`.
        let files_only = !matches!(how, Clean::Untracked);
        let pathspecs: Vec<String> = pathspecs
            .iter()
            .filter(|pathspec| {
                let path = plain(pathspec);
                !self.in_kept(path)
                    && !(files_only
                        && std::fs::symlink_metadata(Path::new(self.root).join(path))
                            .is_ok_and(|meta| meta.is_dir()))
            })
            .cloned()
            .collect();
        clean_reporting(self.root, how.command(), &pathspecs, &self.kept_paths())
    }

    /// The end of a discard: `done`, what the rest of it said, with the repositories that
    /// stayed and why: those `git clean` kept (`left`, [`repositories_left`]) and those this
    /// guard kept out. An [`AppError::PartlyDone`] when `anything_else` was discarded, else a
    /// refusal; "(in the Trash)" only when the bin took something (B3).
    pub(crate) fn say(
        &self,
        done: AppResult<()>,
        left: &[String],
        anything_else: bool,
    ) -> AppResult<()> {
        say_repositories_left(
            self.root,
            done,
            left,
            &self.kept,
            anything_else,
            self.binned,
        )
    }

    /// Reads the files marked *Assume Unchanged* now, before a `git reset` that rewrites their
    /// index entries and drops the mark (a file with a staged change, code review 2026-11-26,
    /// counter-review of phase 2). In process, or one `git ls-files -v`.
    pub(crate) fn read_assumed(&mut self) -> AppResult<()> {
        self.assumed().map(|_| ())
    }

    /// The files marked *Assume Unchanged*: in process, or one `git ls-files -v`.
    fn assumed(&mut self) -> AppResult<&BTreeSet<String>> {
        if self.assumed.is_none() {
            self.assumed = Some(assume_unchanged_files(self.root)?);
        }
        Ok(self.assumed.as_ref().expect("just read"))
    }

    /// The files of `pathspecs` given exactly (not through a folder) that are marked *Assume
    /// Unchanged* and are files on disk. Read only when there is a pathspec.
    fn assumed_given(&mut self, pathspecs: &[String]) -> AppResult<Vec<String>> {
        if pathspecs.is_empty() {
            return Ok(Vec::new());
        }
        let root = self.root;
        let assumed = self.assumed()?;
        Ok(pathspecs
            .iter()
            .map(|pathspec| plain(pathspec))
            .filter(|path| assumed.contains(*path))
            .filter(|path| {
                std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|m| m.is_file())
            })
            .map(str::to_string)
            .collect())
    }
}

/// `pathspec` without its `:(literal)` prefix.
fn plain(pathspec: &str) -> &str {
    pathspec.strip_prefix(":(literal)").unwrap_or(pathspec)
}

/// Whether `pathspec` may cover files other than one named exactly: `.`, or a folder on disk that
/// is not a repository of its own (a submodule or an embedded repository is one gitlink of the
/// index, with no file under it). One or two `stat`s.
fn covers_others(root: &str, pathspec: &str) -> bool {
    let path = plain(pathspec);
    let dir = Path::new(root).join(path);
    path == "."
        || path.is_empty()
        || (std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir())
            && !is_a_repository(&dir))
}

/// `:(exclude,literal)` pathspecs for the files of `assumed` that a folder of `pathspecs` (or
/// `.`) covers; not one given exactly.
fn excluded_under(pathspecs: &[String], assumed: &BTreeSet<String>) -> Vec<String> {
    let mut excluded = BTreeSet::new();
    for pathspec in pathspecs {
        let path = plain(pathspec).trim_end_matches('/');
        if path == "." || path.is_empty() {
            excluded.extend(assumed.iter().cloned());
            continue;
        }
        let folder = format!("{path}/");
        excluded.extend(
            assumed
                .range(folder.clone()..)
                .take_while(|file| file.starts_with(&folder))
                .cloned(),
        );
    }
    excluded
        .into_iter()
        .map(|file| format!(":(exclude,literal){file}"))
        .collect()
}

/// The files of the index marked *Assume Unchanged* (`git update-index --assume-unchanged`,
/// CtrlGit's *Assume Unchanged*): in process, or with one `git ls-files -v` (lowercase tags).
fn assume_unchanged_files(root: &str) -> AppResult<BTreeSet<String>> {
    if crate::git::inproc::enabled()
        && let Ok(files) = crate::git::inproc::locally_ignored_files(root)
    {
        return Ok(files
            .into_iter()
            .filter(|file| file.kind == LocalIgnoreKind::AssumeUnchanged)
            .map(|file| file.path)
            .collect());
    }
    let out = git_exec_bytes(root, &["ls-files", "-v", "-z"])?;
    Ok(out
        .split(|&b| b == 0)
        .filter(|entry| entry.len() >= 3 && entry[1] == b' ' && entry[0].is_ascii_lowercase())
        .map(|entry| String::from_utf8_lossy(&entry[2..]).into_owned())
        .collect())
}

/// Runs `git <command> -- <paths>` in as few commands as fit; when one fails (a path vanished
/// meanwhile, say) its paths are tried one at a time, so the others are still handled and
/// the error is the failing path's.
fn run_or_one_by_one(root: &str, command: &[&str], paths: &[String]) -> AppResult<()> {
    for batch in command_line_batches(paths) {
        if git_exec_paths(root, command, batch).is_err() {
            for path in batch {
                git_exec_paths(root, command, std::slice::from_ref(path))?;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The repositories a clean would delete.
// ---------------------------------------------------------------------------------------------

/// The folders in the untracked folders under `pathspecs` (`:(literal)` ones, `.` for the whole
/// tree) that `git clean -fd` would delete although they are repositories: one holding a `.git`
/// git does not take for a repository ([`git_keeps_as_a_repository`]: no `HEAD`, a half-copied
/// clone, a worktree whose record was pruned), and a bare repository ([`is_git_directory`], the
/// folder itself the Git directory: a local remote). CtrlGit keeps both, as it keeps every
/// repository (decided by Matteo on 2026-11-26 and 2026-11-27, M1). A walk of the untracked
/// folders that stops at every `.git` and every bare repository and never goes into an ignored
/// folder, which `clean` does not touch (B2): checked in process, or with one `git ls-files
/// --ignored --directory` when in-process reads are off. For `.` one `git ls-files --others
/// --directory` lists the untracked folders first.
pub(crate) fn kept_repositories(
    root: &str,
    pathspecs: &[String],
) -> AppResult<Vec<KeptRepository>> {
    let mut pending: Vec<String> = Vec::new();
    for pathspec in pathspecs {
        let path = plain(pathspec);
        if path == "." {
            pending.extend(
                nul_separated(&git_exec(
                    root,
                    &[
                        "ls-files",
                        "-z",
                        "--others",
                        "--exclude-standard",
                        "--directory",
                    ],
                )?)
                .into_iter()
                .filter(|path| path.ends_with('/')),
            );
        } else if std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|m| m.is_dir()) {
            pending.push(format!("{}/", path.trim_end_matches('/')));
        }
    }
    // A folder git listed whose name is not UTF-8 reads with `�` and names nothing on disk:
    // the folder that holds it is looked at for it.
    let mut parents_of_odd_names = BTreeSet::new();
    pending.retain(|folder| {
        let odd = folder.contains('\u{FFFD}')
            && std::fs::symlink_metadata(Path::new(root).join(folder)).is_err();
        if odd {
            let parent = folder.trim_end_matches('/');
            let parent = parent.rfind('/').map_or("", |at| &parent[..=at]);
            parents_of_odd_names.insert(parent.to_string());
        }
        !odd
    });
    for parent in parents_of_odd_names {
        for entry in std::fs::read_dir(Path::new(root).join(&parent))
            .into_iter()
            .flatten()
            .flatten()
        {
            if entry.file_name().to_str().is_none()
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                refuse_a_repository_not_utf8(&entry.path())?;
            }
        }
    }
    pending.sort_unstable();
    pending.dedup();
    if pending.is_empty() {
        return Ok(Vec::new());
    }
    let repo = crate::git::inproc::enabled()
        .then(|| crate::git::inproc::open(root).ok())
        .flatten();
    let mut ignored = IgnoredFolders::new(root, repo.as_ref(), &pending)?;
    let mut kept = Vec::new();
    while let Some(folder) = pending.pop() {
        if ignored.ignores(&folder) {
            continue;
        }
        let dir = Path::new(root).join(&folder);
        if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
            if let Some(file) = git_would_wait_on(&dir) {
                return Err(AppError::Refused(format!(
                    "CtrlGit stopped before git ran: '{}' is not a file but a FIFO or a device, \
                     which git would wait on for good as it looks at '{folder}' (git status does \
                     too). Remove it, then try again.",
                    file.display()
                )));
            }
            if !git_keeps_as_a_repository(&dir) {
                kept.push(KeptRepository {
                    path: folder,
                    bare: false,
                });
            }
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut subfolders = Vec::new();
        let mut names = HashSet::new();
        for entry in entries.flatten() {
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            // A link is never followed (`git clean` deletes the link alone); a name that is not
            // UTF-8 can't be handed to git.
            if let Some(name) = entry.file_name().to_str() {
                if matches!(name, "HEAD" | "objects" | "refs") {
                    names.insert(name.to_string());
                }
                if is_dir {
                    subfolders.push(format!("{folder}{name}/"));
                }
            } else if is_dir {
                refuse_a_repository_not_utf8(&entry.path())?;
            }
        }
        // A bare repository: what a Git directory holds, with no `.git` (one stat more, only
        // for a folder that has all three names).
        if names.len() == 3 && is_git_directory(&dir) {
            kept.push(KeptRepository {
                path: folder,
                bare: true,
            });
            continue;
        }
        pending.extend(subfolders);
    }
    // Folders given one inside another reach the same repositories twice.
    kept.sort_by(|a, b| a.path.cmp(&b.path));
    kept.dedup();
    Ok(kept)
}

/// The ignored folders, as `git clean` without `-x` sees them: in process (gix's exclude stack,
/// the same `.gitignore` files, `info/exclude` and `core.excludesFile`), or the folders one `git
/// ls-files --others --ignored --directory` lists under the folders walked.
enum IgnoredFolders<'r> {
    InProcess(Box<gix::AttributeStack<'r>>),
    Listed(HashSet<String>),
}

impl<'r> IgnoredFolders<'r> {
    /// For the walk of `folders`, with `repo` opened in process (`None` when in-process reads are
    /// off or failed: one `git ls-files` then).
    fn new(
        root: &str,
        repo: Option<&'r crate::git::inproc::Repo>,
        folders: &[String],
    ) -> AppResult<Self> {
        if let Some(stack) = repo.and_then(|repo| {
            let index = repo.index_or_empty().ok()?;
            repo.excludes(
                &index,
                None,
                gix::worktree::stack::state::ignore::Source::WorktreeThenIdMappingIfNotSkipped,
            )
            .ok()
        }) {
            return Ok(Self::InProcess(Box::new(stack)));
        }
        let pathspecs = literal_pathspecs(folders);
        let mut listed = HashSet::new();
        for batch in command_line_batches(&pathspecs) {
            let mut args = vec![
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "--",
            ];
            args.extend(batch.iter().map(String::as_str));
            listed.extend(
                nul_separated(&git_exec(root, &args)?)
                    .into_iter()
                    .filter(|path| path.ends_with('/')),
            );
        }
        Ok(Self::Listed(listed))
    }

    /// Whether the folder (from the top, ending in `/`) is ignored, or under one that is.
    fn ignores(&mut self, folder: &str) -> bool {
        match self {
            Self::InProcess(stack) => stack
                .at_entry(folder, Some(gix::index::entry::Mode::DIR))
                .is_ok_and(|platform| platform.is_excluded()),
            Self::Listed(listed) => folder
                .match_indices('/')
                .any(|(at, _)| listed.contains(&folder[..=at])),
        }
    }
}

/// Whether `git clean -fd` keeps the folder `dir` that holds a `.git` as a repository: git's
/// `is_nonbare_repository_dir` (Git 2.55, `setup.c`), with `read_gitfile_gently` as git reads a
/// `.git` file: its links followed; a folder (or a link to one) that is a Git directory
/// ([`git_directory`]); a regular file of at most 1 MiB that starts with `gitdir: ` and names a
/// Git directory (relative to `dir`, the newlines at its end dropped); and a file git can't open
/// or read, which it keeps to be safe. Anything else git deletes with the folder: a `.git`
/// larger than 1 MiB (git does not read it, code review 2026-11-26, merge of wave 1, U2), a FIFO
/// or a device (never opened to wait on, M5), a link that leads nowhere, a file in another
/// format. Where git's answer can't be known (the `commondir` of the Git directory named is not
/// read), not kept: CtrlGit keeps the folder itself, which costs nothing but a note.
fn git_keeps_as_a_repository(dir: &Path) -> bool {
    match read_dot_git(dir) {
        DotGit::Folder(gitdir) | DotGit::Names(gitdir) => git_directory(&gitdir) == Some(true),
        DotGit::Kept => true,
        DotGit::NoRepository => false,
    }
}

/// What git makes of `<dir>/.git` ([`read_dot_git`]).
enum DotGit {
    /// A folder (or a link to one): it is the Git directory, if any.
    Folder(PathBuf),
    /// A `.git` file naming this Git directory.
    Names(PathBuf),
    /// A file git can't open or read: kept to be safe.
    Kept,
    /// Nothing git takes for a repository.
    NoRepository,
}

/// `<dir>/.git` as git's `read_gitfile_gently` reads it: `stat` first (links followed; failing,
/// no repository), a folder is looked at as a Git directory, anything but a regular file (a
/// FIFO, a device) or a file larger than 1 MiB is no repository, and only a regular file is
/// opened, never waited on. A folder is never opened: on Windows opening one fails, and a
/// `.git` folder made unreadable would have been taken for a file git keeps (counter-review of
/// phase 5b).
fn read_dot_git(dir: &Path) -> DotGit {
    use crate::contained::Refusal;
    let dot_git = dir.join(".git");
    let Ok(meta) = std::fs::metadata(&dot_git) else {
        return DotGit::NoRepository;
    };
    if meta.is_dir() {
        return DotGit::Folder(dot_git);
    }
    if !meta.is_file() || meta.len() > crate::git::gitdir::SMALL_FILE_LIMIT {
        return DotGit::NoRepository;
    }
    let text =
        match crate::contained::read_small_file(&dot_git, crate::git::gitdir::SMALL_FILE_LIMIT) {
            Ok(text) => text,
            // Open or read failed (git's `READ_GITFILE_ERR_OPEN_FAILED`, `_READ_FAILED`).
            Err(Refusal::Unreadable(_)) => return DotGit::Kept,
            // A folder now, swapped in since the `stat`.
            Err(Refusal::Folder) => return DotGit::Folder(dot_git),
            Err(_) => return DotGit::NoRepository,
        };
    let Some(path) = text.strip_prefix(b"gitdir: ") else {
        return DotGit::NoRepository;
    };
    let mut end = path.len();
    while end > 0 && matches!(path[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    if end == 0 {
        return DotGit::NoRepository;
    }
    #[cfg(unix)]
    let named = {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(&path[..end]))
    };
    #[cfg(not(unix))]
    let named = match std::str::from_utf8(&path[..end]) {
        Ok(path) => PathBuf::from(path),
        Err(_) => return DotGit::NoRepository,
    };
    DotGit::Names(dir.join(named))
}

/// A file of the Git directory of `<dir>/.git` that git opens to tell whether it is one and
/// would wait on for good: a `HEAD` that is a FIFO or a device (git's `validate_headref` opens
/// what is not a link), a `commondir` that is (git reads it whole, `get_common_dir_noenv`).
/// `git clean` asks that of every untracked folder with a `.git`, even one kept out of it with
/// `-e`, and `git status` too: a discard is refused rather than left waiting (counter-review of
/// phase 5b). Two `lstat`s at most per folder with a `.git`, nothing opened.
fn git_would_wait_on(dir: &Path) -> Option<PathBuf> {
    let gitdir = match read_dot_git(dir) {
        DotGit::Folder(gitdir) | DotGit::Names(gitdir) => gitdir,
        DotGit::Kept | DotGit::NoRepository => return None,
    };
    let special = |meta: std::fs::Metadata| {
        let kind = meta.file_type();
        !kind.is_file() && !kind.is_dir() && !kind.is_symlink()
    };
    let head = gitdir.join("HEAD");
    if std::fs::symlink_metadata(&head).is_ok_and(special) {
        return Some(head);
    }
    let commondir = gitdir.join("commondir");
    std::fs::metadata(&commondir)
        .is_ok_and(special)
        .then_some(commondir)
}

/// Whether `gitdir` is a Git directory as git's `is_git_directory` sees one: a `HEAD` that is a
/// `refs/…` link, a `ref: refs/…` or an object id (its first 255 bytes, as git's
/// `validate_headref`), and `objects` and `refs` in its common directory (its `commondir`, for a
/// worktree's). `None` when that can't be told: a `commondir` there but not read (larger than
/// 1 MiB, a FIFO: git would read it whole, or wait), so the common directory is not known. No
/// file is waited on.
fn git_directory(gitdir: &Path) -> Option<bool> {
    use std::io::Read;
    let head = gitdir.join("HEAD");
    let head_valid = match std::fs::symlink_metadata(&head) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::read_link(&head)
            .is_ok_and(|target| target.to_string_lossy().starts_with("refs/")),
        Ok(_) => crate::contained::open_regular(&head, true).is_ok_and(|(file, _)| {
            let mut bytes = Vec::with_capacity(255);
            if file.take(255).read_to_end(&mut bytes).is_err() {
                return false;
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let symbolic = text
                .strip_prefix("ref:")
                // git's `isspace`: space, tab and line breaks only.
                .is_some_and(|name| {
                    name.trim_start_matches([' ', '\t', '\n', '\r'])
                        .starts_with("refs/")
                });
            let hex = text.chars().take_while(char::is_ascii_hexdigit).count();
            symbolic || hex >= 40
        }),
        Err(_) => false,
    };
    if !head_valid {
        return Some(false);
    }
    let commondir = gitdir.join("commondir");
    let common = if commondir.exists() {
        let text = crate::git::gitdir::read_small_text(&commondir)?;
        gitdir.join(text.trim_end_matches(['\n', '\r']))
    } else {
        gitdir.to_path_buf()
    };
    Some(common.join("objects").is_dir() && common.join("refs").is_dir())
}

/// Whether `gitdir` is a bare repository (or a Git directory) CtrlGit keeps out of a clean: a Git
/// directory ([`git_directory`]), or one that may be (its `commondir` not read): kept when in
/// doubt.
fn is_git_directory(gitdir: &Path) -> bool {
    git_directory(gitdir) != Some(false)
}

/// Whether `dir` is a repository's working tree: it has a `.git` folder or file (a worktree, a
/// submodule's).
pub(crate) fn is_a_repository(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(".git")).is_ok()
}

/// Whether the folder `folder` (from `root`) or a folder under it is a repository: one `git clean
/// -fd` keeps (it has a `.git`), or one it would delete that CtrlGit keeps (a `.git` git does not
/// open, a bare repository: [`kept_repositories`]). One walk, which stops at the first one found;
/// it goes into ignored folders too, where a repository only makes the bin take the folder's files
/// one by one.
fn holds_a_repository(root: &str, folder: &str) -> AppResult<bool> {
    Ok(holds_a_repository_at(&Path::new(root).join(folder)))
}

/// [`holds_a_repository`] of the folder `dir`.
fn holds_a_repository_at(dir: &Path) -> bool {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names = 0;
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == ".git" {
                return true;
            }
            if name == "HEAD" || name == "objects" || name == "refs" {
                names += 1;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
        if names == 3 && is_git_directory(&dir) {
            return true;
        }
    }
    false
}

/// Refuses an untracked folder whose name is not UTF-8 that holds a repository `git clean`
/// would delete (a broken one, a bare one): CtrlGit can't hand its name to git to keep it out of
/// the clean (code review 2026-11-26, counter-review of phase 2). A valid repository there is
/// kept by git itself. One walk of that folder, stopping at every repository.
fn refuse_a_repository_not_utf8(dir: &Path) -> AppResult<()> {
    let mut pending = vec![dir.to_path_buf()];
    let mut found = false;
    while let Some(folder) = pending.pop() {
        if std::fs::symlink_metadata(folder.join(".git")).is_ok() {
            if !git_keeps_as_a_repository(&folder) {
                found = true;
                break;
            }
            continue;
        }
        if is_git_directory(&folder) {
            found = true;
            break;
        }
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    if !found {
        return Ok(());
    }
    Err(AppError::Refused(format!(
        "CtrlGit stopped before deleting untracked files: '{}' holds a Git repository that git \
         clean would delete, and its name is not valid UTF-8, which CtrlGit can't hand to git to \
         keep the repository out. Rename the folder, then try again.",
        dir.display()
    )))
}

/// `git clean` arguments that keep the `folders` out: an exclude pattern each, anchored at the
/// top (`/tools/broken/`) with git's wildcards escaped. `clean` keeps what is excluded, `-x` or
/// not.
fn keep_out<S: AsRef<str>>(folders: &[S]) -> Vec<String> {
    folders
        .iter()
        .flat_map(|folder| {
            let mut pattern = String::from("/");
            for c in folder.as_ref().trim_end_matches('/').chars() {
                if matches!(c, '\\' | '*' | '?' | '[' | ' ') {
                    pattern.push('\\');
                }
                pattern.push(c);
            }
            pattern.push('/');
            ["-e".to_string(), pattern]
        })
        .collect()
}

/// Whether `git clean` of `pathspec` reaches the `folder` (a kept repository, found under the
/// pathspecs it is given): the whole tree, the folder itself, or one above it.
fn pathspec_reaches(pathspec: &str, folder: &str) -> bool {
    let path = plain(pathspec).trim_end_matches('/');
    let folder = folder.trim_end_matches('/');
    path == "."
        || path.is_empty()
        || folder == path
        || folder
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `paths` in runs for `git clean`, each with the excludes ([`keep_out`]) of the `kept` folders
/// its paths reach and no other: excludes and paths both count toward the command line
/// ([`command_line_batches`]), so hundreds of kept repositories never push a run past what
/// Windows takes. One path whose own excludes are over the budget still goes alone.
pub(crate) fn clean_batches<'a>(
    paths: &'a [String],
    kept: &[String],
) -> Vec<(&'a [String], Vec<String>)> {
    let budget = command_line_budget();
    // `-e`, the pattern's `/`s and escapes, quotes and separators.
    let exclude_cost = |folder: &str| folder.len() + 12;
    let mut batches = Vec::new();
    let (mut start, mut length) = (0, 0);
    let mut reached: Vec<&str> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for (idx, path) in paths.iter().enumerate() {
        let its: Vec<&str> = kept
            .iter()
            .map(String::as_str)
            .filter(|folder| pathspec_reaches(path, folder))
            .collect();
        let new_cost: usize = its
            .iter()
            .filter(|folder| !seen.contains(*folder))
            .map(|folder| exclude_cost(folder))
            .sum();
        let cost = path.len() + 16 + new_cost;
        if idx > start && length + cost > budget {
            batches.push((&paths[start..idx], keep_out(&reached)));
            (start, length) = (idx, 0);
            reached.clear();
            seen.clear();
            length += path.len() + 16 + its.iter().map(|f| exclude_cost(f)).sum::<usize>();
        } else {
            length += cost;
        }
        for folder in its {
            if seen.insert(folder) {
                reached.push(folder);
            }
        }
    }
    if start < paths.len() {
        batches.push((&paths[start..], keep_out(&reached)));
    }
    batches
}

/// A `git clean` (`command`) of `paths` run in as few commands as fit, one path at a time for a
/// command that failed; returns whether it removed anything, from its `Removing …` lines (git's
/// messages are in English here: the environment sets `LC_MESSAGES=C`). A clean of no paths runs
/// nothing. The `kept` repositories are kept out ([`keep_out`]), each by the commands whose paths
/// reach it ([`clean_batches`]).
fn clean_reporting(
    root: &str,
    command: &[&str],
    paths: &[String],
    kept: &[String],
) -> AppResult<bool> {
    let clean = |batch: &[String], excludes: &[String]| -> AppResult<bool> {
        refuse_names_not_utf8(root, batch)?;
        let mut args: Vec<&str> = command.to_vec();
        args.extend(excludes.iter().map(String::as_str));
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        Ok(git_exec(root, &args)?
            .lines()
            .any(|line| line.starts_with("Removing ")))
    };
    let mut removed = false;
    for (batch, excludes) in clean_batches(paths, kept) {
        match clean(batch, &excludes) {
            Ok(any) => removed |= any,
            Err(_) => {
                for path in batch {
                    for (one, excludes) in clean_batches(std::slice::from_ref(path), kept) {
                        removed |= clean(one, &excludes)?;
                    }
                }
            }
        }
    }
    Ok(removed)
}

/// The repositories nested deeper in the untracked folders `cleaned` (`:(literal)` pathspecs,
/// `.` for the whole tree) that `git clean -fd` just kept, as git lists them (`tools/vendor/`):
/// it skips a repository at any depth and exits 0, so a discard would say it was done while the
/// folder stays (code review 2026-11-21). One `stat` per pathspec, on the job's thread; only for
/// a folder still there, one `git ls-files --others` of those folders, whose answer after the
/// clean holds little else than the repositories (git never lists what is inside one, nor the
/// ignored files the clean kept), and a probe of each one's `.git`.
pub(crate) fn repositories_left(root: &str, cleaned: &[String]) -> AppResult<Vec<String>> {
    let left: Vec<String> = cleaned
        .iter()
        .filter(|pathspec| {
            std::fs::symlink_metadata(Path::new(root).join(plain(pathspec)))
                .is_ok_and(|meta| meta.is_dir())
        })
        .cloned()
        .collect();
    let mut repositories = Vec::new();
    for batch in command_line_batches(&left) {
        let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
        args.extend(batch.iter().map(String::as_str));
        repositories.extend(
            nul_separated(&git_exec(root, &args)?)
                .into_iter()
                .filter(|path| path.ends_with('/') && is_a_repository(&Path::new(root).join(path))),
        );
    }
    repositories.sort_unstable();
    repositories.dedup();
    Ok(repositories)
}

/// `'a', 'b'` for up to four names, then "and N more".
fn quoted_names(list: &[&String]) -> String {
    let quoted: Vec<String> = list.iter().map(|r| format!("'{r}'")).collect();
    match quoted.len() {
        n if n <= 4 => quoted.join(", "),
        n => format!("{} and {} more", quoted[..4].join(", "), n - 4),
    }
}

/// The sentences that say why the `kept` repositories stayed, `None` without any.
pub(crate) fn kept_repositories_sentence(kept: &[KeptRepository]) -> Option<String> {
    let (bare, broken): (Vec<&KeptRepository>, Vec<&KeptRepository>) =
        kept.iter().partition(|kept| kept.bare);
    let mut sentences = Vec::new();
    if !broken.is_empty() {
        let paths: Vec<&String> = broken.iter().map(|kept| &kept.path).collect();
        let (holds, it) = if paths.len() == 1 {
            ("it holds a .git", "it")
        } else {
            ("they hold a .git", "them")
        };
        sentences.push(format!(
            "{} stayed: {holds} that git cannot open (a broken or half-copied repository), \
             which git clean would delete with all it holds, and CtrlGit does not delete \
             repositories. Delete {it} from the file manager if you mean to.",
            quoted_names(&paths)
        ));
    }
    if !bare.is_empty() {
        let paths: Vec<&String> = bare.iter().map(|kept| &kept.path).collect();
        let (is, it) = if paths.len() == 1 {
            ("it is a bare Git repository", "it")
        } else {
            ("they are bare Git repositories", "them")
        };
        sentences.push(format!(
            "{} stayed: {is} (a repository with no working tree, such as a local remote), \
             which git clean would delete with its history, and CtrlGit does not delete \
             repositories. Delete {it} from the file manager if you mean to.",
            quoted_names(&paths)
        ));
    }
    (!sentences.is_empty()).then(|| sentences.join(" "))
}

/// The end of a discard that left `repositories` ([`repositories_left`]) and `kept` ones (kept
/// out of the clean): `done`, what the rest of the discard said, with what stayed and why, as an
/// [`AppError::PartlyDone`] when `anything_else` was discarded, else as a refusal. Nothing
/// changes without one. A linked worktree (its `.git` a file naming a `worktrees/` folder) is said
/// as such: deleting its folder would leave git's record of it behind. "(in the Trash)" only when
/// `binned`.
fn say_repositories_left(
    root: &str,
    done: AppResult<()>,
    repositories: &[String],
    kept: &[KeptRepository],
    anything_else: bool,
    binned: bool,
) -> AppResult<()> {
    if repositories.is_empty() && kept.is_empty() {
        return done;
    }
    let (worktrees, others): (Vec<&String>, Vec<&String>) = repositories
        .iter()
        .filter(|path| !kept.iter().any(|kept| &kept.path == *path))
        .partition(|path| is_a_linked_worktree(&Path::new(root).join(path)));
    let mut sentences = Vec::new();
    if !others.is_empty() {
        let (is, it) = if others.len() == 1 {
            ("it is a Git repository", "it")
        } else {
            ("they are Git repositories", "them")
        };
        sentences.push(format!(
            "{} stayed: {is}, which CtrlGit does not delete. Delete {it} from the file manager \
             if you mean to.",
            quoted_names(&others)
        ));
    }
    if !worktrees.is_empty() {
        let (is, it) = if worktrees.len() == 1 {
            ("it is a worktree", "it")
        } else {
            ("they are worktrees", "them")
        };
        sentences.push(format!(
            "{} stayed: {is}, which CtrlGit does not delete. Remove Worktree… in the sidebar \
             of the repository {it} belongs to removes {it} (`git worktree remove`).",
            quoted_names(&worktrees)
        ));
    }
    sentences.extend(kept_repositories_sentence(kept));
    let text = sentences.join(" ");
    let and_then = |message: String| {
        let stop = if message.trim_end().ends_with('.') {
            ""
        } else {
            "."
        };
        format!("{}{stop} Also, {text}", message.trim_end())
    };
    match done {
        Ok(()) if !anything_else => {
            Err(AppError::Refused(format!("Nothing was discarded: {text}")))
        }
        Ok(()) => Err(AppError::PartlyDone(format!(
            "Discarded the other changes{}, but {text}",
            in_the_bin(binned)
        ))),
        Err(AppError::PartlyDone(message)) => Err(AppError::PartlyDone(and_then(message))),
        // Refused by what came before (a submodule or an embedded repository was all the
        // rest): still nothing discarded, and these are said too.
        Err(AppError::Refused(message)) => Err(AppError::Refused(and_then(message))),
        Err(other) => Err(other),
    }
}

/// ` (in the Trash)` when the bin took something of this discard (B3), else nothing.
pub(crate) fn in_the_bin(binned: bool) -> String {
    if binned {
        format!(" (in the {})", crate::trash::bin_name())
    } else {
        String::new()
    }
}

/// Whether `dir` is a linked worktree: its `.git` is a file whose `gitdir:` names a folder in a
/// repository's `worktrees/`. One read of a file of a few bytes.
fn is_a_linked_worktree(dir: &Path) -> bool {
    crate::git::gitdir::read_small_text(&dir.join(".git")).is_some_and(|text| {
        text.strip_prefix("gitdir:").is_some_and(|gitdir| {
            let gitdir = gitdir.trim().replace('\\', "/");
            gitdir
                .rsplit_once('/')
                .is_some_and(|(parent, _)| parent.ends_with("/worktrees"))
        })
    })
}

// ---------------------------------------------------------------------------------------------
// The bin.
// ---------------------------------------------------------------------------------------------

/// The files under `pathspecs` whose content in the working tree differs from `base` (`HEAD`),
/// or from the index without one, and still exists there: what restoring them throws away.
/// Submodules are left out (their folder is never moved), and so are deletions.
pub(crate) fn changed_files(
    root: &str,
    base: Option<&str>,
    pathspecs: &[String],
) -> AppResult<Vec<String>> {
    let mut files = Vec::new();
    for batch in command_line_batches(pathspecs) {
        let mut args = vec![
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules=all",
            "--diff-filter=d",
        ];
        args.extend(base);
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        files.extend(nul_separated(&git_exec(root, &args)?));
    }
    Ok(files)
}

/// The files of the index under `pathspecs`, submodules aside: before the first commit, what
/// a discard takes out of the index and deletes.
pub(crate) fn index_files(root: &str, pathspecs: &[String]) -> AppResult<Vec<String>> {
    let mut files = Vec::new();
    for batch in command_line_batches(pathspecs) {
        let mut args = vec!["ls-files", "-z", "--stage", "--"];
        args.extend(batch.iter().map(String::as_str));
        let output = git_exec(root, &args)?;
        files.extend(
            output
                .split('\0')
                .filter_map(|entry| entry.split_once('\t'))
                .filter(|(mode, _)| !mode.starts_with("160000"))
                .map(|(_, path)| path.to_string()),
        );
    }
    files.dedup();
    Ok(files)
}

/// The untracked files and folders under `pathspecs` that `git clean -fd` deletes: not the
/// ignored ones, nor a repository nested in a folder (`clean -fd` keeps both), nor the `kept`
/// ones. A folder that is untracked as a whole is one entry (`dir/`), so a build folder of 50 000
/// files goes to the bin as one item, not 50 000; one that holds a repository or an ignored file
/// (a `.env`, a `node_modules/`) is listed file by file instead, so the bin gets only what git
/// deletes.
fn untracked_files(root: &str, pathspecs: &[String], kept: &[String]) -> AppResult<Vec<String>> {
    let mut files = Vec::new();
    for batch in command_line_batches(pathspecs) {
        let mut args = vec![
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--directory",
            "--",
        ];
        args.extend(batch.iter().map(String::as_str));
        let untracked = nul_separated(&git_exec(root, &args)?);
        // The ignored files and folders of the same paths, which `git clean -fd` keeps: a folder
        // holding one goes file by file. One process for the batch, and only when a folder is
        // listed.
        let ignored = if untracked.iter().any(|path| path.ends_with('/')) {
            let mut ignored_args = vec![
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "--",
            ];
            ignored_args.extend(batch.iter().map(String::as_str));
            nul_separated(&git_exec(root, &ignored_args)?)
        } else {
            Vec::new()
        };
        let under_kept = |path: &str| kept.iter().any(|folder| path.starts_with(folder.as_str()));
        for path in untracked {
            if under_kept(&path) {
                continue;
            }
            if !path.ends_with('/') {
                files.push(path);
            } else if !kept.iter().any(|folder| folder.starts_with(&path))
                && !ignored.iter().any(|kept| kept.starts_with(&path))
                && !holds_a_repository(root, &path)?
            {
                files.push(path.trim_end_matches('/').to_string());
            } else {
                // Its files one by one, without the nested repositories (listed as `sub/`), the
                // ignored files and those of a repository the clean keeps out (git lists them as
                // any file).
                let inside = format!(":(literal){path}");
                let kept_inside: Vec<String> =
                    kept_repositories(root, std::slice::from_ref(&inside))?
                        .into_iter()
                        .map(|kept| kept.path)
                        .chain(kept.iter().cloned())
                        .collect();
                files.extend(
                    nul_separated(&git_exec(
                        root,
                        &[
                            "ls-files",
                            "-z",
                            "--others",
                            "--exclude-standard",
                            "--",
                            &inside,
                        ],
                    )?)
                    .into_iter()
                    .filter(|path| {
                        !path.ends_with('/')
                            && !kept_inside
                                .iter()
                                .any(|folder| path.starts_with(folder.as_str()))
                    }),
                );
            }
        }
    }
    Ok(files)
}

/// Moves `files` (paths from `root`) to the system's bin, in one operation; whether there was
/// anything to move. When the bin refuses them the error starts with `nothing_done` and names
/// what it took before it refused ([`bin_refused`]).
fn move_to_bin(root: &str, files: &[String], nothing_done: &str) -> AppResult<bool> {
    // Only what is there, reached without a link: a folder of the path replaced by a link to
    // another place would send that place's file to the bin (git itself refuses a path beyond a
    // link). One look at the disk per file and per folder above it, each folder once.
    let mut real_folders: std::collections::HashMap<String, bool> = Default::default();
    let mut through_no_link = |file: &str| {
        file.match_indices('/').all(|(at, _)| {
            let folder = &file[..at];
            *real_folders.entry(folder.to_string()).or_insert_with(|| {
                std::fs::symlink_metadata(Path::new(root).join(folder))
                    .is_ok_and(|meta| meta.is_dir())
            })
        })
    };
    let files: Vec<String> = files
        .iter()
        .filter(|file| {
            let file = file.trim_end_matches('/');
            through_no_link(file) && std::fs::symlink_metadata(Path::new(root).join(file)).is_ok()
        })
        .cloned()
        .collect();
    let files = &files[..];
    if files.is_empty() {
        return Ok(false);
    }
    refuse_a_working_tree_elsewhere(root, nothing_done)?;
    let full: Vec<std::path::PathBuf> = files
        .iter()
        .map(|file| Path::new(root).join(file))
        .collect();
    crate::trash::move_to_trash(&full)
        .map_err(|error| bin_refused(root, files, nothing_done, &error))?;
    Ok(true)
}

/// Refuses a move to the bin when git's working tree is not `root`, the folder opened: a
/// `core.worktree` the user trusted (code review 2026-11-26, C3) has git restore and delete the
/// files of that other folder, while the bin would take those of `root` (other files, or none)
/// and leave git's without a copy (merge of wave 1, phase 1's remainder). One `git rev-parse
/// --show-toplevel`, only when there is something to move; nothing is moved nor discarded.
fn refuse_a_working_tree_elsewhere(root: &str, nothing_done: &str) -> AppResult<()> {
    let top = git_exec(root, &["rev-parse", "--show-toplevel"])?;
    let top = Path::new(top.trim_end_matches(['\n', '\r']));
    let canonical = |path: &Path| crate::git::discover::canonical_path(path).ok();
    if canonical(top).is_some() && canonical(top) == canonical(Path::new(root)) {
        return Ok(());
    }
    let bin = crate::trash::bin_name();
    Err(AppError::Refused(format!(
        "{nothing_done}: git's working tree for this repository is '{}' (its core.worktree \
         setting), not the folder opened, and the {bin} would take the files of the folder \
         opened instead of those git discards there. Open '{}' to discard there, or turn off \
         Move discarded files to the {bin} in Settings.",
        top.display(),
        top.display()
    )))
}

/// The error of a bin that refused `files` (paths from `root`): it may have taken some first (a
/// bin moves them one by one), which are no longer where they were and are named (B1). One look
/// at the disk per file, only once the bin refused.
fn bin_refused(root: &str, files: &[String], nothing_done: &str, error: &str) -> AppError {
    let bin = crate::trash::bin_name();
    let taken: Vec<&str> = files
        .iter()
        .filter(|file| Path::new(root).join(file).symlink_metadata().is_err())
        .map(String::as_str)
        .collect();
    let off = format!(
        "turn off Settings → Confirmations → Move discarded files to the {bin} (the palette's Preferences: Confirmations)"
    );
    AppError::General(match taken.as_slice() {
        [] => format!(
            "{nothing_done}: the {bin} refused the files ({error}), so git did not run and every file is as it was. To go on without the {bin}, {off}."
        ),
        [one] => format!(
            "{nothing_done} by git: the {bin} took '{one}', then refused the other files ({error}). '{one}' is in the {bin}; the rest is as it was. Put it back from the {bin}, or {off}."
        ),
        [first, ..] => format!(
            "{nothing_done} by git: the {bin} took {} of the files ('{first}'…), then refused the others ({error}). Those are in the {bin}; the rest is as it was. Put them back from the {bin}, or {off}.",
            taken.len()
        ),
    })
}

/// With *Move discarded files to the bin* on, the `paths` with work no commit holds
/// ([`uncommitted_paths`], and those marked *Assume Unchanged*, which no status lists) go to the
/// bin as they are, before a restore replaces them, as a discard does. When the bin refuses them
/// nothing is restored, and the error says so, starting with `nothing_done` ("Nothing was
/// restored", "Nothing was undone"), and why: the bin's answer, and the files it took before it
/// refused, which are no longer where they were.
pub(crate) fn bin_uncommitted(root: &str, paths: &[String], nothing_done: &str) -> AppResult<()> {
    if !crate::trash::discards_go_to_trash() || paths.is_empty() {
        return Ok(());
    }
    let mut listed = super::restore::uncommitted_paths(root, paths)?;
    let mut guard = Guard::new(root);
    listed.extend(guard.assumed_given(&literal_pathspecs(paths))?);
    listed.sort();
    listed.dedup();
    let files: Vec<String> = listed
        .into_iter()
        .filter(|path| {
            Path::new(root)
                .join(path)
                .symlink_metadata()
                .is_ok_and(|meta| meta.is_file())
        })
        .collect();
    move_to_bin(root, &files, nothing_done).map(|_| ())
}

// ---------------------------------------------------------------------------------------------
// Discarding every change of a repository, and the untracked files of a list.
// ---------------------------------------------------------------------------------------------

/// What [`discard_changes_in`] did.
pub(crate) struct DiscardedIn {
    /// The nested repositories the clean kept ([`repositories_left`]).
    pub kept: Vec<String>,
    /// Whether anything else was discarded.
    pub anything_else: bool,
    /// The guard of the discard, for its final message ([`Guard::say`]).
    pub(crate) kept_out: Vec<KeptRepository>,
    /// Whether the bin took anything.
    pub(crate) binned: bool,
}

impl DiscardedIn {
    /// The end of the discard: `done` with the repositories that stayed ([`Guard::say`]).
    pub(crate) fn say(
        &self,
        root: &str,
        done: AppResult<()>,
        anything_else: bool,
    ) -> AppResult<()> {
        say_repositories_left(
            root,
            done,
            &self.kept,
            &self.kept_out,
            anything_else,
            self.binned,
        )
    }
}

/// The changes of the repository at `root` thrown away: with `restore_tracked` every tracked
/// file back to `HEAD` (out of the index before the first commit), and the untracked files
/// under the pathspecs `untracked` deleted (`git clean -fd`, in as few commands as fit), `.`
/// for all of them. The folders the files named by a `:(literal)` pathspec leave empty go too,
/// as `git clean -fd` of the whole tree takes them. A file added to the index goes, an ignored
/// one (`git add -f`) too, as `git reset --hard` deletes it (B4); a file marked *Assume
/// Unchanged* stays as it is (C4). Returns the nested repositories the clean kept under
/// `untracked` ([`repositories_left`]) and those it was kept from deleting
/// ([`kept_repositories`]), and whether anything else was discarded: a file moved to the bin,
/// one `reset` left changed, which `checkout` then restores (its list of *Unstaged changes after
/// reset*, but a gitlink, which neither moves), a gitlink whose staged commit `reset` took back,
/// or one a clean removed.
pub(crate) fn discard_changes_in(
    root: &str,
    restore_tracked: bool,
    untracked: &[String],
) -> AppResult<DiscardedIn> {
    let mut guard = Guard::new(root);
    // The files the index adds, which `HEAD` lacks: their committed version is none, so they go
    // as a discard of files deletes them (`reset` alone would leave them untracked, and a clean
    // keeps an ignored one, B4). The same command tells whether there is a `HEAD`: it fails
    // without one (then `rev-parse` says so).
    let added_to_head = || {
        git_exec(
            root,
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=all",
                "--diff-filter=A",
                "--ita-visible-in-index",
                "HEAD",
            ],
        )
    };
    let (has_head, added_in_head) = if !restore_tracked {
        (
            git_exec(root, &["rev-parse", "--verify", "HEAD"]).is_ok(),
            None,
        )
    } else {
        match added_to_head() {
            Ok(added) => (true, Some(added)),
            Err(_) if git_exec(root, &["rev-parse", "--verify", "HEAD"]).is_ok() => {
                (true, Some(added_to_head()?))
            }
            Err(_) => (false, None),
        }
    };
    let added_files: Vec<String> = match &added_in_head {
        Some(added) => nul_separated(added),
        None if restore_tracked => index_files(root, &[".".to_string()])?,
        None => Vec::new(),
    };
    guard.keep_repositories_holding(&added_files);
    // A file of a bare or broken repository given itself (the list shows the files of an
    // untracked folder one by one with `status.showUntrackedFiles=all`).
    let given_files: Vec<String> = untracked
        .iter()
        .map(|pathspec| plain(pathspec).to_string())
        .collect();
    guard.keep_repositories_holding(&given_files);
    // Whether anything goes: to the bin first, then restored or removed by git.
    let mut anything_else = false;
    if crate::trash::discards_go_to_trash() {
        let changed = if !restore_tracked {
            Vec::new()
        } else if has_head {
            changed_files(root, Some("HEAD"), &[".".to_string()])?
        } else {
            added_files.clone()
        };
        guard.bin_first(changed, &[], untracked, "Nothing was discarded")?;
        anything_else = guard.binned();
    }
    let added = literal_pathspecs(&added_files);
    // Only what is still a file or a link: with a pathspec `git clean` deletes a folder (`-d` or
    // not), and one now where an added file was holds files the discard never listed, ignored
    // ones too under `-x`. Its untracked files are listed on their own.
    let added: Vec<String> = added
        .into_iter()
        .filter(|pathspec| {
            std::fs::symlink_metadata(Path::new(root).join(plain(pathspec)))
                .is_ok_and(|meta| !meta.is_dir())
        })
        .collect();
    refuse_names_not_utf8(root, &added)?;
    if restore_tracked {
        if has_head {
            guard.read_assumed()?;
            let gitlinks = staged_gitlinks(root);
            // `--no-quiet` over a `reset.quiet=true`: its list is what this reads. A gitlink in
            // it (a submodule or an embedded repository at another commit) is left by the
            // `checkout`: not something discarded, unless `reset` took back its staged commit.
            let unstaged = git_exec(
                root,
                &["-c", "core.quotePath=false", "reset", "--no-quiet", "HEAD"],
            )?;
            anything_else |= match &gitlinks {
                Some(gitlinks) => {
                    gitlinks.staged
                        || unstaged
                            .lines()
                            .filter_map(|line| line.split_once('\t'))
                            // A gitlink whose folder is gone is restored by the checkout.
                            .any(|(status, path)| status == "D" || !gitlinks.paths.contains(path))
                }
                None => !unstaged.trim().is_empty(),
            };
            guard.restore(Restore::CheckoutIndex, &[".".to_string()])?;
        } else {
            git_exec(root, &["read-tree", "--empty"])?;
        }
    }
    // Read now the index no longer holds what it added: a folder of a broken repository whose
    // files were staged (`git add -A` takes them, not its `.git`) is untracked only from here.
    guard.keep_repositories_under(untracked)?;
    // `-x` for these files alone: one added with `git add -f` may be ignored, which `clean`
    // keeps otherwise. Each pathspec is one file of the index; none of a kept repository.
    let added: Vec<String> = added
        .into_iter()
        .filter(|pathspec| !guard.in_kept(plain(pathspec)))
        .collect();
    anything_else |= guard.clean(Clean::FilesEvenIgnored, &added)?;
    anything_else |= guard.clean(Clean::Untracked, untracked)?;
    let gone: Vec<String> = added.into_iter().chain(untracked.iter().cloned()).collect();
    remove_folders_left_empty(root, &gone);
    Ok(DiscardedIn {
        kept: repositories_left(root, untracked)?,
        anything_else,
        kept_out: guard.kept.clone(),
        binned: guard.binned(),
    })
}

/// The gitlinks of the index before a `git reset HEAD` ([`discard_changes_in`]).
struct StagedGitlinks {
    /// Their paths.
    paths: HashSet<String>,
    /// Whether one of them records another commit than `HEAD` does at its path (or `HEAD` has
    /// none there): the reset takes that staged change back.
    staged: bool,
}

/// [`StagedGitlinks`], read in process (the index, and `HEAD`'s tree at those paths): no git
/// process. `None` when in-process reads are off or fail: every line of the reset then counts,
/// as before. A gitlink of `HEAD` taken out of the index (`git rm --cached`) is not seen.
fn staged_gitlinks(root: &str) -> Option<StagedGitlinks> {
    if !crate::git::inproc::enabled() {
        return None;
    }
    let index = crate::git::inproc_state::index_gitlinks_with_ids(root).ok()?;
    if index.is_empty() {
        return Some(StagedGitlinks {
            paths: Default::default(),
            staged: false,
        });
    }
    let paths: Vec<&str> = index.iter().map(|(path, _)| path.as_str()).collect();
    let in_head = crate::git::inproc_state::gitlinks(root, &paths).ok()?;
    let staged = index.iter().any(|(path, id)| in_head.get(path) != Some(id));
    Some(StagedGitlinks {
        paths: index.into_iter().map(|(path, _)| path).collect(),
        staged,
    })
}

/// The pathspecs that make `git clean -fd` delete the untracked `files` (relative to `root`, as
/// the repository's status lists them) and nothing else: a folder git lists as untracked as a
/// whole (`ls-files --others --directory`) goes as one pathspec, so a `node_modules` of 20 000
/// files is one `git clean` and one item in the bin, not thousands; the others one by one.
/// A folder goes whole only when it holds one of `files`, every untracked file git finds in it
/// now is one of `files` (`git clean -fd` keeps the ignored ones), and no repository is inside
/// it ([`holds_a_repository`]): git lists nothing of a `.git`, and `clean` deletes one that is
/// not a valid repository (a half-copied clone) and a bare one. Two `git ls-files` for two files
/// or more.
pub(crate) fn untracked_pathspecs(root: &str, files: &[String]) -> AppResult<Vec<String>> {
    if files.len() < 2 {
        return Ok(literal_pathspecs(files));
    }
    let folders: HashSet<String> = nul_separated(&git_exec(
        root,
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--directory",
        ],
    )?)
    .into_iter()
    .filter(|path| path.ends_with('/'))
    .collect();
    // The outermost folder git lists that holds each file, if any.
    let folder_of = |file: &str| -> Option<String> {
        file.match_indices('/')
            .map(|(at, _)| &file[..=at])
            .find(|folder| folders.contains(*folder) && file.len() > folder.len())
            .map(str::to_string)
    };
    let mut candidates: Vec<String> = files.iter().filter_map(|file| folder_of(file)).collect();
    candidates.sort_unstable();
    candidates.dedup();
    let mut whole_candidates = Vec::new();
    for folder in candidates {
        if !holds_a_repository(root, &folder)? {
            whole_candidates.push(folder);
        }
    }
    // What git finds untracked in them now: a folder holding anything not among `files` goes file
    // by file instead.
    let listed: HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut whole: HashSet<String> = whole_candidates.iter().cloned().collect();
    for batch in command_line_batches(&whole_candidates) {
        let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
        let pathspecs = literal_pathspecs(batch);
        args.extend(pathspecs.iter().map(String::as_str));
        for found in nul_separated(&git_exec(root, &args)?) {
            if !listed.contains(found.as_str())
                && let Some(folder) = folder_of(&found)
            {
                whole.remove(&folder);
            }
        }
    }
    let mut pathspecs = Vec::new();
    let mut taken = HashSet::new();
    for file in files {
        match folder_of(file).filter(|folder| whole.contains(folder)) {
            Some(folder) => {
                if taken.insert(folder.clone()) {
                    pathspecs.push(format!(":(literal){folder}"));
                }
            }
            None => pathspecs.push(format!(":(literal){file}")),
        }
    }
    Ok(pathspecs)
}

/// Removes the folders above the files `pathspecs` named (`:(literal)` ones) that are empty now,
/// up to `root`: `git clean` of a file leaves its folder. Only empty folders, each the first time.
pub(crate) fn remove_folders_left_empty(root: &str, pathspecs: &[String]) {
    let root = Path::new(root);
    let mut folders = BTreeSet::new();
    for path in pathspecs
        .iter()
        .filter_map(|p| p.strip_prefix(":(literal)"))
    {
        let mut folder = Path::new(path.trim_end_matches('/')).parent();
        while let Some(dir) = folder.filter(|dir| !dir.as_os_str().is_empty()) {
            if !folders.insert(dir.to_path_buf()) {
                break;
            }
            folder = dir.parent();
        }
    }
    // The deepest first, each once: a folder empty only once all those under it went is tried
    // after them. One that still holds something stays (`remove_dir` refuses it).
    let mut folders: Vec<_> = folders.into_iter().collect();
    folders.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
    for dir in folders {
        let _ = std::fs::remove_dir(root.join(dir));
    }
}

// ---------------------------------------------------------------------------------------------
// The stash that cleans the untracked files.
// ---------------------------------------------------------------------------------------------

/// Why the checkout's autostash must not run here, `None` when it may: `git stash push
/// --include-untracked` (no pathspec: the form that keeps the index of each file) saves what git
/// lists and then resets and cleans the working tree, so it deletes a repository `clean` would
/// delete ([`kept_repositories`], C5) and overwrites a file marked *Assume Unchanged* that has
/// local changes, which it never saved (`git reset --hard` rewrites such a file, the diff of the
/// stash skips it). git's own autostash (`rebase --autostash`) leaves untracked files alone;
/// here the autostash is refused, saying why, and the checkout's refusal stands. One `git
/// ls-files --others --directory`, and only with files marked *Assume Unchanged* one `git
/// hash-object` of them against the index.
pub(crate) fn autostash_refusal(root: &str) -> AppResult<Option<String>> {
    let kept = kept_repositories(root, &[".".to_string()])?;
    let assumed = assumed_with_changes(root)?;
    let mut sentences = Vec::new();
    if !kept.is_empty() {
        let paths: Vec<&String> = kept.iter().map(|kept| &kept.path).collect();
        let (them, is) = if paths.len() == 1 {
            ("it", "a broken or bare repository")
        } else {
            ("them", "broken or bare repositories")
        };
        sentences.push(format!(
            "{} is {is} in an untracked folder, which the stash would delete with all it holds \
             (git cleans the untracked folders once they are stashed), and CtrlGit does not \
             delete repositories: move {them} out of this repository, or commit or stash your \
             changes yourself",
            quoted_names(&paths)
        ));
    }
    if !assumed.is_empty() {
        let paths: Vec<&String> = assumed.iter().collect();
        let (is, it, has) = if paths.len() == 1 {
            ("is", "it", "has")
        } else {
            ("are", "them", "have")
        };
        sentences.push(format!(
            "{} {is} marked Assume Unchanged and {has} local changes, which a stash would \
             overwrite without saving them (git skips such files): turn Assume Unchanged off \
             for {it} (Locally Ignored Files), or commit your changes yourself",
            quoted_names(&paths)
        ));
    }
    Ok((!sentences.is_empty()).then(|| {
        format!(
            "CtrlGit did not stash your changes to check out: {}.",
            sentences.join("; and ")
        )
    }))
}

/// The files marked *Assume Unchanged* whose content on disk is not the one the index records:
/// local changes no `git status` lists. One `git hash-object --stdin-paths` (with the
/// attributes' filters, as git stores the file) against one `git ls-files --stage`; nothing
/// without such a file.
fn assumed_with_changes(root: &str) -> AppResult<Vec<String>> {
    let (assumed, odd): (Vec<String>, Vec<String>) = assume_unchanged_files(root)?
        .into_iter()
        .partition(|path| !path.contains(['\n', '\r']) && !path.starts_with('"'));
    // A name `hash-object --stdin-paths` can't read as written (a line break, a leading quote)
    // counts as changed: the autostash is refused rather than risking its changes.
    if assumed.is_empty() {
        return Ok(odd);
    }
    let mut recorded = std::collections::HashMap::new();
    for batch in command_line_batches(&literal_pathspecs(&assumed)) {
        let mut args = vec!["ls-files", "-z", "--stage", "--"];
        args.extend(batch.iter().map(String::as_str));
        // `<mode> <id> <stage>\t<path>`
        for entry in git_exec(root, &args)?.split('\0') {
            if let Some((meta, path)) = entry.split_once('\t')
                && let Some(id) = meta.split(' ').nth(1)
            {
                recorded.insert(path.to_string(), id.to_string());
            }
        }
    }
    let (on_disk, gone): (Vec<String>, Vec<String>) = assumed.into_iter().partition(|path| {
        std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.is_file())
    });
    // A file deleted from the disk: its deletion is a local change the stash does not save.
    let mut changed = gone;
    changed.extend(odd);
    if !on_disk.is_empty() {
        let mut input = on_disk.join("\n");
        input.push('\n');
        let hashed = git_exec_stdin(root, &["hash-object", "--stdin-paths"], &input)?;
        changed.extend(
            on_disk
                .into_iter()
                .zip(hashed.lines())
                .filter(|(path, hash)| recorded.get(path).map(String::as_str) != Some(hash.trim()))
                .map(|(path, _)| path),
        );
    }
    changed.sort();
    Ok(changed)
}

/// The checkout's autostash: `git stash push --include-untracked -m <message>`, run once
/// [`autostash_refusal`] said nothing stands in its way.
pub(crate) fn autostash_push(root: &str, message: &str) -> AppResult<String> {
    git_exec(
        root,
        &["stash", "push", "--include-untracked", "-m", message],
    )
}

// ---------------------------------------------------------------------------------------------
// Submodules: `deinit` and the bin of a deleted submodule's clone.
// ---------------------------------------------------------------------------------------------

/// `git submodule deinit [-f] -- <pathspec>` in `root`, the one place it runs (code review
/// 2026-11-26, merge of wave 1, U5). git deletes the submodule's working tree with all it holds
/// (`remove_dir_recursively`, nested repositories too): with `force` its changed, untracked,
/// ignored and *Assume Unchanged* files; without, it refuses when `git rm -n` would (changed and
/// untracked files), and still deletes the ignored files and those marked *Assume Unchanged*,
/// which no status lists. Its history stays in the parent's Git directory (a `.git` folder is
/// moved there first). What goes is said before: [`deleted_unlisted`] for what a status does not
/// show.
///
/// A submodule nested in it whose `.git` is a folder (added from a repository already there)
/// holds its history in its working tree, and `deinit -f` deletes it with the rest (git moves
/// only the submodule's own `.git` folder): `git submodule absorbgitdirs` first moves every one
/// of them into the Git directory, where git keeps a clone (counter-review of phase 5b). Only
/// for a submodule checked out; a failure stops before anything is deleted.
pub(crate) fn deinit_submodule(root: &str, path: &str, force: bool) -> AppResult<()> {
    let pathspec = format!(":(literal){path}");
    if Path::new(root).join(path).join(".git").exists() {
        git_exec(root, &["submodule", "absorbgitdirs", "--", &pathspec])?;
    }
    let mut args = vec!["submodule", "deinit"];
    if force {
        args.push("-f");
    }
    args.extend(["--", &pathspec]);
    git_exec(root, &args).map(|_| ())
}

/// What `git submodule deinit -f` of the submodule checked out at `root` deletes that no `git
/// status` there lists: its ignored files and folders (`git ls-files --others --ignored
/// --exclude-standard --directory`, a folder counted once), and its files marked *Assume
/// Unchanged* whose content is not the one the index records ([`assumed_with_changes`]; one
/// already deleted from the disk loses nothing more). For the confirmation of *Delete
/// Submodule…* (U5). Two git commands, one more for the *Assume Unchanged* files when there are
/// some; read on a thread, when the dialog opens.
pub(crate) fn deleted_unlisted(root: &str) -> AppResult<(usize, usize)> {
    let ignored = nul_separated(&git_exec(
        root,
        &[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ],
    )?)
    .len();
    let assumed = assumed_with_changes(root)?
        .into_iter()
        .filter(|path| std::fs::symlink_metadata(Path::new(root).join(path)).is_ok())
        .count();
    Ok((ignored, assumed))
}

/// The clone of a deleted submodule (`folder`, in the parent's Git directory) moved to the bin
/// whole, the one place outside a discard that the bin is handed something (U5). The caller has
/// checked that `folder` is that submodule's clone and holds no other one
/// ([`super::submodule::submodule_clone_to_delete`]).
pub(crate) fn bin_submodule_clone(folder: &Path) -> Result<(), String> {
    crate::trash::move_to_trash(&[folder.to_path_buf()])
}

/// `git submodule update --checkout -- <pathspecs>` in `root` (`:(literal)` ones): the
/// submodules a discard puts back at the commit the index records, the one place it runs (U5).
/// git's checkout there refuses to overwrite an untracked file or a file marked *Assume
/// Unchanged* with changes (`would be overwritten`); the callers check first that it costs none
/// of the submodule's work (`why_a_submodule_stays`, `untracked_in_the_way`). The files git could
/// not update are said ([`super::partial::submodule_update_step`]).
pub(crate) fn put_submodules_back(root: &str, pathspecs: &[String]) -> AppResult<String> {
    let mut args = vec!["submodule", "update", "--checkout", "--"];
    args.extend(pathspecs.iter().map(String::as_str));
    super::partial::submodule_update_step(root, &args, None)
}
