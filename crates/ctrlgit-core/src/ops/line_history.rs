//! The history of some lines of a file (`git log -L`), as GitLens, Sublime Merge and SmartGit
//! show it: the commits that changed those lines, each with the diff of just those lines.

use super::*;

/// A commit that changed the lines, and what it did to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineHistoryEntry {
    /// The commit, and the file as it was named in it (`path`; `old_path` before a rename).
    pub entry: FileHistoryEntry,
    /// The diff of the lines in this commit, as `git log -L` writes it: a file's header, then
    /// the hunks of those lines only.
    pub diff: String,
}

/// Separates the commits of the output (`%x1e`, before each header).
const RECORD: u8 = 0x1e;

/// The commits seen from `rev` that changed lines `start` to `end` (1-based, inclusive) of
/// `path` as `rev` has it, newest first, following the lines across moves and renames
/// (`git log -L<start>,<end>:<path>`), handed to `on_entries` as git finds them. `cancel` ends
/// the walk.
pub fn read_line_history(
    root: &str,
    rev: &str,
    path: &str,
    start: u32,
    end: u32,
    cancel: &AtomicBool,
    on_entries: &mut dyn FnMut(Vec<LineHistoryEntry>),
) -> AppResult<()> {
    not_an_option(rev, "revision")?;
    if start == 0 || end < start {
        return Err(AppError::General(format!(
            "Lines {start} to {end} are not a range of the file"
        )));
    }
    let range = format!("-L{start},{end}:{path}");
    let mut parser = LineHistoryParser::default();
    git_exec_stream(
        root,
        &[
            // The paths of the diffs as they are, not quoted ("café.txt" would come out as
            // "caf\303\251.txt"): on the command line, not in `GIT_CONFIG_*`, which would replace
            // the credential helper CtrlGit gives git there (a partial clone fetches contents).
            "-c",
            "core.quotePath=false",
            "log",
            &range,
            "--no-color",
            "--no-ext-diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--format=%x1e%H%x00%P%x00%an%x00%ae%x00%at%x00%s",
            rev,
        ],
        &[],
        cancel,
        &mut |bytes| {
            let entries = parser.feed(bytes);
            if !entries.is_empty() {
                on_entries(entries);
            }
        },
    )?;
    let last = parser.finish();
    if !last.is_empty() && !cancel.load(Ordering::Relaxed) {
        on_entries(last);
    }
    Ok(())
}

/// [`read_line_history`], all of it at once.
pub fn line_history(
    root: &str,
    rev: &str,
    path: &str,
    start: u32,
    end: u32,
) -> AppResult<Vec<LineHistoryEntry>> {
    let mut all = Vec::new();
    read_line_history(
        root,
        rev,
        path,
        start,
        end,
        &AtomicBool::new(false),
        &mut |entries| all.extend(entries),
    )?;
    Ok(all)
}

/// Reads `git log -L` output as it comes: a record per commit, each one complete once the next
/// one starts (or the output ends).
#[derive(Default)]
pub struct LineHistoryParser {
    pending: Vec<u8>,
}

impl LineHistoryParser {
    /// The commits whose record ended in `bytes` or before.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<LineHistoryEntry> {
        self.pending.extend_from_slice(bytes);
        // Every record but the last one is complete.
        let Some(last) = self.pending.iter().rposition(|&b| b == RECORD) else {
            return Vec::new();
        };
        let rest = self.pending.split_off(last);
        let complete = std::mem::replace(&mut self.pending, rest);
        complete
            .split(|&b| b == RECORD)
            .filter_map(parse_record)
            .collect()
    }

    /// The last commit, at the end of the output.
    pub fn finish(&mut self) -> Vec<LineHistoryEntry> {
        let rest = std::mem::take(&mut self.pending);
        rest.split(|&b| b == RECORD)
            .filter_map(parse_record)
            .collect()
    }
}

fn parse_record(record: &[u8]) -> Option<LineHistoryEntry> {
    let record = String::from_utf8_lossy(record);
    let (header, diff) = record.split_once('\n').unwrap_or((&record, ""));
    let fields: Vec<&str> = header.splitn(6, '\0').collect();
    let [hash, parents, author, email, date, subject] = fields[..] else {
        return None;
    };
    let diff = diff.trim_start_matches('\n').trim_end_matches('\n');
    let (status, path, old_path) = diff_paths(diff);
    Some(LineHistoryEntry {
        entry: FileHistoryEntry {
            hash: hash.to_string(),
            parents: parents.split_whitespace().map(str::to_string).collect(),
            author: author.to_string(),
            email: email.to_string(),
            date: date.parse().unwrap_or(0),
            subject: subject.to_string(),
            status,
            path,
            old_path,
        },
        diff: if diff.is_empty() {
            String::new()
        } else {
            format!("{diff}\n")
        },
    })
}

/// What a commit's diff says it did to the file (`A` added, `R` renamed, else `M`), the file's
/// path in the commit and, after a rename, before it: from the `---` / `+++` lines.
/// A path of a `---` / `+++` line as the file is named: git ends the line with a tab when the
/// name has a space, and quotes a name with a `"`, a `\` or a control character
/// (`"a/q\"x.txt"`), even with `core.quotePath=false`.
fn diff_path(path: &str, prefix: &str) -> String {
    let path = path.trim_end_matches('\t');
    let path = if path.starts_with('"') {
        super::sparse::c_unquoted(path)
    } else {
        path.to_string()
    };
    path.strip_prefix(prefix)
        .map(str::to_string)
        .unwrap_or(path)
}

fn diff_paths(diff: &str) -> (String, String, Option<String>) {
    let mut old = None;
    let mut new = None;
    for line in diff.lines().take_while(|l| !l.starts_with("@@")) {
        if let Some(path) = line.strip_prefix("--- ") {
            old = Some(diff_path(path, "a/"));
        } else if let Some(path) = line.strip_prefix("+++ ") {
            new = Some(diff_path(path, "b/"));
        }
    }
    let old = old.filter(|p| p != "/dev/null");
    match (old, new) {
        (None, Some(new)) => ("A".to_string(), new, None),
        (Some(old), Some(new)) if old != new => ("R".to_string(), new, Some(old)),
        (_, Some(new)) => ("M".to_string(), new, None),
        (Some(old), None) => ("M".to_string(), old, None),
        (None, None) => ("M".to_string(), String::new(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = "\x1eccc\0bbb\0Ann\0ann@example.invalid\x001700000300\0rename and change\n\n\
diff --git a/old.rs b/new.rs\n--- a/old.rs\n+++ b/new.rs\n@@ -2,2 +2,2 @@\n-a\n+A\n b\n\
\x1ebbb\0aaa\0Bob\0bob@example.invalid\x001700000200\0change\n\n\
diff --git a/old.rs b/old.rs\n--- a/old.rs\n+++ b/old.rs\n@@ -2,2 +2,2 @@\n-x\n+a\n b\n\
\x1eaaa\0\0Bob\0bob@example.invalid\x001700000100\0add\n\n\
diff --git a/old.rs b/old.rs\nnew file mode 100644\n--- /dev/null\n+++ b/old.rs\n@@ -0,0 +2,2 @@\n+x\n+b\n";

    #[test]
    fn commits_are_read_across_the_pieces_git_writes_them_in() {
        let mut parser = LineHistoryParser::default();
        let mut entries = Vec::new();
        for piece in OUTPUT.as_bytes().chunks(5) {
            entries.extend(parser.feed(piece));
        }
        entries.extend(parser.finish());
        let summary: Vec<(&str, &str, &str, Option<&str>)> = entries
            .iter()
            .map(|e| {
                (
                    e.entry.hash.as_str(),
                    e.entry.status.as_str(),
                    e.entry.path.as_str(),
                    e.entry.old_path.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("ccc", "R", "new.rs", Some("old.rs")),
                ("bbb", "M", "old.rs", None),
                ("aaa", "A", "old.rs", None),
            ]
        );
        assert_eq!(entries[1].entry.parents, vec!["aaa".to_string()]);
        assert_eq!(entries[1].entry.date, 1_700_000_200);
        assert!(
            entries[0]
                .diff
                .starts_with("diff --git a/old.rs b/new.rs\n")
        );
        assert!(entries[2].diff.ends_with("+b\n"));
    }
}
