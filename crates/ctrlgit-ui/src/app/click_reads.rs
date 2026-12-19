//! Reads that a click asks for (a commit message, a rebase plan, the reflog, a file as
//! committed): git runs on a thread and the answer is applied in `logic()`, so the frame of the
//! click starts no git process and the window does not stop while git starts (100 ms to a
//! second under an antivirus; docs/reviews/CODE_REVIEW_2026-11.md, 2.8).

use super::CtrlGitApp;
use std::borrow::Cow;

/// The repository a read was made in, its name, and what to do with its answer.
pub(super) type ReadAnswer = (
    String,
    Cow<'static, str>,
    Box<dyn FnOnce(&mut CtrlGitApp) + Send>,
);

/// Makes the next reads fail to start their thread, as a system out of threads does.
#[cfg(test)]
pub(super) static NO_THREAD: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

impl CtrlGitApp {
    /// Runs `read` with the repository's root on a thread, then `then` with its answer on the
    /// UI thread, unless another repository was opened meanwhile.
    pub(super) fn read_then<T: Send + 'static>(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        read: impl FnOnce(&str) -> T + Send + 'static,
        then: impl FnOnce(&mut CtrlGitApp, T) + Send + 'static,
    ) {
        let root = self.repo_root.clone();
        self.read_then_in(&root, name, read, then);
    }

    /// [`Self::read_then`] in the repository at `root`: the one a dialog is about
    /// (`app/dialog_runs.rs`), which is shown. The answer is applied only while it is. Whether the
    /// thread started: without it no answer comes, as the status bar says.
    pub(super) fn read_then_in<T: Send + 'static>(
        &mut self,
        root: &str,
        name: impl Into<Cow<'static, str>>,
        read: impl FnOnce(&str) -> T + Send + 'static,
        then: impl FnOnce(&mut CtrlGitApp, T) + Send + 'static,
    ) -> bool {
        let (root, name) = (root.to_string(), name.into());
        let shown = name.clone();
        let (tx, repaint) = (self.read_answers_tx.clone(), self.repaint.clone());
        let builder = std::thread::Builder::new().name(format!("ctrlgit-read-{name}"));
        let read_and_answer = move || {
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(&root)));
            let apply: Box<dyn FnOnce(&mut CtrlGitApp) + Send> = match read {
                Ok(value) => Box::new(move |app| then(app, value)),
                Err(_) => {
                    let name = name.clone();
                    Box::new(move |app| {
                        app.set_status(format!("Could not read the {name}: the read stopped"))
                    })
                }
            };
            let _ = tx.send((root, name, apply));
            repaint.request_repaint();
        };
        #[cfg(not(test))]
        let spawned = builder.spawn(read_and_answer);
        #[cfg(test)]
        let spawned = match NO_THREAD.load(std::sync::atomic::Ordering::Relaxed) {
            true => Err(std::io::Error::other("no thread left")),
            false => builder.spawn(read_and_answer),
        };
        match spawned {
            Ok(_) => {
                self.reads_pending += 1;
                true
            }
            Err(error) => {
                self.set_status(format!("Could not read the {shown}: {error}"));
                false
            }
        }
    }

    /// [`Self::read_then`] for a read whose answer asks a question or acts (the plan of a drop,
    /// of an undo): one at a time in a repository. Asked again while it runs (Delete held down,
    /// a button double-clicked), nothing more is read, and the answer on its way asks once
    /// (review 2026-11-26, M11). The same read of a repository left meanwhile, whose answer
    /// will be dropped, holds nothing back (R12).
    pub(super) fn read_once_then<T: Send + 'static>(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        read: impl FnOnce(&str) -> T + Send + 'static,
        then: impl FnOnce(&mut CtrlGitApp, T) + Send + 'static,
    ) {
        let name = name.into();
        let key = (self.repo_root.clone(), name.clone());
        if !self.reads_in_flight.insert(key.clone()) {
            self.set_status(format!(
                "Still reading the {}: it asks once that is done",
                key.1
            ));
            return;
        }
        let pending = self.reads_pending;
        self.read_then(name, read, then);
        if self.reads_pending == pending {
            // Not started: nothing is in flight.
            self.reads_in_flight.remove(&key);
        }
    }

    /// Applies the answers that came in since the last frame.
    pub(super) fn apply_read_answers(&mut self) {
        while let Ok((root, name, apply)) = self.read_answers_rx.try_recv() {
            self.reads_pending = self.reads_pending.saturating_sub(1);
            self.reads_in_flight.remove(&(root.clone(), name));
            if root == self.repo_root {
                self.apply_answer(apply);
            }
        }
    }
}
