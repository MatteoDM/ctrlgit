//! Merge, rebase, reset, cherry-pick and revert, and the order commits are replayed in.

use super::*;

pub fn merge(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "reference")?;
    git_exec(root, &["merge", ref_name])?;
    Ok(())
}

pub fn rebase(root: &str, onto: &str, branch: Option<&str>) -> AppResult<()> {
    not_an_option(onto, "reference")?;
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    let mut args = vec!["rebase", onto];
    if let Some(b) = branch {
        args.push(b);
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn reset(root: &str, hash: &str, mode: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    let mode_flag = format!("--{}", mode);
    git_exec(root, &["reset", &mode_flag, hash])?;
    Ok(())
}

pub fn cherry_pick(root: &str, hash: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    git_exec(root, &["cherry-pick", hash])?;
    Ok(())
}

pub fn cherry_pick_multiple(root: &str, hashes: &[String]) -> AppResult<()> {
    cherry_pick_with_mainline(root, hashes, None)
}

/// Cherry-picks `hashes`, oldest first. A merge commit is applied as the changes it brought to
/// its parent number `mainline` (`git cherry-pick -m`: 1 is the branch it was merged into, so
/// the merged branch's changes are picked); without one a merge is refused with a sentence
/// saying so, instead of git's "is a merge but no -m option was given".
pub fn cherry_pick_with_mainline(
    root: &str,
    hashes: &[String],
    mainline: Option<u32>,
) -> AppResult<()> {
    replay_commits(root, "cherry-pick", hashes, mainline, true)
}

pub fn revert(root: &str, hash: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    git_exec(root, &["revert", "--no-edit", hash])?;
    Ok(())
}

pub fn revert_multiple(root: &str, hashes: &[String]) -> AppResult<()> {
    revert_with_mainline(root, hashes, None)
}

/// Reverts `hashes`, newest first. A merge commit is reverted against its parent number
/// `mainline` (`git revert -m`: 1 is the branch it was merged into, so what the merge brought
/// goes away); without one a merge is refused with a sentence saying so.
pub fn revert_with_mainline(root: &str, hashes: &[String], mainline: Option<u32>) -> AppResult<()> {
    replay_commits(root, "revert", hashes, mainline, false)
}

/// The merge commits among `hashes`, each with its parents, first parent first.
pub fn merge_commits_among(root: &str, hashes: &[String]) -> AppResult<Vec<(String, Vec<String>)>> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec![
        "rev-list",
        "--no-walk=unsorted",
        "--min-parents=2",
        "--parents",
    ];
    args.extend(hashes.iter().map(String::as_str));
    Ok(git_exec(root, &args)?
        .lines()
        .filter_map(|line| {
            let mut ids = line.split_whitespace().map(str::to_string);
            Some((ids.next()?, ids.collect()))
        })
        .collect())
}

fn replay_commits(
    root: &str,
    command: &str,
    hashes: &[String],
    mainline: Option<u32>,
    oldest_first: bool,
) -> AppResult<()> {
    if hashes.is_empty() {
        return Ok(());
    }
    let merges = merge_commits_among(root, hashes)?;
    let mainline_arg = match (merges.first(), mainline) {
        (Some((merge, _)), None) => {
            return Err(AppError::GitError(format!(
                "Commit {} is a merge: choose which parent's side to keep to {command} it.",
                &merge[..7.min(merge.len())]
            )));
        }
        (Some(_), Some(parent)) => {
            if let Some((merge, parents)) = merges
                .iter()
                .find(|(_, parents)| parents.len() < parent as usize)
            {
                return Err(AppError::GitError(format!(
                    "Merge {} has {} parents, not {parent}.",
                    &merge[..7.min(merge.len())],
                    parents.len()
                )));
            }
            // git >= 2.21 takes -m for the commits in the list that are not merges, too.
            Some(parent.to_string())
        }
        (None, _) => None,
    };

    let sorted_hashes = in_graph_order(root, hashes, oldest_first);

    let mut args = vec![command];
    if command == "revert" {
        args.push("--no-edit");
    }
    if let Some(parent) = mainline_arg.as_deref() {
        args.extend(["-m", parent]);
    }
    args.extend(sorted_hashes.iter().map(String::as_str));
    git_exec(root, &args)?;
    Ok(())
}

/// `hashes` as full ids in the graph's order: parents before children with `oldest_first`,
/// children first without. Commit dates alone don't give it: a rebase or a script gives several
/// commits the same second, and a selection comes in any order. The walk goes no further back
/// than the parents of the selection's common ancestor; a commit it does not reach (unrelated
/// histories) follows by date, and when git can't say, the order given stays.
fn in_graph_order(root: &str, hashes: &[String], oldest_first: bool) -> Vec<String> {
    let lines = |output: String| -> Vec<String> {
        output
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect()
    };
    let mut by_date = vec!["rev-list", "--no-walk=sorted"];
    if oldest_first {
        by_date.push("--reverse");
    }
    by_date.extend(hashes.iter().map(String::as_str));
    let Ok(dated) = git_exec(root, &by_date).map(lines) else {
        return hashes.to_vec();
    };
    if dated.len() < 2 {
        return if dated.is_empty() {
            hashes.to_vec()
        } else {
            dated
        };
    }
    let mut base_args = vec!["merge-base", "--octopus"];
    base_args.extend(dated.iter().map(String::as_str));
    let Ok(base) = git_exec(root, &base_args).map(|base| base.trim().to_string()) else {
        return dated;
    };
    let parents_of_base = format!("{base}^@");
    let mut walk = vec!["rev-list", "--topo-order"];
    if oldest_first {
        walk.push("--reverse");
    }
    walk.extend(dated.iter().map(String::as_str));
    walk.extend(["--not", parents_of_base.as_str()]);
    let wanted: std::collections::HashSet<&str> = dated.iter().map(String::as_str).collect();
    let mut sorted: Vec<String> = git_exec(root, &walk)
        .map(lines)
        .unwrap_or_default()
        .into_iter()
        .filter(|id| wanted.contains(id.as_str()))
        .collect();
    for id in &dated {
        if !sorted.contains(id) {
            sorted.push(id.clone());
        }
    }
    sorted
}
