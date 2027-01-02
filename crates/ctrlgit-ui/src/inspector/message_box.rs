//! What is written in the commit box and in the panel of a stopped operation, and the one place
//! where that text is replaced or taken out of its field.
//!
//! Text the user wrote never goes without a word of theirs: what takes its place (the AI's answer, a
//! previous message, the message of the next step) or the field itself (a tab closed, CtrlGit closed)
//! puts it among the previous messages of the repository first ([`MessageHistory`]). What somebody
//! else put in the box (the template, the last commit's message of *Amend*, the AI's words) is not the
//! user's until it is changed, and is not kept. `tests/written_texts.rs` reads the sources and fails
//! for a file other than this one that writes these fields.
//!
//! Nothing here touches the disk: what is kept is written by `app/message_history.rs`.

use super::InspectorState;
use super::operation_panel::OperationMessageKey;
use super::panel_kit::{full_message, split_message};
use ctrlgit_core::commit_message::MessageHistory;
use ctrlgit_core::types::RepoState;

/// A message as its two fields hold it: the summary and the description.
pub type Text = (String, String);

fn is_blank((summary, description): &Text) -> bool {
    summary.trim().is_empty() && description.trim().is_empty()
}

fn same(a: &Text, b: &Text) -> bool {
    a.0.trim() == b.0.trim() && a.1.trim() == b.1.trim()
}

/// Whether `messages` of one repository can all be among its previous ones: together, or the last
/// would push the first out.
pub fn fit_together(messages: &[String]) -> bool {
    let bytes: usize = messages.iter().map(|message| message.trim().len()).sum();
    bytes <= ctrlgit_core::commit_message::HISTORY_REPO_MAX_BYTES
}

/// What became of the text a field held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kept {
    /// Nothing to keep: the field was empty, held what the user did not write, or a message that is
    /// among the previous ones already.
    #[default]
    Nothing,
    /// The user's text is among the previous messages now.
    InHistory,
    /// Too long for them (`MessageHistory::fits`).
    TooLong,
}

impl Kept {
    /// This and `other`, for what two fields held: the worse of the two.
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::TooLong, _) | (_, Self::TooLong) => Self::TooLong,
            (Self::InHistory, _) | (_, Self::InHistory) => Self::InHistory,
            _ => Self::Nothing,
        }
    }
}

/// The text of a repository's commit box, with whose it is: of the repository shown it is in the
/// fields of [`InspectorState`], of the others here (`app/repo_view.rs`).
#[derive(Clone, Debug, Default)]
pub struct CommitBox {
    pub text: Text,
    /// The last commit's message, as *Amend* put it in the box.
    amend_prefill: Option<Text>,
    /// The commit template, as it was put in the box.
    template_prefill: Option<Text>,
    /// The AI's message, as it was put in the box.
    ai_prefill: Option<Text>,
    /// Which previous message ↑ / ↓ brought back (`InspectorState::history_pos`).
    history_pos: Option<usize>,
    /// The message ↑ put aside.
    draft: Text,
}

impl CommitBox {
    fn template_untouched(&self) -> bool {
        self.template_prefill
            .as_ref()
            .is_some_and(|template| same(&self.text, template))
    }

    /// Nothing typed: empty, or the unedited template.
    fn is_blank(&self) -> bool {
        is_blank(&self.text) || self.template_untouched()
    }

    /// The messages in it that the user wrote: the one ↑ put aside, then the one in the box.
    pub fn written(&self) -> Vec<String> {
        let put_there = [
            &self.amend_prefill,
            &self.template_prefill,
            &self.ai_prefill,
        ];
        [&self.draft, &self.text]
            .into_iter()
            .filter(|text| !is_blank(text))
            .filter(|text| {
                !put_there
                    .iter()
                    .any(|put| put.as_ref().is_some_and(|put| same(text, put)))
            })
            .map(|(summary, description)| full_message(summary, description))
            .collect()
    }

    /// The message of a commit git refused, back in the box. Something typed since then is kept,
    /// with the refused message after it, so neither is lost.
    pub fn put_back(&mut self, refused: Text) {
        // The template put back after the click is not something typed; nor is the same message, brought
        // back with ↑ meanwhile.
        if self.is_blank() || same(&self.text, &refused) {
            self.text = refused;
            return;
        }
        let description = &mut self.text.1;
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(&full_message(&refused.0, &refused.1));
    }

    /// The message the AI wrote for a repository left meanwhile, unless one was written there.
    pub fn take_ai_message(&mut self, message: Text) {
        if self.is_blank() {
            self.ai_prefill = Some(message.clone());
            self.text = message;
        }
    }
}

/// The message of a stopped operation, kept while another repository is shown.
#[derive(Clone, Debug)]
pub struct OperationMessage {
    key: OperationMessageKey,
    text: Text,
    /// The message git had prepared, which the user changed.
    prepared: Text,
    /// The one git was given to go on with (`InspectorState::operation_submitted`).
    submitted: Option<Text>,
    /// `InspectorState::operation_amends`.
    amends: Option<String>,
}

impl OperationMessage {
    /// One edited at the step `repo` is at.
    #[cfg(test)]
    pub(crate) fn edited(repo: &RepoState, summary: &str) -> Self {
        let kind = repo.operation.as_deref().expect("a stopped operation");
        Self {
            key: OperationMessageKey::of(repo, kind),
            text: (summary.to_string(), String::new()),
            prepared: Text::default(),
            submitted: None,
            amends: None,
        }
    }

    /// A commit made there: the next one is a new commit.
    pub fn commit_made(&mut self) {
        self.amends = None;
    }

    pub fn written(&self) -> Option<String> {
        let edited = !same(&self.text, &self.prepared);
        (edited && !is_blank(&self.text)).then(|| full_message(&self.text.0, &self.text.1))
    }
}

impl InspectorState {
    /// Keeps `message` among the previous ones of `root` unless it is there already.
    pub fn keep_in_history(&mut self, root: &str, message: &str) -> Kept {
        if message.trim().is_empty() {
            return Kept::Nothing;
        }
        if self.message_history.holds(root, message) {
            // Of a commit git refused, and not known to be on the disk yet.
            if self.unsaved_commits.contains(root) {
                self.unsaved_messages.insert(root.to_string());
            }
            return Kept::Nothing;
        }
        if !MessageHistory::fits(message) {
            return Kept::TooLong;
        }
        if !self.message_history.record(root, message) {
            return Kept::Nothing;
        }
        self.history_to_save = true;
        self.unsaved_messages.insert(root.to_string());
        Kept::InHistory
    }

    fn keep_all(&mut self, root: &str, messages: Vec<String>) -> Kept {
        let together = match fit_together(&messages) {
            true => Kept::Nothing,
            false => Kept::TooLong,
        };
        (messages.iter()).fold(together, |kept, message| {
            kept.and(self.keep_in_history(root, message))
        })
    }

    /// The box of the repository shown, as a copy.
    pub fn commit_box(&self) -> CommitBox {
        CommitBox {
            text: (self.commit_message.clone(), self.commit_description.clone()),
            amend_prefill: self.amend_prefill.clone(),
            template_prefill: self.template_prefill.clone(),
            ai_prefill: self.ai_prefill.clone(),
            history_pos: self.history_pos,
            draft: self.history_draft.clone(),
        }
    }

    /// The box of the repository left, whose fields are empty then.
    pub fn take_commit_box(&mut self) -> CommitBox {
        let left = self.commit_box();
        self.show_commit_box(CommitBox::default());
        left
    }

    /// The box of the repository shown now.
    pub fn show_commit_box(&mut self, shown: CommitBox) {
        (self.commit_message, self.commit_description) = shown.text;
        self.amend_prefill = shown.amend_prefill;
        self.template_prefill = shown.template_prefill;
        self.ai_prefill = shown.ai_prefill;
        self.history_pos = shown.history_pos;
        self.history_draft = shown.draft;
    }

    /// Puts what the user wrote in the box of `root`, the repository shown, among its previous
    /// messages; the box stays as it is.
    pub fn keep_written(&mut self, root: &str) -> Kept {
        let written = self.commit_box().written();
        self.keep_all(root, written)
    }

    /// [`Self::keep_written`] for a box of another repository.
    pub fn keep_written_in(&mut self, root: &str, other: &CommitBox) -> Kept {
        self.keep_all(root, other.written())
    }

    /// Puts `text` in the box of `root` in place of what is there, which is kept first. Nothing
    /// changes when it is too long to be.
    fn replace_written(&mut self, root: &str, text: Text) -> Kept {
        // Nor is anything of the history pushed out then.
        if !fit_together(&self.commit_box().written()) {
            return Kept::TooLong;
        }
        let kept = self.keep_written(root);
        if kept != Kept::TooLong {
            (self.commit_message, self.commit_description) = text;
            self.history_draft = Text::default();
            self.history_pos = None;
        }
        kept
    }

    /// Puts `message`, a previous one, in the box of `root` (from the box's menu or the palette).
    pub fn recall_message(&mut self, root: &str, message: &str) -> Kept {
        self.replace_written(root, split_message(message))
    }

    /// Puts the message the AI wrote in the box of `root`.
    pub fn show_ai_message(&mut self, root: &str, message: Text) -> Kept {
        let kept = self.replace_written(root, message.clone());
        if kept != Kept::TooLong {
            self.ai_prefill = Some(message);
        }
        kept
    }

    /// The message ↑ put aside is left behind: it goes among the previous ones of `root`. Too long to,
    /// it stays aside.
    fn leave_draft(&mut self, root: &str) -> Kept {
        let mut aside = self.commit_box();
        aside.text = Text::default();
        let kept = self.keep_all(root, aside.written());
        if kept != Kept::TooLong {
            self.history_draft = Text::default();
        }
        kept
    }

    /// *Clear History*: the previous messages of `root` are forgotten. A message ↑ put aside is back in
    /// the box in place of the one brought back; if that one was edited it stays, and the one put aside
    /// is the first of the new history.
    pub fn forget_history(&mut self, root: &str) {
        let shown = (self.commit_message.clone(), self.commit_description.clone());
        let unedited = self
            .history_pos
            .and_then(|pos| self.message_history.messages(root).get(pos))
            .is_some_and(|message| same(&split_message(message), &shown));
        self.message_history.clear(root);
        self.history_pos = None;
        if unedited && !is_blank(&self.history_draft) {
            (self.commit_message, self.commit_description) =
                std::mem::take(&mut self.history_draft);
        } else {
            self.leave_draft(root);
        }
    }

    /// The commit of `message` was asked for and goes to git: it is the newest of the previous
    /// messages, where one git refuses or that is cancelled is found too, and the box is empty. A
    /// draft ↑ had put aside goes there before it, or back in the box when they don't both fit.
    pub fn commit_asked(&mut self, root: &str, message: &str) {
        let draft = full_message(&self.history_draft.0, &self.history_draft.1);
        if fit_together(&[draft, message.to_string()]) {
            self.leave_draft(root);
        }
        self.record_as_newest(root, message);
        if !MessageHistory::fits(message) {
            self.long_commits.insert(root.to_string());
        }
        self.history_pos = None;
        (self.commit_message, self.commit_description) = std::mem::take(&mut self.history_draft);
    }

    /// The commit is made. *Amend* applies to one commit, as in other GUIs: the next one is a new
    /// commit, whose message starts from the template again, as git's editor does.
    pub fn commit_made(&mut self) {
        self.amend = false;
        // Still there when the message was that of the operation's panel.
        self.take_last_commit_back();
        self.fill_from_template();
    }

    /// Keeps `message` as the newest of the previous ones of `root`.
    pub fn record_as_newest(&mut self, root: &str, message: &str) {
        if self.message_history.record(root, message) {
            self.history_to_save = true;
            self.unsaved_commits.insert(root.to_string());
        }
    }

    /// The message of a commit git refused, back in the box.
    pub fn put_back_refused(&mut self, refused: Text) {
        let mut shown = self.take_commit_box();
        shown.put_back(refused);
        self.show_commit_box(shown);
    }

    /// *Amend* ticked over a box with nothing typed: it starts from the last commit's message.
    pub fn start_from_last_commit(&mut self, message: &str) {
        if !self.message_is_blank() {
            return;
        }
        let text = split_message(message);
        (self.commit_message, self.commit_description) = text.clone();
        self.amend_prefill = Some(text);
    }

    /// *Amend* unticked: the last commit's message goes if it was not edited.
    pub fn take_last_commit_back(&mut self) {
        if let Some((summary, description)) = self.amend_prefill.take()
            && self.commit_message == summary
            && self.commit_description == description
        {
            self.commit_message.clear();
            self.commit_description.clear();
        }
    }

    /// The box still holds the commit template as it was put there: git's "you did not edit
    /// the message".
    pub fn template_untouched(&self) -> bool {
        self.template_prefill
            .as_ref()
            .is_some_and(|(summary, description)| {
                self.commit_message.trim() == summary.trim()
                    && self.commit_description.trim() == description.trim()
            })
    }

    /// Nothing typed: the box is empty or holds the unedited template.
    pub fn message_is_blank(&self) -> bool {
        (self.commit_message.trim().is_empty() && self.commit_description.trim().is_empty())
            || self.template_untouched()
    }

    /// Starts an empty box from the commit template, as `git commit` starts its editor from it.
    /// Not while amending, whose box starts from the last commit's message.
    pub fn fill_from_template(&mut self) {
        let Some(template) = self.template_offered.as_deref() else {
            return;
        };
        if self.amend
            || !self.commit_message.trim().is_empty()
            || !self.commit_description.trim().is_empty()
        {
            return;
        }
        let text = split_message(template);
        (self.commit_message, self.commit_description) = text.clone();
        self.template_prefill = Some(text);
    }

    /// The repository's template is `template` now (read with its identity): an empty box, or
    /// one still holding the previous template, starts from it. Cheap enough for every frame.
    pub fn offer_template(&mut self, template: Option<&str>) {
        if self.template_offered.as_deref() == template {
            return;
        }
        if self.template_untouched() {
            self.commit_message.clear();
            self.commit_description.clear();
        }
        self.template_prefill = None;
        self.template_offered = template.map(str::to_string);
        self.fill_from_template();
    }

    /// ↑ (`older`) or ↓ in the summary: the messages of `root`, newest first, then back to the one
    /// being written. A message brought back and edited is the one being written from then on, and
    /// the one put aside before it goes among the previous ones. Nothing moves when it is too long to.
    pub fn step_history(&mut self, root: &str, older: bool) -> Kept {
        let messages = self.message_history.messages(root);
        if messages.is_empty() && is_blank(&self.history_draft) {
            return Kept::Nothing;
        }
        let shown = (
            self.commit_message.trim().to_string(),
            self.commit_description.trim().to_string(),
        );
        if let Some(pos) = self.history_pos
            && messages
                .get(pos)
                .is_none_or(|message| split_message(message) != shown)
        {
            self.history_pos = None;
        }
        if self.history_pos.is_none() {
            if !older {
                // Too long to be left behind, it is given back, and the one in the box is kept.
                let (summary, description) = &self.history_draft;
                if MessageHistory::fits(&full_message(summary, description)) {
                    return Kept::Nothing;
                }
                let draft = std::mem::take(&mut self.history_draft);
                let kept = self.replace_written(root, draft.clone());
                if kept == Kept::TooLong {
                    self.history_draft = draft;
                }
                return kept;
            }
            if self.message_history.messages(root).is_empty() {
                return Kept::Nothing;
            }
            if self.leave_draft(root) == Kept::TooLong {
                return Kept::TooLong;
            }
            self.history_draft = (
                std::mem::take(&mut self.commit_message),
                std::mem::take(&mut self.commit_description),
            );
        }
        let messages = self.message_history.messages(root);
        let next = match (self.history_pos, older) {
            (None, _) => Some(0),
            (Some(pos), true) => Some((pos + 1).min(messages.len() - 1)),
            (Some(0), false) => None,
            (Some(pos), false) => Some(pos - 1),
        };
        (self.commit_message, self.commit_description) = match next {
            Some(pos) => split_message(&messages[pos]),
            None => std::mem::take(&mut self.history_draft),
        };
        self.history_pos = next;
        Kept::Nothing
    }

    /// Adds `Co-authored-by: <ident>` at the end of the description, in its trailer block.
    pub fn add_coauthor(&mut self, ident: &str) {
        self.commit_description = ctrlgit_core::commit_message::with_trailer(
            &self.commit_description,
            ctrlgit_core::commit_message::CO_AUTHORED_BY,
            ident,
        );
    }

    /// Whether the message in the operation's panel is no longer the one git prepared.
    pub fn operation_message_edited(&self) -> bool {
        self.operation_message_key.is_some()
            && (
                self.operation_summary.as_str(),
                self.operation_description.as_str(),
            ) != (
                self.operation_prepared.0.as_str(),
                self.operation_prepared.1.as_str(),
            )
    }

    fn operation_message(&self) -> Option<OperationMessage> {
        Some(OperationMessage {
            key: self.operation_message_key.clone()?,
            text: (
                self.operation_summary.clone(),
                self.operation_description.clone(),
            ),
            prepared: self.operation_prepared.clone(),
            submitted: self.operation_submitted.clone(),
            amends: self.operation_amends.clone(),
        })
    }

    /// The message the user wrote in the operation's panel, if they did.
    pub fn written_for_the_operation(&self) -> Option<String> {
        self.operation_message_edited()
            .then(|| self.operation_message()?.written())
            .flatten()
    }

    /// Puts the message the user wrote in the panel of `root`'s operation among its previous
    /// messages; the panel stays as it is.
    pub fn keep_operation_message(&mut self, root: &str) -> Kept {
        let written = self.written_for_the_operation();
        self.keep_all(root, written.into_iter().collect())
    }

    /// The message edited in the panel of the repository left, for the return to it.
    pub fn take_operation_message(&mut self) -> Option<OperationMessage> {
        let theirs = self.operation_message_edited() || self.operation_amends.is_some();
        let left = self.operation_message().filter(|_| theirs);
        self.show_operation_message_kept(None);
        left
    }

    /// The message edited in the panel of the repository shown now, if one was kept.
    pub fn show_operation_message_kept(&mut self, kept: Option<OperationMessage>) {
        self.operation_amends = kept.as_ref().and_then(|kept| kept.amends.clone());
        let (key, text, prepared, submitted) = match kept {
            Some(kept) => (Some(kept.key), kept.text, kept.prepared, kept.submitted),
            None => Default::default(),
        };
        self.operation_message_key = key;
        (self.operation_summary, self.operation_description) = text;
        self.operation_prepared = prepared;
        self.operation_submitted = submitted;
    }

    /// Git goes on with `message` at the step the panel shows, and may stop or be refused there.
    pub fn operation_goes_on_with(&mut self, message: &str) {
        self.operation_submitted = Some(split_message(message));
    }

    /// Puts `message`, a previous one, in the operation's panel in place of what the user wrote
    /// there, which is kept first. Nothing changes when it is too long to be.
    pub fn recall_operation_message(&mut self, root: &str, message: &str) -> Kept {
        let kept = self.keep_operation_message(root);
        if kept != Kept::TooLong {
            (self.operation_summary, self.operation_description) = split_message(message);
        }
        kept
    }

    /// *Git: Amend Last Commit…* at a stop: the panel holds `message`, that of the commit `last`, and its next
    /// commit amends it. What the user wrote there is kept first; too long to be, nothing changes.
    pub fn amend_from_the_panel(&mut self, root: &str, last: String, message: &str) -> Kept {
        let kept = self.recall_operation_message(root, message);
        self.operation_amends = (kept != Kept::TooLong).then_some(last);
        kept
    }

    /// The panel shows the message git prepared for the step `repo` stopped at, and what the user
    /// makes of it for as long as the step is the same one ([`OperationMessageKey`]). At another step,
    /// or once the operation ended, what they wrote is kept first. A comparison a frame.
    pub fn follow_the_operation(&mut self, repo: &RepoState) -> Kept {
        let key = repo
            .operation
            .as_deref()
            .map(|kind| OperationMessageKey::of(repo, kind));
        let prepared = || {
            repo.operation_detail
                .as_ref()
                .filter(|_| repo.operation.is_some())
                .and_then(|detail| detail.message.as_deref())
                .map(split_message)
                .unwrap_or_default()
        };
        match (&self.operation_message_key, &key) {
            (None, None) => return Kept::Nothing,
            (Some(shown), Some(now)) if shown == now => return Kept::Nothing,
            (Some(shown), Some(now))
                if self.operation_message_edited() || self.operation_amends.is_some() =>
            {
                // What could not be read for an instant (a file of git's held by another program) is
                // no other step.
                if repo.operation_detail.is_none() && shown.kind == now.kind {
                    return Kept::Nothing;
                }
                if shown.same_step(now) {
                    if !shown.says_another_message(now) {
                        return Kept::Nothing;
                    }
                    // Going on writes the message in git's own file: git's is the one given to it, and
                    // what was typed since is the user's (counter-review of phase 7).
                    let typed = (
                        self.operation_summary.clone(),
                        self.operation_description.clone(),
                    );
                    if let Some(submitted) = &self.operation_submitted {
                        if !same(submitted, &typed) {
                            self.operation_prepared = prepared();
                            self.operation_message_key = key;
                            return Kept::Nothing;
                        }
                        // Git has it: there is nothing to keep.
                        self.operation_prepared = typed;
                    }
                }
            }
            _ => {}
        }
        let kept = self.keep_operation_message(&repo.root);
        let prepared = prepared();
        (self.operation_summary, self.operation_description) = prepared.clone();
        self.operation_prepared = prepared;
        self.operation_message_key = key;
        self.operation_submitted = None;
        self.operation_amends = None;
        kept
    }
}
