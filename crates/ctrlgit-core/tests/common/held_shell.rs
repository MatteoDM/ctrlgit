//! On Windows, a shell of Git's that lives as long as the tests of a process.
//!
//! The first program of Git's MSYS (`sh`, `cat`) prepares a memory they all share, gone with the last
//! of them. A test that cancels an operation ends git with its hook: ended while it prepares it, the
//! memory stays half made for as long as another one has it open. Each `sh` started then waits 15
//! seconds and ends with `fatal error - add_item ("\??\C:\Program Files\Git", "/", ...) failed, errno 1`,
//! and having it open makes it last: 49 tests failed on GitHub on 30/12/2026, 194 on the Windows node on
//! 31/12/2026, nearly all with a hook or an editor. With one alive, it is prepared once, and no test
//! can end that one. Made to happen on the Windows node, one `sh` ended within 30 ms beside another:
//! 3 times in 9 with none held, never in 1601 with one.

/// Starts it, the first time; it ends when this process does, with what it reads.
pub fn hold() {
    #[cfg(windows)]
    {
        use std::io::{BufRead as _, BufReader};
        use std::process::{Child, ChildStdout, Command, Stdio};
        static HELD: std::sync::OnceLock<Option<(Child, BufReader<ChildStdout>)>> =
            std::sync::OnceLock::new();
        let start = || {
            let mut child = Command::new("git")
                .args(["-c", "alias.held=!echo held; exec cat", "held"])
                // Where no test removes a folder: the temporary one can be a test's own.
                .current_dir(std::env::var_os("SystemRoot")?)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let mut said = BufReader::new(child.stdout.take()?);
            let mut line = String::new();
            // Prepared once it has spoken.
            said.read_line(&mut line).ok()?;
            (line.trim_end() == "held").then_some((child, said))
        };
        HELD.get_or_init(|| {
            let held = start();
            if held.is_none() {
                eprintln!("no shell of Git's is held: a test that cancels one can stop the others");
            }
            held
        });
    }
}
