//! Opening a folder, a file or a web page with the system's default program.
//!
//! On Windows `open` hands the target to `ShellExecuteExW` (feature `shellexecute-on-windows`),
//! not to PowerShell, which took 1.3 to 1.5 s to start and failed without a word where a
//! company policy limits it. `ShellExecuteExW` returns only once the shell has the target: 0.4 s
//! measured. So the call runs on a thread, and a failure comes back through [`take_failures`]
//! to the status bar (docs/CODE_REVIEW_2026-11.md, 7.5).

use std::ffi::OsString;
use std::sync::{Mutex, PoisonError};

static FAILURES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Opens `target` on a thread; if the system cannot, `failure` makes the status message from
/// the error.
pub fn open(
    ctx: &egui::Context,
    target: impl Into<OsString>,
    failure: impl FnOnce(String) -> String + Send + 'static,
) {
    let target = target.into();
    let shown = target.to_string_lossy().into_owned();
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("ctrlgit-open".into())
        .spawn(move || {
            if let Err(error) = open::that_detached(&target) {
                push_failure(failure(error.to_string()));
                ctx.request_repaint();
            }
        });
    if let Err(error) = spawned {
        push_failure(format!("Could not open '{shown}': {error}"));
    }
}

fn push_failure(message: String) {
    FAILURES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(message);
}

/// The failures since the last call, oldest first.
pub fn take_failures() -> Vec<String> {
    std::mem::take(&mut *FAILURES.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_comes_back_once() {
        push_failure("Could not open 'x': gone".into());
        assert_eq!(take_failures(), ["Could not open 'x': gone"]);
        assert!(take_failures().is_empty());
    }
}
