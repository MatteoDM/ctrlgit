//! The answer of a thread started for one piece of work, read a frame at a time.

use crossbeam_channel::{Receiver, TryRecvError};

/// The answer on `rx`, the channel of one thread's one answer: `None` while it works; `lost()`
/// when the thread ended without answering — it panicked (recorded in the crash log), or it never
/// started — so that what waits for it (a window that can't close while it runs, a spinner) is
/// not left waiting forever.
pub(crate) fn answer_or<T>(rx: &Receiver<T>, lost: impl FnOnce() -> T) -> Option<T> {
    match rx.try_recv() {
        Ok(answer) => Some(answer),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(lost()),
    }
}

/// Runs `work` on a thread named `name`, its one answer sent to the returned channel (read it
/// with [`answer_or`]) and the window repainted. A thread that can't start leaves the channel
/// closed, which [`answer_or`] reads at once as an answer lost.
pub(crate) fn on_thread<T: Send + 'static>(
    ctx: &egui::Context,
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = crossbeam_channel::bounded(1);
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    if let Err(error) = spawned {
        log::warn!("could not start the {name} thread: {error}");
    }
    rx
}

/// Frees `value` on a thread of its own instead of this one: what a history read again
/// replaces (every row's strings, the graph's index of them) took 20-110 ms to free on the UI
/// thread on 100 000-300 000 rows of the Linux kernel. Freed here if no thread starts.
pub(crate) fn free_on_thread<T: Send + 'static>(value: T) {
    let _ = std::thread::Builder::new()
        .name("ctrlgit-free".into())
        .spawn(move || drop(value));
}

/// What [`answer_or`] says when the thread gave no answer.
pub(crate) const LOST: &str =
    "CtrlGit hit an internal error and this stopped; details are in ctrlgit_crash.log";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_that_ends_without_answering_is_an_answer_too() {
        let (tx, rx) = crossbeam_channel::bounded::<Result<u8, String>>(1);
        assert_eq!(answer_or(&rx, || Err(LOST.into())), None, "still working");
        tx.send(Ok(1)).unwrap();
        assert_eq!(answer_or(&rx, || Err(LOST.into())), Some(Ok(1)));

        let (tx, rx) = crossbeam_channel::bounded::<Result<u8, String>>(1);
        std::thread::spawn(move || {
            let _keep = tx;
            panic!("a bug");
        })
        .join()
        .unwrap_err();
        assert_eq!(answer_or(&rx, || Err(LOST.into())), Some(Err(LOST.into())));
    }

    #[test]
    fn a_value_freed_on_a_thread_is_dropped_there() {
        struct Noisy(crossbeam_channel::Sender<Option<String>>);
        impl Drop for Noisy {
            fn drop(&mut self) {
                let name = std::thread::current().name().map(str::to_string);
                let _ = self.0.send(name);
            }
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        free_on_thread(Noisy(tx));
        let dropped_on = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("dropped");
        assert_eq!(dropped_on.as_deref(), Some("ctrlgit-free"));
    }
}
