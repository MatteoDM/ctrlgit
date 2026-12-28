//! Staging, unstaging and discarding single lines or hunks changes what was picked and nothing else: the
//! bytes of the file, its permissions, the place of the hunk clicked. What the diff on screen shows is
//! only where the lines are looked for: when they are not there any more, nothing changes.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::error::AppResult;
use ctrlgit_core::ops::LineAction::{self, Discard, Stage, Unstage};
use ctrlgit_core::ops::{self, PickedLines, ShownDiff};
use ctrlgit_core::types::{DiffSource, FileChange};
use std::path::PathBuf;

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("ctrlgit_line_bytes_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> Vec<u8> {
        let out = common::git()
            .current_dir(&self.0)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .expect("run git");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        out.stdout
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        std::fs::write(self.0.join(path), bytes).unwrap();
    }

    fn commit(&self, path: &str, bytes: impl AsRef<[u8]>) {
        self.write(path, bytes);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", path]);
    }

    fn file(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.0.join(path)).unwrap()
    }

    /// `<mode> <content>` of `path` in the index.
    fn index(&self, path: &str) -> (String, Vec<u8>) {
        let listed = self.git(&["ls-files", "-s", "--", &format!(":(literal){path}")]);
        let listed = String::from_utf8(listed).unwrap();
        let mut words = listed.split(' ');
        let mode = words.next().unwrap().to_string();
        let id = words
            .next()
            .unwrap_or_else(|| panic!("{path} is not in the index"));
        (mode, self.git(&["cat-file", "blob", id]))
    }

    /// The whole index and the file, to see that nothing changed.
    fn state(&self, path: &str) -> (Vec<u8>, Option<Vec<u8>>) {
        (
            self.git(&["ls-files", "-s"]),
            std::fs::read(self.0.join(path)).ok(),
        )
    }

    fn shown_in(
        &self,
        action: LineAction,
        path: &str,
        status: &str,
        encoding: Option<&str>,
    ) -> ShownDiff {
        let source = match action {
            Unstage => DiffSource::Staged,
            Stage | Discard => DiffSource::Unstaged,
        };
        ops::read_shown_diff(self.root(), &source, &change(path, status), encoding).expect("diff")
    }

    fn shown(&self, action: LineAction, path: &str, status: &str) -> ShownDiff {
        self.shown_in(action, path, status, None)
    }

    /// The lines of the diff that hold one of `texts` after their marker (`+two`), as the window picks
    /// them, and then the action on them.
    fn lines(&self, action: LineAction, path: &str, status: &str, texts: &[&str]) -> AppResult<()> {
        let shown = self.shown(action, path, status);
        ops::apply_picked_lines(self.root(), &pick(action, path, status, &shown, texts))
    }

    fn hunk(&self, action: LineAction, path: &str, status: &str, hunk: usize) -> AppResult<()> {
        let shown = self.shown(action, path, status);
        let picked = pick_hunk(action, path, status, &shown, hunk);
        ops::apply_picked_lines(self.root(), &picked)
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn change(path: &str, status: &str) -> FileChange {
    FileChange {
        status: status.into(),
        path: path.into(),
        old_path: None,
    }
}

fn bytes_of(shown: &ShownDiff) -> std::sync::Arc<[u8]> {
    assert_eq!(shown.lines_off, None, "its lines are offered");
    let text = || std::sync::Arc::from(shown.text.as_bytes());
    shown.bytes.clone().unwrap_or_else(text)
}

fn pick(
    action: LineAction,
    path: &str,
    status: &str,
    shown: &ShownDiff,
    texts: &[&str],
) -> PickedLines {
    let mut lines = std::collections::HashSet::new();
    let (mut hunk, mut at) = (0, 0);
    for line in shown.text.split_terminator('\n') {
        if line.starts_with("@@") {
            (hunk, at) = (hunk + 1, 0);
        } else if hunk > 0 && !line.starts_with('\\') {
            if texts.contains(&line.trim_end_matches('\r')) {
                lines.insert((hunk - 1, at));
            }
            at += 1;
        }
    }
    PickedLines::of_lines(action, &change(path, status), bytes_of(shown), &lines)
        .unwrap_or_else(|| panic!("no {texts:?} in\n{}", shown.text))
}

/// The `nth` line of the diff that is `text`, counted from 0.
fn pick_nth(
    action: LineAction,
    path: &str,
    status: &str,
    shown: &ShownDiff,
    text: &str,
    nth: usize,
) -> PickedLines {
    let body = shown.text.split_terminator('\n');
    let body = body.skip_while(|line| !line.starts_with("@@"));
    let (mut hunk, mut at) = (0, 0);
    let mut found = Vec::new();
    for line in body {
        if line.starts_with("@@") {
            (hunk, at) = (hunk + 1, 0);
            continue;
        }
        if line == text {
            found.push((hunk - 1, at));
        }
        at += 1;
    }
    let lines = std::collections::HashSet::from([found[nth]]);
    PickedLines::of_lines(action, &change(path, status), bytes_of(shown), &lines).unwrap()
}

fn pick_hunk(
    action: LineAction,
    path: &str,
    status: &str,
    shown: &ShownDiff,
    hunk: usize,
) -> PickedLines {
    PickedLines::of_hunk(action, &change(path, status), bytes_of(shown), hunk)
        .unwrap_or_else(|| panic!("no hunk {hunk} in\n{}", shown.text))
}

#[test]
fn changes_stage_lines__a_file_not_utf8_keeps_its_bytes() {
    let repo = Repo::new("latin1");
    let (old, new) = (
        &b"un\nperch\xe9\ntre\n"[..],
        &b"un\nper\xf2\ntre\ncaff\xe8\n"[..],
    );
    repo.commit("f.txt", old);
    repo.write("f.txt", new);
    repo.lines(Stage, "f.txt", "M", &["-perch\u{fffd}", "+per\u{fffd}"])
        .unwrap();
    assert_eq!(repo.index("f.txt").1, b"un\nper\xf2\ntre\n");
    repo.hunk(Unstage, "f.txt", "M", 0).unwrap();
    assert_eq!(repo.index("f.txt").1, old);
    repo.lines(Discard, "f.txt", "M", &["-perch\u{fffd}", "+per\u{fffd}"])
        .unwrap();
    assert_eq!(repo.file("f.txt"), b"un\nperch\xe9\ntre\ncaff\xe8\n");

    repo.write("new file.txt", new);
    repo.lines(Stage, "new file.txt", "?", &["+un", "+caff\u{fffd}"])
        .unwrap();
    assert_eq!(repo.index("new file.txt").1, b"un\ncaff\xe8\n");
}

/// Two bytes that are not UTF-8 are drawn alike: the diff on screen is compared by its bytes.
#[test]
fn changes_stage_lines__another_byte_drawn_the_same_is_a_change() {
    let repo = Repo::new("alike");
    repo.commit("f.txt", b"one\n");
    repo.write("f.txt", b"perch\xe9\n");
    let shown = repo.shown(Stage, "f.txt", "M");
    repo.write("f.txt", b"perch\xe8\n");
    let lines = |shown: &ShownDiff| shown.text.split_once("@@").unwrap().1.to_string();
    assert_eq!(lines(&repo.shown(Stage, "f.txt", "M")), lines(&shown));
    let before = repo.state("f.txt");
    let picked = pick_hunk(Stage, "f.txt", "M", &shown, 0);
    ops::apply_picked_lines(repo.root(), &picked).expect_err("another letter");
    assert_eq!(repo.state("f.txt"), before);
}

/// The character U+FFFD itself, in good UTF-8.
#[test]
fn changes_stage_lines__a_utf8_file_with_the_replacement_character_is_staged_as_it_is() {
    let repo = Repo::new("utf8");
    let old = "one\ntwo\nthree\n".as_bytes();
    let new = "one\nperch\u{e9} \u{fffd}\nthree\n".as_bytes();
    repo.commit("f.txt", old);
    repo.write("f.txt", new);
    repo.write("new.txt", new);
    for (path, status) in [("f.txt", "M"), ("new.txt", "?")] {
        let shown = repo.shown(Stage, path, status);
        assert!(!shown.not_utf8 && shown.bytes.is_none(), "{path}");
        repo.hunk(Stage, path, status, 0).unwrap();
        assert_eq!(repo.index(path).1, new);
    }
    repo.hunk(Unstage, "f.txt", "M", 0).unwrap();
    assert_eq!(repo.index("f.txt").1, old);
    repo.hunk(Discard, "f.txt", "M", 0).unwrap();
    assert_eq!(repo.file("f.txt"), old);
}

/// Read in the encoding picked for it, the lines are still the file's; in one that takes line breaks
/// for text they are not, and are off with the reason.
#[test]
fn changes_stage_lines__in_the_encoding_picked_the_bytes_are_the_files() {
    let repo = Repo::new("encoding");
    repo.commit("f.txt", b"un\nperch\xe9\n");
    repo.write("f.txt", b"un\ncaff\xe8\nfine\n");
    let shown = repo.shown_in(Stage, "f.txt", "M", Some("windows-1252"));
    assert_eq!(shown.read_in, Some("windows-1252"));
    let picked = pick(Stage, "f.txt", "M", &shown, &["-perché", "+caffè"]);
    ops::apply_picked_lines(repo.root(), &picked).unwrap();
    assert_eq!(repo.index("f.txt").1, b"un\ncaff\xe8\n");

    let shown = repo.shown_in(Stage, "f.txt", "M", Some("UTF-16LE"));
    assert_eq!(shown.lines_off, Some(ops::LINES_SHIFTED));
}

/// STAGELINES-3: `requests` had no line break at its end, and `requestspandas` went in the commit.
#[test]
fn changes_stage_lines__a_last_line_without_newline_is_not_joined() {
    let repo = Repo::new("no_newline");
    repo.commit("f.txt", "flask\nrequests");
    repo.write("f.txt", "flask\nrequests\npandas\n");
    repo.lines(Stage, "f.txt", "M", &["+pandas"]).unwrap();
    assert_eq!(repo.index("f.txt").1, b"flask\nrequests\npandas\n");

    // It ends as the lines around it do, once.
    for (name, old, new, staged) in [
        (
            "crlf.txt",
            "flask\r\nrequests",
            "flask\r\nrequests\r\npandas",
            "flask\r\nrequests\r\npandas",
        ),
        (
            "half.txt",
            "flask\r\nrequests\r",
            "flask\r\nrequests\r\npandas",
            "flask\r\nrequests\r\npandas",
        ),
    ] {
        repo.commit(name, old);
        repo.write(name, new);
        repo.lines(Stage, name, "M", &["+pandas"]).unwrap();
        let index = String::from_utf8(repo.index(name).1).unwrap();
        assert_eq!(index, staged, "{name}");
    }
    // Nor when what is put back comes after it.
    repo.commit("back.txt", "flask\nrequests\n");
    repo.write("back.txt", "flask");
    repo.lines(Discard, "back.txt", "M", &["-requests"])
        .unwrap();
    assert_eq!(repo.file("back.txt"), b"flask\nrequests\n");
}

/// STAGELINES-4: blocks alike below a change as long as one of them; the one clicked goes, not the one
/// the lines before moved into its place.
#[test]
fn changes_discard_lines__takes_the_one_clicked_of_the_equal_ones() {
    let block = "{\n  1\n  2\n  3\n  4\n  5\n  c\n  6\n  7\n  8\n  9\n  10\n}\n";
    let top: String = (0..13).map(|n| format!("new {n}\n")).collect();
    let with = |changed: &[usize]| -> String {
        let top = if changed.contains(&0) { &top[..] } else { "" };
        let mut text = format!("{top}first\n{}", "between\n".repeat(12));
        for at in 1..5 {
            text.push_str(&match changed.contains(&at) {
                true => block.replace("  c\n", "  c changed\n"),
                false => block.to_string(),
            });
        }
        text
    };
    let all = [0, 1, 2, 3];
    for hunk in all {
        let left: Vec<usize> = all.into_iter().filter(|at| *at != hunk).collect();
        let repo = Repo::new(&format!("twins_{hunk}"));
        repo.commit("f.txt", with(&[]));
        repo.write("f.txt", with(&all));
        repo.hunk(Stage, "f.txt", "M", hunk).unwrap();
        let index = || String::from_utf8(repo.index("f.txt").1).unwrap();
        assert_eq!(index(), with(&[hunk]), "stage {hunk}");
        repo.git(&["add", "f.txt"]);
        repo.hunk(Unstage, "f.txt", "M", hunk).unwrap();
        assert_eq!(index(), with(&left), "unstage {hunk}");
        repo.git(&["reset", "-q"]);
        repo.hunk(Discard, "f.txt", "M", hunk).unwrap();
        assert_eq!(repo.file("f.txt"), with(&left).as_bytes(), "discard {hunk}");
    }
}

/// STAGELINES-9.
#[cfg(unix)]
#[test]
fn changes_stage_lines__a_new_script_keeps_its_permission() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new("script");
    repo.commit("a.txt", "a\n");
    let script = |name: &str| {
        repo.write(name, "#!/bin/sh\necho one\necho two\n");
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(repo.0.join(name), mode).unwrap();
    };
    script("run.sh");
    repo.lines(Stage, "run.sh", "?", &["+#!/bin/sh", "+echo one"])
        .unwrap();
    let staged = ("100755".to_string(), b"#!/bin/sh\necho one\n".to_vec());
    assert_eq!(repo.index("run.sh"), staged);
    // The rest, from the same row of the list: the file is in the index by now.
    repo.lines(Stage, "run.sh", "?", &["+echo two"]).unwrap();
    assert_eq!(repo.index("run.sh").1, b"#!/bin/sh\necho one\necho two\n");

    // Deleted, and part of the deletion taken back.
    repo.git(&["commit", "-qm", "script"]);
    repo.git(&["rm", "-q", "run.sh"]);
    repo.lines(Unstage, "run.sh", "D", &["-#!/bin/sh"]).unwrap();
    assert_eq!(
        repo.index("run.sh"),
        ("100755".into(), b"#!/bin/sh\n".to_vec())
    );

    // Where the disk's bit does not count, as `git add` there.
    repo.git(&["config", "core.fileMode", "false"]);
    script("two.sh");
    repo.hunk(Stage, "two.sh", "?", 0).unwrap();
    assert_eq!(repo.index("two.sh").0, "100644");
    repo.write(".gitattributes", "*.sh diff=shell\n");
    script("three.sh");
    repo.hunk(Stage, "three.sh", "?", 0).unwrap();
    assert_eq!(repo.index("three.sh").0, "100644", "read by git");
}

/// ALTRUI-13: `git apply` took the end of the name for a date.
#[test]
fn changes_stage_lines__a_name_that_ends_like_a_date_is_the_whole_name() {
    let repo = Repo::new("dates");
    for name in ["backup 2026-12-24", "log 2026-12-24 12.30.00 +0100", "a b"] {
        repo.commit(name, "one\ntwo\n");
        repo.write(name, "one\nTWO\n");
        repo.lines(Stage, name, "M", &["-two"]).unwrap();
        assert_eq!(repo.index(name).1, b"one\n", "{name}");
        repo.git(&["reset", "-q"]);
        repo.hunk(Stage, name, "M", 0)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(repo.index(name).1, b"one\nTWO\n", "{name}");
        repo.hunk(Unstage, name, "M", 0).unwrap();
        repo.hunk(Discard, name, "M", 0).unwrap();
        assert_eq!(repo.file(name), b"one\ntwo\n", "{name}");
    }
}

/// STAGELINES-10: `apply.whitespace=fix` took the spaces off the end of the lines staged, and `error`
/// refused them; `apply.ignoreWhitespace` lets a line that differs by spaces pass for another.
#[test]
fn changes_stage_lines__the_settings_of_git_apply_change_no_line() {
    for (key, value) in [
        ("apply.whitespace", "fix"),
        ("apply.whitespace", "error-all"),
        ("apply.ignoreWhitespace", "change"),
    ] {
        let repo = Repo::new(&format!("settings_{value}"));
        repo.commit("f.txt", "one\ntwo  \nthree\n");
        repo.git(&["config", key, value]);
        repo.write("f.txt", "one\ntwo  \n  tail  \t\nthree\n\n\n");
        repo.lines(Stage, "f.txt", "M", &["+  tail  \t"]).unwrap();
        assert_eq!(
            repo.index("f.txt").1,
            b"one\ntwo  \n  tail  \t\nthree\n",
            "{value}"
        );
        repo.git(&["add", "f.txt"]);
        repo.hunk(Unstage, "f.txt", "M", 0).unwrap();
        assert_eq!(repo.index("f.txt").1, b"one\ntwo  \nthree\n", "{value}");
        repo.hunk(Discard, "f.txt", "M", 0).unwrap();
        assert_eq!(repo.file("f.txt"), b"one\ntwo  \nthree\n", "{value}");
    }
}

/// A file whose name ends as the mode of a link ends a header is a file.
#[test]
fn changes_stage_lines__a_name_that_ends_like_a_mode_is_no_link() {
    let repo = Repo::new("mode_name");
    let name = "backup 120000";
    repo.commit(name, "one\ntwo\n");
    repo.write(name, "one\nTWO\n");
    repo.lines(Stage, name, "M", &["-two"]).unwrap();
    assert_eq!(repo.index(name).1, b"one\n");
}

/// Not refused: a log written again between the diff and the click. Its first lines are where they were.
#[test]
fn changes_stage_lines__a_file_that_grows_can_be_staged_by_lines() {
    let repo = Repo::new("log");
    let base: String = (0..30).map(|n| format!("line {n}\n")).collect();
    repo.commit("app.log", &base);
    let first = base.replace("line 3\n", "line 3\nmine\n");
    repo.write("app.log", format!("{first}first\n"));
    let shown = repo.shown(Stage, "app.log", "M");
    repo.write("app.log", format!("{first}first\nsecond\n"));
    let picked = pick(Stage, "app.log", "M", &shown, &["+mine"]);
    ops::apply_picked_lines(repo.root(), &picked).unwrap();
    assert_eq!(repo.index("app.log").1, first.as_bytes());
    // The index changed below, the file did not: a discard above.
    let shown = repo.shown(Discard, "app.log", "M");
    repo.git(&["add", "app.log"]);
    repo.write("app.log", repo.file("app.log"));
    let picked = pick(Discard, "app.log", "M", &shown, &["+second"]);
    ops::apply_picked_lines(repo.root(), &picked).expect_err("it is staged now");
}

/// In the unified view with the changes of whitespace hidden, a line seen above one that did not change is
/// put back above it.
#[test]
fn changes_discard_lines__a_line_does_not_go_past_a_row_shown_unchanged() {
    use ctrlgit_core::text_diff::hide_trim_whitespace_changes_mapped;
    for (old, new, line, want) in [
        (
            "top\nfoo(a);\nbar(b);\n}\nend\n",
            "top\nfoo(a, c);\n  }\nend\n",
            "-bar(b);",
            "top\nfoo(a, c);\nbar(b);\n  }\nend\n",
        ),
        (
            "top\nline 8 gamma three\nalpha one\nline 10 alpha one\n\nend\n",
            "top\nline 8 gamma three changed\n  \nend\n",
            "-line 10 alpha one",
            "top\nline 8 gamma three changed\nline 10 alpha one\n  \nend\n",
        ),
    ] {
        let repo = Repo::new("unified_hidden");
        repo.commit("f.txt", old);
        repo.write("f.txt", new);
        let shown = repo.shown(Discard, "f.txt", "M");
        let (text, map) = hide_trim_whitespace_changes_mapped(&shown.text);
        let lines = text
            .split_terminator('\n')
            .skip_while(|at| !at.starts_with("@@"));
        let at = lines.skip(1).position(|at| at == line).unwrap();
        let rows: Vec<_> = map[0]
            .iter()
            .map(|at| at.map(|(_, line)| line as usize))
            .collect();
        let picked = [(0, rows[at].unwrap())].into();
        let picked =
            PickedLines::of_lines(Discard, &change("f.txt", "M"), bytes_of(&shown), &picked);
        let picked = picked.unwrap().shown_unified(vec![(0, rows)]);
        ops::apply_picked_lines(repo.root(), &picked).unwrap();
        assert_eq!(
            String::from_utf8(repo.file("f.txt")).unwrap(),
            want,
            "{text}"
        );
    }
}

/// STUDIO-1: `x[1].txt` is a pattern `x1.txt` matches too, and its change was the one staged.
#[test]
fn changes_stage_lines__a_name_like_a_pattern_names_one_file() {
    let repo = Repo::new("pattern");
    // A named driver: git reads these diffs.
    repo.write(".gitattributes", "*.txt diff=notes\n");
    for name in ["x[1].txt", "x1.txt"] {
        repo.commit(name, "one\n");
    }
    repo.write("x[1].txt", "one\nmine\n");
    repo.write("x1.txt", "one\nof the other\n");
    let shown = repo.shown(Stage, "x[1].txt", "M");
    assert!(!shown.text.contains("of the other"), "{}", shown.text);
    repo.hunk(Stage, "x[1].txt", "M", 0).unwrap();
    assert_eq!(repo.index("x[1].txt").1, b"one\nmine\n");
    assert_eq!(repo.index("x1.txt").1, b"one\n");
}

/// STAGELINES-2: what the program made of the file went in the index in place of the file's lines.
#[test]
fn changes_stage_lines__a_converted_diff_is_off_with_the_reason() {
    let repo = Repo::new("textconv");
    repo.write(".gitattributes", "*.enc diff=enc\n*.c diff=cpp\n");
    repo.commit("f.enc", "one\nsecret\n");
    repo.git(&["config", "diff.enc.textconv", "sed s/secret/readable/"]);
    repo.write("f.enc", "one\nsecret\nsecret two\n");
    let shown = repo.shown(Stage, "f.enc", "M");
    assert!(shown.text.contains("+readable two"), "{}", shown.text);
    assert_eq!(shown.lines_off, Some(ops::LINES_CONVERTED));
    // Asked for all the same: the lines shown are not in the file.
    let before = repo.state("f.enc");
    let file = change("f.enc", "M");
    for action in [Stage, Discard] {
        let hunk = PickedLines::of_hunk(action, &file, shown.text.as_bytes(), 0).unwrap();
        let why = ops::apply_picked_lines(repo.root(), &hunk)
            .unwrap_err()
            .to_string();
        assert!(
            why.contains("'f.enc' changed since its changes were read"),
            "{why}"
        );
        assert_eq!(repo.state("f.enc"), before);
    }
    // Renamed from a name that is converted to one that is not: the old side is.
    let lines: String = (0..20).map(|n| format!("secret {n}\n")).collect();
    repo.commit("old.enc", &lines);
    repo.git(&["mv", "old.enc", "new.txt"]);
    repo.write("new.txt", &format!("{lines}more\n"));
    repo.git(&["add", "-A"]);
    let renamed = FileChange {
        old_path: Some("old.enc".into()),
        ..change("new.txt", "R")
    };
    let staged = ctrlgit_core::types::DiffSource::Staged;
    let shown = ops::read_shown_diff(repo.root(), &staged, &renamed, None).unwrap();
    assert!(shown.text.contains("-readable 1"), "{}", shown.text);
    assert_eq!(shown.lines_off, Some(ops::LINES_CONVERTED));
    repo.git(&["commit", "-qm", "renamed"]);
    // A driver that converts nothing is any other file.
    repo.commit("a.c", "int a;\n");
    repo.write("a.c", "int a;\nint b;\n");
    repo.hunk(Stage, "a.c", "M", 0).unwrap();
    assert_eq!(repo.index("a.c").1, b"int a;\nint b;\n");
}

/// The file on disk is not the one drawn any more: refused, and nothing changes.
#[test]
fn changes_stage_lines__a_file_changed_since_the_diff_was_drawn_is_refused() {
    let base: String = (0..30).map(|n| format!("{n}\n")).collect();
    let edited = base.replace("\n15\n", "\n15\nmine\n");
    for (what, later) in [
        (
            "the line itself",
            base.replace("\n15\n", "\n15\nmine too\n"),
        ),
        ("a line above", edited.replace("\n2\n", "\n2\nabove\n")),
        ("a line beside it", edited.replace("\n16\n", "\nsixteen\n")),
        ("all of it", "another file\n".to_string()),
        ("back as it was", base.clone()),
    ] {
        let repo = Repo::new(&format!("stale_{}", later.len()));
        repo.commit("f.txt", &base);
        repo.write("f.txt", &edited);
        let shown = repo.shown(Stage, "f.txt", "M");
        repo.write("f.txt", &later);
        let before = repo.state("f.txt");
        let picked = pick(Stage, "f.txt", "M", &shown, &["+mine"]);
        let why = ops::apply_picked_lines(repo.root(), &picked)
            .expect_err(what)
            .to_string();
        assert!(
            why.starts_with("Nothing was staged: 'f.txt' changed since its changes were read."),
            "{what}: {why}"
        );
        assert_eq!(repo.state("f.txt"), before, "{what}");
    }
}

/// A discard looks for its lines at their place in the index: the line drawn is there, or nothing goes.
#[test]
fn changes_discard_lines__what_was_not_shown_is_never_discarded() {
    let repo = Repo::new("discard_stale");
    repo.commit("f.txt", "a\nb\nc\n");
    repo.write("f.txt", "a\nb\nshown\nc\n");
    let shown = repo.shown(Discard, "f.txt", "M");
    repo.write("f.txt", "a\nb\nwritten since\nc\n");
    let picked = pick_hunk(Discard, "f.txt", "M", &shown, 0);
    let why = ops::apply_picked_lines(repo.root(), &picked)
        .unwrap_err()
        .to_string();
    assert!(
        why.starts_with("Nothing was discarded: 'f.txt' changed"),
        "{why}"
    );
    // Beside what was shown there is a line written since: is it still the same place?
    repo.write("f.txt", "a\nb\nshown\nwritten since\nc\n");
    ops::apply_picked_lines(repo.root(), &picked).expect_err("another change");
    assert_eq!(repo.file("f.txt"), b"a\nb\nshown\nwritten since\nc\n");
    // Of two equal lines there now, which one was shown can't be told.
    repo.write("f.txt", "a\nb\nshown\nshown\nc\n");
    ops::apply_picked_lines(repo.root(), &picked).expect_err("two of them");
    assert_eq!(repo.file("f.txt"), b"a\nb\nshown\nshown\nc\n");
}

/// Another action since moved the version the lines are looked for in: a block like the one picked is at its
/// place there. Refused, whichever came first.
#[test]
fn changes_discard_lines__another_action_since_is_refused() {
    let block = "{\n  1\n  2\n  3\n  4\n  5\n  c\n  6\n  7\n  8\n  9\n  10\n}\n";
    let more = block.replace("  c\n", "  c\n  NEW\n");
    let head = format!("first\n{}", "between\n".repeat(12));
    let base = format!("{head}{}", block.repeat(6));
    for (first, second) in [(Stage, Discard), (Discard, Stage)] {
        // As many lines added above as a block has in the version the first action changes.
        let long = if first == Stage { block } else { &more }.lines().count();
        let top: String = (0..long).map(|n| format!("new {n}\n")).collect();
        let edited = format!("{top}{head}{}", more.repeat(6));
        let repo = Repo::new(&format!("other_action_{first:?}"));
        repo.commit("f.txt", &base);
        repo.write("f.txt", &edited);
        let shown = repo.shown(Stage, "f.txt", "M");
        let click = |action: LineAction, hunk: usize| {
            let picked = pick_hunk(action, "f.txt", "M", &shown, hunk);
            ops::apply_picked_lines(repo.root(), &picked)
        };
        click(first, 0).unwrap();
        let before = repo.state("f.txt");
        let why = click(second, 5).unwrap_err().to_string();
        assert!(
            why.contains("'f.txt' changed since its changes were read"),
            "{why}"
        );
        assert_eq!(repo.state("f.txt"), before, "{first:?} then {second:?}");
    }
}

/// Another program took away a block like it, above: the ones below moved, and are looked at again.
#[test]
fn changes_discard_lines__a_block_taken_away_above_is_refused() {
    let block = "{\n  1\n  2\n  3\n  4\n  5\n  c\n  6\n  7\n  8\n  9\n  10\n}\n";
    let more = block.replace("  c\n", "  c\n  NEW\n");
    let of =
        |block: &str, above: usize| format!("{}middle\n{}", block.repeat(above), block.repeat(3));
    let repo = Repo::new("taken_away");
    repo.commit("f.txt", of(block, 3));
    repo.write("f.txt", of(&more, 3));
    let shown = repo.shown(Discard, "f.txt", "M");
    let left = of(&more, 2);
    repo.write("f.txt", &left);
    let picked = pick_hunk(Discard, "f.txt", "M", &shown, 4);
    let why = ops::apply_picked_lines(repo.root(), &picked)
        .unwrap_err()
        .to_string();
    assert!(
        why.starts_with("Nothing was discarded: 'f.txt' changed"),
        "{why}"
    );
    assert_eq!(repo.file("f.txt"), left.as_bytes());
}

/// Another program put a section like it in its place: the same line is there, in another section, and only a
/// name says so, above it or below it, that no line picked is close to.
#[test]
fn changes_discard_lines__a_section_in_the_place_of_another_is_refused() {
    let section = |name: &str, name_first: bool, new: bool| {
        let step = |at| {
            format!(
                "  step {at}\n{}",
                if new && at == 7 { "  NEW\n" } else { "" }
            )
        };
        let steps: String = (0..14).map(step).collect();
        match name_first {
            true => format!("name: {name}\n{steps}"),
            false => format!("{steps}name: {name}\n"),
        }
    };
    let of = |names: &str, first: bool, new: bool| -> String {
        let names = names.split(' ').filter(|name| !name.is_empty());
        names.map(|name| section(name, first, new)).collect()
    };
    // The sections there were, those of the diff shown, the hunk picked, and those there now.
    for (old, shown, hunk, now) in [
        ("a b c", "a b c", 0, "b c d"),
        ("a b c", "a b c", 0, "b a c"),
        ("a b c", "a b c", 1, "a c d"),
        ("a b c", "a b c", 2, "a b d"),
        ("", "b a", 0, "a b"),
        ("z", "z b a", 0, "z a b"),
    ] {
        for (action, first) in [
            (Discard, true),
            (Discard, false),
            (Unstage, true),
            (Unstage, false),
        ] {
            let what = format!("{action:?}, name first: {first}, {shown} -> {now}");
            let repo = Repo::new("rotated");
            let write = |text: &str| {
                repo.write("f.txt", text);
                if action == Unstage {
                    repo.git(&["add", "f.txt"]);
                }
            };
            repo.commit("f.txt", of(old, first, false));
            write(&of(shown, first, true));
            let diff = repo.shown(action, "f.txt", "M");
            let picked = match old == shown {
                true => pick_hunk(action, "f.txt", "M", &diff, hunk),
                // Sections added in one block: the first `NEW` of it.
                false => pick_nth(action, "f.txt", "M", &diff, "+  NEW", 0),
            };
            let left = of(now, first, true);
            write(&left);
            let before = repo.state("f.txt");
            let why = ops::apply_picked_lines(repo.root(), &picked)
                .expect_err(&what)
                .to_string();
            assert!(why.contains("'f.txt' changed"), "{what}: {why}");
            assert_eq!(repo.state("f.txt"), before, "{what}");
        }
    }
}

/// A file that grows at its end while a line above is discarded: nothing moved, and it is the one shown.
#[test]
fn changes_discard_lines__a_file_that_grew_below_keeps_the_place() {
    let repo = Repo::new("grew_below");
    let lines: String = (0..40).map(|at| format!("line {at}\n")).collect();
    repo.commit("f.txt", &lines);
    let changed = lines.replace("line 5\n", "line 5\nNEW\n");
    repo.write("f.txt", format!("{changed}more\n"));
    let shown = repo.shown(Discard, "f.txt", "M");
    repo.write("f.txt", format!("{changed}more\nand more\n"));
    let picked = pick_hunk(Discard, "f.txt", "M", &shown, 0);
    ops::apply_picked_lines(repo.root(), &picked).unwrap();
    assert_eq!(
        repo.file("f.txt"),
        format!("{lines}more\nand more\n").as_bytes()
    );
}

/// Two quick clicks on two blocks close to each other: with the first gone the second is one with what is
/// left of it, and only the diff read again says where its lines go.
#[test]
fn changes_discard_lines__a_block_that_joined_another_is_refused() {
    let old = "line 5\nline 6 }\n}\ndelta\nline 9\nend\n";
    let new = "line 5\n  line 6 }\n}\ndelta changed\n  line 9\n}\nend\n";
    let repo = Repo::new("joined");
    repo.commit("f.txt", old);
    repo.write("f.txt", new);
    let shown = repo.shown(Discard, "f.txt", "M");
    let first = pick(Discard, "f.txt", "M", &shown, &["-line 6 }", "+  line 6 }"]);
    let second = pick(Discard, "f.txt", "M", &shown, &["-delta"]);
    ops::apply_picked_lines(repo.root(), &first).unwrap();
    let left = repo.file("f.txt");
    let why = ops::apply_picked_lines(repo.root(), &second)
        .unwrap_err()
        .to_string();
    assert!(
        why.starts_with("Nothing was discarded: 'f.txt' changed"),
        "{why}"
    );
    assert_eq!(repo.file("f.txt"), left);
}

/// A new file staged since from the same row: its lines are staged, not new any more, and a discard of
/// them deleted the file.
#[test]
fn changes_discard_lines__a_new_file_staged_since_is_not_deleted() {
    for format in ["sha1", "sha256"] {
        a_new_file_staged_since_is_not_deleted(format);
    }
}

fn a_new_file_staged_since_is_not_deleted(format: &str) {
    let repo = Repo::new(&format!("staged_since_{format}"));
    // gitoxide does not read SHA-256: git does.
    std::fs::remove_dir_all(repo.0.join(".git")).unwrap();
    repo.git(&[
        "init",
        "-q",
        "-b",
        "main",
        &format!("--object-format={format}"),
    ]);
    repo.git(&["config", "core.autocrlf", "false"]);
    repo.commit("a.txt", "a\n");
    repo.write("new.txt", "one\ntwo\n");
    let shown = repo.shown(Stage, "new.txt", "?");
    let click = |action: LineAction| {
        let picked = pick_hunk(action, "new.txt", "?", &shown, 0);
        ops::apply_picked_lines(repo.root(), &picked)
    };
    click(Stage).unwrap();
    for again in [Discard, Stage] {
        let why = click(again).unwrap_err().to_string();
        assert!(
            why.contains("'new.txt' changed since its changes were read"),
            "{why}"
        );
        assert_eq!(repo.file("new.txt"), b"one\ntwo\n");
        assert_eq!(repo.index("new.txt").1, b"one\ntwo\n");
    }
}

/// `diff.renames=copies`: a copy is listed with the file it is of, which changed too. Its diff is its own.
#[test]
fn changes_stage_lines__the_lines_of_a_copy_are_its_own() {
    let text: String = (0..20).map(|n| format!("line {n}\n")).collect();
    let repo = Repo::new("copies");
    repo.commit("a.txt", &text);
    repo.git(&["config", "diff.renames", "copies"]);
    repo.write("a.txt", format!("{text}of a\n"));
    repo.write("b.txt", text.replace("line 3\n", "line 3\nmore\n"));
    repo.git(&["add", "-A"]);
    let listed = repo.git(&["diff", "--cached", "--name-status"]);
    assert!(
        String::from_utf8_lossy(&listed).contains("\ta.txt\tb.txt"),
        "a copy"
    );
    let file = FileChange {
        status: "C".into(),
        path: "b.txt".into(),
        old_path: Some("a.txt".into()),
    };
    let shown = ops::read_shown_diff(repo.root(), &DiffSource::Staged, &file, None).unwrap();
    assert_eq!(shown.lines_off, None);
    assert!(
        shown.text.contains("+more") && !shown.text.contains("+of a"),
        "{}",
        shown.text
    );
    let hunk = PickedLines::of_hunk(Unstage, &file, bytes_of(&shown), 0).unwrap();
    ops::apply_picked_lines(repo.root(), &hunk).unwrap();
    assert_eq!(repo.index("b.txt").1, text.as_bytes());
    assert_eq!(repo.index("a.txt").1, format!("{text}of a\n").as_bytes());
}

/// What is not refused: a click on another hunk before the diff is read again, for each action and from
/// the last hunk too; a file saved as it was; another file changed.
#[test]
fn changes_stage_lines__two_quick_clicks_both_work() {
    let base: String = (0..60).map(|n| format!("{n}\n")).collect();
    let edited = base
        .replace("\n5\n", "\n5\nafter 5\nand more\n")
        .replace("\n30\n", "\n")
        .replace("\n50\n", "\nfifty\n");
    let only = |hunk: usize| match hunk {
        0 => base.replace("\n5\n", "\n5\nafter 5\nand more\n"),
        1 => base.replace("\n30\n", "\n"),
        _ => base.replace("\n50\n", "\nfifty\n"),
    };
    for (first, second, left) in [(0, 1, 2), (2, 0, 1), (1, 2, 0)] {
        let repo = Repo::new(&format!("clicks_{first}"));
        repo.commit("f.txt", &base);
        repo.write("f.txt", &edited);
        let click = |action: LineAction| {
            let shown = repo.shown(action, "f.txt", "M");
            for hunk in [first, second] {
                // As an editor saves it, and with another file written.
                repo.write("f.txt", repo.file("f.txt"));
                repo.write("other.txt", format!("{hunk}\n"));
                let picked = pick_hunk(action, "f.txt", "M", &shown, hunk);
                ops::apply_picked_lines(repo.root(), &picked)
                    .unwrap_or_else(|e| panic!("{action:?} {first} {second}: {e}"));
            }
        };
        click(Stage);
        repo.git(&["add", "f.txt"]);
        click(Unstage);
        assert_eq!(
            repo.index("f.txt").1,
            only(left).as_bytes(),
            "unstage {first} {second}"
        );
        repo.git(&["reset", "-q"]);
        click(Discard);
        assert_eq!(
            repo.file("f.txt"),
            only(left).as_bytes(),
            "discard {first} {second}"
        );
    }
}

/// Nor a whole file shown, whatever its context.
#[test]
fn changes_stage_lines__the_lines_are_found_in_a_diff_of_the_whole_file() {
    let base: String = (0..60).map(|n| format!("{n}\n")).collect();
    let edited = base
        .replace("\n5\n", "\nfive\n")
        .replace("\n50\n", "\nfifty\n");
    let repo = Repo::new("whole_file");
    repo.commit("f.txt", &base);
    repo.write("f.txt", &edited);
    let mut shown = repo.shown(Stage, "f.txt", "M");
    shown.text = String::from_utf8(repo.git(&["diff", "-U1000", "--", "f.txt"])).unwrap();
    assert_eq!(shown.text.matches("@@ -").count(), 1);
    let picked = pick(Stage, "f.txt", "M", &shown, &["-50", "+fifty"]);
    ops::apply_picked_lines(repo.root(), &picked).unwrap();
    assert_eq!(
        repo.index("f.txt").1,
        base.replace("\n50\n", "\nfifty\n").as_bytes()
    );
}

/// A link leads to one place: half of its change would make one that leads to both names. And a file
/// that became a link is two changes for git.
#[cfg(unix)]
#[test]
fn changes_stage_lines__a_link_changes_whole() {
    use std::os::unix::fs::symlink;
    let repo = Repo::new("links");
    let link = |to: &str, name: &str| {
        let _ = std::fs::remove_file(repo.0.join(name));
        symlink(to, repo.0.join(name)).unwrap();
    };
    link("old target", "link");
    repo.commit("f.txt", "text\n");
    link("new target", "link");
    let before = repo.git(&["ls-files", "-s"]);
    let why = repo
        .lines(Stage, "link", "M", &["+new target"])
        .unwrap_err()
        .to_string();
    assert!(
        why.starts_with("Nothing was staged: 'link' is a symbolic link"),
        "{why}"
    );
    assert_eq!(repo.git(&["ls-files", "-s"]), before);
    repo.hunk(Stage, "link", "M", 0).unwrap();
    assert_eq!(
        repo.index("link"),
        ("120000".into(), b"new target".to_vec())
    );

    link("elsewhere", "f.txt");
    let shown = repo.shown(Stage, "f.txt", "T");
    assert_eq!(
        shown.lines_off,
        Some(ops::LINES_OF_TWO_KINDS),
        "{}",
        shown.text
    );
}

/// The permission changed with the content is not one of the lines: it stays to be staged with the file.
#[cfg(unix)]
#[test]
fn changes_stage_lines__a_changed_permission_is_left_alone() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new("mode_too");
    repo.commit("run.sh", "one\ntwo\n");
    repo.write("run.sh", "one\nTWO\n");
    let full = repo.0.join("run.sh");
    let mode = || std::fs::metadata(&full).unwrap().permissions().mode() & 0o777;
    std::fs::set_permissions(&full, std::fs::Permissions::from_mode(0o755)).unwrap();
    repo.hunk(Stage, "run.sh", "M", 0).unwrap();
    assert_eq!(
        repo.index("run.sh"),
        ("100644".into(), b"one\nTWO\n".to_vec())
    );
    repo.git(&["reset", "-q"]);
    repo.hunk(Discard, "run.sh", "M", 0).unwrap();
    assert_eq!(
        (repo.file("run.sh"), mode()),
        (b"one\ntwo\n".to_vec(), 0o755)
    );
}

/// ALTRUI-11: a line added above two changed ones. Side by side each changed line is beside the one it
/// was; the lines were paired by their number, and the one staged went below the next.
#[test]
fn changes_stage_lines__a_line_goes_in_the_row_it_is_seen_in() {
    let old = "fn one() {}\nfn two() {}\n";
    let new = "// a comment, long enough\nfn one(a: u8) {}\nfn two(b: u8) {}\n";
    let row = ["-fn one() {}", "+fn one(a: u8) {}"];
    let repo = Repo::new("rows");
    repo.commit("f.txt", old);
    repo.write("f.txt", new);
    repo.lines(Stage, "f.txt", "M", &row).unwrap();
    let staged = b"fn one(a: u8) {}\nfn two() {}\n";
    assert_eq!(
        repo.index("f.txt").1,
        staged,
        "paired by what they look like"
    );
    repo.git(&["reset", "-q"]);
    repo.lines(Discard, "f.txt", "M", &row).unwrap();
    let left = b"// a comment, long enough\nfn one() {}\nfn two(b: u8) {}\n";
    assert_eq!(repo.file("f.txt"), left);

    // The rows of the view, when it says them: here in order, as for a block too long to compare.
    // 0 `-one`, 1 `-two`, 2 `+comment`, 3 `+one`, 4 `+two`.
    repo.write("f.txt", new);
    let shown = repo.shown(Stage, "f.txt", "M");
    let rows = [0, 2, 1, 3, 4].map(Some);
    let picked = pick(Stage, "f.txt", "M", &shown, &["+fn one(a: u8) {}"]);
    let picked = picked.shown_side_by_side(vec![(0, rows.to_vec())]);
    ops::apply_picked_lines(repo.root(), &picked).unwrap();
    let staged = b"fn one() {}\nfn two() {}\nfn one(a: u8) {}\n";
    assert_eq!(repo.index("f.txt").1, staged);
}

/// A change of whitespace hidden keeps its row: what is staged below it does not land above.
#[test]
fn changes_stage_lines__a_hidden_change_keeps_its_row() {
    let repo = Repo::new("hidden_rows");
    repo.commit("f.txt", "first\nsecond\nthird\n");
    repo.write("f.txt", "  first\nchanged\n  third\n");
    let shown = repo.shown(Stage, "f.txt", "M");
    // 0-2 removed, 3-5 added; on screen ` first`, `-second | +changed`, ` third`.
    let picked = pick(Stage, "f.txt", "M", &shown, &["-second", "+changed"]);
    let picked = picked.shown_side_by_side(vec![(0, vec![None, Some(1), Some(4), None])]);
    ops::apply_picked_lines(repo.root(), &picked).unwrap();
    assert_eq!(repo.index("f.txt").1, b"first\nchanged\nthird\n");
}

/// STASHAPPLY-5.
#[test]
fn stash_apply_file__the_settings_of_git_apply_change_no_line() {
    let repo = Repo::new("stash_settings");
    repo.commit("f.txt", "one\ntwo\n");
    repo.write("f.txt", "one\n  tail  \ntwo\n");
    repo.git(&["stash", "-q"]);
    repo.git(&["config", "apply.whitespace", "fix"]);
    let stash = String::from_utf8(repo.git(&["rev-parse", "stash@{0}"])).unwrap();
    let file = change("f.txt", "M");
    ops::stash_apply_file(repo.root(), stash.trim(), &file, false).unwrap();
    assert_eq!(repo.file("f.txt"), b"one\n  tail  \ntwo\n");
}
