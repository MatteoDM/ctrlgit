//! A merge, rebase, cherry-pick, revert or `git am` that is stopped is never ended by the way
//! (decision D32): what would close it, start another one on top of it or put its files aside is
//! refused before git runs, and the refusal says how to get out of it.
//!
//! git does most of these without a word (2.35 to 2.56, the same): `git reset`, `git stash` and a
//! rebase with an autostash forget a merge, a cherry-pick or a revert, whose commit then has one
//! parent, or the wrong author; a stash or a reset at a conflict of a rebase takes the commit it
//! stopped at off the branch at the next *Continue*. A bisect is none of these: it is made of
//! checkouts, and nothing here refuses for it.
//!
//! `tests/history_moves.rs` reads the sources: every git command that moves the history goes
//! through one of these checks, or is listed there with its reason.

use super::*;

/// Why `then` ("stash", "pull") does not run while operation `kind`
/// ([`crate::git::gitdir::detect_operation`]) is stopped, and the way out: what an entry that is
/// off says, and the refusal of one that gets that far.
pub fn not_during(kind: &str, then: &str) -> String {
    format!(
        "{} is in progress: Continue or Abort it first, then {then}",
        an_operation(kind)
    )
}

fn refused(kind: &str, then: &str) -> AppError {
    AppError::Refused(format!("{}. Nothing was changed.", not_during(kind, then)))
}

/// Refuses while an operation is stopped in `root`, before git runs. A few probes, no git process.
pub(crate) fn refuse_during_an_operation(root: &str, then: &str) -> AppResult<()> {
    // "None" only when it is certain: one that can't be seen would be ruined.
    let kind = crate::git::gitdir::operation_or_unread(Path::new(root)).map_err(|why| {
        AppError::Refused(format!(
            "CtrlGit can't tell whether a merge or a rebase is in progress ({why}). Nothing was \
             changed: try again."
        ))
    })?;
    match kind.and_then(|_| stopped_operation(root)) {
        Some(kind) => Err(refused(&kind, then)),
        None => Ok(()),
    }
}

/// [`refuse_during_an_operation`], but at a stop of a rebase whose commit is already in the branch
/// ([`step_applied`]): there a reset and an amend are what the stop is for (a commit is split with
/// `git reset HEAD^`), and git forgets nothing.
pub(crate) fn refuse_but_at_an_applied_step(root: &str, then: &str) -> AppResult<()> {
    if step_applied(root) {
        return Ok(());
    }
    refuse_during_an_operation(root, then)
}

/// Whether the rebase in `root` is stopped with its commit already in the branch: as its files say
/// ([`step_applied_in`]), or made by hand at a stop on a conflict
/// ([`super::operation::stopped_commit_is_head`], one `git log`, only at such a stop).
pub fn step_applied(root: &str) -> bool {
    crate::git::gitdir::resolve_git_dirs(Path::new(root)).is_some_and(|dirs| {
        step_applied_in(&dirs.git_dir) || made_by_hand_at_the_stop(root, &dirs.git_dir)
    })
}

/// Whether the commit the rebase in Git directory `git_dir` stopped at was made by hand there.
pub(crate) fn made_by_hand_at_the_stop(root: &str, git_dir: &Path) -> bool {
    rebase_alone(git_dir).is_some_and(|merge| {
        merge.join("stopped-sha").is_file()
            && super::operation::stopped_commit_is_head(root, &merge)
    })
}

/// The folder of the rebase stopped in Git directory `git_dir`, with no other operation stopped on
/// top of it (a merge, a cherry-pick or a patch begun in a terminal at the stop).
fn rebase_alone(git_dir: &Path) -> Option<PathBuf> {
    let merge = git_dir.join("rebase-merge");
    let another = [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-apply",
    ];
    (merge.is_dir()
        && !crate::git::gitdir::rebase_half_made(git_dir)
        && !another.iter().any(|name| git_dir.join(name).exists()))
    .then_some(merge)
}

/// Whether the rebase in Git directory `git_dir` is stopped with its commit already in the branch,
/// from its files: at an `edit` or a `reword` (git writes `rebase-merge/amend`; it does so for a
/// `squash` or a `fixup` in conflict too, whose commit is not there), at a `break`, or at an `exec`
/// that failed.
pub(crate) fn step_applied_in(git_dir: &Path) -> bool {
    let Some(merge) = rebase_alone(git_dir) else {
        return false;
    };
    match super::operation::last_step_begun(&merge).as_deref() {
        Some("break" | "b" | "exec" | "x") => true,
        // git writes `amend` too for a `reword` in conflict on the empty commit that a rebase with `--root`
        // begins from (`squash-onto`): that one is not in the branch.
        Some("edit" | "e" | "reword" | "r") => {
            let id = |name: &str| crate::git::gitdir::read_small_text(&merge.join(name));
            id("amend").is_some_and(|amend| {
                id("squash-onto").is_none_or(|empty| empty.trim() != amend.trim())
            })
        }
        _ => false,
    }
}

/// Whether a series of cherry-picks or reverts in Git directory `git_dir` waits between two of its
/// commits (the next one could not start over a changed file, or the last was committed by hand):
/// only git's list of those to go is there, which a stash does not touch, and git itself says to
/// stash the changes in the way. Not with git's `MERGE_MSG` there: a revert a hook refused is
/// applied and staged, waits for its commit, and has no `REVERT_HEAD`.
pub(crate) fn between_two_picks(git_dir: &Path) -> bool {
    git_dir.join("sequencer/todo").is_file()
        && ![
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "MERGE_HEAD",
            "MERGE_MSG",
            "rebase-merge",
            "rebase-apply",
        ]
        .iter()
        .any(|name| git_dir.join(name).exists())
}

/// [`refuse_during_an_operation`] for a stash, which runs [`between_two_picks`], and where a commit is
/// taken apart ([`step_applied`]): git forgets nothing there, and says itself (`git help rebase`,
/// *Splitting commits*) to stash what is not committed yet, to test each part.
pub(crate) fn refuse_a_stash_during_an_operation(root: &str) -> AppResult<()> {
    if crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .is_some_and(|dirs| between_two_picks(&dirs.git_dir))
    {
        return Ok(());
    }
    refuse_but_at_an_applied_step(root, "stash")
}

/// Why *Skip* has nothing to skip at such a stop ([`step_applied`]): `git rebase --skip` keeps the
/// commit and throws away every change that is not committed. `commit`: the one it stopped at.
pub fn nothing_to_skip(commit: Option<&str>) -> String {
    match commit {
        Some(commit) => format!(
            "Nothing to skip: commit {commit} is already in the branch. Continue goes on and keeps \
             it (Continue without hooks, when one refused it); to take it out, reset to the commit before it, then Continue"
        ),
        None => "Nothing to skip: the rebase is stopped after a commit that is already in the \
                 branch. Continue goes on (Continue without hooks, when one refused it)"
            .to_string(),
    }
}
