//! QA48: a panic writes its message and its backtrace to the crash log, also when the app was
//! opened without `RUST_BACKTRACE` (from a menu, a dock, a file manager), as a user opens it.
//!
//! The panic hook belongs to the whole process and the backtrace setting is read once per
//! process: the test runs again as a child of its own, without the variables, and panics there.

mod common;

use std::path::PathBuf;
use std::process::Command;

/// Set in the child: where its hook writes the report.
const CHILD_REPORT: &str = "CTRLGIT_TEST_CRASH_REPORT";

/// A function of its own, so the backtrace has a name to find.
#[inline(never)]
fn the_function_that_panics() {
    panic!("the panic of the crash log test");
}

#[test]
fn a_panic_writes_its_backtrace_to_the_crash_log_without_rust_backtrace() {
    if let Some(report) = std::env::var_os(CHILD_REPORT) {
        ctrlgit_core::crash_log::install_at(PathBuf::from(report));
        the_function_that_panics();
        return;
    }
    let area = std::env::temp_dir().join(format!("ctrlgit_crash_log_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    std::fs::create_dir_all(&area).expect("create the test's folder");
    let report = area.join(ctrlgit_core::crash_log::FILE_NAME);
    let output = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "--exact",
            "a_panic_writes_its_backtrace_to_the_crash_log_without_rust_backtrace",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_REPORT, &report)
        .env_remove("RUST_BACKTRACE")
        .env_remove("RUST_LIB_BACKTRACE")
        .output()
        .expect("run the test again as a child");
    assert!(!output.status.success(), "the child panicked");
    let written = std::fs::read_to_string(&report).unwrap_or_else(|error| {
        panic!(
            "no crash log ({error}); the child said: {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let _ = std::fs::remove_dir_all(&area);
    assert!(
        written.starts_with("PANIC: ") && written.contains("the panic of the crash log test"),
        "{written}"
    );
    assert!(!written.contains("disabled backtrace"), "{written}");
    assert!(
        written.contains("the_function_that_panics"),
        "the backtrace names the function that panicked: {written}"
    );
}
