//! A repository hook (husky, lefthook, commitlint, a JIRA `commit-msg`...) that stops what
//! CtrlGit asked git to do is said where the user is looking, in line and in the warning
//! colour, with the way on (docs/reviews/PIANO_DISCARD_DROP_HOOKS.md, phase 3):
//!
//! - an operation left in progress (rebase, cherry-pick, revert, merge, patch): the operation
//!   panel's warning, with **Continue without hooks** (`InspectorState::hook_stop`);
//! - a refused commit: **Commit without hooks** in the commit's error note
//!   (`InspectorState::commit_hook_stop`);
//! - a push refused by `pre-push`, a rebase or pull refused by `pre-rebase`, a revert stopped with
//!   nothing in progress: a note above the graph ([`HookNotice`]) with **Push without hooks** or
//!   **Retry without hooks**, which runs the same action again with every hook skipped
//!   (`git::exec::without_hooks`);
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
pub(crate) type AsyncAction = Arc<dyn Fn(String) -> Result<(), String> + Send + Sync>;
/// A job of the repository's queue that can run again without hooks.
pub(crate) type JobAction = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// The last action started that a hook may refuse before anything is in progress (`pre-rebase`
/// on a rebase or `git pull --rebase`), kept to run it again without hooks.
#[derive(Clone)]
pub(crate) enum Retryable {
    Async {
        root: String,
        label: &'static str,
        action: AsyncAction,
    },
    Job {
        root: String,
        label: String,
        job: JobAction,
    },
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
}

/// What the note above the graph offers to do without hooks.
#[derive(Clone)]
pub(crate) enum HookRetry {
    /// `git push --no-verify` (Git LFS objects uploaded first).
    Push,
    Again(Retryable),
    /// Nothing to run again: only the folder and the output.
    Nothing,
}

/// A hook that stopped an action with nothing left in progress: the note above the graph.
#[derive(Clone)]
pub(crate) struct HookNotice {
    pub root: String,
    /// "the push", "Rebasing onto 'main'".
    pub what: String,
    pub stop: HookStop,
    pub retry: HookRetry,
}

/// Which hooks the action `label` runs (the labels of `run_git_action_async` and the queued
/// jobs); `None` for one no hook can stop.
pub(crate) fn hooked_operation_of(label: &str) -> Option<HookedOperation> {
    // The drop menu's labels start with its icon.
    let label = label.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let lower = label.to_ascii_lowercase();
    Some(match label {
        "Push" | "Committing and pushing" => HookedOperation::Push,
        // The last commit's message changed with `git commit --amend` (an older one's is
        // rewritten without git running a hook).
        "Committing" | "Rewording the last commit" => HookedOperation::Commit,
        "Continue rebase" => HookedOperation::RebaseContinue,
        "Continue cherry-pick" | "Continue revert" | "Commit merge" => {
            HookedOperation::ReplayContinue
        }
        "Continue patch" => HookedOperation::Am,
        _ if lower.starts_with("pull") => HookedOperation::Pull,
        // A skipped commit, then git goes on with the next one, which a hook may stop as a
        // continue's (`Skipping commit 1a2b3c4 of the rebase`).
        _ if lower.starts_with("skipping ") && lower.ends_with(" of the rebase") => {
            HookedOperation::RebaseContinue
        }
        _ if lower.starts_with("skipping ")
            && (lower.ends_with(" of the cherry-pick") || lower.ends_with(" of the revert")) =>
        {
            HookedOperation::ReplayContinue
        }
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
        HookedOperation::Push => "the push".into(),
        HookedOperation::Pull => "the pull".into(),
        HookedOperation::Commit if label.starts_with("Reword") => "the reword".into(),
        HookedOperation::Commit => "the commit".into(),
        HookedOperation::Merge => "the merge".into(),
        HookedOperation::RebaseStart if lower.starts_with("dropping ") => "the drop".into(),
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

impl CtrlGitApp {
    /// [`CtrlGitApp::run_git_action_async`] for an action a hook may refuse before anything is
    /// in progress: kept, to run it again without hooks.
    pub(crate) fn run_git_action_retryable(
        &mut self,
        label: &'static str,
        action: impl Fn(String) -> Result<(), String> + Send + Sync + 'static,
    ) {
        if self.git_action_running() {
            // Refused by `run_git_action_async`: nothing to keep.
            self.set_status("A Git operation is already running");
            return;
        }
        let action: AsyncAction = Arc::new(action);
        self.retryable = Some(Retryable::Async {
            root: self.repo_root.clone(),
            label,
            action: action.clone(),
        });
        self.run_git_action_async(label, move |root| action(root));
    }

    /// [`CtrlGitApp::queue_local_job`] for a job a hook may refuse before anything is in
    /// progress: kept, to run it again without hooks.
    pub(crate) fn queue_retryable_job(
        &mut self,
        label: &str,
        job: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    ) -> bool {
        let job: JobAction = Arc::new(job);
        self.retryable = Some(Retryable::Job {
            root: self.repo_root.clone(),
            label: label.to_string(),
            job: job.clone(),
        });
        self.queue_local_job(label, None, move |root| job(root))
    }

    /// A pull in `mode`, which `pre-rebase` (a pull that rebases) may refuse.
    pub(crate) fn start_pull(
        &mut self,
        mode: ctrlgit_core::ops::PullMode,
        options: ctrlgit_core::ops::PullOptions,
    ) {
        self.run_git_action_retryable(mode.label(), move |root| {
            pull(&root, mode, options).map_err(|e| e.to_string())
        });
    }

    /// The hook that most likely stopped the action `label` of this repository, which failed
    /// with `error`; `conflicts` as read after it. From the hooks the refresh read.
    pub(crate) fn hook_stop_for(
        &self,
        label: &str,
        error: &str,
        conflicts: Option<&[String]>,
    ) -> Option<HookStop> {
        let operation = hooked_operation_of(label)?;
        // *Skip hooks when replaying commits* ran it without them.
        let replayed = matches!(
            operation,
            HookedOperation::Replay
                | HookedOperation::RebaseStart
                | HookedOperation::RebaseContinue
        ) || operation == HookedOperation::ReplayContinue && label != "Commit merge";
        if replayed && ctrlgit_core::git::exec::skip_hooks_when_replaying() {
            return None;
        }
        let repo = self.repo_state.as_ref()?;
        let conflicted = conflicts.is_some_and(|paths| !paths.is_empty());
        ctrlgit_core::hooks::hook_stop(operation, error, &repo.hooks, conflicted)
    }

    /// Forgets the hook that stopped the operation in progress once a read of the repository
    /// (`repo`, just read) says no operation is: from a read, never from the state drawn, which
    /// may predate an operation a hook stopped as it started.
    pub(crate) fn forget_hook_stop_when_over(&mut self, repo: &ctrlgit_core::types::RepoState) {
        if repo.operation.is_none() {
            self.inspector_state.hook_stop = None;
        }
    }

    /// Notes that the action `label` of this repository runs without hooks: a failure of it is
    /// never put on a hook.
    pub(crate) fn runs_without_hooks(&mut self, label: &str) {
        self.hooks_off
            .push((self.repo_root.clone(), label.to_string()));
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
        let status = format!(
            "{} stopped {what}: skip the hooks this once, or change them in their folder",
            stop.who()
        );
        // One look at the disk, once, after the failure: is something left in progress?
        let in_progress =
            ctrlgit_core::git::gitdir::detect_operation(std::path::Path::new(&self.repo_root))
                .filter(|kind| kind != "bisect");
        if in_progress.is_some() {
            self.hook_notice = None;
            self.inspector_state.hook_stop = Some(stop);
            // The panel is where the operation is finished: shown, not a commit's details.
            self.show_working_changes();
            return status;
        }
        let retry = match stop.operation {
            HookedOperation::Push if label == "Push" => HookRetry::Push,
            _ => match self.retryable.clone() {
                Some(retryable) if retryable.is(&self.repo_root, label) => {
                    HookRetry::Again(retryable)
                }
                _ => HookRetry::Nothing,
            },
        };
        self.hook_notice = Some(HookNotice {
            root: self.repo_root.clone(),
            what,
            stop,
            retry,
        });
        status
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
        let title = format!("{} stopped {}", notice.stop.who(), notice.what);
        let busy = self.git_action_running() || self.repo_busy(&self.repo_root);
        let without = match &notice.retry {
            HookRetry::Push => Some(WithoutHooks {
                label: "Push without hooks",
                tooltip: "Push this once without the pre-push hook (git push --no-verify); when \
                          the repository uses Git LFS, its files are uploaded first (git lfs \
                          push). The hook stays in the repository.",
                enabled: !busy,
            }),
            HookRetry::Again(_) => Some(WithoutHooks {
                label: "Retry without hooks",
                tooltip: "Run it again, this once without the repository's hooks. The hooks stay \
                          in the repository.",
                enabled: !busy,
            }),
            HookRetry::Nothing => None,
        };
        ui.add_space(6.0);
        let clicked = hook_note::hook_note(ui, &title, &notice.stop, without, false, true);
        match clicked {
            Some(HookNoteClick::WithoutHooks) => {
                self.hook_notice = None;
                self.run_without_hooks(notice.retry);
            }
            Some(HookNoteClick::OpenFolder) => self.open_hooks_folder(),
            Some(HookNoteClick::ShowOutput) => self.show_git_console(),
            Some(HookNoteClick::Settings) => self.open_hook_settings(),
            Some(HookNoteClick::Dismiss) => self.hook_notice = None,
            None => {}
        }
    }

    fn run_without_hooks(&mut self, retry: HookRetry) {
        match retry {
            HookRetry::Push => {
                if self.git_action_running() {
                    self.set_status("A Git operation is already running");
                    return;
                }
                self.runs_without_hooks("Push");
                // A rejection is explained as after any push (`push_refusal`).
                self.run_git_action_async("Push", |root| {
                    ctrlgit_core::ops::push_without_hooks(&root)
                        .map_err(|error| super::push_refusal::explain(&root, error.to_string()))
                });
            }
            HookRetry::Again(Retryable::Async { label, action, .. }) => {
                if self.git_action_running() {
                    self.set_status("A Git operation is already running");
                    return;
                }
                self.runs_without_hooks(label);
                self.run_git_action_async(label, move |root| {
                    ctrlgit_core::git::exec::without_hooks(|| action(root))
                });
            }
            HookRetry::Again(Retryable::Job { label, job, .. }) => {
                self.runs_without_hooks(&label);
                if !self.queue_local_job(&label, None, move |root| {
                    ctrlgit_core::git::exec::without_hooks(|| job(root))
                }) {
                    self.ran_without_hooks(&self.repo_root.clone(), &label);
                }
            }
            HookRetry::Nothing => {}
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
        self.record_commit_message(&message);
        let (summary, description) = crate::inspector::panel_kit::split_message(&message);
        let done = if amend {
            "Last commit amended without hooks"
        } else {
            "Changes committed without hooks"
        };
        // *Push* beside the commit button, as for the commit refused.
        let push = state_push_after_commit
            && self
                .repo_state
                .as_ref()
                .is_some_and(crate::inspector::can_push_now);
        let follow_up = JobFollowUp::Commit {
            summary,
            description,
            push,
        };
        self.inspector_state.commit_message.clear();
        self.inspector_state.commit_description.clear();
        self.inspector_state.commit_error = None;
        self.inspector_state.commit_hook_stop = None;
        self.runs_without_hooks("Committing");
        self.queue_local_job("Committing", Some(follow_up), move |root| {
            ctrlgit_core::ops::commit_changes_without_hooks(
                root, &message, amend, signoff, gpg_sign, all_hooks,
            )
            .map(|()| done.to_string())
            .map_err(|e| format!("Commit failed: {e}"))
        });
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
            noun(HookedOperation::RebaseStart, "Dropping 2 commit(s)"),
            "the drop"
        );
        assert_eq!(
            noun(HookedOperation::ReplayContinue, "Commit merge"),
            "the merge"
        );
    }
}
