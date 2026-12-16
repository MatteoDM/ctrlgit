//! The messages written in the commit box, kept for each repository (`commit-messages.json`
//! beside `config.json`, [`MessageHistory`]): read once when CtrlGit starts, written on a thread
//! of its own after each commit asked for, never in a frame.

use super::CtrlGitApp;
use crate::modals::command_palette::{PickItem, PickKind};
use crossbeam_channel::{Sender, unbounded};
use ctrlgit_core::commit_message::MessageHistory;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Where the history is kept; `None` in a test not isolated in a folder of its own, which must
/// never write the user's own files.
fn history_path() -> Option<PathBuf> {
    if cfg!(test) && std::env::var_os(ctrlgit_core::config::CONFIG_DIR_ENV).is_none() {
        return None;
    }
    Some(MessageHistory::default_path())
}

/// The history saved by the last run of CtrlGit.
pub(super) fn load_message_history() -> MessageHistory {
    history_path()
        .map(|path| MessageHistory::load(&path))
        .unwrap_or_default()
}

/// The thread that writes the history: one at a time, and only the newest of the copies
/// waiting, so two quick commits never leave the older one on disk.
fn writer() -> &'static Sender<(PathBuf, MessageHistory)> {
    static WRITER: OnceLock<Sender<(PathBuf, MessageHistory)>> = OnceLock::new();
    WRITER.get_or_init(|| {
        let (tx, rx) = unbounded::<(PathBuf, MessageHistory)>();
        let spawned = std::thread::Builder::new()
            .name("commit-message-history".into())
            .spawn(move || {
                while let Ok(mut job) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        job = newer;
                    }
                    if let Err(error) = job.1.save(&job.0) {
                        log::warn!("could not save the commit message history: {error}");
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
        if let Some(path) = history_path() {
            let _ = writer().send((path, self.inspector_state.message_history.clone()));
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
        self.save_message_history();
        self.set_status("Forgot the commit messages of this repository");
    }
}
