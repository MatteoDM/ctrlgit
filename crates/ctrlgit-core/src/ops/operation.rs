//! The operation in progress (merge, rebase, cherry-pick, revert): what it is, its steps, continue,
//! abort, skip, and the lock files a dead git leaves.

use super::submodule::is_git_directory;
use super::*;

/// Whether `rev`, when it is a file git keeps for an operation (`MERGE_HEAD`), is a regular one: another
/// is as one not there, and never waited on. One `stat`, none for an id.
fn is_read_here(root: &str, rev: &str) -> bool {
    !rev.ends_with("_HEAD")
        || crate::git::gitdir::resolve_git_dirs(Path::new(root))
            .and_then(|dirs| std::fs::metadata(dirs.git_dir.join(rev)).ok())
            .is_none_or(|meta| meta.is_file())
}

/// The short id git gives `rev` (`core.abbrev`), or `None` when `rev` names nothing.
pub(super) fn short_hash(root: &str, rev: &str) -> Option<String> {
    if !is_read_here(root, rev) {
        return None;
    }
    if crate::git::inproc::enabled() {
        match crate::git::inproc::short_id(root, rev) {
            Ok(hash) => return hash,
            Err(e) => log::debug!("in-process rev-parse --short {rev} fell back to git: {e}"),
        }
    }
    git_exec(root, &["rev-parse", "--verify", "--quiet", "--short", rev])
        .ok()
        .map(|hash| hash.trim().to_string())
        .filter(|hash| !hash.is_empty())
}

/// A branch pointing at `rev`, local ones first, or `None`.
fn branch_at(root: &str, rev: &str) -> Option<String> {
    if !is_read_here(root, rev) {
        return None;
    }
    let in_process = crate::git::inproc::enabled()
        .then(|| crate::git::inproc::branches_at(root, rev))
        .and_then(|names| {
            names
                .map_err(|e| {
                    log::debug!("in-process for-each-ref --points-at fell back to git: {e}")
                })
                .ok()
        });
    let mut names: Vec<String> = match in_process {
        Some(names) => names,
        None => git_exec(
            root,
            &[
                "for-each-ref",
                "--points-at",
                rev,
                "--format=%(refname)",
                "refs/heads",
                "refs/remotes",
            ],
        )
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect(),
    };
    names.sort_by_key(|name| !name.starts_with("refs/heads/"));
    names.into_iter().next().map(|name| {
        name.strip_prefix("refs/heads/")
            .or_else(|| name.strip_prefix("refs/remotes/"))
            .unwrap_or(&name)
            .to_string()
    })
}

/// The value of `key` in the repository's configuration, read in process when possible.
fn config_value(root: &str, key: &str) -> Option<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::config_string(root, key) {
            Ok(value) => return value,
            Err(e) => log::debug!("in-process config --get {key} fell back to git: {e}"),
        }
    }
    git_exec(root, &["config", "--get", key]).ok()
}

/// The string that starts a comment line in a commit message: `core.commentString`, else
/// `core.commentChar`, else `#`. `auto` (git picks a character the message does not use) is
/// returned as is.
fn comment_string(root: &str) -> String {
    ["core.commentString", "core.commentChar"]
        .iter()
        .find_map(|key| config_value(root, key))
        .map(|value| value.trim_end_matches(['\r', '\n']).to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "#".to_string())
}

/// The message git prepared for a stopped merge, rebase, cherry-pick or revert without the
/// comment block it appends at the end (`# Conflicts:` and the conflicted files). Only that
/// block goes: lines of the message itself that start with the comment character, such as a
/// `## Summary` heading or `#123`, stay. `comment` is [`comment_string`]; with `auto`, the
/// character in front of `Conflicts:` is taken.
///
/// With `commit.cleanup=scissors` (in the configuration, or a continue of CtrlGit's before
/// 0.29.2 that left the next step stopped on a conflict), git puts its cut line above that block: `#
/// ------------------------ >8 ------------------------`, everything below which git ignores. It
/// and what follows go too.
pub fn without_conflicts_comment(text: &str, comment: &str) -> String {
    const CUT: &str = " ------------------------ >8 ------------------------";
    let all: Vec<&str> = text.lines().collect();
    let cut = all.iter().position(|line| {
        line.strip_suffix(CUT).is_some_and(|prefix| {
            // With `auto`, git's comment character: one that is not a letter or a digit.
            let auto = comment == "auto"
                && prefix.chars().count() == 1
                && prefix
                    .chars()
                    .all(|c| !c.is_alphanumeric() && !c.is_whitespace());
            auto || (!prefix.is_empty() && prefix == comment)
        })
    });
    let lines = &all[..cut.unwrap_or(all.len())];
    let block = (0..lines.len()).rev().find(|&index| {
        lines[index]
            .strip_suffix(" Conflicts:")
            .is_some_and(|prefix| {
                !prefix.is_empty()
                    && (comment == "auto" || prefix == comment)
                    && lines[index + 1..]
                        .iter()
                        .all(|after| after.trim().is_empty() || after.starts_with(prefix))
            })
    });
    lines[..block.unwrap_or(lines.len())]
        .join("\n")
        .trim()
        .to_string()
}

/// The branch checked out (`None`: detached HEAD or no repository), read in process when possible.
/// Its own name, without `refs/heads/`: never `git symbolic-ref --short`'s, which is `heads/x`
/// when a tag (or a reference `refs/x`) is also named `x` (see [`inproc::head_branch`]).
///
/// [`inproc::head_branch`]: crate::git::inproc::head_branch
pub fn current_branch_name(root: &str) -> Option<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::head_branch(root) {
            Ok(branch) => return branch,
            Err(e) => log::debug!("in-process symbolic-ref HEAD fell back to git: {e}"),
        }
    }
    git_exec(root, &["symbolic-ref", "--quiet", "HEAD"])
        .ok()
        .and_then(|full| full.trim().strip_prefix("refs/heads/").map(str::to_string))
        .filter(|branch| !branch.is_empty())
}

/// What is checked out: the branch (`None` when detached) and its commit (`None` on an unborn
/// branch). Read in process when possible.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckedOut {
    pub branch: Option<String>,
    pub tip: Option<String>,
}

/// [`CheckedOut`] in the repository at `root`: what an action ran on, for a retry that must act
/// on that alone.
pub fn checked_out(root: &str) -> CheckedOut {
    let tip = if crate::git::inproc::enabled()
        && let Ok(tip) = crate::git::inproc_state::head_commit(root)
    {
        tip
    } else {
        git_exec(root, &["rev-parse", "--verify", "--quiet", "HEAD"])
            .ok()
            .map(|tip| tip.trim().to_string())
            .filter(|tip| !tip.is_empty())
    };
    // As the refresh reads it (`RepoState::branch`): the full name without `refs/heads/`, never
    // `heads/x` (what `--short` prints for a branch named as a tag is too).
    let branch = if crate::git::inproc::enabled()
        && let Ok(branch) = crate::git::inproc_state::head_branch(root)
    {
        branch
    } else {
        git_exec(root, &["symbolic-ref", "--quiet", "HEAD"])
            .ok()
            .map(|name| name.trim().replace("refs/heads/", ""))
            .filter(|name| !name.is_empty())
    };
    CheckedOut { branch, tip }
}

/// Describes the in-progress `kind` operation ("merge", "rebase", "cherry-pick", "revert").
pub fn operation_detail(root: &str, kind: &str) -> Option<OperationDetail> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    let read = |name: &str| crate::git::gitdir::state_text(&git_dir.join(name)).ok();
    // A rebase commits the replayed commit with `rebase-merge/message`; am uses `rebase-apply/final-commit` or `rebase-apply/msg`; the others use MERGE_MSG.
    // Stopped after a reword's amend failed: the new message, which continuing commits.
    let reword = (kind == "rebase")
        .then(|| crate::interactive_rebase::failed_reword(root, &git_dir.join("rebase-merge")))
        .flatten();
    let message_file = if kind == "rebase" && git_dir.join("rebase-merge/message").is_file() {
        "rebase-merge/message"
    } else if kind == "am"
        || git_dir.join("rebase-apply/final-commit").is_file()
        || git_dir.join("rebase-apply/msg").is_file()
    {
        if git_dir.join("rebase-apply/final-commit").is_file() {
            "rebase-apply/final-commit"
        } else {
            "rebase-apply/msg"
        }
    } else {
        "MERGE_MSG"
    };
    let message = match &reword {
        Some((_, file)) => crate::git::gitdir::state_text(file).ok(),
        None => read(message_file),
    }
    .map(|text| without_conflicts_comment(&text, &comment_string(root)))
    .filter(|text| !text.is_empty());
    let current = || current_branch_name(root).unwrap_or_else(|| "HEAD".to_string());
    let (source, target) = match kind {
        "merge" => (
            branch_at(root, "MERGE_HEAD")
                .or_else(|| short_hash(root, "MERGE_HEAD"))
                .unwrap_or_else(|| "MERGE_HEAD".to_string()),
            current(),
        ),
        "rebase" => {
            let state = read("rebase-merge/head-name").or_else(|| read("rebase-apply/head-name"));
            let source = state
                .map(|name| name.trim().trim_start_matches("refs/heads/").to_string())
                .filter(|name| !name.is_empty() && name != "detached HEAD")
                .unwrap_or_else(|| "HEAD".to_string());
            let onto = read("rebase-merge/onto").or_else(|| read("rebase-apply/onto"));
            let target = onto
                .and_then(|hash| crate::git::gitdir::object_id(&hash))
                .and_then(|hash| branch_at(root, &hash).or_else(|| short_hash(root, &hash)))
                .unwrap_or_else(|| "upstream".to_string());
            (source, target)
        }
        "cherry-pick" | "revert" => {
            let head = if kind == "revert" {
                "REVERT_HEAD"
            } else {
                "CHERRY_PICK_HEAD"
            };
            (
                short_hash(root, head)
                    .map(|hash| format!("commit {hash}"))
                    .unwrap_or_else(|| "a commit".to_string()),
                current(),
            )
        }
        "am" => {
            let msg = read("rebase-apply/final-commit")
                .or_else(|| read("rebase-apply/msg"))
                .map(|s| s.lines().next().unwrap_or("").trim().to_string())
                .unwrap_or_else(|| "patch".to_string());
            (msg, current())
        }
        _ => return None,
    };
    let stopped_at = match kind {
        "rebase" => "REBASE_HEAD",
        "revert" => "REVERT_HEAD",
        "cherry-pick" => "CHERRY_PICK_HEAD",
        _ => "MERGE_HEAD",
    };
    let (current_step, total_steps) = operation_steps(root, &git_dir, kind);
    let cut_at = (kind == "rebase").then(|| cut_at(root, &git_dir)).flatten();
    let cut_merged = cut_at.is_some() && own_ref(root, &git_dir, "CHERRY_PICK_HEAD").is_some();
    let commit = match &cut_at {
        // `REBASE_HEAD` is an earlier stop's, if any.
        Some(CutAt::Commit(commit)) => Some(commit.clone()),
        Some(_) => None,
        None => short_hash(root, stopped_at),
    };
    Some(OperationDetail {
        kind: kind.to_string(),
        source,
        target,
        message,
        commit,
        current_step,
        total_steps,
        dropping: kind == "rebase" && crate::interactive_rebase::is_drop_in_progress(&git_dir),
        // A cherry-pick of the graph (D27): `source` stays the branch, as for any rebase (the
        // drop menu and the merge tool read it so); the window says *Picking commit <commit>
        // onto <source>*.
        picking: kind == "rebase"
            && crate::interactive_rebase::is_cherry_pick_in_progress(&git_dir),
        staged_are_resolutions: false,
        between_two_picks: between_two_picks(&git_dir),
        leaves_commit_out: false,
        step_applied: kind == "rebase" && step_applied_in(&git_dir),
        commit_split: kind == "rebase" && step_applied_in(&git_dir) && commit_split(root),
        // A reword of CtrlGit's whose amend failed stops on its `exec` line: a stop too.
        waits_for_user: kind == "rebase" && (reword.is_some() || rebase_waits_for_user(&git_dir)),
        leaves_the_bisect_on: crate::bisect::goes_on_beside(&git_dir),
        half_made: kind == "rebase" && crate::git::gitdir::rebase_half_made(&git_dir),
        done: matches!(kind, "merge" | "rebase") && super::ended::is_done(root, &git_dir),
        cut_at,
        cut_merged,
    })
}

/// Whether the rebase whose Git directory is `git_dir` stopped for the user with nothing to
/// resolve: at an `edit` (git writes `rebase-merge/amend` there, `error_with_patch`), at a step
/// git could not commit (`rebase-merge/stopped-sha`, which git writes when it stops on a step
/// and removes as the next one begins: a `--continue` a `prepare-commit-msg` hook refused, a
/// reword's commit refused; a conflict stop too, which [`operation_detail_with`] tells apart by
/// its resolutions once nothing is left in conflict; before 2.56 git puts such a step back on the todo list instead,
/// [`step_put_back`]), or at a `break` (the last line of `rebase-merge/done`). Never between two
/// steps: an `exec` running, or one that failed, leaves none of them (checked with git 2.56;
/// decision of Matteo of 14/12/2026, D6). A few small reads, no git process.
fn rebase_waits_for_user(git_dir: &Path) -> bool {
    let merge = git_dir.join("rebase-merge");
    if merge.join("amend").is_file()
        || merge.join("stopped-sha").is_file()
        || step_put_back(&merge).is_some()
    {
        return true;
    }
    matches!(last_step_begun(&merge).as_deref(), Some("break" | "b"))
}

/// The commit a series of cherry-picks or reverts waits at, [`between_two_picks`], when it was not
/// made: `--continue` drops it from the list all the same. `HEAD` is then where git's own last pick
/// left it (`sequencer/abort-safety`). Files alone, but for the short id.
fn next_pick_not_made(root: &str) -> Option<String> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    if !between_two_picks(&git_dir) {
        return None;
    }
    let read =
        |name: &str| crate::git::gitdir::list_text(&git_dir.join("sequencer").join(name)).ok();
    let left_at = read("abort-safety")?;
    if checked_out(root).tip.as_deref().map(str::trim) != Some(left_at.trim()) {
        return None;
    }
    let todo = read("todo")?;
    let (_, line) = todo_commands(&todo).next()?;
    let commit = (line.split_whitespace().nth(1))
        .filter(|commit| crate::git::gitdir::is_id_of_a_list(commit))?;
    Some(short_hash(root, commit).unwrap_or_else(|| commit.to_string()))
}

/// Whether `HEAD` is no longer the commit the rebase stopped at to edit (`rebase-merge/amend`): it
/// was reset (a split), or committed or amended there. git's *Continue* then refuses staged changes,
/// as it cannot tell what to do with them. Two reads, no git process.
fn commit_split(root: &str) -> bool {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return false;
    };
    crate::git::gitdir::state_text(&dirs.git_dir.join("rebase-merge/amend")).is_ok_and(
        |stopped_at| {
            checked_out(root)
                .tip
                .is_some_and(|head| head.trim() != stopped_at.trim())
        },
    )
}

/// Whether the rebase is stopped at a `break`, or at an `exec` of the plan's that failed: git then
/// refuses staged changes (2.39 with words of a file it could not open). Not at a reword of CtrlGit's
/// whose amend failed, which takes them. Two reads.
fn after_a_command(root: &str) -> bool {
    crate::git::gitdir::resolve_git_dirs(Path::new(root)).is_some_and(|dirs| {
        let merge = dirs.git_dir.join("rebase-merge");
        step_applied_in(&dirs.git_dir)
            && matches!(
                last_step_begun(&merge).as_deref(),
                Some("break" | "b" | "exec" | "x")
            )
            && crate::interactive_rebase::failed_reword(root, &merge).is_none()
    })
}

/// The command of the last step git began in the rebase whose folder is `merge`: the first word of
/// the last line of its `done`.
pub(super) fn last_step_begun(merge: &Path) -> Option<String> {
    let done = crate::git::gitdir::list_text(&merge.join("done")).ok()?;
    done.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))?
        .split_whitespace()
        .next()
        .map(str::to_string)
}

/// The step an operation in progress stopped at: its kind, the commit and its number. Never the
/// branches it names: a fetch that moves `origin/main` meanwhile leaves the same step.
pub fn step_name(kind: &str, detail: Option<&OperationDetail>) -> String {
    format!(
        "{kind}:{}:{:?}",
        detail.and_then(|d| d.commit.as_deref()).unwrap_or(""),
        detail.and_then(|d| d.current_step),
    )
}

/// The [`step_name`] of the operation in progress in `root` now, if one is.
pub fn operation_step(root: &str) -> Option<String> {
    let kind = crate::git::gitdir::detect_operation(Path::new(root))?;
    Some(step_name(&kind, operation_detail(root, &kind).as_ref()))
}

/// [`operation_detail`] of the operation `kind` in progress, if any, with whether the staged
/// files of its step are resolutions ([`has_resolutions`]), read only when that can matter:
/// nothing in conflict, and something staged (`working`) or a rebase that waits for the user.
/// Git writes `stopped-sha` at a conflict stop too, so a step whose conflicts were all resolved
/// keeping the current side, which leaves nothing staged, is told from an `edit` by its records
/// (counter-review of the 0.33's phase 3). A patch applied by `git am` is taken
/// for resolutions as before: git keeps the records of a commit made before it (checked with
/// git 2.56), so they do not tell its steps apart.
pub fn operation_detail_with(
    root: &str,
    kind: Option<&str>,
    working: &crate::types::WorkingState,
) -> Option<OperationDetail> {
    let kind = kind?;
    let mut detail = operation_detail(root, kind)?;
    // One `git log`, only at such a stop and once git's `MERGE_MSG` is gone: made by hand there, the
    // commit is in the branch; else, with nothing staged, going on leaves it out. Not a step git
    // before 2.40 could not start and put back on the todo list.
    if kind == "rebase"
        && working.conflicts.is_empty()
        && !detail.step_applied
        && !detail.half_made
        && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
    {
        let merge = dirs.git_dir.join("rebase-merge");
        if merge.join("stopped-sha").is_file() && step_put_back(&merge).is_none() {
            detail.step_applied = made_by_hand_at_the_stop(root, &dirs.git_dir);
            detail.commit_split = detail.step_applied && commit_split(root);
            detail.leaves_commit_out = !detail.step_applied && working.staged.is_empty();
        }
    }
    detail.staged_are_resolutions = working.conflicts.is_empty()
        && (!working.staged.is_empty() || detail.waits_for_user)
        && (kind == "am" || has_resolutions(root));
    Some(detail)
}

/// Whether the index holds conflicts resolved since the step began: git's resolve-undo records
/// (`git ls-files --resolve-undo`), written when a conflicted file is staged. A commit keeps
/// them; the next checkout or merge of the index drops them, so each step of a rebase,
/// cherry-pick or revert starts with none (checked with git 2.56: a rebase stopped by a hook at
/// a step resolved keeps them, at the next step they are gone, and a step that never conflicted
/// has none, even after a conflicted merge committed before the operation began). Read
/// in process when that is on; when it can't be read, `true`: the files are then shown as
/// resolutions, as before this was read.
pub fn has_resolutions(root: &str) -> bool {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::has_resolve_undo(root) {
            Ok(has) => return has,
            Err(e) => log::debug!("in-process resolve-undo read fell back to git: {e}"),
        }
    }
    git_exec(root, &["ls-files", "--resolve-undo", "-z"])
        .map(|out| !out.is_empty())
        .unwrap_or(true)
}

/// Reads the current (1-based) commit step and total commit count of an in-progress operation
/// from `.git/` state files and in-process commit walk (falling back to `git rev-list` when
/// `ctrlgit.git.inProcessReads` is off), so it survives interrupting or closing the application.
fn operation_steps(root: &str, git_dir: &Path, kind: &str) -> (Option<usize>, Option<usize>) {
    let read = |name: &str| crate::git::gitdir::list_text(&git_dir.join(name)).ok();
    let is_commit_cmd = |line: &str| {
        let cmd = line.split_whitespace().next().unwrap_or("");
        matches!(
            cmd,
            "pick"
                | "p"
                | "reword"
                | "r"
                | "edit"
                | "e"
                | "squash"
                | "s"
                | "fixup"
                | "f"
                | "merge"
                | "m"
                | "revert"
        )
    };
    match kind {
        "rebase" => {
            let done_commits = read("rebase-merge/done")
                .map(|text| text.lines().filter(|l| is_commit_cmd(l.trim())).count())
                .unwrap_or(0);
            let todo_commits = read("rebase-merge/git-rebase-todo")
                .map(|text| text.lines().filter(|l| is_commit_cmd(l.trim())).count())
                .unwrap_or(0);
            if done_commits + todo_commits > 0 {
                let total = done_commits + todo_commits;
                let current = done_commits.clamp(1, total);
                return (Some(current), Some(total));
            }
            let cur = read("rebase-merge/msgnum")
                .or_else(|| read("rebase-apply/next"))
                .and_then(|s| s.trim().parse::<usize>().ok());
            let tot = read("rebase-merge/end")
                .or_else(|| read("rebase-apply/last"))
                .and_then(|s| s.trim().parse::<usize>().ok());
            if let (Some(c), Some(t)) = (cur, tot)
                && t > 0
            {
                return (Some(c.clamp(1, t)), Some(t));
            }
            (None, None)
        }
        "am" => {
            let number = |name: &str| read(name).and_then(|s| s.trim().parse::<usize>().ok());
            match (number("rebase-apply/next"), number("rebase-apply/last")) {
                (Some(current), Some(total)) if total > 0 => {
                    (Some(current.clamp(1, total)), Some(total))
                }
                _ => (None, None),
            }
        }
        "cherry-pick" | "revert" => {
            if let Some(todo) = read("sequencer/todo") {
                let todo_commits = todo
                    .lines()
                    .filter(|l| {
                        let t = l.trim();
                        !t.is_empty() && !t.starts_with('#')
                    })
                    .count();
                let seq_head = read("sequencer/head")
                    .or_else(|| read("sequencer/abort-safety"))
                    .and_then(|id| crate::git::gitdir::object_id(&id))
                    .unwrap_or_default();
                let applied = if !seq_head.is_empty() {
                    let in_process = crate::git::inproc::enabled()
                        .then(|| crate::git::inproc::first_parent_count_since(root, &seq_head))
                        .and_then(|res| {
                            res.map_err(|e| {
                                log::debug!("in-process rev-list --count fell back to git: {e}")
                            })
                            .ok()
                        });
                    match in_process {
                        Some(count) => count,
                        None => git_exec(
                            root,
                            &[
                                "rev-list",
                                "--count",
                                "--first-parent",
                                &format!("{seq_head}..HEAD"),
                            ],
                        )
                        .ok()
                        .and_then(|out| out.trim().parse::<usize>().ok())
                        .unwrap_or(0),
                    }
                } else {
                    0
                };
                let total = applied + todo_commits.max(1);
                let current = (applied + 1).min(total);
                (Some(current), Some(total))
            } else {
                (Some(1), Some(1))
            }
        }
        _ => (None, None),
    }
}

/// Labels for the two sides of a conflict: "Commit <hash> on <branch>" for what is checked out
/// (A) and for what is coming in (B), for merges, rebases, cherry-picks and reverts.
pub fn get_merge_side_labels(root: &str) -> (String, String) {
    crate::git::inproc::config_checked_once(|| merge_side_labels(root))
}

fn merge_side_labels(root: &str) -> (String, String) {
    let kind = crate::git::gitdir::detect_operation(Path::new(root));
    let detail = kind
        .as_deref()
        .and_then(|kind| operation_detail(root, kind));
    let incoming_hash = [
        "MERGE_HEAD",
        "REBASE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
    ]
    .into_iter()
    .find_map(|rev| short_hash(root, rev));

    let label = |hash: Option<String>, joiner: &str, place: Option<&str>, fallback: &str| match (
        hash, place,
    ) {
        (Some(hash), Some(place)) => format!("Commit {hash} {joiner} {place}"),
        (Some(hash), None) => format!("Commit {hash}"),
        _ => fallback.to_string(),
    };
    let (current_place, incoming_place, incoming_joiner) = match &detail {
        Some(detail) if detail.kind == "rebase" => (
            Some(detail.target.as_str()),
            Some(detail.source.as_str()),
            "from",
        ),
        Some(detail) if detail.kind == "merge" => (
            Some(detail.target.as_str()),
            Some(detail.source.as_str()),
            "on",
        ),
        Some(detail) => (Some(detail.target.as_str()), None, "on"),
        None => (None, None, "on"),
    };
    let current_place = current_place
        .map(str::to_string)
        .or_else(|| current_branch_name(root));
    let current = label(
        short_hash(root, "HEAD"),
        "on",
        current_place.as_deref().filter(|place| *place != "HEAD"),
        "Current (ours)",
    );
    let incoming = label(
        incoming_hash,
        incoming_joiner,
        incoming_place,
        "Incoming (theirs)",
    );
    (current, incoming)
}

/// Finishes the in-progress operation once its conflicts are resolved, without an editor. A
/// merge commits with `message` (or git's prepared one). For a rebase, cherry-pick or revert,
/// `message` replaces the message of the commit being replayed: git reads it from
/// `rebase-merge/message` (rebase) or `MERGE_MSG` (cherry-pick, revert) when continuing.
pub fn continue_operation(root: &str, kind: &str, message: Option<&str>) -> AppResult<()> {
    let actual_kind = operation_kind(root, kind);
    let result = continue_operation_with(root, actual_kind, message, false)
        .or_else(|error| end_what_git_had_done(root, actual_kind, error));
    putting_back(root, actual_kind, result, "The rebase finished")
}

/// `error` of a *Continue* git was stopped in once it had done all of it: the rest is done here.
fn end_what_git_had_done(root: &str, kind: &str, error: AppError) -> AppResult<()> {
    if matches!(error, AppError::Refused(_) | AppError::RunsCommands(_)) {
        return Err(error);
    }
    match crate::git::exec::not_cancelled(|| super::ended::clean_up(root)) {
        Ok(Some(note)) => super::ended::said(kind, note),
        _ => Err(error),
    }
}

/// After a command that may end a rebase: the untracked files set aside for it go back
/// ([`super::restore_set_aside`], a no-op while it is still in progress), and those that could
/// not are named after `done` ("The rebase finished") or after the command's error.
fn putting_back(root: &str, kind: &str, result: AppResult<()>, done: &str) -> AppResult<()> {
    if kind != "rebase" {
        return result;
    }
    let kept = super::said(root, super::restore_set_aside(root));
    match (result, kept) {
        (result, None) | (result @ Err(AppError::RunsCommands(_)), _) => result,
        (Ok(()), Some(kept)) => Err(AppError::PartlyDone(format!("{done}, but {kept}"))),
        (Err(error), kept) => Err(super::error_with_kept(error, kept)),
    }
}

/// Continues a rebase, cherry-pick, revert, patch or merge that a repository hook stopped
/// (`prepare-commit-msg` on a rebase's detached HEAD, `commit-msg` on another branch's issue id,
/// `pre-merge-commit`), this once without the hooks: every hook git would run is skipped
/// (`-c core.hooksPath=` an empty place, and every `hook.<event>.enabled=false` for the hooks set
/// in the settings: `git::exec::no_hooks_config`), `prepare-commit-msg` included, which
/// `--no-verify` leaves running.
pub fn continue_operation_without_hooks(
    root: &str,
    kind: &str,
    message: Option<&str>,
) -> AppResult<()> {
    let actual_kind = operation_kind(root, kind);
    if !matches!(
        actual_kind,
        "rebase" | "cherry-pick" | "revert" | "am" | "merge"
    ) {
        return Err(AppError::GitError(format!(
            "A {actual_kind} is not continued without hooks."
        )));
    }
    let result = continue_operation_with(root, actual_kind, message, true);
    putting_back(root, actual_kind, result, "The rebase finished")
}

fn continue_operation_with(
    root: &str,
    kind: &str,
    message: Option<&str>,
    skip_hooks: bool,
) -> AppResult<()> {
    if kind == "rebase" && rebase_half_made(root) {
        return Err(AppError::Refused(cannot_go_on("Nothing was continued")));
    }
    if let Some(note) = super::ended::clean_up(root)? {
        return super::ended::said(kind, note);
    }
    if kind == "rebase" {
        refuse_lists_not_read(root, "Nothing was continued")?;
        go_on_from_where_it_was_cut(root, "Nothing was continued")?;
    }
    if kind == "rebase" && step_applied(root) && commit_split(root) && has_staged_changes(root) {
        return Err(AppError::Refused(
            "Nothing was continued: the commit was taken apart (or another one made) at this stop, \
             and git does not know which commit the staged changes are for. Commit them, then \
             Continue."
                .to_string(),
        ));
    }
    if kind == "rebase" && after_a_command(root) && has_staged_changes(root) {
        return Err(AppError::Refused(
            "Nothing was continued: changes are staged, and git does not know which commit they are \
             for. Commit them, then Continue."
                .to_string(),
        ));
    }
    // git says *You must edit all merge conflicts*, where there are none.
    if kind == "rebase"
        && step_applied(root)
        && get_unresolved_conflict_paths(root)?.is_empty()
        && git_exec(root, &["diff", "--quiet", "--ignore-submodules"])
            .is_err_and(|error| !crate::git::exec::is_cancelled(&error.to_string()))
    {
        return Err(AppError::Refused(
            "Nothing was continued: files are changed and not staged, and git does not go on over \
             them. Commit, stash or discard them, then Continue."
                .to_string(),
        ));
    }
    if matches!(kind, "cherry-pick" | "revert")
        && let Some(commit) = next_pick_not_made(root)
    {
        return Err(AppError::Refused(format!(
            "Nothing was continued: commit {commit} is not applied (a changed file kept it from \
             starting, its changes were discarded, or it has nothing left to change), and git would leave it out without a word. \
             Skip it to go on without it, or Abort and start again."
        )));
    }
    // After what can only be refused, and before anything runs: a question whose *Run them and continue*
    // went on with nothing.
    super::commands_ahead::before_going_on(root, kind, "Nothing was continued")?;
    if matches!(kind, "rebase" | "cherry-pick" | "revert") {
        crate::over_repositories::before_going_on(root, kind, false)?;
    }
    // Only when asked: a merge replays no commit, so the setting below is not about it.
    let merge_hooks = if skip_hooks {
        crate::git::exec::no_hooks_args(root)?
    } else {
        Vec::new()
    };
    // "Skip hooks when replaying commits" covers the commit of the stopped step too, which a
    // continue with a typed message makes with `git commit`.
    let skip_hooks = skip_hooks || crate::git::exec::skip_hooks_when_replaying();
    // A drop continued is still a drop: its `(finish)` reflog entry is what Undo knows.
    let mut no_editor = vec![("GIT_EDITOR", "true")];
    if kind == "rebase" {
        no_editor.extend(crate::interactive_rebase::drop_reflog_action(root));
    }
    let no_editor = no_editor.as_slice();
    let rebase_dir = (kind == "rebase")
        .then(|| crate::git::gitdir::resolve_git_dirs(Path::new(root)))
        .flatten()
        .map(|dirs| dirs.git_dir.join("rebase-merge"));
    if let Some(rebase_dir) = &rebase_dir {
        stop_rescheduled_rebase_step(root, rebase_dir)?;
    }
    // The typed message, once written as the message of the rebase step git commits on continue.
    let mut rebase_message: Option<(PathBuf, &str)> = None;
    if let (Some(message), true) = (
        message.map(str::trim).filter(|message| !message.is_empty()),
        matches!(kind, "rebase" | "cherry-pick" | "revert" | "am"),
    ) {
        let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))
            .ok_or_else(|| AppError::GitError("Could not find the .git directory".to_string()))?
            .git_dir;
        let reword = rebase_dir
            .as_deref()
            .and_then(|dir| crate::interactive_rebase::failed_reword(root, dir));
        let stopped_step = kind == "rebase" && reword.is_none();
        let file = if let Some((_, reword)) = reword {
            // The reword's new message, as edited in the panel: its amend runs again below.
            reword
        } else if kind == "rebase" {
            git_dir.join("rebase-merge/message")
        } else if kind == "am" {
            let _ = std::fs::write(
                git_dir.join("rebase-apply/final-commit"),
                format!("{message}\n"),
            );
            git_dir.join("rebase-apply/msg")
        } else {
            git_dir.join("MERGE_MSG")
        };
        if (kind != "rebase" && kind != "am") || file.is_file() {
            std::fs::write(&file, format!("{message}\n"))?;
            if stopped_step {
                rebase_message = Some((file, message));
            }
        }
    }
    if let Some(rebase_dir) = &rebase_dir {
        crate::interactive_rebase::reschedule_failed_reword(root, rebase_dir)?;
        if !step_applied(root) && !has_staged_changes(root) {
            crate::interactive_rebase::drop_the_reword_of_a_commit_left_out(root, rebase_dir)?;
        }
    }
    match kind {
        "merge" => {
            let mut args: Vec<&str> = merge_hooks.iter().map(String::as_str).collect();
            match message.map(str::trim).filter(|message| !message.is_empty()) {
                Some(message) => {
                    // As typed in the box: its lines starting with `#` are part of it.
                    args.extend(["commit", "--cleanup=whitespace", "-F"]);
                    commit_with_the_message(root, args, message)?;
                }
                None => {
                    args.extend(["commit", "--no-edit"]);
                    git_exec_env(root, &args, no_editor)?;
                }
            }
        }
        "am" => {
            let hooks_args = if skip_hooks {
                crate::git::exec::no_hooks_args(root)?
            } else {
                Vec::new()
            };
            let mut args: Vec<&str> = hooks_args.iter().map(String::as_str).collect();
            args.extend(["am", "--continue"]);
            git_exec_env(root, &args, no_editor)?;
        }
        "rebase" | "cherry-pick" | "revert" => {
            let hooks_args = if skip_hooks {
                crate::git::exec::no_hooks_args(root)?
            } else {
                Vec::new()
            };
            let hooks: Vec<&str> = hooks_args.iter().map(String::as_str).collect();
            // The message written above is the one typed in the box, without git's comments:
            // its lines starting with `#` are kept. A cherry-pick or revert continued by git
            // commits with `--cleanup=strip` whatever the configuration says: the stopped commit
            // is committed here, as git does it but with `whitespace`, and git goes on with the
            // commits left, if any. A rebase's stopped step is committed here only when the
            // message has such lines (`commit_stopped_rebase_step`); without them git's `strip`
            // keeps it as typed. Never `-c commit.cleanup=…` on `rebase --continue`: it holds for
            // every commit git makes after the stopped step too, and a squash after it kept git's
            // `# This is a combination of 2 commits.` as its message.
            let typed = message.is_some_and(|message| !message.trim().is_empty());
            // A pick of *Integrate and Replace* resolved to nothing: kept empty, its `-x` line
            // with it, which `--continue` refuses (`git commit --allow-empty`, as git advises).
            let keep_empty = kind == "cherry-pick" && super::integrate_pick_left_empty(root);
            let result = if (typed || keep_empty) && kind != "rebase" {
                let mut commit = hooks.clone();
                commit.extend(["commit", "--no-edit"]);
                if keep_empty {
                    commit.push("--allow-empty");
                }
                // Without a message typed, what git's continue would commit: git's message,
                // its comments (the `# Conflicts:` block) stripped.
                commit.push(if typed {
                    "--cleanup=whitespace"
                } else {
                    "--cleanup=strip"
                });
                git_exec_env(root, &commit, no_editor).and_then(|_| {
                    if crate::git::gitdir::detect_operation(Path::new(root)).as_deref()
                        != Some(kind)
                    {
                        return Ok(String::new());
                    }
                    let mut next = hooks.clone();
                    next.extend([kind, "--continue"]);
                    git_exec_env(root, &next, no_editor)
                })
            } else {
                let stopped = match (&rebase_message, &rebase_dir) {
                    (Some((file, message)), Some(rebase_dir)) => commit_stopped_rebase_step(
                        root, rebase_dir, file, message, &hooks, no_editor,
                    )
                    .and_then(|_| {
                        amend_message_at_an_edit_stop(
                            root, rebase_dir, file, message, &hooks, no_editor,
                        )
                    }),
                    _ => Ok(()),
                };
                stopped.and_then(|_| {
                    let mut args = hooks.clone();
                    args.extend([kind, "--continue"]);
                    git_exec_env(root, &args, no_editor)
                })
            };
            if let Err(ref e) = result
                && e.to_string().contains("'git am' is in progress")
            {
                git_exec_env(root, &["am", "--continue"], no_editor)?;
                return Ok(());
            }
            if kind == "rebase" {
                crate::interactive_rebase::clean_rebase_work_dir(root);
            }
            result?;
            if kind == "cherry-pick"
                && crate::git::gitdir::detect_operation(Path::new(root)).as_deref()
                    != Some("cherry-pick")
                && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
            {
                let _ = std::fs::remove_file(dirs.git_dir.join(super::INTEGRATE_MARKER));
                super::commands_ahead::forget_commands(root);
            }
        }
        other => {
            return Err(AppError::GitError(format!(
                "No {other} in progress to continue."
            )));
        }
    }
    Ok(())
}

/// Where the rebase in Git directory `git_dir` was cut, when git did not stop by itself: killed by
/// *Cancel*, by CtrlGit closed, by a crash. A rebase a terminal is running looks the same.
///
/// git writes a step in `done` before it does it, and `--continue` goes on with the next: the commit
/// leaves the branch without a word, or a merge with all its side (2.35 to 2.56, the same). At a stop
/// of its own it writes `message`, `stopped-sha` or `amend`, puts the step back at the top of the
/// todo list (a pick it could not start, or, before 2.56, one whose commit a hook refused), or is at
/// a `break` or a failed `exec`; a pick done is in `rewritten-list` or `rewritten-pending`, and one git
/// could not start is `REBASE_HEAD`, which the start of a step deletes (the user may then have dropped
/// it from the list). Files alone, and two `git log` when a pick is the last step and none of these is
/// there.
pub(crate) fn cut_at(root: &str, git_dir: &Path) -> Option<CutAt> {
    let merge = git_dir.join("rebase-merge");
    if !merge.is_dir() || crate::git::gitdir::rebase_half_made(git_dir) {
        return None;
    }
    let there = |name: &str| merge.join(name).exists();
    if ["stopped-sha", "message", "amend"]
        .iter()
        .any(|name| there(name))
    {
        return None;
    }
    let read = |name: &str| crate::git::gitdir::list_text(&merge.join(name)).unwrap_or_default();
    let (done, todo) = (read("done"), read("git-rebase-todo"));
    let next = todo_commands(&todo).next().map(|(_, next)| next.trim());
    let again = |last: &str| next.is_some_and(|next| same_step(last, next));
    // Put back by git, which could not start it.
    if todo_commands(&done)
        .last()
        .is_some_and(|(_, last)| again(last.trim()))
    {
        return None;
    }
    if never_at_the_base(root, &merge, &done, &todo) {
        return Some(CutAt::TheBase);
    }
    if a_step_is_in_neither_list(root, git_dir, &done, &todo) {
        return Some(CutAt::Step(String::new()));
    }
    let (_, last) = todo_commands(&done).last()?;
    let last = last.trim();
    let command = last.split_whitespace().next()?;
    // git puts such a step back on the list once it is in `done`; a `REBASE_HEAD` older than the step is
    // of a try before.
    let list_since = written_after(&merge.join("git-rebase-todo"), &merge.join("done"));
    let could_not_start = |commit: &str| {
        list_since
            && own_ref(root, git_dir, "REBASE_HEAD")
                .is_some_and(|stopped| same_commit(&stopped, commit))
    };
    let Some((_, commit)) = pick_of(last) else {
        let cannot_be_told = matches!(
            command,
            "squash" | "s" | "fixup" | "f" | "merge" | "m" | "reset" | "t"
        );
        // Done, it leaves its own mark: a squash, a fixup or a merge git makes again, its commit among
        // those rewritten.
        // Or git could not start it, and the user took it off the list, where it had put it back: a merge
        // or a reset leaves no `REBASE_HEAD`, but the list git copies before each edit started with it.
        // An edit after a cut writes the list too, whatever the user does in it.
        let commit = last
            .split_whitespace()
            .skip(1)
            .find(|word| !word.starts_with('-'));
        let rewritten = !matches!(command, "reset" | "t")
            && commit.is_some_and(|commit| is_rewritten(&merge, commit) || could_not_start(commit));
        let taken_off = matches!(command, "reset" | "t" | "merge" | "m")
            && list_since
            && todo_commands(&read("git-rebase-todo.backup"))
                .next()
                .is_some_and(|(_, first)| same_step(last, first.trim()));
        return (cannot_be_told && !rewritten && !taken_off)
            .then(|| CutAt::Step(command.to_string()));
    };
    if is_rewritten(&merge, commit) || could_not_start(commit) || is_made(root, &merge, commit) {
        return None;
    }
    Some(CutAt::Commit(
        short_hash(root, commit).unwrap_or_else(|| commit.to_string()),
    ))
}

/// Whether git had taken a step off the todo list and not yet written it in `done` when it was stopped,
/// between the two: neither has it, and going on leaves it out. Which one cannot be told: the copy git
/// keeps of the list is the one before the user's changes.
///
/// `end` counts the steps of both. One short of it is also a list the user took a line off (`git rebase
/// --edit-todo`), at a stop: there git left `REBASE_HEAD`, of a commit not written again yet, or the last
/// step is an `exec` or a `break` (its other marks were looked for before).
fn a_step_is_in_neither_list(root: &str, git_dir: &Path, done: &str, todo: &str) -> bool {
    let end = crate::git::gitdir::state_text(&git_dir.join("rebase-merge/end")).unwrap_or_default();
    let Ok(end) = end.trim().parse::<usize>() else {
        return false;
    };
    let at_a_stop = || {
        todo_commands(done).last().is_some_and(|(_, last)| {
            matches!(
                last.split_whitespace().next(),
                Some("exec" | "x" | "break" | "b")
            )
        })
    };
    todo_commands(done).count() + todo_commands(todo).count() + 1 == end
        && !at_a_stop()
        && own_ref(root, git_dir, "REBASE_HEAD")
            .is_none_or(|stopped| is_rewritten(&git_dir.join("rebase-merge"), &stopped))
}

/// Whether git was stopped before `HEAD` was at the commit the rebase goes on, with steps to do: before
/// its first step, or, when it had passed over the first picks (already where they go; it writes them in
/// `done` first), still where the rebase started.
fn never_at_the_base(root: &str, merge: &Path, done: &str, todo: &str) -> bool {
    let id = |name: &str| {
        crate::git::gitdir::state_text(&merge.join(name))
            .map(|id| id.trim().to_string())
            .unwrap_or_default()
    };
    let last = todo_commands(done).last().map(|(_, line)| line);
    if last.is_some_and(|line| pick_of(line).is_none()) {
        return false;
    }
    let now = super::checked_out(root);
    // git leaves the branch on its way, and comes back to it at the end.
    let on_its_branch = now
        .branch
        .is_some_and(|branch| id("head-name") == format!("refs/heads/{branch}"));
    if on_its_branch {
        return !merge
            .parent()
            .is_some_and(|git_dir| super::ended::is_done(root, git_dir));
    }
    // Commits picked onto where `HEAD` is: it is at the base from the start.
    if todo_commands(todo).next().is_none()
        || (last.is_some() && same_commit(&id("onto"), &id("orig-head")))
    {
        return false;
    }
    let Some(head) = now.tip else {
        return false;
    };
    match last.and_then(pick_of) {
        None => !same_commit(&head, &id("onto")),
        Some((_, passed)) => same_commit(&head, &id("orig-head")) && !same_commit(&head, passed),
    }
}

/// Whether the file `a` was written after `b`.
fn written_after(a: &Path, b: &Path) -> bool {
    let when = |file: &Path| {
        std::fs::metadata(file)
            .and_then(|file| file.modified())
            .ok()
    };
    matches!((when(a), when(b)), (Some(a), Some(b)) if a > b)
}

/// The commit a ref git keeps for itself names (`REBASE_HEAD`), in Git directory `git_dir`: a file, or,
/// with the reftable format, asked to git.
fn own_ref(root: &str, git_dir: &Path, name: &str) -> Option<String> {
    let id = crate::git::gitdir::state_text(&git_dir.join(name))
        .ok()
        .or_else(|| {
            let common = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.common_dir;
            common.join("reftable").is_dir().then_some(())?;
            git_exec(root, &["rev-parse", "--verify", "--quiet", name]).ok()
        })?;
    crate::git::gitdir::object_id(&id)
}

/// Whether the rebase whose folder is `merge` has written `commit` again: in the branch, or to be
/// melded with the next one.
fn is_rewritten(merge: &Path, commit: &str) -> bool {
    ["rewritten-list", "rewritten-pending"].iter().any(|name| {
        crate::git::gitdir::state_text(&merge.join(name)).is_ok_and(|text| {
            text.lines()
                .filter_map(|line| line.split_whitespace().next())
                .any(|rewritten| same_commit(rewritten, commit))
        })
    })
}

/// Whether two lines of a todo list are the same step, their ids abbreviated or not.
fn same_step(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let commit = |line: &str| {
        line.split_whitespace()
            .skip(1)
            .find(|word| word.len() >= 4 && word.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .map(str::to_string)
    };
    a.split_whitespace().next() == b.split_whitespace().next()
        && matches!((commit(a), commit(b)), (Some(a), Some(b)) if same_commit(&a, &b))
}

/// Whether the pick of `commit`, the last step git wrote in `done`, is in the branch all the same: git was
/// stopped after it (in a `post-commit` hook, say), before it wrote it down; or the user committed it.
/// `HEAD` is then no commit the rebase had written down before, and it is `commit` replayed (its author,
/// its date, its subject, which a `reword` changes only after it, and no file `commit` does not change: two
/// commits of a script have all the rest the same), or it moved after `done` was written. The reflog has
/// whole seconds, so that alone misses the first, which git does in the same one.
fn is_made(root: &str, merge: &Path, commit: &str) -> bool {
    let read = |name: &str| crate::git::gitdir::list_text(&merge.join(name)).unwrap_or_default();
    let before = read("rewritten-list")
        .lines()
        .last()
        .and_then(|line| line.split_whitespace().nth(1))
        .map_or_else(|| read("onto").trim().to_string(), str::to_string);
    let Some(head) = super::checked_out(root).tip else {
        return false;
    };
    // One git passed over, or applied as it is.
    if same_commit(&head, commit) {
        return true;
    }
    // Nor one of the first picks git passed over, which it writes down nowhere else.
    let done = read("done");
    let passed = todo_commands(&done)
        .filter_map(|(_, line)| pick_of(line))
        .any(|(_, id)| same_commit(&head, id));
    if same_commit(&head, &before) || passed {
        return false;
    }
    let args = [
        "log",
        "--no-walk=unsorted",
        "--date=raw",
        "--no-renames",
        "--name-only",
        "--format=%x01%an%x00%ae%x00%ad%x00%s",
        &head,
        commit,
    ];
    let same = git_exec(root, &args);
    let replayed = same.is_ok_and(|said| {
        let mut commits = said.split('\u{1}').skip(1).map(|commit| {
            let (who, files) = commit.split_once('\n').unwrap_or((commit, ""));
            let files: std::collections::HashSet<&str> =
                files.lines().filter(|file| !file.is_empty()).collect();
            (who, files)
        });
        matches!(
            (commits.next(), commits.next()),
            (Some((head, its)), Some((who, files)))
                if head == who && its.is_subset(&files) && its.is_empty() == files.is_empty()
        )
    });
    replayed || moved_since(root, &merge.join("done"))
}

/// Whether git was stopped, not by itself, with the pick it did last in the branch and what follows it
/// (the `exec` of a reword) still to do. Never at a stop of its own (`stopped-sha`), nor for a pick git
/// could not start (`REBASE_HEAD`) and the user took off the list.
pub(crate) fn last_pick_is_made(root: &str, merge: &Path) -> bool {
    let done = crate::git::gitdir::list_text(&merge.join("done")).unwrap_or_default();
    let Some((_, commit)) = todo_commands(&done)
        .last()
        .and_then(|(_, line)| pick_of(line))
    else {
        return false;
    };
    if merge.join("stopped-sha").exists() {
        return false;
    }
    is_rewritten(merge, commit)
        || merge.parent().is_some_and(|git_dir| {
            own_ref(root, git_dir, "REBASE_HEAD").is_none_or(|id| !same_commit(&id, commit))
        }) && is_made(root, merge, commit)
}

/// Whether `HEAD` moved after `file` was written. Seconds, as the reflog has them: within the same one,
/// not.
fn moved_since(root: &str, file: &Path) -> bool {
    let written = std::fs::metadata(file)
        .and_then(|file| file.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(u64::MAX, |time| time.as_secs());
    let last = git_exec(
        root,
        &[
            "log",
            "-g",
            "-1",
            "--date=unix",
            "--format=%gd",
            "HEAD",
            "--",
        ],
    );
    // `HEAD@{1798216076}`.
    last.ok()
        .and_then(|said| {
            let (_, when) = said.trim().rsplit_once("@{")?;
            when.trim_end_matches('}').parse::<u64>().ok()
        })
        .is_some_and(|when| when > written)
}

/// The commit a rebase cut on its way to it ([`CutAt::TheBase`]) goes on: the files git had written
/// of it stay when it is aborted.
fn base_never_reached(root: &str) -> Option<String> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    if cut_at(root, &git_dir)? != CutAt::TheBase {
        return None;
    }
    // The last of the picks git had passed over, when there is one: it was on its way there.
    let done =
        crate::git::gitdir::list_text(&git_dir.join("rebase-merge/done")).unwrap_or_default();
    if let Some((_, commit)) = todo_commands(&done)
        .last()
        .and_then(|(_, line)| pick_of(line))
    {
        return Some(commit.to_string());
    }
    crate::git::gitdir::id_in_file(&git_dir.join("rebase-merge/onto"))
}

/// Why a rebase cut there neither continues nor skips; `None` where *Continue* applies the commit
/// again.
pub fn cut_for_good(cut: &CutAt) -> Option<String> {
    match cut {
        CutAt::Commit(_) => None,
        CutAt::TheBase => Some(
            "Git was stopped before it had applied any commit. Abort ends the rebase and gives the \
             uncommitted changes it had set aside back; new files Git had already written stay, \
             untracked."
                .to_string(),
        ),
        CutAt::Step(step) if step.is_empty() => Some(
            "Git was stopped between two steps of this rebase, and one of them is in neither of its \
             lists: going on would leave it out. Abort goes back to where the rebase started."
                .to_string(),
        ),
        CutAt::Step(step) => {
            let step = match step.as_str() {
                "s" => "squash",
                "f" => "fixup",
                "m" => "merge",
                "t" => "reset",
                step => step,
            };
            Some(format!(
                "Git was stopped in the middle of a '{step}' step of this rebase, and it can't go \
                 on safely. Abort goes back to where the rebase started."
            ))
        }
    }
}

/// Before *Continue* of a rebase git was stopped in ([`cut_at`]): the commit it was applying goes back
/// at the top of the todo list, where git applies it again, or, when it had merged it and not yet
/// committed it (a hook was running), the step becomes the stop git makes of a refused commit.
fn go_on_from_where_it_was_cut(root: &str, nothing_done: &'static str) -> AppResult<()> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Ok(());
    };
    let Some(cut) = cut_at(root, &dirs.git_dir) else {
        return name_again(root, &dirs.git_dir, nothing_done);
    };
    if let Some(why) = cut_for_good(&cut) {
        return Err(AppError::Refused(format!("{nothing_done}: {why}")));
    }
    let merge = dirs.git_dir.join("rebase-merge");
    let Some((done, todo)) = lists_to_change(&merge) else {
        return Err(lists_not_read(nothing_done));
    };
    let Some((at, line)) = todo_commands(&done).last() else {
        return Ok(());
    };
    let merged = own_ref(root, &dirs.git_dir, "CHERRY_PICK_HEAD").is_some();
    if merged
        && has_staged_changes(root)
        && let Some((_, commit)) = pick_of(line)
    {
        let full = git_exec(root, &["rev-parse", "--verify", commit])?;
        // Asked before anything is written: *Cancel* leaves the rebase as git left it.
        super::commands_ahead::before_going_on(root, "rebase", nothing_done)?;
        write_the_stop(root, &merge, full.trim());
        return Ok(());
    }
    // git would only say "You must edit all merge conflicts".
    let changed = git_exec(
        root,
        &[
            "status",
            "--porcelain",
            "--untracked-files=no",
            "--ignore-submodules=all",
        ],
    )?;
    if !changed.trim().is_empty() {
        let CutAt::Commit(commit) = &cut else {
            return Ok(());
        };
        return Err(AppError::Refused(format!(
            "{nothing_done}: commit {commit} is to be applied again, and files are changed. Discard \
             them first: they are what Git had already written of it, unless you changed them since."
        )));
    }
    super::commands_ahead::before_going_on(root, "rebase", nothing_done)?;
    if merged {
        git_exec(root, &["update-ref", "-d", "CHERRY_PICK_HEAD"])?;
    }
    back_on_the_list(&merge, (&done, at), &todo)
}

/// The text of `done` and of the todo list in the rebase's folder `merge`, to write them back changed: one
/// not there is empty, and neither is changed when one can't be read, whose steps would be lost.
fn lists_to_change(merge: &Path) -> Option<(String, String)> {
    let read = |name: &str| list_to_change(&merge.join(name));
    Some((read("done")?, read("git-rebase-todo")?))
}

/// [`lists_to_change`] of one list.
pub(crate) fn list_to_change(list: &Path) -> Option<String> {
    match crate::git::gitdir::list_text(list) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        text => text.ok(),
    }
}

/// Writes `text`, made of parts of the lists of a rebase, in the list at `path`.
pub(crate) fn write_the_list(path: &Path, text: &str) -> AppResult<()> {
    std::fs::write(path, crate::git::gitdir::list_bytes(text)).map_err(|error| {
        AppError::Refused(format!(
            "The rebase does not go on: '{}' can't be written ({error}).",
            path.display()
        ))
    })
}

fn lists_not_read(nothing_done: &str) -> AppError {
    AppError::Refused(format!(
        "{nothing_done}: the steps left of this rebase can't be read. Abort goes back to where it started."
    ))
}

/// Refuses to go on with the rebase stopped in `root` when its lists can't be read: a reword refused by a
/// hook, or the one of a commit left out, could not be told.
fn refuse_lists_not_read(root: &str, nothing_done: &str) -> AppResult<()> {
    let merge = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .map(|dirs| dirs.git_dir.join("rebase-merge"));
    match merge {
        Some(merge) if lists_to_change(&merge).is_none() => Err(lists_not_read(nothing_done)),
        _ => Ok(()),
    }
}

/// The last step of `done`, at `at`, at the top of the todo list again. The todo list first: a stop
/// between the two leaves the step in both, as git itself does.
fn back_on_the_list(
    merge: &Path,
    (done, at): (&str, std::ops::Range<usize>),
    todo: &str,
) -> AppResult<()> {
    let line = done[at.clone()].trim_end();
    write_the_list(&merge.join("git-rebase-todo"), &format!("{line}\n{todo}"))?;
    write_the_list(&merge.join("done"), &done[..at.start])?;
    Ok(())
}

/// A last step that only gives a name to where `HEAD` is (`label`, `update-ref`) is done again: nothing
/// says whether git did it, and doing it twice is doing it once. Left out, a stacked branch was deleted,
/// or a merge took the commits of before. Not at a stop of git's own: up to 2.42 git writes the step before
/// the one it stops at in `done` once more, and `HEAD` is somewhere else by now.
fn name_again(root: &str, git_dir: &Path, nothing_done: &'static str) -> AppResult<()> {
    let merge = &git_dir.join("rebase-merge");
    let stopped = ["stopped-sha", "message", "amend"]
        .iter()
        .any(|name| merge.join(name).exists())
        || own_ref(root, git_dir, "REBASE_HEAD").is_some_and(|id| !is_rewritten(merge, &id));
    if stopped {
        return Ok(());
    }
    let Some((done, todo)) = lists_to_change(merge) else {
        return Err(lists_not_read(nothing_done));
    };
    let Some((at, line)) = todo_commands(&done).last() else {
        return Ok(());
    };
    let names = matches!(
        line.split_whitespace().next(),
        Some("label" | "l" | "update-ref" | "u")
    );
    let next = todo_commands(&todo).next().map(|(_, next)| next.trim());
    if !names || next == Some(line.trim()) {
        return Ok(());
    }
    super::commands_ahead::before_going_on(root, "rebase", nothing_done)?;
    back_on_the_list(merge, (&done, at), &todo)
}

/// Git before 2.56 reschedules a rebase step whose commit a hook (or a failed signature) refused:
/// the step goes back to the top of the todo list with its changes still staged, and `git rebase
/// --continue` then refuses the staged changes (2.42–2.55: no `message` nor `stopped-sha` there),
/// or commits them and picks the commit again, which stops as empty (2.39, which writes both
/// files). Such a step ([`rescheduled_rebase_step`]) becomes the stop git 2.56 makes of it, so
/// continuing commits those changes with the replayed commit's message and goes on with the next
/// step. Only what git did not write is written. A squash or fixup is left to git: its message
/// depends on the rest of the chain.
fn stop_rescheduled_rebase_step(root: &str, rebase_dir: &Path) -> AppResult<()> {
    let Some(step) = rescheduled_rebase_step(root, rebase_dir, true) else {
        return Ok(());
    };
    if write_the_stop(root, rebase_dir, &step.stopped) {
        step.take_off_the_todo_list(rebase_dir)?;
    }
    Ok(())
}

/// Writes in `rebase_dir` what git writes when it stops with the changes of `commit` staged and not
/// committed, where it did not: `--continue` commits them as that commit. Whether it could.
fn write_the_stop(root: &str, rebase_dir: &Path, commit: &str) -> bool {
    let message_file = rebase_dir.join("message");
    if !message_file.exists() {
        // Its bytes, in the encoding the commit is made in again: not the one git's output is asked in.
        let encoding = git_exec(root, &["config", "--get", "i18n.commitEncoding"]);
        let encoding = encoding.unwrap_or_default();
        let encoding = Some(encoding.trim()).filter(|name| !name.is_empty());
        let encoding = format!("--encoding={}", encoding.unwrap_or("UTF-8"));
        let args = ["log", "-1", &encoding, "--format=%B", commit];
        let Ok(mut message) = crate::git::exec::git_exec_bytes(root, &args) else {
            return false;
        };
        let end = message.iter().rposition(|byte| *byte != b'\n');
        message.truncate(end.map_or(0, |last| last + 1));
        message.push(b'\n');
        if std::fs::write(&message_file, message).is_err() {
            return false;
        }
    }
    let stopped_sha = rebase_dir.join("stopped-sha");
    stopped_sha.exists() || std::fs::write(&stopped_sha, format!("{commit}\n")).is_ok()
}

/// A rebase step git put back at the top of its todo list after the commit of its pick was
/// refused ([`stop_rescheduled_rebase_step`]).
struct RescheduledStep {
    /// The commit of the step (`REBASE_HEAD`).
    stopped: String,
    /// The todo list, and where the step's line is in it.
    todo: String,
    line: std::ops::Range<usize>,
}

impl RescheduledStep {
    fn take_off_the_todo_list(&self, rebase_dir: &Path) -> AppResult<()> {
        let rest = format!(
            "{}{}",
            &self.todo[..self.line.start],
            &self.todo[self.line.end..]
        );
        write_the_list(&rebase_dir.join("git-rebase-todo"), &rest)
    }
}

/// The step git put back at the top of the todo list after the commit of its pick (`pick`,
/// `reword`, `edit`) was refused, if the rebase stopped on one; `continuing` for a continue,
/// which takes it only with something staged (otherwise git picks the commit again, as before).
///
/// One way for every git (rule R9.8), no version read. Such a step is both the last line of
/// `done` (or the one before it: git 2.39 adds the step before it after it) and the first of the
/// todo list, a pick of `REBASE_HEAD` (read from the files first: a conflict stop, the common
/// one, starts no git process). Then:
/// - `CHERRY_PICK_HEAD` is `REBASE_HEAD`: git writes it only when the merge of the pick ran ("if
///   the merge did not even start, then we don't want to write it at all", `sequencer.c`), and
///   removes it at a conflict stop. The step is taken unless git wrote `stopped-sha` (2.39, and
///   2.56, which stops without putting the step back) and the lines of `done` and of the todo
///   list do not outnumber `end`: 2.56 then has a second pick of the same commit next, kept.
///   Whatever the user staged is the fix of the step (a file it adds changed to please a hook).
/// - Otherwise the lines of `done` and of the todo list outnumber `end` (the step is counted
///   once; a conflict stop before a second pick of the same commit never does), and every file
///   the commit changes is staged, those it adds as it has them ([`its_changes_are_staged`]):
///   git also reschedules a pick it could not start (untracked files in the way), and then what
///   is staged is the user's, not the step's.
///
/// Left as they are (counter-review of 0.32 phases 7 and 8): with git 2.39, a `git rebase
/// --continue` refused in a terminal counts the step twice in `end` and keeps `stopped-sha`, so
/// a fix staged after it on a file the commit adds is not taken (git commits it, and the commit
/// picked again conflicts with it), and Skip after it picks the step again (the hook stops it
/// again: git's own `--skip` does the same); a pick of the stopped commit the user puts back by
/// hand at the top of the todo list during the stop (`--edit-todo` does not update `end` until
/// the next continue) is taken for git's.
fn rescheduled_rebase_step(
    root: &str,
    rebase_dir: &Path,
    continuing: bool,
) -> Option<RescheduledStep> {
    let (todo, line, hash) = step_put_back(rebase_dir)?;
    let hash = hash.as_str();
    // `--revs-only` leaves out a name that is not there (no `CHERRY_PICK_HEAD`) instead of
    // failing; `REBASE_HEAD` is there at every stop of a pick.
    let heads = git_exec(
        root,
        &[
            "rev-parse",
            "--revs-only",
            "REBASE_HEAD",
            "CHERRY_PICK_HEAD",
        ],
    )
    .ok()?;
    let mut heads = heads.lines().map(str::trim);
    let stopped = heads.next()?.to_string();
    if !same_commit(&stopped, hash) {
        return None;
    }
    let merged = heads.next() == Some(stopped.as_str());
    let counted_twice = step_both_done_and_to_do(rebase_dir);
    let taken = if merged {
        (!rebase_dir.join("stopped-sha").exists() || counted_twice)
            && (!continuing || has_staged_changes(root))
    } else {
        counted_twice && has_staged_changes(root) && its_changes_are_staged(root, &stopped)
    };
    taken.then_some(RescheduledStep {
        stopped,
        todo,
        line,
    })
}

/// From the files alone: the rebase whose `rebase-merge` folder is `rebase_dir` has the step it
/// stopped on both as the last line of `done` (or the one before it: git 2.39 adds the step
/// before it there once more, `done` A, B, A for B refused) and as the first of the todo list,
/// as git before 2.56 leaves a pick whose commit a hook refused ([`rescheduled_rebase_step`]).
/// The todo list, the step's line in it and its commit.
fn step_put_back(rebase_dir: &Path) -> Option<(String, std::ops::Range<usize>, String)> {
    if !rebase_dir.join("author-script").is_file() || rebase_dir.join("amend").exists() {
        return None;
    }
    let todo = crate::git::gitdir::list_text(&rebase_dir.join("git-rebase-todo")).ok()?;
    let done = crate::git::gitdir::list_text(&rebase_dir.join("done")).ok()?;
    let (line, first) = todo_commands(&todo).next()?;
    let (command, hash) = pick_of(first)?;
    let done: Vec<&str> = todo_commands(&done).map(|(_, line)| line).collect();
    let put_back = done.iter().rev().take(2).any(|line| {
        pick_of(line).is_some_and(|(done_command, done_hash)| {
            done_command == command && same_commit(done_hash, hash)
        })
    });
    let hash = hash.to_string();
    put_back.then_some((todo, line, hash))
}

/// The commands of a todo list (or of `done`), each with where its line is.
fn todo_commands(text: &str) -> impl Iterator<Item = (std::ops::Range<usize>, &str)> {
    text.split_inclusive('\n')
        .scan(0, |offset, line| {
            let start = *offset;
            *offset += line.len();
            Some((start..*offset, line))
        })
        .filter(|(_, line)| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
}

/// A todo line's command and commit (as git abbreviates it there), if it picks one (`pick`,
/// `reword`, `edit`). git writes an id there, whatever the user named in the list it is given.
pub(super) fn pick_of(line: &str) -> Option<(&str, &str)> {
    let mut words = line.split_whitespace();
    let command = words.next()?;
    let hash = words.next()?;
    (matches!(command, "pick" | "p" | "reword" | "r" | "edit" | "e")
        && crate::git::gitdir::is_id_of_a_list(hash))
    .then_some((command, hash))
}

/// The signing option of the rebase whose folder is `rebase_dir`, for a commit made in its place, as
/// git reads it back: `-S`, with a key or without; anything else is no option of its.
fn signing_option(rebase_dir: &Path) -> String {
    crate::git::gitdir::state_text(&rebase_dir.join("gpg_sign_opt"))
        .ok()
        .map(|option| option.trim().to_string())
        .filter(|option| option.starts_with("-S"))
        .unwrap_or_else(|| "--no-gpg-sign".to_string())
}

/// Whether two ids, each of at least 4 digits and either abbreviated, name the same commit.
pub(super) fn same_commit(a: &str, b: &str) -> bool {
    a.len() >= 4 && b.len() >= 4 && (a.starts_with(b) || b.starts_with(a))
}

/// Whether every file the commit `stopped` changes is staged, and every file it adds is staged
/// as it has it: so is a step whose commit git made and a hook refused, never one git could not
/// start (an untracked file in the way, which the user may have staged, their own version, since:
/// such a file is always one the commit adds). When part of the change is already on the new base
/// (or a submodule's change is hidden), not all of it shows as staged and git decides, as before.
fn its_changes_are_staged(root: &str, stopped: &str) -> bool {
    let names = |out: &str| -> std::collections::HashSet<String> {
        out.split('\0')
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect()
    };
    // `<status>\0<path>\0` for each file (no renames: plumbing).
    let Ok(changed) = git_exec(
        root,
        &[
            "diff-tree",
            "--no-commit-id",
            "--name-status",
            "-r",
            "-z",
            "--root",
            stopped,
        ],
    ) else {
        return false;
    };
    let mut fields = changed.split('\0').filter(|field| !field.is_empty());
    let mut files: Vec<(String, String)> = Vec::new();
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        files.push((status.to_string(), path.to_string()));
    }
    let Ok(staged) = git_exec(
        root,
        &["diff", "--cached", "--no-renames", "--name-only", "-z"],
    ) else {
        return false;
    };
    let staged = names(&staged);
    if !files.iter().all(|(_, path)| staged.contains(path)) {
        return false;
    }
    if !files.iter().any(|(status, _)| status == "A") {
        return true;
    }
    // The files of the index that differ from the commit's.
    let Ok(differ) = git_exec(
        root,
        &["diff-index", "--cached", "--name-only", "-z", stopped],
    ) else {
        return false;
    };
    let differ = names(&differ);
    files
        .iter()
        .filter(|(status, _)| status == "A")
        .all(|(_, path)| !differ.contains(path))
}

/// Whether the lines of `done` and of the todo list outnumber `end` (the rebase's steps): the step
/// git put back on the todo list is in both.
fn step_both_done_and_to_do(rebase_dir: &Path) -> bool {
    let commands = |name: &str| {
        crate::git::gitdir::list_text(&rebase_dir.join(name)).map(|text| {
            text.lines()
                .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
                .count()
        })
    };
    let end = crate::git::gitdir::list_text(&rebase_dir.join("end"))
        .ok()
        .and_then(|text| text.trim().parse::<usize>().ok());
    match (commands("done"), commands("git-rebase-todo"), end) {
        (Ok(done), Ok(to_do), Some(end)) => done + to_do > end,
        _ => false,
    }
}

/// A rebase stopped on a step whose commit `git rebase --continue` makes (a conflict resolved, or
/// changes staged at an `edit`), with `message` typed and written to `file` (its `message`): git
/// commits it through the editor, `--cleanup=strip`, which cuts the lines starting with the
/// comment string (`## Summary`, `#123`). When the message has such lines, the step is committed
/// here with git's own command (`git commit -n [--amend] <its signing option> -F <file>
/// --allow-empty`, the author of its `author-script` and the dates of its options, its reflog
/// name), `--cleanup=whitespace`
/// instead of the editor: `--continue` then finds nothing staged and goes on. Left to git:
/// - a message without such lines, which `strip` keeps as typed (unless `commit.cleanup` is
///   `verbatim` or `whitespace`, which keep the editor's template below it: committed here);
/// - a squash or fixup (`current-fixups`): its message is git's combination with its comments,
///   which `strip` is meant to cut, and git amends the commit of the chain;
/// - nothing staged (git decides whether the step is dropped or kept), changes not staged (git
///   refuses, and nothing is committed before it does), an `edit` whose HEAD moved
///   (git refuses), an `author-script` this does not read.
fn commit_stopped_rebase_step(
    root: &str,
    rebase_dir: &Path,
    file: &Path,
    message: &str,
    hooks: &[&str],
    no_editor: &[(&str, &str)],
) -> AppResult<()> {
    let comment = comment_string(root);
    // With `auto`, git picks a character no line starts with among these.
    let is_comment = |line: &str| {
        if comment == "auto" {
            line.starts_with(|c: char| "#;@!$%^&|:".contains(c))
        } else {
            line.starts_with(comment.as_str())
        }
    };
    // With `commit.cleanup` set to `verbatim` or `whitespace`, git's commit through the editor
    // keeps the editor's template below the message (`# Please enter the commit message…`).
    let keeps_template = || {
        config_value(root, "commit.cleanup").is_some_and(|cleanup| {
            matches!(
                cleanup.trim_end_matches(['\r', '\n']),
                "verbatim" | "whitespace"
            )
        })
    };
    if !(message.lines().any(is_comment) || keeps_template())
        || crate::git::gitdir::state_text(&rebase_dir.join("current-fixups"))
            .is_ok_and(|fixups| !fixups.trim().is_empty())
    {
        return Ok(());
    }
    let Some(mut author) = read_author_script(&rebase_dir.join("author-script")) else {
        return Ok(());
    };
    // `--reset-author-date` (`ignore_date`): git hands the commit an empty date, the time of the
    // commit; `--committer-date-is-author-date` (`cdate_is_adate`): the author's date as the
    // committer's too.
    if rebase_dir.join("ignore_date").exists() {
        for (key, value) in &mut author {
            if *key == "GIT_AUTHOR_DATE" {
                value.clear();
            }
        }
    }
    if rebase_dir.join("cdate_is_adate").exists()
        && let Some((_, date)) = author.iter().find(|(key, _)| *key == "GIT_AUTHOR_DATE")
    {
        let date = date.clone();
        author.push(("GIT_COMMITTER_DATE", date));
    }
    let amend = match crate::git::gitdir::state_text(&rebase_dir.join("amend")) {
        Ok(amend) => {
            let head = git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"])?;
            if head.trim() != amend.trim() {
                return Ok(());
            }
            true
        }
        Err(_) => false,
    };
    // Nothing staged: git decides. Changes not staged: git refuses to continue, and the step
    // must not be committed before it does (a second continue would commit it again).
    if !has_staged_changes(root)
        || git_exec(root, &["diff", "--quiet", "--ignore-submodules"]).is_err()
    {
        return Ok(());
    }
    let sign = signing_option(rebase_dir);
    let file = file.to_string_lossy();
    let mut args = hooks.to_vec();
    args.extend(["commit", "-n"]);
    if amend {
        args.push("--amend");
    }
    args.extend([
        sign.as_str(),
        "--cleanup=whitespace",
        "--allow-empty",
        "-F",
        file.as_ref(),
    ]);
    // As git names the commit it makes on continue: `<its reflog action> (continue)`.
    let action = no_editor
        .iter()
        .find(|(key, _)| *key == "GIT_REFLOG_ACTION")
        .map_or("rebase", |(_, action)| *action);
    let reflog = format!("{action} (continue)");
    let mut env: Vec<(&str, &str)> = no_editor
        .iter()
        .copied()
        .filter(|(key, _)| *key != "GIT_REFLOG_ACTION")
        .collect();
    env.push(("GIT_REFLOG_ACTION", &reflog));
    env.extend(author.iter().map(|(key, value)| (*key, value.as_str())));
    // A hook that refuses it is told as git's continue tells it, which the hook's note knows
    // (`hooks::hook_stop`): *Continue without hooks* is offered.
    git_exec_env(root, &args, &env)
        .map(|_| ())
        .map_err(|error| match error {
            AppError::GitError(text) if !crate::git::exec::is_cancelled(&text) => {
                AppError::GitError(format!(
                    "{}\nerror: could not commit staged changes.",
                    text.trim_end()
                ))
            }
            other => other,
        })
}

/// At an `edit` stop with nothing staged, `git rebase --continue` commits nothing and never
/// reads `rebase-merge/message`: a message changed in the panel was lost, the commit keeping its
/// old one (found 2026-12-06 with the fix of I2). Amended here first, as the user would amend it at
/// the stop (git says "You can amend the commit now"): `git commit --amend --only -n
/// --allow-empty <the rebase's signing option> --cleanup=whitespace -F <file>`, the author and the
/// tree kept, named `<its reflog action> (continue)` as the commit git's continue makes. Its hooks
/// are those of a rebase continued and of CtrlGit's rewords (`-n`, as
/// `interactive_rebase::REWORD_EXEC`'s `--no-verify`): `prepare-commit-msg` alone, none
/// with the hooks off (*Continue without hooks*, `ctrlgit.git.skipHooksWhenReplaying`); one that
/// refuses it leaves the stop as it was. Only while HEAD is the commit the `edit` made
/// (`rebase-merge/amend`; a commit the user made or amended at the stop is never renamed),
/// nothing is staged or changed (git's continue refuses changes not staged) and the message
/// differs from its own; with something staged git amends with the message itself
/// ([`commit_stopped_rebase_step`]).
fn amend_message_at_an_edit_stop(
    root: &str,
    rebase_dir: &Path,
    file: &Path,
    message: &str,
    hooks: &[&str],
    no_editor: &[(&str, &str)],
) -> AppResult<()> {
    let Ok(amend) = crate::git::gitdir::state_text(&rebase_dir.join("amend")) else {
        return Ok(());
    };
    let head = git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"])?;
    // Changes not staged: git refuses to continue, and the commit must not be renamed before it
    // does (the message edited again would then be lost: the commit is no longer `amend`).
    if head.trim() != amend.trim()
        || has_staged_changes(root)
        || git_exec(root, &["diff", "--quiet", "--ignore-submodules"]).is_err()
    {
        return Ok(());
    }
    // In UTF-8 whatever `i18n.logOutputEncoding` says, as `message` is: in another encoding the
    // two differed, and a commit nobody touched was written again, its id new (review of the
    // 0.34, minor 8).
    let own = git_exec(
        root,
        &["log", "-1", "--encoding=UTF-8", "--format=%B", "HEAD", "--"],
    )?;
    if own.trim() == message.trim() {
        return Ok(());
    }
    let sign = signing_option(rebase_dir);
    let file = file.to_string_lossy();
    let mut args = hooks.to_vec();
    args.extend([
        "commit",
        "--amend",
        "--only",
        "-n",
        "--allow-empty",
        sign.as_str(),
        "--cleanup=whitespace",
        "-F",
        file.as_ref(),
    ]);
    let action = no_editor
        .iter()
        .find(|(key, _)| *key == "GIT_REFLOG_ACTION")
        .map_or("rebase", |(_, action)| *action);
    let reflog = format!("{action} (continue)");
    let mut env: Vec<(&str, &str)> = no_editor
        .iter()
        .copied()
        .filter(|(key, _)| *key != "GIT_REFLOG_ACTION")
        .collect();
    env.push(("GIT_REFLOG_ACTION", &reflog));
    // `--committer-date-is-author-date`: the commit's author date as its committer date too.
    let author_date;
    if rebase_dir.join("cdate_is_adate").exists() {
        author_date = git_exec(
            root,
            &["log", "-1", "--format=%ad", "--date=raw", "HEAD", "--"],
        )?
        .trim()
        .to_string();
        env.push(("GIT_COMMITTER_DATE", &author_date));
    }
    // A hook that refuses it is told as a refused continue, which the hook's note knows
    // (`hooks::hook_stop`): *Continue without hooks* is offered, and nothing has moved.
    git_exec_env(root, &args, &env).map_err(|error| match error {
        AppError::GitError(text) if !crate::git::exec::is_cancelled(&text) => {
            AppError::GitError(format!(
                "{}\nerror: could not commit staged changes.",
                text.trim_end()
            ))
        }
        other => other,
    })?;
    // `rebase --continue` sees HEAD moved from `amend`, with nothing staged, and goes on.
    Ok(())
}

/// The author a rebase recorded for the step it stopped on (`GIT_AUTHOR_NAME`, `_EMAIL`, `_DATE`),
/// from its `author-script`, which git writes with the shell's quoting (`'…'`, a quote as `'\''`)
/// and reads back strictly: `None` unless it holds those three and nothing else.
fn read_author_script(path: &Path) -> Option<Vec<(&'static str, String)>> {
    let text = crate::git::gitdir::state_text(path).ok()?;
    let mut author = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let (key, quoted) = line.split_once('=')?;
        let key = ["GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL", "GIT_AUTHOR_DATE"]
            .into_iter()
            .find(|known| *known == key)?;
        if author.iter().any(|(seen, _)| *seen == key) {
            return None;
        }
        let mut value = String::new();
        let mut in_quotes = false;
        let mut chars = quoted.chars();
        while let Some(c) = chars.next() {
            match (in_quotes, c) {
                (true, '\'') => in_quotes = false,
                (true, c) => value.push(c),
                (false, '\'') => in_quotes = true,
                (false, '\\') => value.push(chars.next()?),
                (false, _) => return None,
            }
        }
        if in_quotes {
            return None;
        }
        author.push((key, value));
    }
    (author.len() == 3).then_some(author)
}

/// Whether `HEAD` is the commit the rebase stopped at, committed by hand at this stop.
///
/// Never while git's `MERGE_MSG` is there: a stop writes it, a commit (or a reset) takes it away.
/// At a `squash` or a `fixup` git wrote down the `HEAD` of the stop (`amend`). At a pick a `git
/// commit` moved `HEAD` last, after the second git wrote `stopped-sha` in: in that same second it is
/// what came before the stop, an `exec` of the plan or a commit continued at once. A commit made
/// that fast by a script is taken for not made, which only asks more. One `git log`, at most.
pub(crate) fn stopped_commit_is_head(root: &str, rebase_dir: &Path) -> bool {
    if rebase_dir
        .parent()
        .is_some_and(|git_dir| git_dir.join("MERGE_MSG").exists())
    {
        return false;
    }
    if rebase_dir.join("amend").is_file() {
        return commit_split(root);
    }
    let stopped = std::fs::metadata(rebase_dir.join("stopped-sha"))
        .and_then(|file| file.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_secs());
    let Ok(last) = git_exec(
        root,
        &[
            "log",
            "-g",
            "-1",
            "--encoding=UTF-8",
            "--date=unix",
            "--format=%gd%x00%gs",
            "HEAD",
            "--",
        ],
    ) else {
        return false;
    };
    let Some((when, action)) = last.split_once('\0') else {
        return false;
    };
    // `HEAD@{1798216076}`.
    let when = when
        .rsplit_once("@{")
        .and_then(|(_, when)| when.trim_end_matches('}').parse::<u64>().ok())
        .unwrap_or_default();
    when > stopped && action.starts_with("commit")
}

/// `kind` as git sees it: a "rebase" whose `rebase-apply` folder was left by `git am` (an
/// `applying` file, or no `rebasing` one) is an `am`, continued and aborted as such.
fn operation_kind<'a>(root: &str, kind: &'a str) -> &'a str {
    if kind == "rebase"
        && crate::git::gitdir::detect_operation(Path::new(root)).as_deref() == Some("am")
    {
        return "am";
    }
    kind
}

/// [`crate::git::gitdir::rebase_half_made`] of the repository at `root`.
pub(super) fn rebase_half_made(root: &str) -> bool {
    crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .is_some_and(|dirs| crate::git::gitdir::rebase_half_made(&dirs.git_dir))
}

/// Why a rebase half made ([`rebase_half_made`]) neither continues nor skips, where git only says
/// "could not read '.git/rebase-merge/head-name'".
pub(super) fn cannot_go_on(nothing_done: &str) -> String {
    format!(
        "{nothing_done}: Git was stopped where this rebase can neither go on nor back. Abort ends it; \
         changes Git had set aside go to the stash."
    )
}

/// What *Abort* of operation `kind`, or *Skip* of its commit, would throw away that is not the
/// operation's, changing nothing ([`super::leaving`]).
pub(super) fn leave_operation_preview(
    root: &str,
    kind: &str,
    skip: bool,
) -> AppResult<WorkingTreePreview> {
    super::leaving::leaving_preview(root, operation_kind(root, kind), skip)
}

/// Aborts the in-progress operation, going back to the commit it started from. What was changed
/// meanwhile and git throws away with it goes to the bin first, when discards go there.
pub fn abort_operation(root: &str, kind: &str) -> AppResult<()> {
    abort_operation_as(root, kind, None).map(|_| ())
}

/// [`abort_operation`] after a question that showed `shown` ([`WorkingTreeAction::LeaveOperation`]):
/// refused with nothing changed when it would now lose what `shown` did not name; to the bin when
/// `shown` said so. Returns whether the bin took anything.
pub fn abort_operation_asked(
    root: &str,
    kind: &str,
    shown: &WorkingTreePreview,
) -> AppResult<bool> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || {
        abort_operation_as(root, kind, Some(shown))
    })
}

/// [`abort_operation`] when what goes with it cannot be read (a filter of the repository's that
/// fails on a file, say) and the question said so: git aborts, as it would in a terminal, with
/// nothing in the bin. Refused when it can be read now: the question then names what goes.
pub fn abort_operation_unread(root: &str, kind: &str) -> AppResult<()> {
    let actual_kind = operation_kind(root, kind);
    match leave_operation_preview(root, kind, false) {
        Ok(_) | Err(AppError::Refused(_)) => Err(AppError::Refused(
            "Nothing was aborted: what goes with it can be read now. Abort again to see it."
                .to_string(),
        )),
        Err(_) => abort_now(root, actual_kind),
    }
}

fn abort_operation_as(
    root: &str,
    kind: &str,
    shown: Option<&WorkingTreePreview>,
) -> AppResult<bool> {
    let actual_kind = operation_kind(root, kind);
    let half_made = actual_kind == "rebase" && rebase_half_made(root);
    // A rebase of a terminal may have begun, or ended, since the question: what it said is no
    // longer what *Abort* would do.
    if shown.is_some_and(|shown| shown.half_made_rebase != half_made) {
        return Err(AppError::Refused(
            "Nothing was aborted: the rebase went on since the question, maybe in a terminal. \
             Look at where it is now, then abort it again if you still want to."
                .to_string(),
        ));
    }
    if half_made {
        return end_half_made_rebase(root).map(|()| false);
    }
    // git's own would leave the merge there too, and throw the changes in the files away.
    if actual_kind == "merge"
        && let Some(note) = super::ended::clean_up(root)?
    {
        let note = note.map(|note| format!(" {note}")).unwrap_or_default();
        return Err(AppError::PartlyDone(format!(
            "Git had already made this merge, which stays: only what was left to clean up is done. Reset \
             the branch to go back.{note}"
        )));
    }
    if actual_kind == "rebase"
        && let Some(shown) = shown
    {
        let made = super::leaving::commits_made_at_the_stops(root)?;
        if made
            .iter()
            .any(|commit| !shown.commits_made.contains(commit))
        {
            return Err(AppError::Refused(
                "Nothing was aborted: a commit was made at this stop since the question. Abort \
                 again to see it named."
                    .to_string(),
            ));
        }
    }
    super::leaving::leaving(root, actual_kind, false, shown, || {
        abort_now(root, actual_kind)
    })
}

/// *Abort* of a rebase git was stopped in before it wrote down what it goes back to, or while it
/// cleaned up after the end ([`crate::git::gitdir::rebase_half_made`]): `--abort` fails on it, as `--continue` and `--skip`
/// do. `git rebase --quit` takes the files left away, touches neither `HEAD` nor the working tree,
/// and puts what git's autostash held in the list of stashes.
///
/// A rebase a terminal is running looks the same in its `pre-rebase` hook, and with `rebase.backend =
/// apply` until it stops, and git leaves no sign of it: the question says so ([`WorkingTreePreview::half_made_rebase`]).
fn end_half_made_rebase(root: &str) -> AppResult<()> {
    let autostash = crate::git::gitdir::resolve_git_dirs(Path::new(root)).is_some_and(|dirs| {
        ["rebase-merge", "rebase-apply"].iter().any(|folder| {
            // Empty: git was stopped, or had no room, as it wrote it, before it touched the files.
            let file = dirs.git_dir.join(folder).join("autostash");
            crate::git::gitdir::id_in_file(&file).is_some()
        })
    });
    let ended = git_exec(root, &["rebase", "--quit"]).map(|_| ());
    crate::interactive_rebase::clean_rebase_work_dir(root);
    putting_back(root, "rebase", ended, "The rebase was ended")?;
    // With `rebase.backend = apply` git writes what it goes back to only once it stops by itself:
    // stopped on the way before, it leaves `HEAD` and the files there, and so does `--quit`.
    let on_the_way = checked_out(root).branch.is_none();
    let way = "Git had been stopped before the end. If you had a branch checked out, it still has its \
               commits: discard what the rebase left in the files, if anything, and check it out";
    match (autostash, on_the_way) {
        (false, false) => Ok(()),
        (false, true) => Err(AppError::PartlyDone(format!(
            "{}. {way} again.",
            super::partial::HALF_MADE_REBASE_LEFT
        ))),
        (true, false) => Err(AppError::PartlyDone(format!(
            "{} (its 'autostash' entry): apply it to have them back. Nothing else was touched.",
            super::partial::HALF_MADE_REBASE_ENDED
        ))),
        (true, true) => Err(AppError::PartlyDone(format!(
            "{} (its 'autostash' entry). No branch is checked out: {way}, then apply the stash.",
            super::partial::HALF_MADE_REBASE_ENDED
        ))),
    }
}

fn abort_now(root: &str, actual_kind: &str) -> AppResult<()> {
    match actual_kind {
        "merge" | "rebase" | "cherry-pick" | "revert" | "am" => {
            let base = (actual_kind == "rebase")
                .then(|| base_never_reached(root))
                .flatten();
            if actual_kind == "rebase" {
                super::leaving::track_what_a_cut_step_wrote(root)?;
            }
            super::commands_ahead::leave_the_patch_options_out(root);
            let res = super::hidden_autostash::keeping_the_autostash(root, || {
                git_exec(root, &[actual_kind, "--abort"])
            });
            if let Err(ref e) = res
                && e.to_string().contains("'git am' is in progress")
                && actual_kind != "am"
            {
                return git_exec(root, &["am", "--abort"]).map(|_| ());
            }
            if actual_kind == "rebase" {
                crate::interactive_rebase::clean_rebase_work_dir(root);
            }
            if actual_kind == "cherry-pick"
                && crate::git::gitdir::detect_operation(Path::new(root)).as_deref()
                    != Some("cherry-pick")
            {
                super::commands_ahead::forget_commands(root);
            }
            putting_back(root, actual_kind, res.map(|_| ()), "The rebase was aborted")?;
            let left = base
                .map(|base| super::hidden_autostash::new_files_left(root, &base))
                .filter(|left| !left.is_empty());
            match left {
                Some(left) => Err(AppError::PartlyDone(format!(
                    "{}{left}",
                    super::partial::ABORTED_FILES_LEFT
                ))),
                None => Ok(()),
            }
        }
        other => Err(AppError::GitError(format!(
            "No {other} in progress to abort."
        ))),
    }
}

/// How old a lock file must be before CtrlGit offers to remove it. Age alone doesn't make a lock
/// stale: git holds `index.lock` for the whole of a checkout, merge or `commit -a` with its hooks
/// (an LFS download, a test suite in `pre-commit`), so the offer also waits for every git CtrlGit
/// runs in the repository, and says that another program may still be at work.
pub const STALE_LOCK_AGE: std::time::Duration = std::time::Duration::from_secs(30);

/// The lock files a command that writes the index or `HEAD` takes in a Git directory.
/// A cherry-pick, a revert or a reset stopped as it wrote its own ref leaves that ref's lock, over which
/// git refuses the checkouts and resets after it.
const LOCK_FILES: [&str; 5] = [
    "index.lock",
    "HEAD.lock",
    "CHERRY_PICK_HEAD.lock",
    "REVERT_HEAD.lock",
    "ORIG_HEAD.lock",
];

/// The lock file left by a Git command that was stopped midway, such as when CtrlGit was closed
/// during a rebase: every later command that writes the index fails until it is removed. The one
/// `error` names when it is of the repository at `root` or of a submodule of it (*Update
/// Submodule* or *Discard Submodule Changes* stopped by `.git/modules/<name>/index.lock`), else
/// one in the worktree's own Git directory. Returns its path and age, or `None` when there is
/// none or it is recent enough to belong to a command still running.
pub fn stale_lock_file(root: &str, error: &str) -> Option<(PathBuf, std::time::Duration)> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    let named: Vec<PathBuf> = locks_named(error)
        .into_iter()
        .filter(|lock| is_lock_of(root, lock))
        .collect();
    if named.is_empty() {
        return LOCK_FILES
            .into_iter()
            .find_map(|name| stale(git_dir.join(name)));
    }
    // More than one when a hook or an alias ran several: one may be a running git's.
    named.into_iter().find_map(stale)
}

/// `lock` with its age, when it is there and old enough ([`STALE_LOCK_AGE`]).
fn stale(lock: PathBuf) -> Option<(PathBuf, std::time::Duration)> {
    let age = std::fs::metadata(&lock)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .unwrap_or_default();
    (age >= STALE_LOCK_AGE).then_some((lock, age))
}

/// The lock files an error names, as git ("Unable to create '/r/.git/index.lock': File exists")
/// and CtrlGit's own refusal ([`GIT_AT_WORK`]) quote them: whole paths. A folder of the path may
/// hold a `'`, so every quote before the name may be the one that opens it, the first one first.
/// Each once, and eight at most: a hook that tries again in a loop repeats the line, and
/// each is looked for on the disk by the window.
pub(super) fn locks_named(error: &str) -> Vec<PathBuf> {
    const LOCKS_READ: usize = 8;
    let mut named: Vec<PathBuf> = Vec::new();
    for line in error.lines() {
        for name in LOCK_FILES {
            for (end, _) in line.match_indices(&format!("{name}'")) {
                for (quote, _) in line[..end].match_indices('\'') {
                    let path = Path::new(&line[quote + 1..end + name.len()]);
                    if !path.is_absolute() {
                        continue;
                    }
                    // git writes `/` on Windows too: the separators of the system.
                    let path =
                        crate::git::discover::simplify_verbatim_path(path.components().collect());
                    if !named.contains(&path) {
                        named.push(path);
                    }
                    if named.len() == LOCKS_READ {
                        return named;
                    }
                }
            }
        }
    }
    named
}

/// Whether `lock` is one a git command run in the repository at `root` may take: `index.lock` or
/// `HEAD.lock` of the worktree's own Git directory, or of a submodule's, nested ones too, whether
/// its clone is under `modules/` or in a `.git` folder of its own. Never one of another worktree,
/// of a repository that is no submodule, nor a file of that name that is not git's (a tool's
/// `cache/index.lock`). A few looks at the disk, no git process: the window asks.
pub fn is_lock_of(root: &str, lock: &Path) -> bool {
    if !lock
        .file_name()
        .is_some_and(|name| LOCK_FILES.iter().any(|lock| name == *lock))
    {
        return false;
    }
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    let (Some(folder), Some(git_dir), Some(root)) = (
        lock.parent().and_then(real),
        crate::git::gitdir::resolve_git_dirs(Path::new(root)).and_then(|dirs| real(&dirs.git_dir)),
        real(Path::new(root)),
    ) else {
        return false;
    };
    folder == git_dir
        || is_clone_under(&git_dir, &folder)
        || is_in_a_submodules_own_git_folder(root, &folder)
}

/// Whether `folder` is the Git directory of a submodule cloned under `git_dir`
/// (`modules/<name>`, and `modules/<name>` of that one for a nested one). A name may hold `/`.
fn is_clone_under(git_dir: &Path, folder: &Path) -> bool {
    let Ok(inside) = folder.strip_prefix(git_dir) else {
        return false;
    };
    let mut at = git_dir.to_path_buf();
    let mut in_a_git_directory = true;
    for part in inside {
        // From a Git directory only into its `modules/`: `worktrees/<wt>` is another worktree.
        if in_a_git_directory && part != "modules" {
            return false;
        }
        at.push(part);
        in_a_git_directory = !in_a_git_directory && is_git_directory(&at);
    }
    in_a_git_directory && folder != git_dir
}

/// Whether `folder` is the Git directory of a submodule that keeps it in its own folder
/// (`<submodule>/.git`, as one added where a repository already was), or of one cloned under
/// that. A submodule is what the `.gitmodules` of `root`, or of a submodule on the way, says.
fn is_in_a_submodules_own_git_folder(root: PathBuf, folder: &Path) -> bool {
    let Ok(inside) = folder.strip_prefix(&root) else {
        return false;
    };
    let way: PathBuf = inside.iter().take_while(|part| *part != ".git").collect();
    if way == inside || way.as_os_str().is_empty() {
        return false;
    }
    let git_dir = root.join(&way).join(".git");
    if !(folder == git_dir && is_git_directory(folder) || is_clone_under(&git_dir, folder)) {
        return false;
    }
    let (mut parent, mut rest) = (root, way.as_path());
    while !rest.as_os_str().is_empty() {
        let declared = crate::git::parse::declared_paths_in_process(&parent.to_string_lossy());
        let Some(path) = declared.iter().find(|path| rest.starts_with(path)) else {
            return false;
        };
        parent.push(path);
        rest = rest.strip_prefix(path).expect("it starts with it");
    }
    true
}

/// Whether `lock` ([`is_lock_of`] `root`) is a submodule's rather than the repository's own.
pub fn is_submodule_lock(root: &str, lock: &Path) -> bool {
    let own = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .and_then(|dirs| std::fs::canonicalize(dirs.git_dir).ok());
    let folder = lock
        .parent()
        .and_then(|folder| std::fs::canonicalize(folder).ok());
    folder.is_some() && folder != own
}

/// Removes `lock`, the one [`stale_lock_file`] found for the repository at `root`, if it is
/// still there and still stale.
pub fn remove_stale_lock_file(root: &str, lock: &Path) -> AppResult<String> {
    let (path, _) = Some(lock.to_path_buf())
        .filter(|lock| is_lock_of(root, lock))
        .and_then(stale)
        .ok_or_else(|| AppError::General("No stale Git lock file to remove.".to_string()))?;
    std::fs::remove_file(&path)?;
    Ok(path.display().to_string())
}

/// What a discard refused because another git's lock file is there says (the guard of the
/// working tree), before it names the file.
pub(crate) const GIT_AT_WORK: &str = "another git command is at work in this repository";

/// Whether an error says a lock file is in the way: git's ("Unable to create '.../index.lock':
/// File exists"), or CtrlGit's refusal before git runs ([`GIT_AT_WORK`]), which says that the
/// file is offered for removal too.
pub fn is_lock_file_error(error: &str) -> bool {
    error.contains(".lock")
        && (error.contains("File exists")
            || error.contains("Another git process")
            || error.contains(GIT_AT_WORK))
}

/// Skips the commit a rebase, cherry-pick or revert stopped at, dropping its changes (and any
/// resolution of them) and going on with the next one. The way past a commit that became empty
/// once its conflicts were resolved, which a cherry-pick or revert cannot continue with.
///
/// What was changed meanwhile and git throws away with the commit goes to the bin first, when
/// discards go there.
pub fn skip_operation(root: &str, kind: &str) -> AppResult<()> {
    skip_operation_as(root, kind, None).map(|_| ())
}

/// [`skip_operation`] after a question that showed `shown`, as [`abort_operation_asked`].
pub fn skip_operation_asked(root: &str, kind: &str, shown: &WorkingTreePreview) -> AppResult<bool> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || {
        skip_operation_as(root, kind, Some(shown))
    })
}

fn skip_operation_as(
    root: &str,
    kind: &str,
    shown: Option<&WorkingTreePreview>,
) -> AppResult<bool> {
    let actual_kind = operation_kind(root, kind);
    if actual_kind == "rebase" && rebase_half_made(root) {
        return Err(AppError::Refused(cannot_go_on("Nothing was skipped")));
    }
    if actual_kind == "rebase"
        && let Some(note) = super::ended::clean_up(root)?
    {
        return super::ended::said(actual_kind, note).map(|()| false);
    }
    if actual_kind == "rebase"
        && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        && let Some(cut) = cut_at(root, &dirs.git_dir)
        && let Some(why) = cut_for_good(&cut)
    {
        return Err(AppError::Refused(format!("Nothing was skipped: {why}")));
    }
    // `git rebase --skip` there keeps the commit, says nothing and throws away the changes.
    if actual_kind == "rebase" && step_applied(root) {
        let commit = short_hash(root, "REBASE_HEAD");
        return Err(AppError::Refused(format!(
            "{}.",
            nothing_to_skip(commit.as_deref())
        )));
    }
    super::commands_ahead::before_going_on(root, actual_kind, "Nothing was skipped")?;
    if actual_kind == "rebase" {
        refuse_lists_not_read(root, "Nothing was skipped")?;
    }
    if matches!(actual_kind, "rebase" | "cherry-pick" | "revert" | "am") {
        // Before the bin takes anything: it may refuse.
        crate::over_repositories::before_going_on(root, actual_kind, true)?;
    }
    super::leaving::leaving(root, actual_kind, true, shown, || {
        skip_now(root, actual_kind)
    })
}

fn skip_now(root: &str, actual_kind: &str) -> AppResult<()> {
    match actual_kind {
        "rebase" | "cherry-pick" | "revert" | "am" => {
            let mut env = vec![("GIT_EDITOR", "true")];
            if actual_kind == "rebase" {
                // A drop skipped to its end is still a drop, for Undo.
                env.extend(crate::interactive_rebase::drop_reflog_action(root));
            }
            // A step git put back on the todo list after a hook refused its commit: `--skip`
            // alone picks it again (git before 2.56), and the hook stops it again.
            if actual_kind == "rebase"
                && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
            {
                let rebase_dir = dirs.git_dir.join("rebase-merge");
                if let Some(step) = rescheduled_rebase_step(root, &rebase_dir, false) {
                    step.take_off_the_todo_list(&rebase_dir)?;
                }
                crate::interactive_rebase::drop_the_reword_of_a_commit_left_out(root, &rebase_dir)?;
            }
            let res = git_exec_env(root, &[actual_kind, "--skip"], &env);
            if let Err(ref e) = res
                && e.to_string().contains("'git am' is in progress")
                && actual_kind != "am"
            {
                return git_exec_env(root, &["am", "--skip"], &[("GIT_EDITOR", "true")])
                    .map(|_| ());
            }
            if actual_kind == "rebase" {
                crate::interactive_rebase::clean_rebase_work_dir(root);
            }
            if actual_kind == "cherry-pick"
                && crate::git::gitdir::detect_operation(Path::new(root)).as_deref()
                    != Some("cherry-pick")
            {
                super::commands_ahead::forget_commands(root);
            }
            putting_back(root, actual_kind, res.map(|_| ()), "The rebase finished")
        }
        other => Err(AppError::GitError(format!(
            "A {other} has no commit to skip."
        ))),
    }
}

pub fn rebase_continue(root: &str) -> AppResult<()> {
    continue_operation(root, "rebase", None)
}

pub fn rebase_abort(root: &str) -> AppResult<()> {
    abort_operation(root, "rebase")
}

pub fn merge_abort(root: &str) -> AppResult<()> {
    super::hidden_autostash::keeping_the_autostash(root, || {
        git_exec(root, &["merge", "--abort"]).map(|_| ())
    })
}

pub fn merge_continue(root: &str) -> AppResult<()> {
    git_exec(root, &["commit", "--no-edit"])?;
    Ok(())
}
