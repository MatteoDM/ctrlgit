//! Every git command that throws away or rewrites files of the working tree is written in one
//! module, `ops/working_tree_guard.rs`, which keeps what CtrlGit never deletes (repositories,
//! files marked *Assume Unchanged*, ignored files) out of each of them (code review 2026-11-26,
//! section 12, step 1 of the restructuring). This test reads the sources of `ctrlgit-core` and
//! fails when one of those commands is written anywhere else, so that a new action can't skip
//! the guard: `clean`, `restore`, `checkout … -- <paths>`, `stash push`, `submodule deinit`,
//! `submodule update --checkout` as the arguments of a git command line (an array literal), and
//! a call of `trash::move_to_trash`. `clippy.toml`'s `disallowed-methods` can't see the strings handed to
//! `git_exec`, hence a test.
//!
//! The exceptions are listed with their reasons ([`EXCEPTIONS`]): each names its file, a piece
//! of the line it allows and how many such lines there are, so that a second call next to an
//! allowed one still fails. Test code (`#[cfg(test)]` modules, `tests.rs`, `*_tests.rs`) is not
//! read: it builds its repositories with git directly.

use std::path::{Path, PathBuf};

/// The module where these commands belong.
const GUARD: &str = "ops/working_tree_guard.rs";

/// `(file, piece of the line, lines, why)`: the commands written outside the guard on purpose.
const EXCEPTIONS: &[(&str, &str, usize, &str)] = &[
    (
        "ops/stash.rs",
        r#"vec!["stash", "push"]"#,
        1,
        "Stash Changes… is the user's own `git stash push`, with the options chosen in its \
         dialog: it does what git does (code review 2026-11-26, C5: cited only)",
    ),
    (
        "ops/conflict.rs",
        r#""checkout", "--conflict=merge""#,
        2,
        "re-creating the conflict markers of files in conflict, which the user asked for: only \
         unmerged files, named one by one",
    ),
    (
        "ops/conflict.rs",
        r#""checkout", "--stage="#,
        2,
        "taking one side of a file in conflict, which the user chose: only unmerged files",
    ),
    (
        "ops/conflict.rs",
        r#"&["checkout", side, "--", &literal_path]"#,
        1,
        "Use Ours / Use Theirs of one file in conflict, which the user chose",
    ),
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

/// The text of `source` before its test module (`#[cfg(test)]` followed by a `mod` line), with
/// each line's number.
fn code_lines(source: &str) -> Vec<(usize, &str)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut code = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if line.trim() == "#[cfg(test)]"
            && lines
                .get(at + 1)
                .is_some_and(|next| next.trim_start().starts_with("mod "))
        {
            break;
        }
        code.push((at + 1, *line));
    }
    code
}

/// The array literal (`[ … ]`) that holds the byte at `at` of `text`, if any: the text between
/// the nearest unmatched `[` before it and its `]`. Brackets, braces or parentheses that close
/// before `at` are skipped; a `;` or an unmatched `{`/`(` first means it is not in one.
fn enclosing_array(text: &str, at: usize) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut start = None;
    let mut i = at;
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b']' | b')' | b'}' => depth += 1,
            b'[' if depth == 0 => {
                start = Some(i);
                break;
            }
            b'(' | b'{' if depth == 0 => return None,
            b'[' | b'(' | b'{' => depth -= 1,
            b';' if depth == 0 => return None,
            _ => {}
        }
    }
    let start = start?;
    let mut depth = 0i32;
    for (offset, byte) in bytes[start..].iter().enumerate() {
        match byte {
            b'[' | b'(' | b'{' => depth += 1,
            b']' | b')' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start..=start + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

/// The commands of `code` (the lines of one file, joined) that rewrite the working tree, each
/// as `(line number, the line)`.
fn rewrites(code: &[(usize, &str)]) -> Vec<(usize, String)> {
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
    for word in [
        "\"clean\"",
        "\"restore\"",
        "\"checkout\"",
        "\"stash\"",
        "\"deinit\"",
        "\"--checkout\"",
    ] {
        for (at, _) in text.match_indices(word) {
            let Some(array) = enclosing_array(&text, at) else {
                continue;
            };
            let before = &text[..at];
            let rewrites = match word {
                "\"stash\"" => text[at + word.len()..]
                    .trim_start_matches([',', ' ', '\n'])
                    .starts_with("\"push\""),
                // `git submodule update --checkout`: each submodule's working tree checked out
                // again (`git checkout --checkout` is no git option).
                "\"--checkout\"" => array.contains("\"update\""),
                // A checkout of paths (`--` in its arguments, or handed to a helper that adds
                // it); a checkout of a branch is git's own check.
                "\"checkout\"" => {
                    array.contains("\"--\"")
                        || ["git_exec_paths(", "run_or_one_by_one("]
                            .iter()
                            .any(|helper| {
                                before
                                    .rfind(helper)
                                    .is_some_and(|call| !before[call..].contains(';'))
                            })
                }
                _ => true,
            };
            if rewrites {
                found.push(line_of(at));
            }
        }
    }
    for (at, _) in text.match_indices("move_to_trash(") {
        let line = line_of(at);
        if !line.1.starts_with("pub fn move_to_trash") && !line.1.starts_with("//") {
            found.push(line);
        }
    }
    found.sort();
    found.dedup();
    found
}

#[test]
fn only_the_guard_throws_away_or_rewrites_the_working_tree() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 50, "the sources are found: {}", files.len());
    let mut used = vec![0usize; EXCEPTIONS.len()];
    let mut outside = Vec::new();
    let mut in_guard = 0;
    for file in &files {
        let name = file
            .strip_prefix(&src)
            .expect("under src")
            .to_string_lossy()
            .replace('\\', "/");
        if name.ends_with("tests.rs") || name == "test_http.rs" {
            continue;
        }
        let source = std::fs::read_to_string(file).expect("read a source file");
        let found = rewrites(&code_lines(&source));
        if name == GUARD {
            in_guard = found.len();
            continue;
        }
        if name == "trash.rs" {
            continue;
        }
        for (number, line) in found {
            match EXCEPTIONS
                .iter()
                .position(|(file, piece, _, _)| *file == name && line.contains(piece))
            {
                Some(exception) => used[exception] += 1,
                None => outside.push(format!("src/{name}:{number}: {line}")),
            }
        }
    }
    assert!(
        in_guard >= 5,
        "the guard's own commands are found ({in_guard}): the scan still reads them"
    );
    assert!(
        outside.is_empty(),
        "these commands throw away or rewrite the working tree outside {GUARD}: run them \
         through its Guard (or add an exception, with its reason, to this test):\n{}",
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

/// The scan itself: what it takes for a command that rewrites the working tree, and what not.
#[test]
fn the_scan_tells_a_rewrite_from_other_uses_of_the_same_words() {
    let found = |code: &str| rewrites(&code_lines(code)).len();
    assert_eq!(
        found(r#"git_exec(root, &["clean", "-fd", "--", path])?;"#),
        1
    );
    assert_eq!(
        found("let args = vec![\n    \"restore\".to_string(),\n    \"--worktree\".into(),\n];"),
        1
    );
    assert_eq!(
        found(r#"git_exec(root, &["checkout", NO, "--", "."])?;"#),
        1
    );
    assert_eq!(
        found(r#"git_exec_paths(root, &["checkout", "--ours"], &paths)?;"#),
        1
    );
    assert_eq!(found(r#"git_exec(root, &["stash", "push", "-u"])?;"#), 1);
    assert_eq!(found("crate::trash::move_to_trash(&paths)?;"), 1);
    assert_eq!(
        found(r#"git_exec(root, &["submodule", "deinit", "-f", "--", p])?;"#),
        1
    );
    assert_eq!(
        found(r#"let mut args = vec!["submodule", "update", "--checkout", "--"];"#),
        1
    );
    assert_eq!(
        found(r#"git_exec(root, &["submodule", "update", "--init"])?;"#),
        0
    );
    assert_eq!(found(r#"git_exec(root, &["checkout", branch])?;"#), 0);
    assert_eq!(found(r#"git_exec(root, &["stash", "pop", stash])?;"#), 0);
    assert_eq!(found(r#"("filter", true, "clean" | "smudge") => true,"#), 0);
    assert_eq!(found(r#"let tool = "checkout".to_string();"#), 0);
    assert_eq!(
        found(
            "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() { git(&[\"clean\", \"-fd\"]); }\n}"
        ),
        0
    );
}
