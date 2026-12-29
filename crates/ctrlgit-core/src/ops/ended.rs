//! A merge or a rebase git had done, and was stopped in as it cleaned up after it: the commit made, or the
//! branch moved, and the uncommitted changes it had set aside on their way back. Its folder or its
//! `MERGE_HEAD` still says that it is in progress, and git's own `--continue` makes a second merge commit
//! (with those changes in it, when they are staged for a moment), or fails for good. What was left to do is
//! done here.

use super::*;

/// What git had done.
enum Ended {
    Merge,
    /// The branch it is of; none with `HEAD` detached.
    Rebase(Option<String>),
}

/// Whether the operation in progress at `root` is one git had done, but for its cleaning.
pub(crate) fn is_done(root: &str, git_dir: &Path) -> bool {
    ended(root, git_dir).is_some()
}

fn ended(root: &str, git_dir: &Path) -> Option<Ended> {
    if git_dir.join("rebase-merge").is_dir() {
        return rebase_ended(root, git_dir);
    }
    let merged = crate::git::gitdir::state_text(&git_dir.join("MERGE_HEAD")).ok()?;
    let head = super::checked_out(root).tip?;
    let parents = parents_of(root, &head)?;
    // All of them: an octopus may have fast-forwarded to the first. An annotated tag is there by its own id.
    let is_a_parent = |id: &str| {
        parents.iter().any(|parent| parent == id)
            || is_a_tag(root, id).is_some_and(|commit| parents.contains(&commit))
    };
    let mut merged = merged.split_whitespace().peekable();
    (parents.len() > 1 && merged.peek().is_some() && merged.all(is_a_parent))
        .then_some(Ended::Merge)
}

/// The commit of the annotated tag `id`; `None` for a commit, told with no git process.
fn is_a_tag(root: &str, id: &str) -> Option<String> {
    let id = &crate::git::gitdir::object_id(id)?;
    if crate::git::inproc::enabled() && crate::git::inproc_state::parents_of(root, id).is_ok() {
        return None;
    }
    let commit = git_exec(
        root,
        &["rev-parse", "--verify", "-q", &format!("{id}^{{commit}}")],
    );
    commit.ok().map(|commit| commit.trim().to_string())
}

fn parents_of(root: &str, commit: &str) -> Option<Vec<String>> {
    if crate::git::inproc::enabled()
        && let Ok(parents) = crate::git::inproc_state::parents_of(root, commit)
    {
        return Some(parents);
    }
    let parents = git_exec(root, &["log", "-1", "--format=%P", commit]).ok()?;
    Some(parents.split_whitespace().map(str::to_string).collect())
}

/// No step is left, git left none of the marks of a stop, and the branch is where the rebase goes: moved by
/// its end, as its reflog says, or never to move (every commit was already in its place). Of a detached
/// `HEAD`, nothing says more than its last pick written down.
fn rebase_ended(root: &str, git_dir: &Path) -> Option<Ended> {
    let merge = git_dir.join("rebase-merge");
    let read = |name: &str| crate::git::gitdir::list_text(&merge.join(name)).ok();
    let steps = |name: &str| {
        let text = read(name)?;
        let is_step = |line: &&str| !line.trim().is_empty() && !line.trim_start().starts_with('#');
        Some(
            text.lines()
                .filter(is_step)
                .map(str::to_string)
                .collect::<Vec<_>>(),
        )
    };
    let stopped = ["stopped-sha", "message", "amend"]
        .iter()
        .any(|name| merge.join(name).exists());
    let done = steps("done")?;
    if stopped || !steps("git-rebase-todo")?.is_empty() || done.is_empty() {
        return None;
    }
    let now = super::checked_out(root);
    let head = now.tip?;
    let rewritten = read("rewritten-list").and_then(|list| {
        let mut ids = list.lines().last()?.split_whitespace().map(str::to_string);
        Some((ids.next()?, ids.next()?))
    });
    let last_made = rewritten.as_ref().map(|(_, new)| new);
    let name = read("head-name")?.trim().to_string();
    let Some(branch) = name.strip_prefix("refs/heads/") else {
        // The last pick itself: while git applies it, `HEAD` is the one before, written down too.
        let picked = done.last().and_then(|line| super::operation::pick_of(line));
        let is_the_last = matches!((picked, &rewritten), (Some((_, commit)), Some((old, _)))
            if super::operation::same_commit(old, commit));
        return (is_the_last && last_made == Some(&head)).then_some(Ended::Rebase(None));
    };
    let tip = git_exec(root, &["rev-parse", "--verify", "-q", &name]).ok()?;
    if tip.trim() != head {
        return None;
    }
    let moved = read("orig-head").is_some_and(|started| started.trim() != head);
    let by_its_end = || {
        let args = ["log", "-g", "-1", "--format=%gs", &name, "--"];
        git_exec(root, &args).is_ok_and(|said| said.contains(&format!("(finish): {name} onto ")))
    };
    let ended = if moved {
        by_its_end()
    } else {
        now.branch.as_deref() == Some(branch) && last_made == Some(&head)
    };
    ended.then_some(Ended::Rebase(Some(name)))
}

/// Does what git had left to do of an operation it had done ([`is_done`]). `None` for any other; else what
/// became of the changes it had set aside, when there were any.
pub(super) fn clean_up(root: &str) -> AppResult<Option<Option<String>>> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Ok(None);
    };
    let git_dir = &dirs.git_dir;
    let aside = match ended(root, git_dir) {
        None => return Ok(None),
        Some(Ended::Merge) => {
            let aside = super::hidden_autostash::set_aside_for_a_merge(root, &dirs);
            // The changes go to the list of stashes.
            git_exec(root, &["merge", "--quit"])?;
            aside
        }
        Some(Ended::Rebase(branch)) => {
            let merge = git_dir.join("rebase-merge");
            if let Some(branch) = &branch
                && super::checked_out(root).branch.is_none()
            {
                // As the end of it is named in the branch's: a drop is one for Undo.
                let args = ["log", "-g", "-1", "--format=%gs", branch.as_str(), "--"];
                let end = git_exec(root, &args).unwrap_or_default();
                let action = end
                    .split_once(" (finish): ")
                    .map_or("rebase", |(action, _)| action);
                let why = format!("{action} (finish): returning to {branch}");
                git_exec(root, &["symbolic-ref", "-m", &why, "HEAD", branch])?;
            }
            move_the_stacked_branches(root, &merge)?;
            let aside = crate::git::gitdir::id_in_file(&merge.join("autostash"));
            git_exec(root, &["rebase", "--quit"])?;
            crate::interactive_rebase::clean_rebase_work_dir(root);
            aside
        }
    };
    Ok(Some(aside.map(|id| {
        // What is changed in the files may be the user's, since.
        super::hidden_autostash::put_back(root, &id).replace(
            "discard what is left in the files, then apply it to have them back.",
            "part of them may be in the files already. Keep what is yours there, then apply it to have \
             the rest back.",
        )
    })))
}

/// The branches of `--update-refs`, which git moves last of all: those still where they were, to where git
/// wrote they go. `update-refs` has three lines for each: its name, where it was, where it goes.
fn move_the_stacked_branches(root: &str, merge: &Path) -> AppResult<()> {
    let text = crate::git::gitdir::state_text(&merge.join("update-refs")).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    for branch in lines.as_chunks::<3>().0 {
        let [name, before, after] = branch.map(str::trim);
        let as_git_writes_it = name.starts_with("refs/")
            && [before, after]
                .map(crate::git::gitdir::object_id)
                .iter()
                .all(Option::is_some);
        let to_move = as_git_writes_it
            && !after.bytes().all(|byte| byte == b'0')
            && git_exec(root, &["rev-parse", "--verify", "-q", name])
                .is_ok_and(|now| now.trim() == before && before != after);
        if to_move {
            let why = "rewritten during rebase";
            git_exec(root, &["update-ref", "-m", why, name, after, before])?;
        }
    }
    Ok(())
}

/// After `Continue`, `Skip` or `Abort` of an operation git had done, `what` it is ("merge"): that it was, with
/// what became of the changes, unless all is as it is after one that ends well.
pub(super) fn said(what: &str, note: Option<String>) -> AppResult<()> {
    match note {
        Some(note) if !super::hidden_autostash::are_back(&note) => Err(AppError::PartlyDone(
            format!("Git had already done this {what}: it is ended. {note}"),
        )),
        _ => Ok(()),
    }
}
