//! What a dialog's answer runs works on the repository the dialog is about, never on the one
//! shown at that moment (the restructuring's leftovers, phase 1c:
//! `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`). Every answer is run by one function,
//! `CtrlGitApp::run_dialog` (`app/dialog_runs.rs`), which gets the root given to `open_dialog`
//! and hands it to each action. This test reads the sources of `ctrlgit-ui`, follows the calls
//! from `run_dialog` (`self.f(…)`, `app.f(…)` in an answer's closure, `(*self).f(…)`,
//! `Self::f`, `CtrlGitApp::f`) through the
//! methods of `CtrlGitApp`, and fails on one that reads the repository shown,
//! `self.repo_root` or `app.repo_root`, other than to compare it with a root (`root ==
//! self.repo_root`: is it the one shown?). A new arm that calls an action reading the shown
//! repository fails here, whatever its name.
//!
//! The walk does not enter the functions of [`STOPS`], each with its reason: they act on a
//! repository by its path (opening one, closing a tab) or draw the one shown, which is the
//! dialog's while its answer runs (`run_dialog` runs nothing otherwise). A stop the walk no
//! longer reaches fails too, so the list stays what it is. And the answers stay where the walk
//! goes: no other code takes a `DialogRun` apart or gives it another name, the dispatch file
//! holds only methods of the app, and a walked method that hands the app to a function the walk
//! can't follow (a free function, another type's method) fails.
//!
//! What it can't see: a method called through a reference with another name than `self` or
//! `app` (`let this = &mut *self; this.f()`), or through a function pointer not spelled
//! `Self::f` or `CtrlGitApp::f`; a method of another type (`self.inspector_state.f()`) is not
//! followed, as it is given a part of the app, not its `repo_root`. What a dialog does itself while it is drawn
//! (`render_prompt_modal`: a field, a picker, the clipboard) is not followed either: it runs
//! nothing in a repository, and what does goes through `DialogRun`.

mod source_scan;

use source_scan::{code_lines, rust_files, test_only};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

/// Where the walk starts: the one function that runs a dialog's answer.
const START: &str = "run_dialog";

/// The file it is in, the only one where a `DialogRun` is taken apart.
const DISPATCH: &str = "app/dialog_runs.rs";

/// `(function, why)`: the functions the walk does not enter.
const STOPS: &[(&str, &str)] = &[
    (
        "open_repository_now",
        "opens the repository at a path (*Trust This Repository?*, *Leave*): a switch, which \
         closes what is about the one left (`close_what_is_about_the_repository_left`)",
    ),
    (
        "open_repository",
        "opens the repository at a path (*Open This Submodule* once it is checked out): a switch",
    ),
    (
        "open_repository_after_its_check",
        "opens the repository at a path once trusted (*Trust This Repository?*), first asking \
         about work not saved in the repository shown, the one it leaves: a switch",
    ),
    (
        "close_repo_tab_confirmed",
        "closes a tab by its index, confirmed (*Leave*): the switch that may follow closes the rest",
    ),
    (
        "close_tab_of",
        "closes the tab of the repository at a path (*Don't Open* about the one shown): the last \
         tab closed leaves the first screen, else the switch closes the rest",
    ),
    (
        "refuse_repository_shown",
        "asks about work not saved in the repository shown, the one *Don't Open* is about and closes",
    ),
    (
        "quit_keeping_messages",
        "closes the window (*Quit anyway*, *Quit now*): the commit messages being written in every \
         repository are kept, each with its own root, and what can't be is asked about",
    ),
    (
        "remove_repository_confirmed",
        "forgets the repository at a path, confirmed (*Leave*)",
    ),
    (
        "refresh_state",
        "reads the repository shown again, to draw it: the dialog's, while its answer runs",
    ),
    (
        "screen_after_read",
        "notes the sentence on screen to say again once the repository shown is read, naming the \
         repository if another one is shown first: the dialog's, while its answer runs",
    ),
    (
        "set_status",
        "says a sentence in the status bar, about the repository shown: the dialog's, while its \
         answer runs; said again naming it if another one is shown while it is on screen",
    ),
    (
        "load_editor_file",
        "shows a file of the repository shown in the editor, once written",
    ),
    (
        "reload_open_diff",
        "shows the diff open again, of the repository shown",
    ),
];

/// `source` with what is not code blanked out, kept the same length and lines: the text of
/// strings, raw strings and character literals, and comments (`//`, nested `/* */`). A
/// lifetime (`'a`) is code.
fn without_text(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        // A line comment.
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        // A block comment, nested.
        if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < chars.len() {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(chars[i]));
                    i += 1;
                }
            }
            continue;
        }
        let ident_before = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        // A raw string: r"…", r#"…"#, br"…".
        if !ident_before
            && (c == 'r' || (c == 'b' && next == Some('r')))
            && let Some(quote) = {
                let mut at = i + if c == 'b' { 2 } else { 1 };
                while chars.get(at) == Some(&'#') {
                    at += 1;
                }
                (chars.get(at) == Some(&'"')).then_some(at)
            }
        {
            let hashes = quote - i - if c == 'b' { 2 } else { 1 };
            for &kept in &chars[i..=quote] {
                out.push(kept);
            }
            i = quote + 1;
            while i < chars.len() {
                if chars[i] == '"' && (1..=hashes).all(|k| chars.get(i + k) == Some(&'#')) {
                    break;
                }
                out.push(blank(chars[i]));
                i += 1;
            }
            for _ in 0..=hashes {
                if i < chars.len() {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            continue;
        }
        // A string (b"…" too: the `b` is pushed as code).
        if c == '"' {
            out.push('"');
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' {
                    out.push(' ');
                    i += 1;
                }
                if i < chars.len() {
                    out.push(blank(chars[i]));
                    i += 1;
                }
            }
            if i < chars.len() {
                out.push('"');
                i += 1;
            }
            continue;
        }
        // A character ('x', '\n', '\u{7b}'), not a lifetime ('a).
        if c == '\'' {
            let end = if next == Some('\\') {
                (i + 3..chars.len()).find(|&at| chars[at] == '\'')
            } else if chars.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            if let Some(end) = end {
                out.push('\'');
                for _ in i + 1..end {
                    out.push(' ');
                }
                out.push('\'');
                i = end + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// The index of the `}` that closes the `{` at `open` of `text`.
fn closing(text: &[u8], open: usize) -> usize {
    let mut depth = 0usize;
    for (at, &byte) in text.iter().enumerate().skip(open) {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }
    }
    text.len()
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The identifier that starts at `at` of `text`.
fn ident_at(text: &str, at: usize) -> &str {
    let len = text.as_bytes()[at..]
        .iter()
        .take_while(|&&byte| is_ident(byte))
        .count();
    &text[at..at + len]
}

/// `text` from `at` on, past spaces and line ends.
fn skip_space(text: &str, at: usize) -> usize {
    at + text[at..].len() - text[at..].trim_start().len()
}

/// Each method of `CtrlGitApp` in `code` (code only, as [`without_text`] leaves it): its name,
/// the line it starts on and its text, from `fn` to its closing brace.
fn methods(code: &str) -> Vec<(String, usize, String)> {
    let bytes = code.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = code[from..].find("impl").map(|at| from + at) {
        from = at + 4;
        if !(at == 0 || bytes[at - 1] == b'\n') {
            continue;
        }
        let Some(open) = code[at..].find('{').map(|open| at + open) else {
            break;
        };
        let head = &code[at..open];
        if !head.split_whitespace().any(|word| word == "CtrlGitApp") {
            continue;
        }
        let close = closing(bytes, open);
        // The items of the block, at its first level.
        let mut depth = 0usize;
        let mut item = open + 1;
        while item < close {
            match bytes[item] {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                b'f' if depth == 0
                    && code[item..].starts_with("fn ")
                    && !is_ident(bytes[item - 1]) =>
                {
                    let name_at = skip_space(code, item + 2);
                    let name = ident_at(code, name_at).to_string();
                    let Some(body) = code[name_at..close].find('{').map(|body| name_at + body)
                    else {
                        break;
                    };
                    let end = closing(bytes, body);
                    let line = code[..item].matches('\n').count() + 1;
                    found.push((name, line, code[item..=end].to_string()));
                    item = end;
                }
                _ => {}
            }
            item += 1;
        }
        from = close;
    }
    found
}

/// Where `body` names `receiver.field` or calls `receiver.method(`, for each of `self` and
/// `app`, with spaces and line ends allowed around the dot: the index of the receiver, the
/// index of the name, and the name.
fn uses_of(body: &str) -> Vec<(usize, usize, &str)> {
    let bytes = body.as_bytes();
    let mut found = Vec::new();
    for receiver in ["self", "app", "(*self)", "(*app)"] {
        let mut from = 0;
        while let Some(at) = body[from..].find(receiver).map(|at| from + at) {
            from = at + receiver.len();
            if (at > 0 && is_ident(bytes[at - 1])) || bytes.get(from).is_some_and(|&b| is_ident(b))
            {
                continue;
            }
            let dot = skip_space(body, from);
            if bytes.get(dot) != Some(&b'.') || bytes.get(dot + 1) == Some(&b'.') {
                continue;
            }
            let name_at = skip_space(body, dot + 1);
            if bytes.get(name_at).is_some_and(|&byte| is_ident(byte)) {
                found.push((at, name_at, ident_at(body, name_at)));
            }
        }
    }
    found
}

/// The methods `body` calls: `self.f(`, `app.f(`, `(*self).f(` (a turbofish allowed),
/// `Self::f` and `CtrlGitApp::f`.
fn calls(body: &str) -> BTreeSet<String> {
    let mut called = BTreeSet::new();
    for (_, at, name) in uses_of(body) {
        let after = skip_space(body, at + name.len());
        if body[after..].starts_with('(') || body[after..].starts_with("::<") {
            called.insert(name.to_string());
        }
    }
    for path in ["Self::", "CtrlGitApp::"] {
        let mut from = 0;
        while let Some(at) = body[from..].find(path).map(|at| from + at) {
            from = at + path.len();
            if at > 0 && is_ident(body.as_bytes()[at - 1]) {
                continue;
            }
            called.insert(ident_at(body, from).to_string());
        }
    }
    called
}

/// The readings of the repository shown in `body` (`self.repo_root`, `app.repo_root`) that are
/// not a comparison (`== self.repo_root`, `self.repo_root !=`): their index in `body`.
fn shown_root_reads(body: &str) -> Vec<usize> {
    uses_of(body)
        .into_iter()
        .filter(|&(receiver, at, name)| {
            if name != "repo_root" {
                return false;
            }
            let before = body[..receiver].trim_end().trim_end_matches(['&', '*']);
            let after = body[at + name.len()..].trim_start();
            let compared = before.ends_with("==") || before.ends_with("!=");
            let compares = after.starts_with("==") || after.starts_with("!=");
            !compared && !compares
        })
        .map(|(receiver, _, _)| receiver)
        .collect()
}

/// The places where `code` takes a `DialogRun` apart: a `DialogRun::X` (`Self::X` in an `impl`
/// of `DialogRun`) followed, past its fields and closing parentheses, by `=>`, `|`, `=` or `if`
/// (a match arm, an or-pattern, a `let`, a guard); and `DialogRun` given another name or its
/// variants brought in by name (`as`, `::*`, `::{`), which the rest would not see.
fn dialog_runs_taken_apart(code: &str) -> Vec<usize> {
    let mut found = variants_taken_apart(code, "DialogRun::");
    // Inside `impl DialogRun`, a variant is `Self::X`.
    let bytes = code.as_bytes();
    let mut from = 0;
    while let Some(at) = code[from..].find("impl").map(|at| from + at) {
        from = at + 4;
        if !(at == 0 || bytes[at - 1] == b'\n') {
            continue;
        }
        let Some(open) = code[at..].find('{').map(|open| at + open) else {
            break;
        };
        if !code[at..open]
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| word == "DialogRun")
        {
            continue;
        }
        let close = closing(bytes, open);
        found.extend(
            variants_taken_apart(&code[open..close], "Self::")
                .into_iter()
                .map(|inside| open + inside),
        );
        from = close;
    }
    // A name of its own, or its variants brought in by name, would hide it from both scans.
    found.extend(dialog_run_renamed(code));
    found.sort_unstable();
    found
}

/// The `use` and `type` items that give `DialogRun` or its variants another name, which the
/// scan of `DialogRun::X` would not see: `type Answer = DialogRun;`, `use …::DialogRun as A;`,
/// `use …::DialogRun::Merge;`, `use …::DialogRun::{…};`, `use …::DialogRun::*;`. Bringing in
/// `DialogRun` itself (`use …::DialogRun;`) keeps its name and is fine.
fn dialog_run_renamed(code: &str) -> Vec<usize> {
    let bytes = code.as_bytes();
    let mut found = Vec::new();
    for keyword in ["use", "type"] {
        for (at, _) in code.match_indices(keyword) {
            let end = at + keyword.len();
            if (at > 0 && is_ident(bytes[at - 1]))
                || !bytes
                    .get(end)
                    .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                continue;
            }
            let Some(stop) = code[end..].find(';').map(|stop| end + stop) else {
                continue;
            };
            let item = &code[end..stop];
            let names_it = item
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|word| word == "DialogRun");
            if names_it
                && (keyword == "type"
                    || item.contains("DialogRun::")
                    || item.contains("DialogRun as"))
            {
                found.push(at);
            }
        }
    }
    found
}

/// What `code` (the dispatch file) holds besides `use` items and `impl CtrlGitApp` blocks: a
/// free function or another type's `impl` there would run an answer where the walk does not go.
fn not_a_method_of_the_app(code: &str) -> Vec<usize> {
    let bytes = code.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        at = skip_space(code, at);
        if at >= bytes.len() {
            break;
        }
        let rest = &code[at..];
        let next = if rest.starts_with("use ") || rest.starts_with("pub use ") {
            rest.find(';').map(|stop| at + stop + 1)
        } else if rest.starts_with("#[") {
            rest.find(']').map(|stop| at + stop + 1)
        } else if rest.starts_with("impl") {
            let open = rest.find('{').map(|open| at + open);
            match open {
                Some(open)
                    if code[at..open]
                        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .collect::<Vec<_>>()
                        == ["impl", "CtrlGitApp", ""] =>
                {
                    Some(closing(bytes, open) + 1)
                }
                _ => None,
            }
        } else {
            None
        };
        match next {
            Some(next) => at = next,
            None => {
                found.push(at);
                // Past the item: its block, or its line.
                let line_end = rest.find('\n').map_or(bytes.len(), |stop| at + stop);
                at = match rest.find(['{', ';']).map(|stop| at + stop) {
                    Some(open) if bytes[open] == b'{' => closing(bytes, open) + 1,
                    Some(stop) => stop + 1,
                    None => line_end + 1,
                };
            }
        }
    }
    found
}

/// Where `body` hands the app (`self`, `app`, `*self`) to a function the walk does not follow:
/// a free function or another type's method that takes `&mut CtrlGitApp`. A method of the app
/// called by its path (`Self::f(self)`, `CtrlGitApp::f(app)`) is followed, and a closure the
/// function was given (`f(self)`, with `f` among its parameters) was written, and walked, in
/// its caller.
fn app_handed_on(body: &str) -> Vec<usize> {
    let bytes = body.as_bytes();
    let head_end = body.find('{').unwrap_or(0);
    let head = &body[..head_end];
    let mut found = Vec::new();
    for receiver in ["self", "app"] {
        for (at, _) in body.match_indices(receiver) {
            let end = at + receiver.len();
            if at < head_end
                || (at > 0 && is_ident(bytes[at - 1]))
                || bytes.get(end).is_some_and(|&byte| is_ident(byte))
            {
                continue;
            }
            let before = body[..at]
                .trim_end()
                .trim_end_matches(['&', '*'])
                .trim_end()
                .trim_end_matches("mut")
                .trim_end()
                .trim_end_matches(['&', '*'])
                .trim_end();
            let after = body[end..].trim_start();
            if !(before.ends_with('(') || before.ends_with(','))
                || !(after.starts_with(')') || after.starts_with(','))
            {
                continue;
            }
            // The call it is an argument of: the `(` it is in, and the path before it.
            let mut depth = 0usize;
            let mut open = None;
            for index in (0..at).rev() {
                match bytes[index] {
                    b')' | b']' | b'}' => depth += 1,
                    b'(' | b'[' | b'{' if depth > 0 => depth -= 1,
                    b'(' => {
                        open = Some(index);
                        break;
                    }
                    b'[' | b'{' | b'|' | b';' => break,
                    _ => {}
                }
            }
            let Some(open) = open else {
                continue;
            };
            let callee = body[..open].trim_end();
            let name_len = callee
                .bytes()
                .rev()
                .take_while(|&byte| is_ident(byte))
                .count();
            let name = &callee[callee.len() - name_len..];
            let path = callee[..callee.len() - name_len].trim_end();
            let method_of_the_app = path.ends_with("Self::") || path.ends_with("CtrlGitApp::");
            let given_closure = path.is_empty() || !path.ends_with("::") && !path.ends_with('.');
            let given_closure = given_closure && head.contains(&format!("{name}:"));
            if !name.is_empty() && !method_of_the_app && !given_closure {
                found.push(at);
            }
        }
    }
    found
}

/// [`dialog_runs_taken_apart`] for the variants written `prefix` + name.
fn variants_taken_apart(code: &str, prefix: &str) -> Vec<usize> {
    let bytes = code.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = code[from..].find(prefix).map(|at| from + at) {
        from = at + prefix.len();
        if at > 0 && is_ident(bytes[at - 1]) {
            continue;
        }
        let mut end = from + ident_at(code, from).len();
        end = skip_space(code, end);
        if let Some(&open) = bytes.get(end).filter(|&&byte| byte == b'(' || byte == b'{') {
            let shut = if open == b'(' { b')' } else { b'}' };
            let mut depth = 0usize;
            while end < bytes.len() {
                if bytes[end] == open {
                    depth += 1;
                } else if bytes[end] == shut {
                    depth -= 1;
                    if depth == 0 {
                        end += 1;
                        break;
                    }
                }
                end += 1;
            }
        }
        loop {
            end = skip_space(code, end);
            if bytes.get(end) == Some(&b')') {
                end += 1;
            } else {
                break;
            }
        }
        let rest = &code[end..];
        if rest.starts_with("=>")
            || (rest.starts_with('|') && !rest.starts_with("||"))
            || (rest.starts_with('=') && !rest.starts_with("=="))
            || (rest.starts_with("if") && !rest.as_bytes().get(2).is_some_and(|&b| is_ident(b)))
        {
            found.push(at);
        }
    }
    found
}

/// The line of `index` in `text`.
fn line_of(text: &str, index: usize) -> usize {
    text[..index].matches('\n').count() + 1
}

/// The sources of `ctrlgit-ui` that are not tests' only, as code: each file's name (from
/// `src/`) and its text without strings, comments and `#[cfg(test)]` items, lines kept.
fn sources() -> Vec<(String, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    files.sort();
    let mut read = Vec::new();
    for path in files {
        let name = path
            .strip_prefix(&src)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if test_only(&name) {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let blanked = without_text(&source);
        let lines = blanked.lines().count();
        let mut kept = vec![""; lines];
        for (number, line) in code_lines(&blanked) {
            kept[number - 1] = line;
        }
        read.push((name, kept.join("\n")));
    }
    read
}

/// What the walk from `start` finds in `files`: the methods it reached, the stops among them,
/// and each reading of the repository shown, `file:line in method (run_dialog -> … -> method)`.
fn walk(
    files: &[(String, String)],
    start: &str,
    stops: &[&str],
) -> (BTreeSet<String>, Vec<String>) {
    let mut by_name: BTreeMap<String, Vec<(String, usize, String)>> = BTreeMap::new();
    for (file, code) in files {
        for (name, line, body) in methods(code) {
            by_name
                .entry(name)
                .or_default()
                .push((file.clone(), line, body));
        }
    }
    assert!(
        by_name.contains_key(start),
        "no method `{start}` of CtrlGitApp: the walk has nowhere to start"
    );
    let mut reached = BTreeSet::new();
    let mut caller: BTreeMap<String, String> = BTreeMap::new();
    let mut queue = VecDeque::from([start.to_string()]);
    let mut reads = Vec::new();
    while let Some(name) = queue.pop_front() {
        let Some(definitions) = by_name.get(&name) else {
            continue;
        };
        if !reached.insert(name.clone()) || stops.contains(&name.as_str()) {
            continue;
        }
        let mut path = vec![name.clone()];
        while let Some(up) = caller.get(path.last().unwrap()) {
            path.push(up.clone());
        }
        for (file, line, body) in definitions {
            let chain = path.iter().rev().cloned().collect::<Vec<_>>().join(" -> ");
            for at in shown_root_reads(body) {
                reads.push(format!(
                    "{file}:{} in `{name}` ({chain})",
                    line + line_of(body, at) - 1,
                ));
            }
            for at in app_handed_on(body) {
                reads.push(format!(
                    "{file}:{} in `{name}` ({chain}): the app is handed to a function the walk \
                     does not follow",
                    line + line_of(body, at) - 1,
                ));
            }
            for called in calls(body) {
                if !reached.contains(&called) {
                    caller.entry(called.clone()).or_insert_with(|| name.clone());
                    queue.push_back(called);
                }
            }
        }
    }
    (reached, reads)
}

#[test]
fn what_a_dialog_answers_runs_on_the_dialogs_repository() {
    let files = sources();
    let stops: Vec<&str> = STOPS.iter().map(|(name, _)| *name).collect();
    let (reached, reads) = walk(&files, START, &stops);
    // The walk follows the answers down to the jobs they queue (a scan that read nothing would
    // pass).
    for action in [
        "checkout_branch_in",
        "start_push_on",
        "run_submodule_action",
        "queue_destructive_in",
        "queue_local_job_in",
        "run_git_action_async_in",
        "read_then_in",
    ] {
        assert!(
            reached.contains(action),
            "the walk from `{START}` did not reach `{action}`"
        );
    }
    assert!(
        reads.is_empty(),
        "what a dialog's answer runs reads the repository shown instead of the dialog's root: \
         give it the root `run_dialog` gets (a `root: &str` argument, the `…_in` form of a \
         helper), or, if it only draws the repository shown, add it to STOPS with the reason:\n{}",
        reads.join("\n")
    );
    let unreached: Vec<&&str> = stops
        .iter()
        .filter(|stop| !reached.contains(**stop))
        .collect();
    assert!(
        unreached.is_empty(),
        "STOPS lists functions the walk from `{START}` no longer reaches: remove them: {unreached:?}"
    );
    // The answers run elsewhere would not be followed.
    let mut elsewhere = Vec::new();
    for (file, code) in &files {
        if file == DISPATCH {
            for at in not_a_method_of_the_app(code) {
                elsewhere.push(format!(
                    "{file}:{}: only `use` and `impl CtrlGitApp` belong in the dispatch file",
                    line_of(code, at)
                ));
            }
            continue;
        }
        for at in dialog_runs_taken_apart(code) {
            elsewhere.push(format!("{file}:{}", line_of(code, at)));
        }
    }
    assert!(
        elsewhere.is_empty(),
        "a `DialogRun` is taken apart outside {DISPATCH}: run it from `{START}`, where the walk \
         follows it:\n{}",
        elsewhere.join("\n")
    );
}

/// The scan on code written for it: what it follows, what it calls a reading, what it skips.
#[test]
fn the_walk_finds_the_shown_repository_read_down_the_calls() {
    let code = |text: &str| vec![("app.rs".to_string(), without_text(text))];
    let found = |text: &str| walk(&code(text), "run_dialog", &["drawn"]).1;
    // Read at once, through a call, a closure's `app`, a `Self::` path, on two lines.
    let direct =
        "impl CtrlGitApp {\n    fn run_dialog(&mut self) { let r = self.repo_root.clone(); }\n}";
    assert_eq!(found(direct).len(), 1, "{:?}", found(direct));
    assert!(found(direct)[0].starts_with("app.rs:2 in `run_dialog`"));
    let deep = "impl CtrlGitApp {\n    fn run_dialog(&mut self) { self.a(); }\n    fn a(&mut self) {\n        self.read_then(|app| app.b());\n    }\n    fn read_then(&mut self, f: F) {}\n    fn b(&mut self) {\n        Self::c(self);\n    }\n    fn c(&mut self) {\n        go(&self\n            .repo_root);\n    }\n}";
    let read = found(deep);
    assert_eq!(read.len(), 1, "{read:?}");
    assert!(
        read[0].starts_with("app.rs:11 in `c` (run_dialog -> a -> b -> c)"),
        "{read:?}"
    );
    // A comparison is not a reading; a string, a comment, a test item and a stop are skipped.
    let fine = "impl CtrlGitApp {\n    fn run_dialog(&mut self, root: &str) {\n        if root != self.repo_root || self.repo_root == root { return; }\n        let s = \"self.repo_root\"; // self.repo_root\n        /* self.repo_root */\n        self.drawn();\n    }\n    fn drawn(&mut self) { let r = self.repo_root.clone(); }\n    #[cfg(test)]\n    fn t(&self) { let r = self.repo_root.clone(); }\n}\nimpl Other {\n    fn run_dialog(&self) { self.repo_root.clone(); }\n}";
    assert_eq!(found(fine), Vec::<String>::new());
    // A method of another type, with the same name, is not followed.
    let other = "impl CtrlGitApp {\n    fn run_dialog(&mut self) { self.inspector.a(); }\n}\nimpl Inspector {\n    fn a(&self) { self.repo_root.clone(); }\n}";
    assert_eq!(found(other), Vec::<String>::new());
    // A lifetime and a character with a brace do not end the method early.
    let tricky = "impl<'a> CtrlGitApp {\n    fn run_dialog<'b>(&'b mut self) {\n        let c = '{';\n        let r = r#\"}\"#;\n        self.repo_root.clone();\n    }\n}";
    assert_eq!(found(tricky).len(), 1, "{:?}", found(tricky));
    // `(*self).f(…)` and `CtrlGitApp::f(self, …)` are calls too.
    let other_forms = "impl CtrlGitApp {\n    fn run_dialog(&mut self) { (*self).a(); CtrlGitApp::b(self); }\n    fn a(&mut self) { (*self).repo_root.clone(); }\n    fn b(&mut self) { self.repo_root.clone(); }\n}";
    assert_eq!(found(other_forms).len(), 2, "{:?}", found(other_forms));
}

#[test]
fn the_scan_tells_a_dialog_run_taken_apart_from_one_made() {
    let apart = |text: &str| dialog_runs_taken_apart(&without_text(text)).len();
    assert_eq!(apart("*run = Some(DialogRun::Merge(branch.clone()));"), 0);
    assert_eq!(apart("*run = DialogRun::job(queue(label, None, job));"), 0);
    assert_eq!(apart("let r = DialogRun::RefreshPullRequests;"), 0);
    assert_eq!(
        apart("Some(DialogRun::Merge(branch)) => self.merge(branch),"),
        1
    );
    assert_eq!(
        apart("Some(DialogRun::Push {\n    root,\n    request,\n}) => {}"),
        1
    );
    assert_eq!(apart("if let Some(DialogRun::Checkout(b)) = run {}"), 1);
    assert_eq!(apart("DialogRun::Merge(b) | DialogRun::Rebase(b) => {}"), 2);
    assert_eq!(apart("Some(DialogRun::Merge(b)) if b.is_empty() => {}"), 1);
    assert_eq!(apart("use super::prompt_modal::DialogRun as Answer;"), 1);
    assert_eq!(apart("type Answer = prompt_modal::DialogRun;"), 1);
    assert_eq!(apart("use super::prompt_modal::DialogRun::Merge;"), 1);
    assert_eq!(
        apart("use super::prompt_modal::{DialogRun, PromptModal};"),
        0
    );
    assert_eq!(apart("use DialogRun::*;"), 1);
    assert_eq!(
        apart(
            "impl DialogRun {\n  fn act(self) {\n    match self {\n      Self::Merge(b) => {}\n    }\n  }\n}"
        ),
        1
    );
    assert_eq!(
        apart(
            "impl DialogRun {\n  fn job(job: Option<QueuedJob>) -> Option<Self> {\n    job.map(Self::Job)\n  }\n}"
        ),
        0
    );
}

/// The dispatch file holds only `use` items and methods of the app; the app handed to a
/// function the walk can't follow is said.
#[test]
fn the_scan_keeps_the_answers_where_the_walk_goes() {
    let shape = |text: &str| not_a_method_of_the_app(&without_text(text)).len();
    assert_eq!(
        shape("//! Doc.\n\nuse super::*;\n\nimpl CtrlGitApp {\n    fn a(&self) {}\n}\n"),
        0
    );
    assert_eq!(
        shape("use super::*;\n\nfn merge_here(app: &mut CtrlGitApp) {}\n"),
        1
    );
    assert_eq!(
        shape("impl CtrlGitApp {}\nimpl DialogRun {\n    fn act(self) {}\n}\n"),
        1
    );
    let code = |text: &str| vec![("app.rs".to_string(), without_text(text))];
    let found = |text: &str| walk(&code(text), "run_dialog", &[]).1;
    let handed = "impl CtrlGitApp {\n  fn run_dialog(&mut self, b: String) {\n    merge_here(self, b);\n    other.act(&mut *self);\n  }\n}";
    assert_eq!(found(handed).len(), 2, "{:?}", found(handed));
    let followed = "impl CtrlGitApp {\n  fn run_dialog(&mut self, f: impl FnOnce(&mut Self)) {\n    Self::a(self);\n    CtrlGitApp::a(self);\n    f(self);\n    self.read(|app| app.a());\n  }\n  fn a(&mut self) {}\n  fn read(&mut self, then: F) {}\n}";
    assert_eq!(found(followed), Vec::<String>::new());
}
