//! Branches: checkout (with autostash), fast-forward, create, rename, delete, their upstream
//! and the clean-up of the merged and gone ones.

use super::*;

/// Whether the reference `name` exists, read in process when possible:
/// `git show-ref --verify <name>`.
pub(crate) fn reference_exists(root: &str, name: &str) -> bool {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::reference_exists(root, name) {
            Ok(exists) => return exists,
            Err(e) => log::debug!("in-process show-ref of {name} fell back to git: {e}"),
        }
    }
    git_exec(root, &["show-ref", "--verify", name]).is_ok()
}

/// The full name of branch `name` as the menus name branches: `refs/heads/<name>` when there is
/// such a local branch, else `refs/remotes/<name>`; `None` when neither exists. A tag of the
/// same name is not it, although git takes it first (`git rebase b`, `git rev-parse b`: "refname
/// 'b' is ambiguous"). Read in process when possible.
pub(crate) fn branch_ref(root: &str, name: &str) -> Option<String> {
    ["refs/heads/", "refs/remotes/"]
        .into_iter()
        .map(|prefix| format!("{prefix}{name}"))
        .find(|reference| reference_exists(root, reference))
}

/// How to name branch `name` ([`branch_ref`]) to git so that it means the branch: `name` as it
/// is when nothing git takes first has that name too (the hooks and the reflog then read what
/// they read from `git` itself), its full name when a tag or a `refs/<name>` does. A name no
/// branch has is a tag's when there is one, named `refs/tags/<name>` when a `refs/<name>` (the
/// stash's `refs/stash`) has its name too; anything else is passed as it is.
pub(crate) fn branch_revision(root: &str, name: &str) -> String {
    let tag = || format!("refs/tags/{name}");
    match branch_ref(root, name) {
        Some(full)
            if reference_exists(root, &tag())
                || reference_exists(root, &format!("refs/{name}")) =>
        {
            full
        }
        None if reference_exists(root, &tag())
            && reference_exists(root, &format!("refs/{name}")) =>
        {
            tag()
        }
        _ => name.to_string(),
    }
}

/// How an action names to git the revision `rev` the user picked: a branch, else a tag, as
/// [`branch_revision`] names it; git's `b` means a tag `b` before a branch `b`, and `refs/stash`
/// before either. A full name, an id or a revision with `^`, `~`, `:` or `@{` is passed as it
/// is, with no lookup: git reads `b@{1}` through the ref that has a reflog, and `refs/heads/b@{u}`
/// or `refs/heads/stash@{0}` would mean something else (no upstream, the branch `stash`). The menus name in
/// full what they mean otherwise: a tag beside a branch of its name (`refs/tags/b`), a remote
/// branch beside a local branch of its name (`refs/remotes/origin/b`).
pub fn named_revision(root: &str, rev: &str) -> String {
    let plain = !rev.is_empty()
        && !rev.starts_with("refs/")
        && !rev.contains(['^', '~', ':'])
        && !rev.contains("@{")
        && !(matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit()));
    if plain {
        branch_revision(root, rev)
    } else {
        rev.to_string()
    }
}

/// How to name remote branch `name` (`origin/feat`, or in full `refs/remotes/origin/feat`) to
/// git so that it means that remote branch: its short name when nothing git takes first has that
/// name too (the hooks and the reflog then read what they read from `git` itself), its full name
/// when a local branch, a tag or a `refs/<name>` does. git takes a local branch `origin/feat`
/// before the remote branch, with only a warning ("refname 'origin/feat' is ambiguous"), and
/// `git checkout -b feat --track origin/feat` fails. Read in process when possible.
pub(crate) fn remote_branch_revision(root: &str, name: &str) -> String {
    let short = name.strip_prefix("refs/remotes/").unwrap_or(name);
    let shadowed = ["refs/", "refs/tags/", "refs/heads/"]
        .into_iter()
        .any(|prefix| reference_exists(root, &format!("{prefix}{short}")));
    if shadowed {
        format!("refs/remotes/{short}")
    } else {
        short.to_string()
    }
}

/// Checks out `ref_name` and returns the status line to show.
///
/// A remote-tracking branch (`origin/feat`) is checked out as its local branch, as git's
/// `checkout feat` does: created tracking it when missing. An existing local branch is
/// fast-forwarded only when it tracks that remote branch and has no commits of its own; when it
/// has diverged, or tracks another remote, it is left where it is and the line says so.
///
/// A local branch named like a remote branch (`origin/feat`) is what `origin/feat` names, as for
/// git; the remote branch is then named in full, `refs/remotes/origin/feat`, and checked out as
/// its local branch `feat` all the same.
///
/// A checkout git did only in part, HEAD moved but a file it could not replace (in use by
/// another program), is an error that names the files ([`checkout_step`]).
///
/// Refused while a merge, a rebase or another operation is stopped
/// ([`refuse_checkout_during_operation`]).
pub fn checkout(root: &str, ref_name: &str) -> AppResult<String> {
    not_an_option(ref_name, "reference")?;
    refuse_checkout_during_operation(root)?;
    let named_remote = ref_name
        .strip_prefix("refs/remotes/")
        .filter(|_| reference_exists(root, ref_name));
    let is_local_branch =
        named_remote.is_none() && reference_exists(root, &format!("refs/heads/{ref_name}"));
    let is_remote_ref = named_remote.is_some()
        || (!is_local_branch && reference_exists(root, &format!("refs/remotes/{ref_name}")));
    // What the lines say: `origin/feat`, however it was named.
    let ref_name = named_remote.unwrap_or(ref_name);
    // Neither a branch nor a remote branch: a tag, named `refs/tags/<t>` where `refs/<t>` (the
    // stash's `refs/stash`) has its name, which git takes first; a tag beside a local branch of
    // its name comes named in full from the menus, as `git checkout b` takes the branch.
    let named;
    let ref_name = if is_local_branch || is_remote_ref {
        ref_name
    } else {
        named = named_revision(root, ref_name);
        named.as_str()
    };
    fn switched_to(name: &str) -> impl FnOnce() -> String + '_ {
        move || format!("Switched to '{name}'")
    }
    if !is_remote_ref {
        let whose = if is_local_branch {
            "branch's"
        } else {
            "commit's"
        };
        let step = checkout_name_step(root, ref_name, &[], switched_to(ref_name), whose, None)?;
        let done = format!("Checked out '{ref_name}'");
        return Ok(super::and_left(&done, step.left.as_deref()));
    }

    let branch_name = local_name_of_remote_branch(ref_name);
    let local = format!("refs/heads/{branch_name}");
    // The remote branch, not a local branch or a tag of its name, which git would take first.
    let remote = remote_branch_revision(root, ref_name);
    if !reference_exists(root, &local) {
        super::letter_case::refuse_taken_in_another_case(root, "refs/heads/", branch_name, None)?;
        match checkout_step(
            root,
            &["checkout", "-b", branch_name, "--track", &remote],
            &[],
            switched_to(branch_name),
            "branch's",
            None,
        ) {
            Ok(step) => {
                let done = format!("Checked out '{branch_name}' tracking '{ref_name}'");
                return Ok(super::and_left(&done, step.left.as_deref()));
            }
            // Created and checked out: only the files are missing. Refused before git ran: a
            // repository in the way, which the same checkout without `--track` would meet too.
            Err(stop @ (AppError::PartlyDone(_) | AppError::Refused(_))) => return Err(stop),
            // Any other failure would be met again, over the files git had written by then: refused for
            // them, the checkout put them in the user's stash.
            Err(error)
                if !["tracking information", "not tracking:"]
                    .iter()
                    .any(|words| error.to_string().contains(words)) =>
            {
                return Err(error);
            }
            Err(_) => {}
        }
        // A remote-tracking ref whose remote is not configured, or that two remotes write, cannot be
        // tracked.
        // It makes the branch first, or not yet: there now, it is of the try before.
        let args: &[&str] = if reference_exists(root, &local) {
            &["checkout", branch_name]
        } else {
            &["checkout", "-b", branch_name, &remote]
        };
        let step = checkout_step(root, args, &[], switched_to(branch_name), "branch's", None)?;
        let done = format!("Checked out '{branch_name}' from '{ref_name}'");
        return Ok(super::and_left(&done, step.left.as_deref()));
    }

    // Read before the checkout (refs only, the same either side of it): what a checkout done in
    // part says it did not do is then true, only when there was something to bring.
    let counts = git_exec(
        root,
        &[
            "rev-list",
            "--left-right",
            "--count",
            &format!("{local}...{remote}"),
        ],
    )?;
    let mut counts = counts
        .split_whitespace()
        .map(|n| n.parse::<usize>().unwrap_or(0));
    let (ahead, behind) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
    // The upstream too, read only when the branch is behind (as after the checkout before).
    let upstream = if behind > 0 {
        git_exec(
            root,
            &[
                "rev-parse",
                "--symbolic-full-name",
                &format!("{branch_name}@{{upstream}}"),
            ],
        )
        .map(|name| name.trim().to_string())
        .unwrap_or_default()
    } else {
        String::new()
    };
    let tracks_it = upstream == format!("refs/remotes/{ref_name}");
    // Not fast-forwarded over files left behind: the merge would carry them as changes. Said
    // only when a checkout that worked would have fast-forwarded it (behind, not diverged, and
    // tracking that remote branch): else nothing was left undone.
    let not_updated = format!("'{branch_name}' was not brought up to date with '{ref_name}'.");
    let step = checkout_name_step(
        root,
        branch_name,
        &[],
        switched_to(branch_name),
        "branch's",
        (behind > 0 && ahead == 0 && tracks_it).then_some(not_updated.as_str()),
    )?;
    let done = |message: String| Ok(super::and_left(&message, step.left.as_deref()));
    if behind == 0 {
        return done(format!("Checked out '{branch_name}'"));
    }
    if !tracks_it {
        let tracks = match upstream.strip_prefix("refs/remotes/") {
            Some(other) => format!("it tracks '{other}'"),
            None => "it tracks no remote branch".to_string(),
        };
        return done(format!(
            "Checked out '{branch_name}', {behind} commit(s) behind '{ref_name}': {tracks}, so it was not moved"
        ));
    }
    if ahead > 0 {
        return done(format!(
            "Checked out '{branch_name}', which has diverged from '{ref_name}' ({ahead} ahead, {behind} behind): pull to integrate, or reset it to '{ref_name}'"
        ));
    }
    // The fast-forward moves the working tree too: not over a repository it would delete, nor, in
    // a sparse checkout, over a file git does not track.
    let fast_forwarded = super::working_tree_guard::refuse_repositories_a_fast_forward_deletes(
        root, &remote, ref_name,
    )
    .and_then(|()| super::sparse::refuse_a_fast_forward_over_untracked(root, &remote))
    .and_then(|()| {
        let words = ("Fast-forwarded", "fast-forwarded");
        super::hidden_autostash::with_the_changes_back(root, words, &remote, || {
            git_exec(root, &["merge", "--ff-only", &remote])
        })
    });
    match fast_forwarded {
        Ok(_) => done(format!(
            "Checked out '{branch_name}' and fast-forwarded it to '{ref_name}'"
        )),
        Err(e) => done(format!(
            "Checked out '{branch_name}', but could not fast-forward it to '{ref_name}': {e}"
        )),
    }
}

/// Whether [`checkout`] of `ref_name` runs git's autostash, decided as `checkout` decides what
/// it does, with the branches as they are now: a remote branch whose local branch exists,
/// tracks it and is behind it without commits of its own is fast-forwarded with
/// `git merge --ff-only`, which autostashes when `git merge` into that branch would
/// ([`merge_autostashes`]). The release review of 0.30.1, minor 4: decided from the branches
/// the window last read, a local branch that took its upstream in a terminal since was
/// fast-forwarded without the question. The configuration is read first, in process: without
/// the settings no git process runs (with "Git only", two `git config`); with them, the
/// references, the upstream (`git rev-parse`) and the history.
pub fn checkout_autostashes(root: &str, ref_name: &str) -> bool {
    checkout_fast_forwards(root, ref_name).is_some_and(|(local, remote)| {
        merge_autostashes(root, &format!("refs/remotes/{remote}"), Some(&local), true)
    })
}

/// The local branch [`checkout`] of `ref_name` fast-forwards when it is behind, with the remote
/// branch it tracks (`origin/feat`): `git merge` into that branch autostashes, `ref_name` names a
/// remote branch, and its local branch exists and tracks it (else `None`, the rest unread). The
/// configuration first, in process when possible: without the setting no reference is read (the
/// release review of 0.31, minor 3: with "Git only" up to three `git show-ref` ran before it).
fn checkout_fast_forwards(root: &str, ref_name: &str) -> Option<(String, String)> {
    not_an_option(ref_name, "reference").ok()?;
    // A remote branch is named `<remote>/<branch>`: a short name without a `/` is none (named in
    // full it may be, `refs/remotes/git-svn`).
    if !ref_name.starts_with("refs/remotes/") && !ref_name.contains('/') {
        return None;
    }
    let local = local_name_of_remote_branch(ref_name);
    if !merge_autostash_on(root, Some(local)) {
        return None;
    }
    let named_remote = ref_name
        .strip_prefix("refs/remotes/")
        .filter(|_| reference_exists(root, ref_name));
    let is_local_branch =
        named_remote.is_none() && reference_exists(root, &format!("refs/heads/{ref_name}"));
    let is_remote_ref = named_remote.is_some()
        || (!is_local_branch && reference_exists(root, &format!("refs/remotes/{ref_name}")));
    if !is_remote_ref || !reference_exists(root, &format!("refs/heads/{local}")) {
        return None;
    }
    let remote = named_remote.unwrap_or(ref_name);
    let upstream = git_exec(
        root,
        &[
            "rev-parse",
            "--symbolic-full-name",
            &format!("{local}@{{upstream}}"),
        ],
    )
    .ok()?;
    (upstream.trim() == format!("refs/remotes/{remote}"))
        .then(|| (local.to_string(), remote.to_string()))
}

/// The local branch a remote-tracking branch is checked out as: `feat` for `origin/feat` (or
/// `refs/remotes/origin/feat`), as [`checkout`] names it.
pub fn local_name_of_remote_branch(remote_branch: &str) -> &str {
    let remote_branch = remote_branch
        .strip_prefix("refs/remotes/")
        .unwrap_or(remote_branch);
    remote_branch
        .split_once('/')
        .map_or(remote_branch, |(_, branch)| branch)
}

/// "Reset Local to Here" on a remote branch: checks out its local branch and moves it to the
/// remote branch, dropping the commits only the local one has — what is needed after someone
/// rebased or force-pushed the branch the local one tracks.
///
/// `reset --keep`, not `--hard`: uncommitted changes stay, and git refuses when they touch files
/// the reset would change (with autostash they go through a stash, as for a checkout). The reset
/// is a `reset:` entry of the reflog, so Undo puts the dropped commits back.
///
/// `remote_branch` (`origin/feat`, or `refs/remotes/origin/feat`) is the remote branch, also when
/// a local branch has its name ([`remote_branch_revision`]).
pub fn reset_branch_to_remote(root: &str, remote_branch: &str) -> AppResult<String> {
    not_an_option(remote_branch, "remote branch")?;
    let remote_branch = remote_branch
        .strip_prefix("refs/remotes/")
        .unwrap_or(remote_branch);
    if !reference_exists(root, &format!("refs/remotes/{remote_branch}")) {
        return Err(AppError::GitError(format!(
            "'{remote_branch}' is not a remote branch."
        )));
    }
    // The remote branch, not a local branch or a tag of its name, which git would take first.
    let remote = remote_branch_revision(root, remote_branch);
    let branch = local_name_of_remote_branch(remote_branch);
    if !reference_exists(root, &format!("refs/heads/{branch}")) {
        return checkout(root, &format!("refs/remotes/{remote_branch}"));
    }
    super::undo::refuse_during_operation(root, "resetting a branch")?;
    let current = git_exec(root, &["branch", "--show-current"])?;
    let mut left = None;
    if current.trim() != branch {
        // `reset --keep` would keep the files left behind as changes: stop before it.
        let not_reset = format!("'{branch}' was not reset to '{remote_branch}'.");
        left = checkout_name_step(
            root,
            branch,
            &[],
            || format!("Switched to '{branch}'"),
            "branch's",
            Some(&not_reset),
        )?
        .left;
    }
    let dropped = git_exec(root, &["rev-list", "--count", &format!("{remote}..HEAD")])?
        .trim()
        .parse::<usize>()
        .unwrap_or(0);
    // `reset --keep` deletes a repository where the remote branch has a file, as a checkout does.
    if let Err(refused) =
        super::working_tree_guard::refuse_repositories_a_move_deletes(root, &remote, false)
    {
        return Err(if current.trim() == branch {
            refused
        } else {
            AppError::PartlyDone(format!(
                "Checked out '{branch}', but it was not reset to '{remote_branch}': {refused}"
            ))
        });
    }
    // In a sparse checkout it writes over a file git does not track, too, which it refuses elsewhere.
    super::sparse::refuse_to_write_over_untracked(root, &remote)?;
    git_exec(root, &["reset", "--keep", &remote])?;
    let done = if dropped == 0 {
        format!("Reset '{branch}' to '{remote_branch}'")
    } else {
        format!(
            "Reset '{branch}' to '{remote_branch}', dropping {dropped} commit(s) only '{branch}' had (Undo brings them back)"
        )
    };
    Ok(super::and_left(&done, left.as_deref()))
}

/// Fast-forwards the branch checked out to `target`: `git merge --ff-only`.
///
/// `target` is the branch of that name, local, else remote ([`branch_revision`]), as the menus
/// name it: a tag of the same name, which git would take, is not it. A name no branch has (a
/// commit, a tag, `refs/tags/<name>`) is passed as it is.
pub fn fast_forward(root: &str, target: &str) -> AppResult<()> {
    not_an_option(target, "reference")?;
    refuse_during_an_operation(root, "fast-forward")?;
    let target = branch_revision(root, target);
    let words = ("Fast-forwarded", "fast-forwarded");
    super::hidden_autostash::with_the_changes_back(root, words, &target, || {
        git_exec(root, &["merge", "--ff-only", &target]).map(|_| ())
    })
}

/// Fast-forwards local `branch` to `to` (a branch, remote branch or commit, named as
/// [`fast_forward`] takes it) without checking it out. The checked-out branch goes through
/// `merge --ff-only`; any other branch is moved with a fetch from the repository itself, which
/// refuses non-fast-forward updates and branches checked out in another worktree, and goes into
/// no submodule.
pub fn fast_forward_branch(root: &str, branch: &str, to: &str) -> AppResult<()> {
    not_an_option(branch, "branch")?;
    not_an_option(to, "reference")?;
    let current = git_exec(root, &["branch", "--show-current"])?;
    if current.trim() == branch {
        return fast_forward(root, to);
    }
    let target = git_exec(
        root,
        &[
            "rev-parse",
            "--verify",
            &format!("{}^{{commit}}", branch_revision(root, to)),
        ],
    )?;
    let target = target.trim();
    let old = git_exec(
        root,
        &["rev-parse", "--verify", &format!("refs/heads/{branch}")],
    )?;
    if git_exec(root, &["merge-base", "--is-ancestor", old.trim(), target]).is_err() {
        return Err(AppError::GitError(format!(
            "Cannot fast-forward '{branch}' to '{to}': '{branch}' has commits that '{to}' does not contain."
        )));
    }
    // `--no-recurse-submodules`: with `submodule.recurse` or `fetch.recurseSubmodules` set, git
    // also fetches every submodule from its remote, over the network, and fails when one does
    // not answer, after the branch has moved.
    git_exec(
        root,
        &[
            "fetch",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            ".",
            &format!("{target}:refs/heads/{branch}"),
        ],
    )?;
    Ok(())
}

/// Makes branch `name` at `at`, and with `checkout_after` checks it out: refused then while an
/// operation is stopped ([`refuse_checkout_during_operation`]), as [`checkout`] is. Returns what
/// that checkout left on no branch, to say ([`super::CommitsLeft::said`]).
pub fn create_branch(
    root: &str,
    name: &str,
    at: &str,
    checkout_after: bool,
) -> AppResult<Option<String>> {
    not_an_option(name, "branch name")?;
    not_an_option(at, "revision")?;
    if checkout_after {
        refuse_checkout_during_operation(root)?;
    }
    super::letter_case::refuse_taken_in_another_case(root, "refs/heads/", name, None)?;
    // `git branch new b` takes a tag `b` before the branch `b` the menu meant.
    let at = &named_revision(root, at);
    if checkout_after {
        let step = checkout_step(
            root,
            &["checkout", "-b", name, at],
            &[],
            || format!("Created '{name}' and switched to it"),
            "branch's",
            None,
        )?;
        return Ok(step.left);
    }
    git_exec(root, &["branch", name, at])?;
    Ok(None)
}

/// Whether git refused to switch branches, or to `reset --keep`, because uncommitted changes,
/// or untracked files, would be overwritten. Messages are in English
/// (`git::exec::english_messages`).
pub fn is_checkout_blocked_by_changes(error: &str) -> bool {
    error.contains("would be overwritten by checkout")
        || error.contains("not uptodate. Cannot merge")
}

/// What the message of a checkout's autostash starts with.
const CHECKOUT_AUTOSTASH: &str = "CtrlGit autostash before checking out ";

/// Whether `message`, as a stash is listed ("On main: …"), is a checkout's autostash
/// ([`checkout_with_autostash`]).
pub fn is_checkout_autostash(message: &str) -> bool {
    message
        .split_once(": ")
        .map_or(message, |(_, message)| message)
        .starts_with(CHECKOUT_AUTOSTASH)
}

/// Runs `checkout`, a step that switches to `target`, and when git refuses because uncommitted
/// changes would be overwritten stashes them (untracked files too), runs the step again and
/// applies them back on the branch it switched to, the staged ones staged. A step that still
/// fails gets the changes back where they were.
///
/// Returns the step's result and, when the changes went through a stash, what happened to
/// them for the status line: applying them can conflict with the new branch, and then they are
/// left with conflict markers and kept in the stash too, as `git stash pop` leaves them.
pub fn checkout_with_autostash<T>(
    root: &str,
    target: &str,
    checkout: impl Fn() -> AppResult<T>,
) -> AppResult<(T, Option<String>)> {
    not_an_option(target, "reference")?;
    let refused = match checkout() {
        Ok(done) => return Ok((done, None)),
        Err(error) if is_checkout_blocked_by_changes(&error.to_string()) => error,
        Err(error) => return Err(error),
    };
    // `for-each-ref`, not `rev-parse --verify`: no stash yet is an empty answer, not a failed
    // command in the Git Console.
    let stash_tip = || {
        git_exec(
            root,
            &["for-each-ref", "--format=%(objectname)", "refs/stash"],
        )
        .ok()
    };
    let tip = || stash_tip().map(|tip| tip.trim().to_string());
    let before = tip();
    let message = format!("{CHECKOUT_AUTOSTASH}'{target}'");
    // The stash git made, by its commit, once it is made: what is popped and named, never
    // another with the same message (code review 2026-11-25, A8).
    let made = || tip().filter(|now| !now.is_empty() && Some(now) != before.as_ref());
    // What the stash would destroy without saving it (a broken or bare repository in an
    // untracked folder, a file marked Assume Unchanged with local changes): the autostash does
    // not run, and the checkout's refusal stands, with why (code review 2026-11-26, C5).
    if let Some(why) = super::working_tree_guard::autostash_refusal(root)? {
        return Err(AppError::Refused(format!("{refused}\n{why}")));
    }
    // A file marked Skip Worktree among those git's refusal names: the stash does not take its
    // change, so git would refuse again after it, and putting the rest back could fail (the
    // invariant generator's class 5). Refused before the stash, saying how to go on.
    if let Some(why) = skip_worktree_in_the_refusal(root, &refused.to_string(), target)? {
        return Err(AppError::Refused(format!("{refused}\n{why}")));
    }
    let permissions = super::permissions::Permissions::of_the_changes(root);
    if let Err(e) = super::working_tree_guard::autostash_push(root, &message) {
        // Saved, but the files could not be cleaned: the changes are in both places, and
        // applying the stash now would collide with them.
        if let Some(id) = made() {
            return Err(AppError::PartlyDone(format!(
                "{} It is the stash {}; '{target}' was not checked out.",
                stash_saved_but_not_cleaned(&git_message(&e), true),
                AutostashName::of(root, &message, &id)
            )));
        }
        return Err(AppError::General(format!(
            "{refused}\nStashing the changes failed: {e}"
        )));
    }
    let Some(id) = made() else {
        // Nothing was stashed: popping now would apply a stash of the user's.
        return Err(refused);
    };
    // Named only when a message needs it: the short id may cost a git process.
    let named = || AutostashName::of(root, &message, &id);
    // Gone from the list before it could be applied (a hook dropped it): said as it is, never
    // "kept in the stash".
    let gone = || {
        format!(
            "your uncommitted changes were stashed as {}, which is no longer in the list of stashes: nothing was applied from it",
            named()
        )
    };
    // Applies them on the branch checked out (`after` true), or back where they were: `None`
    // when it did, else what became of them.
    let not_applied_again = |after: bool| {
        let popped = pop_autostash_of(root, &id);
        // Only of the files that came back.
        if matches!(popped, Ok(_) | Err(PopFailed::Conflicts)) {
            permissions.put_back();
        }
        let e = popped.err()?;
        Some(match e {
            PopFailed::Gone => gone(),
            PopFailed::Conflicts => format!(
                "your uncommitted changes conflict with {}: resolve the conflicts (they are also kept in the stash {})",
                if after { "it" } else { "the files" },
                named()
            ),
            // The changes to tracked files are back (code review 2026-11-26, M4).
            PopFailed::UntrackedKept(e) => format!(
                "your uncommitted changes to tracked files were applied again, but not your untracked files, which are kept in the stash {}: {e}",
                named()
            ),
            PopFailed::NotApplied(e) if after => format!(
                "your uncommitted changes could not be applied again and are kept in the stash {}: {e}",
                named()
            ),
            PopFailed::NotApplied(e) => format!(
                "your uncommitted changes are kept in the stash {}: {e}",
                named()
            ),
        })
    };
    match checkout() {
        Ok(done) => Ok((
            done,
            Some(not_applied_again(true).unwrap_or_else(|| {
                "your uncommitted changes were stashed and applied again".to_string()
            })),
        )),
        // Switched, with files left behind: the changes come back as after a checkout.
        Err(AppError::PartlyDone(left)) => {
            let note = match not_applied_again(true) {
                None => super::AUTOSTASH_APPLIED.to_string(),
                Some(note) => upper_first(&note),
            };
            // Before a post-checkout hook's words, if any: CtrlGit's own, never the hook's.
            Err(AppError::PartlyDone(super::add_to_checkout_message(
                &left, &note,
            )))
        }
        // Not checked out, and the changes could not all come back: what the stash took is out
        // of the working tree, so it is done in part, never an error that changed nothing (the
        // invariant generator's class 5).
        Err(error) => Err(match not_applied_again(false) {
            None => error,
            Some(note) => AppError::PartlyDone(format!("{error}\n{}", upper_first(&note))),
        }),
    }
}

/// Why the autostash cannot help when git's refusal of the checkout (`said`) names files marked
/// *Skip Worktree*, or would name after the stash ([`marked_changes_the_target_changes`]): `git
/// stash` leaves their changes where they are, so git would refuse again after the stash. `None`
/// when there is none. One `git ls-files -v` of the files it names (every list of it; none when
/// it names no file), which git reads as it reads them for the checkout (in a sparse checkout, a
/// file on disk outside the patterns is no longer marked).
fn skip_worktree_in_the_refusal(root: &str, said: &str, target: &str) -> AppResult<Option<String>> {
    const LIST: &str = "would be overwritten by checkout:\n";
    // `git checkout`'s lists, one tab-led path a line; `git reset --keep`'s (*Reset Local to
    // Here*) one line a file: "error: Entry '<path>' not uptodate. Cannot merge.".
    let mut named: Vec<String> = said
        .match_indices(LIST)
        .flat_map(|(at, _)| {
            said[at + LIST.len()..]
                .lines()
                .map_while(|line| line.strip_prefix('\t'))
                .map(str::to_string)
        })
        .collect();
    let entries: Vec<String> = said
        .lines()
        .filter_map(|line| {
            line.split_once("Entry '")
                .and_then(|(_, rest)| rest.strip_suffix("' not uptodate. Cannot merge."))
                .map(str::to_string)
        })
        .collect();
    // git names one kind of refusal only (`git reset --keep` the first file it stops at, a
    // checkout the untracked files in the way before the changed ones): the other marked files
    // with local changes that `target` changes would refuse it after the stash all the same.
    named.extend(marked_changes_the_target_changes(root, target));
    named.extend(entries);
    if named.is_empty() {
        return Ok(None);
    }
    // A file git names that the look above found too goes to `ls-files` once.
    named.sort();
    named.dedup();
    let mut marked = Vec::new();
    for batch in super::index::command_line_batches(&super::index::literal_pathspecs(&named)) {
        let mut args = vec!["ls-files", "-v", "-z", "--"];
        args.extend(batch.iter().map(String::as_str));
        for entry in git_exec(root, &args)?.split('\0') {
            if let Some(path) = entry
                .strip_prefix("S ")
                .or_else(|| entry.strip_prefix("s "))
            {
                marked.push(path.to_string());
            }
        }
    }
    if marked.is_empty() {
        return Ok(None);
    }
    marked.sort();
    marked.dedup();
    let names: Vec<&String> = marked.iter().collect();
    let (is, it, has) = if names.len() == 1 {
        ("is", "it", "has")
    } else {
        ("are", "them", "have")
    };
    Ok(Some(format!(
        "{} {is} marked Skip Worktree and {has} local changes that '{target}' changes: the \
         stash does not take such a change, so git would refuse the checkout again after it. \
         Turn Skip Worktree off for {it} (Locally Ignored Files), then check out again; or \
         commit or stash your changes yourself.",
        super::working_tree_guard::quoted_names(&names)
    )))
}

/// The files of the index marked *Skip Worktree* whose content on disk is not the index's and
/// that `target` changes against `HEAD`, for a refusal of git, which may not name them (`git
/// reset --keep` names only the first file it stops at, a checkout only the untracked files in
/// the way when there are some). Read only on that refusal: one `git ls-files -v` of the index, and with
/// marked files one `git diff --name-only` of the two commits, one `git ls-files -s` and one `git
/// hash-object` of the marked files it changes that are on disk. A read that fails names nothing.
fn marked_changes_the_target_changes(root: &str, target: &str) -> Vec<String> {
    let Ok(listed) = git_exec(root, &["ls-files", "-v", "-z"]) else {
        return Vec::new();
    };
    let marked: std::collections::HashSet<&str> = listed
        .split('\0')
        .filter_map(|entry| {
            entry
                .strip_prefix("S ")
                .or_else(|| entry.strip_prefix("s "))
        })
        .collect();
    if marked.is_empty() {
        return Vec::new();
    }
    // The whole diff of the two commits, met with the marked files here: a sparse checkout
    // marks every file outside its cone, and one `git diff` per batch of their names started
    // hundreds of processes (review of the 0.34, I11).
    let Ok(out) = git_exec(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "HEAD",
            target,
            // A branch named as a folder (`docs`) is a revision here, never a path.
            "--",
        ],
    ) else {
        return Vec::new();
    };
    let changed: Vec<String> = out
        .split('\0')
        .filter(|path| !path.is_empty() && marked.contains(path))
        .map(str::to_string)
        .collect();
    let on_disk: Vec<String> = changed
        .into_iter()
        .filter(|path| {
            std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.is_file())
        })
        .collect();
    let mut differ = Vec::new();
    for batch in super::index::command_line_batches(&on_disk) {
        let literal = super::index::literal_pathspecs(batch);
        let mut staged = vec!["ls-files", "-s", "-z", "--"];
        staged.extend(literal.iter().map(String::as_str));
        let mut hashed = vec!["hash-object", "--"];
        hashed.extend(batch.iter().map(String::as_str));
        let (Ok(staged), Ok(hashed)) = (git_exec(root, &staged), git_exec(root, &hashed)) else {
            return Vec::new();
        };
        // `<mode> <id> <stage>\t<path>`, in the order of the index (sorted, as `batch` is).
        let index: std::collections::HashMap<&str, &str> = staged
            .split('\0')
            .filter_map(|entry| {
                let (meta, path) = entry.split_once('\t')?;
                Some((path, meta.split(' ').nth(1)?))
            })
            .collect();
        for (path, id) in batch.iter().zip(hashed.lines()) {
            if index
                .get(path.as_str())
                .is_some_and(|ours| *ours != id.trim())
            {
                differ.push(path.clone());
            }
        }
    }
    differ
}

/// What [`pop_autostash_of`] says when the stash is no longer in the list.
const AUTOSTASH_GONE: &str = "it is no longer in the list of stashes";

/// Why an autostash [`pop_autostash_of`] popped is still in the list, or not there to pop.
enum PopFailed {
    /// No longer in the list of stashes.
    Gone,
    /// Applied, with files left in conflict.
    Conflicts,
    /// The changes to tracked files applied, the untracked files not (git's words).
    UntrackedKept(String),
    /// Nothing applied (git's words).
    NotApplied(String),
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// [`pop_autostash`] of the stash whose commit is `id`, wherever it is in the list: a stash
/// made meanwhile (a `post-checkout` hook's) is never taken for it. One `git stash list`
/// (the price of never popping another: the stash on top is not known to be it).
fn pop_autostash_of(root: &str, id: &str) -> Result<(), PopFailed> {
    let (at, untracked) = listed_stash(root, id)
        .map_err(|e| PopFailed::NotApplied(e.to_string()))?
        .ok_or(PopFailed::Gone)?;
    pop_listed_autostash(root, id, at, untracked)
}

/// Where the stash whose commit is `id` is in the list (`stash@{<n>}`), and whether it holds
/// untracked files (its third parent). `None` when it is not there.
fn listed_stash(root: &str, id: &str) -> AppResult<Option<(usize, bool)>> {
    Ok(git_exec(root, &["stash", "list", "--format=%H %P"])?
        .lines()
        .enumerate()
        .find_map(|(at, line)| {
            let mut ids = line.split_whitespace();
            (ids.next()? == id).then(|| (at, ids.count() >= 3))
        }))
}

/// Pops the stash `id` listed at `stash@{at}` and says what became of it. git applies the
/// changes to tracked files, then stops on an untracked file that is there now ("could not
/// restore untracked files from stash"), and says the same after a merge it refused (and
/// before it, in older git): what the stash's tracked files hold after it says which (code
/// review 2026-11-26, M4, [`tracked_changes_applied`]). Only for a stash that holds untracked
/// files, two git commands more before the pop, on the stash's files alone: the files it
/// changed (two trees compared) and which of them were already changed.
fn pop_listed_autostash(root: &str, id: &str, at: usize, untracked: bool) -> Result<(), PopFailed> {
    let stashed = untracked
        .then(|| stash_tracked_paths(root, id))
        .flatten()
        .unwrap_or_default();
    let before = changed_among(root, &stashed).unwrap_or_default();
    match pop_autostash(root, &format!("stash@{{{at}}}")) {
        Ok(()) => Ok(()),
        Err(_) if has_unmerged_files(root) => Err(PopFailed::Conflicts),
        Err(e)
            if untracked
                && e.contains("could not restore untracked files")
                && tracked_changes_applied(root, id, &stashed, &before) =>
        {
            // git had put them back before, with an earlier pop: with nothing of the stash missing in the
            // files, and its index put back too, git would have dropped it.
            if !e.contains("Index was not unstashed")
                && every_change_is_in_the_files(root, id, &stashed)
                // Where it is now: one made meanwhile is never dropped for it.
                && let Ok(Some((at, _))) = listed_stash(root, id)
                && git_exec(root, &["stash", "drop", &format!("stash@{{{at}}}")]).is_ok()
            {
                return Ok(());
            }
            Err(PopFailed::UntrackedKept(e))
        }
        Err(e) => Err(PopFailed::NotApplied(e)),
    }
}

/// An autostash of git's (`id`, no untracked file in it) git had applied over `HEAD` and not yet dropped:
/// when the files are what applying it makes, to the last byte, and nothing else is changed, the index is
/// left as git leaves it (only new files staged) and the stash goes. Whether it was so.
pub(super) fn already_in_the_files(root: &str, id: &str) -> bool {
    let Some(stashed) =
        stash_tracked_paths(root, id).filter(|paths| !paths.is_empty() && fit_as_pathspecs(paths))
    else {
        return false;
    };
    // Applied over other commits, a file is the merge of the two (git 2.40; before it, the stash's).
    let base = format!("--merge-base={id}^1");
    let made = git_exec(root, &["merge-tree", "--write-tree", &base, "HEAD", id])
        .map(|tree| tree.trim().to_string())
        .unwrap_or_else(|_| id.to_string());
    let literal = [("GIT_LITERAL_PATHSPECS", "1")];
    let of_these = |args: &[&str]| {
        let mut args = args.to_vec();
        args.push("--");
        args.extend(stashed.iter().map(String::as_str));
        git_exec_env(root, &args, &literal)
    };
    if of_these(&["diff", "--quiet", "--no-ext-diff", &made]).is_err() {
        return false;
    }
    let changed = |how: &[&str]| -> Option<Vec<String>> {
        let args = [
            &[
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=all",
            ][..],
            how,
            &["--"],
        ];
        Some(super::index::nul_separated(
            &git_exec(root, &args.concat()).ok()?,
        ))
    };
    let (Some(in_the_files), Some(staged), Some(new)) = (
        changed(&["HEAD"]),
        changed(&["--cached", "HEAD"]),
        changed(&["--cached", "--diff-filter=A", "HEAD"]),
    ) else {
        return false;
    };
    if !in_the_files
        .iter()
        .chain(&staged)
        .all(|path| stashed.contains(path))
    {
        return false;
    }
    let unstage: Vec<&str> = staged
        .iter()
        .filter(|path| !new.contains(path))
        .map(String::as_str)
        .collect();
    // Staged as the user had staged them: git never took them out, and nothing is to be put right.
    let index = format!("{id}^2");
    let as_it_was = of_these(&["diff", "--cached", "--quiet", "--no-ext-diff", &index]).is_ok();
    if !unstage.is_empty() && !as_it_was {
        // By git, for a moment, as it applied them: anything else the user staged since.
        let by_git = [
            &["diff", "--cached", "--quiet", "--no-ext-diff", &made, "--"][..],
            &unstage,
        ];
        if git_exec_env(root, &by_git.concat(), &literal).is_err() {
            return false;
        }
        let mut args = vec!["reset", "-q", "HEAD", "--"];
        args.extend(unstage);
        if git_exec_env(root, &args, &literal).is_err() {
            return false;
        }
    }
    matches!(listed_stash(root, id), Ok(Some((at, _)))
        if git_exec(root, &["stash", "drop", &format!("stash@{{{at}}}")]).is_ok())
}

/// Whether the files are the stash `id`'s to the last byte and mode: the tracked ones it changed (`stashed`)
/// and its untracked ones. No when it cannot be told: the stash may be the only copy.
fn every_change_is_in_the_files(root: &str, id: &str, stashed: &[String]) -> bool {
    if stashed.is_empty() || !fit_as_pathspecs(stashed) {
        return false;
    }
    let mut args = vec!["diff", "--quiet", "--no-ext-diff", id, "--"];
    args.extend(stashed.iter().map(String::as_str));
    if git_exec_env(root, &args, &[("GIT_LITERAL_PATHSPECS", "1")]).is_err() {
        return false;
    }
    let untracked = format!("{id}^3");
    let Ok(listed) = git_exec(root, &["ls-tree", "-r", "-z", &untracked]) else {
        return false;
    };
    let mut files = Vec::new();
    for entry in super::index::nul_separated(&listed) {
        // `100755 blob <id>\t<path>`; git reads the names a line at a time.
        let Some((of, path)) = entry.split_once('\t') else {
            return false;
        };
        let there = std::fs::symlink_metadata(Path::new(root).join(path));
        let Some(there) = there.ok().filter(|there| there.is_file()) else {
            return false;
        };
        #[cfg(unix)]
        let executable = {
            use std::os::unix::fs::PermissionsExt;
            there.permissions().mode() & 0o100 != 0
        };
        #[cfg(not(unix))]
        let executable = {
            let _ = there;
            of.starts_with("100755")
        };
        let as_saved = match of.split(' ').next() {
            Some("100755") => executable,
            Some("100644") => !executable,
            _ => false,
        };
        if !as_saved || path.contains(['\n', '\r', '\u{FFFD}']) {
            return false;
        }
        files.push(path.to_string());
    }
    super::index::same_as_in_commit(root, &untracked, &files)
        .is_ok_and(|same| same.len() == files.len())
}

fn has_unmerged_files(root: &str) -> bool {
    git_exec(root, &["ls-files", "--unmerged"]).is_ok_and(|out| !out.trim().is_empty())
}

/// The tracked files the stash `id` changed (its working tree against its base: two trees, no
/// file read), as git writes their names. `None` when git cannot tell.
fn stash_tracked_paths(root: &str, id: &str) -> Option<Vec<String>> {
    let out = git_exec(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            &format!("{id}^1"),
            id,
        ],
    )
    .ok()?;
    Some(
        out.split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// Past this length of names (each counted with its separator and quotes), [`changed_among`]
/// reads every tracked file rather than pass them on a command line (Windows caps it near
/// 32 000 characters).
const PATHSPEC_CHARS: usize = 16_000;

/// Whether `paths` fit on a command line ([`PATHSPEC_CHARS`]) and can be named to git as they
/// are: a name git wrote in bytes that are not UTF-8 came back with U+FFFD, and matches nothing.
fn fit_as_pathspecs(paths: &[String]) -> bool {
    paths.iter().map(|path| path.len() + 3).sum::<usize>() <= PATHSPEC_CHARS
        && !paths.iter().any(|path| path.contains('\u{FFFD}'))
}

/// Which of `paths` differ from HEAD in the working tree (staged or not, deleted too), the
/// work inside a submodule aside. Only those files are read, unless their names are too long
/// for a command line. Empty for no paths; `None` when git cannot tell (no commit yet).
fn changed_among(root: &str, paths: &[String]) -> Option<std::collections::HashSet<String>> {
    if paths.is_empty() {
        return Some(std::collections::HashSet::new());
    }
    let mut args = vec![
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--ignore-submodules=dirty",
        "HEAD",
        "--",
    ];
    let listed = fit_as_pathspecs(paths);
    if listed {
        args.extend(paths.iter().map(String::as_str));
    }
    // The names as they are: a `*` or `:(…)` in one is no pattern.
    let out = git_exec_env(root, &args, &[("GIT_LITERAL_PATHSPECS", "1")]).ok()?;
    let wanted: std::collections::HashSet<&str> = paths.iter().map(String::as_str).collect();
    Some(
        out.split('\0')
            .filter(|path| !path.is_empty() && wanted.contains(path))
            .map(str::to_string)
            .collect(),
    )
}

/// An autostash as CtrlGit names it: the message it was saved with and the short id of its
/// commit, as git names its own ("Created autostash: 1a2b3c4"). The id tells it from another
/// stash with the same message (an older one left in the list, a second autostash made by
/// *Finish Checking Out*), and finds it again ([`autostash_id`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutostashName {
    /// "CtrlGit autostash before checking out '…'".
    pub message: String,
    /// The short id of its commit (`core.abbrev`).
    pub id: String,
}

impl AutostashName {
    /// The name of the stash `id` (a full commit id) saved as `message`.
    fn of(root: &str, message: &str, id: &str) -> Self {
        let id =
            super::operation::short_hash(root, id).unwrap_or_else(|| id.chars().take(12).collect());
        Self {
            message: message.to_string(),
            id,
        }
    }

    /// The autostash a message of CtrlGit's names: "… kept in the stash '<message>' (<id>)…",
    /// or "It is the stash '<message>' (<id>)". The message ends where `' (` starts: it holds
    /// a branch or commit name, never a space.
    pub fn named_in(text: &str) -> Option<Self> {
        const NAMES: [&str; 2] = ["kept in the stash '", "It is the stash '"];
        let start = NAMES
            .iter()
            .filter_map(|name| text.find(name).map(|at| at + name.len()))
            .min()?;
        let rest = &text[start..];
        let end = rest.find("' (")?;
        let after = &rest[end + 3..];
        let close = after.find(')')?;
        let id = &after[..close];
        (id.len() >= 4 && id.chars().all(|c| c.is_ascii_hexdigit())).then(|| Self {
            message: rest[..end].to_string(),
            id: id.to_string(),
        })
    }
}

impl std::fmt::Display for AutostashName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "'{}' ({})", self.message, self.id)
    }
}

/// `git stash pop --index <stash>`, or without `--index` when the staged changes cannot be
/// staged again (git then applies nothing and says so).
/// A conflict is remembered for *Undo Stash Apply* ([`super::applying_stash`]).
fn pop_autostash(root: &str, stash: &str) -> Result<(), String> {
    match super::applying_stash(root, stash, || {
        git_exec(root, &["stash", "pop", "--index", stash])
    }) {
        Ok(()) => Ok(()),
        Err(e) if e.to_string().contains("Try without --index") => {
            super::applying_stash(root, stash, || git_exec(root, &["stash", "pop", stash]))
                .map_err(|e| e.to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// The full commit id of the autostash `name` names (what a cancelled checkout with autostash
/// said, [`AutostashName`]): the stash whose commit starts with its id and whose message is its
/// message. `None` when it is no longer in the list (applied, or dropped by hand): never
/// another stash with the same message. One `git stash list`.
pub fn autostash_id(root: &str, name: &AutostashName) -> AppResult<Option<String>> {
    // `On <branch>: <message>`, or `On (no branch): <message>`.
    let suffix = format!(": {}", name.message);
    let short = name.id.to_ascii_lowercase();
    Ok(git_exec(root, &["stash", "list", "--format=%H%x00%gs"])?
        .lines()
        .filter_map(|line| line.split_once('\0'))
        .find(|(id, subject)| id.starts_with(&short) && subject.ends_with(&suffix))
        .map(|(id, _)| id.to_string()))
}

/// Whether a pop of the stash `id` that failed applied its changes to tracked files
/// (`stashed`): a file it changed was not changed before the pop (`before`, [`changed_among`])
/// and is now, or every one of them is as in the stash (the branch already had the same
/// change). Not only the latter: on a branch that changed the same file, git merges the two,
/// and the file differs from the stash's while it holds the user's change (M4). `false` for a
/// stash of untracked files only. One or two git commands, only after a pop that failed.
fn tracked_changes_applied(
    root: &str,
    id: &str,
    stashed: &[String],
    before: &std::collections::HashSet<String>,
) -> bool {
    if stashed.is_empty() {
        return false;
    }
    let Some(now) = changed_among(root, stashed) else {
        return false;
    };
    if stashed
        .iter()
        .any(|path| now.contains(path) && !before.contains(path))
    {
        return true;
    }
    // Each file as in the stash's tree: nothing listed against it.
    let mut args = vec![
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--ignore-submodules=dirty",
        id,
        "--",
    ];
    args.extend(stashed.iter().map(String::as_str));
    fit_as_pathspecs(stashed)
        && git_exec_env(root, &args, &[("GIT_LITERAL_PATHSPECS", "1")])
            .is_ok_and(|differ| differ.trim_matches('\0').is_empty())
}

/// What became of an autostash [`pop_autostash_id`] applied again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutostashPopped {
    /// Applied and dropped.
    Applied,
    /// Applied with conflicts to resolve: kept in the stash too, as `git stash pop` keeps it.
    Conflicts,
    /// The changes to tracked files applied, the untracked files not (one with the same name
    /// is there now): kept in the stash, with git's reason.
    UntrackedKept(String),
    /// Not applied (git refused: a file in the way, files still in conflict), or no longer in
    /// the list: kept, or gone, with the reason.
    NotApplied(String),
}

/// Pops the stash whose commit is `id` ([`autostash_id`]) as a checkout with autostash pops its
/// own (`--index` when it can), wherever it is in the list now: another stash made since does
/// not move it out of reach, and one with the same message is never taken for it. A conflict
/// is remembered for *Undo Stash Apply*.
pub fn pop_autostash_id(root: &str, id: &str) -> AppResult<AutostashPopped> {
    let Some((at, untracked)) = listed_stash(root, id)? else {
        return Ok(AutostashPopped::NotApplied(AUTOSTASH_GONE.to_string()));
    };
    // Files already in conflict (another autostash's pop, in Finish): git would refuse ("needs
    // merge") and the conflicts there are not this stash's (code review 2026-11-25, counter-review).
    if has_unmerged_files(root) {
        return Ok(AutostashPopped::NotApplied(
            "files are in conflict: resolve them, then apply the stash".to_string(),
        ));
    }
    Ok(match pop_listed_autostash(root, id, at, untracked) {
        Ok(()) => AutostashPopped::Applied,
        Err(PopFailed::Conflicts) => AutostashPopped::Conflicts,
        Err(PopFailed::UntrackedKept(e)) => AutostashPopped::UntrackedKept(e),
        Err(PopFailed::Gone) => AutostashPopped::NotApplied(AUTOSTASH_GONE.to_string()),
        Err(PopFailed::NotApplied(e)) => AutostashPopped::NotApplied(e),
    })
}

/// Deletes the local branch `name` (`git branch -d`, `-D` with `force`) and says where it was, as git
/// does, and the branch that alone has its commits when the one checked out does not: git warns of it
/// ("merged to 'refs/remotes/origin/feat', but not yet merged to HEAD"), and a fetch that prunes takes
/// that one too.
///
/// With no branch checked out git takes `HEAD` for a name of its commits, and the next checkout leaves
/// them: without `force` it is refused as git refuses one not merged, unless another branch, remote branch
/// or tag has them.
pub fn delete_branch(root: &str, name: &str, force: bool) -> AppResult<String> {
    not_an_option(name, "branch name")?;
    if !force && only_head_has_them(root, &[name.to_string()])?.contains(name) {
        return Err(AppError::GitError(format!(
            "the branch '{name}' is not fully merged: only the commit checked out, on no branch, has its \
             commits"
        )));
    }
    let flag = if force { "-D" } else { "-d" };
    let args = ["branch", flag, name];
    let (stdout, stderr) = crate::git::exec::git_exec_env_with_stderr(root, &args, &[])?;
    let mut said = format!("Deleted branch '{name}'");
    if let Some(was) = was_at(&stdout) {
        said.push_str(&format!(" (it was at {was})"));
    }
    let only_in = stderr
        .split_once("that has been merged to")
        .and_then(|(_, rest)| rest.split_once('\''))
        .and_then(|(_, rest)| rest.split_once("', but not yet merged to HEAD"))
        .map(|(other, _)| other);
    if let Some(other) = only_in {
        let other = other
            .strip_prefix("refs/remotes/")
            .or_else(|| other.strip_prefix("refs/heads/"))
            .unwrap_or(other);
        said.push_str(&format!(
            ": '{other}' has its commits, the branch checked out does not"
        ));
    }
    Ok(said)
}

/// The id in git's "Deleted branch feat (was 1a2b3c4)." or "Deleted tag 'v1' (was 1a2b3c4)".
pub(super) fn was_at(stdout: &str) -> Option<&str> {
    let (_, rest) = stdout.rsplit_once(" (was ")?;
    rest.split(')').next()
}

/// Those of the local branches `names` whose commits only a `HEAD` on no branch has beside them: none with
/// a branch checked out. A file read, and one git with no branch checked out.
fn only_head_has_them(
    root: &str,
    names: &[String],
) -> AppResult<std::collections::HashSet<String>> {
    let detached = match crate::git::gitdir::resolve_git_dirs(Path::new(root)) {
        Some(dirs) => super::left_behind::detached_at(&dirs.git_dir)?.is_some(),
        None => false,
    };
    if !detached || names.is_empty() {
        return Ok(Default::default());
    }
    let full: Vec<String> = names.iter().map(|n| format!("refs/heads/{n}")).collect();
    let mut alone = std::collections::HashSet::new();
    for (full, some) in full.chunks(100).zip(names.chunks(100)) {
        // All those asked about go: one does not keep another.
        let left = super::commits_only_in(root, full)?;
        if left.is_empty() {
            continue;
        }
        let ids: std::collections::HashSet<&str> =
            left.commits.iter().map(|(id, _)| id.as_str()).collect();
        let mut args = vec!["for-each-ref", "--format=%(objectname) %(refname)"];
        args.extend(full.iter().map(String::as_str));
        for line in git_exec(root, &args)?.lines() {
            if let Some((id, refname)) = line.split_once(' ')
                && ids.contains(id)
                && let Some(name) = some.iter().find(|n| refname == format!("refs/heads/{n}"))
            {
                alone.insert(name.clone());
            }
        }
    }
    Ok(alone)
}

/// What deleting a branch would leave of its commits ([`commits_of_a_branch`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchCommits {
    /// Its tip, in full: what a branch made again starts from.
    pub tip: String,
    /// How many of its commits no other branch, tag or remote branch has: nothing names them once
    /// the branch is gone (a detached `HEAD` holds them until the next checkout), and git deletes
    /// them when it cleans up.
    pub alone: usize,
    /// With none of those, a branch or a remote branch (`main`, `origin/main`) that has them all,
    /// when one does. Tags are not looked in: a tag with them is said as "other branches or tags".
    pub also_in: Option<String>,
}

/// Where the commits of local branch `name` are besides it, for the question of a forced
/// deletion (`git branch -D`, which says nothing of it): `git rev-list --count` of the branch
/// without every other ref, then `git for-each-ref --contains` of the branches and remote
/// branches when none is left out: never of the tags, which in a large history with no
/// commit-graph kept the question's button off for minutes (review of the 0.34, minor 33). A branch
/// that is only another name of this one (`git symbolic-ref refs/heads/main refs/heads/master`)
/// leads nowhere once it is gone, and does not count. Three or four git processes that may walk
/// the history: on a thread.
pub fn commits_of_a_branch(root: &str, name: &str) -> AppResult<BranchCommits> {
    not_an_option(name, "branch name")?;
    let full = format!("refs/heads/{name}");
    let tip = git_exec(root, &["rev-parse", "--verify", &full])?
        .trim()
        .to_string();
    let aliases: Vec<String> = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(symref) %(refname)",
            "refs/heads/",
        ],
    )?
    .lines()
    .filter_map(|line| line.split_once(' '))
    .filter(|(leads_to, _)| *leads_to == full)
    .map(|(_, alias)| alias.to_string())
    .collect();
    // `--exclude` is for the next `--branches` alone, and takes the names without `refs/heads/`.
    let excluded: Vec<String> = std::iter::once(name)
        .chain(aliases.iter().filter_map(|a| a.strip_prefix("refs/heads/")))
        .map(|name| format!("--exclude={name}"))
        .collect();
    let mut args = vec!["rev-list", "--count", &tip, "--not"];
    args.extend(excluded.iter().map(String::as_str));
    args.extend(["--branches", "--tags", "--remotes"]);
    let alone = git_exec(root, &args)?;
    let alone = alone.trim().parse().map_err(|_| {
        crate::AppError::GitError(format!("git rev-list --count said '{}'", alone.trim()))
    })?;
    let mut also_in = None;
    if alone == 0 {
        let contains = format!("--contains={tip}");
        let refs = git_exec(
            root,
            &[
                "for-each-ref",
                &contains,
                "--format=%(refname)",
                "refs/heads/",
                "refs/remotes/",
            ],
        )?;
        also_in = refs
            .lines()
            .filter(|r| *r != full && !(r.starts_with("refs/remotes/") && r.ends_with("/HEAD")))
            .filter(|r| !aliases.iter().any(|alias| alias == r))
            .find_map(|r| {
                ["refs/heads/", "refs/remotes/"]
                    .iter()
                    .find_map(|kind| r.strip_prefix(kind))
                    .map(str::to_string)
            });
    }
    Ok(BranchCommits {
        tip,
        alone,
        also_in,
    })
}

pub fn rename_branch(root: &str, old_name: &str, new_name: &str) -> AppResult<()> {
    not_an_option(old_name, "branch name")?;
    not_an_option(new_name, "branch name")?;
    super::letter_case::refuse_taken_in_another_case(
        root,
        "refs/heads/",
        new_name,
        Some(old_name),
    )?;
    // Only the case changes, on a disk that ignores it: git finds the branch itself there, and takes it for
    // another one in the way.
    let itself = old_name != new_name
        && taken_in_another_case(new_name, [old_name]).is_some()
        && refs_ignore_case(root)
        // Not over a branch that has the new name too, packed.
        && !git_exec(root, &["for-each-ref", "--format=%(refname:strip=2)", "refs/heads"])?
            .lines()
            .any(|name| name == new_name);
    let how = if itself { "-M" } else { "-m" };
    git_exec(root, &["branch", how, old_name, new_name])?;
    Ok(())
}

/// Makes local `branch` track `upstream` (a remote branch, `origin/feat`) without pushing
/// anything: `git branch --set-upstream-to=<upstream> <branch>` (*Set Upstream…*). Pull, push
/// and the ahead / behind counts follow it from then on.
///
/// A remote branch `upstream` is named in full when a local branch has its name
/// ([`remote_branch_revision`]): `git branch --set-upstream-to=origin/feat` refuses it then
/// ("ambiguous object name").
pub fn set_upstream(root: &str, branch: &str, upstream: &str) -> AppResult<()> {
    not_an_option(branch, "branch name")?;
    not_an_option(upstream, "upstream")?;
    let upstream = if reference_exists(root, &format!("refs/remotes/{upstream}")) {
        remote_branch_revision(root, upstream)
    } else {
        upstream.to_string()
    };
    git_exec(
        root,
        &["branch", &format!("--set-upstream-to={upstream}"), branch],
    )?;
    Ok(())
}

/// Stops local `branch` tracking its upstream: `git branch --unset-upstream <branch>`. Both
/// branches stay as they are; only `branch.<name>.remote` and `.merge` go.
pub fn unset_upstream(root: &str, branch: &str) -> AppResult<()> {
    not_an_option(branch, "branch name")?;
    git_exec(root, &["branch", "--unset-upstream", branch])?;
    Ok(())
}

/// Deletes `remote_branch` (`origin/b`, `refs/remotes/origin/b`) on its remote: `git push
/// <remote> --delete refs/heads/<b>`. Named in full, as every push names a branch: with the
/// branch gone from the remote (deleted by a colleague, still listed here) git took `b` for a
/// tag `b` there and deleted it (release review of 2026-12-06, I3). Gone already, git only
/// forgets `origin/b` here ("deleting a non-existent ref").
pub fn delete_remote_branch(root: &str, remote_branch: &str) -> AppResult<()> {
    not_an_option(remote_branch, "remote branch")?;
    let clean = remote_branch
        .strip_prefix("refs/remotes/")
        .or_else(|| remote_branch.strip_prefix("remotes/"))
        .unwrap_or(remote_branch)
        .trim();
    let parts: Vec<&str> = clean.splitn(2, '/').collect();
    let (remote, branch) = if parts.len() == 2 {
        (parts[0].to_string(), parts[1])
    } else {
        (push_remote(root, Some(clean))?, clean)
    };
    if !branch.is_empty() {
        git_exec(
            root,
            &["push", &remote, "--delete", &format!("refs/heads/{branch}")],
        )?;
    }
    Ok(())
}

/// The existing branch (or tag) `name` can't live beside: git keeps `feature` as a file where
/// `feature/x` needs a folder, so it refuses one while the other exists ("cannot lock ref").
/// Said while the name is typed, as the other problems of a name; no process is started.
pub fn ref_folder_clash<'a>(
    name: &str,
    existing: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    if name.is_empty() {
        return None;
    }
    let below = |outer: &str, inner: &str| {
        inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    existing
        .into_iter()
        .find(|other| *other != name && (below(other, name) || below(name, other)))
}

/// Why git would refuse `name` as a branch or tag name (`git check-ref-format`'s rules), as a
/// short sentence to show under the field while it is typed, or `None` for a name git takes.
/// It starts no process, so a dialog can ask on every frame. An empty name has no problem to
/// tell yet. Whether the name is already taken is for git to say: this knows no repository.
pub fn ref_name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return None;
    }
    if name == "@" {
        return Some("\"@\" alone is not a name");
    }
    if name.starts_with('-') {
        return Some("A name can't start with \"-\"");
    }
    if name.contains(' ') {
        return Some("A name can't contain spaces: use \"-\" or \"_\"");
    }
    if name.chars().any(|c| c.is_ascii_control()) {
        return Some("A name can't contain control characters");
    }
    if let Some(c) = name.chars().find(|c| "~^:?*[\\".contains(*c)) {
        return Some(match c {
            '~' => "A name can't contain \"~\"",
            '^' => "A name can't contain \"^\"",
            ':' => "A name can't contain \":\"",
            '?' => "A name can't contain \"?\"",
            '*' => "A name can't contain \"*\"",
            '[' => "A name can't contain \"[\"",
            _ => "A name can't contain a backslash",
        });
    }
    if name.contains("..") {
        return Some("A name can't contain \"..\"");
    }
    if name.contains("@{") {
        return Some("A name can't contain \"@{\"");
    }
    if name.starts_with('/') || name.ends_with('/') || name.contains("//") {
        return Some("A name can't start or end with \"/\", nor contain \"//\"");
    }
    if name.ends_with('.') {
        return Some("A name can't end with \".\"");
    }
    for part in name.split('/') {
        if part.starts_with('.') {
            return Some("No part of a name can start with \".\"");
        }
        if part.ends_with(".lock") {
            return Some("No part of a name can end with \".lock\"");
        }
    }
    None
}
/// A local branch *Clean Up Branches…* offers to delete, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupBranch {
    pub name: String,
    /// Every commit of it is in HEAD (`git branch --merged`): `git branch -d` deletes it.
    pub merged: bool,
    /// Its upstream is gone from the remote (`[gone]`), as after its pull request was merged and
    /// the remote branch deleted. Not merged too, only `git branch -D` deletes it.
    pub gone: bool,
    /// A branch kept unless picked by hand: the one a remote's HEAD names (`origin/HEAD` →
    /// `main`), or `main`, `master`, `develop`, `trunk`.
    pub main_line: bool,
}

impl CleanupBranch {
    /// Only `git branch -D` deletes it: its commits are in no other branch git knows of.
    pub fn needs_force(&self) -> bool {
        !self.merged
    }
}

/// What *Clean Up Branches…* found: the branches it offers, and those it keeps whatever happens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BranchCleanup {
    /// The branch checked out, which the others are merged into; `None` on a detached HEAD.
    pub head: Option<String>,
    pub branches: Vec<CleanupBranch>,
    /// Merged or gone, but checked out in another worktree: git refuses to delete them. One a
    /// rebase or a bisect holds there is named with it: `a (being rebased)`.
    pub in_other_worktrees: Vec<String>,
}

/// Names a team keeps as its main line, whatever a remote's HEAD says.
const MAIN_LINE_NAMES: &[&str] = &["main", "master", "develop", "trunk"];

/// The local branches merged into HEAD (`git branch --merged`) or whose upstream is gone
/// (`[gone]`), as the branch clean-ups of git clients list them; never the branch checked out,
/// and the ones checked out in another worktree apart. Two `for-each-ref`.
pub fn branch_cleanup(root: &str) -> AppResult<BranchCleanup> {
    let refs = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(HEAD)%00%(upstream:track)%00%(worktreepath)%00%(symref)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    let merged: std::collections::HashSet<String> = git_exec(
        root,
        &[
            "for-each-ref",
            "--merged=HEAD",
            "--format=%(refname)",
            "refs/heads",
        ],
    )?
    .lines()
    .map(|line| line.trim().to_string())
    .collect();
    let mut cleanup = BranchCleanup::default();
    let mut main_lines: std::collections::HashSet<String> = MAIN_LINE_NAMES
        .iter()
        .map(|name| name.to_string())
        .collect();
    let mut locals = Vec::new();
    // Listed only once a branch is a candidate: most repositories have none.
    let mut held = None;
    for line in refs.lines() {
        let fields: Vec<&str> = line.split('\0').collect();
        let [refname, head, track, worktree, symref] = fields[..] else {
            continue;
        };
        if let Some(remote_ref) = refname.strip_prefix("refs/remotes/") {
            if remote_ref.ends_with("/HEAD")
                && let Some(target) = symref.strip_prefix("refs/remotes/")
                && let Some((_, branch)) = target.split_once('/')
            {
                main_lines.insert(branch.to_string());
            }
            continue;
        }
        let Some(name) = refname.strip_prefix("refs/heads/") else {
            continue;
        };
        if head == "*" {
            cleanup.head = Some(name.to_string());
            continue;
        }
        // `git branch -d` wants a branch with an upstream merged into that upstream, not HEAD:
        // one ahead of its remote branch is refused, so it is not offered as merged.
        let is_merged = merged.contains(refname) && !track.contains("ahead");
        let gone = track.trim() == "[gone]";
        if !is_merged && !gone {
            continue;
        }
        if !worktree.is_empty() {
            cleanup.in_other_worktrees.push(name.to_string());
            continue;
        }
        // Held by a rebase or a bisect in a worktree, HEAD detached there: `%(worktreepath)`
        // leaves it out, and git refuses to delete it. The one being rebased here is the branch
        // checked out here.
        match held
            .get_or_insert_with(|| crate::repo::held_branches(root))
            .get(refname)
        {
            Some((_, _, true)) => continue,
            Some((_, by, false)) => {
                cleanup
                    .in_other_worktrees
                    .push(format!("{name} ({})", by.being()));
                continue;
            }
            None => {}
        }
        locals.push((name.to_string(), is_merged, gone));
    }
    // With no branch checked out, in `HEAD` is in nothing that stays.
    let merged_names: Vec<String> = locals
        .iter()
        // The main line is not offered ticked: it keeps the others.
        .filter(|(name, merged, _)| *merged && cleanup.head.is_none() && !main_lines.contains(name))
        .map(|(name, ..)| name.clone())
        .collect();
    let alone = only_head_has_them(root, &merged_names)?;
    cleanup.branches = locals
        .into_iter()
        .map(|(name, merged, gone)| {
            let merged = merged && !alone.contains(&name);
            (name, merged, gone)
        })
        .filter(|(_, merged, gone)| *merged || *gone)
        .map(|(name, merged, gone)| CleanupBranch {
            main_line: main_lines.contains(&name),
            name,
            merged,
            gone,
        })
        .collect();
    Ok(cleanup)
}

/// What [`delete_branches`] did: the branches deleted, and those git kept with its reason.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeletedBranches {
    pub deleted: Vec<String>,
    /// Where those deleted were, as git says it (a short id), by name.
    pub were_at: Vec<(String, String)>,
    pub kept: Vec<(String, String)>,
}

/// Deletes local branches `names`, as few `git branch -d` (`-D` with `force`) as fit on a
/// command line; git refuses the ones not merged (without `force`) and the ones checked out
/// somewhere, and the others go anyway. Says which went and why the others stayed.
pub fn delete_branches(root: &str, names: &[String], force: bool) -> AppResult<DeletedBranches> {
    for name in names {
        not_an_option(name, "branch name")?;
    }
    let flag = if force { "-D" } else { "-d" };
    let mut refusals = String::new();
    // Looked at again: the branch checked out may be another since the list was read.
    let alone = match force {
        true => Default::default(),
        false => only_head_has_them(root, names)?,
    };
    for name in &alone {
        refusals.push_str(&format!(
            "error: the branch '{name}' is not fully merged: only the commit checked out, on no branch, \
             has its commits\n"
        ));
    }
    let mut were_at = Vec::new();
    let asked = names;
    let names: Vec<String> = names
        .iter()
        .filter(|name| !alone.contains(*name))
        .cloned()
        .collect();
    for batch in super::index::command_line_batches(&names) {
        let mut args = vec!["branch", flag];
        args.extend(batch.iter().map(String::as_str));
        match git_exec(root, &args) {
            Ok(said) => were_at.extend(said.lines().filter_map(|line| {
                let (name, at) = line.strip_prefix("Deleted branch ")?.split_once(" (was ")?;
                Some((
                    name.to_string(),
                    at.trim_end_matches([')', '.']).to_string(),
                ))
            })),
            Err(error) => {
                refusals.push_str(&error.to_string());
                refusals.push('\n');
            }
        }
    }
    let left: std::collections::HashSet<String> = git_exec(
        root,
        &["for-each-ref", "--format=%(refname:strip=2)", "refs/heads"],
    )?
    .lines()
    .map(str::to_string)
    .collect();
    let mut done = DeletedBranches {
        were_at,
        ..Default::default()
    };
    for name in asked {
        if !left.contains(name) {
            done.deleted.push(name.clone());
            continue;
        }
        let quoted = format!("'{name}'");
        // git's `error:` line for the branch; else its warning, which goes on on the next line
        // ("…that is not yet merged to" / "'refs/remotes/origin/x', even though…").
        let lines: Vec<&str> = refusals.lines().map(str::trim).collect();
        let reason = lines
            .iter()
            .find(|line| line.starts_with("error:") && line.contains(&quoted))
            .map(|line| line.trim_start_matches("error: ").to_string())
            .or_else(|| {
                let at = lines.iter().position(|line| line.contains(&quoted))?;
                let mut said = lines[at].trim_start_matches("warning: ").to_string();
                if let Some(next) = lines
                    .get(at + 1)
                    .filter(|next| !next.starts_with("error:") && !next.starts_with("warning:"))
                {
                    said.push(' ');
                    said.push_str(next);
                }
                Some(said)
            })
            .unwrap_or_else(|| "git kept it".to_string());
        done.kept.push((name.clone(), reason));
    }
    Ok(done)
}

/// Whether `a` is in `b`'s history and `b` in `a`'s (`git merge-base --is-ancestor`, once each
/// way, the second only when the first is a no). For the drop menu, when the loaded history
/// can't tell, on the caller's thread (never the window's): counting the commits between the two
/// (`git rev-list --left-right --count`) took 1.2 s over the Linux kernel, where these take 54 ms.
pub fn histories_of(root: &str, a: &str, b: &str) -> AppResult<(bool, bool)> {
    not_an_option(a, "commit")?;
    not_an_option(b, "commit")?;
    let is_ancestor = |ancestor: &str, descendant: &str| {
        match git_exec(root, &["merge-base", "--is-ancestor", ancestor, descendant]) {
            Ok(_) => Ok(true),
            // git's "no" says nothing.
            Err(AppError::GitError(said)) if said == "git merge-base exited with status 1" => {
                Ok(false)
            }
            Err(error) => Err(error),
        }
    };
    Ok(if is_ancestor(a, b)? {
        (true, false)
    } else {
        (false, is_ancestor(b, a)?)
    })
}
