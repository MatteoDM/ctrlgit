//! A push of the current branch the remote refused because it has commits the branch hasn't
//! (*non-fast-forward*, *fetch first*) is explained on the push's own thread
//! ([`explain`]: `ops::fetch_push_target`, then `ops::explain_push_refusal`), and the answer
//! picks the dialog:
//!
//! - the branch was rewritten here (amend, reword, rebase, reset, undo): **Force Push**,
//!   whose main button force-pushes with a lease on the commit it lists — a pull would
//!   bring the old version back;
//! - the user's own commits the branch never had (another computer, a branch created again): the
//!   same dialog with *Pull* first, replacing confirmed in *Confirm Force Push*;
//! - someone else's commits: **Push Rejected**, with *Pull* first and those commits listed.
//!
//! The job's error carries only a number ([`MARK`]); the explanation waits here until the app
//! takes it ([`take`]). Read once per refused push, never per frame.

use super::*;
use ctrlgit_core::ops::PushRefusal;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Between git's message and the number of the explanation.
const MARK: &str = "\u{1}ctrlgit-push-refusal\u{1}";

static EXPLAINED: Mutex<Vec<(u64, PushRefusal)>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

/// `error`, from a push of the current branch: when it is a rejection a pull could resolve, the
/// commits only the remote has are read (the remote branch fetched first)
/// and their explanation is kept for [`take`]. Any other error, or one that could not be
/// explained, is returned as it is: *Push Rejected* then opens as before.
pub(crate) fn explain(root: &str, error: String) -> String {
    if !is_push_rejection(&error) {
        return error;
    }
    let Some(branch) = ctrlgit_core::ops::current_branch_name(root) else {
        return error;
    };
    // The remote-tracking branch may be behind the remote — *fetch first*, but also a
    // *non-fast-forward* whose new commits came here through another branch — and an
    // explanation of a version the remote no longer has would hide them: the remote branch is
    // fetched first, and a rejection that could not be fetched is left unexplained.
    if let Err(fetch_error) = ctrlgit_core::ops::fetch_push_target(root, &branch) {
        log::warn!("fetching the remote branch after a refused push failed: {fetch_error}");
        return error;
    }
    match ctrlgit_core::ops::explain_push_refusal(root, &branch) {
        Ok(refusal) => {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let mut explained = EXPLAINED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if explained.len() >= 8 {
                explained.remove(0);
            }
            explained.push((id, refusal));
            format!("{error}{MARK}{id}")
        }
        Err(explain_error) => {
            log::warn!("explaining a refused push failed: {explain_error}");
            error
        }
    }
}

/// The explanation [`explain`] kept for `error`, taken: a second call gives `None`.
pub(crate) fn take(error: &str) -> Option<PushRefusal> {
    let (_, id) = error.split_once(MARK)?;
    let id: u64 = id.trim().parse().ok()?;
    let mut explained = EXPLAINED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let at = explained.iter().position(|(kept, _)| *kept == id)?;
    Some(explained.remove(at).1)
}

/// `error` without the number [`explain`] added.
pub(crate) fn readable(error: &str) -> &str {
    error.split_once(MARK).map_or(error, |(said, _)| said)
}

impl CtrlGitApp {
    /// The push of the branch checked out (the toolbar, the *Repository* and branch menus, the
    /// palette). When the refresh found it rewritten here ([`Self::rewritten_here`]),
    /// **Force Push** opens at once and nothing runs: the dialog, which lists
    /// what leaves the remote, is the confirmation. Otherwise
    /// `git push`, whose refusal is explained ([`explain`]).
    pub(crate) fn push_current(&mut self) {
        match self.rewritten_here().cloned() {
            Some(refusal) => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::ReplaceRemote {
                        root: self.repo_root.clone(),
                        refusal,
                        pull: self.configured_pull(),
                        sent: None,
                    },
                );
            }
            None => {
                self.start_push(PushRequest::Current, SubmodulesFirst::Check);
            }
        }
    }

    /// What the last full refresh found of the branch checked out rewritten here after it was
    /// pushed (`RepoState::rewritten_here`), while that branch is still checked out.
    pub(crate) fn rewritten_here(&self) -> Option<&PushRefusal> {
        let repo = self.repo_state.as_ref()?;
        repo.rewritten_here
            .as_ref()
            .filter(|rewritten| repo.branch.as_deref() == Some(rewritten.branch.as_str()))
    }
}

/// What a replacing force push says when git refused it: when the remote branch moved since it
/// was last fetched (*stale info*), it is fetched now, so that the toolbar and the next push see
/// what is new there instead of offering the same replacement again.
pub(crate) fn replace_failed(root: &str, branch: &str, remote_branch: &str, error: &str) -> String {
    // Another branch checked out since: said as every such refusal is, not as a failure.
    if error == ctrlgit_core::ops::no_longer_checked_out(branch).to_string() {
        return error.to_string();
    }
    if !error.contains("stale info") {
        return format!("Force push failed: {error}");
    }
    let refusal = match ctrlgit_core::ops::fetch_push_target(root, branch) {
        Ok(()) => format!(
            "{}'{remote_branch}' changed since it was last fetched. It is fetched now: push again to see what is new there",
            ctrlgit_core::ops::NOTHING_PUSHED
        ),
        Err(fetch_error) => {
            log::warn!("fetching '{remote_branch}' after a stale lease failed: {fetch_error}");
            format!(
                "{}'{remote_branch}' changed since it was last fetched. Fetch, then push again to see what is new there",
                ctrlgit_core::ops::NOTHING_PUSHED
            )
        }
    };
    // A tag `push.followTags` sent in the same push is on the remote all the same (the targeted
    // review of 0.33, I1).
    ctrlgit_core::ops::refusal_after_what_was_sent(error, refusal)
}

/// How the message of *Integrate and Replace* stopped on a conflict starts: said as it is, not as
/// the generic "Stopped on N conflicted files", which would leave out the push that follows.
pub(crate) const INTEGRATE_STOPPED: &str = "Integrating stopped on a conflict";

/// How the message of *Integrate and Replace* starts when the commits are re-applied but the
/// force push failed: a `pre-push` hook that refused it is then the push's, not the
/// cherry-pick's (`hooks::CtrlGitApp::hook_stop_for`).
pub(crate) const INTEGRATED_NOT_PUSHED: &str = "Their commits are re-applied on '";

/// *Integrate and Replace* on the push's thread: `commits` re-applied on `branch`, then
/// `remote_branch` replaced, leased on `tip`. A conflict leaves the cherry-pick to resolve and
/// continue as any other; the next push then offers to replace (the commits are known as
/// re-applied).
pub(crate) fn integrate(
    root: &str,
    branch: &str,
    remote_branch: &str,
    tip: &str,
    commits: &[String],
) -> Result<String, String> {
    use ctrlgit_core::ops::IntegrateError;
    match ctrlgit_core::ops::integrate_and_replace(root, branch, commits, tip) {
        Ok(()) => Ok(format!(
            "Re-applied {} commit(s) on '{branch}' and replaced '{remote_branch}' with it (force push with lease)",
            commits.len()
        )),
        Err(IntegrateError::Picking(error)) => Err({
            let picking = ctrlgit_core::git::gitdir::detect_operation(std::path::Path::new(root))
                .as_deref()
                == Some("cherry-pick");
            let conflicted = || {
                ctrlgit_core::git::exec::git_exec(root, &["diff", "--name-only", "--diff-filter=U"])
                    .is_ok_and(|paths| !paths.trim().is_empty())
            };
            if picking && conflicted() {
                format!(
                    "{INTEGRATE_STOPPED}: resolve it (Resolve Conflicts) and continue the cherry-pick, then push '{branch}' again to replace '{remote_branch}'"
                )
            } else if picking {
                // Stopped with nothing in conflict (a `prepare-commit-msg` hook): git's words,
                // for the hook note.
                // CtrlGit's sentence, then git's after ": ": the hook note shows only the
                // hook's lines (`hooks::output_tail`).
                format!(
                    "Integrate and Replace stopped while re-applying their commits (continue the cherry-pick, then push '{branch}' again to replace '{remote_branch}'): {error}"
                )
            } else {
                format!("Integrate and Replace failed: {error}")
            }
        }),
        Err(IntegrateError::Pushing(error)) => Err(format!(
            "{INTEGRATED_NOT_PUSHED}{branch}', but: {}",
            replace_failed(root, branch, remote_branch, &error.to_string())
        )),
    }
}

/// "abc1234 wip 3 — Matteo", for the lists of the dialogs.
pub(crate) fn commit_line(commit: &ctrlgit_core::ops::RemoteOnlyCommit) -> String {
    let short = &commit.id[..commit.id.len().min(7)];
    format!("{short}  {} — {}", commit.summary, commit.author)
}

/// `commit_line`, with why it is listed: already re-applied in `branch`, the user's own never
/// in `branch` here, or someone else's the branch had and dropped (pulled, then reset away).
pub(crate) fn annotated_line(commit: &ctrlgit_core::ops::RemoteOnlyCommit, branch: &str) -> String {
    let line = commit_line(commit);
    if commit.reapplied {
        return format!("{line}  (already re-applied in '{branch}')");
    }
    match (commit.mine, commit.had) {
        (true, false) => format!("{line}  (yours, never in '{branch}' here)"),
        (false, true) => format!("{line}  (you had it, then dropped it)"),
        _ => line,
    }
}

/// The sentence of a force push confirmation that names what it deletes from the remote: the
/// commits that are someone else's or that the branch never had.
pub(crate) fn force_reason(refusal: &PushRefusal) -> String {
    let listed: Vec<&ctrlgit_core::ops::RemoteOnlyCommit> = refusal
        .remote_only
        .iter()
        .filter(|c| !c.replaced_safely())
        .collect();
    let named: Vec<String> = listed
        .iter()
        .take(3)
        .map(|c| format!("'{}' by {}", c.summary, c.author))
        .collect();
    let more = if listed.len() > 3 || refusal.more {
        " and more"
    } else {
        ""
    };
    let dropped = listed.iter().any(|c| c.had);
    let lease = if dropped {
        " Force Push with Lease lets through the ones you had and dropped."
    } else {
        ""
    };
    format!(
        "A force push deletes from '{}' {} commit(s) that are someone else's or that '{}' never had: {}{more}.{lease}",
        refusal.remote_branch,
        listed.len(),
        refusal.branch,
        named.join(", ")
    )
}

/// The *Pull* of *Push Rejected* and *Force Push*: into `branch`, the one the
/// dialog named, only while it is still checked out (code review of 2026-11-25, C2: a checkout
/// queued behind the push made it pull into another branch). `HEAD`: a refusal that named none.
pub(super) fn pull_into(
    root: &str,
    branch: &str,
    mode: ctrlgit_core::ops::PullMode,
    options: ctrlgit_core::ops::PullOptions,
) -> Result<String, String> {
    if branch != "HEAD" && ctrlgit_core::ops::current_branch_name(root).as_deref() != Some(branch) {
        return Err(format!(
            "Nothing was pulled: '{branch}' is no longer checked out. Check it out and pull again."
        ));
    }
    ctrlgit_core::ops::pull(root, mode, options)
        .map(|left| left.after("Pulled: push again to publish your commits".to_string()))
        .map_err(|e| super::failed("Pull failed", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal() -> PushRefusal {
        PushRefusal {
            branch: "feature".into(),
            remote_branch: "origin/feature".into(),
            tip: "abc".into(),
            remote_only: Vec::new(),
            more: false,
            ahead: 0,
        }
    }

    #[test]
    fn an_explanation_is_taken_once_and_never_shown() {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        EXPLAINED.lock().unwrap().push((id, refusal()));
        let error = format!("! [rejected] feature -> feature (non-fast-forward){MARK}{id}");
        assert!(is_push_rejection(&error));
        assert_eq!(
            readable(&error),
            "! [rejected] feature -> feature (non-fast-forward)"
        );
        assert_eq!(take(&error), Some(refusal()));
        assert_eq!(take(&error), None);
    }

    #[test]
    fn other_errors_are_left_as_they_are() {
        let error = "fatal: unable to access the remote".to_string();
        assert_eq!(explain("/nonexistent", error.clone()), error);
    }
}
