//! In a sparse checkout git writes over a file it does not track where it refuses everywhere else
//! ("untracked working tree files would be overwritten"), and says only that it was "already present"
//! (2.35 to 2.56, FUZZFILES-1 of the search for lost work): a merge, a fast-forward, a rebase, a
//! cherry-pick, a revert, a stash put back, a patch applied as a commit, each step of a bisect, and
//! *Continue*, *Skip* and *Abort* of one that stopped. So every git CtrlGit starts for one of them comes
//! through [`before`], which refuses it first, in the words git uses elsewhere. A checkout and `git reset
//! --keep` are refused where they are asked for (`sparse::refuse_to_write_over_untracked`).
//!
//! What git would write is `git merge-tree`'s answer for a single merge, pick or stash: a file one side
//! changed and the other took away, or one in a folder the other side renamed, is written too, though
//! no commit adds it. For a series of commits it is every path they touch: a folder renamed on the way
//! is not seen there. A file with the content git writes loses nothing, one git ignores is written over
//! in every repository, and one out of the folders chosen stays, but in a conflict.
//!
//! Outside a sparse checkout nothing is read but the setting, in process.

use super::sparse::{Written, untracked_written_over, written_in};
use super::*;
use crate::over_repositories::{Taken, is_followed, steps_of, steps_of_picks};
use std::collections::HashSet;

/// Refuses the git command `args` (its subcommand at `at`), given `stdin`, when it would write over an
/// untracked file in the sparse checkout at `root`; `edited` as for `over_repositories::before`.
pub(crate) fn before(
    root: &Path,
    args: &[&str],
    at: usize,
    stdin: Option<&[u8]>,
    edited: bool,
) -> AppResult<()> {
    let top = root.to_string_lossy();
    if !is_followed(args, at) || !super::sparse::is_sparse(&top) {
        return Ok(());
    }
    refuse(&top, &steps_of(root, args, at, stdin, edited))
}

/// The same for an interactive rebase of `commits` onto `base` (`over_repositories::before_picks`).
pub(crate) fn before_picks(
    root: &str,
    base: Option<&str>,
    commits: &[&str],
    as_they_are: usize,
) -> AppResult<()> {
    if !super::sparse::is_sparse(root) {
        return Ok(());
    }
    refuse(
        root,
        &steps_of_picks(Path::new(root), base, commits, as_they_are),
    )
}

/// The same for the commits a fetch just brought, for a pull git ends by itself.
pub(super) fn before_merging(root: &str, commits: &[String]) -> AppResult<()> {
    if !super::sparse::is_sparse(root) {
        return Ok(());
    }
    let steps: Vec<Taken> = commits
        .iter()
        .map(|to| Taken::Merge { to: to.clone() })
        .collect();
    refuse(root, &steps)
}

fn refuse(root: &str, steps: &[Taken]) -> AppResult<()> {
    let mut conflicts = HashSet::new();
    let written = written_by(root, steps, &mut conflicts);
    let lost = untracked_written_over(root, &written, &conflicts)?;
    if lost.is_empty() {
        return Ok(());
    }
    let named: String = lost.iter().map(|path| format!("\t{path}\n")).collect();
    Err(AppError::GitError(format!(
        "error: The following untracked working tree files would be overwritten by merge:\n\
         {named}Please move or remove them before you merge.\nAborting"
    )))
}

/// The files `steps` write, in their order; those left in conflict in `conflicts` too. A step that
/// cannot be read adds nothing: git says what it says.
fn written_by(root: &str, steps: &[Taken], conflicts: &mut HashSet<String>) -> Vec<Written> {
    let added = |from: &str, to: &str| {
        let args = [
            "diff-tree",
            "-r",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
            "--diff-filter=A",
            from,
            to,
            "--",
        ];
        git_exec(root, &args)
            .map(|listed| written_in(&listed))
            .unwrap_or_default()
    };
    let merges = steps
        .iter()
        .filter(|step| matches!(step, Taken::Apply { .. } | Taken::Merge { .. }))
        .count();
    let mut written = Vec::new();
    let mut touched = String::new();
    // What is checked out as the one merge is made.
    let mut ours = "HEAD";
    for step in steps {
        let (base, to) = match step {
            Taken::Move { to } => {
                written.extend(added("HEAD", to));
                ours = to;
                continue;
            }
            Taken::Patch { paths } => {
                written.extend(paths.iter().map(|path| Written {
                    path: path.clone(),
                    id: String::new(),
                    submodule: false,
                }));
                continue;
            }
            Taken::Merge { to } => (None, to),
            Taken::Apply { from, to } => (from.as_deref(), to),
        };
        let merge = matches!(step, Taken::Merge { .. });
        if merges == 1
            && (merge || base.is_some())
            && let Ok((tree, left)) = super::merge_tree(root, base, ours, to)
        {
            written.extend(added("HEAD", &tree));
            conflicts.extend(left);
        } else if merge {
            // One git `merge-tree` does not make (before 2.38, nothing in common).
            written.extend(added("HEAD", to));
        } else {
            // `<commit> <the one it is compared with>`.
            touched += &format!("{to} {}\n", base.unwrap_or_default());
        }
    }
    if !touched.is_empty() {
        let args = [
            "diff-tree",
            "--stdin",
            "--root",
            "--no-commit-id",
            "-r",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
        ];
        if let Ok(listed) = git_exec_stdin(root, &args, &touched) {
            written.extend(written_in(&listed));
        }
    }
    written
}
