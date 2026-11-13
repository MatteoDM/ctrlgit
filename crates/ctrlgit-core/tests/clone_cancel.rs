//! A cancelled clone stops what git started too, not git alone. A file of its own: it sets
//! `GIT_SSH_COMMAND` for the whole process.

use ctrlgit_core::ops::{CLONE_CANCELLED, clone_repository_with_progress};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The transport hangs (an "ssh" that only sleeps, holding git's error output open): before,
/// the cancel stopped git and then waited for the sleep to end, a minute, before it returned.
#[test]
fn a_cancelled_clone_returns_at_once_even_when_the_transport_hangs() {
    let base = std::env::temp_dir().join(format!("ctrlgit_clone_cancel_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("create the test folder");
    let target = base.join("cloned");
    // SAFETY: the only test of this binary; nothing else reads the environment meanwhile.
    unsafe { std::env::set_var("GIT_SSH_COMMAND", "sleep 60 #") };

    let cancel = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&cancel);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        stop.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let result = clone_repository_with_progress(
        "ssh://git@example.invalid/repo.git",
        target.to_str().expect("UTF-8 path"),
        false,
        &cancel,
        |_| {},
    );
    let took = started.elapsed();

    assert_eq!(result.expect_err("cancelled").to_string(), CLONE_CANCELLED);
    assert!(took < Duration::from_secs(20), "the cancel took {took:?}");
    assert!(!target.exists(), "nothing is left");
    let _ = std::fs::remove_dir_all(&base);
}
