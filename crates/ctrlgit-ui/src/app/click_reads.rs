//! Reads that a click asks for (a commit message, a rebase plan, the reflog, a file as
//! committed): git runs on a thread and the answer is applied in `logic()`, so the frame of the
//! click starts no git process and the window does not stop while git starts (100 ms to a
//! second under an antivirus; docs/reviews/CODE_REVIEW_2026-11.md, 2.8).

use super::CtrlGitApp;

/// The repository a read was made in, and what to do with its answer.
pub(super) type ReadAnswer = (String, Box<dyn FnOnce(&mut CtrlGitApp) + Send>);

impl CtrlGitApp {
    /// Runs `read` with the repository's root on a thread, then `then` with its answer on the
    /// UI thread, unless another repository was opened meanwhile.
    pub(super) fn read_then<T: Send + 'static>(
        &mut self,
        name: &'static str,
        read: impl FnOnce(&str) -> T + Send + 'static,
        then: impl FnOnce(&mut CtrlGitApp, T) + Send + 'static,
    ) {
        let root = self.repo_root.clone();
        let (tx, repaint) = (self.read_answers_tx.clone(), self.repaint.clone());
        let spawned = std::thread::Builder::new()
            .name(format!("ctrlgit-read-{name}"))
            .spawn(move || {
                let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(&root)));
                let apply: Box<dyn FnOnce(&mut CtrlGitApp) + Send> = match read {
                    Ok(value) => Box::new(move |app| then(app, value)),
                    Err(_) => Box::new(move |app| {
                        app.set_status(format!("Could not read the {name}: the read stopped"))
                    }),
                };
                let _ = tx.send((root, apply));
                repaint.request_repaint();
            });
        match spawned {
            Ok(_) => self.reads_pending += 1,
            Err(error) => self.set_status(format!("Could not read the {name}: {error}")),
        }
    }

    /// Applies the answers that came in since the last frame.
    pub(super) fn apply_read_answers(&mut self) {
        while let Ok((root, apply)) = self.read_answers_rx.try_recv() {
            self.reads_pending = self.reads_pending.saturating_sub(1);
            if root == self.repo_root {
                self.apply_answer(apply);
            }
        }
    }
}
