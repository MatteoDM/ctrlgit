//! A reader that only reads what is wanted now: one thread, and one request waiting at most.
//!
//! A click on a file or a commit reads its diff or details in the background. Holding an arrow
//! key asks for a new one 30 times a second; with a thread per request they all ran at once, each
//! with its own gix handle and caches, slowing down the one read still wanted, the last. Here a
//! request replaces the one waiting, and the reader takes the newest when it is free.

use std::sync::{Arc, Condvar, Mutex, PoisonError};

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Slot {
    waiting: Option<Job>,
    started: bool,
    /// Jobs taken by the reader and not finished: for tests.
    running: usize,
}

/// One reader thread and the request waiting for it.
#[derive(Clone)]
pub(super) struct LatestReader {
    name: &'static str,
    shared: Arc<(Mutex<Slot>, Condvar)>,
}

impl LatestReader {
    pub(super) fn new(name: &'static str) -> Self {
        Self {
            name,
            shared: Arc::default(),
        }
    }

    /// Reads `job` once the reader is free, unless a newer one comes first. `false` when the
    /// reader could not be started.
    pub(super) fn submit(&self, job: impl FnOnce() + Send + 'static) -> bool {
        let (slot, wake) = &*self.shared;
        let mut state = slot.lock().unwrap_or_else(PoisonError::into_inner);
        state.waiting = Some(Box::new(job));
        if !state.started {
            let shared = Arc::clone(&self.shared);
            let started = std::thread::Builder::new()
                .name(self.name.into())
                .spawn(move || read(&shared));
            if started.is_err() {
                state.waiting = None;
                return false;
            }
            state.started = true;
        }
        drop(state);
        wake.notify_one();
        true
    }

    /// The jobs being read or waiting (for tests).
    #[cfg(test)]
    pub(super) fn busy(&self) -> usize {
        let state = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.running + usize::from(state.waiting.is_some())
    }
}

fn read(shared: &Arc<(Mutex<Slot>, Condvar)>) {
    let (slot, wake) = &**shared;
    loop {
        let job = {
            let mut state = slot.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if let Some(job) = state.waiting.take() {
                    state.running += 1;
                    break job;
                }
                // The app is gone (only this thread holds the slot): nothing will come.
                if Arc::strong_count(shared) == 1 {
                    return;
                }
                state = wake
                    .wait_timeout(state, std::time::Duration::from_secs(5))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        };
        // A panic in the read ends the read, not the reader: the job's own answer is lost, and
        // the request after it is read.
        let _ = super::repo_work::run_caught(job);
        slot.lock().unwrap_or_else(PoisonError::into_inner).running -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn only_the_newest_request_waiting_is_read() {
        let reader = LatestReader::new("ctrlgit-test-latest");
        let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
        let read = Arc::new(Mutex::new(Vec::new()));
        // The first one is read at once and held until the gate opens.
        let first = Arc::clone(&read);
        reader.submit(move || {
            let _ = gate_rx.recv();
            first.lock().unwrap().push(0);
        });
        std::thread::sleep(Duration::from_millis(50));
        for n in 1..=50 {
            let read = Arc::clone(&read);
            reader.submit(move || read.lock().unwrap().push(n));
            assert!(reader.busy() <= 2, "one read, one waiting");
        }
        gate_tx.send(()).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while reader.busy() > 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(*read.lock().unwrap(), vec![0, 50]);
    }

    #[test]
    fn a_panicking_read_lets_the_next_one_run() {
        let reader = LatestReader::new("ctrlgit-test-latest");
        let done = Arc::new(AtomicUsize::new(0));
        reader.submit(|| panic!("a bug in a read"));
        std::thread::sleep(Duration::from_millis(50));
        let after = Arc::clone(&done);
        reader.submit(move || {
            after.fetch_add(1, Ordering::Relaxed);
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while done.load(Ordering::Relaxed) == 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(done.load(Ordering::Relaxed), 1);
    }
}
