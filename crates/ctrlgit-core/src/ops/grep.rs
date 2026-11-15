//! Searching the files of a commit (`git grep` at a revision), as Sublime Merge and lazygit do.

use super::*;

/// How [`grep_at_revision`] reads its query.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GrepOptions {
    /// Upper and lower case differ (without it, `-i`).
    pub match_case: bool,
    /// Only whole words match (`-w`).
    pub whole_word: bool,
    /// The query is an extended regular expression (`-E`); without it, text (`-F`).
    pub regex: bool,
}

/// A line of a file of the commit that matches, as `git grep -n --column` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrepHit {
    /// The file, from the root of the repository.
    pub path: String,
    /// 1-based.
    pub line: u32,
    /// 1-based byte column of the first match on the line.
    pub column: u32,
    /// The line, without its end (`\r` included); invalid UTF-8 replaced.
    pub text: String,
}

/// What [`grep_at_revision`] found besides its hits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GrepEnd {
    /// It stopped at the limit: there are more matches.
    pub truncated: bool,
}

/// The lines of the files of `commit` (a full commit id: resolve a name first with
/// [`resolve_commit`]) that match `query`: `git grep -I -n --column -z` with the options, binary
/// files left out, every file of the commit's tree whatever the sparse checkout. Hits are handed
/// to `on_hits` as git finds them; after `limit` of them git is stopped (and `cancel` set), and
/// the end says so. Setting `cancel` stops it early, without an error. No match is not an error.
pub fn grep_at_revision(
    root: &str,
    commit: &str,
    query: &str,
    options: GrepOptions,
    limit: usize,
    cancel: &AtomicBool,
    on_hits: &mut dyn FnMut(Vec<GrepHit>),
) -> AppResult<GrepEnd> {
    not_an_option(commit, "revision")?;
    if query.is_empty() {
        return Ok(GrepEnd::default());
    }
    let mut args = vec!["grep", "-I", "-n", "--column", "-z", "--no-color"];
    if !options.match_case {
        args.push("-i");
    }
    if options.whole_word {
        args.push("-w");
    }
    args.push(if options.regex { "-E" } else { "-F" });
    // `-e`: a query that starts with `-` is still the query.
    args.extend(["-e", query, commit, "--"]);
    let mut parser = GrepParser::new(commit);
    let mut found = 0usize;
    let mut truncated = false;
    let result = git_exec_stream(
        root,
        &args,
        // Settings of the user's that would change what the lines are matched against or how
        // they are written: the options above decide.
        &[
            ("GIT_CONFIG_COUNT", "3"),
            ("GIT_CONFIG_KEY_0", "grep.patternType"),
            ("GIT_CONFIG_VALUE_0", "default"),
            ("GIT_CONFIG_KEY_1", "grep.extendedRegexp"),
            ("GIT_CONFIG_VALUE_1", "false"),
            ("GIT_CONFIG_KEY_2", "grep.fullName"),
            ("GIT_CONFIG_VALUE_2", "true"),
        ],
        cancel,
        &mut |bytes| {
            if truncated {
                return;
            }
            let mut hits = parser.feed(bytes);
            if found + hits.len() >= limit {
                hits.truncate(limit - found);
                truncated = true;
                cancel.store(true, Ordering::Relaxed);
            }
            found += hits.len();
            if !hits.is_empty() {
                on_hits(hits);
            }
        },
    );
    match result {
        Ok(()) => {}
        // `git grep` exits with 1, saying nothing, when no line matches.
        Err(e) if found == 0 && e.to_string().ends_with("exited with status 1") => {}
        Err(e) => return Err(e),
    }
    if !truncated && !cancel.load(Ordering::Relaxed) {
        let last = parser.finish();
        if !last.is_empty() {
            on_hits(last);
        }
    }
    Ok(GrepEnd { truncated })
}

/// Reads `git grep -n --column -z <commit>` output as it comes: `<commit>:<path>\0<line>\0
/// <column>\0<text>\n` per matching line.
pub struct GrepParser {
    prefix: Vec<u8>,
    pending: Vec<u8>,
}

impl GrepParser {
    pub fn new(commit: &str) -> Self {
        Self {
            prefix: format!("{commit}:").into_bytes(),
            pending: Vec::new(),
        }
    }

    /// The hits whose line ended in `bytes` or before.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<GrepHit> {
        self.pending.extend_from_slice(bytes);
        let Some(end) = self.pending.iter().rposition(|&b| b == b'\n') else {
            return Vec::new();
        };
        let rest = self.pending.split_off(end + 1);
        let complete = std::mem::replace(&mut self.pending, rest);
        complete
            .split(|&b| b == b'\n')
            .filter_map(|record| self.parse(record))
            .collect()
    }

    /// The last hit, when git's output didn't end with a line end.
    pub fn finish(&mut self) -> Vec<GrepHit> {
        let record = std::mem::take(&mut self.pending);
        self.parse(&record).into_iter().collect()
    }

    fn parse(&self, record: &[u8]) -> Option<GrepHit> {
        let mut fields = record.splitn(4, |&b| b == 0);
        let path = fields.next()?;
        let path = path.strip_prefix(self.prefix.as_slice()).unwrap_or(path);
        let number = |field: Option<&[u8]>| -> Option<u32> {
            std::str::from_utf8(field?).ok()?.parse().ok()
        };
        let line = number(fields.next())?;
        let column = number(fields.next())?;
        let text = fields.next()?;
        Some(GrepHit {
            path: String::from_utf8_lossy(path).into_owned(),
            line,
            column,
            text: String::from_utf8_lossy(text).into_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_are_read_across_the_pieces_git_writes_them_in() {
        let output =
            b"abc:src/a.rs\x003\x005\x00let x = 1;\nabc:dir:with:colons/b\x0010\x001\x00x\r\n";
        let mut parser = GrepParser::new("abc");
        let mut hits = Vec::new();
        for piece in output.chunks(7) {
            hits.extend(parser.feed(piece));
        }
        hits.extend(parser.finish());
        assert_eq!(
            hits,
            vec![
                GrepHit {
                    path: "src/a.rs".into(),
                    line: 3,
                    column: 5,
                    text: "let x = 1;".into(),
                },
                GrepHit {
                    path: "dir:with:colons/b".into(),
                    line: 10,
                    column: 1,
                    text: "x\r".into(),
                },
            ]
        );
    }
}
