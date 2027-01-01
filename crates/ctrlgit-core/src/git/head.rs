//! Whether the branch checked out has a commit yet, with the answer *it could not be read* told
//! apart from *no* (plan by roots, R2). Before the first commit a discard deletes every file of the
//! index and a clean takes the rest: a read that failed (the branch's file left empty by a power
//! cut, held open by another program) taken for "no commit" deleted every committed file, never
//! touched (ALTRUI-14 of the data loss hunt). What discards or rewrites asks here, and stops on an
//! error before it touches anything; `tests/head_reads.rs` fails for one that asks git by itself.

use crate::error::{AppError, AppResult};
use crate::git::exec::{GIT_NOT_STARTED, git_exec, is_cancelled, refuse_a_repository_gone};
use crate::git::gitdir::{
    BranchInFiles, GitDirs, branch_in_files, common_dir_unread, resolve_git_dirs,
};
use gix::bstr::{BStr, BString, ByteSlice};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The commit checked out in the repository at `root`: `Ok(None)` only when there is certainly none
/// yet (the branch of `HEAD` is nowhere, and git finds none either). When that can't be read, a refusal that starts with
/// `nothing_done` ("Nothing was discarded") and says which file can't be read, why, and how to go
/// on; a *Cancel* stays a *Cancel*.
///
/// Read from the files, with no git process and no gitoxide (which takes a file Windows refuses to
/// open for a missing one): a handful of probes. git is asked when they give no commit: "no" is
/// said only when both say it, as git keeps branches where these files do not look
/// (`extensions.refStorage` with a path, `refs/worktree/`) and calls damaged a `packed-refs` they
/// would skip a line of. Everything is read twice before a refusal: another git writing the branch
/// may be in the way for an instant.
pub(crate) fn commit_checked_out(root: &str, nothing_done: &str) -> AppResult<Option<String>> {
    commit_or_why(root).map_err(|unread| match unread {
        NotRead::Cancelled(error) => error,
        NotRead::Why(why) => AppError::Refused(format!("{nothing_done}: {why}")),
    })
}

/// The commit checked out, for what the window shows: `Ok(None)` before the first one, else why it
/// can't be read, as [`commit_checked_out`] says it. In process or with git as every read of a
/// refresh; the files are looked at only when that gives no commit, and git asked no more than it
/// would be.
pub(crate) fn commit_shown(root: &str) -> Result<Option<String>, String> {
    let read = crate::repo::read_or_git(
        root,
        crate::git::inproc_state::head_commit,
        &["rev-parse", "--verify", "--quiet", "HEAD"],
    );
    let quiet = match read {
        Ok(id) if !id.trim().is_empty() => return Ok(Some(id.trim().to_string())),
        Ok(_) => true,
        // gitoxide's "none", or git's, which with `--quiet` gives no reason.
        Err(AppError::General(_)) => true,
        Err(AppError::GitError(said)) => !gives_a_reason(&said),
        Err(_) => false,
    };
    if quiet && matches!(looked_up(root), LookedUp::NoCommit) {
        return Ok(None);
    }
    commit_or_why(root).map_err(|unread| match unread {
        NotRead::Cancelled(error) => error.to_string(),
        NotRead::Why(why) => why,
    })
}

/// Whether the files say that the commit checked out can't be read: a handful of probes, no git.
pub(crate) fn unread_in_files(root: &str) -> bool {
    matches!(looked_up(root), LookedUp::Unread(_))
}

/// Whether the file of `HEAD` is damaged, or can't be read: what it seems to name is no branch.
pub(crate) fn head_file_damaged(root: &str) -> bool {
    let Some(dirs) = resolve_git_dirs(Path::new(root)) else {
        return true;
    };
    let head = dirs.git_dir.join("HEAD");
    matches!(named_by(&head), Ok(Named::Nothing) | Err(_)) || cut(&head)
}

/// Why git gives nothing for `reference` though a file of the repository names it, damaged or not to be
/// opened: git takes such a one for none. `None` when there is none, or it is sound.
pub(crate) fn reference_damaged(root: &str, reference: &str) -> Option<String> {
    let dirs = resolve_git_dirs(Path::new(root))?;
    let (file, why) = match branch_in_files(&dirs, reference.into()) {
        BranchInFiles::Loose(file) => match named_by(&file) {
            Ok(Named::Nothing) => (file, "empty or damaged, as a power cut can leave it".into()),
            Ok(_) => return None,
            Err(why) => (file, format!("not read: {why}")),
        },
        BranchInFiles::Unread(file, why) => (file, format!("not read: {why}")),
        _ => return None,
    };
    let way_out = last_commit_logged(&dirs, reference.into())
        .map(|id| format!(" Git's log of it ends at commit {id}: write that id in the file."))
        .unwrap_or_default();
    Some(format!(
        "the file of {reference}, '{}', is {why}.{way_out}",
        shown(&file)
    ))
}

/// The file of the list of stashes, as the sentences about it name it.
const STASH_LIST: &str = "The list of stashes, 'logs/refs/stash' in the Git folder,";

/// The way out of a list git can't read: the commits it had are then in no reference, and are found.
const STASH_WAY_OUT: &str = "To have the stashes back: `git stash clear` in a terminal, which takes the \
     damaged list away, then *Find dropped stashes* in the sidebar.";

/// Why the stashes git lists, `first` the first of them, are not the ones there are: the list is the log of
/// `refs/stash`, and git passes over what it can't read of it with no word. Its last line is the first stash,
/// the commit `refs/stash` names: a list that starts from another one lost it, and git would pop one stash and
/// take the other off. `None` when nothing is known to be wrong, and when its last line is whole and names that
/// commit: another git was writing them. In process, or from the files.
pub(crate) fn stash_list_lost(root: &str, first: Option<&str>) -> Option<String> {
    const NAME: &str = "refs/stash";
    let dirs = resolve_git_dirs(Path::new(root))?;
    let id = match crate::git::inproc::reference_target(root, NAME) {
        Ok(id) => id?,
        Err(_) => match branch_in_files(&dirs, NAME.into()) {
            BranchInFiles::Loose(file) => match named_by(&file) {
                Ok(Named::Commit(id)) => id,
                _ => return None,
            },
            BranchInFiles::Packed(id) => id,
            _ => return None,
        },
    };
    // A list in tables is not a file.
    if first == Some(id.as_str()) || dirs.common_dir.join("reftable").is_dir() {
        return None;
    }
    let list = dirs.common_dir.join("logs").join(NAME);
    let what = match std::fs::File::open(&list).and_then(|file| file.metadata()) {
        Ok(meta) if !meta.is_file() => "is not a file",
        Ok(meta) if meta.len() == 0 => {
            "is empty, as `git reflog expire --all` or a power cut can leave it"
        }
        Ok(_) if last_line_names(&list, &id) => return None,
        Ok(_) => "is damaged, as a power cut can leave it",
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // The mirror of another repository has its last stash and never had its list.
            let mirrors = ["config", "--get-regexp", r"^remote\..*\.mirror$", "^true$"];
            if git_exec(root, &mirrors).is_ok_and(|said| !said.trim().is_empty()) {
                return None;
            }
            "is missing"
        }
        // Held by another program: it passes, and there is nothing to mend.
        Err(error) => {
            return Some(format!(
                "{STASH_LIST} can't be opened ({error}). The last stash is commit {id}."
            ));
        }
    };
    Some(format!(
        "{STASH_LIST} {what}. The last stash is commit {id}. {STASH_WAY_OUT}"
    ))
}

/// Whether the last line of the log `list` is whole and moved its reference to the commit `id`.
fn last_line_names(list: &Path, id: &str) -> bool {
    const END: u64 = 64 * 1024;
    let end = || -> std::io::Result<Vec<u8>> {
        let mut file = std::fs::File::open(list)?;
        let length = file.metadata()?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(END)))?;
        let mut end = Vec::new();
        file.take(END).read_to_end(&mut end)?;
        Ok(end)
    };
    let Ok(end) = end() else {
        return false;
    };
    let Some(lines) = end.strip_suffix(b"\n") else {
        return false;
    };
    let line = lines.rsplit(|byte| *byte == b'\n').next();
    let mut words = line.unwrap_or_default().split(|byte| *byte == b' ');
    // The commit before it: zeros for the first stash.
    let before = words.next().unwrap_or_default();
    before.len() == id.len()
        && before.iter().all(u8::is_ascii_hexdigit)
        && words.next() == Some(id.as_bytes())
}

/// Refuses to save a stash where git would not list it: the list ends in the middle of a line, and git writes
/// the new one after it. The files went back to the commit, and a checkout's own stash did not come back.
/// `nothing_done` says what did not happen ("Nothing was stashed").
pub(crate) fn refuse_a_stash_list_cut(root: &str, nothing_done: &str) -> AppResult<()> {
    let Some(dirs) = resolve_git_dirs(Path::new(root)) else {
        return Ok(());
    };
    let list = dirs.common_dir.join("logs/refs/stash");
    let last = || -> std::io::Result<u8> {
        let (mut file, mut last) = (std::fs::File::open(&list)?, [0]);
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        Ok(last[0])
    };
    // One that is empty, missing or not to be opened is git's to write, or to refuse.
    match last() {
        Ok(last) if last != b'\n' => Err(AppError::Refused(format!(
            "{nothing_done}. {STASH_LIST} is damaged, as a power cut can leave it, and Git would not \
             list a new stash. {STASH_WAY_OUT}"
        ))),
        _ => Ok(()),
    }
}

/// Why the commit checked out is not known.
enum NotRead {
    Cancelled(AppError),
    Why(String),
}

/// Whether git says why: a warning about its settings may stand there too.
fn gives_a_reason(said: &str) -> bool {
    said.starts_with(GIT_NOT_STARTED)
        || said
            .lines()
            .any(|line| line.starts_with("fatal:") || line.starts_with("error:"))
}

fn commit_or_why(root: &str) -> Result<Option<String>, NotRead> {
    let mut tries = 2;
    loop {
        let unread = match looked_up(root) {
            LookedUp::Commit(id) => return Ok(Some(id)),
            none_or_unread => none_or_unread,
        };
        let error = match git_exec(root, &["rev-parse", "--verify", "--quiet", "HEAD"]) {
            Ok(id) => return Ok(Some(id.trim().to_string())),
            Err(error) if is_cancelled(&error.to_string()) => {
                return Err(NotRead::Cancelled(error));
            }
            Err(error) => error,
        };
        // With `--quiet` git gives no reason for a branch it does not find (a warning about its
        // settings may stand there), and one for a branch it can't read.
        let said = match &error {
            AppError::GitError(said) if !said.starts_with(GIT_NOT_STARTED) => said.trim(),
            _ => "fatal: git did not run",
        };
        let finds_none = !gives_a_reason(said);
        let why = match unread {
            LookedUp::NoCommit if finds_none => return Ok(None),
            _ if said.contains("packed-refs") => packed_refs_damaged(root),
            LookedUp::Unread(why) => why,
            LookedUp::Reftable if finds_none && !exists_in_reftable(root) => return Ok(None),
            _ => format!(
                "git can't read the commit checked out ({said}). Try again; if it goes on, the \
                 repository is damaged."
            ),
        };
        tries -= 1;
        if tries == 0 {
            return Err(NotRead::Why(why));
        }
    }
}

/// What the repository's files say of `HEAD`.
enum LookedUp {
    /// The commit it names, by itself or through its branch.
    Commit(String),
    /// The branch checked out is in none of the files: before its first commit, if git agrees.
    NoCommit,
    /// Only git can tell.
    Reftable,
    Unknown,
    /// Why it can't be read, and how to go on.
    Unread(String),
}

/// As many branches that name another one as git follows (`SYMREF_MAXDEPTH`).
const MOST_NAMES: usize = 5;

fn looked_up(root: &str) -> LookedUp {
    if let Err(gone) = refuse_a_repository_gone(Path::new(root)) {
        // After *Nothing was discarded: *.
        return LookedUp::Unread(gone.to_string().replacen("This is", "this is", 1));
    }
    let Some(dirs) = resolve_git_dirs(Path::new(root)) else {
        return LookedUp::Unread(format!(
            "the .git of '{root}' names no Git folder CtrlGit can read. Try again; if it goes on, the \
             folder it names was moved or deleted."
        ));
    };
    if common_dir_unread(&dirs.git_dir) {
        let file = dirs.git_dir.join("commondir");
        return LookedUp::Unread(cannot_be_read(
            "the worktree's Git folder",
            &file,
            "not read",
        ));
    }
    let head = dirs.git_dir.join("HEAD");
    let mut named = match named_by(&head) {
        Ok(Named::Reference(name)) => name,
        Ok(Named::Commit(id)) => return LookedUp::Commit(id),
        Ok(Named::Nothing) => return LookedUp::Unread(head_damaged(&head)),
        Err(why) => return LookedUp::Unread(cannot_be_read("HEAD", &head, &why)),
    };
    for hop in 0..MOST_NAMES {
        let shown_name = named.to_str_lossy();
        let shown_name = shown_name
            .strip_prefix("refs/heads/")
            .unwrap_or(&shown_name);
        let branch = format!("branch '{shown_name}'");
        match branch_in_files(&dirs, named.as_bstr()) {
            // Its branches in another format or folder (`extensions.refStorage`): git's own mark.
            BranchInFiles::Missing if named == "refs/heads/.invalid" => return LookedUp::Reftable,
            BranchInFiles::PackedEmpty => return LookedUp::Unread(packed_refs_damaged(root)),
            // Cut in the branch's name: git ends the file with a line break, and keeps no branch but
            // in `refs/heads/`.
            BranchInFiles::Missing
                if gix::validate::reference::name(named.as_bstr()).is_err()
                    || !named.starts_with(b"refs/heads/")
                    || (hop == 0 && cut(&head)) =>
            {
                return LookedUp::Unread(head_damaged(&head));
            }
            // git deletes a branch's log with it: one that is nowhere and has a log, even one emptied
            // by a `gc` or that can't be read, was lost, not "with no commit yet".
            BranchInFiles::Missing if log_of(&dirs, named.as_bstr()).is_some() => {
                let file = dirs.common_dir.join(&*named.to_path_lossy());
                return LookedUp::Unread(damaged(&branch, named.as_bstr(), &file, &dirs));
            }
            BranchInFiles::Missing => return LookedUp::NoCommit,
            BranchInFiles::Reftable => return LookedUp::Reftable,
            BranchInFiles::Packed(id) if is_an_id(&id) => return LookedUp::Commit(id),
            BranchInFiles::Packed(_) => return LookedUp::Unknown,
            BranchInFiles::Unread(file, why) => {
                return LookedUp::Unread(cannot_be_read(&branch, &file, &why));
            }
            BranchInFiles::Loose(file) => match named_by(&file) {
                Ok(Named::Reference(next)) => named = next,
                Ok(Named::Commit(id)) => return LookedUp::Commit(id),
                Ok(Named::Nothing) => {
                    return LookedUp::Unread(damaged(&branch, named.as_bstr(), &file, &dirs));
                }
                Err(why) => return LookedUp::Unread(cannot_be_read(&branch, &file, &why)),
            },
        }
    }
    LookedUp::Unknown
}

/// What a `HEAD` or a branch's file holds.
enum Named {
    /// `ref: refs/…`, or a link to `refs/…`, as old versions of git made `HEAD`.
    Reference(BString),
    Commit(String),
    /// Neither: empty, zeros, another text.
    Nothing,
}

fn named_by(file: &Path) -> Result<Named, String> {
    if let Ok(target) = std::fs::read_link(file)
        && target.starts_with("refs/")
    {
        return Ok(Named::Reference(
            target.as_os_str().as_encoded_bytes().into(),
        ));
    }
    let bytes = crate::contained::read_small_file(file, crate::git::gitdir::SMALL_FILE_LIMIT)
        .map_err(|refusal| refusal.why())?;
    // Bytes: a branch's name may not be UTF-8.
    let text = bytes.trim_ascii();
    Ok(match text.strip_prefix(b"ref:").map(<[u8]>::trim_ascii) {
        Some(name) if name.starts_with(b"refs/") => Named::Reference(name.into()),
        _ => match text.to_str() {
            Ok(id) if is_an_id(id) => Named::Commit(id.to_string()),
            _ => Named::Nothing,
        },
    })
}

/// A commit's id, never the one of zeros, which names none.
fn is_an_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64)
        && text.bytes().all(|byte| byte.is_ascii_hexdigit())
        && text.bytes().any(|byte| byte != b'0')
}

/// Whether git has the branch of `HEAD` in a reftable repository (git 2.45 and later), or can't tell.
fn exists_in_reftable(root: &str) -> bool {
    let Ok(branch) = git_exec(root, &["symbolic-ref", "--quiet", "HEAD"]) else {
        return true;
    };
    // In English whatever the user's language (`exec::english_messages`).
    !git_exec(root, &["show-ref", "--exists", branch.trim()])
        .is_err_and(|error| error.to_string().contains("reference does not exist"))
}

fn shown(file: &Path) -> String {
    crate::git::discover::simplify_verbatim_path(PathBuf::from(file))
        .display()
        .to_string()
}

fn cannot_be_read(what: &str, file: &Path, why: &str) -> String {
    format!(
        "{what} can't be read, so CtrlGit does not know what is committed: '{}' ({why}). Close the \
         program that holds it open, if any, and try again.",
        shown(file)
    )
}

/// Whether the file does not end with a line break, as every one git writes does.
fn cut(file: &Path) -> bool {
    crate::contained::read_small_file(file, crate::git::gitdir::SMALL_FILE_LIMIT)
        .is_ok_and(|bytes| !bytes.ends_with(b"\n"))
}

fn head_damaged(head: &Path) -> String {
    format!(
        "HEAD can't be read, so CtrlGit does not know what is committed: '{}' is cut or damaged, and \
         names no branch there is. Write 'ref: refs/heads/<branch>' and a line break in it, then try \
         again.",
        shown(head)
    )
}

/// `packed-refs`, the one file of the branches without one of their own, is empty or can't be read.
fn packed_refs_damaged(root: &str) -> String {
    let Some(dirs) = resolve_git_dirs(Path::new(root)) else {
        return format!("the packed-refs of '{root}' is damaged.");
    };
    let write = match named_by(&dirs.git_dir.join("HEAD")) {
        Ok(Named::Reference(name)) => {
            let file = shown(&dirs.common_dir.join(&*name.to_path_lossy()));
            match last_commit_logged(&dirs, name.as_bstr()) {
                Some(id) => format!(
                    "Write {id}, where git's log of the branch checked out ends, in '{file}' (make its \
                     folder if it is missing), then move"
                ),
                None => format!(
                    "Write the id of the last commit in '{file}' (make its folder if it is missing), \
                     then move"
                ),
            }
        }
        _ => "Move".to_string(),
    };
    format!(
        "CtrlGit does not know what is committed: '{}', where git keeps its branches and tags, is \
         empty or damaged, as a power cut can leave it. {write} that packed-refs away, and try again; \
         the other branches and tags only it had are to be made or fetched again.",
        shown(&dirs.common_dir.join("packed-refs"))
    )
}

fn damaged(branch: &str, reference: &BStr, file: &Path, dirs: &GitDirs) -> String {
    let folder = match file.parent().is_some_and(Path::is_dir) {
        true => "",
        false => " (make its folder first)",
    };
    let way_out = match last_commit_logged(dirs, reference) {
        Some(id) => {
            format!(
                "git's log of the branch ends at commit {id}: write that id in the file{folder}"
            )
        }
        None => format!("Write the id of its last commit in the file{folder}"),
    };
    let start_over = match std::fs::symlink_metadata(file) {
        Err(_) => " If you deleted it to start the branch over, run: git update-ref -d HEAD",
        Ok(_) => "",
    };
    format!(
        "{branch} can't be read, so CtrlGit does not know what is committed: its file '{}' is empty, \
         damaged or gone, as a power cut can leave it. {way_out}, then try again.{start_over}",
        shown(file)
    )
}

/// The file of `reference`'s reflog, when it is there. Not a folder (the logs of `a/b` for `a`), nor
/// the log of a branch that differs in case, which macOS and Windows find.
fn log_of(dirs: &GitDirs, reference: &BStr) -> Option<PathBuf> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let name = reference.to_path_lossy();
    let log = dirs.common_dir.join("logs").join(&*name);
    match std::fs::symlink_metadata(&log) {
        Ok(meta) if meta.is_dir() => return None,
        Err(error) if matches!(error.kind(), NotFound | NotADirectory) => return None,
        _ => {}
    }
    log.canonicalize()
        .map_or(true, |real| real.ends_with(&*name))
        .then_some(log)
}

/// The commit the last entry of `reference`'s reflog moved it to. The end of the file only: a
/// reflog can be long.
fn last_commit_logged(dirs: &GitDirs, reference: &BStr) -> Option<String> {
    const END: u64 = 64 * 1024;
    let log = log_of(dirs, reference)?;
    let (mut file, meta) = crate::contained::open_regular(&log, true).ok()?;
    file.seek(SeekFrom::Start(meta.len().saturating_sub(END)))
        .ok()?;
    let mut end = Vec::new();
    file.take(END).read_to_end(&mut end).ok()?;
    let end = String::from_utf8_lossy(&end);
    let id = end
        .lines()
        .rfind(|line| !line.trim().is_empty())?
        .split(' ')
        .nth(1)?;
    is_an_id(id).then(|| id.to_string())
}
