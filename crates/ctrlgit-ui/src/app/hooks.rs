//! A repository hook (husky, lefthook, commitlint, a JIRA `commit-msg`...) that stops what
//! CtrlGit asked git to do is said where the user is looking, in line and in the warning
//! colour, with the way on (docs/reviews/PIANO_DISCARD_DROP_HOOKS.md, phase 3):
//!
//! - an operation left in progress (rebase, cherry-pick, revert, merge, patch): the operation
//!   panel's warning, with **Continue without hooks** (`InspectorState::hook_stop`);
//! - a refused commit: **Commit without hooks** in the commit's error note
//!   (`InspectorState::commit_hook_stop`);
//! - a push refused by `pre-push`, a rebase or pull refused by `pre-rebase`, a revert stopped with
//!   nothing in progress: a note above the graph ([`HookNotice`], one per repository) with **Push
//!   without hooks**, **Retry without pre-rebase** (`git rebase --no-verify`,
//!   `git::exec::without_pre_rebase`) or **Retry without any hooks** (`git::exec::without_hooks`),
//!   which runs the same action again only on the branch and commit it was refused on;
//! - a checkout whose `post-checkout` hook failed is done, and said so by the core
//!   (`ops::POST_CHECKOUT_FAILED`).
//!
//! Which hook is named comes from `hooks::hook_stop`, with the hooks read in the refresh
//! (`RepoState::hooks`): never a git call or a look at the disk per frame. CtrlGit never removes
//! or changes a hook: *Open Hooks Folder* shows where they are.

use super::*;
use crate::inspector::hook_note::{self, HookNoteClick, WithoutHooks};
use ctrlgit_core::hooks::{HookStop, HookedOperation};
use std::sync::Arc;

/// An action run on the git-action thread that can run again without hooks.
pub(crate) type AsyncAction =
    Arc<dyn Fn(String) -> Result<ctrlgit_core::ops::NotEntered, String> + Send + Sync>;
/// A job of the repository's queue that can run again without hooks.
pub(crate) type JobAction = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;
/// What was checked out when the action failed, written on its thread: the retry runs only
/// there (code review of 2026-11-25, A7).
pub(crate) type RanOn = Arc<std::sync::Mutex<Option<FailedOn>>>;

/// Where an action a hook may refuse failed ([`RanOn`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FailedOn {
    /// What was checked out once it failed.
    pub at: ctrlgit_core::ops::CheckedOut,
    /// HEAD was not the same when it started (another branch checked out, a commit made, while
    /// a slow hook ran): which one the hook refused is not known, so nothing is retried.
    pub moved_while_running: bool,
}

thread_local! {
    // What the retryable action running on this thread acts on: read as it starts, and again by
    // a job that checks a branch out first (`acts_on_what_is_checked_out_now`).
    static STARTED_ON: std::cell::RefCell<Option<ctrlgit_core::ops::CheckedOut>> =
        const { std::cell::RefCell::new(None) };
}

/// For a retryable job that checks out the branch it acts on first (a branch dropped on another
/// to rebase it): what it acts on is what is checked out now, not what was when it started.
pub(crate) fn acts_on_what_is_checked_out_now(root: &str) {
    STARTED_ON.with(|started| {
        *started.borrow_mut() = Some(ctrlgit_core::ops::checked_out(root));
    });
}

/// Runs `action`, a retryable action of `root`, noting in `ran_on` where it failed when it does
/// ([`FailedOn`]): HEAD read as it starts and once it failed (in process when possible, on its
/// thread), never on the window's frames.
fn run_noting_where<T, E>(
    root: &str,
    ran_on: &RanOn,
    action: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    acts_on_what_is_checked_out_now(root);
    let result = action();
    let started = STARTED_ON.with(|started| started.borrow_mut().take());
    if result.is_err()
        && let Ok(mut slot) = ran_on.lock()
    {
        let at = ctrlgit_core::ops::checked_out(root);
        *slot = Some(FailedOn {
            moved_while_running: started.as_ref() != Some(&at),
            at,
        });
    }
    result
}

/// The last action started that a hook may refuse before anything is in progress (`pre-rebase`
/// on a rebase or `git pull --rebase`), kept to run it again without hooks.
#[derive(Clone)]
pub(crate) enum Retryable {
    Async {
        root: String,
        label: &'static str,
        action: AsyncAction,
        ran_on: RanOn,
    },
    Job {
        root: String,
        label: String,
        /// What the note shows of it (the message of a reword).
        detail: Option<String>,
        job: JobAction,
        ran_on: RanOn,
    },
}

/// A push to run again without hooks: a branch's as it was asked (forced or not, where), or
/// tags.
#[derive(Clone)]
pub(crate) enum PushAgain {
    Branch {
        request: PushRequest,
        first: SubmodulesFirst,
        /// The branch checked out when it was refused: a push of the branch checked out runs
        /// again only from it, never from one checked out since.
        checked_out: Option<String>,
    },
    Tags(Vec<String>),
}

/// A push [`CtrlGitApp::start_push`] runs this once without hooks.
pub(crate) struct HooklessPush {
    /// Pushed only while this branch is checked out (`None`: a push that names its branch).
    pub on_branch: Option<String>,
}

/// The last push started, by repository and label.
#[derive(Clone)]
pub(crate) struct LastPush {
    pub root: String,
    pub label: String,
    pub again: PushAgain,
}

impl Retryable {
    fn is(&self, root: &str, label: &str) -> bool {
        match self {
            Self::Async {
                root: r, label: l, ..
            } => r == root && *l == label,
            Self::Job {
                root: r, label: l, ..
            } => r == root && l == label,
        }
    }

    /// What was checked out when it failed (`None` before it did).
    pub(crate) fn ran_on(&self) -> Option<FailedOn> {
        let (Self::Async { ran_on, .. } | Self::Job { ran_on, .. }) = self;
        ran_on.lock().ok().and_then(|ran_on| ran_on.clone())
    }

    fn label(&self) -> &str {
        match self {
            Self::Async { label, .. } => label,
            Self::Job { label, .. } => label,
        }
    }
}

/// "rebased" and "Rebase": what a refused retry of the action `label` says was not done, and
/// how it is asked again.
fn retry_words(label: &str) -> (&'static str, &'static str) {
    let lower = label
        .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_ascii_lowercase();
    if lower.starts_with("pull") {
        ("pulled", "Pull")
    } else if lower.contains("cherry-pick") {
        ("cherry-picked", "Cherry-pick")
    } else if lower.starts_with("dropping ") {
        ("dropped", "Drop the commits")
    } else if lower.starts_with("reword") {
        ("reworded", "Reword")
    } else {
        ("rebased", "Rebase")
    }
}

/// Refuses a retry of `label` once what is checked out in `root` is not what it failed on
/// (`ran_on`): another branch checked out since (in a terminal, an Undo of a checkout), or the
/// branch moved. A retry never acts on another branch than the one refused, as a push never
/// pushes one checked out since ("Nothing was pushed: '<b>' is no longer checked out…").
pub(crate) fn still_where_it_failed(
    root: &str,
    ran_on: Option<&FailedOn>,
    label: &str,
) -> Result<(), String> {
    let Some(failed) = ran_on else {
        return Ok(());
    };
    let (done, again) = retry_words(label);
    if failed.moved_while_running {
        return Err(format!(
            "Nothing was {done}: HEAD moved while the hook ran (a checkout or a commit elsewhere), \
             so which branch it refused is not known. {again} again."
        ));
    }
    let was = &failed.at;
    let now = ctrlgit_core::ops::checked_out(root);
    if now == *was {
        return Ok(());
    }
    Err(match &was.branch {
        Some(branch) if now.branch.as_deref() != Some(branch.as_str()) => format!(
            "Nothing was {done}: '{branch}' is no longer checked out. Check it out and {} again.",
            again.to_ascii_lowercase()
        ),
        Some(branch) => format!(
            "Nothing was {done}: '{branch}' has moved since the hook stopped it. {again} again."
        ),
        None => {
            format!("Nothing was {done}: HEAD has moved since the hook stopped it. {again} again.")
        }
    })
}

/// Whether CtrlGit's own refusal of a retry is `error` ([`still_where_it_failed`]): said as it
/// is, never as "<action> failed: …".
pub(crate) fn is_retry_refusal(error: &str) -> bool {
    error.starts_with("Nothing was ")
        && (error.contains(" is no longer checked out.")
            || error.contains(" since the hook stopped it.")
            || error.contains(" moved while the hook ran "))
}

/// Whether the retry of what `stop` stopped needs only `pre-rebase` skipped: a rebase, drop or
/// interactive rebase that hook alone refused, which `git rebase --no-verify` runs with every
/// other hook (code review of 2026-11-25, B4). A pull cannot: `git pull --rebase --no-verify`
/// still runs `pre-rebase` (git 2.56).
fn skips_pre_rebase_only(stop: &HookStop) -> bool {
    stop.operation == HookedOperation::RebaseStart
        && !stop.hooks.is_empty()
        && stop.hooks.iter().all(|hook| hook == "pre-rebase")
}

/// What the note above the graph offers to do without hooks.
#[derive(Clone)]
pub(crate) enum HookRetry {
    /// The same push, without hooks (Git LFS objects uploaded first).
    Push(PushAgain),
    Again(Retryable),
    /// Nothing to run again: only the folder and the output.
    Nothing,
}

/// A hook that stopped an action with nothing left in progress: the note above the graph.
#[derive(Clone)]
pub(crate) struct HookNotice {
    pub root: String,
    /// "The 'pre-push' hook stopped the force push".
    pub title: String,
    /// A line under the hook's words: what *Retry* runs with (the message of a reword).
    pub detail: Option<String>,
    pub stop: HookStop,
    pub retry: HookRetry,
}

/// What the note of `notice` offers to run again with its hooks off, and how it says it; `None`
/// when nothing is to be run again. The note's button and the palette's *Git: Retry Without
/// Hooks* (review 2026-11-26, B7) both say this.
pub(crate) fn without_hooks_offered(
    notice: &HookNotice,
    busy: bool,
) -> Option<WithoutHooks<'static>> {
    match &notice.retry {
        HookRetry::Push(PushAgain::Branch { request, .. }) if request.forces() => {
            Some(WithoutHooks {
                label: "Force push without hooks",
                tooltip: if request.leases() {
                    "The same force push, this once without the pre-push hook, with the \
                     same lease: git still refuses if the remote branch moved since. When \
                     the repository uses Git LFS, its files are uploaded first (git lfs \
                     push). The hook stays in the repository."
                } else {
                    "The same force push (--force, as chosen), this once without the \
                     pre-push hook: it replaces the remote branch whatever is there. When \
                     the repository uses Git LFS, its files are uploaded first (git lfs \
                     push). The hook stays in the repository."
                },
                enabled: !busy,
            })
        }
        HookRetry::Push(PushAgain::Branch { .. }) => Some(WithoutHooks {
            label: "Push without hooks",
            tooltip: "The same push, to the same place, this once without the pre-push \
                      hook; when the repository uses Git LFS, its files are uploaded first \
                      (git lfs push). The hook stays in the repository.",
            enabled: !busy,
        }),
        HookRetry::Push(PushAgain::Tags(names)) => Some(WithoutHooks {
            label: if names.len() == 1 {
                "Push tag without hooks"
            } else {
                "Push tags without hooks"
            },
            tooltip: "The same tags, to the remote tags go to, this once without the pre-push \
                      hook; when the repository uses Git LFS, its files are uploaded first \
                      (git lfs push). The hook stays in the repository.",
            enabled: !busy,
        }),
        HookRetry::Again(_) if skips_pre_rebase_only(&notice.stop) => Some(WithoutHooks {
            label: "Retry without pre-rebase",
            tooltip: "Run it again with git rebase --no-verify, which skips the pre-rebase hook \
                      alone: the hooks of the commits it replays (prepare-commit-msg, \
                      post-rewrite) still run. Only on the branch and commit it was refused \
                      on. The hook stays in the repository.",
            enabled: !busy,
        }),
        HookRetry::Again(_) if notice.stop.operation == HookedOperation::Pull => {
            Some(WithoutHooks {
                label: "Retry without any hooks",
                tooltip: "Run the pull again with every hook of the repository off, this \
                          once: git cannot skip pre-rebase alone for a pull, so \
                          prepare-commit-msg, post-merge, post-rewrite and Git LFS's \
                          post-checkout do not run either. Only on the branch and commit it \
                          was refused on. The hooks stay in the repository.",
                enabled: !busy,
            })
        }
        HookRetry::Again(_) => Some(WithoutHooks {
            label: "Retry without any hooks",
            tooltip: "Run it again with every hook of the repository off, this once \
                      (prepare-commit-msg too, which --no-verify leaves running). Only on \
                      the branch and commit it was refused on. The hooks stay in the \
                      repository.",
            enabled: !busy,
        }),
        HookRetry::Nothing => None,
    }
}

/// What a hook that stopped an action of a repository not shown needs to be said on the return
/// ([`CtrlGitApp::keep_hook_stop_unread`]): kept in its `RepoView`, settled by the first read of
/// it (`settle_hook_notes`).
#[derive(Clone)]
pub(crate) struct UnreadHookStop {
    pub label: String,
    pub error: String,
    pub operation: HookedOperation,
    /// Whether files were in conflict after it: then no hook stopped it.
    pub conflicted: bool,
    pub retry: HookRetry,
}

/// The operation whose hooks may have stopped the action `label`, which failed with `error`;
/// `None` when no hook ran (an action no hook stops, or *Skip hooks when replaying commits*).
fn hooked_operation_failed(label: &str, error: &str) -> Option<HookedOperation> {
    let operation = match hooked_operation_of(label)? {
        // *Integrate and Replace* re-applied the commits, then the force push failed.
        HookedOperation::Replay
            if label == "Integrating"
                && error.contains(super::push_refusal::INTEGRATED_NOT_PUSHED) =>
        {
            HookedOperation::Push
        }
        operation => operation,
    };
    // *Skip hooks when replaying commits* ran it without them.
    let replayed = matches!(
        operation,
        HookedOperation::Replay | HookedOperation::RebaseStart | HookedOperation::RebaseContinue
    ) || operation == HookedOperation::ReplayContinue && label != "Commit merge";
    if replayed && ctrlgit_core::git::exec::skip_hooks_when_replaying() {
        return None;
    }
    Some(operation)
}

/// Whether the failure `error` of the action `label` is one the repository shown would put on
/// a hook: not a failure said otherwise there before a hook is looked for (a submodule's push,
/// a push the server refused, files locked by Git LFS, an action done in part, a Git lock
/// file, a retry refused before it ran).
fn may_be_a_hook_stop(label: &str, error: &str) -> bool {
    !(super::submodule_push::is_question(error)
        || ctrlgit_core::ops::is_submodule_push_failure(error)
        || ctrlgit_core::ops::is_partly_done(error)
        || lfs_locked_push_message(error).is_some()
        || (label == "Push" && is_push_rejection(error))
        // Refused before git ran (a lease), or by the remote after the hook passed.
        || error.starts_with(ctrlgit_core::ops::NOTHING_PUSHED)
        || is_lock_file_error(error)
        || is_retry_refusal(error))
}

/// Which hooks the action `label` runs (the labels of `run_git_action_async` and the queued
/// jobs); `None` for one no hook can stop.
pub(crate) fn hooked_operation_of(label: &str) -> Option<HookedOperation> {
    // The drop menu's labels start with its icon.
    let label = label.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let lower = label.to_ascii_lowercase();
    Some(match label {
        "Push" | "Committing and pushing" => HookedOperation::Push,
        // *Force Push…*, *Push To…*, a branch dropped on a remote one, tags.
        _ if lower.starts_with("push") || lower.starts_with("force push") => HookedOperation::Push,
        // The last commit's message changed with `git commit --amend` (an older one's is
        // rewritten without git running a hook).
        "Committing" | "Rewording the last commit" => HookedOperation::Commit,
        "Continue rebase" | "Continue drop" | super::conflicts::PICK_CONTINUE => {
            HookedOperation::RebaseContinue
        }
        "Continue cherry-pick" | "Continue revert" | "Commit merge" => {
            HookedOperation::ReplayContinue
        }
        "Continue patch" => HookedOperation::Am,
        // *Integrate and Replace*: their commits cherry-picked, then a force push (a refusal
        // of the push is told by its message, `CtrlGitApp::hook_stop_for`).
        "Integrating" => HookedOperation::Replay,
        _ if lower.starts_with("pull") => HookedOperation::Pull,
        // A skipped commit, then git goes on with the next one, which a hook may stop as a
        // continue's (`Skipping commit 1a2b3c4 of the rebase`).
        _ if lower.starts_with("skipping ")
            && (lower.ends_with(" of the rebase")
                || lower.ends_with(" of the drop")
                || lower.ends_with(super::conflicts::PICK_SKIP_END)) =>
        {
            HookedOperation::RebaseContinue
        }
        _ if lower.starts_with("skipping ")
            && (lower.ends_with(" of the cherry-pick") || lower.ends_with(" of the revert")) =>
        {
            HookedOperation::ReplayContinue
        }
        // *Skip patch* of `git am` (`Skipping this patch`).
        "Skipping this patch" => HookedOperation::Am,
        _ if lower.starts_with("skipping ") && lower.ends_with(" of the patch") => {
            HookedOperation::Am
        }
        // A drop of commits from the graph is a rebase (`pre-rebase`, then `prepare-commit-msg`
        // for each commit replayed); one that only resets the branch runs no hook.
        _ if lower.starts_with("dropping ") && lower.contains("commit") => {
            HookedOperation::RebaseStart
        }
        _ if lower.starts_with("rebas") || lower.starts_with("interactive ") => {
            HookedOperation::RebaseStart
        }
        _ if lower.starts_with("merg") => HookedOperation::Merge,
        _ if lower.starts_with("cherry") || lower.starts_with("revert") => HookedOperation::Replay,
        _ if lower.starts_with("checking out") || lower.starts_with("switch") => {
            HookedOperation::Checkout
        }
        _ => return None,
    })
}

/// "the push", "the rebase": the action of `operation` in a sentence.
fn noun(operation: HookedOperation, label: &str) -> String {
    let lower = label.to_ascii_lowercase();
    match operation {
        HookedOperation::Push => push_noun(label),
        HookedOperation::Pull => "the pull".into(),
        HookedOperation::Commit if label.starts_with("Reword") => "the reword".into(),
        HookedOperation::Commit => "the commit".into(),
        HookedOperation::Merge => "the merge".into(),
        // A drop of commits started, continued or skipped through.
        HookedOperation::RebaseStart | HookedOperation::RebaseContinue
            if lower.starts_with("dropping ")
                || lower == "continue drop"
                || lower.ends_with(" of the drop") =>
        {
            "the drop".into()
        }
        // A cherry-pick of the graph continued or skipped through (D27).
        HookedOperation::RebaseContinue
            if label == super::conflicts::PICK_CONTINUE
                || lower.ends_with(super::conflicts::PICK_SKIP_END) =>
        {
            "the cherry-pick".into()
        }
        HookedOperation::RebaseStart | HookedOperation::RebaseContinue => "the rebase".into(),
        HookedOperation::Am => "the patch".into(),
        HookedOperation::Checkout => "the checkout".into(),
        HookedOperation::Replay | HookedOperation::ReplayContinue if lower.contains("revert") => {
            "the revert".into()
        }
        HookedOperation::Replay | HookedOperation::ReplayContinue if lower.contains("merge") => {
            "the merge".into()
        }
        HookedOperation::Replay | HookedOperation::ReplayContinue => "the cherry-pick".into(),
    }
}

/// "the force push", "the push to 'upstream/main'", "the push of tag 'v1.2'".
fn push_noun(label: &str) -> String {
    let label = label.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    if let Some(tag) = label.strip_prefix("Pushing tag ") {
        return format!("the push of tag {tag}");
    }
    if label.starts_with("Pushing ") && label.ends_with(" tags") {
        return "the push of the tags".into();
    }
    if label.to_ascii_lowercase().starts_with("force push") || label == "Integrating" {
        return "the force push".into();
    }
    match label.strip_prefix("Push to ") {
        Some(target) => format!("the push to '{target}'"),
        None => "the push".into(),
    }
}

impl CtrlGitApp {
    /// [`CtrlGitApp::run_git_action_async`] for an action a hook may refuse before anything is
    /// in progress: kept, to run it again without hooks.
    pub(crate) fn run_git_action_retryable(
        &mut self,
        label: &'static str,
        action: impl Fn(String) -> Result<ctrlgit_core::ops::NotEntered, String> + Send + Sync + 'static,
    ) {
        if self.git_action_running() {
            // Refused by `run_git_action_async`: nothing to keep.
            self.set_status("A Git operation is already running");
            return;
        }
        let action: AsyncAction = Arc::new(action);
        let ran_on = RanOn::default();
        self.retryable = Some(Retryable::Async {
            root: self.repo_root.clone(),
            label,
            action: action.clone(),
            ran_on: ran_on.clone(),
        });
        self.run_git_action_async(label, move |root| {
            run_noting_where(&root.clone(), &ran_on, || action(root))
        });
    }

    /// [`CtrlGitApp::queue_local_job_in`] for a job a hook may refuse before anything is in
    /// progress: kept, to run it again without hooks, the note showing `detail` of it (the
    /// message a reword runs again with). `root` is the repository shown, or the one a dialog is
    /// about (`app/dialog_runs.rs`).
    pub(crate) fn queue_retryable_job_in(
        &mut self,
        root: &str,
        label: &str,
        detail: Option<String>,
        job: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    ) -> bool {
        let job: JobAction = Arc::new(job);
        let ran_on = RanOn::default();
        self.retryable = Some(Retryable::Job {
            root: root.to_string(),
            label: label.to_string(),
            detail,
            job: job.clone(),
            ran_on: ran_on.clone(),
        });
        self.queue_local_job_in(root, label, None, move |root| {
            run_noting_where(root, &ran_on, || job(root))
        })
    }

    /// A pull in `mode`, which `pre-rebase` (a pull that rebases) may refuse. With autostash,
    /// asked about first when git's autostash would delete something (`app/git_autostash.rs`):
    /// after *Stash Anyway* it runs as a queued job, whose message says what the Trash took.
    pub(crate) fn start_pull(
        &mut self,
        mode: ctrlgit_core::ops::PullMode,
        options: ctrlgit_core::ops::PullOptions,
    ) {
        if self.refused_unread(super::unread::of_command(PaletteCommand::Pull)) {
            return;
        }
        let shown = self.branch_shown();
        let asked_on = shown.clone();
        let start = move |app: &mut CtrlGitApp| {
            app.run_git_action_retryable(mode.label(), move |root| {
                super::submodule_push::still_shown(shown.as_deref(), &root, "pulled", "pull")?;
                pull(&root, mode, options).map_err(|e| e.to_string())
            })
        };
        // Also without *Pull with autostash*: `rebase.autoStash` or `merge.autoStash` may turn
        // git's autostash on (`GitAutostashRun::pull`).
        let label = mode.label();
        let run =
            super::git_autostash::GitAutostashRun::pull(label, mode, options, true, move |root| {
                pull(root, mode, options)
                    .map(|left| left.after(format!("{label} completed")))
                    .map_err(|e| failed(&format!("{label} failed"), e))
            })
            .only_on(asked_on, "pulled", "pull")
            .same_as_alike();
        let root = self.repo_root.clone();
        self.ask_git_autostash_then(&root, run, start);
    }

    /// The hook that most likely stopped the action `label` of this repository, which failed
    /// with `error`; `conflicts` as read after it. From the hooks the refresh read.
    pub(crate) fn hook_stop_for(
        &self,
        label: &str,
        error: &str,
        conflicts: Option<&[String]>,
    ) -> Option<HookStop> {
        let operation = hooked_operation_failed(label, error)?;
        let repo = self.repo_state.as_ref()?;
        let conflicted = conflicts.is_some_and(|paths| !paths.is_empty());
        ctrlgit_core::hooks::hook_stop(operation, error, &repo.hooks, conflicted)
    }

    /// An action `label` of `root`, a repository not shown, failed with `error` (`conflicts` as
    /// read after it): when a hook may have stopped it, what is needed to say so on the return
    /// waits in that repository ([`UnreadHookStop`]), the way to run it again included. Which
    /// hook is named comes from the hooks the refresh reads then, as for a refused commit (code
    /// review 2026-11-25, B11; phase 6 of the plan after it: a `pre-rebase` refusal was said in
    /// the status bar only).
    pub(crate) fn keep_hook_stop_unread(
        &mut self,
        root: &str,
        label: &str,
        error: &str,
        conflicts: Option<&[String]>,
    ) {
        let Some(operation) = hooked_operation_failed(label, error) else {
            return;
        };
        if !may_be_a_hook_stop(label, error) {
            return;
        }
        let retry = self.retry_for(root, label, operation);
        self.keep_unread_hook_stop(
            root,
            UnreadHookStop {
                label: label.to_string(),
                error: error.to_string(),
                operation,
                conflicted: conflicts.is_some_and(|paths| !paths.is_empty()),
                retry,
            },
        );
    }

    /// Settles what hooks left said against a read of the repository (`repo`, just read): from a
    /// read, never from the state drawn, which may predate an operation a hook stopped as it
    /// started. The hook that stopped the operation in progress goes once no operation is; a
    /// note above the graph offering to retry an action goes once HEAD is no longer where the
    /// action failed (another branch checked out, the branch moved: the retry would refuse);
    /// a commit refused while another repository was shown gets its hook named with this
    /// read's hooks. No git call: the refresh read them.
    pub(crate) fn settle_hook_notes(&mut self, repo: &ctrlgit_core::types::RepoState) {
        if repo.operation.is_none() {
            self.inspector_state.hook_stop = None;
        }
        // An action stopped while another repository was shown: said now, where it would have
        // been then (before the check below, which takes a retry away if HEAD moved since).
        if let Some(unread) = self.hook_unread.take()
            && let Some(stop) = ctrlgit_core::hooks::hook_stop(
                unread.operation,
                &unread.error,
                &repo.hooks,
                unread.conflicted,
            )
        {
            if repo.operation.is_some() {
                self.hook_notice = None;
                self.inspector_state.hook_stop = Some(stop);
                self.inspector_state.hook_note_dismissed = false;
            } else {
                self.hook_notice =
                    Some(self.hook_notice_of(&repo.root, &unread.label, stop, unread.retry));
            }
        }
        let moved = |failed: &FailedOn| {
            failed.moved_while_running
                || failed.at.branch != repo.branch
                || failed.at.tip != repo.head
        };
        if let Some(notice) = &self.hook_notice
            && notice.root == repo.root
            && let HookRetry::Again(retryable) = &notice.retry
            && retryable.ran_on().as_ref().is_some_and(moved)
        {
            self.hook_notice = None;
        }
        if let Some(conflicted) = self.inspector_state.commit_hook_unread.take()
            && let Some(error) = self.inspector_state.commit_error.as_deref()
        {
            self.inspector_state.commit_hook_stop = ctrlgit_core::hooks::hook_stop(
                HookedOperation::Commit,
                error,
                &repo.hooks,
                conflicted,
            );
        }
    }

    /// Takes away the note above the graph of `root`, shown or kept for its return: an action of
    /// it a hook may stop ended, and the note is always the last such action's.
    pub(crate) fn forget_hook_notice(&mut self, root: &str) {
        if self.hook_notice.as_ref().is_some_and(|n| n.root == root) {
            self.hook_notice = None;
        }
        if root == self.repo_root {
            self.hook_unread = None;
        }
        self.forget_kept_hook_notice(root);
    }

    /// Notes that the action `label` of this repository runs without hooks: a failure of it is
    /// never put on a hook.
    pub(crate) fn runs_without_hooks(&mut self, root: &str, label: &str) {
        self.hooks_off.push((root.to_string(), label.to_string()));
    }

    /// Whether the action `label` of `root` that just ended ran without hooks (forgotten now).
    pub(crate) fn ran_without_hooks(&mut self, root: &str, label: &str) -> bool {
        match self
            .hooks_off
            .iter()
            .position(|(r, l)| r == root && l == label)
        {
            Some(at) => {
                self.hooks_off.remove(at);
                true
            }
            None => false,
        }
    }

    /// Says that `stop` stopped the action `label`, where the user will look: the operation
    /// panel when an operation is left in progress, else the note above the graph. Returns the
    /// status line.
    pub(crate) fn show_hook_stop(&mut self, label: &str, stop: HookStop) -> String {
        let what = noun(stop.operation, label);
        let mut status = format!(
            "{} stopped {what}: skip the hooks this once, or change them in their folder",
            stop.who()
        );
        if label == "Integrating" && stop.operation != HookedOperation::Push {
            status.push_str("; once the cherry-pick is continued, Force Push again");
        }
        // One look at the disk, once, after the failure: is something left in progress?
        let in_progress =
            ctrlgit_core::git::gitdir::detect_operation(std::path::Path::new(&self.repo_root))
                .filter(|kind| kind != "bisect");
        if in_progress.is_some() {
            self.hook_notice = None;
            self.inspector_state.hook_stop = Some(stop);
            self.inspector_state.hook_note_dismissed = false;
            // The panel is where the operation is finished: shown, not a commit's details.
            self.show_working_changes();
            return status;
        }
        let root = self.repo_root.clone();
        let retry = self.retry_for(&root, label, stop.operation);
        self.hook_notice = Some(self.hook_notice_of(&root, label, stop, retry));
        status
    }

    /// What a note for a hook that stopped the action `label` of `root` (`operation`) runs
    /// again: the push as it was asked (*Integrate and Replace*'s force push only, its commits
    /// being re-applied), or the action kept to run again when it is that one.
    fn retry_for(&self, root: &str, label: &str, operation: HookedOperation) -> HookRetry {
        match operation {
            HookedOperation::Push => match &self.last_push {
                Some(last) if last.root == root && last.label == label => {
                    HookRetry::Push(match last.again.clone() {
                        // Their commits are re-applied: only the force push, with its lease.
                        PushAgain::Branch {
                            request:
                                PushRequest::Integrate {
                                    branch,
                                    remote_branch,
                                    tip,
                                    ..
                                },
                            checked_out,
                            ..
                        } => PushAgain::Branch {
                            request: PushRequest::Replace {
                                branch,
                                remote_branch,
                                tip,
                            },
                            first: SubmodulesFirst::Skip,
                            checked_out,
                        },
                        again => again,
                    })
                }
                _ => HookRetry::Nothing,
            },
            _ => match self.retryable.clone() {
                Some(retryable) if retryable.is(root, label) => HookRetry::Again(retryable),
                _ => HookRetry::Nothing,
            },
        }
    }

    /// The note above the graph of `root` for `stop`, which stopped the action `label`.
    fn hook_notice_of(
        &self,
        root: &str,
        label: &str,
        stop: HookStop,
        retry: HookRetry,
    ) -> HookNotice {
        let what = noun(stop.operation, label);
        let detail = match &retry {
            HookRetry::Again(Retryable::Job { detail, .. }) => detail.clone(),
            _ => None,
        };
        HookNotice {
            root: root.to_string(),
            title: format!("{} stopped {what}", stop.who()),
            detail,
            stop,
            retry,
        }
    }

    /// A checkout done whose `post-checkout` hook then failed (`ops::POST_CHECKOUT_FAILED` in
    /// `message`, a done-in-part result): the note above the graph says so, with the hook's
    /// words and its folder. Nothing to run again: the checkout is done.
    pub(crate) fn note_post_checkout_failure(&mut self, root: &str, message: &str) {
        let marker = ctrlgit_core::ops::POST_CHECKOUT_FAILED;
        if root != self.repo_root {
            return;
        }
        let Some((done, rest)) = message.split_once(marker) else {
            return;
        };
        // "<done>, but the post-checkout hook failed. <what else did not happen> The hook said:
        // <its words>."
        let (also, words) = rest
            .split_once(ctrlgit_core::ops::POST_CHECKOUT_HOOK_SAID)
            .unwrap_or((rest, ""));
        // What was done after it (the submodules, the changes stashed back) is no "but"; what
        // is left goes on after "but", from a small letter ("your uncommitted changes …").
        let also = ctrlgit_core::ops::without_checkout_news(also.trim_start_matches('.'));
        let mut chars = also.chars();
        let also = match (chars.next(), chars.next()) {
            (Some(first), Some(second)) if first.is_ascii_uppercase() && second.is_lowercase() => {
                first.to_ascii_lowercase().to_string() + &also[1..]
            }
            _ => also,
        };
        let Some(hook) = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.hooks.get("post-checkout"))
        else {
            return;
        };
        let words = words.trim().trim_end_matches('.');
        let stop = HookStop {
            operation: HookedOperation::Checkout,
            hooks: vec![hook.name.clone()],
            manager: hook.manager,
            tail: ctrlgit_core::hooks::output_tail(words, 3),
        };
        self.hook_notice = Some(HookNotice {
            root: root.to_string(),
            title: format!("{} failed after the checkout", stop.who()),
            detail: Some(if also.is_empty() {
                format!(
                    "{}: the checkout is done; only what the hook does after it (installing, \
                     generating files) may not be.",
                    done.trim()
                )
            } else {
                format!("{}, but {also}", done.trim())
            }),
            stop,
            retry: HookRetry::Nothing,
        });
    }

    /// The note above the graph for a hook that stopped an action with nothing in progress.
    pub(super) fn render_hook_banner(&mut self, ui: &mut egui::Ui) {
        let Some(notice) = self
            .hook_notice
            .clone()
            .filter(|notice| notice.root == self.repo_root)
        else {
            return;
        };
        let busy = self.git_action_running() || self.repo_busy(&self.repo_root);
        let without = without_hooks_offered(&notice, busy);
        ui.add_space(6.0);
        let clicked = hook_note::hook_note(
            ui,
            &notice.title,
            &notice.stop,
            notice.detail.as_deref(),
            without,
            false,
            true,
        );
        match clicked {
            Some(HookNoteClick::WithoutHooks) => {
                self.hook_notice = None;
                self.run_without_hooks(notice.retry, &notice.stop);
            }
            Some(HookNoteClick::OpenFolder) => self.open_hooks_folder(),
            Some(HookNoteClick::ShowOutput) => self.show_git_console(),
            Some(HookNoteClick::Settings) => self.open_hook_settings(),
            Some(HookNoteClick::Dismiss) => self.hook_notice = None,
            None => {}
        }
    }

    /// The note above the graph's retry without hooks, offered by the palette (*Git: Retry
    /// Without Hooks*): what its button runs, or why nothing can run.
    pub(crate) fn hook_retry_offered(&self) -> Option<&'static str> {
        let notice = self
            .hook_notice
            .as_ref()
            .filter(|notice| notice.root == self.repo_root)?;
        without_hooks_offered(notice, false).map(|without| without.label)
    }

    /// *Git: Retry Without Hooks* of the palette: the note's button, from the keyboard.
    pub(crate) fn retry_hook_stop_without_hooks(&mut self) {
        let Some(notice) = self
            .hook_notice
            .clone()
            .filter(|notice| notice.root == self.repo_root)
        else {
            self.set_status("No action stopped by a hook to run again");
            return;
        };
        if matches!(notice.retry, HookRetry::Nothing) {
            self.set_status("The note of the hook offers nothing to run again");
            return;
        }
        if self.git_action_running() || self.repo_busy(&self.repo_root) {
            self.set_status("A Git operation is already running");
            return;
        }
        self.hook_notice = None;
        self.run_without_hooks(notice.retry, &notice.stop);
    }

    fn run_without_hooks(&mut self, retry: HookRetry, stop: &HookStop) {
        match retry {
            HookRetry::Push(PushAgain::Branch {
                request,
                first,
                checked_out,
            }) => {
                if matches!(request, PushRequest::Current) && self.git_action_running() {
                    self.set_status("A Git operation is already running");
                    return;
                }
                self.runs_without_hooks(&self.repo_root.clone(), &request.label());
                // The same push, as asked, its messages and refusals as always; from the same
                // branch, checked on the push's thread.
                self.push_without_hooks_next = Some(HooklessPush {
                    on_branch: request.pushes_head().then_some(checked_out).flatten(),
                });
                let label = request.label();
                if !self.start_push(request, first) {
                    // Never queued: nothing will end to take the mark away.
                    self.ran_without_hooks(&self.repo_root.clone(), &label);
                }
            }
            HookRetry::Push(PushAgain::Tags(names)) => self.push_tags(names, true),
            HookRetry::Again(retryable) => {
                // Only where it failed, checked on its thread first; `pre-rebase` alone skipped
                // when that is the hook that refused it, else every hook (a failure of the
                // latter is never put on a hook).
                let ran_on = retryable.ran_on();
                let pre_rebase_only = skips_pre_rebase_only(stop);
                let label = retryable.label().to_string();
                if !pre_rebase_only {
                    self.runs_without_hooks(&self.repo_root.clone(), &label);
                }
                let started = match retryable {
                    Retryable::Async { label, action, .. } => {
                        if self.git_action_running() {
                            self.set_status("A Git operation is already running");
                            false
                        } else {
                            self.run_git_action_async(label, move |root| {
                                still_where_it_failed(&root, ran_on.as_ref(), label)?;
                                if pre_rebase_only {
                                    ctrlgit_core::git::exec::without_pre_rebase(|| action(root))
                                } else {
                                    ctrlgit_core::git::exec::without_hooks(|| action(root))
                                }
                            });
                            true
                        }
                    }
                    Retryable::Job { label, job, .. } => {
                        let named = label.clone();
                        self.queue_local_job(&label, None, move |root| {
                            still_where_it_failed(root, ran_on.as_ref(), &named)?;
                            if pre_rebase_only {
                                ctrlgit_core::git::exec::without_pre_rebase(|| job(root))
                            } else {
                                ctrlgit_core::git::exec::without_hooks(|| job(root))
                            }
                        })
                    }
                };
                if !started && !pre_rebase_only {
                    // Never queued: nothing will end to take the mark away.
                    self.ran_without_hooks(&self.repo_root.clone(), &label);
                }
            }
            HookRetry::Nothing => {}
        }
    }

    /// Pushes the tags `names` to the remote tags go to (`ops::tag_remote`), one by one; without
    /// hooks when `without_hooks` (after `pre-push` refused them), Git LFS objects uploaded first.
    /// Kept, to push them again without hooks.
    pub(crate) fn push_tags(&mut self, names: Vec<String>, without_hooks: bool) {
        let label = match names.as_slice() {
            [name] => format!("Pushing tag '{name}'"),
            _ => format!("Pushing {} tags", names.len()),
        };
        let follow_up = self.tags_pushed_follow_up(&names);
        self.last_push = Some(LastPush {
            root: self.repo_root.clone(),
            label: label.clone(),
            again: PushAgain::Tags(names.clone()),
        });
        if without_hooks {
            self.runs_without_hooks(&self.repo_root.clone(), &label);
        }
        let queued = self.queue_local_job(&label, follow_up, move |root| {
            let push = || -> Result<String, String> {
                if let [name] = names.as_slice() {
                    return push_tag(root, name)
                        .map(|remote| format!("Pushed tag '{name}' to {remote}"))
                        .map_err(|e| format!("Failed to push tag '{name}': {e}"));
                }
                let pushed = std::sync::atomic::AtomicBool::new(false);
                let message = run_each(&names, "Pushed tags:", |name| {
                    push_tag(root, name)
                        .map(|_| pushed.store(true, std::sync::atomic::Ordering::Relaxed))
                        .map_err(|e| e.to_string())
                });
                // None pushed is a failure: nothing to follow up (the CI of their commits is not
                // read again).
                if pushed.into_inner() {
                    Ok(message)
                } else {
                    Err(message)
                }
            };
            if !without_hooks {
                return push();
            }
            let remote = ctrlgit_core::ops::tag_remote(root).map_err(|e| e.to_string())?;
            let refs: Vec<String> = names
                .iter()
                .map(|name| format!("refs/tags/{name}"))
                .collect();
            ctrlgit_core::ops::upload_lfs_before_push(root, Some(&remote), &refs)
                .map_err(|e| e.to_string())?;
            ctrlgit_core::git::exec::without_hooks(push)
        });
        if without_hooks && !queued {
            self.ran_without_hooks(&self.repo_root.clone(), &label);
        }
    }

    /// *Commit without hooks*: the message put back in the box after the refusal, committed
    /// again with `--no-verify` (every hook off when `prepare-commit-msg` refused it).
    pub(crate) fn commit_without_hooks(&mut self) {
        let state = &self.inspector_state;
        let all_hooks = state
            .commit_hook_stop
            .as_ref()
            .is_some_and(HookStop::needs_all_hooks_off);
        let message = crate::inspector::panel_kit::full_message(
            &state.commit_message,
            &state.commit_description,
        );
        if message.trim().is_empty() {
            self.set_status("Write the commit message first");
            return;
        }
        let (amend, signoff) = (state.amend, state.signoff);
        let state_push_after_commit = state.push_after_commit;
        let gpg_sign = if state.gpg_sign {
            Some(true)
        } else if state.gpg_sign_toggled {
            Some(false)
        } else {
            None
        };
        if let Some(refusal) = self.unfinished_submodule_staged() {
            self.set_status(refusal);
            return;
        }
        self.commit_asked(&message);
        let (summary, description) = crate::inspector::panel_kit::split_message(&message);
        let done = if amend {
            "Last commit amended without hooks"
        } else {
            "Changes committed without hooks"
        };
        // *Push* beside the commit button, as for the commit refused.
        let push = self.branch_shown().filter(|_| {
            state_push_after_commit
                && self
                    .repo_state
                    .as_ref()
                    .is_some_and(crate::inspector::can_push_now)
        });
        let follow_up = JobFollowUp::Commit {
            summary,
            description,
            push,
            from_panel: false,
        };
        self.inspector_state.commit_error = None;
        self.inspector_state.commit_hook_stop = None;
        self.runs_without_hooks(&self.repo_root.clone(), "Committing");
        let asked = crate::inspector::panel_kit::split_message(&message);
        let queued = self.queue_local_job("Committing", Some(follow_up), move |root| {
            ctrlgit_core::ops::commit_changes_without_hooks(
                root, &message, amend, signoff, gpg_sign, all_hooks,
            )
            .map(|()| done.to_string())
            .map_err(|e| format!("Commit failed: {e}"))
        });
        if !queued {
            self.commit_not_started(asked, false);
        }
    }

    /// *Continue without hooks* from the palette: as the operation panel's button, with the
    /// message the panel holds (git's prepared one when the panel never showed).
    pub(crate) fn continue_without_hooks(&mut self) {
        let Some(kind) = self.repo_state.as_ref().and_then(|r| r.operation.clone()) else {
            return;
        };
        let state = &self.inspector_state;
        let message = crate::inspector::panel_kit::full_message(
            &state.operation_summary,
            &state.operation_description,
        );
        let message = (!message.trim().is_empty()).then_some(message);
        self.continue_operation(kind, message, true);
    }

    /// *Open Hooks Folder*: where git finds this repository's hooks (`core.hooksPath`,
    /// `.husky` for husky 9, `.git/hooks`).
    pub(crate) fn open_hooks_folder(&mut self) {
        let folder = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.hooks.folder.clone())
            .unwrap_or_else(|| ".git/hooks".to_string());
        let path = ctrlgit_core::hooks::hook_file(&self.repo_root, &folder);
        if !path.is_dir() {
            self.set_status(format!("The hooks folder '{folder}' does not exist"));
            return;
        }
        self.set_status(format!("Opened the hooks folder '{folder}'"));
        crate::external::open(&self.repaint, path, move |e| {
            format!("Could not open the hooks folder '{folder}': {e}")
        });
    }

    /// Settings → Git & Identity, where *Skip hooks when replaying commits* is.
    pub(crate) fn open_hook_settings(&mut self) {
        self.open_settings_page(crate::settings::SettingsCategory::GitIdentity);
    }

    pub(crate) fn show_git_console(&mut self) {
        self.console_state.is_open = true;
        self.terminal_state.is_open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_actions_that_run_hooks_are_told_by_their_label() {
        for (label, operation) in [
            ("Push", HookedOperation::Push),
            ("Committing", HookedOperation::Commit),
            ("Rewording the last commit", HookedOperation::Commit),
            ("Continue rebase", HookedOperation::RebaseContinue),
            ("Continue drop", HookedOperation::RebaseContinue),
            (
                "Skipping commit 1a2b3c4 of the drop",
                HookedOperation::RebaseContinue,
            ),
            ("Continue cherry-pick", HookedOperation::ReplayContinue),
            ("Commit merge", HookedOperation::ReplayContinue),
            ("Continue patch", HookedOperation::Am),
            ("Pull (rebase)", HookedOperation::Pull),
            ("Rebasing onto 'main'", HookedOperation::RebaseStart),
            ("Interactive rebase", HookedOperation::RebaseStart),
            (
                "\u{E026} Rebase 'topic' onto 'main'",
                HookedOperation::RebaseStart,
            ),
            ("\u{E026} Merge 'topic' into 'main'", HookedOperation::Merge),
            ("Merge branch", HookedOperation::Merge),
            ("Reverting", HookedOperation::Replay),
            ("Force pushing", HookedOperation::Push),
            ("Push to origin/other", HookedOperation::Push),
            ("Pushing tag 'v1'", HookedOperation::Push),
            ("Pushing 3 tags", HookedOperation::Push),
            ("Dropping 1 commit(s)", HookedOperation::RebaseStart),
            ("Dropping 3 commit(s)", HookedOperation::RebaseStart),
            (
                "Skipping commit 1a2b3c4 of the rebase",
                HookedOperation::RebaseContinue,
            ),
            (
                "Skipping this commit of the cherry-pick",
                HookedOperation::ReplayContinue,
            ),
            (
                "Skipping commit 1a2b3c4 of the revert",
                HookedOperation::ReplayContinue,
            ),
            ("Skipping this commit of the patch", HookedOperation::Am),
            ("Skipping this patch", HookedOperation::Am),
        ] {
            assert_eq!(hooked_operation_of(label), Some(operation), "{label}");
        }
        assert_eq!(hooked_operation_of("Fetch all remotes"), None);
        assert_eq!(hooked_operation_of("Stash"), None);
        assert_eq!(hooked_operation_of("Drop stash"), None);
        assert_eq!(hooked_operation_of("Skipping worktree"), None);
        // An older commit's message is rewritten without git running a hook.
        assert_eq!(hooked_operation_of("Rewording commit"), None);
        assert_eq!(noun(HookedOperation::Replay, "Reverting"), "the revert");
        assert_eq!(
            noun(HookedOperation::RebaseContinue, "Continue drop"),
            "the drop"
        );
        // A cherry-pick of the graph is a rebase for git (D27), said as a cherry-pick.
        for label in [
            super::super::conflicts::PICK_CONTINUE,
            "Skipping commit 1a2b3c4 of the commits picked",
        ] {
            assert_eq!(
                hooked_operation_of(label),
                Some(HookedOperation::RebaseContinue),
                "{label}"
            );
            assert_eq!(
                noun(HookedOperation::RebaseContinue, label),
                "the cherry-pick"
            );
        }
        assert_eq!(
            noun(
                HookedOperation::RebaseContinue,
                "Skipping commit 1a2b3c4 of the drop"
            ),
            "the drop"
        );
        assert_eq!(
            noun(HookedOperation::RebaseContinue, "Continue rebase"),
            "the rebase"
        );
        for (label, said) in [
            ("Push", "the push"),
            ("Force pushing", "the force push"),
            ("Push to origin/other", "the push to 'origin/other'"),
            ("Pushing tag 'v1'", "the push of tag 'v1'"),
            ("Pushing 3 tags", "the push of the tags"),
        ] {
            assert_eq!(noun(HookedOperation::Push, label), said);
        }
        assert_eq!(hooked_operation_of("Publish branch"), None);
        assert_eq!(
            noun(HookedOperation::RebaseStart, "Dropping 2 commit(s)"),
            "the drop"
        );
        assert_eq!(
            noun(HookedOperation::ReplayContinue, "Commit merge"),
            "the merge"
        );
    }
}
