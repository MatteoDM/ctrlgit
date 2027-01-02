//! Actions git does only in part when it cannot replace a file: on Windows, a file another
//! program holds open without sharing its deletion (Excel, Visual Studio, an antivirus reading
//! it). Git for Windows asks "Should I try again?" only with a terminal, which CtrlGit's git
//! never has, so git goes on as git on Linux does with a read-only folder.
//!
//! - A checkout (`git checkout`, `git switch`, `git bisect`) exits 0 with HEAD moved and the
//!   file as it was: the list of changes then shows a modification that undoes the branch, and
//!   *Stage all* plus a commit would revert it. Every checkout CtrlGit runs goes through
//!   [`checkout_step`], which turns that into an error naming the files.
//! - `git stash push` saves the stash, then fails to clean the files: the error must say the
//!   stash was saved, or trying again makes a second one ([`stash_saved_but_not_cleaned`]).
//! - `git submodule update` checks each submodule out the same way, and exits 0 too: every
//!   update CtrlGit runs goes through [`submodule_update_step`]. A checkout with
//!   `submodule.recurse` set leaves the submodule where it was and says
//!   `Submodule '<path>' could not be updated.`: the submodule is the file named.
//!
//! git's messages are in English for CtrlGit (`git::exec::english_messages`), so they can be
//! read: `unable to unlink old '<path>'`, `unable to unlink '<path>'` (a file the checkout
//! deletes), `unable to create file <path>`, `unable to write file <path>`, `failed to remove
//! <path>`.

use super::*;

/// The files git said it could not create, replace or delete, in the order it named them,
/// each once. Paths are relative to the top of the working tree, as git prints them; what git
/// could not remove inside its own directory (a lock, a temporary file) is not a file of the
/// working tree and is left out. A submodule a recursive checkout could not update stands for
/// the files inside it, which git names just before it, relative to the submodule.
pub fn files_git_could_not_update(stderr: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    // Where the files named since git's last other line start.
    let mut run_start = 0;
    for line in stderr.lines() {
        let line = line.trim();
        let Some(message) = line
            .strip_prefix("error: ")
            .or_else(|| line.strip_prefix("warning: "))
        else {
            run_start = files.len();
            continue;
        };
        if let Some(submodule) = message
            .strip_prefix("Submodule '")
            .and_then(|rest| rest.strip_suffix("' could not be updated."))
        {
            files.truncate(run_start);
            if !files.iter().any(|known| known == submodule) {
                files.push(submodule.to_string());
            }
            run_start = files.len();
            continue;
        }
        let path = if let Some(rest) = message.strip_prefix("unable to unlink old ") {
            quoted(rest)
        } else if let Some(rest) = message.strip_prefix("unable to unlink ") {
            quoted(rest)
        } else if let Some(rest) = message
            .strip_prefix("unable to create file ")
            .or_else(|| message.strip_prefix("unable to write file "))
            .or_else(|| message.strip_prefix("failed to remove "))
        {
            quoted(rest).or_else(|| Some(without_reason(rest)))
        } else {
            None
        };
        let Some(path) = path.filter(|path| !path.is_empty()) else {
            run_start = files.len();
            continue;
        };
        let in_git_dir = Path::new(path).is_absolute()
            || path == ".git"
            || path.starts_with(".git/")
            || path.contains("/.git/");
        if !in_git_dir && !files.iter().any(|known| known == path) {
            files.push(path.to_string());
        }
    }
    files
}

/// The submodules a recursive checkout (`submodule.recurse`) could not update, which
/// [`files_git_could_not_update`] lists among the files: git leaves each where it was.
pub fn submodules_git_could_not_update(stderr: &str) -> Vec<String> {
    let mut submodules: Vec<String> = Vec::new();
    for line in stderr.lines() {
        let Some(submodule) = line
            .trim()
            .strip_prefix("error: Submodule '")
            .and_then(|rest| rest.strip_suffix("' could not be updated."))
        else {
            continue;
        };
        if !submodules.iter().any(|known| known == submodule) {
            submodules.push(submodule.to_string());
        }
    }
    submodules
}

/// `'<path>'` at the start of `text`, followed by nothing or by `: <reason>`.
fn quoted(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('\'')?;
    match rest.rfind("':") {
        Some(end) => Some(&rest[..end]),
        None => rest.strip_suffix('\''),
    }
}

/// `<path>: <reason>` without the reason git adds from the system's error (`Permission denied`,
/// `Filename too long`), which never has `: ` in it.
fn without_reason(text: &str) -> &str {
    text.rsplit_once(": ").map_or(text, |(path, _)| path)
}

/// The files of `stderr`, quoted and joined for a sentence: `'a'`, `'a' and 'b'`, `'a', 'b' and
/// 'c'`, `'a', 'b', 'c' and 2 more files`.
pub(super) fn named(files: &[String]) -> String {
    const SHOWN: usize = 3;
    let quoted: Vec<String> = files.iter().map(|file| format!("'{file}'")).collect();
    match quoted.len() {
        0 => String::new(),
        1 => quoted[0].clone(),
        n if n <= SHOWN => format!("{} and {}", quoted[..n - 1].join(", "), quoted[n - 1]),
        n => format!(
            "{} and {} more files",
            quoted[..SHOWN].join(", "),
            n - SHOWN
        ),
    }
}

/// What a checkout that moved HEAD but left `files` behind says: `done` is what git did
/// (`Switched to 'other'`), `whose` the version Discard brings back (`branch's`, `commit's`),
/// `after` what CtrlGit did not do because of it, if anything. Those of `files` that are in
/// `submodules` (a recursive checkout left them where they were) are said as submodules, put
/// back by *Discard Submodule Changes* in their sidebar menu: Discard is for a file.
pub(crate) fn not_updated(
    done: &str,
    files: &[String],
    submodules: &[String],
    whose: &str,
    after: Option<&str>,
) -> AppError {
    let (subs, plain): (Vec<String>, Vec<String>) = files
        .iter()
        .cloned()
        .partition(|file| submodules.contains(file));
    if subs.is_empty() {
        return left_behind(
            done,
            files,
            "",
            |_| "use Discard on".to_string(),
            whose,
            after,
        );
    }
    let one_submodule = subs.len() == 1;
    let only_one = plain.len() + subs.len() == 1;
    let submodule_words = if one_submodule {
        "submodule"
    } else {
        "submodules"
    };
    let what = if plain.is_empty() {
        format!("{submodule_words} {}", named(&subs))
    } else {
        format!("{} and {submodule_words} {}", named(&plain), named(&subs))
    };
    let (open, close) = match (only_one, plain.is_empty()) {
        (true, _) => ("a file in it", "it"),
        (false, true) => ("files in them", "them"),
        (false, false) => ("them", "them"),
    };
    let menu = if one_submodule {
        "in the submodule's sidebar menu"
    } else {
        "in each submodule's sidebar menu"
    };
    let how = match plain.len() {
        0 => format!("use Discard Submodule Changes {menu}"),
        1 => format!("use Discard on that file and Discard Submodule Changes {menu}"),
        _ => format!("use Discard on those files and Discard Submodule Changes {menu}"),
    };
    let mut message = format!(
        "{done}, but {what} could not be updated: another program may have {open} open. Close {close}, then {how} to bring the {whose} version."
    );
    if let Some(after) = after {
        message.push(' ');
        message.push_str(after);
    }
    AppError::PartlyDone(message)
}

/// [`not_updated`]'s message, with `place` after the files (` in submodule 'sub'`) and `how`
/// the way to Discard (given "it" or "them").
fn left_behind(
    done: &str,
    files: &[String],
    place: &str,
    how: impl FnOnce(&str) -> String,
    whose: &str,
    after: Option<&str>,
) -> AppError {
    let one = files.len() == 1;
    let (them, those) = if one {
        ("it", "that file")
    } else {
        ("them", "those files")
    };
    let mut message = format!(
        "{done}, but {}{place} could not be updated: another program may have {them} open. Close {them}, then {} {those} to bring the {whose} version.",
        named(files),
        how(them)
    );
    if let Some(after) = after {
        message.push(' ');
        message.push_str(after);
    }
    AppError::PartlyDone(message)
}

/// The text both kinds of message have, which says a status line is about an action git did
/// only in part: [`is_partly_done`].
const CHECKOUT_LEFT_FILES: &str = " could not be updated: another program may have ";
const STASH_SAVED: &str = "The stash was saved, but git could not clean ";
/// Where the changes are once git saved a stash and was stopped, or stopped by itself, before it had
/// put the files back. Never that all the changes are there: a stash of chosen files, of what is
/// staged or without the untracked files saves only those.
pub const IN_THE_STASH: &str = "What was saved is whole only in the stash (stash@{0}): in the files \
     it may be gone, or there in part. Do not drop the stash before you have applied it.";

/// After [`IN_THE_STASH`], when the stash saved everything: a discard then loses nothing.
const ALL_WAS_SAVED: &str = " All your changes were saved: to have them back, discard what is left \
     in the files, then apply the stash.";
/// A checkout done, whose `post-checkout` hook then failed: git exits with the hook's code.
pub const POST_CHECKOUT_FAILED: &str = ", but the post-checkout hook failed";

/// Before the words of the `post-checkout` hook in a [`POST_CHECKOUT_FAILED`] message.
pub const POST_CHECKOUT_HOOK_SAID: &str = " The hook said: ";

/// Whether `message` (an error turned into text, maybe after a prefix) says git did an action
/// only in part (a checkout that left files behind, a stash that could not clean them): it is
/// shown as it is, never as "<action> failed: …", and a checkout's follow-up still runs.
pub fn is_partly_done(message: &str) -> bool {
    message.contains(CHECKOUT_LEFT_FILES)
        || message.contains(STASH_SAVED)
        || message.contains(AUTOSTASH_CONFLICTED)
        || message.contains(POST_CHECKOUT_FAILED)
        || message.contains(SUBMODULES_NOT_UPDATED)
        || message.contains(HALF_MADE_REBASE_ENDED)
        || message.contains(HALF_MADE_REBASE_LEFT)
        || message.contains(ABORTED_FILES_LEFT)
        || message.contains(super::hidden_autostash::STOPPED_AFTER_IT)
        || message.contains(PRUNED_THE_OTHERS)
        || message.contains(REMOVED_THE_WORKTREE)
        || message.contains(PULLED_NOT_THE_SUBMODULES)
        || set_aside_note(message)
}

/// *Abort* of a rebase git had not begun or had finished (`operation::end_half_made_rebase`), when
/// its autostash held something: first what became of the changes, which the status bar has room
/// for.
pub const HALF_MADE_REBASE_ENDED: &str =
    "The rebase was ended, and your uncommitted changes are in the stash";

/// *Abort* of a rebase git was stopped in on its way to the commit it goes on, done: the new files git
/// had written of that commit stay, and are named after it.
pub(super) const ABORTED_FILES_LEFT: &str = "The rebase was aborted.";

/// [`HALF_MADE_REBASE_ENDED`] with nothing set aside, and no branch checked out.
pub const HALF_MADE_REBASE_LEFT: &str = "The rebase was ended, and no branch is checked out";

/// A pull done, whose submodules are left as they were: one that came with it runs commands of its
/// own, and nobody trusts it yet.
pub(crate) const SUBMODULES_NOT_UPDATED: &str = "The submodules were not updated: ";

/// *Prune Worktrees* that kept a worktree with work nothing else has (`worktree::worktree_prune`).
pub(crate) const PRUNED_THE_OTHERS: &str = "Pruned the other worktrees whose folder is gone, but ";

/// *Remove Worktree* git did but for some files (`worktree::remove`): it is no worktree any more.
pub(crate) const REMOVED_THE_WORKTREE: &str = "Removed the worktree at ";

/// A pull done, whose submodules could not be fetched after it (their remote out of reach, or
/// *Cancel*).
pub(crate) const PULLED_NOT_THE_SUBMODULES: &str = "The submodules were not fetched: ";

/// Whether the first line of `message` says a rebase ended but left files it set aside in the
/// Git directory: an error of git's with such a note after it is still an error.
pub fn set_aside_note(message: &str) -> bool {
    let first = message.lines().next().unwrap_or_default();
    first.contains(SET_ASIDE_KEPT) || first.contains(SET_ASIDE_NOT_ALL_BACK)
}

/// A rebase, or its continue, skip or abort, that ended but left untracked files it had set
/// aside in the Git directory (`ops::set_aside`): the message names them and the folder.
pub const SET_ASIDE_KEPT: &str = " set aside for the rebase were not put back (";

/// The same when putting them back failed as a whole.
pub const SET_ASIDE_NOT_ALL_BACK: &str = " set aside for the rebase could not all be put back (";

/// A rebase that finished but whose `--autostash` conflicted putting the changes back
/// (`interactive_rebase::run_interactive_rebase`): it says the files in conflict after it.
pub const AUTOSTASH_CONFLICTED: &str =
    " but putting your uncommitted changes back ran into conflicts in";

/// What a [`checkout_step`] did.
#[derive(Debug, Default)]
pub(crate) struct Stepped {
    pub stdout: String,
    /// The commits it left that nothing names any more, as git warns of them on its standard error
    /// ([`super::CommitsLeft::said`]): to say with what was done. A bisect's own steps run a quiet
    /// checkout, which warns of nothing ([`crate::bisect`] looks by itself).
    pub left: Option<String>,
}

/// Runs a git command that checks out a commit (`checkout`, `switch`, `bisect`) and returns its
/// output, with the commits it left on no branch. When git exits 0 but could not update some files, it is an error that names them
/// ([`AppError::PartlyDone`]): `done` says what git did, read only then (`Switched to 'other'`),
/// and `whose` the version that Discard brings back. `after` is added to the message: what the
/// caller will not do now.
pub(crate) fn checkout_step(
    root: &str,
    args: &[&str],
    envs: &[(&str, &str)],
    done: impl FnOnce() -> String,
    whose: &str,
    after: Option<&str>,
) -> AppResult<Stepped> {
    // A repository git would delete where the commit has a file: refused before git runs.
    if let Some((target, branch_first)) = moved_to(args) {
        super::working_tree_guard::refuse_repositories_a_move_deletes(root, target, branch_first)?;
        let (target, _) = super::working_tree_guard::moves_to(root, target, branch_first);
        super::sparse::refuse_to_write_over_untracked(root, &target)?;
    } else if args.first() == Some(&"bisect") && updates_submodules(root) {
        // git picks the commit, and moves the submodules too.
        for step in crate::over_repositories::steps_of(Path::new(root), args, 0, None, false) {
            if let crate::over_repositories::Taken::Move { to } = step {
                super::submodule::refuse_what_a_recursive_move_deletes(root, &to)?;
            }
        }
    }
    // With `submodule.recurse` git moves the submodules too, and says nothing of what it leaves in them.
    let submodules = super::submodule::git_moves_submodules(root)
        .then(|| super::left_behind::HeadsAt::read(root, None, true));
    let left_by = |said: &str| {
        let here = super::by_a_checkout(root, said);
        let in_them = submodules.as_ref().and_then(|before| before.left());
        match (here, in_them) {
            (Some(here), Some(in_them)) => Some(format!("{here}. {in_them}")),
            (here, in_them) => here.or(in_them),
        }
    };
    let with_left = |error: AppError, left: Option<String>| match (error, left) {
        (AppError::PartlyDone(message), Some(left)) => {
            AppError::PartlyDone(add_to_checkout_message(&message, &format!("{left}.")))
        }
        (error, _) => error,
    };
    let (stdout, stderr) = match crate::git::exec::git_exec_env_with_stderr(root, args, envs) {
        Ok(output) => output,
        Err(error) => {
            let left = left_by(&git_message(&error));
            let error = post_checkout_failed(root, error, done, whose, after);
            return Err(with_left(error, left));
        }
    };
    let left = left_by(&stderr);
    let files = files_git_could_not_update(&stderr);
    if files.is_empty() {
        Ok(Stepped { stdout, left })
    } else {
        let submodules = submodules_git_could_not_update(&stderr);
        let error = not_updated(&done(), &files, &submodules, whose, after);
        Err(with_left(error, left))
    }
}

/// Checks out `name`, a branch or a commit, through [`checkout_step`]: `git checkout --no-guess
/// <name> --`, the one way CtrlGit checks out a name. With `git checkout <name>` alone git takes
/// a name no branch or commit has for a path, and puts back the files of the folder so named (its
/// uncommitted changes lost, no branch checked out), or makes a new branch of a remote's one
/// (`--no-guess`). A name that is neither is refused, and nothing changes.
pub(crate) fn checkout_name_step(
    root: &str,
    name: &str,
    envs: &[(&str, &str)],
    done: impl FnOnce() -> String,
    whose: &str,
    after: Option<&str>,
) -> AppResult<Stepped> {
    checkout_step(
        root,
        &["checkout", "--no-guess", name, "--"],
        envs,
        done,
        whose,
        after,
    )
    .map_err(|error| match error {
        AppError::GitError(message) if message.contains(&format!("invalid reference: {name}")) => {
            AppError::Refused(format!(
                "There is no branch or commit '{name}' here any more: nothing was changed."
            ))
        }
        other => other,
    })
}

/// The commit a [`checkout_step`] moves `HEAD` and the working tree to: the name of `git checkout
/// --no-guess <target> --` ([`checkout_name_step`]), the last argument of `git checkout -b <name>
/// [--track] <start>` and `git reset --keep <target>`, with whether git takes a branch of that
/// name before a tag of it (`git checkout <name>` alone does; a start point and `reset` read it as `rev-parse` does). `None` for a step
/// whose target git picks (a bisect) or that does not move (`checkout -b <name>` alone).
fn moved_to<'a>(args: &[&'a str]) -> Option<(&'a str, bool)> {
    match args {
        ["checkout", "-b", _] => None,
        ["checkout", target] | ["checkout", "--no-guess", target, "--"] => Some((target, true)),
        ["checkout", .., target] if args.len() >= 2 => Some((target, false)),
        ["reset", "--keep", target] => Some((target, false)),
        _ => None,
    }
}

/// A checkout that failed only because its `post-checkout` hook did, after git had switched (git
/// exits with the hook's code): done, said so with the hook's last words, and the follow-up of a
/// checkout still runs ([`is_partly_done`]). Files git could not update are said first, as
/// [`checkout_step`] says them when no hook failed. Any other failure is `error` as it was.
fn post_checkout_failed(
    root: &str,
    error: AppError,
    done: impl FnOnce() -> String,
    whose: &str,
    after: Option<&str>,
) -> AppError {
    let said = git_message(&error);
    if !crate::hooks::checked_out(&said) || !crate::hooks::active_hooks(root).has("post-checkout") {
        return error;
    }
    // What the hook printed comes after git's last line about the checkout (its advice on a
    // detached HEAD included).
    let lines: Vec<&str> = said.lines().collect();
    let hook_from = lines
        .iter()
        .rposition(|line| crate::hooks::checked_out(line))
        .map_or(0, |at| at + 1);
    let tail = crate::hooks::output_tail(&lines[hook_from..].join("\n"), 2);
    // Already there: nothing was switched.
    let what = lines
        .iter()
        .map(|line| line.trim())
        .find(|line| line.starts_with("Already on '"))
        .map(|line| line.trim_end_matches('.').to_string())
        .unwrap_or_else(done);
    // Files left behind (an antivirus or an editor holding them): said as when no hook failed,
    // before what else was not done.
    // From git's lines before the hook ran only: a hook that runs git or npm prints such errors
    // of its own.
    let gits = lines[..hook_from].join("\n");
    let files = files_git_could_not_update(&gits);
    let left = (!files.is_empty()).then(|| {
        let message = not_updated(
            "",
            &files,
            &submodules_git_could_not_update(&gits),
            whose,
            None,
        )
        .to_string();
        // "'a.txt' could not be updated: …", as the words after "but" of a checkout with no hook.
        message
            .split_once(", but ")
            .map_or(message.as_str(), |(_, rest)| rest)
            .to_string()
    });
    let after = match (left, after) {
        (Some(left), Some(after)) => Some(format!("{left} {}", after.trim())),
        (Some(left), None) => Some(left),
        (None, after) => after.map(str::to_string),
    };
    AppError::PartlyDone(post_checkout_failed_message(&what, after.as_deref(), &tail))
}

/// Adds CtrlGit's `sentence` to a message of a checkout done in part: before the words of the
/// `post-checkout` hook when it has them ([`POST_CHECKOUT_HOOK_SAID`]), which come last, else at
/// its end. What CtrlGit did or did not do is then read as its own, never as the hook's.
pub fn add_to_checkout_message(message: &str, sentence: &str) -> String {
    match message.split_once(POST_CHECKOUT_HOOK_SAID) {
        Some((ours, words)) => format!("{ours} {sentence}{POST_CHECKOUT_HOOK_SAID}{words}"),
        None => format!("{message} {sentence}"),
    }
}

/// What a checkout with autostash adds once the changes it put aside are back.
pub const AUTOSTASH_APPLIED: &str = "Your uncommitted changes were stashed and applied again.";

/// What the app adds to a checkout done in part once the submodules followed it.
pub const SUBMODULES_UPDATED: &str = "The submodules were updated.";

/// CtrlGit's words in a checkout done in part, without its news of what was done after it
/// ([`AUTOSTASH_APPLIED`], [`SUBMODULES_UPDATED`]): what is left is something not done.
pub fn without_checkout_news(ours: &str) -> String {
    [SUBMODULES_UPDATED, AUTOSTASH_APPLIED]
        .iter()
        .fold(ours.to_string(), |left, news| left.replace(news, ""))
        .trim()
        .to_string()
}

/// Whether `message` says a checkout was done and only its `post-checkout` hook failed after
/// it: nothing else left undone (files left behind, a branch not reset or not brought up to
/// date, changes kept in the stash, a submodule update that failed). CtrlGit's own words all
/// come before the hook's ([`add_to_checkout_message`]), so the hook's words, whatever they
/// say, never count. What follows a checkout may then run as after one that worked, and the
/// status bar says it as a warning.
pub fn only_post_checkout_hook_failed(message: &str) -> bool {
    let Some((_, rest)) = message.split_once(POST_CHECKOUT_FAILED) else {
        return false;
    };
    let ours = rest
        .trim_start_matches('.')
        .split(POST_CHECKOUT_HOOK_SAID)
        .next()
        .unwrap_or_default();
    without_checkout_news(ours).is_empty()
}

/// "<what>, but the post-checkout hook failed. <after> The hook said: <tail>.": what is
/// CtrlGit's own (what else did not happen, `after`) first, the hook's words last, after
/// [`POST_CHECKOUT_HOOK_SAID`]: the note above the graph and the status bar tell them apart.
pub fn post_checkout_failed_message(what: &str, after: Option<&str>, tail: &[String]) -> String {
    let mut message = format!("{what}{POST_CHECKOUT_FAILED}.");
    if let Some(after) = after {
        message.push(' ');
        message.push_str(after.trim());
    }
    if !tail.is_empty() {
        message.push_str(POST_CHECKOUT_HOOK_SAID);
        message.push_str(tail.join(" ").trim_end_matches('.'));
        message.push('.');
    }
    message
}

/// Runs a `git submodule update` and returns its output. It checks each submodule out as
/// [`checkout_step`] does, and exits 0 when it could not update some files in them: an error
/// that names them and, when git updated one submodule only, that submodule (`git submodule
/// update` prints `Submodule path '<path>': checked out '<commit>'` for each, on stdout; the
/// files are on stderr, which does not say whose they are). `after` is added to the message.
pub(crate) fn submodule_update_step(
    root: &str,
    args: &[&str],
    after: Option<&str>,
) -> AppResult<String> {
    let (stdout, stderr) = crate::git::exec::git_exec_env_with_stderr(root, args, &[])?;
    let files = files_git_could_not_update(&stderr);
    if files.is_empty() {
        return Ok(stdout);
    }
    let mut updated: Vec<&str> = Vec::new();
    for line in stdout.lines() {
        let Some((path, _)) = line
            .trim()
            .strip_prefix("Submodule path '")
            .and_then(|rest| rest.split_once("': "))
        else {
            continue;
        };
        if !updated.contains(&path) {
            updated.push(path);
        }
    }
    Err(match updated.as_slice() {
        [submodule] => left_behind(
            &format!("Checked out submodule '{submodule}'"),
            &files,
            " in it",
            |_| format!("open submodule '{submodule}' and use Discard on"),
            "commit's",
            after,
        ),
        _ => left_behind(
            "Checked out the submodules",
            &files,
            " in one of them",
            |them| format!("open the submodule that lists {them} as changed and use Discard on"),
            "commit's",
            after,
        ),
    })
}

/// What git wrote for a command that failed, without the "Git error: " of [`AppError`]'s text.
pub(crate) fn git_message(error: &AppError) -> String {
    match error {
        AppError::GitError(message) => message.clone(),
        other => other.to_string(),
    }
}

/// What a `git stash push` that failed says when it saved the stash all the same: git could not
/// clean the files (`error`, git's message). The stash has every change; the files may still have
/// some, as git stops at the first one it cannot put back, or goes on past it: which is not known
/// here, and never promised ([`IN_THE_STASH`]). `everything`: the stash was of all the changes,
/// untracked files too, so what is left in the files may be discarded.
pub(crate) fn stash_saved_but_not_cleaned(error: &str, everything: bool) -> AppError {
    let files = files_git_could_not_update(error);
    let what = if files.is_empty() {
        let reason = error
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("git gave no reason");
        format!("the working tree ({reason})")
    } else {
        format!("{} (in use by another program)", named(&files))
    };
    AppError::PartlyDone(format!(
        "{STASH_SAVED}{what}. {IN_THE_STASH}{}",
        if everything { ALL_WAS_SAVED } else { "" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_are_read_from_each_message_git_writes_for_them() {
        // What git 2.56 writes on Linux for a read-only folder, and Git for Windows for a file
        // in use: a file replaced, deleted, created; a folder removed; a write that failed.
        let stderr = "\
warning: unable to unlink 'dir/gone.txt': Permission denied
error: unable to unlink old 'dir/b.txt': Permission denied
error: unable to create file dir/new.txt: Permission denied
error: unable to create file dir/name with: colon.txt: Permission denied
error: unable to write file dir/w.txt
error: failed to remove 'dir/sub'
error: unable to unlink old 'dir/b.txt': Permission denied
Switched to branch 'other'
M\tdir/b.txt
";
        assert_eq!(
            files_git_could_not_update(stderr),
            [
                "dir/gone.txt",
                "dir/b.txt",
                "dir/new.txt",
                "dir/name with: colon.txt",
                "dir/w.txt",
                "dir/sub",
            ]
        );
    }

    #[test]
    fn what_git_could_not_remove_in_its_own_directory_is_no_file_of_the_working_tree() {
        let stderr = "\
warning: unable to unlink '/home/u/repo/.git/objects/pack/tmp_pack_x': Permission denied
warning: unable to unlink '.git/index.lock': Permission denied
error: unable to unlink old 'sub/.git/config': Permission denied
Switched to branch 'other'
";
        assert!(files_git_could_not_update(stderr).is_empty());
        // A recursive checkout names the submodule after the files in it (relative to it),
        // which it left as they were.
        assert_eq!(
            files_git_could_not_update(
                "error: unable to unlink old 'top.txt': Permission denied\nwarning: something else\nerror: unable to unlink old 'dir/b.txt': Permission denied\nerror: Submodule 'libs/s1' could not be updated.\nSwitched to branch 'other'\n"
            ),
            ["top.txt", "libs/s1"]
        );
        // News on stderr is no failure.
        assert!(
            files_git_could_not_update(
                "Switched to branch 'other'\nYour branch is up to date with 'origin/other'.\nwarning: refname 'x' is ambiguous.\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn the_message_names_up_to_three_files_and_counts_the_rest() {
        let files = |n: usize| (1..=n).map(|i| format!("f{i}")).collect::<Vec<_>>();
        let message =
            |n| not_updated("Switched to 'b'", &files(n), &[], "branch's", None).to_string();
        assert_eq!(
            message(1),
            "Switched to 'b', but 'f1' could not be updated: another program may have it open. Close it, then use Discard on that file to bring the branch's version."
        );
        assert!(message(2).starts_with("Switched to 'b', but 'f1' and 'f2' could not be updated: another program may have them open. Close them, then use Discard on those files"));
        assert!(message(3).contains("'f1', 'f2' and 'f3' could not"));
        assert!(message(5).contains("'f1', 'f2', 'f3' and 2 more files could not"));
        assert!(is_partly_done(&format!("Checkout failed: {}", message(2))));
        assert!(is_partly_done(
            &stash_saved_but_not_cleaned(
                "fatal: Could not reset index file to revision 'HEAD'.",
                true
            )
            .to_string()
        ));
        assert!(!is_partly_done(
            "Checkout failed: Git error: pathspec 'x' did not match"
        ));
    }

    /// Review 2026-11-20, phase 6: with `submodule.recurse` the submodule git could not update
    /// is named for what it is, and put back by Discard Submodule Changes, not by Discard.
    #[test]
    fn a_submodule_left_by_a_recursive_checkout_is_said_as_a_submodule() {
        let stderr = "error: unable to unlink old 'dir/b.txt': Permission denied\nerror: Submodule 'libs/s1' could not be updated.\nSwitched to branch 'other'\n";
        let files = files_git_could_not_update(stderr);
        let submodules = submodules_git_could_not_update(stderr);
        assert_eq!(submodules, ["libs/s1"]);
        assert_eq!(
            not_updated("Switched to 'other'", &files, &submodules, "branch's", None).to_string(),
            "Switched to 'other', but submodule 'libs/s1' could not be updated: another program may have a file in it open. Close it, then use Discard Submodule Changes in the submodule's sidebar menu to bring the branch's version."
        );
        let stderr = format!(
            "error: unable to unlink old 'top.txt': Permission denied\nwarning: other\n{stderr}"
        );
        let files = files_git_could_not_update(&stderr);
        let submodules = submodules_git_could_not_update(&stderr);
        assert_eq!(
            not_updated("Switched to 'other'", &files, &submodules, "branch's", None).to_string(),
            "Switched to 'other', but 'top.txt' and submodule 'libs/s1' could not be updated: another program may have them open. Close them, then use Discard on that file and Discard Submodule Changes in the submodule's sidebar menu to bring the branch's version."
        );
        let two = ["libs/s1".to_string(), "libs/s2".to_string()];
        let message = not_updated("Switched to 'other'", &two, &two, "branch's", None).to_string();
        assert!(
            message.contains("but submodules 'libs/s1' and 'libs/s2' could not be updated: another program may have files in them open. Close them, then use Discard Submodule Changes in each submodule's sidebar menu"),
            "{message}"
        );
        assert!(is_partly_done(&message));
    }

    #[test]
    fn a_stash_saved_without_a_file_named_gives_gits_reason() {
        assert_eq!(
            stash_saved_but_not_cleaned(
                "\nfatal: Could not reset index file to revision 'HEAD'.",
                false
            )
            .to_string(),
            "The stash was saved, but git could not clean the working tree (fatal: Could not reset index file to revision 'HEAD'.). What was saved is whole only in the stash (stash@{0}): in the files it may be gone, or there in part. Do not drop the stash before you have applied it."
        );
    }
}
