//! Untracked files a rebase tracks only on its way, set aside while it runs and put back once
//! it is over.
//!
//! A rebase replays commits one by one. When a replayed commit tracks a path that a later one
//! stops tracking, and the working tree has an untracked file there, git stops at the first
//! commit ("untracked working tree files would be overwritten by merge"), or, when the file is
//! ignored, overwrites it without a word and deletes it at the commit that stopped tracking it.
//! The common case: a folder the branch's first commits tracked and a later one ignored (build
//! output, `node_modules`), still on disk. The rebase's result does not track those files, yet
//! git cannot get there without them gone. CtrlGit gets through and leaves them where they
//! were: before the rebase starts, those files, and only those, move into the
//! Git directory (`ctrlgit-set-aside/<n>/files/`), and when no rebase is in progress any more
//! (finished, aborted, from CtrlGit or a terminal) each goes back to its place if the place is
//! free.
//!
//! Everything else is left to git, as git does it: a file at a path the result still tracks
//! (one the base tracks, or a commit adds for good) is refused, or overwritten when ignored, as a
//! checkout does. Only the paths whose last change among the replayed commits is a deletion
//! are set aside.

use super::*;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The folder of the (per-worktree) Git directory where the files wait.
pub const SET_ASIDE_DIR: &str = "ctrlgit-set-aside";
/// In a run's folder: the paths set aside, from the top, each ended by a NUL.
const LIST: &str = "list";
/// In a run's folder: the files themselves, at their paths.
const FILES: &str = "files";
/// In a run's folder: written once its files were put back but some could not be; the run is
/// then left alone, its files where the message said.
const KEPT: &str = "kept";

/// The commits a rebase replays, in the order it replays them: `git log` revisions (a range
/// `base..branch`, or the commit ids of a plan with `no_walk`).
pub struct Replay {
    /// The commit the rebase replays onto, when it is not `HEAD`.
    pub base: Option<String>,
    pub revisions: Vec<String>,
    pub no_walk: bool,
    /// A symmetric range `onto...branch` whose commits the base already has (the same patch)
    /// are left out, as `git rebase` leaves them out (`--cherry-pick --right-only`).
    pub skip_applied: bool,
    /// How many of the first commits git may fast-forward over instead of replaying them, each
    /// while its parent is where the rebase stands (`skip_unnecessary_picks`): every one for a
    /// rebase, the leading plain `pick`s of a plan (a line after one, `exec` or `update-ref`,
    /// ends it after that commit).
    pub fast_forward: usize,
}

/// What [`restore_set_aside`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Restored {
    /// Files put back in their place, or dropped because their place holds the same content.
    pub put_back: usize,
    /// Which files stayed in the Git directory, why, and where: `None` when none did.
    pub kept: Option<String>,
}

/// Moves into the Git directory the untracked files (ignored or not) that `replay` tracks only
/// on its way, and returns how many it moved. Best effort: what cannot be read stays, and git
/// says what it says about it. A file found there that cannot be moved (another program has it
/// open on Windows) puts back what was moved and refuses ([`AppError::Refused`]): git would
/// stop at the commit that tracks it, and a Continue once that program lets go of it would
/// write over it, then delete it. A folder is never moved, nor a file inside a nested
/// repository or below a symbolic link, nor one whose name differs in case from the path, nor
/// one the index tracks in another case (a case-insensitive file system).
pub fn set_aside_for_replay(root: &str, replay: &Replay) -> AppResult<usize> {
    let candidates = tracked_on_the_way(root, replay)?;
    if candidates.is_empty() {
        return Ok(0);
    }
    let top = Path::new(root);
    let mut disk = Disk::new(top);
    refuse_a_name_not_utf8(root, &candidates)?;
    // On disk first: the index is read only for the few files a rebase finds there.
    let on_disk: Vec<String> = candidates
        .into_iter()
        .filter(|path| disk.untracked_file_at(path))
        .collect();
    if on_disk.is_empty() {
        return Ok(0);
    }
    // From here on a failure stops the rebase: git would write over these files, and delete them.
    let tracked =
        tracked_among(root, &on_disk).map_err(|error| not_set_aside(root, &on_disk, error))?;
    // Tracked in another case only when the file system finds the index's spelling: with it
    // deleted, the file on disk is another one (`core.ignoreCase` on a case-sensitive file
    // system), which git would write over.
    let in_the_way: Vec<&String> = on_disk
        .iter()
        .filter(|path| {
            !(tracked_at(&tracked, &mut disk, path)
                && tracked.get(*path).is_some_and(|spelling| {
                    spelling == *path || std::fs::symlink_metadata(top.join(spelling)).is_ok()
                }))
        })
        .collect();
    if in_the_way.is_empty() {
        return Ok(0);
    }
    let not_moved = |error| {
        let files: Vec<String> = in_the_way.iter().map(|path| path.to_string()).collect();
        not_set_aside(root, &files, error)
    };
    let run = new_run_dir(root).map_err(not_moved)?;
    // The list first: if CtrlGit stops halfway, what was moved is still found.
    let mut list = Vec::new();
    for path in &in_the_way {
        list.extend_from_slice(path.as_bytes());
        list.push(0);
    }
    if let Err(error) = std::fs::write(run.join(LIST), list) {
        let _ = std::fs::remove_dir_all(&run);
        return Err(not_moved(error.into()));
    }
    let files = run.join(FILES);
    let mut moved = 0;
    let mut held = Vec::new();
    for path in in_the_way {
        let aside = files.join(path);
        let folder = match aside.parent() {
            Some(parent) => std::fs::create_dir_all(parent),
            None => Ok(()),
        };
        match folder.and_then(|()| move_file(&top.join(path), &aside)) {
            Ok(()) => moved += 1,
            // Gone meanwhile, or what is never copied across file systems (a symbolic link on
            // Windows, a FIFO): left to git, as before.
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound || is_left_to_git(&error) => {}
            Err(error) => held.push((path.clone(), error)),
        }
    }
    if !held.is_empty() {
        // git would stop at the commit that tracks it ("unable to unlink", "would be
        // overwritten"); once the program lets go of it, a Retry in *File in Use* or a Continue
        // writes over an ignored one and deletes it with the commit that stops tracking it. The
        // rebase does not start.
        let mut message = held_message(&held);
        if let Some(back) = said(root, restore_unlocked(root)) {
            message.push('\n');
            message.push_str(&upper_first(&back));
        }
        return Err(AppError::Refused(message));
    }
    if moved == 0 {
        let _ = std::fs::remove_dir_all(&run);
    }
    Ok(moved)
}

/// Refuses a rebase with an untracked file in its way whose name is not UTF-8, read with `�`: it can't
/// be moved by that name, was found nowhere on disk, and git deleted it. Nothing is read without
/// such a name among `candidates`, nor git asked unless one is on disk.
fn refuse_a_name_not_utf8(root: &str, candidates: &[String]) -> AppResult<()> {
    let mut disk = super::index::DiskReadAs::new(root);
    let there: Vec<&String> = candidates
        .iter()
        .filter(|path| disk.at(path).is_some())
        .collect();
    if there.is_empty() {
        return Ok(());
    }
    let listed = git_exec_bytes(root, &["ls-files", "-z", "--cached", "--full-name"])?;
    let tracked: HashSet<String> = listed
        .split(|byte| *byte == 0)
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect();
    match there.into_iter().find(|path| !tracked.contains(*path)) {
        Some(path) => Err(AppError::Refused(format!(
            "Nothing was rebased: '{path}' is in the rebase's way, and has a name that is not valid \
             UTF-8, which CtrlGit can't set aside: git would delete it. Rename it or move it away, \
             then rebase again."
        ))),
        None => Ok(()),
    }
}

/// The refusal of a rebase when the files in its way can't be read (`error`): git would write over
/// them. A *Cancel* stays a *Cancel*.
fn not_looked_at(error: AppError) -> AppError {
    let said = error.to_string();
    if crate::git::exec::is_cancelled(&said) {
        return error;
    }
    AppError::Refused(format!(
        "Nothing was rebased: CtrlGit could not read which untracked files are in the rebase's way \
         ({said}). Try again."
    ))
}

/// The refusal of a rebase when nothing can be set aside (`error`): `files` are in its way, and the
/// folder they go in can't be written. A *Cancel* stays a *Cancel*.
fn not_set_aside(root: &str, files: &[String], error: AppError) -> AppError {
    if crate::git::exec::is_cancelled(&error.to_string()) {
        return error;
    }
    let (is, it) = match files.len() {
        1 => ("is", "it"),
        _ => ("are", "them"),
    };
    let names: Vec<&String> = files.iter().collect();
    let folder = set_aside_base(root).unwrap_or_else(|| PathBuf::from(SET_ASIDE_DIR));
    AppError::Refused(format!(
        "Nothing was rebased: {} {is} in the rebase's way, and CtrlGit could not set {it} aside in \
         '{}' ({error}): git would delete {it}. Fix what the error says, or move {it} away, then \
         rebase again.",
        super::working_tree_guard::quoted_names(&names),
        folder.display()
    ))
}

/// The refusal of a rebase whose files in the way could not be set aside: the first three, as a
/// restore names the files it kept, then what to do, and why each failed last. The names come
/// first: the status bar shows the start of the line.
fn held_message(held: &[(String, std::io::Error)]) -> String {
    let shown = &held[..held.len().min(3)];
    let mut names: Vec<String> = shown.iter().map(|(path, _)| format!("'{path}'")).collect();
    let names = if held.len() > shown.len() {
        format!("{} and {} more", names.join(", "), held.len() - shown.len())
    } else {
        let last = names.pop().unwrap_or_default();
        match names.is_empty() {
            true => last,
            false => format!("{} and {last}", names.join(", ")),
        }
    };
    let (verb, them) = if held.len() == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    };
    // On Windows the usual cause is another program holding the file; elsewhere a read-only
    // folder or a full disk, which the error names.
    let what_to_do = if cfg!(windows) {
        format!("Close the program that has {them} open, or fix what the error says")
    } else {
        "Fix what the error says".to_string()
    };
    let why: Vec<String> = shown
        .iter()
        .map(|(path, error)| format!("'{path}': {error}"))
        .collect();
    format!(
        "Nothing was rebased: {names} {verb} in the rebase's way and could not be set aside. {what_to_do}, then rebase again ({}).",
        why.join("; ")
    )
}

/// Why a file in the rebase's way is left where it is, for git: what is never copied across file
/// systems. A type of its own, so that no error the system gives (an `Unsupported` from a file
/// system that cannot set permissions, say) is taken for it and lets a file through unsaid.
#[derive(Debug)]
struct LeftToGit(&'static str);

impl std::fmt::Display for LeftToGit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for LeftToGit {}

fn left_to_git(why: &'static str) -> std::io::Error {
    std::io::Error::other(LeftToGit(why))
}

fn is_left_to_git(error: &std::io::Error) -> bool {
    error.get_ref().is_some_and(|inner| inner.is::<LeftToGit>())
}

/// One lock per Git directory, held while files are set aside and the rebase that needs them
/// runs, and while they are put back: a refresh that sees a rebase end never puts them back at
/// the same time as the job that ran it, nor between their setting aside and the start of the
/// rebase. Other repositories are not held up.
fn set_aside_lock(root: &str) -> Arc<Mutex<()>> {
    lock_at(set_aside_base(root).unwrap_or_else(|| PathBuf::from(root)))
}

/// The lock of the set-aside folder `key`.
fn lock_at(key: PathBuf) -> Arc<Mutex<()>> {
    static LOCKS: Mutex<Option<HashMap<PathBuf, Arc<Mutex<()>>>>> = Mutex::new(None);
    LOCKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(key)
        .or_default()
        .clone()
}

fn hold(lock: &Mutex<()>) -> MutexGuard<'_, ()> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `rebase` (a git command that starts a rebase) with the untracked files `replay` tracks
/// only on its way set aside, and puts them back if it is over when it returns (finished, or
/// refused before starting). Returns its result and what [`restore_set_aside`] says of files
/// it could not put back. With an operation already in progress nothing is set aside: git
/// refuses the rebase, and the files would wait for that other operation.
pub(crate) fn with_files_set_aside<T>(
    root: &str,
    replay: &Replay,
    rebase: impl FnOnce() -> AppResult<T>,
) -> (AppResult<T>, Option<String>) {
    let lock = set_aside_lock(root);
    let _held = hold(&lock);
    if crate::git::gitdir::detect_operation(Path::new(root)).is_some() {
        return (rebase(), None);
    }
    // What an earlier rebase left aside goes back first: this one, and git's checks, see the
    // working tree as it is.
    let earlier = said(root, restore_unlocked(root));
    // A file that is in the way and cannot be moved (held open on Windows), or a folder to move
    // it in that can't be written, stops the rebase before it starts.
    if let Err(error) = set_aside_for_replay(root, replay) {
        return (Err(error), earlier);
    }
    let result = rebase();
    let now = said(root, restore_unlocked(root));
    let kept = match (earlier, now) {
        (Some(earlier), Some(now)) => Some(format!("{earlier} {}", upper_first(&now))),
        (earlier, now) => earlier.or(now),
    };
    (result, kept)
}

/// `error`, with what [`restore_set_aside`] said after it, if anything: the same kind of error.
pub(crate) fn error_with_kept(error: AppError, kept: Option<String>) -> AppError {
    let Some(kept) = kept else {
        return error;
    };
    let kept = upper_first(&kept);
    match error {
        AppError::GitError(message) => AppError::GitError(format!("{message}\n{kept}")),
        AppError::Refused(message) => AppError::Refused(format!("{message}\n{kept}")),
        AppError::PartlyDone(message) => AppError::PartlyDone(format!("{message}\n{kept}")),
        other => AppError::General(format!("{other}\n{kept}")),
    }
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What a restore says of the files it left, its failure included: files left in the Git
/// directory are never passed over in silence.
pub(crate) fn said(root: &str, restored: AppResult<Restored>) -> Option<String> {
    match restored {
        Ok(restored) => restored.kept,
        Err(error) => Some(format!(
            "the untracked files{}{error}): they are in {}.",
            super::SET_ASIDE_NOT_ALL_BACK,
            set_aside_base(root).map_or_else(
                || SET_ASIDE_DIR.to_string(),
                |base| base.display().to_string()
            )
        )),
    }
}

/// Puts back the files set aside for a rebase, once none is in progress (nothing while one is,
/// or when nothing waits). A file whose place holds the same content is dropped; one whose
/// place holds another file, is tracked, or that cannot be moved stays in the Git directory,
/// and [`Restored::kept`] says which and where.
pub fn restore_set_aside(root: &str) -> AppResult<Restored> {
    let lock = set_aside_lock(root);
    let _held = hold(&lock);
    restore_unlocked(root)
}

fn restore_unlocked(root: &str) -> AppResult<Restored> {
    let top = Path::new(root);
    let Some(base) = set_aside_base(root) else {
        return Ok(Restored::default());
    };
    if !is_a_folder(&base) || crate::git::gitdir::rebase_in_progress(top) {
        return Ok(Restored::default());
    }
    let mut put_back = 0;
    let mut kept_all = Kept::default();
    let git_folders = git_folders(top);
    for run in pending_runs(&base) {
        let files = run.join(FILES);
        let ours = |list: &Vec<String>| {
            let folders: HashSet<&Path> = (list.iter())
                .filter_map(|path| Path::new(path).parent())
                .collect();
            !folders
                .iter()
                .any(|folder| is_in_one_of(&git_folders, &top.join(folder)))
        };
        let Some(listed) = listed_in(&run).filter(ours) else {
            // Nothing says what the folder holds: left as it is, never deleted.
            mark_kept(&run, "");
            continue;
        };
        let paths: Vec<String> = listed
            .into_iter()
            .filter(|path| std::fs::symlink_metadata(files.join(path)).is_ok())
            .collect();
        let missing: Vec<String> = paths
            .iter()
            .filter(|path| std::fs::symlink_metadata(top.join(path)).is_err())
            .cloned()
            .collect();
        let tracked = if missing.is_empty() {
            HashMap::new()
        } else {
            tracked_among(root, &missing)?
        };
        let mut kept = Vec::new();
        let mut folders = HashSet::new();
        let mut disk = Disk::new(top);
        // A file set aside by another run never comes back among the hooks: it is named instead.
        let hooks = match runs_of_this_process().remove(&run) {
            true => Vec::new(),
            false => hooks_folders(root),
        };
        for path in paths {
            let aside = files.join(&path);
            let target = top.join(&path);
            if hooks.iter().any(|hooks| is_below(hooks, &target)) {
                kept_all.hooks += 1;
                kept.push(path);
            } else if std::fs::symlink_metadata(&target).is_ok() {
                if same_content(&aside, &target) {
                    let _ = std::fs::remove_file(&aside);
                    put_back += 1;
                } else {
                    kept_all.taken += 1;
                    kept.push(path);
                }
            } else if tracked_at(&tracked, &mut disk, &path) {
                kept_all.tracked += 1;
                kept.push(path);
            } else {
                let placed = if plain_folders_to(top, &path, &mut folders)
                    && target
                        .parent()
                        .is_some_and(|parent| std::fs::create_dir_all(parent).is_ok())
                {
                    place_back(&aside, &target)
                } else {
                    Err(std::io::Error::other("not a plain folder"))
                };
                match placed {
                    Ok(()) => put_back += 1,
                    // A file that appeared there meanwhile.
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        kept_all.taken += 1;
                        kept.push(path);
                    }
                    Err(_) => {
                        kept_all.failed += 1;
                        kept.push(path);
                    }
                }
            }
        }
        if kept.is_empty() {
            let _ = std::fs::remove_dir_all(&run);
        } else {
            remove_empty_folders(&files);
            mark_kept(&run, &kept.join("\n"));
            kept_all.runs.push((files, kept));
        }
    }
    let _ = std::fs::remove_dir(&base);
    Ok(Restored {
        put_back,
        kept: kept_all.message(),
    })
}

/// The files the run in the folder `run` set aside, as its list names them; `None` without a list, or
/// with one CtrlGit did not write: it lists files of the working tree, and keeps them in a folder of
/// its own, neither of them reached through a link.
fn listed_in(run: &Path) -> Option<Vec<String>> {
    let (list, files) = (run.join(LIST), run.join(FILES));
    let is_file = std::fs::symlink_metadata(&list).is_ok_and(|meta| meta.is_file());
    if !is_file {
        return None;
    }
    // CtrlGit stopped after the list, before it moved the first file: nothing is there.
    if std::fs::symlink_metadata(&files).is_err() {
        return Some(Vec::new());
    }
    if !is_a_folder(&files) {
        return None;
    }
    let mut plain = HashSet::new();
    crate::git::gitdir::regular_bytes(&list)
        .ok()?
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .map(|path| {
            let ours = super::is_a_path_of_the_working_tree(&path)
                && plain_folders_to(&files, &path, &mut plain);
            ours.then_some(path)
        })
        .collect()
}

/// The Git folders of the working tree at `top`, its own and the shared one, as the disk names them.
fn git_folders(top: &Path) -> Vec<PathBuf> {
    crate::git::gitdir::resolve_git_dirs(top)
        .into_iter()
        .flat_map(|dirs| [dirs.git_dir, dirs.common_dir])
        .filter_map(|dir| dir.canonicalize().ok())
        .collect()
}

/// Whether `folder`, or the nearest folder above it that is there, is in one of `git_folders`: asked to
/// the disk, as a Git folder may have any name (a `.git` file says where it is), and a name another
/// spelling (`GIT~2` on Windows).
fn is_in_one_of(git_folders: &[PathBuf], folder: &Path) -> bool {
    folder
        .ancestors()
        .find_map(|above| above.canonicalize().ok())
        .is_some_and(|real| git_folders.iter().any(|dir| real.starts_with(dir)))
}

/// The runs this CtrlGit set aside, of any repository.
fn runs_of_this_process() -> MutexGuard<'static, HashSet<PathBuf>> {
    static RUNS: std::sync::LazyLock<Mutex<HashSet<PathBuf>>> =
        std::sync::LazyLock::new(Mutex::default);
    RUNS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folder `core.hooksPath` names, from the top of the working tree when it is relative, and with husky
/// 9 (`.husky/_`) the one above it, whose scripts its hooks run: at the top of the working tree, each hook's
/// alone. None when it is not set: the hooks are then in the Git folder, where nothing is put back.
fn hooks_folders(root: &str) -> Vec<PathBuf> {
    let asked = |args: &[&str]| git_exec(root, args).map(|set| set.trim().to_string());
    let named = asked(&["config", "--type=path", "--get", "core.hooksPath"]);
    let named = match named {
        Ok(set) if !set.is_empty() => Ok(set),
        // Not set, or an optional folder (`:(optional)`) that is not there yet: git gives nothing for it.
        _ => asked(&["config", "--get", "core.hooksPath"]),
    };
    let named = named.unwrap_or_default();
    let set = named.strip_prefix(":(optional)").unwrap_or(&named);
    if set.is_empty() {
        return Vec::new();
    }
    let top = Path::new(root);
    let folder = top.join(crate::ssh::expand_home(set));
    let mut folders = vec![folder.clone()];
    if folder.file_name().is_some_and(|name| name == "_")
        && let Some(above) = folder.parent()
    {
        match is_below(above, top) {
            false => folders.push(above.to_path_buf()),
            true => folders.extend(crate::trust::HOOK_NAMES.iter().map(|hook| above.join(hook))),
        }
    }
    folders
}

/// Whether `file` is, or is in, `folder`, neither of them there yet perhaps: the names on disk of what is
/// there, and the case of letters aside.
fn is_below(folder: &Path, file: &Path) -> bool {
    let named = |path: &Path| -> PathBuf {
        let there = path
            .ancestors()
            .find_map(|above| Some((above.canonicalize().ok()?, path.strip_prefix(above).ok()?)));
        let whole = there.map_or_else(|| path.to_path_buf(), |(above, rest)| above.join(rest));
        // `./hooks/` too.
        let plain: PathBuf = (whole.components())
            .filter(|part| !matches!(part, std::path::Component::CurDir))
            .collect();
        PathBuf::from(plain.to_string_lossy().to_lowercase())
    };
    named(file).starts_with(named(folder))
}

/// Whether `path` is a folder itself, not a link to one.
fn is_a_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Says that the files of `run` stay there: [`pending_runs`] passes it over. A file of its own, never
/// written over what is there.
fn mark_kept(run: &Path, names: &str) {
    use std::io::Write;
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(run.join(KEPT))
        .and_then(|mut file| file.write_all(names.as_bytes()));
}

/// Whether files wait to be put back: one look at the Git directory, for the refresh that sees
/// a rebase end.
pub fn has_set_aside(root: &str) -> bool {
    set_aside_base(root).is_some_and(|base| !pending_runs(&base).is_empty())
}

/// Runs `remove` (`git worktree remove` of the linked worktree at `worktree`, which deletes its
/// Git directory) once the files set aside for a rebase there are put back, and refuses it
/// while some are still in that Git directory (a rebase in progress there, or copies a restore
/// kept). Files put back are the working tree's again, for git to keep or remove as it does any
/// untracked file. Held under the lock of that Git directory, so no rebase there sets files
/// aside in between.
///
/// A worktree whose folder is gone is found by its Git directory in `root`'s (the files set
/// aside there may be the last copy), and the main worktree is left to git, which refuses it.
pub fn removing_worktree<T>(
    root: &str,
    worktree: &Path,
    remove: impl FnOnce() -> AppResult<T>,
) -> AppResult<T> {
    let Some(admin) = linked_git_dir(root, worktree) else {
        return remove();
    };
    let base = admin.join(SET_ASIDE_DIR);
    let lock = lock_at(base.clone());
    let _held = hold(&lock);
    if let Some(top) = worktree.to_str()
        && worktree.is_dir()
        && !pending_runs(&base).is_empty()
    {
        // Best effort: what stays is said below, and a failed read never blocks the removal.
        let _ = restore_unlocked(top);
    }
    if files_left(&base) {
        return Err(AppError::Refused(format!(
            "Nothing was removed: untracked files set aside for a rebase in '{}' are still in {}, which the removal would delete. Finish or abort the rebase there, or move them out of that folder (or delete it), then remove the worktree.",
            worktree.display(),
            base.display()
        )));
    }
    remove()
}

/// The Git directory of the linked worktree at `worktree`, also when its folder is gone; `None`
/// for the main worktree, and for one `root`'s repository does not have.
pub(super) fn linked_git_dir(root: &str, worktree: &Path) -> Option<PathBuf> {
    match crate::git::gitdir::resolve_git_dirs(worktree) {
        Some(dirs) if dirs.git_dir == dirs.common_dir => None,
        Some(dirs) => Some(dirs.git_dir),
        None => admin_folder_of(root, worktree),
    }
}

/// The Git directories `git worktree prune` deletes: those of the linked worktrees whose folder is
/// gone, or whose `gitdir` file is missing or empty; never a locked one.
pub(super) fn pruned_worktrees(root: &str) -> Vec<PathBuf> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Vec::new();
    };
    let Ok(admins) = std::fs::read_dir(dirs.common_dir.join("worktrees")) else {
        return Vec::new();
    };
    let mut pruned: Vec<PathBuf> = admins
        .flatten()
        .map(|entry| entry.path())
        .filter(|admin| {
            // A file left there by a file manager is none.
            admin.is_dir()
                && !admin.join("locked").exists()
                && worktree_named_by(admin)
                    .is_none_or(|dot_git| std::fs::symlink_metadata(dot_git).is_err())
        })
        .collect();
    pruned.sort();
    pruned
}

/// Before `git worktree prune` deletes the Git directories `pruned`: refused while one of them holds files
/// set aside for a rebase, the last copy of them. Not `git gc`'s own prune.
pub(super) fn keep_files_set_aside(pruned: &[PathBuf]) -> AppResult<()> {
    match pruned.iter().find_map(|admin| files_set_aside_in(admin)) {
        None => Ok(()),
        Some(base) => Err(AppError::Refused(format!(
            "Nothing was pruned: untracked files set aside for a rebase in a worktree whose folder is gone are still in {}, which pruning would delete. Move them out of that folder (or delete it), then prune again.",
            base.display()
        ))),
    }
}

/// The folder of the files set aside for a rebase that the Git directory `admin` still holds.
pub(super) fn files_set_aside_in(admin: &Path) -> Option<PathBuf> {
    let base = admin.join(SET_ASIDE_DIR);
    (base.is_dir() && runs_holding_files(&base, false)).then_some(base)
}

/// The `.git` of the worktree a linked worktree's Git directory `admin` names in its `gitdir`
/// file, a relative one (`worktree.useRelativePaths`) read from `admin` as git reads it; `None`
/// when the file is missing or empty.
pub(super) fn worktree_named_by(admin: &Path) -> Option<PathBuf> {
    let named = crate::git::gitdir::state_text(&admin.join("gitdir")).ok()?;
    let named = named.trim_end_matches(['\r', '\n']);
    (!named.is_empty()).then(|| admin.join(named))
}

/// The Git directory of the linked worktree at `worktree` among those of `root`'s repository:
/// the one whose `gitdir` file names `<worktree>/.git`, both read as real paths (symbolic links
/// and `..` resolved as far as the disk has them). For a worktree whose folder is gone.
fn admin_folder_of(root: &str, worktree: &Path) -> Option<PathBuf> {
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root))?;
    let wanted = real_path_forgiving(&worktree.join(".git"));
    std::fs::read_dir(dirs.common_dir.join("worktrees"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|admin| {
            worktree_named_by(admin).is_some_and(|named| real_path_forgiving(&named) == wanted)
        })
}

/// `path` with its longest existing part made real (`canonicalize`) and the rest appended with
/// `.` and `..` resolved by name, as git's `strbuf_realpath_forgiving`.
fn real_path_forgiving(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut existing = path;
    loop {
        if let Ok(real) = existing.canonicalize() {
            let mut out = real;
            for part in rest.iter().rev() {
                match part {
                    std::path::Component::ParentDir => {
                        out.pop();
                    }
                    std::path::Component::CurDir => {}
                    part => out.push(part),
                }
            }
            return out;
        }
        match (existing.parent(), existing.components().next_back()) {
            (Some(parent), Some(last)) => {
                rest.push(last);
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Whether a file is still set aside under `base`: a run whose `files` folder holds none (its
/// copies moved out by hand) is removed, so it no longer stands in the way. What a file
/// manager leaves in a folder it showed (`.DS_Store`, `Thumbs.db`, `desktop.ini`) is no file
/// of the user's; a folder that cannot be read counts as holding one.
fn files_left(base: &Path) -> bool {
    runs_holding_files(base, true)
}

/// Whether a run under `base` holds a file of the user's; with `clean`, the runs that hold
/// none are removed, and `base` with them when it is left empty.
fn runs_holding_files(base: &Path, clean: bool) -> bool {
    fn manager_file(name: &std::ffi::OsStr) -> bool {
        matches!(
            name.to_str(),
            Some(".DS_Store" | "Thumbs.db" | "desktop.ini")
        )
    }
    fn holds_a_file(folder: &Path) -> bool {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => return error.kind() != std::io::ErrorKind::NotFound,
        };
        entries.into_iter().any(|entry| {
            let Ok(entry) = entry else {
                return true;
            };
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => holds_a_file(&entry.path()),
                Ok(_) => !manager_file(&entry.file_name()),
                Err(_) => true,
            }
        })
    }
    // A link is no folder CtrlGit made: what it leads to is not looked at, nor cleaned.
    if std::fs::symlink_metadata(base).is_ok_and(|meta| meta.is_symlink()) {
        return false;
    }
    let runs = match std::fs::read_dir(base) {
        Ok(runs) => runs,
        Err(error) => return error.kind() != std::io::ErrorKind::NotFound,
    };
    let mut left = false;
    for run in runs {
        let Ok(run) = run else {
            left = true;
            continue;
        };
        let path = run.path();
        if is_a_folder(&path) {
            if holds_a_file(&path.join(FILES)) {
                left = true;
            } else if clean {
                let _ = std::fs::remove_dir_all(&path);
            }
        } else if !manager_file(&run.file_name()) {
            left = true;
        } else if clean {
            let _ = std::fs::remove_file(&path);
        }
    }
    if clean {
        let _ = std::fs::remove_dir(base);
    }
    left
}

/// The folder where files set aside for a rebase in the worktree at `worktree` wait (to be put
/// back, or kept by a restore), for the question before its removal: one look at its Git
/// directory, nothing changed.
pub fn set_aside_waiting(worktree: &str) -> Option<PathBuf> {
    let base = set_aside_base(worktree)?;
    (base.is_dir() && runs_holding_files(&base, false)).then_some(base)
}

/// The files a restore left in the Git directory, and why.
#[derive(Default)]
struct Kept {
    runs: Vec<(PathBuf, Vec<String>)>,
    /// Their place holds another file.
    taken: usize,
    /// The index tracks their path now (a file the branch tracks, deleted from the disk).
    tracked: usize,
    /// They could not be moved back (a file in use, a folder git or a link put in the way).
    failed: usize,
    /// git would run them (`core.hooksPath`), and this CtrlGit did not set them aside.
    hooks: usize,
}

impl Kept {
    fn message(&self) -> Option<String> {
        let count = self.taken + self.tracked + self.failed + self.hooks;
        if count == 0 {
            return None;
        }
        let names: Vec<String> = self
            .runs
            .iter()
            .flat_map(|(_, paths)| paths.iter())
            .take(3)
            .map(|path| format!("'{path}'"))
            .collect();
        let more = if count > names.len() {
            format!(" and {} more", count - names.len())
        } else {
            String::new()
        };
        let why = [
            (self.taken, "another file is in their place now"),
            (self.tracked, "the branch tracks their path now"),
            (self.failed, "they could not be moved back"),
            (
                self.hooks,
                "Git would run them as hooks: look at them first",
            ),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(_, why)| why)
        .collect::<Vec<_>>()
        .join(", or ");
        let folders: Vec<String> = self
            .runs
            .iter()
            .map(|(folder, _)| folder.display().to_string())
            .collect();
        Some(format!(
            "{count} untracked file(s){}{why}): {}{more}. Your copies are kept in {}.",
            super::SET_ASIDE_KEPT,
            names.join(", "),
            folders.join(", ")
        ))
    }
}

fn set_aside_base(root: &str) -> Option<PathBuf> {
    crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .map(|dirs| dirs.git_dir.join(SET_ASIDE_DIR))
}

/// The runs whose files have not been put back yet, oldest first.
fn pending_runs(base: &Path) -> Vec<PathBuf> {
    if !is_a_folder(base) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(base) else {
        return Vec::new();
    };
    let mut runs: Vec<(u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let number = entry.file_name().to_str()?.parse::<u64>().ok()?;
            let path = entry.path();
            let waits = std::fs::symlink_metadata(path.join(KEPT)).is_err();
            (is_a_folder(&path) && waits).then_some((number, path))
        })
        .collect();
    runs.sort();
    runs.into_iter().map(|(_, path)| path).collect()
}

fn new_run_dir(root: &str) -> AppResult<PathBuf> {
    let base = set_aside_base(root)
        .ok_or_else(|| AppError::General("No Git directory to set files aside in.".into()))?;
    std::fs::create_dir_all(&base)?;
    if !is_a_folder(&base) {
        return Err(AppError::General(format!(
            "'{}' is a link, not a folder of this repository",
            base.display()
        )));
    }
    let next = std::fs::read_dir(&base)?
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u64>().ok())
        .max()
        .map_or(1, |last| last + 1);
    let run = base.join(next.to_string());
    std::fs::create_dir(&run)?;
    runs_of_this_process().insert(run.clone());
    Ok(run)
}

/// The paths `replay` tracks on its way but not at its end: those whose last change among the
/// commits git replays, in their order, is a deletion, and which a replayed commit added or
/// changed before, or the commit the rebase starts from tracks. A path only deleted, and not
/// there, is never in the working tree during the rebase: git leaves the file alone. The
/// commits git fast-forwards over are not replayed, and the rebase starts from the last of them.
/// Three git commands, a fourth when some path is only deleted.
fn tracked_on_the_way(root: &str, replay: &Replay) -> AppResult<Vec<String>> {
    if replay.revisions.is_empty() {
        return Ok(Vec::new());
    }
    let Some((start, commits)) = commits_replayed(root, replay)? else {
        return Ok(Vec::new());
    };
    if commits.is_empty() {
        return Ok(Vec::new());
    }
    let args = [
        "log",
        "--format=",
        "--name-status",
        "-z",
        "--no-renames",
        // `log.showRoot=false` would hide what a root commit adds.
        "--root",
        // `log.showSignature` would put gpg's words before a commit's first status.
        "--no-show-signature",
        "--no-walk=unsorted",
        "--stdin",
    ];
    let mut stdin = commits.join("\n");
    stdin.push('\n');
    let output =
        crate::git::exec::git_exec_stdin_bytes(root, &args, &stdin).map_err(not_looked_at)?;
    // Path → (whether its last change deleted it, whether a commit added or changed it), in
    // the order the paths first came.
    let mut order = Vec::new();
    let mut changes: HashMap<String, (bool, bool)> = HashMap::new();
    let mut fields = output.split(|byte| *byte == 0);
    while let Some(status) = fields.next() {
        let status = String::from_utf8_lossy(status);
        // The letter is the field's last line: anything before it is not git's status.
        let status = status
            .trim_matches('\n')
            .rsplit('\n')
            .next()
            .unwrap_or_default();
        if status.is_empty() {
            continue;
        }
        let Some(path) = fields.next() else {
            break;
        };
        let path = String::from_utf8_lossy(path).into_owned();
        if path.is_empty() {
            continue;
        }
        let gone = status.starts_with('D');
        let entry = changes.entry(path.clone()).or_insert_with(|| {
            order.push(path);
            (false, false)
        });
        entry.0 = gone;
        entry.1 |= !gone;
    }
    let only_deleted: Vec<&String> = order
        .iter()
        .filter(|path| changes.get(*path) == Some(&(true, false)))
        .collect();
    let in_start = tracked_in(root, &start, &only_deleted).map_err(not_looked_at)?;
    Ok(order
        .into_iter()
        .filter(|path| match changes.get(path) {
            Some((true, true)) => true,
            Some((true, false)) => in_start.contains(path),
            _ => false,
        })
        .collect())
}

/// The commit the rebase starts from and the commits it replays, in their order: those of
/// `replay`, less the first ones git fast-forwards over. `None` when the base or
/// the branch names no commit, which git says by itself. For a
/// rebase from the root, git starts from an empty commit: `HEAD` stands for it, whose paths
/// are all in the index, so never set aside.
fn commits_replayed(root: &str, replay: &Replay) -> AppResult<Option<(String, Vec<String>)>> {
    let base = replay.base.as_deref().unwrap_or("HEAD");
    let named = |name: &str| {
        let commit = format!("{name}^{{commit}}");
        git_exec(root, &["rev-parse", "--verify", "-q", &commit])
    };
    let Ok(start) = named(base) else {
        return Ok(None);
    };
    let mut start = start.trim().to_string();
    let mut args = vec!["rev-list", "--parents", "--no-merges"];
    if replay.skip_applied {
        args.extend(["--cherry-pick", "--right-only"]);
    }
    if replay.no_walk {
        // The order given: the plan's.
        args.push("--no-walk=unsorted");
    } else {
        args.extend(["--topo-order", "--reverse"]);
    }
    args.push("--stdin");
    let mut stdin = replay.revisions.join("\n");
    stdin.push('\n');
    let listed = match crate::git::exec::git_exec_stdin(root, &args, &stdin) {
        Ok(listed) => listed,
        Err(error) => {
            let missing = replay.revisions.iter().any(|revision| {
                let name = revision.rsplit("..").next().unwrap_or(revision);
                named(name.trim_start_matches(['.', '^'])).is_err()
            });
            return if missing {
                Ok(None)
            } else {
                Err(not_looked_at(error))
            };
        }
    };
    let mut commits = Vec::new();
    let mut fast_forwarding = true;
    for (index, line) in listed.lines().enumerate() {
        let mut ids = line.split_whitespace();
        let Some(commit) = ids.next() else {
            continue;
        };
        let parents: Vec<&str> = ids.collect();
        if fast_forwarding && index < replay.fast_forward && parents == [start.as_str()] {
            start = commit.to_string();
            continue;
        }
        fast_forwarding = false;
        commits.push(commit.to_string());
    }
    Ok(Some((start, commits)))
}

/// The paths among `paths` that the commit `commit` tracks and the index does not: one `git
/// diff --cached` of names, which reads the tree and the index only (a `cat-file` of each path
/// would fetch every blob, one by one, in a partial clone). A deletion staged and stashed by
/// the rebase's autostash counts: the index, not `HEAD`.
fn tracked_in(root: &str, commit: &str, paths: &[&String]) -> AppResult<HashSet<String>> {
    if paths.is_empty() {
        return Ok(HashSet::new());
    }
    let wanted: HashSet<&str> = paths.iter().map(|path| path.as_str()).collect();
    git_exec_bytes(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--cached",
            "--diff-filter=D",
            commit,
            "--",
        ],
    )
    .map(|output| {
        output
            .split(|byte| *byte == 0)
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .filter(|path| wanted.contains(path.as_str()))
            .collect()
    })
}

/// The paths among `paths` the index tracks: read in process, else from `git ls-files`. With
/// `core.ignoreCase`, also those it tracks in another case: on a case-insensitive file system a
/// case-only rename leaves the folder `Docs` on disk while anything untracked keeps it there,
/// and the tracked `docs/guide.md` is the file found at `Docs/guide.md`. Each path found maps to
/// the index's own spelling of it.
pub(super) fn tracked_among(root: &str, paths: &[String]) -> AppResult<HashMap<String, String>> {
    if let Ok(tracked) = crate::git::inproc_state::index_tracks(root, paths) {
        return Ok(tracked);
    }
    let listed = git_exec_bytes(root, &["ls-files", "-z", "--cached", "--full-name"])?;
    let all: HashSet<&[u8]> = listed.split(|byte| *byte == 0).collect();
    let mut tracked: HashMap<String, String> = paths
        .iter()
        .filter(|path| all.contains(path.as_bytes()))
        .map(|path| (path.clone(), path.clone()))
        .collect();
    let ignore_case = || {
        git_exec(root, &["config", "--type=bool", "--get", "core.ignorecase"])
            .is_ok_and(|value| value.trim() == "true")
    };
    if tracked.len() < paths.len() && ignore_case() {
        tracked.extend(crate::git::inproc_state::tracked_in_another_case(
            paths.iter().filter(|path| !tracked.contains_key(*path)),
            all.iter().map(|path| String::from_utf8_lossy(path)),
        ));
    }
    Ok(tracked)
}

/// Whether `path` names a file the index tracks, from what [`tracked_among`] found. Tracked in
/// another case, it is the tracked file unless the index's own spelling is on disk apart from
/// it (`core.ignoreCase` on a case-sensitive file system or folder, as in a repository copied
/// from Windows or macOS): then it is another file.
fn tracked_at(tracked: &HashMap<String, String>, disk: &mut Disk, path: &str) -> bool {
    tracked
        .get(path)
        .is_some_and(|spelling| spelling == path || !disk.untracked_file_at(spelling))
}

/// What the working tree holds, read once per folder.
pub(super) struct Disk<'a> {
    top: &'a Path,
    /// Folder (from the top, "" for the top) → the names in it; `None` when it is no plain
    /// folder (missing, a symbolic link, a nested repository or submodule).
    folders: HashMap<String, Option<HashSet<OsString>>>,
}

impl<'a> Disk<'a> {
    pub(super) fn new(top: &'a Path) -> Self {
        Self {
            top,
            folders: HashMap::new(),
        }
    }

    fn names_in(&mut self, folder: &str) -> Option<&HashSet<OsString>> {
        let top = self.top;
        self.folders
            .entry(folder.to_string())
            .or_insert_with(|| {
                let on_disk = top.join(folder);
                let meta = std::fs::symlink_metadata(&on_disk).ok()?;
                if !meta.is_dir() {
                    return None;
                }
                let names: HashSet<OsString> = std::fs::read_dir(&on_disk)
                    .ok()?
                    .flatten()
                    .map(|entry| entry.file_name())
                    .collect();
                // A repository of its own below the top: its files are not this one's.
                (folder.is_empty() || !names.contains(std::ffi::OsStr::new(".git")))
                    .then_some(names)
            })
            .as_ref()
    }

    /// The name the disk has for what it finds at `path`: another case of it, where the disk ignores
    /// case. `None` when nothing is there, or below a link or a repository of its own.
    pub(super) fn spelling(&mut self, path: &str) -> Option<String> {
        std::fs::symlink_metadata(self.top.join(path)).ok()?;
        let mut found = String::new();
        for part in path.split('/') {
            let names = self.names_in(&found)?;
            let name = if names.contains(std::ffi::OsStr::new(part)) {
                part.to_string()
            } else {
                let wanted = part.to_lowercase();
                names
                    .iter()
                    .filter_map(|name| name.to_str())
                    .find(|name| name.to_lowercase() == wanted)?
                    .to_string()
            };
            if !found.is_empty() {
                found.push('/');
            }
            found.push_str(&name);
        }
        Some(found)
    }

    /// Whether `path` is a file or a symbolic link on disk under that exact name, with plain
    /// folders of those exact names above it. A case-insensitive file system answers for
    /// `Readme.md` when asked for `README.md`: its listing does not.
    fn untracked_file_at(&mut self, path: &str) -> bool {
        let mut folder = String::new();
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            let Some(names) = self.names_in(&folder) else {
                return false;
            };
            if !names.contains(std::ffi::OsStr::new(part)) {
                return false;
            }
            if parts.peek().is_some() {
                if !folder.is_empty() {
                    folder.push('/');
                }
                folder.push_str(part);
            }
        }
        std::fs::symlink_metadata(self.top.join(path)).is_ok_and(|meta| !meta.is_dir())
    }
}

/// Whether every folder above `path` that exists is a plain folder: no symbolic link (the file
/// would land outside the working tree) and no repository of its own (a submodule the branch
/// put there). The missing ones are made. `plain` remembers the folders found plain, so a
/// folder of many files is looked at once.
fn plain_folders_to(top: &Path, path: &str, plain: &mut HashSet<PathBuf>) -> bool {
    let mut folder = PathBuf::from(top);
    let parts: Vec<&str> = path.split('/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        folder.push(part);
        if plain.contains(&folder) {
            continue;
        }
        match std::fs::symlink_metadata(&folder) {
            Err(_) => return true,
            Ok(meta) if !meta.is_dir() => return false,
            Ok(_) if std::fs::symlink_metadata(folder.join(".git")).is_ok() => return false,
            Ok(_) => {
                plain.insert(folder.clone());
            }
        }
    }
    true
}

/// A rename, or [`move_across`] file systems (a linked worktree whose Git directory is
/// elsewhere). Any other refusal of the rename (a file another program holds open on Windows)
/// leaves the file where it is: never a second copy of it in the Git directory.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => move_across(from, to),
        Err(error) => Err(error),
    }
}

/// `from` moved to `to` on another file system: a copy, never over a file already there (two
/// names that differ in case only are one on a Git directory that ignores case: the second
/// refuses, rather than taking the first one's place), then `from` removed. A symbolic link is
/// made again with the same target, on Unix; what cannot be copied (a link on Windows, a FIFO)
/// is [`LeftToGit`].
fn move_across(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.is_symlink() {
        return move_link(from, to);
    }
    if !meta.is_file() {
        return Err(left_to_git("not a regular file"));
    }
    // With its permissions and its time of change, as a rename keeps them; a half copy is
    // removed by it, and nothing it did not make.
    copy_to_new(from, to, &meta)?;
    if let Err(error) = std::fs::remove_file(from) {
        // Still where it was: the copy goes, so nothing stands for it twice.
        let _ = std::fs::remove_file(to);
        return Err(error);
    }
    Ok(())
}

/// The symbolic link `from` moved to `to` on another file system: a new link with the same
/// target, then `from` removed (the new one goes if it cannot be). A `venv/bin/python` or a
/// `node_modules/.bin` entry tracked by the branch's first commits.
#[cfg(unix)]
fn move_link(from: &Path, to: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(std::fs::read_link(from)?, to)?;
    if let Err(error) = std::fs::remove_file(from) {
        let _ = std::fs::remove_file(to);
        return Err(error);
    }
    Ok(())
}

/// On Windows a link may need a right the user lacks, and a file link differs from a folder
/// one: left to git, as before the rebase set files aside.
#[cfg(not(unix))]
fn move_link(_from: &Path, _to: &Path) -> std::io::Result<()> {
    Err(left_to_git("a symbolic link across file systems"))
}

/// Puts `aside` back at `target`, never over a file that appeared there meanwhile: a hard link,
/// which fails when the name exists, then the removal of the copy (a new symbolic link for a
/// symbolic link, on Unix). Where links are refused, a rename, once more after a look.
fn place_back(aside: &Path, target: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(aside)?;
    #[cfg(unix)]
    if meta.is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(aside)?, target)?;
        let _ = std::fs::remove_file(aside);
        return Ok(());
    }
    if meta.is_file() {
        match std::fs::hard_link(aside, target) {
            // Back in its place: a copy that cannot be removed (an antivirus holding it) goes
            // with the run's folder.
            Ok(()) => {
                let _ = std::fs::remove_file(aside);
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Err(error),
            Err(_) => {}
        }
    }
    if !meta.is_file() {
        // A symbolic link where links are refused (Windows without the right): a rename, after
        // a look, the one way left.
        if std::fs::symlink_metadata(target).is_ok() {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        return std::fs::rename(aside, target);
    }
    // A new file, never one that appeared meanwhile (a rename would replace it).
    copy_to_new(aside, target, &meta)?;
    let _ = std::fs::remove_file(aside);
    Ok(())
}

/// Copies `from` into `to`, which must not exist (`create_new`), with `from`'s permissions; a
/// copy that fails halfway is removed, and only then, since it is the one this made.
pub(super) fn copy_to_new(from: &Path, to: &Path, meta: &std::fs::Metadata) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut target = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    // Its time of change too: a build tool that compares it sees the file it left.
    let times = meta
        .modified()
        .map(|modified| std::fs::FileTimes::new().set_modified(modified));
    let copied = std::io::copy(&mut source, &mut target)
        .and_then(|_| match times {
            Ok(times) => target.set_times(times),
            Err(_) => Ok(()),
        })
        .and_then(|_| target.sync_all())
        .and_then(|_| std::fs::set_permissions(to, meta.permissions()));
    if copied.is_err() {
        drop(target);
        let _ = std::fs::remove_file(to);
    }
    copied
}

/// Whether two entries hold the same: the same bytes for two files, the same target for two
/// symbolic links.
fn same_content(a: &Path, b: &Path) -> bool {
    let (Ok(meta_a), Ok(meta_b)) = (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b))
    else {
        return false;
    };
    if meta_a.is_symlink() || meta_b.is_symlink() {
        return meta_a.is_symlink()
            && meta_b.is_symlink()
            && std::fs::read_link(a).ok() == std::fs::read_link(b).ok();
    }
    if !meta_a.is_file() || !meta_b.is_file() || meta_a.len() != meta_b.len() {
        return false;
    }
    same_bytes(a, b).unwrap_or(false)
}

fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let (mut file_a, mut file_b) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    let (mut buf_a, mut buf_b) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let read = file_a.read(&mut buf_a)?;
        if read == 0 {
            return Ok(file_b.read(&mut buf_b[..1])? == 0);
        }
        file_b.read_exact(&mut buf_b[..read])?;
        if buf_a[..read] != buf_b[..read] {
            return Ok(false);
        }
    }
}

/// Removes the folders left empty under `folder`, deepest first, and `folder` itself if empty.
fn remove_empty_folders(folder: &Path) {
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                remove_empty_folders(&path);
            }
        }
    }
    let _ = std::fs::remove_dir(folder);
}

#[cfg(test)]
mod tests {
    use crate::git::inproc_state::tracked_in_another_case;

    fn found(paths: &[&str], tracked: &[&str]) -> Vec<(String, String)> {
        let paths: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
        let mut found = tracked_in_another_case(paths.iter(), tracked.iter());
        found.sort();
        found
    }

    fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn a_refusal_names_three_files_held_and_counts_the_rest() {
        let held: Vec<(String, std::io::Error)> = (1..=5)
            .map(|i| (format!(".vs/f{i}"), std::io::Error::other("in use")))
            .collect();
        let message = super::held_message(&held);
        assert!(
            message.starts_with(
                "Nothing was rebased: '.vs/f1', '.vs/f2', '.vs/f3' and 2 more are in the rebase's way"
            ),
            "{message}"
        );
        assert!(
            message.ends_with(
                "then rebase again ('.vs/f1': in use; '.vs/f2': in use; '.vs/f3': in use)."
            ),
            "{message}"
        );
        assert!(!message.contains(".vs/f4"), "{message}");
        let one = super::held_message(&held[..1]);
        assert!(
            one.starts_with("Nothing was rebased: '.vs/f1' is in the rebase's way"),
            "{one}"
        );
        // The program holding a file is the Windows case; elsewhere the error says it all.
        assert_eq!(
            one.contains("Close the program that has it open"),
            cfg!(windows),
            "{one}"
        );
        let two = super::held_message(&held[..2]);
        assert!(
            two.starts_with("Nothing was rebased: '.vs/f1' and '.vs/f2' are in"),
            "{two}"
        );
        let three = super::held_message(&held[..3]);
        assert!(
            three.starts_with("Nothing was rebased: '.vs/f1', '.vs/f2' and '.vs/f3' are in"),
            "{three}"
        );
    }

    /// Only what CtrlGit itself leaves to git is passed over: an `Unsupported` the system gives
    /// (a file system that cannot set permissions or make a link) refuses the rebase.
    #[test]
    fn an_error_of_the_system_is_never_taken_for_a_file_left_to_git() {
        assert!(super::is_left_to_git(&super::left_to_git("a FIFO")));
        for kind in [
            std::io::ErrorKind::Unsupported,
            std::io::ErrorKind::Other,
            std::io::ErrorKind::PermissionDenied,
        ] {
            assert!(
                !super::is_left_to_git(&std::io::Error::from(kind)),
                "{kind:?}"
            );
        }
        assert!(!super::is_left_to_git(&std::io::Error::other("in use")));
    }

    /// Across file systems the copy never takes the place of a file already there: two names that
    /// differ in case only are one on a Git directory that ignores case, and the second one
    /// refuses (the rebase with it) instead of writing over the first one's copy.
    #[test]
    fn a_copy_across_file_systems_never_writes_over_one_already_there() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_move_across_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("aside")).unwrap();
        let from = dir.join("Readme");
        std::fs::write(&from, "second\n").unwrap();
        let to = dir.join("aside/README");
        std::fs::write(&to, "first\n").unwrap();
        let error = super::move_across(&from, &to).expect_err("refused");
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(!super::is_left_to_git(&error));
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "first\n");
        assert_eq!(std::fs::read_to_string(&from).unwrap(), "second\n");
        // A free place: copied with its content, and gone from where it was.
        let free = dir.join("aside/Readme.free");
        super::move_across(&from, &free).expect("moved");
        assert_eq!(std::fs::read_to_string(&free).unwrap(), "second\n");
        assert!(std::fs::symlink_metadata(&from).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A link tracked by the branch's first commits (`venv/bin/python`), in a worktree on another
    /// file system than its Git directory: made again there, not refused as held.
    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_moved_across_file_systems_as_a_link() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_move_link_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("aside")).unwrap();
        let from = dir.join("python");
        std::os::unix::fs::symlink("/usr/bin/python3.13", &from).unwrap();
        let to = dir.join("aside/python");
        super::move_across(&from, &to).expect("moved");
        assert!(
            std::fs::symlink_metadata(&from).is_err(),
            "gone from its place"
        );
        assert_eq!(
            std::fs::read_link(&to).unwrap(),
            std::path::PathBuf::from("/usr/bin/python3.13")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_tracked_in_another_case_is_found_with_the_index_spelling() {
        assert_eq!(
            found(
                &["Docs/guide.md", "Readme.md", "gen/f1", "Docs/guide.mdx"],
                &["docs/guide.md", "README.md", "a.txt"]
            ),
            pairs(&[
                ("Docs/guide.md", "docs/guide.md"),
                ("Readme.md", "README.md")
            ])
        );
    }

    #[test]
    fn a_path_under_a_sparse_folder_tracked_in_another_case_is_found() {
        assert_eq!(
            found(&["Lib/x/y.txt", "Libs/z", "lib"], &["lib/", "a.txt"]),
            pairs(&[("Lib/x/y.txt", "lib/")])
        );
    }

    #[test]
    fn non_ascii_names_are_folded_too() {
        assert_eq!(
            found(&["ÉTÉ/Ä.md"], &["été/ä.md"]),
            pairs(&[("ÉTÉ/Ä.md", "été/ä.md")])
        );
    }
}
