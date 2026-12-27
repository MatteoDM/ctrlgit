//! Lines and hunks of generated files, staged, unstaged and discarded by `ops::apply_picked_lines` and
//! compared with what the choice must give, worked out without a patch, and, when whole hunks are
//! picked, with `git add -p`, `git reset -p` and `git checkout -p`: bytes and permissions.
//!
//! A few cases run with the suite. More of them, or others:
//! `CTRLGIT_CASES=5000 CTRLGIT_SEED=7 cargo test -p ctrlgit-core --test lines_like_git -- --nocapture`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::inline_diff::inline_block_diff;
use ctrlgit_core::ops::{self, LineAction, PickedLines};
use ctrlgit_core::text_diff::hide_trim_whitespace_changes_mapped;
use ctrlgit_core::types::{DiffSource, FileChange};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;

type Picked = HashSet<(usize, usize)>;

// ---- a diff read by the test, not by the code it checks

#[derive(Clone, Debug, PartialEq)]
struct Line {
    kind: u8,
    text: Vec<u8>,
    ended: bool,
}

#[derive(Debug, PartialEq)]
struct Hunk {
    old: usize,
    new: usize,
    lines: Vec<Line>,
}

#[derive(Default, Debug)]
struct Diff {
    created: bool,
    deleted: bool,
    hunks: Vec<Hunk>,
}

fn read(diff: &[u8]) -> Diff {
    let mut read = Diff::default();
    let (mut old_left, mut new_left) = (0, 0);
    for line in diff
        .strip_suffix(b"\n")
        .unwrap_or(diff)
        .split(|b| *b == b'\n')
    {
        if line.starts_with(b"\\") {
            read.hunks
                .last_mut()
                .unwrap()
                .lines
                .last_mut()
                .unwrap()
                .ended = false;
        } else if (old_left, new_left) != (0, 0) {
            let kind = match line.first() {
                Some(kind @ (b'+' | b'-')) => *kind,
                _ => b' ',
            };
            old_left -= usize::from(kind != b'+');
            new_left -= usize::from(kind != b'-');
            let marked = kind != b' ' || line.first() == Some(&b' ');
            read.hunks.last_mut().unwrap().lines.push(Line {
                kind,
                text: line[usize::from(marked)..].to_vec(),
                ended: true,
            });
        } else if let Some(sides) = line.strip_prefix(b"@@ -") {
            let sides = String::from_utf8_lossy(sides).into_owned();
            let mut sides = sides.split(' ').map(|side| {
                let side = side.trim_start_matches('+');
                let (at, count) = side.split_once(',').unwrap_or((side, "1"));
                let (at, count): (usize, usize) = (at.parse().unwrap(), count.parse().unwrap());
                (at + usize::from(count == 0), count)
            });
            let (old, new) = (sides.next().unwrap(), sides.next().unwrap());
            (old_left, new_left) = (old.1, new.1);
            read.hunks.push(Hunk {
                old: old.0,
                new: new.0,
                lines: Vec::new(),
            });
        } else {
            read.created |= line.starts_with(b"new file mode");
            read.deleted |= line.starts_with(b"deleted file mode");
        }
    }
    read
}

/// The lines of a hunk in the order of its rows: each removed line before the added one that looks like
/// it, or, with `dice`, the rows of a view that pairs them otherwise.
fn in_rows(lines: &[Line], mut dice: Option<&mut Dice>) -> Vec<usize> {
    let mut rows = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let end_of = |from: usize, kind: u8| {
            (from..lines.len())
                .find(|at| lines[*at].kind != kind)
                .unwrap_or(lines.len())
        };
        let added = end_of(at, b'-');
        let end = end_of(added, b'+');
        if end == at {
            rows.push(at);
            at += 1;
            continue;
        }
        let text = |range: std::ops::Range<usize>| -> Vec<String> {
            let lines = lines[range].iter();
            lines
                .map(|line| String::from_utf8_lossy(&line.text).into_owned())
                .collect()
        };
        let (old, new) = (text(at..added), text(added..end));
        let old: Vec<&str> = old.iter().map(String::as_str).collect();
        let new: Vec<&str> = new.iter().map(String::as_str).collect();
        let groups = match dice.as_mut() {
            Some(dice) => vec![
                (dice.below(old.len() + 1), dice.below(new.len() + 1)),
                (old.len(), new.len()),
            ],
            None => inline_block_diff(&old, &new, false).alignment,
        };
        let mut from = (0, 0);
        for to in groups {
            for row in 0..(to.0 - from.0).max(to.1 - from.1) {
                rows.extend(Some(at + from.0 + row).filter(|line| *line < at + to.0));
                rows.extend(Some(added + from.1 + row).filter(|line| *line < added + to.1));
            }
            from = to;
        }
        at = end;
    }
    rows
}

/// `text` cut after each line break.
fn split(text: &[u8]) -> Vec<Vec<u8>> {
    text.split_inclusive(|b| *b == b'\n')
        .map(<[u8]>::to_vec)
        .collect()
}

/// `line` without its line break, `\r\n` too.
fn body(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// What the choice must give: `from` (the index, or for a discard the file as git stores it) with the
/// lines picked changed.
fn expected(
    from: &[u8],
    diff: &Diff,
    rows: &[Vec<usize>],
    picked: &Picked,
    action: LineAction,
) -> Vec<Vec<u8>> {
    let staging = action == LineAction::Stage;
    let there = if staging { b'-' } else { b'+' };
    let from = split(from);
    let (mut out, mut at) = (Vec::new(), 0);
    for (number, hunk) in diff.hunks.iter().enumerate() {
        let start = if staging { hunk.old } else { hunk.new } - 1;
        out.extend_from_slice(&from[at..start]);
        at = start;
        for &line in &rows[number] {
            let picked = picked.contains(&(number, line));
            let line = &hunk.lines[line];
            if line.kind == b' ' || line.kind == there {
                if line.kind == b' ' || !picked {
                    out.push(from[at].clone());
                }
                at += 1;
            } else if picked {
                let mut text = line.text.clone();
                text.extend(line.ended.then_some(b'\n'));
                out.push(text);
            }
        }
    }
    out.extend_from_slice(&from[at..]);
    out
}

/// Whether `got` is `want`: a last line with no line break that is not the last any more has one.
/// `converted`: git writes the line breaks of the file as its settings say. `between`: the lines after the
/// first of two clicks: one that was not the last then, and is again, keeps the line break it took.
fn is_as_wanted(
    want: &[Vec<u8>],
    got: &[Vec<u8>],
    converted: bool,
    between: Option<&[Vec<u8>]>,
) -> bool {
    let lines = got.len();
    let took_one = |line: &[u8]| {
        let above = between.and_then(|lines| lines.split_last());
        above.is_some_and(|(_, above)| above.iter().any(|other| body(other) == body(line)))
    };
    want.len() == lines
        && want.iter().zip(got).enumerate().all(|(at, (want, got))| {
            let ended = |line: &[u8]| line.ends_with(b"\n");
            want == got
                || body(want) == body(got)
                    && match ended(want) {
                        true => converted && ended(got),
                        false => (at + 1 < lines) == ended(got) || took_one(want),
                    }
        })
}

// ---- generated files

struct Dice(u64);

impl Dice {
    fn of(seed: u64, case: u64) -> Self {
        let mut dice = Self((seed * 1_000_003 + case).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..5 {
            dice.next();
        }
        dice
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    /// Lines, many of them equal and some like the headers of a diff. `breaks`: 1 for `\r\n`, 2 for
    /// both kinds.
    fn text(&mut self, breaks: usize) -> Vec<Vec<u8>> {
        const LINES: &[&[u8]] = &[
            b"alpha",
            b"beta",
            b"",
            b"{",
            b"}",
            b"  x",
            b"tail  ",
            b"-- a",
            b"++ b",
            b"\t",
            b"@@ -1 +1 @@",
            b"diff --git a/x b/x",
            b"\\ No newline",
            b"perch\xe9",
            b"\xff\xfe",
            b"\xef\xbf\xbd",
            "n\u{e9}".as_bytes(),
        ];
        let count = self.one(&[0usize, 1, 2, 5, 20, 60]);
        (0..count)
            .map(|_| {
                let mut line = self.one(LINES).to_vec();
                line.extend((breaks == 1 || breaks == 2 && self.chance(50)).then_some(b'\r'));
                line
            })
            .collect()
    }

    fn edited(&mut self, text: &[Vec<u8>], breaks: usize) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for line in text {
            match self.below(12) {
                0 => {}
                1 => {
                    out.push(line.clone());
                    out.extend(self.text(breaks).into_iter().take(3));
                }
                2 => out.push([b"!", &line[..]].concat()),
                3 => out.push([b" ", &line[..]].concat()),
                _ => out.push(line.clone()),
            }
        }
        if text.is_empty() || self.chance(15) {
            out.extend(self.text(breaks));
        }
        out
    }

    fn joined(&mut self, lines: &[Vec<u8>]) -> Vec<u8> {
        let mut text = lines.join(&b'\n');
        text.extend((!lines.is_empty() && !self.chance(35)).then_some(b'\n'));
        text
    }
}

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

impl Repo {
    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn run(&self, args: &[&str], input: &str) -> std::process::Output {
        use std::io::Write;
        let mut git = common::git()
            .current_dir(&self.0)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run git");
        // git may end before it reads it all.
        let _ = git.stdin.take().unwrap().write_all(input.as_bytes());
        git.wait_with_output().expect("run git")
    }

    fn git(&self, args: &[&str]) -> Vec<u8> {
        let out = self.run(args, "");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        out.stdout
    }

    fn index(&self, path: &str) -> Option<(String, Vec<u8>)> {
        let listed = self.git(&["ls-files", "-s", "--", &literal(path)]);
        let listed = String::from_utf8(listed).unwrap();
        let (mode, rest) = listed.split_once(' ')?;
        let id = rest.split(' ').next().unwrap();
        Some((mode.to_string(), self.git(&["cat-file", "blob", id])))
    }

    /// The file on disk as git stores it.
    fn stored(&self, path: &str) -> Vec<u8> {
        let full = self.0.join(path);
        if !full.exists() {
            return Vec::new();
        }
        let id = self.git(&[
            "hash-object",
            "-w",
            "--path",
            path,
            "--",
            full.to_str().unwrap(),
        ]);
        self.git(&["cat-file", "blob", String::from_utf8(id).unwrap().trim()])
    }
}

fn write(file: &Path, bytes: &[u8], script: bool) {
    std::fs::write(file, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if script { 0o755 } else { 0o644 };
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(not(unix))]
    let _ = script;
}

fn is_script(file: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(file).unwrap().permissions().mode() & 0o100 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        false
    }
}

const SETTINGS: &[(&str, &[&str])] = &[
    ("core.autocrlf", &["false", "false", "true", "input"]),
    ("core.safecrlf", &["false"]),
    (
        "core.whitespace",
        &["", "trailing-space,space-before-tab,cr-at-eol,blank-at-eof"],
    ),
    ("apply.whitespace", &["", "fix", "error-all", "strip"]),
    ("apply.ignoreWhitespace", &["", "", "change"]),
    ("diff.noprefix", &["", "true"]),
    ("diff.context", &["", "0", "1"]),
    ("diff.algorithm", &["", "histogram", "patience"]),
    ("diff.suppressBlankEmpty", &["", "true"]),
    ("diff.interHunkContext", &["", "4"]),
    ("diff.renames", &["", "copies"]),
];

const ATTRIBUTES: &[&str] = &[
    "* text=auto\n",
    "* text eol=crlf\n",
    "* -text\n",
    "* diff=notes\n",
    "* filter=rot13\n",
    "* text working-tree-encoding=UTF-16LE\n",
];

const NAMES: &[&str] = &[
    "f.txt",
    "a dir/b c.txt",
    "backup 2026-12-24",
    "n\u{e9}.txt",
    "-dash",
    "[x].txt",
    " lead",
    #[cfg(unix)]
    "q\"uote.txt",
    #[cfg(unix)]
    "tab\there",
    #[cfg(unix)]
    "back\\slash",
    #[cfg(unix)]
    "[x]*.txt",
];

fn git_is_at_least(major: u32, minor: u32) -> bool {
    static VERSION: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
    let version = VERSION.get_or_init(|| {
        let said = common::git().arg("--version").output().expect("run git");
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        let mut numbers = said
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|number| number.parse().ok());
        (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0))
    });
    *version >= (major, minor)
}

/// The blocks pair otherwise once some of their lines are staged: the second click waits for the new diff.
const SAME_BLOCK: &str = "a second click on the same block, refused";
const REFUSED: &str = "refused, nothing changed";

/// One case: `Err` says what is wrong, `Ok` what it was (`None`: no line to pick).
fn case(seed: u64, case: u64) -> Result<Option<String>, String> {
    let mut dice = Dice::of(seed, case);
    let folder = format!("ctrlgit_like_git_{}_{seed}_{case}", std::process::id());
    let repo = Repo(std::env::temp_dir().join(folder));
    std::fs::create_dir_all(&repo.0).unwrap();
    repo.git(&["init", "-q", "-b", "main"]);
    let mut set = Vec::new();
    for (key, values) in SETTINGS {
        let value = dice.one(values);
        if !value.is_empty() {
            repo.git(&["config", key, value]);
            set.push(format!("{key}={value}"));
        }
    }
    let attributes = if dice.chance(35) {
        dice.one(ATTRIBUTES)
    } else {
        ""
    };
    if !attributes.is_empty() {
        std::fs::write(repo.0.join(".gitattributes"), attributes).unwrap();
        for side in ["clean", "smudge"] {
            let key = format!("filter.rot13.{side}");
            repo.git(&["config", &key, "tr A-Za-z N-ZA-Mn-za-m"]);
        }
    }
    let path = dice.one(NAMES);
    let shape = dice.one(&[
        "modified",
        "modified",
        "modified",
        "modified",
        "new",
        "untracked",
        "deleted",
        "renamed",
    ]);
    let action = match shape {
        "renamed" => LineAction::Unstage,
        "untracked" => dice.one(&[LineAction::Stage, LineAction::Discard]),
        _ => dice.one(&[LineAction::Stage, LineAction::Unstage, LineAction::Discard]),
    };
    let scripts = (cfg!(unix) && dice.chance(30), cfg!(unix) && dice.chance(30));

    let breaks = dice.below(4);
    let (old, encoded) = (dice.text(breaks), attributes.contains("UTF-16LE"));
    let new = dice.edited(&old, breaks);
    let on_disk = |text: Vec<u8>| match encoded {
        true => String::from_utf8_lossy(&text)
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect(),
        false => text,
    };
    let (old, new) = (on_disk(dice.joined(&old)), on_disk(dice.joined(&new)));
    let file = repo.0.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(repo.0.join("other"), "x\n").unwrap();
    let before = repo.0.join("name before");
    match shape {
        "new" | "untracked" => {}
        "renamed" => write(&before, &old, scripts.0),
        _ => write(&file, &old, scripts.0),
    }
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "base"]);
    match shape {
        "deleted" => std::fs::remove_file(&file).unwrap(),
        _ => write(&file, &new, scripts.1),
    }
    match shape {
        "renamed" => std::fs::remove_file(&before).unwrap(),
        "new" => drop(repo.git(&["add", "-N", "--", &literal(path)])),
        _ => {}
    }
    if action == LineAction::Unstage {
        repo.git(&["add", "-A"]);
    }

    // What the window shows, and git's own.
    let source = match action {
        LineAction::Unstage => DiffSource::Staged,
        _ => DiffSource::Unstaged,
    };
    let renamed = shape == "renamed" && {
        let named = repo.git(&["diff", "--cached", "-M", "--name-status"]);
        String::from_utf8_lossy(&named).contains("name before\t")
    };
    let change = FileChange {
        status: match shape {
            "untracked" => "?",
            "deleted" => "D",
            "modified" => "M",
            "renamed" if renamed => "R",
            _ => "A",
        }
        .to_string(),
        path: path.to_string(),
        old_path: renamed.then(|| "name before".to_string()),
    };
    let shown = ops::read_shown_diff(repo.root(), &source, &change, None)
        .map_err(|error| format!("no diff: {error}"))?;
    let bytes = match &shown.bytes {
        Some(bytes) => bytes.clone(),
        None => shown.text.as_bytes().into(),
    };
    let diff = read(&bytes);
    if diff.hunks.is_empty() {
        return Ok(None);
    }
    let mut args = vec![
        "diff",
        "-U5",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
    ];
    let paths = [literal("name before"), literal(path)];
    let null = ["--no-index", "--", "/dev/null", path];
    match (shape, renamed) {
        ("untracked", _) => args.extend(null),
        (_, true) => args.extend(["-M", "--cached", "--", &paths[0], &paths[1]]),
        _ => {
            args.extend((action == LineAction::Unstage).then_some("--cached"));
            args.extend(["--", &paths[1]]);
        }
    }
    let gits = read(&repo.run(&args, "").stdout);
    let what = format!("{action:?} {shape}");
    let told = |why: String| {
        format!(
            "case {case}: {what} {path:?} scripts={scripts:?} {attributes:?} {set:?}\n{why}\nDIFF\n{}",
            shown.text
        )
    };
    // gitoxide's histogram is not git's in a text full of equal lines: another diff, as good.
    let histogram = set.iter().any(|set| set == "diff.algorithm=histogram");
    let as_git = gits.hunks == diff.hunks;
    if !as_git && !histogram {
        return Err(told("git prints another diff".to_string()));
    }

    // Whole hunks, compared with git's own choice of them too, or lines; the lines as the view without
    // whitespace changes maps them, one time out of five.
    let whole = dice.chance(35);
    let (mut picked, mut answers) = (Picked::new(), String::new());
    let (hidden, map) = hide_trim_whitespace_changes_mapped(&shown.text);
    if !whole && dice.chance(20) {
        for (hunk, line) in map.iter().flatten().flatten() {
            let at = (*hunk as usize, *line as usize);
            if diff.hunks[at.0].lines[at.1].kind != b' ' && dice.chance(60) {
                picked.insert(at);
            }
        }
        if read(hidden.as_bytes()).hunks.is_empty() {
            return Ok(None);
        }
    } else {
        for (number, hunk) in diff.hunks.iter().enumerate() {
            let yes = dice.chance(50);
            answers.push_str(if yes { "y\n" } else { "n\n" });
            for (line, read) in hunk.lines.iter().enumerate() {
                if read.kind != b' ' && if whole { yes } else { dice.chance(40) } {
                    picked.insert((number, line));
                }
            }
        }
    }
    let side_by_side = dice.chance(50);
    let rows: Vec<Vec<usize>> = (diff.hunks.iter())
        .map(|hunk| in_rows(&hunk.lines, side_by_side.then_some(&mut dice)))
        .collect();
    // Two clicks one after the other on the diff shown once.
    let second_from = match dice.chance(30) {
        true => dice.below(diff.hunks.len() + 1),
        false => diff.hunks.len(),
    };
    // Or on two lines of one block of changes, where only the rows say which goes where.
    let same_block = side_by_side && !whole && dice.chance(30);
    // In order: a set gives its lines in another one each time.
    let mut in_order: Vec<(usize, usize)> = picked.iter().copied().collect();
    in_order.sort_unstable();
    let (first, second): (Picked, Picked) =
        in_order.iter().partition(|(hunk, _)| match same_block {
            true => dice.chance(50),
            false => *hunk < second_from,
        });
    let clicks: Vec<PickedLines> = [first, second]
        .iter()
        .filter_map(|lines| PickedLines::of_lines(action, &change, bytes.clone(), lines))
        .map(|picked| match side_by_side {
            true => {
                let rows = rows
                    .iter()
                    .map(|rows| rows.iter().copied().map(Some).collect());
                picked.shown_side_by_side(rows.enumerate().collect())
            }
            false => picked,
        })
        .collect();
    if clicks.is_empty() {
        return Ok(None);
    }

    let from = match action {
        LineAction::Discard => {
            // With `\r` in the index git compares the file as it is.
            let stored = repo.stored(path);
            let raw = std::fs::read(&file).unwrap_or_default();
            let is_side = |text: &[u8]| {
                let text = split(text);
                diff.hunks.iter().all(|hunk| {
                    let side = hunk.lines.iter().filter(|line| line.kind != b'-');
                    side.enumerate().all(|(at, line)| {
                        text.get(hunk.new - 1 + at).is_some_and(|there| {
                            there.strip_suffix(b"\n").unwrap_or(there) == line.text
                        })
                    })
                })
            };
            if is_side(&stored) { stored } else { raw }
        }
        _ => repo.index(path).map_or_else(Vec::new, |(_, text)| text),
    };
    let want = expected(&from, &diff, &rows, &picked, action);
    let twin = Repo(PathBuf::from(format!("{}_git", repo.0.display())));
    // `git add -p` has no untracked file, and takes a rename for a new file.
    // git 2.51 is the first whose `-p` counts `diff.context`.
    let recent = git_is_at_least(2, 51);
    let like_git =
        whole && as_git && recent && cfg!(unix) && !matches!(shape, "untracked" | "renamed");
    if like_git {
        let copied = std::process::Command::new("cp")
            .args(["-a", repo.root(), twin.root()])
            .status();
        assert!(copied.unwrap().success());
    }

    let state = || (repo.git(&["ls-files", "-s"]), std::fs::read(&file).ok());
    let now = || match action {
        LineAction::Discard if !file.exists() => None,
        LineAction::Discard if attributes.contains("rot13") || encoded => Some(repo.stored(path)),
        LineAction::Discard => Some(std::fs::read(&file).unwrap()),
        _ => repo.index(path).map(|(_, text)| text),
    };
    let mut between = None;
    for (number, click) in clicks.iter().enumerate() {
        if number > 0 {
            between = now().map(|text| split(&text));
        }
        let before = state();
        if let Err(error) = ops::apply_picked_lines(repo.root(), click) {
            let error = error.to_string();
            // In a text full of equal lines the first click may make git pair the others otherwise.
            if number == 1 && error.contains("changed since its changes were read") {
                let refused = if same_block { SAME_BLOCK } else { REFUSED };
                return match state() == before {
                    true => Ok(Some(refused.to_string())),
                    false => Err(told(format!("changed, and said: {error}"))),
                };
            }
            // Older versions of git do not take back every line they convert.
            let git_refuses = !recent && !attributes.is_empty() && action == LineAction::Discard;
            if git_refuses && error.contains("patch failed") && state() == before {
                return Ok(Some(REFUSED.to_string()));
            }
            return Err(told(format!("refused: {error}")));
        }
    }

    let every = |kind: u8| {
        diff.hunks.iter().enumerate().all(|(number, hunk)| {
            let mut lines = hunk.lines.iter().enumerate();
            lines.all(|(at, line)| line.kind != kind || picked.contains(&(number, at)))
        })
    };
    let gone = match action {
        LineAction::Stage => diff.deleted && every(b'-'),
        _ => diff.created && every(b'+'),
    };
    let got = now();
    let converted = action == LineAction::Discard
        && (attributes.starts_with("* text")
            || set.iter().any(|set| {
                set.starts_with("core.autocrlf=true") || set.starts_with("core.autocrlf=input")
            }));
    if got.is_none() != gone {
        return Err(told(format!(
            "there: {}, must be gone: {gone}",
            got.is_some()
        )));
    }
    let text = |lines: &[Vec<u8>]| -> Vec<String> {
        let shown = lines.iter().map(|line| line.escape_ascii().to_string());
        shown.collect()
    };
    let lines = split(got.as_deref().unwrap_or_default());
    if !is_as_wanted(&want, &lines, converted, between.as_deref()) {
        return Err(told(format!(
            "WANT {:?}\nGOT  {:?}",
            text(&want),
            text(&lines)
        )));
    }
    // The permission is the one of the version changed, and of the only one there is.
    let script = match (action, shape) {
        (LineAction::Stage, "modified") | (_, "deleted") => scripts.0,
        _ => scripts.1,
    };
    let is = match action {
        LineAction::Discard => file.exists().then(|| is_script(&file)),
        _ => repo.index(path).map(|(mode, _)| mode == "100755"),
    };
    if is.is_some_and(|is| is != script) {
        return Err(told(format!("a script: {is:?}, must be: {script}")));
    }

    if like_git {
        let verb: &[&str] = match action {
            LineAction::Stage => &["add", "-p"],
            LineAction::Unstage => &["reset", "-q", "-p"],
            LineAction::Discard => &["checkout", "-p"],
        };
        let mut args = Vec::new();
        for same in [
            "diff.context=5",
            "apply.whitespace=nowarn",
            "apply.ignoreWhitespace=no",
            "diff.noprefix=false",
        ] {
            args.extend(["-c", same]);
        }
        let pathspec = literal(path);
        args.extend(verb);
        args.extend(["--", &pathspec]);
        // git asks about the permission first.
        let mode = shape == "modified" && scripts.0 != scripts.1;
        let said = twin.run(
            &args,
            &format!("{}{answers}", if mode { "n\n" } else { "" }),
        );
        let (ours, gits) = match action {
            LineAction::Discard => {
                let read = |repo: &Repo| std::fs::read(repo.0.join(path)).ok();
                (
                    read(&repo).map(|text| (String::new(), text)),
                    read(&twin).map(|text| (String::new(), text)),
                )
            }
            _ => (repo.index(path), twin.index(path)),
        };
        if ours != gits {
            return Err(told(format!(
                "git {verb:?} gives {gits:?}, not {ours:?}: {said:?}"
            )));
        }
    }
    Ok(Some(format!(
        "{what}{}",
        if like_git { ", like git -p" } else { "" }
    )))
}

#[test]
fn changes_stage_lines__generated_choices_give_what_git_gives() {
    let number = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let cases = number("CTRLGIT_CASES").unwrap_or(if cfg!(windows) { 40 } else { 300 });
    let seed = number("CTRLGIT_SEED").unwrap_or(1);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(8) as u64);
    let results: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads)
            .map(|thread| {
                let mine = (0..cases).skip(thread as usize).step_by(threads as usize);
                scope.spawn(move || mine.map(|at| case(seed, at)).collect::<Vec<_>>())
            })
            .collect();
        let done = running.into_iter();
        done.flat_map(|thread| thread.join().unwrap()).collect()
    });
    let mut done: BTreeMap<String, usize> = BTreeMap::new();
    let mut wrong = Vec::new();
    for result in results {
        match result {
            Ok(None) => {}
            Ok(Some(what)) => *done.entry(what).or_default() += 1,
            Err(why) => wrong.push(why),
        }
    }
    let compared: usize = done.values().sum();
    eprintln!(
        "{compared} choices as they must be, {} not\n{done:#?}",
        wrong.len()
    );
    wrong.sort_by_key(String::len);
    if std::env::var("CTRLGIT_ALL").is_ok() {
        for why in &wrong {
            let mut lines = why.lines();
            eprintln!(
                "WRONG {} :: {}",
                lines.next().unwrap(),
                lines.next().unwrap()
            );
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n\n{}",
        wrong.len(),
        wrong
            .iter()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n\n")
    );
    assert!(
        compared as u64 >= cases / 3,
        "too few of {cases}: {compared}"
    );
}
