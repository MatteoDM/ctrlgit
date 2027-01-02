//! The messages written in the commit box, kept for each repository (`commit-messages.json`
//! beside `config.json`, [`MessageHistory`]): read once when CtrlGit starts, written on a thread
//! of its own after each commit asked for and whenever a message being written goes there
//! (`inspector/message_box.rs`), never in a frame, merged with what another CtrlGit wrote meanwhile.
//! A tab closed and CtrlGit closed put there what was being written in them, with no question
//! (decision of Matteo of 02/01/2027); only what could not be saved is asked about.

use super::CtrlGitApp;
use super::repo_display_name;
use crate::inspector::message_box::{Kept, fit_together};
use crate::modals::command_palette::{PickItem, PickKind};
use crossbeam_channel::{Sender, unbounded};
use ctrlgit_core::commit_message::{HistoryProblem, MessageHistory};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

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

/// A copy of the history to write.
struct Job {
    path: PathBuf,
    history: MessageHistory,
    /// The repository *Clear History* has just forgotten, if that is why it is written.
    cleared: Option<String>,
    /// Its number ([`Saves::asked`]).
    number: u64,
    /// Draws a frame when it could not be written, to say so.
    repaint: egui::Context,
}

/// How the writes went, for who waits for the last one and for the status bar.
struct Saves {
    /// How many were asked for, and up to which one the writer has got.
    asked: u64,
    done: u64,
    /// Why the last one failed; `None` once one works.
    failed: Option<String>,
    /// The failure was not said yet: once, not at every commit, until a write works again.
    unsaid: bool,
}

static SAVES: Mutex<Saves> = Mutex::new(Saves {
    asked: 0,
    done: 0,
    failed: None,
    unsaid: false,
});
static SAVED: Condvar = Condvar::new();

fn saves() -> MutexGuard<'static, Saves> {
    SAVES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The most the end of CtrlGit waits for the history to be on the disk. A write takes a few
/// milliseconds; another CtrlGit that keeps the file locked makes the writer give up after 2 seconds
/// and a file held by an antivirus after half a second more, and then the reason is known.
const LONGEST_WAIT: Duration = Duration::from_secs(4);

/// Waits until the writes asked for are done; why the last one failed, if it did.
fn wait_until_saved() -> Result<(), String> {
    let until = Instant::now() + LONGEST_WAIT;
    let mut saves = saves();
    while saves.done < saves.asked {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("the disk does not answer".to_string());
        }
        saves = SAVED
            .wait_timeout(saves, left)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
    saves.failed.clone().map_or(Ok(()), Err)
}

/// Writes one copy of the history, merged with the file as it is ([`BASE`]).
fn write(job: Job, cleared: &mut BTreeSet<String>) -> Result<(), String> {
    let base = BASE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_default();
    job.history
        .save_clearing(&job.path, &base, cleared)
        .map_err(|error| error.to_string())?;
    *BASE.lock().unwrap_or_else(PoisonError::into_inner) = Some(job.history);
    cleared.clear();
    Ok(())
}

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
                    cleared.extend(job.cleared.take());
                    while let Ok(mut newer) = rx.try_recv() {
                        cleared.extend(newer.cleared.take());
                        job = newer;
                    }
                    let (number, repaint) = (job.number, job.repaint.clone());
                    let failed = write(job, &mut cleared).err();
                    if let Some(error) = &failed {
                        log::warn!("could not save the commit message history: {error}");
                    }
                    let mut saves = saves();
                    saves.done = number;
                    saves.unsaid = failed.is_some() && (saves.unsaid || saves.failed.is_none());
                    saves.failed = failed;
                    drop(saves);
                    SAVED.notify_all();
                    repaint.request_repaint();
                }
            });
        if let Err(error) = spawned {
            log::warn!("could not start the commit message history's writer: {error}");
        }
        tx
    })
}

/// Where a message that left its field is found again, as the status bar says it.
pub(super) const IN_PREVIOUS: &str =
    "is in the previous messages (↑ in the commit summary, or Git: Use a Previous Commit Message…)";

/// Why a message could not take the place of the one being written.
const TOO_LONG_TO_REPLACE: &str =
    "what you wrote is over 64 KB, too long for the previous messages, and stays in its field";

impl CtrlGitApp {
    /// Keeps the message of a commit just asked for, before git runs, and empties the box: a commit
    /// git refuses or that is cancelled can be brought back too.
    pub(super) fn commit_asked(&mut self, message: &str) {
        let root = self.repo_root.clone();
        self.inspector_state.commit_asked(&root, message);
        self.save_message_history_if_changed();
    }

    /// Keeps the message written in the panel of the stopped operation, before git commits with it.
    /// It stays there: git may refuse it. `root` is the repository shown, which a dialog's answer names.
    pub(super) fn operation_message_used(&mut self, root: &str, message: &str) {
        self.inspector_state.operation_goes_on_with(message);
        if self.inspector_state.operation_message_edited() {
            self.inspector_state.record_as_newest(root, message);
            self.save_message_history_if_changed();
        }
    }

    /// Writes the history on its thread when it changed.
    fn save_message_history_if_changed(&mut self) {
        if std::mem::take(&mut self.inspector_state.history_to_save) {
            self.write_message_history(None);
        }
    }

    /// Writes the history on its thread, after *Clear History* of `cleared` when it is given.
    fn write_message_history(&self, cleared: Option<String>) {
        if let Some(path) = history_path() {
            let mut saves = saves();
            saves.asked += 1;
            let sent = writer().send(Job {
                path,
                history: self.inspector_state.message_history.clone(),
                cleared,
                number: saves.asked,
                repaint: self.repaint.clone(),
            });
            if sent.is_err() {
                // No thread to write it (the system refused one).
                saves.done = saves.asked;
                saves.unsaid |= saves.failed.is_none();
                saves.failed = Some("the thread that writes them did not start".to_string());
            }
        }
    }

    /// Every frame: the panel of the stopped operation follows the step the repository is at, what
    /// went to the history is written on its thread, and a write that failed is said, once. A few
    /// comparisons when nothing changed.
    pub(super) fn settle_written_messages(&mut self) {
        if let Some(repo) = self.repo_state.as_ref()
            && self.inspector_state.follow_the_operation(repo) == Kept::TooLong
        {
            self.set_status(
                "The message of the step that ended was over 64 KB, too long for the previous \
                 messages: it is only in its commit, if git made it",
            );
        }
        self.save_message_history_if_changed();
        let mut saves = saves();
        if saves.done < saves.asked {
            return;
        }
        if saves.failed.is_none() {
            self.inspector_state.unsaved_messages.clear();
            self.inspector_state.unsaved_commits.clear();
        } else if std::mem::take(&mut saves.unsaid) {
            let why = saves.failed.clone().unwrap_or_default();
            drop(saves);
            self.set_status(format!(
                "Could not save the previous commit messages, kept only while CtrlGit is open: {why}"
            ));
        }
    }

    /// The tab of `root` closes: what was being written there goes to its previous messages, and the
    /// repository starts from empty fields when it is opened again (decided on 14/12/2026). What to
    /// say of it, naming the repository.
    pub(super) fn leave_messages_of(&mut self, root: &str) -> Option<String> {
        let mut kept = Kept::Nothing;
        let inspector = &mut self.inspector_state;
        if root == self.repo_root {
            kept = kept
                .and(inspector.keep_operation_message(root))
                .and(inspector.keep_written(root));
            inspector.take_operation_message();
            inspector.take_commit_box();
        }
        if let Some(left) = self.operation_messages.remove(root)
            && let Some(message) = left.written()
        {
            kept = kept.and(inspector.keep_in_history(root, &message));
        }
        if let Some(view) = self.repo_views.get_mut(root) {
            let left = view.take_commit_box();
            kept = kept.and(inspector.keep_written_in(root, &left));
        }
        self.save_message_history_if_changed();
        (kept == Kept::InHistory).then(|| {
            format!(
                "The commit message you were writing in {} {IN_PREVIOUS}",
                repo_display_name(root)
            )
        })
    }

    /// The repositories whose message being written is too long for the previous ones, one sentence
    /// each: of `root`, or of all of them.
    pub(super) fn messages_too_long(&self, root: Option<&str>) -> Vec<String> {
        let inspector = &self.inspector_state;
        let mut written: Vec<(&str, String)> = Vec::new();
        written.extend(
            (inspector.commit_box().written().into_iter())
                .chain(inspector.written_for_the_operation())
                .map(|message| (self.repo_root.as_str(), message)),
        );
        for (root, view) in &self.repo_views {
            written.extend(view.written().into_iter().map(|m| (root.as_str(), m)));
        }
        for (root, message) in &self.operation_messages {
            written.extend(message.written().map(|m| (root.as_str(), m)));
        }
        let mut by_root: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (of, message) in written {
            if root.is_none_or(|root| root == of) {
                by_root.entry(of).or_default().push(message);
            }
        }
        by_root
            .into_iter()
            .filter(|(_, messages)| !fit_together(messages))
            .map(|(root, messages)| {
                let root = repo_display_name(root);
                if messages.len() > 1 {
                    return format!(
                        "The commit messages you are writing in {root} are over 64 KB together, too long for the previous messages: one is lost."
                    );
                }
                format!(
                    "The commit message you are writing in {root} is over 64 KB, too long for the previous messages: it is lost."
                )
            })
            .collect()
    }

    /// CtrlGit closes: the messages being written in every repository go to their history, which is
    /// on the disk when this returns. They stay in their fields too, if something keeps CtrlGit open.
    /// `Err` with what to ask when they could not be written.
    pub(super) fn keep_every_message(&mut self) -> Result<(), String> {
        let inspector = &mut self.inspector_state;
        for (root, view) in &self.repo_views {
            inspector.keep_written_in(root, view.commit_box());
        }
        for (root, left) in &self.operation_messages {
            if let Some(message) = left.written() {
                inspector.keep_in_history(root, &message);
            }
        }
        // The repository shown last: the newest.
        inspector.keep_operation_message(&self.repo_root);
        inspector.keep_written(&self.repo_root);
        // A commit that still runs may be stopped or refused: its message is in no field and in no
        // commit yet.
        if self.local_jobs_pending > 0 || !self.git_actions.is_empty() {
            let running = self.inspector_state.unsaved_commits.clone();
            self.inspector_state.unsaved_messages.extend(running);
        }
        let written_now = self.inspector_state.history_to_save;
        self.save_message_history_if_changed();
        if self.inspector_state.unsaved_messages.is_empty() {
            return Ok(());
        }
        // An earlier write failed: tried once more.
        if !written_now && saves().failed.is_some() {
            self.write_message_history(None);
        }
        match wait_until_saved() {
            Ok(()) => {
                self.inspector_state.unsaved_messages.clear();
                self.inspector_state.unsaved_commits.clear();
                Ok(())
            }
            Err(why) => {
                let names: Vec<String> = (self.inspector_state.unsaved_messages.iter())
                    .map(|root| repo_display_name(root))
                    .collect();
                Err(format!(
                    "The commit message you were writing in {} could not be saved with the previous ones ({why}): it is lost.",
                    names.join(", ")
                ))
            }
        }
    }

    /// The end of CtrlGit, however it came: what was typed since the window was asked to close is
    /// kept too, and the writes asked for are done.
    pub(super) fn save_messages_on_exit(&mut self) {
        if !self.quit_without_messages
            && let Err(error) = self.keep_every_message()
        {
            log::warn!("{error}");
        }
        if let Err(error) = wait_until_saved() {
            log::warn!("could not save the commit message history on exit: {error}");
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

    /// Shows the working changes with `message` in the commit box, or in the panel of the stopped
    /// operation, which takes its place.
    pub(super) fn use_previous_message(&mut self, message: &str) {
        if self.show_working_changes() {
            self.put_previous_message(message);
        }
    }

    /// Puts `message`, a previous one, in the field on screen, with the keyboard in the commit box.
    pub(super) fn put_previous_message(&mut self, message: &str) {
        let root = self.repo_root.clone();
        let stopped = self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.operation.is_some());
        let inspector = &mut self.inspector_state;
        let kept = if stopped {
            inspector.recall_operation_message(&root, message)
        } else {
            inspector.focus_message = true;
            inspector.recall_message(&root, message)
        };
        self.save_message_history_if_changed();
        match kept {
            Kept::Nothing => {}
            Kept::InHistory => self.set_status(format!("What you were writing {IN_PREVIOUS}")),
            Kept::TooLong => {
                self.set_status(format!("Nothing was replaced: {TOO_LONG_TO_REPLACE}"))
            }
        }
    }

    /// The last commit's message in the panel of the stopped operation, to amend it.
    pub(super) fn amend_from_the_panel(&mut self, last: String, message: &str) {
        let root = self.repo_root.clone();
        let kept = (self.inspector_state).amend_from_the_panel(&root, last, message);
        self.save_message_history_if_changed();
        const AMEND: &str =
            "Amend: edit the last commit's message, then Git: Commit Staged Changes";
        self.set_status(match kept {
            Kept::Nothing => AMEND.to_string(),
            Kept::InHistory => format!("{AMEND}. What you were writing {IN_PREVIOUS}"),
            Kept::TooLong => format!("Nothing was replaced: {TOO_LONG_TO_REPLACE}"),
        });
    }

    /// The AI's message for the repository shown, in place of what is in the box.
    pub(super) fn show_ai_message(&mut self, summary: String, description: String) {
        let root = self.repo_root.clone();
        let kept = (self.inspector_state).show_ai_message(&root, (summary.clone(), description));
        self.save_message_history_if_changed();
        self.set_status(match kept {
            Kept::Nothing => format!("\u{E6A2} AI generated commit message: \"{summary}\""),
            Kept::InHistory => format!(
                "\u{E6A2} AI generated commit message: \"{summary}\". What you had written {IN_PREVIOUS}"
            ),
            Kept::TooLong => {
                format!("The AI's message \"{summary}\" was not used: {TOO_LONG_TO_REPLACE}")
            }
        });
    }

    /// Forgets the messages of this repository (*Clear History* of the box's menu).
    pub(super) fn clear_message_history(&mut self) {
        let root = self.repo_root.clone();
        self.inspector_state.forget_history(&root);
        self.write_message_history(Some(root));
        self.set_status("Forgot the commit messages of this repository");
    }
}
