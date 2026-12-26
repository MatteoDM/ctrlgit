//! A merge git refuses, said before git starts.
//!
//! When `git merge` cannot make its merge commit (something is staged, or a file changed here is
//! one the merge writes), git from 2.38 on leaves nothing to chance with the files it knows are
//! changed: it saves them, runs `git reset --hard` and puts them back. What it does not save is
//! gone, and the message names only the file that was in the way: the changes of a file marked
//! *Assume Unchanged*, what stands where the last commit has a file or a folder, and in a sparse
//! checkout the changes of a file out of its folders; every change, when `apply.whitespace` keeps git
//! from putting them back. A merge that goes through, one that stops at
//! a conflict and a fast-forward git refuses touch none of it; nor do a rebase, a cherry-pick, a
//! revert and a stash applied, which reset nothing when git refuses them (each seen with Git 2.35,
//! 2.39, 2.45 and 2.56).
//!
//! So where something of the kind is there, and only there, git is asked first whether it would
//! refuse ([`before_merging`]), with the check it makes itself, on a copy of the index.

use super::remote::{AutostashConfig, MergeOptions, branch_merge_options, merge_options_autostash};
use super::replay::staged_files;
use super::working_tree_guard::{assumed_with_changes, quoted_names};
use super::*;
use std::collections::BTreeSet;

/// The first git that resets the working tree when it refuses a merge.
const RESETS_FROM: (u32, u32) = (2, 38);

/// Whether a merge git refuses could cost something in the working tree at `root`. Read in
/// process: the index, and the listing of its folders. In a sparse checkout one `git diff-index`:
/// any change of a tracked file counts there. What can't be read counts too: it only means that
/// git is asked.
pub(super) fn at_risk(root: &str) -> bool {
    use crate::git::inproc_state::LostByAReset;
    // With `apply.whitespace` set to an error git can't put back what it saved, and a space at the
    // end of a staged line costs every change.
    let kept_out = || {
        crate::git::inproc::config_string(root, "apply.whitespace")
            .ok()
            .flatten()
            .is_some_and(|value| value.starts_with("error"))
    };
    let found = if kept_out() {
        LostByAReset::Something
    } else if crate::git::inproc::enabled() {
        crate::git::inproc_state::lost_by_a_reset(root).unwrap_or(LostByAReset::Something)
    } else {
        LostByAReset::Something
    };
    let something = match found {
        LostByAReset::Nothing => false,
        LostByAReset::Something => true,
        LostByAReset::ChangesOutOfTheCone => git_exec(
            root,
            &["diff-index", "--quiet", "--ignore-submodules", "HEAD", "--"],
        )
        .is_err(),
    };
    something && git_version(root).is_none_or(|(major, minor, _)| (major, minor) >= RESETS_FROM)
}

/// Before `git merge <target>` into the branch checked out: refused when git would refuse it, and
/// its reset would take something along ([`at_risk`]). `autostash` and `fast_forward` (`--ff`,
/// `--no-ff`): what the command line says of them, else the settings do.
///
/// No git process where nothing is at risk. Where something is: whether it is a merge at all (two
/// `git merge-base`), what is staged, the merge's result (`git merge-tree`), and git's own check
/// of the files (`git read-tree -n`).
pub(super) fn before_merging(
    root: &str,
    target: &str,
    autostash: Option<bool>,
    fast_forward: Option<&str>,
) -> AppResult<()> {
    if !at_risk(root) {
        return Ok(());
    }
    let config = AutostashConfig::read(root, None);
    let options = branch_merge_options(&config, None);
    let always_commits = || match fast_forward {
        Some(asked) => asked == "--no-ff",
        None => current_branch_name(root).is_some_and(|branch| merge_always_commits(root, &branch)),
    };
    let fast_forwards = is_in_history_of(root, "HEAD", target) && !always_commits();
    if options.refused || fast_forwards || is_in_history_of(root, target, "HEAD") {
        return Ok(());
    }
    if commit_checked_out(root, "Nothing was merged")?.is_none() {
        // A branch with no commit yet takes the other's files, or refuses, and resets nothing.
        return Ok(());
    }
    let autostash = autostash.unwrap_or_else(|| merge_options_autostash(&config, &options));
    match why_refused(root, target, &options, autostash)? {
        Some(why) => Err(AppError::Refused(format!("Nothing was merged: {why}"))),
        None => Ok(()),
    }
}

/// Why git would refuse the merge of `target`; `None` when it would not, or when that can't be
/// known beforehand.
fn why_refused(
    root: &str,
    target: &str,
    options: &MergeOptions,
    autostash: bool,
) -> AppResult<Option<String>> {
    if !autostash {
        let staged = staged_files(root, "Nothing was merged")?;
        if !staged.is_empty() {
            let (is, it) = is_it(staged.len());
            return Ok(Some(format!(
                "{} {is} staged, and git makes a merge commit only with nothing staged. Commit, \
                 stash or unstage {it} first.",
                quoted_names(&staged.iter().collect::<Vec<_>>())
            )));
        }
    }
    if options.strategy.as_deref() == Some("ours") {
        // It writes no file.
        return Ok(None);
    }
    let mut merge = vec!["merge-tree", "--write-tree", "--name-only", "-z"];
    if options.allow_unrelated_histories {
        merge.push("--allow-unrelated-histories");
    }
    let strategy: Vec<String> = options
        .strategy_options
        .iter()
        .map(|option| format!("-X{option}"))
        .collect();
    merge.extend(strategy.iter().map(String::as_str));
    merge.extend(["HEAD", target]);
    // It ends with 1 for a merge with conflicts, its tree written all the same. Any other failure
    // (no commit in common, …) is one `git merge` says before it touches anything.
    let Some(result) = git_exec(root, &merge).ok().and_then(tree_written) else {
        return Ok(None);
    };
    let args = ["diff-tree", "-r", "-z", "--name-status", "--no-renames"];
    let differs = git_exec(root, &[&args[..], &["HEAD", &result, "--"]].concat())?;
    // `<status>\0<path>\0`: what the merge writes, and what it deletes.
    let (mut written, mut deleted) = (BTreeSet::new(), BTreeSet::new());
    let mut fields = differs.split('\0');
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        if status == "D" {
            deleted.insert(path);
        } else {
            written.insert(path);
        }
    }
    let index = git_exec(root, &["rev-parse", "--git-path", "index"])?;
    let scratch = super::patch::ScratchIndex::copy_of(&super::patch::in_repository(
        root,
        Path::new(index.trim()),
    ))?;
    let scratch_path = scratch.0.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", scratch_path.as_str())];
    // Files only touched are not changed: git looks at them again too before it merges.
    let _ = git_exec_env(root, &["update-index", "-q", "--refresh"], &env);
    let refusal = git_exec_env(
        root,
        &["read-tree", "-n", "-m", "-u", "HEAD", &result],
        &env,
    )
    .err();
    let Some(refusal) = refusal else {
        return Ok(None);
    };
    let there = |path: &String| {
        (written.contains(path.as_str()) || deleted.contains(path.as_str()))
            && std::fs::symlink_metadata(Path::new(root).join(path)).is_ok()
    };
    let mut hidden = assumed_with_changes(root)?;
    hidden.retain(there);
    let mut changed: Vec<String> = Vec::new();
    if !autostash {
        let more = git_exec_env(root, &["diff-files", "--name-only", "-z"], &env)?;
        changed.extend(more.split('\0').map(str::to_string));
    }
    changed.retain(|path| there(path) && !hidden.contains(path));
    changed.sort();
    changed.dedup();
    let in_the_way = untracked_in_the_way(root, &written)?;
    let mut why = Vec::new();
    if !changed.is_empty() {
        why.push(format!(
            "{} {} changed here, and the merge changes {} too. Commit or stash the changes first.",
            quoted_names(&changed.iter().collect::<Vec<_>>()),
            is_it(changed.len()).0,
            is_it(changed.len()).1
        ));
    }
    if !hidden.is_empty() {
        let (is, it) = is_it(hidden.len());
        why.push(format!(
            "{} {is} changed here, which Assume Unchanged hides, and the merge changes {it} too. Turn \
             Assume Unchanged off for {it} (Locally Ignored Files), then commit or stash the changes.",
            quoted_names(&hidden.iter().collect::<Vec<_>>())
        ));
    }
    if !in_the_way.is_empty() {
        let (is, it) = is_it(in_the_way.len());
        why.push(format!(
            "{} {is} not tracked, and the merge writes a file there. Move {it} away, or commit \
             {it}, first.",
            quoted_names(&in_the_way.iter().collect::<Vec<_>>())
        ));
    }
    if why.is_empty() && !autostash {
        // One of the files changed that is none of these: as git says it.
        why.push(refusal.to_string());
    }
    // With an autostash the changes git saves first are in nobody's way.
    Ok((!why.is_empty()).then(|| why.join(" ")))
}

fn is_it(count: usize) -> (&'static str, &'static str) {
    if count == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    }
}

/// The untracked files, not ignored (git writes over those), where git writes one of
/// `written`: at its path, at a folder above it, or in a folder that has its name.
pub(super) fn untracked_in_the_way(root: &str, written: &BTreeSet<&str>) -> AppResult<Vec<String>> {
    let untracked = git_exec(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z", "--"],
    )?;
    let folders: BTreeSet<&str> = written.iter().flat_map(|path| folders_of(path)).collect();
    Ok(untracked
        .split('\0')
        .filter(|path| !path.is_empty())
        .filter(|path| {
            written.contains(path)
                || folders.contains(path)
                || folders_of(path).any(|folder| written.contains(folder))
        })
        .map(str::to_string)
        .collect())
}

/// The folders above `path`.
fn folders_of(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(at, _)| &path[..at])
}

/// The tree `git merge-tree` wrote: the first of its fields.
fn tree_written(output: String) -> Option<String> {
    let id = output.split('\0').next()?.trim().to_string();
    crate::git::inproc_cache::is_object_id(&id).then_some(id)
}
