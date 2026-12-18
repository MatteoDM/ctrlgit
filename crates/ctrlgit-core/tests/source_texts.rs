//! The texts written in the source read as written: a string broken over two source lines
//! without its `\` continuation keeps the second line's indentation, dozens of spaces in the
//! middle of a sentence (a log line, a confirmation, two tooltips of the clone; found on
//! 2026-11-21 by phase 6 of the git view's review).

mod common;

use std::path::{Path, PathBuf};

/// Every `.rs` file under `dir`.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Where in `line` a word runs into ten spaces or more and another word, after a `"`: what a
/// lost continuation leaves in a string. Spaces that line up columns (git's own output in a
/// test, a table) are fewer, or start the text.
fn lost_continuation(line: &str) -> Option<usize> {
    let quote = line.find('"')?;
    let bytes = line.as_bytes();
    let mut at = quote + 1;
    while at < bytes.len() {
        let before = bytes[at];
        let word_end = before.is_ascii_lowercase() || b",.'?)".contains(&before);
        let mut end = at + 1;
        while end < bytes.len() && bytes[end] == b' ' {
            end += 1;
        }
        if word_end
            && end - at > 10
            && end < bytes.len()
            && (bytes[end].is_ascii_alphabetic() || bytes[end] == b'(')
        {
            return Some(at + 1);
        }
        at = end.max(at + 1);
    }
    None
}

#[test]
fn no_text_has_the_indentation_of_a_lost_line_continuation_in_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["crates", "apps"] {
        rust_files(&root.join(dir), &mut files);
    }
    assert!(files.len() > 50, "the sources are found: {}", files.len());
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).expect("read a source file");
        for (number, line) in text.lines().enumerate() {
            if let Some(column) = lost_continuation(line) {
                found.push(format!("{}:{}:{column}", file.display(), number + 1));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_lost_continuation_is_told_from_spaces_that_line_up() {
    let lost = format!("\"a file{}system monitor\"", " ".repeat(18));
    assert!(lost_continuation(&lost).is_some());
    assert!(lost_continuation("\" ! [rejected]        main -> main\"").is_none());
    assert!(lost_continuation("let x = 1;").is_none());
}

/// RS13: every integration test of ctrlgit-core includes `common`, whose `isolation` makes it
/// read no git configuration of whoever runs it, the commands of CtrlGit included.
#[test]
#[allow(non_snake_case)] // R11.1: the area, then `__`.
fn core_tests__every_test_file_starts_without_the_git_configuration_of_whoever_runs_it() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("read tests/") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            let text = std::fs::read_to_string(&path).expect("read the test");
            if !text.lines().any(|line| line.trim() == "mod common;") {
                missing.push(path.display().to_string());
            }
        }
    }
    assert!(missing.is_empty(), "without `mod common;`: {missing:?}");
    let common = std::fs::read_to_string(dir.join("common/mod.rs")).expect("read common");
    assert!(common.contains("#[path = \"../../src/test_isolation.rs\"]"));
}
