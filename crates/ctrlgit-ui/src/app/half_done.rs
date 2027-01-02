//! A checkout stopped halfway by *Cancel* (docs/reviews/GIT_SEMANTICS_AUDIT.md, 46): HEAD is
//! still on the branch of before and the files git had already written look like changes of the
//! user's there. Checking out again is refused by git ("Your local changes … would be
//! overwritten"), and `git checkout -f` would throw away the user's own changes too, so the
//! dialog offers two ways out that touch only the files git wrote: **Put Back** puts them back
//! as they were, **Finish Checking Out** puts them back and checks out again, carrying the
//! user's changes as any checkout does. After a checkout with autostash the user's changes are
//! in that stash: Put Back applies it again once the files are back, Finish once the checkout
//! is done, as the checkout itself would have (code review 2026-11-25, A8). The dialog only
//! gathers the answer: git runs on the repository's worker.

use super::*;

/// What an action that checks out does, kept with its job so that one stopped part way can be put
/// back or done again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckingOut {
    /// What HEAD is on once it is done.
    pub target: String,
    pub how: How,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    /// `git checkout <target>`.
    Switch,
    /// `git checkout -b <target> <at>`: until it is done `target` names nothing.
    Create { at: String },
    /// *Reset Local to Here*: `target` checked out, then reset to `remote`.
    ResetTo { remote: String },
    /// `git stash branch <target> <stash>`: at the commit the stash was made on.
    Stash(ctrlgit_core::ops::PickedStash),
}

impl CheckingOut {
    pub fn switch(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            how: How::Switch,
        }
    }

    pub fn branch_of_stash(name: &str, stash: &ctrlgit_core::ops::PickedStash) -> Self {
        Self {
            target: name.trim().to_string(),
            how: How::Stash(stash.clone()),
        }
    }

    /// Whether *Reset Local to Here* has switched to its branch in `repo` and not reset it yet.
    pub fn waits_for_its_reset(&self, repo: &RepoState) -> bool {
        let How::ResetTo { remote } = &self.how else {
            return false;
        };
        repo.branch.as_ref() == Some(&self.target)
            && repo
                .remote_branches
                .iter()
                .find(|branch| branch.name == short_remote(remote))
                .is_some_and(|remote| repo.head.as_ref() != Some(&remote.hash))
    }

    /// The commit whose files git was writing when it stopped, with HEAD as in `repo`.
    pub fn arrival(&self, repo: &RepoState) -> String {
        match &self.how {
            // A remote branch: its local one is checked out first, then brought up to it.
            How::Switch => {
                let remote = repo
                    .remote_branches
                    .iter()
                    .any(|b| b.name == short_remote(&self.target));
                let local = local_name_of_remote_branch(short_remote(&self.target));
                let is_a_branch = |name: &str| repo.branches.iter().any(|b| b.name == name);
                if remote && !is_a_branch(&self.target) && is_a_branch(local) {
                    format!("refs/heads/{local}")
                } else {
                    self.target.clone()
                }
            }
            How::Create { at } => at.clone(),
            How::Stash(stash) if stash.id.is_empty() => format!("{}^", stash.shown),
            How::Stash(stash) => format!("{}^", stash.id),
            How::ResetTo { remote } => {
                let elsewhere = repo.branch.as_ref() != Some(&self.target);
                if elsewhere && repo.branches.iter().any(|b| b.name == self.target) {
                    format!("refs/heads/{}", self.target)
                } else {
                    format!("refs/remotes/{}", short_remote(remote))
                }
            }
        }
    }

    /// The action, done now in the repository at `root`.
    fn run(&self, root: &str, autostash: bool) -> Result<String, String> {
        let target = self.target.as_str();
        let through_a_stash =
            |named: &str, run: &dyn Fn() -> ctrlgit_core::AppResult<String>| match autostash {
                true => checkout_with_autostash(root, named, run).map(|(said, note)| match note {
                    Some(note) => format!("{said}; {note}"),
                    None => said,
                }),
                false => run(),
            };
        match &self.how {
            How::Switch => through_a_stash(target, &|| checkout(root, target))
                .map_err(|e| failed("Checkout failed", e)),
            How::Create { at } => through_a_stash(target, &|| {
                create_branch(root, target, at, true).map(|left| {
                    let done = format!("Created and checked out '{target}'");
                    ctrlgit_core::ops::and_left(&done, left.as_deref())
                })
            })
            .map_err(|e| failed(&format!("Creating '{target}' failed"), e)),
            How::ResetTo { remote } => {
                through_a_stash(remote, &|| reset_branch_to_remote(root, remote))
                    .map_err(|e| failed("Reset failed", e))
            }
            How::Stash(stash) => branch_from_picked_stash(root, target, stash)
                .map(|left| {
                    let done = format!("Created and checked out '{target}' from {}", stash.named());
                    ctrlgit_core::ops::and_left(&done, left.as_deref())
                })
                .map_err(|e| failed(&format!("Creating '{target}' failed"), e)),
        }
    }

    fn label(&self) -> String {
        match &self.how {
            How::Switch => format!("Checking out '{}'", self.target),
            How::Create { .. } | How::Stash(_) => format!("Creating '{}'", self.target),
            How::ResetTo { remote } => format!("Resetting local branch to '{remote}'"),
        }
    }

    /// The action as a queued job.
    pub fn job(self, autostash: bool) -> Option<QueuedJob> {
        let follow_up = Some(JobFollowUp::Checkout(self.clone()));
        queue(self.label(), follow_up, move |root| {
            self.run(root, autostash)
        })
    }

    /// The dialog's words: whose version the files are, the button that goes on, what it does.
    fn words(&self) -> (String, String, String) {
        let target = &self.target;
        match &self.how {
            How::Switch => (
                format!("'{target}'"),
                format!("Finish Checking Out '{target}'"),
                format!("checks out '{target}' again"),
            ),
            How::Create { .. } | How::Stash(_) => (
                format!("the new branch '{target}'"),
                format!("Finish Creating '{target}'"),
                format!("creates '{target}' again"),
            ),
            How::ResetTo { remote } => (
                format!("'{remote}'"),
                format!("Finish Resetting '{target}'"),
                format!("resets '{target}' to '{remote}' again"),
            ),
        }
    }
}

fn short_remote(remote: &str) -> &str {
    remote.strip_prefix("refs/remotes/").unwrap_or(remote)
}

/// What the dialog was opened with, from the state read once the checkout stopped.
#[derive(Debug, Clone)]
pub struct CancelledCheckout {
    pub what: CheckingOut,
    /// The commit whose files git was writing ([`CheckingOut::arrival`]).
    pub arrival: String,
    /// The branch HEAD was on, and still is but for `switched`; `None` on a detached HEAD.
    pub from: Option<String>,
    /// *Reset Local to Here* had switched to its branch: that branch, and what *Put Back* checks out again.
    pub switched: Option<Switched>,
    /// The files git had already written (not listed before the checkout).
    pub paths: Vec<String>,
    /// The stash holding the user's own changes, after a checkout with autostash, by the id git
    /// gave it.
    pub stash: Option<ctrlgit_core::ops::AutostashName>,
    /// Whether a checkout goes through a stash when the user's changes are in the way.
    pub autostash: bool,
    /// Its error, when it failed instead of being cancelled.
    pub failed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switched {
    pub to: String,
    /// The branch HEAD was on before, or its commit.
    pub back: String,
}

impl CancelledCheckout {
    /// Where the files git wrote are.
    fn on(&self) -> String {
        match &self.switched {
            Some(switched) => format!("'{}', which it had checked out", switched.to),
            None => self.where_from(),
        }
    }

    fn where_from(&self) -> String {
        match &self.from {
            Some(branch) => format!("'{branch}'"),
            None => "the commit checked out".to_string(),
        }
    }

    fn files(&self) -> String {
        match self.paths.len() {
            1 => "1 file, which now shows as a change".to_string(),
            n => format!("{n} files, which now show as changes"),
        }
    }
}

/// The full commit id of the autostash `stash` names, by the id git gave it when the cancelled
/// checkout made it: another stash with the same message (an older one, a second autostash
/// made by Finish with a file of the user's in the way) is never taken for it. `Ok(None)`
/// without an autostash, or when it is no longer in the list (applied or dropped by hand
/// since: [`stash_gone`] says so).
fn autostash_before(
    root: &str,
    stash: Option<&ctrlgit_core::ops::AutostashName>,
) -> Result<Option<String>, String> {
    let Some(stash) = stash else {
        return Ok(None);
    };
    ctrlgit_core::ops::autostash_id(root, stash)
        .map_err(|e| format!("Nothing was done: the stashes could not be read: {e}"))
}

/// What to add when the autostash of the cancelled checkout was no longer there to apply.
fn stash_gone(stash: Option<&ctrlgit_core::ops::AutostashName>, id: Option<&str>) -> String {
    match (stash, id) {
        (Some(stash), None) => format!(
            ". The stash {stash} is no longer in the list of stashes: nothing was applied from it"
        ),
        _ => String::new(),
    }
}

/// Puts back the files git wrote, as they were before the checkout, then the user's changes
/// from the autostash, if any.
fn put_back_job(form: &CancelledCheckout) -> Option<QueuedJob> {
    let (paths, from, target) = (form.paths.clone(), form.where_from(), form.arrival.clone());
    let named = form.what.words().0;
    let (stash, switched) = (form.stash.clone(), form.switched.clone());
    queue(format!("Putting back {from}"), None, move |root| {
        let autostash = autostash_before(root, stash.as_ref())?;
        let done = ctrlgit_core::ops::put_back_half_done(root, &target, &paths)
            .map_err(|e| format!("Could not put the files back: {e}"))?;
        // The user's changes were made on the branch of before: back there first.
        let mut hook = String::new();
        if let Some(switched) = &switched
            && let Err(e) = checkout(root, &switched.back)
        {
            // There, and only its hook failed.
            if !ctrlgit_core::ops::only_post_checkout_hook_failed(&e.to_string()) {
                let kept = match &stash {
                    Some(stash) => format!(" Your own changes are kept in the stash {stash}."),
                    None => String::new(),
                };
                return Err(format!(
                    "Put back {} file(s), but {from} could not be checked out again: {e}{kept}",
                    done.put_back
                ));
            }
            hook = format!(". {e}");
        }
        let kept = kept_sentence(&done, &named);
        let with_kept = |message: String| match &kept {
            Some(kept) => format!("{message}. {kept}{hook}"),
            None => format!("{message}{hook}"),
        };
        let (Some(id), Some(stash)) = (autostash.as_deref(), stash.as_ref()) else {
            let gone = stash_gone(stash.as_ref(), autostash.as_deref());
            return Ok(with_kept(if gone.is_empty() {
                format!(
                    "Put back {} file(s): {from} is as it was before the checkout",
                    done.put_back
                )
            } else {
                format!("Put back {} file(s){gone}", done.put_back)
            }));
        };
        use ctrlgit_core::ops::AutostashPopped;
        match ctrlgit_core::ops::pop_autostash_id(root, id) {
            Ok(AutostashPopped::Applied) => Ok(with_kept(format!(
                "Put back {} file(s) and applied your changes again from the stash: {from} is as \
                 it was before the checkout",
                done.put_back
            ))),
            Ok(AutostashPopped::Conflicts) => Err(with_kept(format!(
                "Put back {} file(s); your changes conflict with the files: resolve the \
                 conflicts (they are also kept in the stash {stash})",
                done.put_back
            ))),
            Ok(AutostashPopped::UntrackedKept(why)) => Err(with_kept(format!(
                "Put back {} file(s) and applied your changes to tracked files again, but not \
                 your untracked files, which are kept in the stash {stash}: {why}",
                done.put_back
            ))),
            Ok(AutostashPopped::NotApplied(why)) => Err(with_kept(format!(
                "Put back {} file(s), but your changes could not be applied again and are kept \
                 in the stash {stash}: {why}",
                done.put_back
            ))),
            Err(e) => Err(with_kept(format!(
                "Put back {} file(s), but your changes could not be applied again and are kept \
                 in the stash {stash}: {e}",
                done.put_back
            ))),
        }
    })
}

/// What Put Back left as it was, said: the files that are not what `target` has, so git did
/// not write them as they are (a change saved after the list was read, or the file git was
/// writing when it was stopped), and the repositories in the folders put back that `git clean`
/// would have deleted (`PutBack::repositories_note`). `None` when there is none.
fn kept_sentence(done: &ctrlgit_core::ops::PutBack, target: &str) -> Option<String> {
    let repositories = done.repositories_note.clone();
    let Some(first) = done.kept.first() else {
        return repositories;
    };
    let kept = &done.kept;
    let files = match kept.len() {
        1 => format!(
            "'{first}' was left as it is: it is not the version of {target}, so it may be a \
             change of yours (Discard puts it back, to the bin)"
        ),
        n => format!(
            "{n} files were left as they are ('{first}'…): they are not the version of \
             {target}, so they may be changes of yours (Discard puts them back, to the bin)"
        ),
    };
    Some(match repositories {
        Some(repositories) => format!("{files}. {repositories}"),
        None => files,
    })
}

/// Puts back the files git wrote, then checks out the target again, as the toolbar's checkout
/// does (with the configured autostash), then applies the user's changes from the autostash of
/// the cancelled checkout, if any, as that checkout would have. Asked about first as the
/// toolbar's checkout is ([`CtrlGitApp::checkout_branch_in`]): the checkout of a remote branch
/// fast-forwards its local branch, which `merge.autoStash` makes stash and reset first (the
/// release review of 2026-12-07, what the fix of I2 left). The other actions ask nothing there.
fn finish_run(form: &CancelledCheckout) -> Option<DialogRun> {
    let (paths, what, autostash) = (form.paths.clone(), form.what.clone(), form.autostash);
    let (stash, arrival) = (form.stash.clone(), form.arrival.clone());
    let job = move |root: &str| {
        let stash = stash.clone();
        let first_stash = autostash_before(root, stash.as_ref())?;
        // Refused over a file of the user's where git had written the index too: that checkout is all but
        // done, and going on carries the file, with no stash, which would take git's too.
        let (put_back, autostash) =
            match ctrlgit_core::ops::put_back_half_done(root, &arrival, &paths) {
                Ok(done) => (done, autostash),
                Err(ctrlgit_core::AppError::Refused(_)) => (Default::default(), false),
                Err(e) => return Err(format!("Could not put the files back: {e}")),
            };
        // A file of the user's left as it is goes with the checkout, as any change does, or
        // stops it: git says which.
        let kept = kept_sentence(&put_back, &what.words().0);
        let still_kept = |stash: &ctrlgit_core::ops::AutostashName| {
            format!("Your own changes are still kept in the stash {stash}.")
        };
        let done = what.run(root, autostash).map_err(|failed| match &stash {
            Some(stash) if first_stash.is_some() => format!("{failed}\n{}", still_kept(stash)),
            _ => failed,
        })?;
        let with_kept = |message: String| match &kept {
            Some(kept) => format!("{message}. {kept}"),
            None => message,
        };
        let (Some(id), Some(stash)) = (first_stash.as_deref(), stash.as_ref()) else {
            let gone = stash_gone(stash.as_ref(), first_stash.as_deref());
            return Ok(with_kept(format!("{done}{gone}")));
        };
        use ctrlgit_core::ops::AutostashPopped;
        match ctrlgit_core::ops::pop_autostash_id(root, id) {
            Ok(AutostashPopped::Applied) => Ok(with_kept(format!(
                "{done}; your uncommitted changes were applied again from the stash"
            ))),
            Ok(AutostashPopped::Conflicts) => Err(with_kept(format!(
                "{done}; your uncommitted changes conflict with it: resolve the conflicts (they \
                 are also kept in the stash {stash})"
            ))),
            Ok(AutostashPopped::UntrackedKept(why)) => Err(with_kept(format!(
                "{done}; your changes to tracked files were applied again, but not your \
                 untracked files, which are kept in the stash {stash}: {why}"
            ))),
            Ok(AutostashPopped::NotApplied(why)) => Err(with_kept(format!(
                "{done}, but your uncommitted changes could not be applied again: {why}. {}",
                still_kept(stash)
            ))),
            Err(e) => Err(with_kept(format!(
                "{done}, but your uncommitted changes could not be applied again: {e}. {}",
                still_kept(stash)
            ))),
        }
    };
    let (label, asked) = (form.what.label(), form.what.clone());
    if asked.how != How::Switch {
        return DialogRun::job(queue(label, Some(JobFollowUp::Checkout(asked)), job));
    }
    Some(DialogRun::GitAutostash(
        super::git_autostash::GitAutostashRun {
            checkout: Some(asked.clone()),
            ..super::git_autostash::GitAutostashRun::when(
                super::git_autostash::Autostashes::Checkout {
                    target: asked.target,
                },
                label,
                "checkout",
                "Nothing was checked out",
                false,
                job,
            )
        },
    ))
}

/// The dialog: what was left, then *Put Back*, *Finish Checking Out* and *Leave As Is* (the
/// safe answer, `Esc`).
pub(super) fn render_cancelled_checkout(
    ui: &mut egui::Ui,
    form: &mut CancelledCheckout,
    focus_now: bool,
    run: &mut Option<DialogRun>,
    close: &mut bool,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    let sentence = |ui: &mut egui::Ui, text: String, color: egui::Color32| {
        ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap());
    };
    if let Some(error) = &form.failed {
        let said = ctrlgit_core::hooks::output_tail(error, 2).join(" ");
        sentence(ui, said, text_secondary());
        ui.add_space(4.0);
    }
    let (part_of, finish, does) = form.what.words();
    // With the autostash the user's changes are in the stash, not in these files.
    let mine = match (&form.stash, form.paths.len()) {
        (Some(_), _) => "",
        (None, 1) => "It was not among your changes listed before the checkout.",
        (None, _) => "Your changes listed before the checkout are not among them.",
    };
    sentence(
        ui,
        format!(
            "git had already changed {} on {}. {mine}",
            form.files(),
            form.on()
        )
        .trim_end()
        .to_string(),
        text_bright(),
    );
    if let Some(stash) = &form.stash {
        ui.add_space(4.0);
        sentence(
            ui,
            format!("Your own changes are kept in the stash {stash}."),
            text_secondary(),
        );
    }
    ui.add_space(4.0);
    let and_stash = if form.stash.is_some() {
        ", your changes from the stash included"
    } else {
        ""
    };
    let then_stash = if form.stash.is_some() {
        ", then applies your changes from the stash"
    } else {
        ""
    };
    sentence(
        ui,
        format!(
            "Do not stage or commit them: they are part of {part_of}. Put Back makes {} as it was \
             before the checkout{and_stash}; Finish puts them back and {does}{then_stash}.",
            form.where_from(),
        ),
        text_secondary(),
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(solid_button(
                format!("Put Back {}", form.where_from()),
                Tone::Accent,
            ))
            .on_hover_text(if form.stash.is_some() {
                "git restore --worktree and git clean -fd, on those files only, then git stash pop"
            } else {
                "git restore --worktree and git clean -fd, on those files only"
            })
            .clicked()
        {
            *run = DialogRun::job(put_back_job(form));
            *close = true;
        }
        if ui
            .button(finish)
            .on_hover_text(if form.stash.is_some() {
                "The same files put back, then git checkout again, then git stash pop"
            } else {
                "The same files put back, then git checkout again"
            })
            .clicked()
        {
            *run = finish_run(form);
            *close = true;
        }
        if super::prompt_modal::safe_choice(ui, "Leave As Is", focus_now) {
            *close = true;
        }
    });
}
