//! In a sparse checkout git writes over a file it does not track where it refuses everywhere else
//! ("untracked working tree files would be overwritten"), and says only that it was "already present"
//! (2.35 to 2.56, FUZZFILES-1 of the search for lost work): a merge, a fast-forward, a rebase, a
//! cherry-pick, a revert, a stash put back, a patch applied as a commit, each step of a bisect, and
//! *Continue*, *Skip* and *Abort* of one that stopped. So every git CtrlGit starts for one of them comes
//! through [`before`], which refuses it first, in the words git uses elsewhere. A checkout and `git reset
//! --keep` are refused where they are asked for (`sparse::refuse_to_write_over_untracked`).
//!
//! What git would write is `git merge-tree`'s answer, step by step, as far as the first conflict, where git
//! stops: a file one side changed and the other took away, or one in a folder the other side renamed, is
//! written too, though no commit adds it. Where `merge-tree` can't say (a git before 2.38, or before 2.45 for
//! a series, and past [`FOLLOWED`] commits) it is every path the commits touch: a folder renamed on the way is
//! not seen there. A file with the content git writes loses nothing, one git ignores is written over
//! in every repository, and one out of the folders chosen stays, but in a conflict.
//!
//! Outside a sparse checkout nothing is read but the setting, in process.

use super::sparse::{Written, untracked_written_over, written_in};
use super::*;
use crate::over_repositories::{Taken, is_followed, steps_of, steps_of_picks};
use std::collections::{HashMap, HashSet};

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
    // A stash is merged into the index, and what goes on starts from the resolution staged; the rest from
    // `HEAD`.
    let stash = args[at] == "stash";
    let ours = (stash || args.contains(&"--continue"))
        .then(|| git_exec(root, &["write-tree"]).ok())
        .flatten()
        .map(|tree| tree.trim().to_string());
    refuse(&top, ours, stash, &steps_of(root, args, at, stdin, edited))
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
        None,
        false,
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
    refuse(root, None, false, &steps)
}

/// How many commits of a series are followed one by one, a `git merge-tree` each.
const FOLLOWED: usize = 50;

fn refuse(root: &str, ours: Option<String>, stash: bool, steps: &[Taken]) -> AppResult<()> {
    if steps.is_empty() {
        return Ok(());
    }
    let mut conflicts = HashSet::new();
    let written = written_by(root, ours, steps, &mut conflicts)?;
    let merges = steps
        .iter()
        .filter(|step| matches!(step, Taken::Merge { .. }))
        .count();
    if stash || merges > 1 {
        // git writes the files a stash or a merge of several branches adds wherever they are; it gives the
        // one there another name, for a stash.
        conflicts.extend(written.iter().map(|file| file.path.clone()));
    }
    let lost = untracked_written_over(root, &written, &conflicts)?;
    if lost.is_empty() {
        return Ok(());
    }
    let named: String = lost.iter().map(|path| format!("\t{path}\n")).collect();
    let (by, before) = if steps.iter().all(|step| matches!(step, Taken::Move { .. })) {
        ("checkout", "switch branches")
    } else {
        ("merge", "merge")
    };
    Err(AppError::GitError(format!(
        "error: The following untracked working tree files would be overwritten by {by}:\n\
         {named}Please move or remove them before you {before}.\nAborting"
    )))
}

/// The files `steps` write from `ours` (`HEAD` when not given), in their order; those git may leave in
/// conflict in `conflicts` too. A step that cannot be read adds nothing: git says what it says.
fn written_by(
    root: &str,
    ours: Option<String>,
    steps: &[Taken],
    conflicts: &mut HashSet<String>,
) -> AppResult<Vec<Written>> {
    let first = steps
        .iter()
        .any(|step| matches!(step, Taken::Apply { from: None, .. }));
    let head = match &ours {
        Some(_) => None,
        None => commit_checked_out(root, "Nothing was changed")?,
    };
    // Asked of git only where there is no commit to compare with.
    let nothing = match first || (ours.is_none() && head.is_none()) {
        true => empty_tree(root)?,
        false => String::new(),
    };
    // On a branch with no commit yet everything a merge brings is new.
    let mut now_is_a_commit = head.is_some();
    let start = ours.or(head).unwrap_or_else(|| nothing.clone());
    let mut now = start.clone();
    let mut trees = None;
    let mut takes_trees = || {
        *trees.get_or_insert_with(|| {
            super::replay::git_version(root)
                .is_some_and(|(major, minor, _)| (major, minor) >= MERGE_TREE_TREES_GIT)
        })
    };
    let mut written = Vec::new();
    // From one to the next: what git certainly writes, and what the commits touch.
    let (mut followed, mut touched) = (Vec::new(), Vec::new());
    let makes_merges = steps.iter().any(|step| matches!(step, Taken::Back { .. }));
    let mut labels: HashMap<&String, (String, bool)> = HashMap::new();
    let mut adrift = false;
    for step in steps {
        let (base, to) = match step {
            Taken::Move { to } => {
                followed.push((now, to.clone()));
                (now, now_is_a_commit) = (to.clone(), true);
                continue;
            }
            Taken::Patch { paths } => {
                for (path, new) in paths {
                    // One it changes git writes wherever the file is, one a patch before made too.
                    if !new {
                        conflicts.insert(path.clone());
                    }
                    written.push(Written {
                        path: path.clone(),
                        id: String::new(),
                        submodule: false,
                        new: true,
                    });
                }
                continue;
            }
            Taken::Label { name } => {
                labels.insert(name, (now.clone(), now_is_a_commit));
                continue;
            }
            Taken::Back { name } => {
                if let Some((then, commit)) = labels.get(name) {
                    followed.push((now, then.clone()));
                    (now, now_is_a_commit) = (then.clone(), *commit);
                }
                continue;
            }
            Taken::Merge { to } => (None, to),
            Taken::Apply { from, to } => (Some(from.as_ref().unwrap_or(&nothing)), to),
        };
        let can = !adrift
            && touched.is_empty()
            && followed.len() < FOLLOWED
            && ((now_is_a_commit && base != Some(&nothing)) || takes_trees());
        if can && let Ok((tree, left)) = super::merge_tree(root, base.map(String::as_str), &now, to)
        {
            followed.push((now, tree.clone()));
            (now, now_is_a_commit) = (tree, false);
            if !left.is_empty() {
                conflicts.extend(left);
                if !makes_merges {
                    // git stops here, and what goes on is looked at again.
                    break;
                }
                // It may not: a merge made again is followed as what its commit changed.
                adrift = true;
            }
            continue;
        }
        let from = match base {
            Some(base) => base.clone(),
            None => match git_exec(root, &["merge-base", &start, to]) {
                Ok(base) => base.trim().to_string(),
                Err(_) => empty_tree(root)?,
            },
        };
        touched.push((from, to.clone()));
    }
    written.extend(
        between(root, &followed)?
            .into_iter()
            .filter(|file| file.new),
    );
    let mut known: HashSet<String> = written.iter().map(|file| file.path.clone()).collect();
    for file in between(root, &touched)? {
        // Changed by them and not here, where one did not bring it: a conflict, which git writes wherever
        // the file is.
        if known.insert(file.path.clone()) && !file.new {
            conflicts.insert(file.path.clone());
        }
        written.push(file);
    }
    Ok(written)
}

/// The files written from each commit or tree of `pairs` to the other. One `git diff-tree`, and one `git
/// cat-file` before it for more than one pair.
fn between(root: &str, pairs: &[(String, String)]) -> AppResult<Vec<Written>> {
    let how = ["-r", "--raw", "-z", "--no-abbrev", "--no-renames"];
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    if let [(from, to)] = pairs {
        let args = [&["diff-tree"], &how[..], &[from, to, "--"]].concat();
        // What can't be read adds nothing.
        return Ok(written_in(&git_exec(root, &args).unwrap_or_default()));
    }
    let mut asked = String::new();
    for name in pairs.iter().flat_map(|(from, to)| [from, to]) {
        asked += &format!("{name}^{{tree}}\n");
    }
    let check = ["cat-file", "--batch-check=%(objectname) %(objecttype)"];
    let listed = git_exec_stdin(root, &check, &asked)?;
    let trees: Vec<Option<&str>> = listed
        .lines()
        .map(|line| line.strip_suffix(" tree"))
        .collect();
    // One that can't be read adds nothing.
    let input: String = trees
        .chunks(2)
        .filter_map(|pair| {
            Some(format!(
                "{} {}\n",
                pair.first()?.as_ref()?,
                pair.get(1)?.as_ref()?
            ))
        })
        .collect();
    let args = [&["diff-tree", "--stdin"], &how[..]].concat();
    Ok(written_in(&git_exec_stdin(root, &args, &input)?))
}
