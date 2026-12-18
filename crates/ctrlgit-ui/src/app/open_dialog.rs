//! Where every dialog of the main window opens (the restructuring's leftovers, phase 1a): a
//! dialog is born with the repository it is about, the one shown where its action started, and
//! a number of its own. Nothing else writes [`CtrlGitApp::prompt_modal`] with a new dialog: the
//! test `crates/ctrlgit-ui/tests/dialog_openings.rs` reads the sources and fails on an opening
//! written anywhere else (tests apart).
//!
//! - [`CtrlGitApp::open_dialog`]: on screen now, in place of what is shown (a click, a key).
//! - [`CtrlGitApp::offer_modal`]: the answer of a background read, which waits for the dialog on
//!   screen instead of replacing it.
//! - [`CtrlGitApp::show_dialog_over`]: over the dialog on screen, which comes back after it.
//!
//! The check after the dialog is drawn (`app.rs`, "the last line of defence") still stops a
//! dialog's buttons on a repository other than its own.

use super::*;

impl CtrlGitApp {
    /// Opens `modal`, a dialog about the repository `root`, on screen now, in place of the one
    /// shown: the only place a dialog is born. `root` is the repository shown where the action
    /// that asks started; a dialog about one no longer shown is not opened, and the status says
    /// so (a dialog on the wrong repository can't be opened, review 2026-11-26, A3).
    pub(crate) fn open_dialog(&mut self, root: String, modal: PromptModal) {
        if self.about_a_repository_not_shown(&root, &modal) {
            return;
        }
        self.prompt_modal = Some(modal);
        self.prompt_modal_root = Some(root);
        self.dialog_numbers += 1;
        self.prompt_modal_instance = self.dialog_numbers;
    }

    /// `modal` is about `root`, which is not the repository shown: said, and not opened.
    fn about_a_repository_not_shown(&mut self, root: &str, modal: &PromptModal) -> bool {
        if root == self.repo_root {
            return false;
        }
        self.set_status_named(format!(
            "Not asked: '{}' is about {}, which is no longer shown",
            dialog_title(modal),
            repo_display_name(root)
        ));
        true
    }

    /// Opens `modal`, about `root`, the answer of a read that ran in the background: at once
    /// when nothing is on top, else once the dialog or window open meanwhile is closed, which it
    /// never replaces (with what was typed or ticked in it). A question the same as the one on
    /// screen or one already waiting is not asked twice (Delete pressed twice on a commit, a
    /// button double-clicked: review 2026-11-26, M11).
    pub(super) fn offer_modal(&mut self, root: String, modal: PromptModal) {
        let asked = format!("{modal:?}");
        let same = |other: &PromptModal| format!("{other:?}") == asked;
        if self.prompt_modal.as_ref().is_some_and(same)
            || self
                .answer_under_dialog
                .as_ref()
                .is_some_and(|(shown, ..)| same(shown))
            || self
                .pending_modal
                .iter()
                .any(|(of, _, waiting)| *of == root && same(waiting))
        {
            return;
        }
        if self.something_on_top(&self.repaint.clone()) {
            self.pending_modal.push_back((root, 0, modal));
        } else {
            self.open_dialog(root, modal);
        }
    }

    /// Shows `modal`, about `root`, over the dialog on screen, which waits and comes back as it
    /// was once `modal` is answered (*Quit CtrlGit?* over a question: *Stay* gives the question
    /// back, review 2026-11-26, B18). It keeps its number, which the answer of a picker it opened
    /// is for (R13).
    pub(super) fn show_dialog_over(&mut self, root: String, modal: PromptModal) {
        if self.about_a_repository_not_shown(&root, &modal) {
            return;
        }
        self.bind_dialog();
        if let (Some(shown), Some(shown_root)) =
            (self.prompt_modal.take(), self.prompt_modal_root.take())
        {
            self.pending_modal
                .push_front((shown_root, self.prompt_modal_instance, shown));
        }
        self.open_dialog(root, modal);
    }

    /// The dialog numbered `instance` about `root`, on screen or set aside: the one a picker's
    /// answer is for (review 2026-11-26, R13). `None` once it is closed.
    pub(super) fn dialog_numbered(
        &mut self,
        root: &str,
        instance: u64,
    ) -> Option<&mut PromptModal> {
        self.bind_dialog();
        if self.prompt_modal_instance == instance && self.prompt_modal_root.as_deref() == Some(root)
        {
            return self.prompt_modal.as_mut();
        }
        self.pending_modal
            .iter_mut()
            .find(|(of, number, _)| *number != 0 && *number == instance && of == root)
            .map(|(_, _, modal)| modal)
    }

    /// A file or folder picked for a dialog closed since: not given to another one.
    pub(super) fn pick_not_used(&mut self, path: &std::path::Path) {
        self.set_status(format!(
            "{} was not used: the dialog that asked for it is closed",
            path.display()
        ));
    }

    /// Ties a dialog on screen that has no repository yet to the one shown, with a number of its
    /// own. Every dialog of the app is born with its repository ([`Self::open_dialog`]): this is
    /// for the ones the tests put on screen by hand (`app.prompt_modal = Some(..)`), and clears
    /// the repository of a dialog closed. Run at the start of each frame, before the dialog is
    /// drawn and before the repository shown changes.
    pub(super) fn bind_dialog(&mut self) {
        match (&self.prompt_modal, &self.prompt_modal_root) {
            (None, _) => self.prompt_modal_root = None,
            (Some(_), None) => {
                self.prompt_modal_root = Some(self.repo_root.clone());
                self.dialog_numbers += 1;
                self.prompt_modal_instance = self.dialog_numbers;
            }
            (Some(_), Some(_)) => {}
        }
    }

    /// Another repository than `next` leaves the screen: the dialog on screen and those waiting
    /// their turn about another repository close, whatever they are (review 2026-11-26, A3:
    /// only four kinds closed, and *Delete Submodule…* read in one repository deleted the
    /// submodule of the next). Returns their names, the one on screen first, for the status
    /// bar ([`CtrlGitApp::close_what_is_about_the_repository_left`]). One set aside while an
    /// answer is applied is dropped by [`Self::apply_answer`] if the answer switched.
    pub(super) fn close_dialogs_left(&mut self, next: &str) -> Vec<String> {
        self.bind_dialog();
        let mut names = Vec::new();
        if self
            .prompt_modal_root
            .as_ref()
            .is_some_and(|root| root != next)
            && let Some(modal) = self.prompt_modal.take()
        {
            self.prompt_modal_root = None;
            names.push(format!("'{}'", dialog_title(&modal)));
        }
        self.pending_modal.retain(|(root, _, modal)| {
            let kept = root == next;
            if !kept {
                names.push(format!("'{}'", dialog_title(modal)));
            }
            kept
        });
        names
    }

    /// Each frame: a dialog waiting for the one on screen to close, if it is about the
    /// repository shown. One set aside comes back with its number. One about another repository
    /// is dropped and named (a switch drops them first, and names them).
    pub(super) fn show_pending_modal(&mut self, ctx: &egui::Context) {
        self.bind_dialog();
        if self.pending_modal.is_empty() || self.something_on_top(ctx) {
            return;
        }
        while let Some((root, instance, modal)) = self.pending_modal.pop_front() {
            if root != self.repo_root {
                self.say_from_elsewhere(format!(
                    "Closed '{}' unanswered: about {}",
                    dialog_title(&modal),
                    repo_display_name(&root)
                ));
                continue;
            }
            if instance == 0 {
                self.open_dialog(root, modal);
            } else {
                self.prompt_modal = Some(modal);
                self.prompt_modal_root = Some(root);
                self.prompt_modal_instance = instance;
            }
            return;
        }
    }

    /// Applies the answer of a background thread so that a dialog it opens never takes the place
    /// of one opened meanwhile (review 2026-11-18, B24): the dialog on screen stays, and the
    /// answer's waits for it through [`Self::offer_modal`], however the answer opened it. The
    /// answer's own checks for a dialog open see the one set aside ([`Self::dialog_on_top`]:
    /// review 2026-11-26, M11).
    pub(super) fn apply_answer(&mut self, answer: impl FnOnce(&mut Self)) {
        self.bind_dialog();
        let shown = self.prompt_modal.take().map(|modal| {
            (
                modal,
                self.prompt_modal_root.take(),
                self.prompt_modal_instance,
            )
        });
        let outer = std::mem::replace(&mut self.answer_under_dialog, shown);
        answer(self);
        let shown = std::mem::replace(&mut self.answer_under_dialog, outer);
        // An answer that switched repository closed what was shown with it.
        let (shown, shown_root, shown_instance) = match shown {
            Some((modal, root, instance))
                if root.as_ref().is_none_or(|root| *root == self.repo_root) =>
            {
                (Some(modal), root, Some(instance))
            }
            _ => (None, None, None),
        };
        let opened = std::mem::replace(&mut self.prompt_modal, shown);
        let opened_root = std::mem::replace(&mut self.prompt_modal_root, shown_root);
        // Back with its own number, whatever the answer showed meanwhile.
        if let Some(instance) = shown_instance {
            self.prompt_modal_instance = instance;
        }
        self.bind_dialog();
        // The answer's dialog was born with its repository (`open_dialog`; one a test put on
        // screen by hand is about the one shown); one about a repository the answer left is
        // dropped.
        if let Some(modal) = opened {
            let root = opened_root.unwrap_or_else(|| self.repo_root.clone());
            if root == self.repo_root {
                self.offer_modal(root, modal);
            }
        }
    }

    /// A dialog (*File in Use* and the other questions of a git command too), the palette, a
    /// window or a menu of the app (the drop menu of a branch) is over the main view: the keys
    /// of the views under it do nothing, and what would show another repository waits.
    pub(super) fn dialog_on_top(&self) -> bool {
        self.prompt_modal.is_some()
            || self.answer_under_dialog.is_some()
            || self.branch_drop_menu.is_some()
            || self.askpass_dialog.is_some()
            || self.command_palette.is_open
            || self.clone_repo_modal.is_open
            || self.large_repo.sparse_window.is_some()
            || self.create_pr.is_some()
            || self.code_search.is_some()
            || self.range_diff.is_some()
    }

    /// Whether a dialog of CtrlGit is open, on screen or set aside while an answer is applied:
    /// what an answer checks before it asks or acts ("answer the dialog open first").
    pub(super) fn dialog_open(&self) -> bool {
        self.prompt_modal.is_some() || self.answer_under_dialog.is_some()
    }
}
