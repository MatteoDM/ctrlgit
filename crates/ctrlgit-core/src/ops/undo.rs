//! Undo and redo of the last action that moved HEAD.

use super::*;

/// Tags appended to the reflog entries Undo and Redo write, so Redo knows there is something to
/// restore. Checkout entries keep git's "checkout: moving from A to B" form, which `@{-1}` reads.
const UNDO_TAG: &str = "[ctrlgit-undo]";

const REDO_TAG: &str = "[ctrlgit-redo]";

const UNDO_RESET: &str = "ctrlgit-undo reset";

const REDO_RESET: &str = "ctrlgit-redo reset";

/// What `git reset` writes when HEAD stays where it is: a stash, Unstage All, Discard All.
const RESET_IN_PLACE: &str = "reset: moving to HEAD";

/// How many reflog entries are read to find the last one that moved HEAD.
const HEAD_ACTIONS_READ: usize = 50;

/// The last reflog entry of HEAD that Undo and Redo act on, and its position (`HEAD@{n}` is
/// the state it led to, `HEAD@{n+1}` the one before). A `reset: moving to HEAD` that left HEAD
/// on the same commit (a stash, Unstage All, Discard All) changed only files, which the reflog
/// cannot bring back: it is passed over, so it neither claims to be undone nor hides the commit
/// before it.
fn last_head_action(root: &str) -> (String, usize) {
    let count = HEAD_ACTIONS_READ.to_string();
    let log = git_exec(
        root,
        &["reflog", "-n", &count, "--format=%H%x00%gs", "HEAD"],
    )
    .unwrap_or_default();
    let entries: Vec<(&str, &str)> = log
        .lines()
        .filter_map(|line| line.split_once('\0'))
        .collect();
    for (index, (commit, subject)) in entries.iter().enumerate() {
        let stayed = entries
            .get(index + 1)
            .is_some_and(|(before, _)| before == commit);
        if !(subject.trim() == RESET_IN_PLACE && stayed) {
            return (subject.trim().to_string(), index);
        }
    }
    (String::new(), 0)
}

/// The `(from, to)` of a "checkout: moving from A to B" reflog entry, without a trailing tag.
fn parse_checkout_entry(entry: &str) -> Option<(&str, &str)> {
    let rest = entry.strip_prefix("checkout: moving from ")?;
    let rest = rest
        .strip_suffix(UNDO_TAG)
        .or_else(|| rest.strip_suffix(REDO_TAG))
        .unwrap_or(rest)
        .trim_end();
    rest.split_once(" to ")
}

/// Checks out the branch a checkout entry moved away from, recording `tag` in the reflog. A
/// file git could not replace makes it an error naming it ([`checkout_step`]).
fn reverse_checkout(root: &str, from: &str, to: &str, tag: &str) -> AppResult<()> {
    let message = format!("checkout: moving from {to} to {from} {tag}");
    let back = if tag == UNDO_TAG { " back" } else { "" };
    let whose = if from.len() >= 7 && from.chars().all(|c| c.is_ascii_hexdigit()) {
        "commit's"
    } else {
        "branch's"
    };
    checkout_step(
        root,
        &["checkout", from],
        &[("GIT_REFLOG_ACTION", message.as_str())],
        || format!("Switched{back} to '{from}'"),
        whose,
        None,
    )?;
    Ok(())
}

/// `git reset --keep` to `to`, through [`checkout_step`] (a file git could not replace is named),
/// refused with a sentence when uncommitted changes are in the way.
fn keep_reset(root: &str, to: &str, env: &[(&str, &str)]) -> AppResult<()> {
    checkout_step(
        root,
        &["reset", "--keep", to],
        env,
        || "Moved the branch".to_string(),
        "branch's",
        None,
    )
    .map_err(|error| match error {
        AppError::GitError(message) if message.contains("in the middle of a merge") => {
            AppError::Refused(
                "Some files are in conflict: resolve them (or discard them) first, then Undo."
                    .to_string(),
            )
        }
        AppError::GitError(message) if crate::interactive_rebase::keep_refused(&message) => AppError::Refused(format!(
            "Your uncommitted changes touch files the branch would change back: commit or stash them first. ({})",
            message.trim()
        )),
        other => other,
    })?;
    Ok(())
}

/// Where the branch checked out was before the drop that is its last reflog entry
/// ([`crate::interactive_rebase::DROP_REFLOG_ACTION`]): the branch's own reflog has one entry
/// for the whole drop, rebase or reset, and the one before it is the old tip.
fn before_drop(root: &str) -> AppResult<String> {
    let cannot = || {
        AppError::Refused(
            "Cannot undo the drop: the branch's history of moves no longer says where it was."
                .to_string(),
        )
    };
    let branch = git_exec(root, &["symbolic-ref", "--quiet", "HEAD"])
        .map(|name| name.trim().to_string())
        .map_err(|_| cannot())?;
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let log = git_exec(
        root,
        &["reflog", "show", "-n", "2", "--format=%H%x00%gs", &branch],
    )
    .map_err(|_| cannot())?;
    let entries: Vec<(&str, &str)> = log
        .lines()
        .filter_map(|line| line.split_once('\0'))
        .collect();
    match entries[..] {
        [(tip, subject), (before, _)]
            if tip == head
                && subject.starts_with(crate::interactive_rebase::DROP_REFLOG_ACTION) =>
        {
            Ok(before.to_string())
        }
        _ => Err(cannot()),
    }
}

fn was_undo(entry: &str) -> bool {
    entry.ends_with(UNDO_TAG) || entry.starts_with(UNDO_RESET)
}

/// How a reflog move of HEAD is reversed, recorded after `ctrlgit-undo reset` / `ctrlgit-redo
/// reset` in the entry so Redo (and an Undo after a Redo) moves back the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadMove {
    /// A commit or amend: `reset --soft`, so its changes come back staged and the rest of the
    /// staging area is left as it is.
    Commit,
    /// A reset: `reset --keep` restores the working tree a hard reset changed, and refuses
    /// when local changes are in the way; then `reset --mixed`, which never touches the files.
    Reset,
    /// A drop of commits: `reset --keep` only, refused when local changes are in the way. A
    /// `--mixed` would leave the commits' changes in the working tree as if they were the
    /// user's own.
    Keep,
}

impl HeadMove {
    fn tag(self) -> &'static str {
        match self {
            HeadMove::Commit => "commit",
            HeadMove::Reset => "reset",
            HeadMove::Keep => "keep",
        }
    }

    /// The move recorded in an entry Undo or Redo wrote.
    fn of_entry(entry: &str) -> Self {
        let rest = entry
            .strip_prefix(UNDO_RESET)
            .or_else(|| entry.strip_prefix(REDO_RESET))
            .unwrap_or_default();
        if rest.trim_start().starts_with(HeadMove::Reset.tag()) {
            HeadMove::Reset
        } else if rest.trim_start().starts_with(HeadMove::Keep.tag()) {
            HeadMove::Keep
        } else {
            HeadMove::Commit
        }
    }

    /// Moves HEAD back to where it was before the reflog entry `at` (`HEAD@{at+1}`), writing
    /// `<action> <tag>` in the reflog.
    fn run(self, root: &str, action: &str, at: usize) -> AppResult<()> {
        let reflog = format!("{action} {}", self.tag());
        let env = [("GIT_REFLOG_ACTION", reflog.as_str())];
        let before = format!("HEAD@{{{}}}", at + 1);
        match self {
            HeadMove::Commit => git_exec_env(root, &["reset", "--soft", &before], &env).map(|_| ()),
            HeadMove::Reset => git_exec_env(root, &["reset", "--keep", &before], &env)
                .or_else(|_| git_exec_env(root, &["reset", "--mixed", &before], &env))
                .map(|_| ()),
            HeadMove::Keep => keep_reset(root, &before, &env),
        }
    }
}

/// Undo and Redo move HEAD back along the reflog, which a merge, rebase, cherry-pick, revert or
/// bisect in progress also uses: moving it would throw the operation away (its `MERGE_HEAD`,
/// the resolved conflicts) and leave the branch one commit behind.
pub(super) fn refuse_during_operation(root: &str, what: &str) -> AppResult<()> {
    let dir = Path::new(root);
    let operation = crate::git::gitdir::detect_operation(dir).or_else(|| {
        crate::git::gitdir::resolve_git_dirs(dir)
            .is_some_and(|dirs| dirs.git_dir.join("BISECT_LOG").is_file())
            .then(|| "bisect".to_string())
    });
    match operation {
        Some(kind) => Err(AppError::GitError(format!(
            "A {kind} is in progress: finish or abort it before {what}."
        ))),
        None => Ok(()),
    }
}

/// `" (it is already on origin/main: pushing it again needs a force push)"` when `commit` is
/// on a remote branch, else nothing.
fn published_note(root: &str, commit: &str) -> String {
    let remotes = git_exec(
        root,
        &[
            "branch",
            "-r",
            "--contains",
            commit,
            "--format=%(refname:short)",
        ],
    )
    .unwrap_or_default();
    let short = &commit[..7.min(commit.len())];
    match remotes.lines().map(str::trim).find(|name| !name.is_empty()) {
        Some(remote) => {
            format!(" ({short} is already on {remote}: pushing again needs a force push)")
        }
        None => String::new(),
    }
}

/// Undoes the last thing that moved HEAD, when CtrlGit can put it back exactly: a commit or
/// amend (its changes come back staged), a reset, a branch checkout, or a drop of commits
/// (`reset --keep` to the tip before it). Anything else — a
/// merge, pull, rebase, cherry-pick or revert, the first commit, or anything while one of those
/// is in progress — is refused with the reason, since moving HEAD back would leave its changes
/// in the working tree as if they were the user's own.
pub fn undo(root: &str) -> AppResult<String> {
    refuse_during_operation(root, "undoing")?;
    let (last, at) = last_head_action(root);
    if was_undo(&last) {
        return Err(AppError::GitError(
            "The last action was an undo; use Redo to restore it.".to_string(),
        ));
    }
    if let Some((from, to)) = parse_checkout_entry(&last) {
        reverse_checkout(root, from, to, UNDO_TAG)?;
        return Ok("Undid branch checkout".to_string());
    }
    if last.starts_with(crate::interactive_rebase::DROP_REFLOG_ACTION) {
        let before = before_drop(root)?;
        let reflog = format!("{UNDO_RESET} {}", HeadMove::Keep.tag());
        keep_reset(root, &before, &[("GIT_REFLOG_ACTION", reflog.as_str())])?;
        return Ok(format!(
            "Undid the drop: the branch is back at {}",
            &before[..7.min(before.len())]
        ));
    }
    let head_move = if last.starts_with("commit:") || last.starts_with("commit (amend):") {
        HeadMove::Commit
    } else if last.starts_with("reset:") {
        HeadMove::Reset
    } else if last.starts_with(REDO_RESET) {
        HeadMove::of_entry(&last)
    } else {
        let what = last.split(':').next().unwrap_or("").trim();
        let what = if what.is_empty() {
            "the last change"
        } else {
            what
        };
        return Err(AppError::GitError(format!(
            "Cannot undo \"{what}\": only a commit, an amend, a reset, a checkout or a drop of commits can be undone. \
             Use Reset on a commit of the graph to move the branch."
        )));
    };
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    head_move.run(root, UNDO_RESET, at)?;
    let note = match head_move {
        HeadMove::Commit => published_note(root, &head),
        HeadMove::Reset | HeadMove::Keep => String::new(),
    };
    Ok(match head_move {
        HeadMove::Commit => format!("Undid the last commit; its changes are staged{note}"),
        HeadMove::Reset | HeadMove::Keep => "Undid the reset".to_string(),
    })
}

/// Whether the last HEAD movement was an Undo that Redo can restore.
pub fn can_redo(root: &str) -> bool {
    was_undo(&last_head_action(root).0)
}

/// Restores what the last Undo reverted. Fails when the last HEAD movement was not an Undo.
pub fn redo(root: &str) -> AppResult<String> {
    refuse_during_operation(root, "redoing")?;
    let (last, at) = last_head_action(root);
    if !was_undo(&last) {
        return Err(AppError::GitError(
            "Nothing to redo: the last action was not an undo.".to_string(),
        ));
    }
    if let Some((from, to)) = parse_checkout_entry(&last) {
        reverse_checkout(root, from, to, REDO_TAG)?;
        Ok("Redid branch checkout".to_string())
    } else {
        HeadMove::of_entry(&last).run(root, REDO_RESET, at)?;
        Ok("Redid the undone commit / reset".to_string())
    }
}
