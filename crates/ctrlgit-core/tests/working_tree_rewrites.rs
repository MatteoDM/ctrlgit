//! Every git command that throws away or rewrites files of the working tree is written in one
//! module, `ops/working_tree_guard.rs`, which keeps what CtrlGit never deletes (repositories,
//! files marked *Assume Unchanged*, ignored files) out of each of them (code review 2026-11-26,
//! section 12, step 1 of the restructuring). This test reads the sources of `ctrlgit-core` and
//! fails when one of those commands is written anywhere else, so that a new action can't skip
//! the guard: `clean`, `restore`, `checkout … -- <paths>`, `checkout-index` (but with a
//! `--prefix`, which writes elsewhere), `rm` (but `--cached` or a dry run), `stash push`,
//! `submodule deinit`, `submodule update` (with `--checkout` or not: git checks each submodule
//! out), `reset --hard` (written so, or with its mode made by the code: `format!("--{mode}")`) as
//! the arguments of a git command line (an array literal), and a call of `trash::move_to_trash`. `clippy.toml`'s `disallowed-methods` can't see the strings handed to
//! `git_exec`, hence a test.
//!
//! The exceptions are listed with their reasons ([`EXCEPTIONS`]): each names its file, a piece
//! of the line it allows and how many such lines there are, so that a second call next to an
//! allowed one still fails. Test code (`#[cfg(test)]` modules, `tests.rs`, `*_tests.rs`) is not
//! read: it builds its repositories with git directly.

mod common;

use std::path::{Path, PathBuf};

/// The module where these commands belong.
const GUARD: &str = "ops/working_tree_guard.rs";

/// `(file, piece of the line, lines, why)`: the commands written outside the guard on purpose.
const EXCEPTIONS: &[(&str, &str, usize, &str)] = &[(
    "ops/stash.rs",
    r#"vec!["stash", "push"]"#,
    1,
    "Stash Changes… is the user's own `git stash push`, with the options chosen in its \
         dialog: it does what git does (code review 2026-11-26, C5: cited only). A stash of the \
         whole tree is asked about first when its reset would delete something it does not save \
         (`stash_preview`, `stash_asked`: the restructuring's residues, phase 4); one of paths or \
         of the staged changes loses nothing (Git 2.56)",
)];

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
        "\"reset\"",
        "\"checkout-index\"",
        "\"rm\"",
        "\"update\"",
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
                    // `--` last, after `--no-guess <name>`, says the name is no path.
                    let a_name = array.contains("\"--no-guess\"")
                        && array
                            .trim_end_matches(']')
                            .trim_end_matches([',', ' ', '\n'])
                            .ends_with("\"--\"");
                    (array.contains("\"--\"") && !a_name)
                        || ["git_exec_paths(", "run_or_one_by_one("]
                            .iter()
                            .any(|helper| {
                                before
                                    .rfind(helper)
                                    .is_some_and(|call| !before[call..].contains(';'))
                            })
                }
                "\"reset\"" => resets_the_working_tree(array, before),
                // `git checkout-index --prefix=<folder>` writes the versions elsewhere (the
                // merge tool's BASE, LOCAL and REMOTE), not over the working tree: the option
                // itself, or the `prefix_arg` that holds it, not any name with "prefix" in it.
                "\"checkout-index\"" => {
                    !(array.contains("\"--prefix=") || array.contains("prefix_arg"))
                }
                // `git rm` deletes the file too, but with `--cached` (the index entry alone) or
                // as a dry run (`-n`, `--dry-run`).
                "\"rm\"" => !["\"--cached\"", "\"-n\"", "\"--dry-run\""]
                    .iter()
                    .any(|keeps| array.contains(keeps)),
                // `git submodule update`, with any options: each submodule checked out again.
                "\"update\"" => array.contains("\"submodule\""),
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

/// Whether the `reset` of `array` (a git command line, `before` the text of the file up to it)
/// throws away the working tree: `--hard` written in it, or a mode it does not write (an argument
/// that is not a string, none of the modes that keep the files) where the function it is in
/// makes an option with `format!("--…")` or `["--", …].concat()` (the `reset(root, hash, mode)`
/// that composed `--{mode}`). `git bisect reset` is no reset of the files. A `"--hard"` written
/// anywhere else (a constant, a `push` onto the arguments) is found by
/// [`hard_written_outside_the_guard`]; a mode made in another function and handed in is not seen.
fn resets_the_working_tree(array: &str, before: &str) -> bool {
    if before
        .trim_end()
        .trim_end_matches(',')
        .trim_end()
        .ends_with("\"bisect\"")
    {
        return false;
    }
    if array.contains("\"--hard\"") {
        return true;
    }
    let keeps = ["\"--soft\"", "\"--mixed\"", "\"--keep\"", "\"--merge\""];
    if keeps.iter().any(|mode| array.contains(mode)) {
        return false;
    }
    let computed = array
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(str::trim)
        .any(|argument| !argument.is_empty() && !argument.starts_with('"'));
    computed && {
        let function = function_before(before);
        function.contains("format!(\"--") || function.contains("[\"--\",")
    }
}

/// The text of `before` from the start of the last function it opens (a line, comments aside,
/// that starts with `fn` or a visibility and `fn`): a `fn ` in a comment does not cut it short.
fn function_before(before: &str) -> &str {
    let mut at = before.len();
    for line in before.split('\n').rev() {
        at -= line.len();
        let code = line.trim_start();
        let opens = [
            "fn ",
            "pub fn ",
            "pub(crate) fn ",
            "pub(super) fn ",
            "async fn ",
        ]
        .iter()
        .any(|start| code.starts_with(start));
        if opens {
            return &before[at..];
        }
        at = at.saturating_sub(1);
    }
    before
}

/// The lines of `code` (one file's) that write `"--hard"`, comments aside: outside the guard
/// only a `reset --hard` would, through a constant or arguments built up (`push`) that the scan
/// of command lines does not see.
fn hard_written_outside_the_guard(code: &[(usize, &str)]) -> Vec<(usize, String)> {
    code.iter()
        .filter(|(_, line)| {
            let line = line.trim_start();
            !line.starts_with("//") && line.contains("\"--hard\"")
        })
        .map(|(number, line)| (*number, line.trim().to_string()))
        .collect()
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
        let code = code_lines(&source);
        let mut found = rewrites(&code);
        if name != GUARD {
            found.extend(hard_written_outside_the_guard(&code));
            found.sort();
            found.dedup();
        }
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
        1
    );
    assert_eq!(found(r#"git_exec(root, &["checkout", branch])?;"#), 0);
    assert_eq!(
        found(r#"git_exec(root, &["checkout", "--no-guess", branch, "--"])?;"#),
        0
    );
    assert_eq!(
        found(r#"git_exec(root, &["checkout", "--no-guess", at, "--", path])?;"#),
        1
    );
    // `checkout-index` over the working tree, not into a folder of its own.
    assert_eq!(
        found(r#"git_exec(root, &["checkout-index", "--stage=1", "--force", "--", path])?;"#),
        1
    );
    assert_eq!(
        found(
            r#"git_exec(root, &["checkout-index", stage_arg.as_str(), prefix_arg.as_str(), "--", path])"#
        ),
        0
    );
    assert_eq!(
        found(r#"git_exec(root, &["checkout-index", "--force", "--", prefix_path])?;"#),
        1
    );
    // `rm` that deletes the file, not one of the index alone nor a dry run.
    assert_eq!(found(r#"git_exec(root, &["rm", "-f", "--", &p])?;"#), 1);
    assert_eq!(
        found(r#"for (command, paths) in [(&["add"][..], add), (&["rm", "-f"][..], gone)] {"#),
        1
    );
    assert_eq!(
        found(r#"git_exec(root, &["rm", "--cached", "-f", "--", &p])?;"#),
        0
    );
    assert_eq!(
        found(r#"git_exec(root, &["rm", "-q", "-n", "--", &p]).is_err()"#),
        0
    );
    assert_eq!(found(r#"if command == "rm" {"#), 0);
    assert_eq!(found(r#"matches!(command, "add" | "rm" | "mv")"#), 0);
    // `submodule update` in any form; not another `update`.
    assert_eq!(found(r#"let mut args = vec!["submodule", "update"];"#), 1);
    assert_eq!(
        found(r#"git_exec(root, &["submodule", "update", "--init", "--remote", "--", p])?;"#),
        1
    );
    assert_eq!(
        found(r#"git_exec(root, &["update-index", "--add", "--cacheinfo", m, id, p])?;"#),
        0
    );
    assert_eq!(found(r#"git_exec(root, &["remote", "update"])?;"#), 0);
    assert_eq!(found(r#"git_exec(root, &["stash", "pop", stash])?;"#), 0);
    assert_eq!(found(r#"("filter", true, "clean" | "smudge") => true,"#), 0);
    assert_eq!(found(r#"let tool = "checkout".to_string();"#), 0);
    // `reset --hard`, written so or with its mode made by the code; not the modes that keep the
    // files, nor `bisect reset`.
    assert_eq!(found(r#"git_exec(root, &["reset", "--hard", hash])?;"#), 1);
    assert_eq!(
        found(
            "pub fn reset(root: &str, hash: &str, mode: &str) {\n    let mode_flag = \
             format!(\"--{}\", mode);\n    git_exec(root, &[\"reset\", &mode_flag, hash])?;\n}"
        ),
        1
    );
    let hard = |code: &str| hard_written_outside_the_guard(&code_lines(code)).len();
    assert_eq!(
        hard(
            "fn r(hard: bool) {\n    let flag = if hard { \"--hard\" } else { \"--soft\" };\n    \
             git_exec(root, &[\"reset\", flag, hash])?;\n}"
        ),
        1
    );
    assert_eq!(
        hard("const HARD: &str = \"--hard\";\nfn r() { git_exec(root, &[\"reset\", HARD, h]) }"),
        1
    );
    assert_eq!(
        hard("let mut args = vec![\"reset\"];\nif hard { args.push(\"--hard\"); }"),
        1
    );
    assert_eq!(hard("// git reset --hard \"--hard\" is the guard's"), 0);
    assert_eq!(
        found(
            "fn r(mode: &str) {\n    let flag = [\"--\", mode].concat();\n    \
             git_exec(root, &[\"reset\", &flag, hash])?;\n}"
        ),
        1
    );
    assert_eq!(
        found(
            "fn r(mode: &str) {\n    let flag = format!(\"--{mode}\");\n    // see fn x\n    \
             git_exec(root, &[\"reset\", &flag, hash])?;\n}"
        ),
        1
    );
    assert_eq!(
        found(r#"git_exec(root, &["-c", "a=b", "reset", "--hard", "-q", &id])?;"#),
        1
    );
    assert_eq!(found(r#"git_exec(root, &["reset", "--keep", base])?;"#), 0);
    assert_eq!(found(r#"git_exec(root, &["reset", "-q", "HEAD"])?;"#), 0);
    assert_eq!(
        found(r#"git_exec_paths(root, &["reset", "HEAD"], &paths)"#),
        0
    );
    assert_eq!(found(r#"git_exec(root, &["bisect", "reset"])?;"#), 0);
    assert_eq!(
        found(
            "fn r(mode: &str) {\n    let flag = match mode { \"soft\" => \"--soft\", _ => \"--mixed\" };\n    git_exec(root, &[\"reset\", flag, hash])?;\n}"
        ),
        0
    );
    assert_eq!(
        found(
            "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() { git(&[\"clean\", \"-fd\"]); }\n}"
        ),
        0
    );
}
