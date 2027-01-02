//! What a question needs to know before it is answered, read on a thread from the moment its dialog is
//! made; the git it runs stops when the dialog goes.

use super::*;
use ctrlgit_core::ops::CommitsLeft;

/// A read a dialog waits for, or shows once it is there.
#[derive(Clone)]
pub struct QuestionRead<T> {
    answer: crossbeam_channel::Receiver<Result<T, String>>,
    read: Option<Result<T, String>>,
    _stop: std::sync::Arc<crate::branch_menu::StopRead>,
}

/// The same for every read: the same question asked twice is one (`offer_modal`).
impl<T> std::fmt::Debug for QuestionRead<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("QuestionRead")
    }
}

impl<T: Send + 'static> QuestionRead<T> {
    pub(super) fn start(
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Self {
        let stop = crate::branch_menu::StopRead::default();
        let cancel = stop.0.clone();
        let answer = crate::worker::on_thread(ctx, "ctrlgit-question", move || {
            ctrlgit_core::git::exec::cancellable(cancel, work)
        });
        Self {
            answer,
            read: None,
            _stop: std::sync::Arc::new(stop),
        }
    }

    /// A read a test answers when it wants.
    #[cfg(test)]
    pub(super) fn answered_by(answer: crossbeam_channel::Receiver<Result<T, String>>) -> Self {
        Self {
            answer,
            read: None,
            _stop: std::sync::Arc::default(),
        }
    }

    /// A read that is over.
    #[cfg(test)]
    pub(super) fn read(answer: T) -> Self {
        Self {
            read: Some(Ok(answer)),
            ..Self::answered_by(crossbeam_channel::never())
        }
    }

    /// The answer, `None` while it is read.
    pub(super) fn poll(&mut self) -> Option<&Result<T, String>> {
        if self.read.is_none() {
            self.read =
                crate::worker::answer_or(&self.answer, || Err(crate::worker::LOST.to_string()));
        }
        self.read.as_ref()
    }

    /// Whether the answer shown is still to come.
    pub(super) fn waits(&self) -> bool {
        self.read.is_none()
    }
}

/// Where the commits of a branch about to be force-deleted are besides it.
pub type BranchCommitsRead = QuestionRead<ctrlgit_core::ops::BranchCommits>;

pub(super) fn commits_of_a_branch(
    ctx: &egui::Context,
    root: &str,
    name: &str,
) -> BranchCommitsRead {
    let (root, name) = (root.to_string(), name.to_string());
    QuestionRead::start(ctx, move || {
        ctrlgit_core::ops::commits_of_a_branch(&root, &name).map_err(|e| e.to_string())
    })
}

/// The commits only the references a question deletes have. The question does not wait for it: git keeps
/// those commits until it cleans up, and in a long history the look may take seconds.
pub type LeftRead = QuestionRead<CommitsLeft>;

/// Of the references `going`: full names.
pub(super) fn commits_only_in(ctx: &egui::Context, root: &str, going: Vec<String>) -> LeftRead {
    let root = root.to_string();
    QuestionRead::start(ctx, move || {
        ctrlgit_core::ops::commits_only_in(&root, &going).map_err(|e| e.to_string())
    })
}

/// The most of the last commit's words shown: the room of the note is for so many.
const LAST_SHOWN: usize = 80;

/// What a question says of the commits only what it deletes has.
fn said_of_those_left(count: usize, last: &str) -> String {
    let (have, them) = match count {
        1 => ("1 commit is".to_string(), "it"),
        n => (format!("{n} commits are"), "them"),
    };
    let more = last.char_indices().nth(LAST_SHOWN);
    let last = more.map_or(last.to_string(), |(end, _)| {
        format!("{}\u{2026}", last[..end].trim_end())
    });
    let stop = if more.is_some() { "" } else { "." };
    format!(
        "{} {have} in no other branch or tag, the last {last}{stop} Nothing will name {them}: until git cleans \
         up, the Reflog or Find Lost Commits has {them}.",
        Codicon::Warning.glyph()
    )
}

/// Of the branches that go with the remote `name`.
pub(super) fn commits_only_a_remote_has(ctx: &egui::Context, root: &str, name: &str) -> LeftRead {
    let (root, name) = (root.to_string(), name.to_string());
    QuestionRead::start(ctx, move || {
        ctrlgit_core::ops::commits_only_a_remote_has(&root, &name).map_err(|e| e.to_string())
    })
}

impl LeftRead {
    /// What goes with a name, above the buttons, which are on meanwhile: it has the same room before and
    /// after the answer, or they would move under a click.
    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        let (text, color) = match self.poll() {
            None => (
                "Looking for commits in no other branch or tag\u{2026}".to_string(),
                text_muted(),
            ),
            Some(Ok(left)) => match left.commits.first() {
                None => (
                    "No commit is left without a name.".to_string(),
                    text_muted(),
                ),
                Some((_, last)) => (said_of_those_left(left.count, last), warning()),
            },
            Some(Err(error)) => (
                format!("Could not look for commits in no other branch or tag: {error}"),
                warning(),
            ),
        };
        let lay_out = |text: String, color, rows| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let width = ui.available_width();
            let mut job = egui::text::LayoutJob::simple(text, font, color, width);
            job.wrap.max_rows = rows;
            ui.painter().layout_job(job)
        };
        let longest = said_of_those_left(10_000, &"1234567 a word ".repeat(6));
        let room = lay_out(longest, color, usize::MAX);
        let shown = lay_out(text.clone(), color, room.rows.len());
        let cut = shown.elided;
        ui.add_space(6.0);
        let below = (room.size().y - shown.size().y).max(0.0);
        let label = ui.label(shown);
        if cut {
            label.on_hover_text(text);
        }
        ui.add_space(below);
    }
}
