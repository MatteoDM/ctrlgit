//! Reading the sources of `ctrlgit-ui` for the tests that hold a rule of the code
//! (`dialog_openings.rs`, `dialog_actions_root.rs`): the files, and the lines that are code.

use std::path::{Path, PathBuf};

/// Every `.rs` file under `dir`.
pub fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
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

/// The lines of `source` that are code, each with its number: without the items marked
/// `#[cfg(test)]` (a test module, a helper: from the attribute, past the item's other attributes
/// and its head, to the line that closes it at its indentation) and without the lines that are
/// only a comment. An item that does not close at its indentation, or a brace less indented
/// before it closes, fails the scan rather than hide the code after it.
pub fn code_lines(source: &str) -> Vec<(usize, &str)> {
    let lines: Vec<&str> = source.lines().collect();
    let indent_of = |line: &str| line.len() - line.trim_start().len();
    let mut code = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        let trimmed = line.trim();
        if trimmed == "#[cfg(test)]" || trimmed.starts_with("#[cfg(all(test,") {
            let mut head = at + 1;
            while lines
                .get(head)
                .is_some_and(|line| line.trim_start().starts_with("#["))
            {
                head += 1;
            }
            let Some(item) = lines.get(head) else {
                break;
            };
            let indent = indent_of(item);
            // The head may take several lines (a long signature): it ends with `{` (a body),
            // `;` (`mod tests;`, `use …;`) or `}` (an item on one line).
            let mut end = head;
            while end < lines.len() && !lines[end].trim_end().ends_with(['{', ';', '}']) {
                end += 1;
            }
            if lines
                .get(end)
                .is_some_and(|line| line.trim_end().ends_with('{'))
            {
                let close = format!("{}}}", &item[..indent]);
                end += 1;
                while end < lines.len() && !lines[end].starts_with(&close) {
                    // A brace less indented closes the block around the item: the item's own
                    // close was missed. (A text less indented, a raw string's line, is fine.)
                    assert!(
                        !lines[end].trim_start().starts_with('}') || indent_of(lines[end]) > indent,
                        "line {}: the #[cfg(test)] item of line {} has not closed at its \
                         indentation: the scan would skip code that is not a test's",
                        end + 1,
                        at + 1
                    );
                    end += 1;
                }
                assert!(
                    end < lines.len(),
                    "the #[cfg(test)] item of line {} never closes at its indentation",
                    at + 1
                );
            }
            at = end + 1;
            continue;
        }
        if !trimmed.starts_with("//") {
            code.push((at + 1, line));
        }
        at += 1;
    }
    code
}

/// A file only the tests compile.
pub fn test_only(name: &str) -> bool {
    name.ends_with("tests.rs") || name.split('/').any(|part| part == "e2e_tests")
}
