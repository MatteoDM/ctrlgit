//! Every test binary of ctrlgit-core starts without the git configuration of whoever runs it
//! (RS13): before `main`, while no other thread runs, its environment points git's global and
//! system configuration at empty files of its own (`GIT_CONFIG_GLOBAL`, `GIT_CONFIG_SYSTEM`).
//! The fixtures' `git`, the commands of CtrlGit the tests call and the in-process reads
//! (gitoxide reads the same variables) then read only what a test sets. A test that needs a file
//! of its own still sets the variable (`speedups.rs`, the benchmarks, the other installation of
//! `inproc_setting.rs`). Not `GIT_CONFIG_NOSYSTEM`, as the e2e tests' child: with it gitoxide
//! reads no system file at all, not even one a chosen `git` names.
//!
//! Compiled into the library's own tests (`lib.rs`) and into each integration test through
//! `tests/common/mod.rs`; `tests/source_texts.rs` checks that every integration test includes it.
//! A child process a test starts with [`MARKER`] in its environment keeps what its parent gave;
//! with `CTRLGIT_BENCH_USER_CONFIG` set, a benchmark reads the configuration of whoever runs it.

use std::path::PathBuf;

/// Set by the isolation to the global file it gave git: a child of a test keeps its parent's.
pub const MARKER: &str = "CTRLGIT_TESTS_GIT_CONFIG";

/// The folder of the global configuration files of the test processes; one a day old or more is
/// removed when the next process starts.
const FOLDER: &str = "ctrlgit_tests_gitconfig";

// Run by the loader before `main`, as the `ctor` crate does it, without the dependency.
#[used]
#[cfg_attr(
    any(
        target_os = "linux",
        target_os = "android",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ),
    unsafe(link_section = ".init_array")
)]
#[cfg_attr(
    target_vendor = "apple",
    unsafe(link_section = "__DATA,__mod_init_func")
)]
#[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
static ISOLATE: extern "C" fn() = isolate;

extern "C" fn isolate() {
    // A benchmark asked to measure with the user's configuration (`CTRLGIT_BENCH_USER_CONFIG`,
    // `performance` skill) reads it.
    if std::env::var_os(MARKER).is_some() || std::env::var_os("CTRLGIT_BENCH_USER_CONFIG").is_some()
    {
        return;
    }
    let global = empty_config_file("global");
    let system = empty_config_file("system");
    // SAFETY: called by the loader before `main`: no other thread runs, nothing reads the
    // environment at the same time.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &global);
        std::env::set_var("GIT_CONFIG_SYSTEM", &system);
        std::env::remove_var("GIT_CONFIG_NOSYSTEM");
        std::env::remove_var("GIT_CONFIG_PARAMETERS");
        std::env::remove_var("GIT_CONFIG_COUNT");
        std::env::set_var(MARKER, &global);
    }
}

/// An empty file of this process for git's `scope` configuration: a test that writes the global
/// configuration (`--global`) writes there, never in another process's. The null device when it
/// cannot be made: git reads nothing there. Never panics (before `main`).
fn empty_config_file(scope: &str) -> PathBuf {
    let none = || PathBuf::from(if cfg!(windows) { "NUL" } else { "/dev/null" });
    let Some(dir) = own_folder() else {
        return none();
    };
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age >= day);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let file = dir.join(format!("{}-{nanos}-{scope}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
    {
        Ok(_) => file,
        Err(_) => none(),
    }
}

/// The folder of the files, in the temporary folder. On Unix, where `/tmp` is shared between
/// users, one per user (`<FOLDER>-<uid>`), made only for its owner (`0700`), and used only when
/// it is still so: in a folder another user could write, that user could put a command in
/// git's configuration (`core.fsmonitor`) and have it run by the tests.
fn own_folder() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        // SAFETY: `geteuid` has no preconditions and cannot fail.
        let uid = unsafe { libc::geteuid() };
        let dir = std::env::temp_dir().join(format!("{FOLDER}-{uid}"));
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
        let meta = std::fs::symlink_metadata(&dir).ok()?;
        (meta.is_dir() && meta.uid() == uid && meta.mode() & 0o077 == 0).then_some(dir)
    }
    #[cfg(not(unix))]
    {
        let dir = std::env::temp_dir().join(FOLDER);
        std::fs::create_dir_all(&dir).ok().map(|()| dir)
    }
}

/// An empty file for the fixtures' `git` (`tests/common`'s `isolated`), which no test writes:
/// one per process, in the same folder.
#[allow(dead_code)]
pub fn fixture_config() -> PathBuf {
    static FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    FILE.get_or_init(|| empty_config_file("fixtures")).clone()
}

/// Whether this process runs isolated: the file it gave git, when it is one.
#[allow(dead_code)]
pub fn global_config() -> Option<PathBuf> {
    std::env::var_os(MARKER).map(PathBuf::from)
}
