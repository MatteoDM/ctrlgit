//! A checkout stopped halfway by *Cancel* (docs/reviews/GIT_SEMANTICS_AUDIT.md, 46): HEAD is
//! still on the branch of before and the files git had already written look like changes of the
//! user's there. Checking out again is refused by git ("Your local changes … would be
//! overwritten"), and `git checkout -f` would throw away the user's own changes too, so the
//! dialog offers two ways out that touch only the files git wrote: **Put Back** puts them back
//! as they were, **Finish Checking Out** puts them back and checks out again, carrying the
//! user's changes as any checkout does. The dialog only gathers the answer: git runs on the
//! repository's worker.

use super::*;

/// What the dialog was opened with, from the state read once the cancelled checkout ended.
#[derive(Debug, Clone)]
pub struct CancelledCheckout {
    /// What was being checked out.
    pub target: String,
    /// The branch HEAD is still on; `None` on a detached HEAD.
    pub from: Option<String>,
    /// The files git had already written (not listed before the checkout).
    pub paths: Vec<String>,
    /// The stash holding the user's own changes, after a checkout with autostash.
    pub stash: Option<String>,
    /// Whether a checkout goes through a stash when the user's changes are in the way.
    pub autostash: bool,
}

impl CancelledCheckout {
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

/// Puts back the files git wrote, as they were before the checkout.
fn put_back_job(form: &CancelledCheckout) -> Option<QueuedJob> {
    let (paths, from, target) = (form.paths.clone(), form.where_from(), form.target.clone());
    queue(format!("Putting back {from}"), None, move |root| {
        let done = ctrlgit_core::ops::put_back_half_done(root, &target, &paths)
            .map_err(|e| format!("Could not put the files back: {e}"))?;
        let mut message = format!(
            "Put back {} file(s): {from} is as it was before the checkout",
            done.put_back
        );
        if let Some(kept) = kept_sentence(&done.kept, &target) {
            message.push_str(". ");
            message.push_str(&kept);
        }
        Ok(message)
    })
}

/// What Put Back left as it was, said: the files that are not what `target` has, so git did
/// not write them as they are (a change saved after the list was read, or the file git was
/// writing when it was stopped). `None` when there is none.
fn kept_sentence(kept: &[String], target: &str) -> Option<String> {
    let first = kept.first()?;
    Some(match kept.len() {
        1 => format!(
            "'{first}' was left as it is: it is not the version of '{target}', so it may be a \
             change of yours (Discard puts it back, to the bin)"
        ),
        n => format!(
            "{n} files were left as they are ('{first}'…): they are not the version of \
             '{target}', so they may be changes of yours (Discard puts them back, to the bin)"
        ),
    })
}

/// Puts back the files git wrote, then checks out the target again, as the toolbar's checkout
/// does (with the configured autostash).
fn finish_job(form: &CancelledCheckout) -> Option<QueuedJob> {
    let (paths, target, autostash) = (form.paths.clone(), form.target.clone(), form.autostash);
    let follow_up = Some(JobFollowUp::Checkout {
        target: target.clone(),
    });
    queue(format!("Checking out '{target}'"), follow_up, move |root| {
        let put_back = ctrlgit_core::ops::put_back_half_done(root, &target, &paths)
            .map_err(|e| format!("Could not put the files back: {e}"))?;
        // A file of the user's left as it is goes with the checkout, as any change does, or
        // stops it: git says which.
        let kept = kept_sentence(&put_back.kept, &target);
        let run = || checkout(root, &target);
        let done = if autostash {
            checkout_with_autostash(root, &target, run).map(|(message, note)| match note {
                Some(note) => format!("{message}; {note}"),
                None => message,
            })
        } else {
            run()
        };
        let done = done.map_err(|e| failed("Checkout failed", e))?;
        Ok(match kept {
            Some(kept) => format!("{done}. {kept}"),
            None => done,
        })
    })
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
    let mine = if form.paths.len() == 1 {
        "It was not among your changes listed before the checkout."
    } else {
        "Your changes listed before the checkout are not among them."
    };
    sentence(
        ui,
        format!(
            "git had already changed {} on {}. {mine}",
            form.files(),
            form.where_from()
        ),
        text_bright(),
    );
    if let Some(stash) = &form.stash {
        ui.add_space(4.0);
        sentence(
            ui,
            format!("Your own changes are kept in the stash '{stash}'."),
            text_secondary(),
        );
    }
    ui.add_space(4.0);
    sentence(
        ui,
        format!(
            "Do not stage or commit them: they are part of '{}'. Put Back makes {} as it was \
             before the checkout; Finish Checking Out puts them back and checks out '{}' again.",
            form.target,
            form.where_from(),
            form.target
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
            .on_hover_text("git restore --worktree and git clean -f, on those files only")
            .clicked()
        {
            *run = DialogRun::job(put_back_job(form));
            *close = true;
        }
        if ui
            .button(format!("Finish Checking Out '{}'", form.target))
            .on_hover_text("The same files put back, then git checkout again")
            .clicked()
        {
            *run = DialogRun::job(finish_job(form));
            *close = true;
        }
        if super::prompt_modal::safe_choice(ui, "Leave As Is", focus_now) {
            *close = true;
        }
    });
}
