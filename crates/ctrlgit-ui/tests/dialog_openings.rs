//! Every dialog of the main window is opened in one module, `app/open_dialog.rs`, which gives it
//! the repository it is about, taken where its action started, and a number of its own (the
//! restructuring's leftovers, phase 1a: `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`). A
//! dialog written into place anywhere else would be bound afterwards to whatever repository is
//! shown then. This test reads the sources of `ctrlgit-ui` and fails on a dialog written outside
//! that module, into `prompt_modal`, its repository and number (`prompt_modal_root`,
//! `prompt_modal_instance`), the one set aside (`answer_under_dialog`) or the queue
//! (`pending_modal`): an assignment other than `None` (a close), a struct's field given one,
//! `replace`, `insert`, `get_or_insert*`, a push or an `extend`, a `&mut` of them handed to a
//! function (`std::mem::replace`, `std::mem::swap`, a function that writes it) or bound to a
//! name (a pattern's `prompt_modal,` too), a write through a `*…modal` reference, and a `PromptModal` written through any
//! reference (a dialog replaced in place). What it can't see: a dialog written through a
//! reference with another name and a value that is not spelled `PromptModal::…`.
//!
//! The exceptions are listed with their reasons ([`EXCEPTIONS`]): each names its file, a piece
//! of the line it allows and how many such lines there are, so that a second one next to an
//! allowed one still fails. Test code (`#[cfg(test)]` items, `*tests.rs`, `e2e_tests/`) is not
//! read: the tests put dialogs on screen by hand.

use std::path::{Path, PathBuf};

/// The module where dialogs are opened.
const MODULE: &str = "app/open_dialog.rs";

/// `(file, piece of the line, lines, why)`: the dialogs written outside the module on purpose.
const EXCEPTIONS: &[(&str, &str, usize, &str)] = &[(
    "app.rs",
    "&mut self.prompt_modal,",
    1,
    "`render_prompt_modal` draws the dialog on screen and closes it; a dialog it hands over to \
     comes back in `handed_over` and is opened through `open_dialog`",
)];

/// What a dialog is: the one on screen, its repository and number, the one set aside while an
/// answer is applied, and the ones waiting their turn.
const SLOTS: &[&str] = &[
    "prompt_modal",
    "prompt_modal_root",
    "prompt_modal_instance",
    "answer_under_dialog",
    "pending_modal",
];

/// The types a field's declaration may give one of the slots (`prompt_modal_instance: u64`),
/// which are not a variable put in a struct.
const PRIMITIVES: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "bool",
    "char", "str", "f32", "f64",
];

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

/// The lines of `source` that are code, each with its number: without the items marked
/// `#[cfg(test)]` (a test module, a helper: from the attribute, past the item's other attributes
/// and its head, to the line that closes it at its indentation) and without the lines that are
/// only a comment. An item that does not close at its indentation, or a brace less indented
/// before it closes, fails the scan rather than hide the code after it.
fn code_lines(source: &str) -> Vec<(usize, &str)> {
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

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether `word` at `at` of `text` stands alone (not part of a longer name).
fn whole_word(text: &str, at: usize, word: &str) -> bool {
    let bytes = text.as_bytes();
    let end = at + word.len();
    (at == 0 || !is_ident(bytes[at - 1])) && (end >= bytes.len() || !is_ident(bytes[end]))
}

/// The value assigned by the `=` that `rest` starts with, if it is an assignment (not `==`, a
/// match arm's `=>`, nor a comparison).
fn assigned(rest: &str) -> Option<&str> {
    let value = rest.strip_prefix('=')?;
    (!value.starts_with(['=', '>'])).then(|| value.trim_start())
}

/// Whether `before`, the text up to a `&mut`, hands the borrow on: to a function (`(`, `,`) or
/// to a binding of its own (`let slot = &mut …`), not to a pattern (`if let Some(..) = &mut …`
/// only reaches inside the dialog, and what it writes there is seen by the deref rule).
fn hands_on(before: &str) -> bool {
    let before = before.trim_end();
    if before.ends_with(['(', ',']) {
        return true;
    }
    let Some(binding) = before.strip_suffix('=') else {
        return false;
    };
    let statement = binding.rsplit([';', '{', '}']).next().unwrap_or("").trim();
    let Some(name) = statement.strip_prefix("let ") else {
        return false;
    };
    let name = name.trim_start_matches("mut ");
    let name = name.split(':').next().unwrap_or("").trim();
    !name.is_empty() && name.bytes().all(is_ident)
}

/// The dialogs `code` (the lines of one file) writes into place, each as `(line number, the
/// line)`.
fn openings(code: &[(usize, &str)]) -> Vec<(usize, String)> {
    let mut text = String::new();
    let mut starts = Vec::new();
    for (number, line) in code {
        starts.push((text.len(), *number, *line));
        text.push_str(line);
        text.push('\n');
    }
    let line_of = |at: usize| {
        let index = starts.partition_point(|(start, _, _)| *start <= at) - 1;
        (starts[index].1, starts[index].2.trim().to_string())
    };
    let mut found = Vec::new();
    for slot in SLOTS {
        for (at, _) in text.match_indices(slot) {
            if !whole_word(&text, at, slot) {
                continue;
            }
            let rest = text[at + slot.len()..].trim_start();
            let written = if let Some(value) = assigned(rest) {
                // `= None` closes.
                !value.starts_with("None")
            } else if let Some(value) = rest.strip_prefix(':') {
                // A struct's field given a dialog, or a variable (`::` is a path; a type, a
                // number, `None` or a new empty queue is not a dialog).
                let value = value.trim_start();
                let variable = value.split([',', '}', '\n']).next().unwrap_or("").trim();
                !rest.starts_with("::")
                    && (value.starts_with("Some(")
                        || (variable.starts_with(|c: char| c.is_ascii_lowercase())
                            && variable.bytes().all(is_ident)
                            && !PRIMITIVES.contains(&variable)))
            } else if rest.starts_with([',', '}']) && text[..at].trim_end().ends_with(['{', ',']) {
                // The field's shorthand: a struct given a variable of the slot's name
                // (`Self { prompt_modal, .. }`), or a pattern binding the slot by name
                // (`let CtrlGitApp { prompt_modal, .. } = self;`, an implicit `&mut`).
                true
            } else {
                [
                    ".replace(",
                    ".insert(",
                    ".get_or_insert",
                    ".push_back(",
                    ".push_front(",
                    ".extend(",
                    ".append(",
                ]
                .iter()
                .any(|method| rest.starts_with(method))
            };
            // `&mut self.prompt_modal` handed to a function (`mem::replace`, `mem::swap`, a
            // function that fills it) or bound to a name of its own.
            let path =
                text[..at].trim_end_matches(|c: char| c.is_alphanumeric() || "_.".contains(c));
            let handed = path.trim_end().strip_suffix("&mut").is_some_and(hands_on);
            if written || handed {
                found.push(line_of(at));
            }
        }
    }
    // Written through a reference: `*modal = …` (a slot passed by `&mut`, anything but a
    // close), or `*m = PromptModal::…` (a dialog replaced in place, keeping the root and the
    // number of the one it replaces).
    let bytes = text.as_bytes();
    for (at, _) in text.match_indices('*') {
        if at > 0 && (is_ident(bytes[at - 1]) || bytes[at - 1] == b')') {
            continue;
        }
        let target = &text[at + 1..];
        let name_len = target
            .bytes()
            .take_while(|byte| is_ident(*byte) || *byte == b'.')
            .count();
        let name = &target[..name_len];
        let Some(value) = assigned(target[name_len..].trim_start()) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let a_dialog = [
            "PromptModal::",
            "Some(PromptModal::",
            "crate::app::PromptModal::",
        ]
        .iter()
        .any(|start| value.starts_with(start));
        if a_dialog || (name.ends_with("modal") && !value.starts_with("None")) {
            found.push(line_of(at));
        }
    }
    found.sort();
    found.dedup();
    found
}

/// A file only the tests compile.
fn test_only(name: &str) -> bool {
    name.ends_with("tests.rs") || name.split('/').any(|part| part == "e2e_tests")
}

#[test]
fn only_open_dialog_puts_a_dialog_on_screen() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 50, "the sources are found: {}", files.len());
    let mut used = vec![0usize; EXCEPTIONS.len()];
    let mut outside = Vec::new();
    let mut in_module = 0;
    for file in &files {
        let name = file
            .strip_prefix(&src)
            .expect("under src")
            .to_string_lossy()
            .replace('\\', "/");
        if test_only(&name) {
            continue;
        }
        let source = std::fs::read_to_string(file).expect("read a source file");
        let found = openings(&code_lines(&source));
        if name == MODULE {
            in_module = found.len();
            continue;
        }
        for (number, line) in found {
            match EXCEPTIONS
                .iter()
                .position(|(file, piece, _, _)| *file == name && line.contains(piece))
            {
                Some(exception) => used[exception] += 1,
                None => outside.push(format!("crates/ctrlgit-ui/src/{name}:{number}: {line}")),
            }
        }
    }
    assert!(
        in_module >= 5,
        "the module's own openings are found ({in_module}): the scan still reads them"
    );
    assert!(
        outside.is_empty(),
        "these lines put a dialog on screen outside {MODULE}: open it with `open_dialog(root, \
         modal)` (or `offer_modal`, `show_dialog_over`), with the repository where its action \
         started (or add an exception, with its reason, to this test):\n{}",
        outside.join("\n")
    );
    for ((file, piece, lines, _), used) in EXCEPTIONS.iter().zip(&used) {
        assert!(
            *used > 0,
            "the exception for {piece} in {file} allows nothing any more: remove it"
        );
        assert_eq!(
            used, lines,
            "{used} lines of {file} hold {piece}, the exception allows {lines}"
        );
    }
}

/// The scan itself: what it takes for a dialog written into place, and what not.
#[test]
fn the_scan_tells_an_opening_from_other_uses_of_the_slot() {
    let found = |code: &str| openings(&code_lines(code)).len();
    // Written into place.
    assert_eq!(
        found("self.prompt_modal = Some(PromptModal::AddRemote { name });"),
        1
    );
    assert_eq!(
        found(
            "    self.prompt_modal =\n        Some(PromptModal::RestartConflictsConfirm { paths: None });"
        ),
        1
    );
    assert_eq!(found("Some(modal) => self.prompt_modal = Some(modal),"), 1);
    assert_eq!(found("app.prompt_modal = shown;"), 1);
    assert_eq!(found("self.prompt_modal.replace(modal);"), 1);
    assert_eq!(found("self.prompt_modal.insert(modal);"), 1);
    assert_eq!(found("self.prompt_modal.get_or_insert_with(|| modal);"), 1);
    assert_eq!(
        found("let opened = std::mem::replace(&mut self.prompt_modal, shown);"),
        1
    );
    assert_eq!(
        found("std::mem::swap(&mut other, &mut self.prompt_modal);"),
        1
    );
    assert_eq!(found("fill(&ctx,\n    &mut self.prompt_modal,\n);"), 1);
    assert_eq!(found("*modal = Some(next);"), 1);
    assert_eq!(
        found("self.answer_under_dialog = Some((modal, root, 1));"),
        1
    );
    assert_eq!(found("Self { prompt_modal: Some(modal) }"), 1);
    assert_eq!(found("self.pending_modal.push_back((root, 0, modal));"), 1);
    assert_eq!(found("self.pending_modal.push_front((root, n, modal));"), 1);
    assert_eq!(found("*m = PromptModal::ForcePushConfirm { branch };"), 1);
    assert_eq!(found("*shown = Some(PromptModal::AddRemote { name });"), 1);
    assert_eq!(found("*modal = next;"), 1);
    assert_eq!(found("modal_slot(&mut app.prompt_modal);"), 1);
    assert_eq!(
        found("let slot = &mut self.prompt_modal;\n*slot = Some(x);"),
        1
    );
    assert_eq!(
        found("let mut slot: &mut Option<PromptModal> = &mut self.prompt_modal;"),
        1
    );
    assert_eq!(found("self.prompt_modal_root = Some(other);"), 1);
    assert_eq!(found("self.prompt_modal_instance = 7;"), 1);
    assert_eq!(
        found("std::mem::swap(&mut queue, &mut self.pending_modal);"),
        1
    );
    assert_eq!(found("Self { prompt_modal: modal, x }"), 1);
    assert_eq!(found("self.pending_modal = waiting;"), 1);
    assert_eq!(found("Self { prompt_modal, x }"), 1);
    assert_eq!(
        found("let CtrlGitApp {\n    branch_drop_menu,\n    pending_modal,\n    x: _,\n} = self;"),
        1
    );
    assert_eq!(found("let CtrlGitApp { a, prompt_modal } = self;"), 1);
    // Not an opening.
    assert_eq!(found("self.prompt_modal = None;"), 0);
    assert_eq!(
        found("let CtrlGitApp {\n    prompt_modal: _,\n    pending_modal: _,\n} = self;"),
        0
    );
    assert_eq!(found("f(self.prompt_modal, x);"), 0);
    assert_eq!(found("let shown = self.prompt_modal.take();"), 0);
    assert_eq!(found("if self.prompt_modal == other {}"), 0);
    assert_eq!(found("self.prompt_modal_root = None;"), 0);
    assert_eq!(found("*impact = RewordScope::Older(found);"), 0);
    assert_eq!(found("*modal = None;"), 0);
    assert_eq!(found("let total = a * b;\nx *= 2;"), 0);
    assert_eq!(
        found("prompt_modal_instance: 0,\npending_modal: VecDeque::new(),"),
        0
    );
    assert_eq!(found("fn f(prompt_modal: &mut Option<PromptModal>) {}"), 0);
    assert_eq!(
        found("let Some(PromptModal::ApplyPatch { checking, .. }) = &mut self.prompt_modal else {"),
        0
    );
    assert_eq!(found("self.open_dialog(self.repo_root.clone(), modal);"), 0);
    assert_eq!(
        found("if let Some(PromptModal::PullRequests { filter, .. }) = &mut self.prompt_modal {}"),
        0
    );
    assert_eq!(
        found("let mut next_modal = None;\nnext_modal = Some(m);"),
        0
    );
    assert_eq!(
        found("self.pending_modal.retain(|(root, _, _)| root == next);"),
        0
    );
    assert_eq!(found("prompt_modal: None,"), 0);
    assert_eq!(found("pub prompt_modal: Option<PromptModal>,"), 0);
    assert_eq!(found("pub(crate) prompt_modal_instance: u64,"), 0);
    assert_eq!(found("// self.prompt_modal = Some(modal);"), 0);
    assert_eq!(
        found(
            "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() { app.prompt_modal = Some(m); }\n}\nfn c() {}"
        ),
        0
    );
    assert_eq!(
        found(
            "#[cfg(test)]\n#[allow(dead_code)]\nfn helper(\n    a: u8,\n) {\n    app.prompt_modal = Some(m);\n}\nfn c() {}"
        ),
        0
    );
    assert_eq!(
        found("#[cfg(test)]\nmod tests;\nfn c() { self.prompt_modal = Some(m); }"),
        1
    );
    assert_eq!(
        found("#[cfg(test)]\nconst A: u8 = { 1 };\nfn c() { self.prompt_modal = Some(m); }"),
        1
    );
    // Code after a test module is read again.
    assert_eq!(
        found(
            "#[cfg(test)]\nmod tests {\n    fn b() {}\n}\nfn c() { self.prompt_modal = Some(m); }"
        ),
        1
    );
}

/// A `#[cfg(test)]` item that does not close at its indentation (code rustfmt did not lay out)
/// fails the scan, rather than skip the real code after it.
#[test]
#[should_panic(expected = "has not closed at its indentation")]
fn a_test_item_not_closed_at_its_indentation_fails_the_scan() {
    code_lines(
        "impl A {\n    #[cfg(test)]\n    fn b() {\n  }\n}\nfn c() { self.prompt_modal = Some(m); }",
    );
}

/// A test item closed by `};` or `},` at its indentation ends the skip there.
#[test]
fn a_test_item_closed_with_a_semicolon_ends_the_skip() {
    let read = code_lines(
        "impl A {\n    #[cfg(test)]\n    const B: X = X {\n    };\n    fn c() { self.prompt_modal = Some(m); }\n}",
    );
    assert_eq!(openings(&read).len(), 1, "{read:?}");
}
