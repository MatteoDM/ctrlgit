//! Every push of the parent repository goes through [`CtrlGitApp::start_push`]: before git sends
//! anything, the job checks (`ops::unpushed_submodules`, on the push's own thread, only when a
//! push is asked) that the submodule commits the pushed commits record are on a remote of the
//! submodule. When some are not, nothing is pushed and **Submodule Commits Not Pushed** asks:
//! push the submodules first, push anyway, or cancel — naming each submodule, its commit and
//! where its branch pushes, and the submodules of those submodules that would be published
//! without a commit of theirs (deepest first, the order they are pushed in; not below a submodule
//! whose own configuration leaves it to git, `ops::unpushed_submodules`). The user's `push.recurseSubmodules` / `submodule.recurse` leave it to
//! git, which then pushes, refuses or ignores them as configured.

use super::*;
use ctrlgit_core::types::UnpushedSubmodule;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// What a push sends, kept so that the question can run it again once answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushRequest {
    /// The current branch, as `git push` (toolbar, menus, palette, Commit and Push).
    Current,
    /// The current branch forced (`--force`, `--force-with-lease`), from *Force Push…*.
    Force { branch: String, flag: String },
    /// The current branch over its remote branch, leased on `tip`: the commit the user saw listed
    /// in *Force Push* (`ops::push_replacing`).
    Replace {
        branch: String,
        remote_branch: String,
        tip: String,
    },
    /// *Integrate and Replace*: `commits` (someone else's, pushed on top of the old version)
    /// re-applied on the current branch, then the remote branch replaced, leased on `tip`
    /// (`ops::integrate_and_replace`).
    Integrate {
        branch: String,
        remote_branch: String,
        tip: String,
        commits: Vec<String>,
    },
    /// *Push To…*: the current branch to `remote`/`target`.
    To {
        remote: String,
        target: String,
        set_upstream: bool,
    },
    /// A local branch dropped on a remote one (`label` is the drop menu's entry).
    Branch {
        label: String,
        local: String,
        remote: String,
        target: String,
        set_upstream: bool,
        force: bool,
    },
    /// *Publish and Create*: the head of a pull request pushed before it is asked for.
    PullRequestHead {
        local: String,
        remote: String,
        target: String,
        set_upstream: bool,
    },
}

impl PushRequest {
    /// The label its push runs under (the job queue, the Git Console, the hook note).
    pub(crate) fn label(&self) -> String {
        match self {
            PushRequest::Current => "Push".to_string(),
            PushRequest::Replace { .. } | PushRequest::Force { .. } => "Force pushing".to_string(),
            PushRequest::Integrate { .. } => "Integrating".to_string(),
            PushRequest::To { remote, target, .. } => format!("Push to {remote}/{target}"),
            PushRequest::Branch { label, .. } => label.clone(),
            PushRequest::PullRequestHead { .. } => {
                create_pull_request::PUBLISH_FOR_PULL_REQUEST.to_string()
            }
        }
    }

    /// Whether it replaces the remote branch with a lease (`--force-with-lease`): git refuses
    /// when the remote branch moved since.
    pub(crate) fn leases(&self) -> bool {
        match self {
            PushRequest::Replace { .. } => true,
            PushRequest::Force { flag, .. } => {
                matches!(flag.as_str(), "forceWithLease" | "--force-with-lease")
            }
            PushRequest::Branch { force, .. } => *force,
            _ => false,
        }
    }

    /// Whether it pushes the branch checked out (`git push` from HEAD), not one it names.
    pub(crate) fn pushes_head(&self) -> bool {
        matches!(
            self,
            PushRequest::Current | PushRequest::Force { .. } | PushRequest::To { .. }
        )
    }

    /// Whether it replaces the remote branch (`--force-with-lease`, `--force`).
    pub(crate) fn forces(&self) -> bool {
        match self {
            PushRequest::Replace { .. } | PushRequest::Force { .. } => true,
            PushRequest::Branch { force, .. } => *force,
            _ => false,
        }
    }

    /// The local branch (`None`: the current one) and the remote (`None`: where `git push`
    /// sends it) the check looks at.
    fn branch_and_remote(&self) -> (Option<&str>, Option<&str>) {
        match self {
            PushRequest::Current
            | PushRequest::Force { .. }
            | PushRequest::Replace { .. }
            | PushRequest::Integrate { .. } => (None, None),
            PushRequest::To { remote, .. } => (None, Some(remote)),
            PushRequest::Branch { local, remote, .. }
            | PushRequest::PullRequestHead { local, remote, .. } => (Some(local), Some(remote)),
        }
    }
}

/// What the push does about submodule commits no remote has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmodulesFirst {
    /// Look, and ask when some are missing (every push the user starts).
    Check,
    /// Push the submodules' branches first, then this push (*Push Submodules First*).
    Push,
    /// Push without looking (*Push Anyway*).
    Skip,
}

/// Between the sentence a job's error says and what the question needs to open.
const QUESTION: &str = "\u{1}ctrlgit-submodules-not-pushed\u{1}";

/// The questions push jobs ended with, waiting for the app that started them to take them
/// ([`question_of`]): the job's error only carries the number. A handful at most; one never
/// taken (its repository closed meanwhile) goes when newer ones come.
type Asked = (u64, PushRequest, Vec<UnpushedSubmodule>, Option<String>);

/// A question taken by [`question_of`]: the push, the submodules it asks about, and the branch
/// checked out when it was asked, which a push of the branch checked out is bound to.
pub(crate) type Question = (PushRequest, Vec<UnpushedSubmodule>, Option<String>);
static ASKED: Mutex<Vec<Asked>> = Mutex::new(Vec::new());
static NEXT_QUESTION: AtomicU64 = AtomicU64::new(1);

/// The error a push job ends with when submodule commits are missing: a sentence, then the
/// number of what the question needs, which [`question_of`] takes back.
fn question(
    request: &PushRequest,
    missing: &[UnpushedSubmodule],
    on_branch: Option<String>,
) -> String {
    let id = NEXT_QUESTION.fetch_add(1, Ordering::Relaxed);
    let mut asked = ASKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if asked.len() >= 16 {
        asked.remove(0);
    }
    asked.push((id, request.clone(), missing.to_vec(), on_branch));
    format!("{}{QUESTION}{id}", not_pushed_sentence(missing))
}

/// The request, the submodules and the branch of a job's error made by [`question`], taken: a
/// second call with the same error gives `None`.
pub(crate) fn question_of(error: &str) -> Option<Question> {
    let (_, id) = error.split_once(QUESTION)?;
    let id: u64 = id.parse().ok()?;
    let mut asked = ASKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let at = asked.iter().position(|(asked_id, ..)| *asked_id == id)?;
    let (_, request, missing, on_branch) = asked.remove(at);
    Some((request, missing, on_branch))
}

/// Whether a job's error is a [`question`].
pub(crate) fn is_question(error: &str) -> bool {
    error.contains(QUESTION)
}

/// A job's error said to the user: the sentence of a [`question`], other errors as they are.
pub(crate) fn readable(error: &str) -> &str {
    error.split_once(QUESTION).map_or(error, |(said, _)| said)
}

fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}

/// "Nothing was pushed: commit abc1234 of submodule 'deps/lib' is on none of its remotes"; the
/// submodules that could not be checked are left out, and a check that could not run at all
/// ([`check_failed`]) is said as such.
fn not_pushed_sentence(missing: &[UnpushedSubmodule]) -> String {
    if let Some(why) = whole_check_failed(missing) {
        return format!(
            "Nothing was pushed: the submodules could not be checked before the push ({why})"
        );
    }
    let named: Vec<String> = missing
        .iter()
        .filter(|s| s.unchecked.is_none())
        .map(|s| {
            let commit = s.commits.first().map(|c| short(c)).unwrap_or_default();
            format!("{commit} of submodule '{}'", s.path)
        })
        .collect();
    format!(
        "Nothing was pushed: commit {} is on no remote of the submodule",
        named.join(", ")
    )
}

/// The question's one entry when the whole check could not run: no path, and why.
fn check_failed(why: String) -> UnpushedSubmodule {
    UnpushedSubmodule {
        path: String::new(),
        commits: Vec::new(),
        branch: None,
        remote: None,
        unchecked: Some(why),
    }
}

/// Why the whole check could not run, when `missing` is [`check_failed`]'s.
fn whole_check_failed(missing: &[UnpushedSubmodule]) -> Option<&str> {
    match missing {
        [only] if only.path.is_empty() => only.unchecked.as_deref(),
        _ => None,
    }
}

/// What the check and the submodules' push do before the parent is pushed, on the push's
/// thread. `Ok` lets the push go on (with what was pushed first, if anything). A submodule that
/// can't be read is passed, as git's check passes it, and named in the question when another one
/// asks it; a check that can't run at all asks too, never pushing as if there were no check (code
/// review 2026-11-26, A2).
fn before_push(
    root: &str,
    request: &PushRequest,
    first: SubmodulesFirst,
) -> Result<Option<String>, String> {
    if first == SubmodulesFirst::Skip {
        return Ok(None);
    }
    let (branch, remote) = request.branch_and_remote();
    // *Push Anyway* and *Push Submodules First* push what was asked about: a push of the branch
    // checked out goes on only from this branch (code review of 2026-11-25, B24).
    let on_branch = || {
        request
            .pushes_head()
            .then(|| ctrlgit_core::ops::current_branch_name(root))
            .flatten()
    };
    let missing = match ctrlgit_core::ops::unpushed_submodules(root, branch, remote) {
        Ok(missing) => missing,
        Err(error) => {
            log::warn!("checking the submodules before a push failed: {error}");
            let why = error
                .to_string()
                .trim_start_matches("Git error: ")
                .trim()
                .to_string();
            if first == SubmodulesFirst::Check {
                return Err(question(request, &[check_failed(why)], on_branch()));
            }
            return Err(not_pushed_sentence(&[check_failed(why)]));
        }
    };
    if missing.iter().all(|s| s.unchecked.is_some()) {
        return Ok(None);
    }
    if first == SubmodulesFirst::Check {
        return Err(question(request, &missing, on_branch()));
    }
    // A failure says it was the submodule's (`is_submodule_push_failure`): never the parent's
    // *Push Rejected*, *Where to Push?* or LFS locks.
    let pushed =
        ctrlgit_core::ops::push_submodules(root, &missing).map_err(|error| error.to_string())?;
    // What the submodules' push left missing (a hook that accepted nothing, a branch moved
    // meanwhile) is still missing: the parent is not pushed.
    if let Ok(still) = ctrlgit_core::ops::unpushed_submodules(root, branch, remote)
        && still.iter().any(|s| s.unchecked.is_none())
    {
        return Err(format!(
            "{pushed}, but {}",
            not_pushed_sentence(&still).replacen("Nothing was pushed: ", "", 1)
        ));
    }
    Ok(Some(pushed))
}

/// Runs `push` as asked: as always, or this once without the repository's hooks (`off`, after
/// a `pre-push` refusal), the Git LFS objects of `refs` uploaded to `remote` first, which the
/// skipped hook would have done (`ops::upload_lfs_before_push`).
fn hooks_as_asked<T>(
    off: &Option<super::hooks::HooklessPush>,
    root: &str,
    remote: Option<&str>,
    refs: &[String],
    push: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    if off.is_none() {
        return push();
    }
    ctrlgit_core::ops::upload_lfs_before_push(root, remote, refs).map_err(|e| e.to_string())?;
    ctrlgit_core::git::exec::without_hooks(push)
}

/// A push of the branch checked out that was asked for one branch goes on only from it, never
/// from one checked out since: run again without hooks after the branch was refused, or answered
/// in *Submodule Commits Not Pushed*. Checked first, before the submodules' check or push.
fn still_on_branch(on_branch: Option<&str>, root: &str) -> Result<(), String> {
    still_shown(on_branch, root, "pushed", "push")
}

/// What every refusal of [`still_shown`] and of the core (`ops::no_longer_checked_out`) says: a
/// warning, which the status bar shows whole.
pub(crate) const NO_LONGER_CHECKED_OUT: &str = "' is no longer checked out. Check it out and ";

/// Refuses an action of the branch checked out, asked with `on_branch` on screen, once another
/// one is: "Nothing was <done>: 'main' is no longer checked out. Check it out and <again> again."
pub(super) fn still_shown(
    on_branch: Option<&str>,
    root: &str,
    done: &str,
    again: &str,
) -> Result<(), String> {
    let Some(branch) = on_branch else {
        return Ok(());
    };
    let now = ctrlgit_core::ops::current_branch_name(root).unwrap_or_default();
    if now == branch {
        Ok(())
    } else {
        Err(format!(
            "Nothing was {done}: '{branch}{NO_LONGER_CHECKED_OUT}{again} again."
        ))
    }
}

impl CtrlGitApp {
    /// Pushes as `request` says, after the submodules' check `first` asks for. Every way to push
    /// the parent comes here, with the label, thread and messages it always had. Kept, to push it
    /// again without hooks when `pre-push` refuses it (`app/hooks.rs`); without them when
    /// `push_without_hooks_next` says so (taken here).
    /// Returns whether it started (a job refused by the queue did not).
    pub(crate) fn start_push(&mut self, request: PushRequest, first: SubmodulesFirst) -> bool {
        let root = self.repo_root.clone();
        // The branch on screen is the one the click means: with a checkout queued or running,
        // the one checked out by then is another.
        let on_branch = self.branch_shown();
        self.start_push_on(&root, request, first, on_branch)
    }

    /// [`Self::start_push`], a push of the branch checked out going on only while `on_branch` is
    /// (the branch *Submodule Commits Not Pushed* asked about, or *Commit and push* was clicked
    /// on).
    pub(crate) fn start_push_on(
        &mut self,
        root: &str,
        request: PushRequest,
        first: SubmodulesFirst,
        on_branch: Option<String>,
    ) -> bool {
        if self.refused_unread(super::unread::of_command(PaletteCommand::Push)) {
            return false;
        }
        let off = self.push_without_hooks_next.take();
        let on_branch = off
            .as_ref()
            .and_then(|off| off.on_branch.clone())
            .or(on_branch.filter(|_| request.pushes_head()));
        self.last_push = Some(super::hooks::LastPush {
            root: root.to_string(),
            label: request.label(),
            again: super::hooks::PushAgain::Branch {
                request: request.clone(),
                first,
                // The branch the push is bound to when it is, else the one shown.
                checked_out: on_branch.clone().or_else(|| {
                    self.repo_state
                        .as_ref()
                        .and_then(|repo| repo.branch.clone())
                }),
            },
        });
        let mut started = true;
        match request.clone() {
            PushRequest::Current => {
                self.run_git_action_async_in(root, "Push", move |root| {
                    still_on_branch(on_branch.as_deref(), &root)?;
                    before_push(&root, &request, first)?;
                    // A rejection is explained here, on the push's thread: the answer picks the
                    // dialog (`push_refusal`).
                    hooks_as_asked(&off, &root, None, &[], || {
                        match &on_branch {
                            // Looked at again: the submodules' check and push took their time.
                            Some(branch) => {
                                ctrlgit_core::ops::push_checked_out(&root, branch, None)
                            }
                            None => push(&root, None),
                        }
                        .map_err(|error| error.to_string())
                    })
                    .map_err(|error| super::push_refusal::explain(&root, error))
                });
            }
            PushRequest::Replace {
                branch,
                remote_branch,
                tip,
            } => {
                started = self.queue_local_job_in(root, "Force pushing", None, move |root| {
                    still_on_branch(on_branch.as_deref(), root)?;
                    let first_pushed = before_push(root, &request, first)?;
                    let pushed_before = first_pushed.clone();
                    let refs = [format!("refs/heads/{branch}")];
                    hooks_as_asked(&off, root, None, &refs, || {
                        ctrlgit_core::ops::push_replacing(root, &branch, &tip)
                            .map_err(|e| e.to_string())
                    })
                    .map(|()| {
                        with_first(
                            first_pushed,
                            format!(
                                "Replaced '{remote_branch}' with '{branch}' (force push with lease)"
                            ),
                        )
                    })
                    .map_err(|e| {
                        failed_after(
                            pushed_before,
                            super::push_refusal::replace_failed(root, &branch, &remote_branch, &e),
                        )
                    })
                });
            }
            PushRequest::Integrate {
                branch,
                remote_branch,
                tip,
                commits,
            } => {
                started = self.queue_local_job_in(root, "Integrating", None, move |root| {
                    still_on_branch(on_branch.as_deref(), root)?;
                    let first_pushed = before_push(root, &request, first)?;
                    super::push_refusal::integrate(root, &branch, &remote_branch, &tip, &commits)
                        .map(|done| with_first(first_pushed, done))
                });
            }
            PushRequest::Force { branch, flag } => {
                started = self.queue_local_job_in(root, "Force pushing", None, move |root| {
                    still_on_branch(on_branch.as_deref(), root)?;
                    let first_pushed = before_push(root, &request, first)?;
                    let pushed_before = first_pushed.clone();
                    let refs = [format!("refs/heads/{branch}")];
                    // The branch the confirmation named, never one checked out since (code review
                    // of 2026-11-25, C2): refused as such, not as a failure of git's.
                    let refused = ctrlgit_core::ops::no_longer_checked_out(&branch).to_string();
                    hooks_as_asked(&off, root, None, &refs, || {
                        ctrlgit_core::ops::push_checked_out(root, &branch, Some(&flag))
                            .map_err(|e| e.to_string())
                    })
                    .map(|_| {
                        with_first(
                            first_pushed,
                            format!("Force-pushed '{branch}' ({flag}) successfully"),
                        )
                    })
                    .map_err(|e| {
                        // A refusal said as it is (the lease's says nothing was pushed).
                        if e == refused || e.starts_with(ctrlgit_core::ops::NOTHING_PUSHED) {
                            failed_after(pushed_before, e)
                        } else {
                            failed_after(pushed_before, format!("Force push failed: {e}"))
                        }
                    })
                });
            }
            PushRequest::To {
                remote,
                target,
                set_upstream,
            } => {
                let label = format!("Push to {remote}/{target}");
                started = self.queue_local_job_in(root, &label, None, move |root| {
                    still_on_branch(on_branch.as_deref(), root)?;
                    let first_pushed = before_push(root, &request, first)?;
                    let pushed_before = first_pushed.clone();
                    hooks_as_asked(&off, root, Some(&remote), &[], || {
                        push_to(root, &remote, &target, set_upstream).map_err(|e| e.to_string())
                    })
                    .map(|()| with_first(first_pushed, format!("Pushed to {remote}/{target}")))
                    .map_err(|e| {
                        failed_after(
                            pushed_before,
                            format!("Push to {remote}/{target} failed: {e}"),
                        )
                    })
                });
            }
            PushRequest::Branch {
                label,
                local,
                remote,
                target,
                set_upstream,
                force,
            } => {
                let force = force.then_some("forceWithLease");
                started = self.queue_local_job_in(root, &label, None, move |root| {
                    still_on_branch(on_branch.as_deref(), root)?;
                    let first_pushed = before_push(root, &request, first)?;
                    let pushed_before = first_pushed.clone();
                    let refs = [format!("refs/heads/{local}")];
                    hooks_as_asked(&off, root, Some(&remote), &refs, || {
                        ctrlgit_core::ops::push_branch_to(
                            root,
                            &local,
                            &remote,
                            &target,
                            set_upstream,
                            force,
                        )
                        // The drop menu's dialog has no plain `--force` to point to.
                        .map_err(|e| {
                            e.to_string().replace(
                                ctrlgit_core::ops::UNLEASED_FORCE_HINT,
                                " Merge or rebase them first.",
                            )
                        })
                    })
                    .map(|message| with_first(first_pushed, message))
                    .map_err(|e| {
                        if e.starts_with(ctrlgit_core::ops::NOTHING_PUSHED) {
                            failed_after(pushed_before, e)
                        } else if force.is_none() && crate::app::is_push_rejection(&e) {
                            // The remote moved since it was last fetched (the targeted review
                            // of 0.32, minor 20); git's words are in the Git Console. What git
                            // sent all the same (a tag of `push.followTags`) is said first (the
                            // targeted review of 0.33, I1).
                            failed_after(
                                pushed_before,
                                ctrlgit_core::ops::refusal_after_what_was_sent(
                                    &e,
                                    push_rejected(&remote, &target, &local),
                                ),
                            )
                        } else {
                            failed_after(
                                pushed_before,
                                format!("Push of '{local}' to {remote}/{target} failed: {e}"),
                            )
                        }
                    })
                });
            }
            PushRequest::PullRequestHead {
                local,
                remote,
                target,
                set_upstream,
            } => {
                self.run_git_action_async_in(
                    root,
                    create_pull_request::PUBLISH_FOR_PULL_REQUEST,
                    move |root| {
                        before_push(&root, &request, first)?;
                        ctrlgit_core::ops::push_branch_to(
                            &root,
                            &local,
                            &remote,
                            &target,
                            set_upstream,
                            None,
                        )
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                    },
                );
            }
        }
        started
    }

    /// A push job ended with the question: asks it, over whatever is on screen once that closes.
    pub(super) fn ask_about_unpushed_submodules(&mut self, error: &str) -> bool {
        let Some((request, submodules, on_branch)) = question_of(error) else {
            return false;
        };
        self.offer_modal(
            self.repo_root.clone(),
            PromptModal::SubmodulesNotPushed {
                root: self.repo_root.clone(),
                request,
                submodules,
                on_branch,
            },
        );
        true
    }
}

/// The submodule listed in `submodules` whose commit records the one at `path`, a submodule of
/// it (`lib` for `lib/inner`): the nearest one above it.
fn recorded_by<'a>(submodules: &'a [UnpushedSubmodule], path: &str) -> Option<&'a str> {
    submodules
        .iter()
        .map(|s| s.path.as_str())
        .filter(|above| {
            path.strip_prefix(*above)
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|above| above.len())
}

/// What a plain push the remote refused because `<remote>/<target>` moved says: one sentence on
/// what to do, as a failure ("Nothing pushed" starts it, [`ctrlgit_core::ops::NOTHING_PUSHED`]).
fn push_rejected(remote: &str, target: &str, local: &str) -> String {
    format!(
        "{}'{remote}/{target}' has commits '{local}' lacks. Fetch, then merge or rebase '{local}' and push again.",
        ctrlgit_core::ops::NOTHING_PUSHED
    )
}

/// A failure of the branch's push, after *Push Submodules First* pushed `first`: said after
/// what was pushed, since "Nothing pushed" would no longer be true (red all the same:
/// `is_failure_status` reads "; not done: " and " failed:").
fn failed_after(first: Option<String>, failure: String) -> String {
    match first {
        Some(first) => match failure.strip_prefix(ctrlgit_core::ops::NOTHING_PUSHED) {
            Some(refusal) => format!("{first}; not done: {refusal}"),
            None => format!("{first}; {failure}"),
        },
        None => failure,
    }
}

/// `message`, after what was pushed first when something was.
fn with_first(first: Option<String>, message: String) -> String {
    match first {
        Some(first) => format!("{first}; {message}"),
        None => message,
    }
}

/// The body of **Submodule Commits Not Pushed**: each submodule with its commit and where its
/// branch pushes, then the three choices. Sets `run` to the push chosen.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_question(
    ui: &mut egui::Ui,
    root: &str,
    request: &PushRequest,
    submodules: &[UnpushedSubmodule],
    on_branch: Option<&String>,
    focus_now: bool,
    close: &mut bool,
    run: &mut Option<DialogRun>,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    let whole_check_failed = whole_check_failed(submodules);
    let checked = || submodules.iter().filter(|s| s.unchecked.is_none());
    let pushable =
        checked().next().is_some() && checked().all(|s| s.branch.is_some() && s.remote.is_some());
    // Many submodules (or a large font) make the list taller than the window: it scrolls, and
    // the choices below it stay on screen.
    super::prompt_modal::dialog_body(ui, "submodule-push", |ui| {
        let intro = match whole_check_failed {
            Some(why) => format!(
                "The submodules could not be checked before this push ({why}): CtrlGit can't \
                 tell whether the commits you are pushing record submodule commits that are on \
                 none of the submodule's remotes. Nothing was pushed."
            ),
            None => "The commits you are pushing record submodule commits that are on none of \
                     the submodule's remotes: whoever clones or pulls them can't check those \
                     submodules out."
                .to_string(),
        };
        ui.add(
            egui::Label::new(
                egui::RichText::new(intro)
                    .font(font_body())
                    .color(text_bright()),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        for submodule in submodules.iter().filter(|_| whole_check_failed.is_none()) {
            if let Some(why) = &submodule.unchecked {
                ui.label(
                    egui::RichText::new(format!("{}: not checked", submodule.path))
                        .font(font_body())
                        .strong()
                        .color(warning()),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "Its repository could not be read ({why}), so its commits were not \
                             checked; git's own check passes it too. Push Submodules First \
                             leaves it."
                        ))
                        .font(font_small())
                        .color(text_muted()),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                continue;
            }
            let commit = submodule
                .commits
                .first()
                .map(|c| short(c))
                .unwrap_or_default();
            let more = match submodule.commits.len() {
                0 | 1 => String::new(),
                n => format!(" and {} more", n - 1),
            };
            ui.label(
                egui::RichText::new(format!("{}: commit {commit}{more}", submodule.path))
                    .font(font_body())
                    .strong()
                    .color(text_primary()),
            );
            let mut where_to = match (&submodule.branch, &submodule.remote) {
                (Some(branch), Some(remote)) => {
                    format!("On its branch '{branch}', which pushes to '{remote}'.")
                }
                (Some(branch), None) => {
                    format!("On its branch '{branch}', which has no remote to push to.")
                }
                (None, _) => "On no branch of the submodule, or on several: open the submodule and push the branch that should have it.".to_string(),
            };
            if let Some(above) = recorded_by(submodules, &submodule.path) {
                where_to.push_str(&format!(
                    " Recorded by submodule '{above}', so pushed before it."
                ));
            }
            ui.label(
                egui::RichText::new(where_to)
                    .font(font_small())
                    .color(text_muted()),
            );
            ui.add_space(4.0);
        }
        // Where to have git decide instead, without this question (code review 2026-11-25, B5).
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("To have git decide on every push instead:")
                    .font(font_small())
                    .color(text_muted()),
            );
            let link = egui::Button::new(
                egui::RichText::new("Settings \u{2192} Submodules & Worktrees \u{2192} Submodules on Push")
                    .font(font_small())
                    .color(accent()),
            )
            .frame(false);
            if ui
                .add(link)
                .on_hover_text("Set push.recurseSubmodules for this repository or for all of them (nothing is pushed now)")
                .clicked()
            {
                *run = Some(DialogRun::OpenSettings(
                    crate::settings::SettingsCategory::SubmodulesWorktrees,
                ));
                *close = true;
            }
        });
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if safe_choice(ui, "Cancel (Esc)", focus_now) {
            *close = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let first = ui
                .add_enabled(
                    pushable,
                    solid_button("Push Submodules First", Tone::Accent),
                )
                .on_hover_text(
                    "Push each submodule's branch to its remote, the deepest first, then push here, like git push --recurse-submodules=on-demand (which looks below a submodule only when its own configuration says so)",
                )
                .on_disabled_hover_text(if whole_check_failed.is_some() {
                    "The submodules could not be checked: there is nothing known to push first"
                } else {
                    "A submodule has no single branch holding its commit, or no remote to push it to: push it from the submodule"
                });
            if first.clicked() {
                *run = Some(DialogRun::Push {
                    root: Some(root.to_string()),
                    request: request.clone(),
                    first: SubmodulesFirst::Push,
                    on_branch: on_branch.cloned(),
                });
                *close = true;
            }
            ui.add_space(4.0);
            let anyway = egui::Button::new(
                egui::RichText::new("Push Anyway")
                    .font(font_small())
                    .color(warning()),
            )
            .fill(egui::Color32::TRANSPARENT);
            if ui
                .add(anyway)
                .on_hover_text("Push here only: the submodule commits stay on this computer")
                .clicked()
            {
                *run = Some(DialogRun::Push {
                    root: Some(root.to_string()),
                    request: request.clone(),
                    first: SubmodulesFirst::Skip,
                    on_branch: on_branch.cloned(),
                });
                *close = true;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counter-review of phase 4: after *Push Submodules First*, a refused push of the branch
    /// does not say "Nothing pushed", and is still a failure.
    #[test]
    #[allow(non_snake_case)] // Named after its card (R11.1).
    fn sync_push__a_refusal_after_the_submodules_were_pushed_says_what_was() {
        let refusal = push_rejected("origin", "main", "main");
        assert_eq!(failed_after(None, refusal.clone()), refusal);
        let first = || Some("Pushed submodule 'deps/lib'".to_string());
        let failed = failed_after(first(), "Push to origin/main failed: boom".into());
        assert_eq!(
            failed,
            "Pushed submodule 'deps/lib'; Push to origin/main failed: boom"
        );
        assert!(crate::app::is_failure_status(&failed));
        let said = failed_after(first(), refusal);
        assert_eq!(
            said,
            "Pushed submodule 'deps/lib'; not done: 'origin/main' has commits 'main' lacks. \
             Fetch, then merge or rebase 'main' and push again."
        );
        assert!(crate::app::is_failure_status(&said));
    }

    #[test]
    fn the_question_carries_what_it_needs_and_reads_as_a_sentence() {
        let request = PushRequest::To {
            remote: "origin".into(),
            target: "main".into(),
            set_upstream: false,
        };
        let missing = vec![UnpushedSubmodule {
            path: "deps/lib".into(),
            commits: vec!["0123456789abcdef".into()],
            branch: Some("main".into()),
            remote: Some("origin".into()),
            unchecked: None,
        }];
        let error = question(&request, &missing, Some("main".into()));
        assert!(is_question(&error));
        assert_eq!(
            question_of(&error),
            Some((request, missing, Some("main".into())))
        );
        assert_eq!(question_of(&error), None, "taken once");
        assert_eq!(
            readable(&error),
            "Nothing was pushed: commit 0123456 of submodule 'deps/lib' is on no remote of the submodule"
        );
        assert_eq!(readable("Push failed"), "Push failed");
        assert_eq!(question_of("Push failed"), None);
    }

    #[test]
    fn a_submodule_below_another_says_which_one_records_it() {
        let at = |path: &str| UnpushedSubmodule {
            path: path.into(),
            commits: vec!["0123456789abcdef".into()],
            branch: Some("main".into()),
            remote: Some("origin".into()),
            unchecked: None,
        };
        let listed = [
            at("lib/inner/deep"),
            at("lib/inner"),
            at("lib"),
            at("library"),
        ];
        assert_eq!(recorded_by(&listed, "lib/inner/deep"), Some("lib/inner"));
        assert_eq!(recorded_by(&listed, "lib/inner"), Some("lib"));
        assert_eq!(recorded_by(&listed, "lib"), None);
        assert_eq!(
            recorded_by(&listed, "library"),
            None,
            "not a folder of 'lib'"
        );
    }

    /// Code review 2026-11-26, A2: a submodule that could not be checked is left out of the
    /// sentence; a check that could not run at all says so.
    #[test]
    fn the_sentence_leaves_out_what_was_not_checked_and_says_a_check_that_failed() {
        let missing = vec![
            UnpushedSubmodule {
                path: "deps/lib".into(),
                commits: vec!["0123456789abcdef".into()],
                branch: Some("main".into()),
                remote: Some("origin".into()),
                unchecked: None,
            },
            UnpushedSubmodule {
                path: "deps/gone".into(),
                commits: Vec::new(),
                branch: None,
                remote: None,
                unchecked: Some("not a git repository".into()),
            },
        ];
        assert_eq!(
            not_pushed_sentence(&missing),
            "Nothing was pushed: commit 0123456 of submodule 'deps/lib' is on no remote of the submodule"
        );
        assert_eq!(whole_check_failed(&missing), None);
        let failed = [check_failed("git log failed".into())];
        assert_eq!(whole_check_failed(&failed), Some("git log failed"));
        assert_eq!(
            not_pushed_sentence(&failed),
            "Nothing was pushed: the submodules could not be checked before the push (git log failed)"
        );
    }
}
