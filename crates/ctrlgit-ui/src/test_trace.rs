//! What the app started and why, kept for the message of a test that fails: built only for the
//! tests, so the app pays nothing. Kept per thread: a test drives its app on its own thread, and
//! the tests running alongside keep theirs apart.
//!
//! Added for two tests that failed once on CI and never on the Linux node (0.34 phase 4b): the
//! next failure says what started the read nobody expected.

use std::backtrace::Backtrace;
use std::cell::RefCell;

/// What a note says, and where it was taken from when that matters.
struct Note {
    kind: &'static str,
    what: String,
    /// Captured, not read: the symbols are only looked up for a message, so a test that passes
    /// pays a stack walk, not the reading of the binary's debug information.
    from: Option<Backtrace>,
}

thread_local! {
    static NOTES: RefCell<Vec<Note>> = const { RefCell::new(Vec::new()) };
    static REASON: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Keeps `what` under `kind` (`"pull requests"`, `"graph"`).
pub(crate) fn note(kind: &'static str, what: String) {
    NOTES.with(|notes| {
        notes.borrow_mut().push(Note {
            kind,
            what,
            from: None,
        })
    });
}

/// [`note`], with the functions that led here.
pub(crate) fn note_with_callers(kind: &'static str, what: String) {
    let from = Some(Backtrace::force_capture());
    NOTES.with(|notes| notes.borrow_mut().push(Note { kind, what, from }));
}

/// What was kept under `kind`, in order, one per line and numbered.
pub(crate) fn notes(kind: &str) -> String {
    NOTES.with(|notes| {
        let notes = notes.borrow();
        let kept: Vec<String> = notes
            .iter()
            .filter(|note| note.kind == kind)
            .enumerate()
            .map(|(at, note)| match &note.from {
                Some(trace) => format!("  {}. {}; from: {}", at + 1, note.what, callers(trace)),
                None => format!("  {}. {}", at + 1, note.what),
            })
            .collect();
        if kept.is_empty() {
            "  (none)".to_string()
        } else {
            kept.join("\n")
        }
    })
}

/// Why the graph asks for more rows this frame, taken by the read it starts: the graph only
/// returns that it wants them.
pub(crate) fn set_reason(why: String) {
    REASON.with(|reason| *reason.borrow_mut() = Some(why));
}

/// The reason [`set_reason`] left, once.
pub(crate) fn take_reason() -> Option<String> {
    REASON.with(|reason| reason.borrow_mut().take())
}

/// The functions of this crate in `trace`, innermost first, up to the first of the test's own
/// (a helper of the test, or the test): `CtrlGitApp::auto_load_pull_requests (app.rs:2477) <- …`.
fn callers(trace: &Backtrace) -> String {
    callers_in(&trace.to_string())
}

/// [`callers`] of a backtrace as `Display` writes it.
fn callers_in(trace: &str) -> String {
    let mut frames: Vec<String> = Vec::new();
    let mut lines = trace.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((number, function)) = line.trim().split_once(": ") else {
            continue;
        };
        if number.parse::<usize>().is_err() {
            continue;
        }
        let raw_place = lines
            .peek()
            .and_then(|next| next.trim().strip_prefix("at "));
        let at = raw_place.map(|place| {
            let place = place.rsplit(['/', '\\']).next().unwrap_or(place);
            // `file.rs:line:column` → `file.rs:line` (Windows gives no column).
            match place.rsplit_once(':') {
                Some((kept, column))
                    if kept.rsplit_once(':').is_some_and(|(_, line)| {
                        line.parse::<u32>().is_ok() && column.parse::<u32>().is_ok()
                    }) =>
                {
                    kept
                }
                _ => place,
            }
        });
        // A method is `<ctrlgit_ui::app::CtrlGitApp>::name`, or `<Type as Trait>::name`.
        let function = match function.split_once(" as ") {
            Some((of, rest)) => format!("{of}{}", rest.split_once('>').map_or("", |(_, m)| m)),
            None => function.replace('>', ""),
        };
        let function = function.trim_start_matches('<');
        // macOS names a function by itself (`read`, `{closure#0}`) and gives its file as
        // `./src/app/refresh.rs`: the module is the file's.
        let (function, driver_file) = match raw_place.and_then(module_of_file) {
            Some(module) if !function.starts_with("ctrlgit_ui::") => (
                format!("ctrlgit_ui::{module}::{function}"),
                module == "app::e2e_tests",
            ),
            _ => (function.to_string(), false),
        };
        // The capture itself, not a caller.
        let own = function.ends_with("::note_with_callers");
        if !function.starts_with("ctrlgit_ui::") || own {
            continue;
        }
        // The test's own code ends it; the driver's steps are on the way there.
        let test = function.contains("e2e_tests") && !function.contains("Driver") && !driver_file;
        let short: Vec<&str> = function
            .split("::")
            .filter(|piece| {
                !piece.starts_with('{') && !piece.starts_with("closure$") && !is_symbol_hash(piece)
            })
            .collect();
        let short = short[short.len().saturating_sub(2)..].join("::");
        frames.push(match at {
            Some(at) => format!("{short} ({at})"),
            None => short,
        });
        if test || frames.len() == 16 {
            break;
        }
    }
    if frames.is_empty() {
        // The raw start of the trace says why: `<unknown>` frames, other names, or nothing.
        let raw: Vec<&str> = trace.lines().take(16).map(str::trim).collect();
        format!(
            "(no symbols in the backtrace; it starts: {})",
            raw.join(" | ")
        )
    } else {
        frames.join(" <- ")
    }
}

/// The module of this crate a backtrace's `at` place is in: `./src/app/refresh.rs:300:9` →
/// `app::refresh`; `None` for a file of another crate or of the standard library.
fn module_of_file(place: &str) -> Option<String> {
    let place = place.replace('\\', "/");
    let rest = place
        .strip_prefix("./src/")
        .or_else(|| place.split_once("/ctrlgit-ui/src/").map(|(_, rest)| rest))?;
    let file = rest.split_once(".rs").map_or(rest, |(file, _)| file);
    let module: Vec<&str> = file
        .split('/')
        .filter(|piece| *piece != "mod" && *piece != "lib")
        .collect();
    Some(module.join("::"))
}

/// The `h0123456789abcdef` a symbol can end with.
fn is_symbol_hash(piece: &str) -> bool {
    piece.len() == 17
        && piece.starts_with('h')
        && piece[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Probe;

    impl Probe {
        fn read(&self) {
            note_with_callers("probe", "read".into());
        }
    }

    /// The callers are named as the code names them, a method with its type, each with its
    /// file and line: what the message of a failing test is read for.
    #[test]
    fn the_callers_are_named_with_their_type_and_line() {
        Probe.read();
        let said = notes("probe");
        // macOS names a function without its type or module: they come from its file there.
        let (read, test) = if cfg!(target_os = "macos") {
            (
                "test_trace::read",
                "test_trace::the_callers_are_named_with_their_type_and_line",
            )
        } else {
            (
                "Probe::read",
                "tests::the_callers_are_named_with_their_type_and_line",
            )
        };
        assert!(
            said.starts_with(&format!("  1. read; from: {read} (test_trace.rs:")),
            "{said}"
        );
        assert!(
            said.contains(&format!(" <- {test} (test_trace.rs:")),
            "{said}"
        );
    }

    /// A backtrace as macOS writes it: bare names, the file relative to the crate. Frames 0–5
    /// as the CI gave them (18/12/2026, one std frame left out); 6–8, the way to a test, made
    /// up in the same form. The callers are found, the capture itself left out.
    #[test]
    fn the_callers_of_a_macos_backtrace_are_named_from_their_files() {
        let trace = "   0: std::backtrace_rs::backtrace::libunwind::trace
             at /rustc/abc/library/std/src/../../backtrace/src/backtrace/libunwind.rs:117:9
   1: <std::backtrace::Backtrace>::create
             at /rustc/abc/library/std/src/backtrace.rs:331:13
   2: note_with_callers
             at ./src/test_trace.rs:38:21
   3: load_more_commits
             at ./src/app/refresh.rs:300:9
   4: {closure#0}
             at ./src/app/graph_tab.rs:1791:38
   5: call_once<ctrlgit_ui::app::graph_tab::{impl#0}::render_graph_center::{closure_env#0}, (&mut egui::ui::Ui)>
             at /rustc/abc/library/core/src/ops/function.rs:250:5
   6: click_label
             at ./src/app/e2e_tests/mod.rs:900:9
   7: {closure#0}
             at ./src/app/e2e_tests/branch_drag_and_drop.rs:696:13
   8: run_isolated
             at ./src/app/e2e_tests/mod.rs:100:5";
        assert_eq!(
            callers_in(trace),
            "refresh::load_more_commits (refresh.rs:300) <- app::graph_tab (graph_tab.rs:1791) \
             <- e2e_tests::click_label (mod.rs:900) <- e2e_tests::branch_drag_and_drop \
             (branch_drag_and_drop.rs:696)"
        );
    }

    #[test]
    fn a_file_of_this_crate_names_its_module() {
        assert_eq!(
            module_of_file("./src/app/refresh.rs:300:9").as_deref(),
            Some("app::refresh")
        );
        assert_eq!(
            module_of_file(r"C:\a\crates\ctrlgit-ui\src\app\e2e_tests\mod.rs:3").as_deref(),
            Some("app::e2e_tests")
        );
        assert_eq!(
            module_of_file("/rustc/abc/library/core/src/ops/function.rs:250:5"),
            None
        );
    }

    #[test]
    fn notes_are_kept_by_kind_and_numbered() {
        note("kind a", "first".into());
        note("kind b", "other".into());
        note("kind a", "second".into());
        assert_eq!(notes("kind a"), "  1. first\n  2. second");
        assert_eq!(notes("kind c"), "  (none)");
        set_reason("asked".into());
        assert_eq!(take_reason().as_deref(), Some("asked"));
        assert_eq!(take_reason(), None);
    }
}
