//! Where git keeps the uncommitted changes it sets aside before a pull, a merge or a rebase
//! (`--autostash`): `MERGE_AUTOSTASH`, or the `autostash` file of the rebase's folder. Neither is
//! in the list of stashes. git puts them back when the operation ends; one stopped before it began
//! leaves them there, and nothing shows them.

use super::*;

/// Whether a merge, a pull or a rebase has uncommitted changes set aside in the repository of the
/// worktree at `root`, in this worktree or in any other. A few probes per worktree, no git process;
/// with the reftable format, where `MERGE_AUTOSTASH` is no file, one.
pub(crate) fn changes_set_aside_anywhere(root: &str) -> bool {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return false;
    };
    let linked: Vec<PathBuf> = std::fs::read_dir(dirs.common_dir.join("worktrees"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    let mut git_dirs = std::iter::once(&dirs.common_dir).chain(&linked);
    if git_dirs.any(|dir| {
        dir.join("MERGE_AUTOSTASH").is_file()
            || dir.join("rebase-merge/autostash").is_file()
            || dir.join("rebase-apply/autostash").is_file()
    }) {
        return true;
    }
    if !dirs.common_dir.join("reftable").is_dir() {
        return false;
    }
    let mut args = vec![
        "rev-parse".to_string(),
        "--revs-only".to_string(),
        "main-worktree/MERGE_AUTOSTASH".to_string(),
    ];
    args.extend(linked.iter().filter_map(|dir| {
        let name = dir.file_name()?.to_str()?;
        Some(format!("worktrees/{name}/MERGE_AUTOSTASH"))
    }));
    git_exec(root, &args).is_ok_and(|found| !found.trim().is_empty())
}

/// The commit in `MERGE_AUTOSTASH` of Git directory `git_dir`: one read, no git process. `None` with
/// the reftable format too, where it is no file.
fn merge_autostash(git_dir: &Path) -> Option<String> {
    crate::git::gitdir::id_in_file(&git_dir.join("MERGE_AUTOSTASH"))
}

/// Whether the worktree at `root` has uncommitted changes in `MERGE_AUTOSTASH` with no merge to end:
/// a pull or a merge was stopped before it began (or a squash merge waits for its commit, which puts
/// them back). One probe or two, no git process. A pull a terminal is running looks the same.
pub(crate) fn left_by_a_merge(root: &str) -> bool {
    crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .is_some_and(|dirs| left_in(&dirs.git_dir).is_some())
}

fn left_in(git_dir: &Path) -> Option<String> {
    merge_autostash(git_dir).filter(|_| !git_dir.join("MERGE_HEAD").exists())
}

/// What a merge git had made had set aside ([`super::ended`]), its `MERGE_HEAD` there or not.
pub(super) fn set_aside_for_a_merge(
    root: &str,
    dirs: &crate::git::gitdir::GitDirs,
) -> Option<String> {
    merge_autostash(&dirs.git_dir).or_else(|| {
        dirs.common_dir.join("reftable").is_dir().then_some(())?;
        let id = git_exec(root, &["rev-parse", "--verify", "-q", "MERGE_AUTOSTASH"]).ok()?;
        Some(id.trim().to_string()).filter(|id| !id.is_empty())
    })
}

/// Whether `note` ([`put_back`]) says that the changes are back, with nothing left to do.
pub(super) fn are_back(note: &str) -> bool {
    note == format!("{BACK}.")
}

/// The button that runs [`list_the_autostash`].
pub const PUT_IN_THE_STASH_LIST: &str = "Put Them in the Stash List";

/// Refuses a pull or a merge (`not_done`: "pulled") over changes an earlier one left aside: git up to
/// 2.43 writes the new autostash over the old one, whose changes only `git fsck` finds then, and a
/// later one fails on it. So what is there after the action is the action's own.
fn refuse_over_changes_set_aside(root: &str, not_done: &str) -> AppResult<()> {
    if !left_by_a_merge(root) {
        return Ok(());
    }
    Err(AppError::Refused(format!(
        "Nothing was {not_done}: a pull or a merge was stopped here before, and your uncommitted \
         changes of then are still set aside, in no list. {PUT_IN_THE_STASH_LIST} first (above the \
         graph)."
    )))
}

/// Puts the changes a stopped pull or merge left aside in the list of stashes: `git merge --quit`,
/// git's own way (2.35 to 2.56). Refused with nothing to put there, or with a merge in progress,
/// whose end puts them back.
pub fn list_the_autostash(root: &str) -> AppResult<()> {
    if !left_by_a_merge(root) {
        return Err(AppError::Refused(
            "Nothing was put in the stash list: no changes are set aside any more, or a merge is \
             in progress and puts them back when it ends."
                .to_string(),
        ));
    }
    git_exec(root, &["merge", "--quit"]).map(|_| ())
}

/// First words of what is said of the changes git had set aside before an action that then failed
/// ([`note_of`]).
const BACK: &str = "Your uncommitted changes are back in the files";
const LISTED: &str = "Your uncommitted changes are in the stash (its 'autostash' entry)";

/// What a failed (or cancelled) pull, merge or rebase says of the changes git had set aside: the
/// sentence CtrlGit put before git's own words.
pub fn note_of(error: &str) -> Option<&str> {
    let start = [BACK, LISTED]
        .iter()
        .filter_map(|words| error.find(words))
        .min()?;
    error[start..].lines().next()
}

/// After the words of [`note_of`]: the action was done, and git was stopped after it.
pub(crate) const STOPPED_AFTER_IT: &str = ", but Git was stopped before its end, as it ran a hook or \
                                           put your changes back.";

/// Runs `run`, a pull, a merge or a fast-forward, and when it fails before it began brings back the
/// uncommitted changes git had set aside for it ([`bring_back`]). `done`: "Pulled"; `not_done`:
/// "pulled"; `target`: what it merges, to name the files git had written.
pub(crate) fn with_the_changes_back<T>(
    root: &str,
    (done, not_done): (&str, &str),
    target: &str,
    run: impl FnOnce() -> AppResult<T>,
) -> AppResult<T> {
    // With the branch's file damaged git writes the files, then fails to move it, and they stay as
    // changes. A new branch, with no commit, is merged into as git does.
    crate::git::head::commit_checked_out(root, &format!("Nothing was {not_done}"))?;
    refuse_over_changes_set_aside(root, not_done)?;
    let was_at = super::checked_out(root).tip;
    run().map_err(|error| bring_back(root, error, Some((done, was_at)), Some(target)))
}

/// `result` of a rebase just run: one git could not begin is ended, and the changes set aside for it
/// come back ([`bring_back`]).
pub(crate) fn after_a_rebase<T>(root: &str, result: AppResult<T>) -> AppResult<T> {
    result.map_err(|error| bring_back(root, error, None, None))
}

/// `error` of an action that may have left the uncommitted changes where only git finds them, with
/// what became of them said first. They go back in the files when those are as the last commit has
/// them; else they are put in the list of stashes, never mixed with what git had already written.
///
/// Nothing while an operation is in progress: its end puts them back. A rebase (`moved` and `target` `None`)
/// has its own place for them: a `MERGE_AUTOSTASH` there is an earlier pull's, with its note above the graph. A rebase that never began
/// ([`crate::git::gitdir::rebase_half_made`]) is ended, with a branch still checked out. Four git
/// commands, only after such an error, and not stopped by the *Cancel* that caused it.
fn bring_back(
    root: &str,
    error: AppError,
    moved: Option<(&str, Option<String>)>,
    target: Option<&str>,
) -> AppError {
    if matches!(error, AppError::Refused(_)) {
        return error;
    }
    crate::git::exec::not_cancelled(|| {
        let cancelled = crate::git::exec::is_cancelled(&error.to_string());
        // Done, and stopped as it cleaned up.
        if let Ok(Some(note)) = super::ended::clean_up(root) {
            let done = moved.as_ref().map_or("Rebased", |(done, _)| done);
            let note = note.map(|note| format!(" {note}")).unwrap_or_default();
            return AppError::PartlyDone(format!("{done}{STOPPED_AFTER_IT}{note}"));
        }
        let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
            return error;
        };
        let of_a_merge = target
            .is_some()
            .then(|| left_in(&dirs.git_dir).or_else(|| in_a_reftable(root, &dirs)))
            .flatten();
        let note = if let Some(id) = of_a_merge {
            match git_exec(root, &["merge", "--quit"]) {
                Ok(_) => Some(put_back(root, &id)),
                Err(_) => None,
            }
        } else {
            end_a_rebase_never_begun(root, &dirs.git_dir)
        };
        let at = moved.filter(|(_, was_at)| {
            cancelled
                && crate::git::gitdir::detect_operation(Path::new(root)).is_none()
                && super::checked_out(root).tip != *was_at
        });
        if let Some((done, _)) = at {
            // The branch moved: done, whatever *Cancel* stopped after it.
            let note = note.map(|note| format!(" {note}")).unwrap_or_default();
            return AppError::PartlyDone(format!("{done}{STOPPED_AFTER_IT}{note}"));
        }
        let Some(mut note) = note else {
            return error;
        };
        // After a *Cancel* the window counts them itself (`action_check::HalfDone`).
        if !cancelled && let Some(target) = target {
            note.push_str(&new_files_left(root, target));
        }
        AppError::PartlyDone(format!("{note}\n{error}"))
    })
}

/// With the reftable format: asked to git, only after a failure.
fn in_a_reftable(root: &str, dirs: &crate::git::gitdir::GitDirs) -> Option<String> {
    if !dirs.common_dir.join("reftable").is_dir() || dirs.git_dir.join("MERGE_HEAD").exists() {
        return None;
    }
    let id = git_exec(root, &["rev-parse", "--verify", "-q", "MERGE_AUTOSTASH"]).ok()?;
    Some(id.trim().to_string()).filter(|id| !id.is_empty())
}

/// Ends a rebase git was stopped in before it had written what it goes back to: nothing of it can go
/// on. Left to *Abort* with no branch checked out (`rebase.backend = apply` on its way), which says
/// what to do then.
fn end_a_rebase_never_begun(root: &str, git_dir: &Path) -> Option<String> {
    if !crate::git::gitdir::rebase_half_made(git_dir) || super::checked_out(root).branch.is_none() {
        return None;
    }
    // Empty when git was stopped, or had no room, as it wrote it: the files are changed only after that.
    let id = ["rebase-merge/autostash", "rebase-apply/autostash"]
        .iter()
        .find_map(|file| crate::git::gitdir::id_in_file(&git_dir.join(file)));
    git_exec(root, &["rebase", "--quit"]).ok()?;
    crate::interactive_rebase::clean_rebase_work_dir(root);
    id.map(|id| put_back(root, &id))
}

/// The stash `id`, just put in the list, back in the files when no tracked file is changed; what
/// became of it.
pub(super) fn put_back(root: &str, id: &str) -> String {
    // No stash holds the work inside a submodule, nor does applying one touch it.
    let args = [
        "status",
        "--porcelain",
        "--untracked-files=no",
        "--ignore-submodules=all",
    ];
    let as_committed = git_exec(root, &args).is_ok_and(|changed| changed.trim().is_empty());
    // git was stopped with all of them back in the files, before it forgot the stash.
    if !as_committed && super::branch::already_in_the_files(root, id) {
        return format!("{BACK}.");
    }
    if !as_committed {
        return format!(
            "{LISTED}: discard what is left in the files, then apply it to have them back."
        );
    }
    match super::pop_autostash_id(root, id) {
        Ok(super::AutostashPopped::Applied) => format!("{BACK}."),
        Ok(super::AutostashPopped::Conflicts) => {
            format!(
                "{BACK}, with conflicts to resolve; the stash has them too (its 'autostash' entry)."
            )
        }
        _ => format!("{LISTED}: apply it to have them back."),
    }
}

/// The new files of `target` git had written before it failed, named: the same action is refused over
/// them. Only those whose content is `target`'s, never one of the user's.
pub(super) fn new_files_left(root: &str, target: &str) -> String {
    let there = |path: &str| std::fs::symlink_metadata(Path::new(root).join(path)).is_ok();
    let added = git_exec(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=A",
            "HEAD",
            target,
            "--",
        ],
    )
    .unwrap_or_default();
    let added: Vec<String> = added
        .split('\0')
        .filter(|path| !path.is_empty() && !path.contains(['\n', '\r']) && there(path))
        .map(str::to_string)
        .collect();
    if added.is_empty() {
        return String::new();
    }
    let mut left: Vec<String> = super::index::same_as_in_commit(root, target, &added)
        .unwrap_or_default()
        .into_iter()
        .collect();
    left.sort();
    match left.as_slice() {
        [] => String::new(),
        [one] => format!(
            " Git had already written a new file, '{one}': discard it before you try again."
        ),
        more => format!(
            " Git had already written {} new files ({}): discard them before you try again.",
            more.len(),
            super::partial::named(more)
        ),
    }
}

/// *Abort* of a merge, `abort`: when git refuses it, it has already forgotten `MERGE_AUTOSTASH`, and
/// the next *Abort* would leave the changes nowhere. Put back where the merge finds them.
pub(crate) fn keeping_the_autostash<T>(
    root: &str,
    abort: impl FnOnce() -> AppResult<T>,
) -> AppResult<T> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root)).map(|dirs| dirs.git_dir);
    let held = git_dir.as_deref().and_then(merge_autostash);
    abort().map_err(|error| {
        let (Some(git_dir), Some(id)) = (git_dir, held) else {
            return error;
        };
        if merge_autostash(&git_dir).is_some() || !git_dir.join("MERGE_HEAD").exists() {
            return error;
        }
        let again = crate::git::exec::not_cancelled(|| {
            git_exec(root, &["update-ref", "MERGE_AUTOSTASH", &id, ""])
        });
        let now = if again.is_ok() {
            "Your uncommitted changes from before the merge are still set aside: they come back when \
             it ends."
                .to_string()
        } else {
            format!(
                "Your uncommitted changes from before the merge are in commit {id}: Find dropped \
                 stashes lists it."
            )
        };
        match error {
            AppError::GitError(said) => AppError::GitError(format!("{said}\n{now}")),
            error => AppError::General(format!("{error}\n{now}")),
        }
    })
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

    use super::*;

    /// git stopped, or with no room left, as it wrote which stash it had made: the files are as they were,
    /// and nothing is in the list. Said to be there, with *discard what is left in the files*, the changes
    /// were lost by whoever did so.
    #[test]
    fn rebase_onto__changes_git_had_not_set_aside_yet_are_never_said_to_be_in_the_stash() {
        for ended_by_abort in [false, true] {
            let me = std::env::temp_dir().join(format!(
                "ctrlgit_no_autostash_{ended_by_abort}_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&me);
            std::fs::create_dir_all(&me).unwrap();
            let root = me.to_str().unwrap();
            for args in [
                &["init", "-q", "-b", "main"][..],
                &["config", "user.name", "Test"],
                &["config", "user.email", "test@example.invalid"],
                &["config", "core.autocrlf", "false"],
                &["commit", "-q", "--allow-empty", "-m", "base"],
            ] {
                git_exec(root, args).unwrap();
            }
            std::fs::write(me.join("a.txt"), "one\n").unwrap();
            git_exec(root, &["add", "a.txt"]).unwrap();
            git_exec(root, &["commit", "-qm", "one"]).unwrap();
            std::fs::write(me.join("a.txt"), "mine\n").unwrap();
            std::fs::create_dir_all(me.join(".git/rebase-merge")).unwrap();
            std::fs::write(me.join(".git/rebase-merge/autostash"), "").unwrap();

            if ended_by_abort {
                super::super::abort_operation(root, "rebase").unwrap();
            } else {
                assert_eq!(end_a_rebase_never_begun(root, &me.join(".git")), None);
            }

            assert!(!me.join(".git/rebase-merge").exists(), "it is over");
            assert_eq!(git_exec(root, &["stash", "list"]).unwrap(), "");
            assert_eq!(std::fs::read_to_string(me.join("a.txt")).unwrap(), "mine\n");
            let _ = std::fs::remove_dir_all(&me);
        }
    }
}
