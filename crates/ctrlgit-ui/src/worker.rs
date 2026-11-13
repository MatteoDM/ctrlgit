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
}
