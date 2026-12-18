//! The crash report: what a panic writes to `ctrlgit_crash.log` in the temporary folder
//! (`docs/spec/data.md`, *Crash report*; quality scenario QA48).

use std::io::Write;
use std::path::{Path, PathBuf};

/// The report's file name, in the system's temporary folder.
pub const FILE_NAME: &str = "ctrlgit_crash.log";

/// Where a panic is reported: `ctrlgit_crash.log` in the system's temporary folder.
pub fn path() -> PathBuf {
    std::env::temp_dir().join(FILE_NAME)
}

/// What the report says: the panic and its backtrace. Captured whatever `RUST_BACKTRACE` says
/// (`force_capture`): an app opened from a menu has no such variable, and
/// `Backtrace::capture` then wrote only *disabled backtrace*.
pub fn report(info: &std::panic::PanicHookInfo<'_>) -> String {
    let backtrace = std::backtrace::Backtrace::force_capture();
    format!("PANIC: {info}\nBacktrace:\n{backtrace}")
}

/// Makes every panic of the process write [`report`] to [`path`], then to stderr.
pub fn install() {
    install_at(path());
}

/// [`install`] with the report written to `file`.
pub fn install_at(file: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let message = report(info);
        write_report(&file, &message);
    }));
}

/// The file first, and never `eprintln!`: a failed write inside the hook panics again and Rust
/// aborts the process (SIGABRT) before anything is recorded.
fn write_report(file: &Path, message: &str) {
    let _ = std::fs::write(file, message);
    let _ = writeln!(std::io::stderr(), "{message}");
}
