//! The messages written in the commit box, kept for each repository (`commit-messages.json`
//! beside `config.json`, [`MessageHistory`]): read once when CtrlGit starts, written on a thread
//! of its own after each commit asked for, never in a frame, merged with what another CtrlGit
//! wrote meanwhile.

use super::CtrlGitApp;
use crate::modals::command_palette::{PickItem, PickKind};
use crossbeam_channel::{Sender, unbounded};
use ctrlgit_core::commit_message::{HistoryProblem, MessageHistory};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

/// Where the history is kept; `None` in a test not isolated in a folder of its own, which must
/// never write the user's own files.
fn history_path() -> Option<PathBuf> {
    if cfg!(test) && std::env::var_os(ctrlgit_core::config::CONFIG_DIR_ENV).is_none() {
        return None;
    }
    Some(MessageHistory::default_path())
}

/// What this process last read from the history file or wrote to it: the base of the merge
/// each save makes with the file as another CtrlGit may have written it since
/// ([`MessageHistory::save`]). Set by the load, then by the writer after each save.
static BASE: Mutex<Option<MessageHistory>> = Mutex::new(None);

/// The history saved by the last run of CtrlGit, and what could not be kept of it.
pub(super) fn load_message_history() -> (MessageHistory, Option<HistoryProblem>) {
    let Some(path) = history_path() else {
        return (MessageHistory::default(), None);
    };
    let (history, problem) = MessageHistory::load(&path);
    *BASE.lock().unwrap_or_else(PoisonError::into_inner) = Some(history.clone());
    (history, problem)
}

/// What the status bar says once when the history file was not read whole (decision Q6 of the
/// 0.34 plan): where the file as it was is kept.
pub(super) fn problem_message(problem: &HistoryProblem) -> String {
    match problem {
        HistoryProblem::NotRead {
            backup: Some(backup),
        } => format!(
            "Could not read commit-messages.json: the previous commit messages start empty. \
             The file as it was is in {}.",
            backup.display()
        ),
        HistoryProblem::NotRead { backup: None } => "Could not read commit-messages.json: the \
            previous commit messages start empty. It could not be copied aside, so it is not \
            written over."
            .to_string(),
        HistoryProblem::Trimmed { large, backup } => format!(
            "commit-messages.json was over {}: the oldest messages were left out. The file as \
             it was is in {}.",
            if *large { "4 MB" } else { "its limits" },
            backup.display()
        ),
    }
}

/// A copy of the history to write: where, the history, and the repository *Clear History* has
/// just forgotten, if that is why it is written.
type Job = (PathBuf, MessageHistory, Option<String>);

/// The thread that writes the history: one at a time, and only the newest of the copies
/// waiting, so two quick commits never leave the older one on disk. Each save merges with the
/// file as it is ([`BASE`]); the repositories cleared since the last save that worked forget in
/// the file the messages another CtrlGit wrote for them too ([`MessageHistory::save_clearing`]).
fn writer() -> &'static Sender<Job> {
    static WRITER: OnceLock<Sender<Job>> = OnceLock::new();
    WRITER.get_or_init(|| {
        let (tx, rx) = unbounded::<Job>();
        let spawned = std::thread::Builder::new()
            .name("commit-message-history".into())
            .spawn(move || {
                let mut cleared = BTreeSet::new();
                while let Ok(mut job) = rx.recv() {
                    cleared.extend(job.2.take());
                    while let Ok(mut newer) = rx.try_recv() {
                        cleared.extend(newer.2.take());
                        job = newer;
                    }
                    let base = BASE
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .clone()
                        .unwrap_or_default();
                    match job.1.save_clearing(&job.0, &base, &cleared) {
                        Ok(()) => {
                            *BASE.lock().unwrap_or_else(PoisonError::into_inner) = Some(job.1);
                            cleared.clear();
                        }
                        Err(error) => {
                            log::warn!("could not save the commit message history: {error}");
                        }
                    }
                }
            });
        if let Err(error) = spawned {
            log::warn!("could not start the commit message history's writer: {error}");
        }
        tx
    })
}

impl CtrlGitApp {
    /// Keeps the message of a commit just asked for, before git runs: a commit git refuses or
    /// that is cancelled can be brought back too.
    pub(super) fn record_commit_message(&mut self, message: &str) {
        let root = self.repo_root.clone();
        let state = &mut self.inspector_state;
        state.history_pos = None;
        if state.message_history.record(&root, message) {
            self.save_message_history();
        }
    }

    /// Writes the history on its thread.
    pub(super) fn save_message_history(&self) {
        self.write_message_history(None);
    }

    /// Writes the history on its thread, after *Clear History* of `cleared` when it is given.
    fn write_message_history(&self, cleared: Option<String>) {
        if let Some(path) = history_path() {
            let _ = writer().send((path, self.inspector_state.message_history.clone(), cleared));
        }
    }

    /// *Git: Use a Previous Commit Message…*: the messages of this repository, the newest first.
    pub(super) fn open_previous_messages_pick(&mut self) {
        let items = self
            .inspector_state
            .message_history
            .messages(&self.repo_root)
            .iter()
            .map(|message| {
                let (summary, description) = crate::inspector::panel_kit::split_message(message);
                PickItem {
                    label: summary,
                    detail: description.lines().next().unwrap_or_default().to_string(),
                    value: message.clone(),
                }
            })
            .collect();
        self.command_palette.open_pick(
            PickKind::PreviousCommitMessage,
            "Use a previous commit message",
            items,
        );
    }

    /// Puts `message` in the commit box, with the keyboard in it.
    pub(super) fn use_previous_message(&mut self, message: &str) {
        if !self.show_working_changes() {
            return;
        }
        self.inspector_state.recall_message(message);
        self.inspector_state.focus_message = true;
    }

    /// Forgets the messages of this repository (*Clear History* of the box's menu).
    pub(super) fn clear_message_history(&mut self) {
        let root = self.repo_root.clone();
        let state = &mut self.inspector_state;
        state.message_history.clear(&root);
        state.history_pos = None;
        self.write_message_history(Some(root));
        self.set_status("Forgot the commit messages of this repository");
    }
}
