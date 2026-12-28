//! Looking for commits: what the question typed in the graph's search box means, in one place
//! for the two searches that ask it. *Find* (`graph.find`) asks it of the rows loaded, the funnel
//! (`graph.filter-search`, [`search_history`]) of every commit the graph can show, as git lists
//! them. The funnel finds more only because it looks in more: in the body of a message and in
//! the names of the branches, tags and stashes too.
//!
//! git does no part of the matching (`--grep`, `--author`, `--since`): it reads a phrase where
//! CtrlGit reads words, folds the letters of the system's language only (`perché` is not
//! `PERCHÉ` in a session that is not UTF-8), takes the dates of the commit for those of the
//! author, and joins an author and a word but never one of the two.

use crate::error::{AppError, AppResult};
use crate::git::exec::{GIT_CANCELLED, git_exec, git_exec_stream_until};
use crate::git::mailmap::Mailmap;
use crate::git::parse::{FIELD_SEP, bounded_line, description_preview};
use crate::types::{Commit, Row, Stash};
use regex::{Regex, RegexBuilder};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// A question of the graph's search box, read once: every condition holds for a commit found.
#[derive(Debug, Clone, Default)]
pub struct CommitSearchQuery {
    words: Vec<Word>,
    authors: Vec<Regex>,
    /// Regular expressions, tried on one line at a time as git's `--grep` does.
    patterns: Vec<Regex>,
    since: Option<i64>,
    until: Option<i64>,
    problem: Option<QueryProblem>,
}

/// A word, or a phrase in quotes: text, wherever it is.
#[derive(Debug, Clone)]
struct Word {
    text: Regex,
    /// The word in lower case when it can be the start of a commit's hash.
    hash: Option<String>,
}

/// What of a question an author answers, condition by condition.
struct OfTheAuthor {
    /// Every `author:`.
    authors: bool,
    words: Vec<bool>,
    patterns: Vec<bool>,
}

/// Why a question cannot be asked: it finds nothing, and says this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryProblem {
    pub text: String,
    /// Only not typed to its end (`author:`, `since:2026-0`): nothing wrong yet.
    pub unfinished: bool,
}

/// What a commit is looked for in.
#[derive(Debug, Clone, Copy, Default)]
pub struct SearchedCommit<'a> {
    pub hash: &'a str,
    pub subject: &'a str,
    pub author: &'a str,
    pub email: &'a str,
    /// The author's date, the one the graph shows.
    pub date: i64,
    /// The name and email `.mailmap` gives the author, when they are others.
    pub mapped: Option<(&'a str, &'a str)>,
    /// The message after its subject; empty where only the graph's rows are looked at.
    pub body: &'a str,
    /// The names of the branches, tags and stashes on the commit; none for the graph's rows.
    pub refs: &'a [String],
}

/// The fewest characters of a hash that are looked for as one: as git's own shortest.
const HASH_CHARS: usize = 4;

/// The fewest characters of a hash looked for outside the commits the graph shows: fewer, and
/// a word such as `dead` or `2026` brings back commits nobody asked for.
const LOST_HASH_CHARS: usize = 7;

/// The description of a commit found by its hash that is not among those the graph shows.
pub const OUTSIDE_THE_GRAPH: &str = "Not in the commits the graph shows";

const DATE_WANTED: &str = "wants a date, as 2026-01-31";

impl CommitSearchQuery {
    /// Words are found in any order, a phrase in quotes as written; `author:`, `since:` (or
    /// `after:`), `until:` (or `before:`), `regex:` and `/…/` are filters, in any case. The rest
    /// is text, whatever characters it has.
    pub fn parse(query: &str) -> Self {
        let mut parsed = Self::default();
        let mut problem = None;
        let mut conditions = 0;
        for token in tokens(query) {
            conditions += 1;
            if let Err(found) = parsed.add(&token) {
                // What is wrong is said before what is only not finished.
                if problem
                    .as_ref()
                    .is_none_or(|kept: &QueryProblem| kept.unfinished && !found.unfinished)
                {
                    problem = Some(found);
                }
            }
        }
        if problem.is_none() && conditions > 0 && parsed.is_empty() {
            problem = Some(QueryProblem {
                text: "Type what to search for".to_string(),
                unfinished: true,
            });
        }
        parsed.problem = problem;
        parsed
    }

    fn add(&mut self, token: &Token) -> Result<(), QueryProblem> {
        let value = token.value.trim();
        match token.filter {
            None if value.is_empty() => {}
            None => {
                let lower = value.to_ascii_lowercase();
                let hash = (HASH_CHARS..=64).contains(&lower.len())
                    && lower.bytes().all(|b| b.is_ascii_hexdigit());
                self.words.push(Word {
                    text: text_of(value)?,
                    hash: hash.then_some(lower),
                });
            }
            Some(SearchFilter::Author) => {
                if value.is_empty() {
                    return Err(unfinished("author: wants a name or an email".to_string()));
                }
                self.authors.push(text_of(value)?);
            }
            Some(SearchFilter::Since) => {
                let since = date(value, (0, 0, 0)).ok_or_else(|| no_date("since:", value))?;
                self.since = self.since.max(Some(since));
            }
            Some(SearchFilter::Until) => {
                let until = date(value, (23, 59, 59)).ok_or_else(|| no_date("until:", value))?;
                self.until = Some(self.until.map_or(until, |before| before.min(until)));
            }
            // Alone it is the graph's filter by a path, which the search box takes with Enter.
            Some(SearchFilter::Path) => {
                return Err(QueryProblem {
                    text: "path: goes alone, then Enter".to_string(),
                    unfinished: false,
                });
            }
            Some(SearchFilter::Regex) => {
                if value.is_empty() {
                    return Err(unfinished("regex: wants a pattern".to_string()));
                }
                // As typed: `\S` is not `\s`, and a space at an end counts.
                self.patterns.push(regex(token.value)?);
            }
        }
        Ok(())
    }

    /// Why this question finds nothing, whatever the commits.
    pub fn problem(&self) -> Option<&QueryProblem> {
        self.problem.as_ref()
    }

    /// Whether it asks nothing.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
            && self.authors.is_empty()
            && self.patterns.is_empty()
            && self.since.is_none()
            && self.until.is_none()
    }

    /// The hash asked for, when that is the whole question.
    fn only_a_hash(&self) -> Option<&str> {
        match self.words.as_slice() {
            [word]
                if self.authors.is_empty()
                    && self.patterns.is_empty()
                    && self.since.is_none()
                    && self.until.is_none() =>
            {
                word.hash.as_deref()
            }
            _ => None,
        }
    }

    pub fn matches(&self, commit: &SearchedCommit) -> bool {
        !self.finds_nothing() && self.holds(commit, &self.of_the_author(commit))
    }

    fn finds_nothing(&self) -> bool {
        self.problem.is_some() || self.is_empty()
    }

    /// What of the question the author of `commit` answers alone, by the names of the commit or by
    /// those of `.mailmap`.
    fn of_the_author(&self, commit: &SearchedCommit) -> OfTheAuthor {
        let by = |text: &Regex| commit.is_by(text) || commit.is_mapped_to(text);
        OfTheAuthor {
            authors: self.authors.iter().all(by),
            words: self.words.iter().map(|word| by(&word.text)).collect(),
            patterns: self.patterns.iter().map(by).collect(),
        }
    }

    fn holds(&self, commit: &SearchedCommit, author: &OfTheAuthor) -> bool {
        author.authors
            && self.since.is_none_or(|since| commit.date >= since)
            && self.until.is_none_or(|until| commit.date <= until)
            && self.words.iter().zip(&author.words).all(|(word, by)| {
                *by || word.text.is_match(commit.subject)
                    || commit.starts_with(word)
                    || commit.refs.iter().any(|name| word.text.is_match(name))
                    || word.text.is_match(commit.body)
            })
            && self
                .patterns
                .iter()
                .zip(&author.patterns)
                .all(|(pattern, by)| {
                    *by || pattern.is_match(commit.subject)
                        || commit.refs.iter().any(|name| pattern.is_match(name))
                        || commit.body.lines().any(|line| pattern.is_match(line))
                })
    }

    /// The rows of the graph found, in their order. `mailmap` is the repository's. An author's
    /// name and email are shared by the rows of that author: looked at once, not once a row.
    pub fn rows_found<'a>(&self, rows: &'a [Row], mailmap: &Mailmap) -> Vec<&'a Row> {
        if self.finds_nothing() {
            return Vec::new();
        }
        let mut authors: HashMap<(*const u8, *const u8), OfTheAuthor> = HashMap::new();
        rows.iter()
            .filter(|row| {
                let commit = SearchedCommit {
                    hash: &row.hash,
                    subject: &row.subject,
                    author: &row.author,
                    email: &row.email,
                    date: row.date,
                    ..SearchedCommit::default()
                };
                let author = authors
                    .entry((row.author.as_ptr(), row.email.as_ptr()))
                    .or_insert_with(|| {
                        let mapped = mailmap.mapped(&row.author, &row.email);
                        self.of_the_author(&SearchedCommit {
                            mapped: mapped.as_ref().map(|(name, email)| (&**name, &**email)),
                            ..commit
                        })
                    });
                self.holds(&commit, author)
            })
            .collect()
    }

    /// Where a commit found has what its row in the graph does not show: the other name of its
    /// author, a branch or a tag, the line of the message. `None` when the row shows it all.
    fn found_in(&self, commit: &SearchedCommit) -> Option<String> {
        let mut places: Vec<String> = Vec::new();
        let mut add = |place: String| {
            if !places.contains(&place) {
                places.push(place);
            }
        };
        let mapped = || {
            let (name, email) = commit.mapped.unwrap_or_default();
            format!(".mailmap: {name} <{email}>")
        };
        for author in &self.authors {
            if !commit.is_by(author) {
                add(mapped());
            }
        }
        for word in &self.words {
            if commit.shows(word) {
            } else if commit.is_mapped_to(&word.text) {
                add(mapped());
            } else if let Some(name) = commit.refs.iter().find(|name| word.text.is_match(name)) {
                add(name.clone());
            } else if let Some(found) = word.text.find(commit.body) {
                add(line_around(commit.body, found.range()));
            }
        }
        for pattern in &self.patterns {
            if pattern.is_match(commit.subject) || commit.is_by(pattern) {
            } else if commit.is_mapped_to(pattern) {
                add(mapped());
            } else if let Some(name) = commit.refs.iter().find(|name| pattern.is_match(name)) {
                add(name.clone());
            } else if let Some(line) = commit.body.lines().find(|line| pattern.is_match(line)) {
                add(bounded_line(line));
            }
        }
        (!places.is_empty()).then(|| places.join(" · "))
    }
}

impl SearchedCommit<'_> {
    /// The row in the graph shows the word.
    fn shows(&self, word: &Word) -> bool {
        word.text.is_match(self.subject) || self.is_by(&word.text) || self.starts_with(word)
    }

    fn starts_with(&self, word: &Word) -> bool {
        word.hash
            .as_deref()
            .is_some_and(|hash| self.hash.starts_with(hash))
    }

    fn is_by(&self, text: &Regex) -> bool {
        names(text, self.author, self.email)
    }

    fn is_mapped_to(&self, text: &Regex) -> bool {
        self.mapped
            .is_some_and(|(name, email)| names(text, name, email))
    }
}

/// Whether `text` is in a name or in an email, or in the two as git writes them (`Ana <ana@…>`).
fn names(text: &Regex, name: &str, email: &str) -> bool {
    text.is_match(name)
        || text.is_match(email)
        || (text.as_str().contains('<') && text.is_match(&format!("{name} <{email}>")))
}

/// The line of `body` with `found` in it, on one line, from a little before it when it is far
/// into a long one.
fn line_around(body: &str, found: std::ops::Range<usize>) -> String {
    const BEFORE: usize = 60;
    let start = body[..found.start].rfind('\n').map_or(0, |at| at + 1);
    let end = body[found.end..]
        .find('\n')
        .map_or(body.len(), |at| found.end + at);
    if found.start - start <= BEFORE {
        return bounded_line(&body[start..end]);
    }
    let from = (found.start - BEFORE..=found.start)
        .find(|&at| body.is_char_boundary(at))
        .unwrap_or(found.start);
    format!("…{}", bounded_line(&body[from..end]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchFilter {
    Author,
    Since,
    Until,
    Regex,
    Path,
}

const FILTERS: [(&str, SearchFilter); 7] = [
    ("author:", SearchFilter::Author),
    ("since:", SearchFilter::Since),
    ("after:", SearchFilter::Since),
    ("until:", SearchFilter::Until),
    ("before:", SearchFilter::Until),
    ("regex:", SearchFilter::Regex),
    ("path:", SearchFilter::Path),
];

#[derive(Debug, PartialEq, Eq)]
struct Token<'a> {
    filter: Option<SearchFilter>,
    value: &'a str,
}

/// The question cut at its spaces, but for those between quotes or between the slashes of a
/// regular expression. A quote or a slash opens only at the start of a word or of a filter's
/// value, and closes only at the end of a word: `5"`, `a/b` and `regex:a"b` are as typed.
/// One not closed yet goes on to the end.
fn tokens(query: &str) -> Vec<Token<'_>> {
    let mut found = Vec::new();
    let mut rest = query.trim();
    while !rest.is_empty() {
        let filter = FILTERS.iter().find(|(name, _)| {
            rest.get(..name.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(name))
        });
        let from = filter.map_or(0, |(name, _)| name.len());
        let mut filter = filter.map(|(_, filter)| *filter);
        let text = &rest[from..];
        // Where the value ends and where the next token may start, after a closing `mark`.
        let closed = |mark: char| {
            text.char_indices().skip(1).find_map(|(at, c)| {
                let after = &text[at + c.len_utf8()..];
                let escaped = mark == '/'
                    && text[..at].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1;
                (c == mark && !escaped && after.chars().next().is_none_or(char::is_whitespace))
                    .then_some((at, after))
            })
        };
        let (value, after) = if let Some(quoted) = text.strip_prefix('"') {
            closed('"').map_or((quoted, ""), |(at, after)| (&text[1..at], after))
        } else if let Some((at, after)) = (filter.is_none() && text.starts_with('/'))
            .then(|| closed('/'))
            .flatten()
            .filter(|(at, _)| *at > 1)
        {
            filter = Some(SearchFilter::Regex);
            (&text[1..at], after)
        } else {
            let end = text.find(char::is_whitespace).unwrap_or(text.len());
            (&text[..end], &text[end..])
        };
        found.push(Token { filter, value });
        rest = after.trim_start();
    }
    found
}

/// `text` as it is typed, letters in any case, a space for any run of spaces and line ends.
fn text_of(text: &str) -> Result<Regex, QueryProblem> {
    let words: Vec<String> = text.split_whitespace().map(regex::escape).collect();
    regex(&words.join(r"\s+"))
}

fn regex(pattern: &str) -> Result<Regex, QueryProblem> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .map_err(|error| QueryProblem {
            text: match error {
                regex::Error::CompiledTooBig(_) => "regex: too large".to_string(),
                // The reason alone, of a message that draws the pattern over several lines.
                error => {
                    let said = error.to_string();
                    let why = said.lines().next_back().unwrap_or_default();
                    format!("regex: {}", why.trim_start_matches("error: "))
                }
            },
            unfinished: false,
        })
}

fn unfinished(text: String) -> QueryProblem {
    QueryProblem {
        text,
        unfinished: true,
    }
}

/// A day at `h:m:s` on the user's clock, or the seconds since 1970 as git takes them: a number
/// of nine digits or more. A shorter one is a date written another way (`20260101`).
fn date(value: &str, (h, m, s): (u32, u32, u32)) -> Option<i64> {
    use chrono::TimeZone;
    if let Ok(day) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        // `%Y` takes `26` for the year 26, and a sign.
        if value.find('-') != Some(4) {
            return None;
        }
        let naive = day.and_hms_opt(h, m, s)?;
        return chrono::Local
            .from_local_datetime(&naive)
            .earliest()
            .map(|t| t.timestamp())
            .or_else(|| Some(naive.and_utc().timestamp()));
    }
    (value.len() >= 9 && value.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

fn no_date(filter: &str, value: &str) -> QueryProblem {
    // The start of a date: `2026-0`.
    let unfinished = value.len() < 10
        && value.bytes().enumerate().all(|(at, b)| {
            if at == 4 || at == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
    QueryProblem {
        text: format!("{filter} {DATE_WANTED}"),
        unfinished,
    }
}

/// `git log` of the commits searched: what [`parse_log`](crate::git::parse::parse_log) reads,
/// with the names of `.mailmap`, the message last (it can hold the separator).
const SEARCH_FORMAT: &str = "%H%x1f%P%x1f%an%x1f%ae%x1f%aN%x1f%aE%x1f%at%x1f%s%x1f%b";

/// The commits a search of the whole history goes through: those of the graph.
pub(crate) struct Searched<'a> {
    /// `git log`'s revisions that are options or fit its command line.
    pub args: Vec<String>,
    /// The others, on its standard input.
    pub stdin_tips: Vec<String>,
    /// Only the commits that changed it.
    pub path: Option<String>,
    /// The names on each commit: branches, tags, stashes (also by what they say).
    pub names: HashMap<String, Vec<String>>,
    /// Git's own commits inside the stashes: never found.
    pub internal: &'a HashSet<String>,
    /// Shown only if the commit they were made on is (solo).
    pub stashes_if_based: &'a [Stash],
}

/// What a search of the whole history found.
#[derive(Debug, Default)]
pub(crate) struct Found {
    /// By the author's date, the newest first.
    pub commits: Vec<Commit>,
    /// It stopped at the limit: there are more.
    pub more: bool,
    /// How many, of a hash asked for, are not among the commits searched.
    pub outside: usize,
    /// git failed before the end, after what is in `commits`.
    pub error: Option<String>,
}

/// The commits of `searched` that `query` finds, at most `limit` of them: the newest by the date
/// git lists them. git writes every commit and they are looked at as they come, so what is held
/// is what is found, not the history. `stop` ends it at once, git too, with the error
/// [`crate::git::exec::is_cancelled`] knows.
pub(crate) fn search_history(
    root: &str,
    query: &CommitSearchQuery,
    searched: &Searched,
    limit: usize,
    stop: &AtomicBool,
) -> AppResult<Found> {
    let mut search = Search {
        root,
        query,
        searched,
        limit,
        stop,
        bases: HashSet::new(),
        by_hash: Vec::new(),
        found: Found::default(),
    };
    if query.is_empty() || query.problem().is_some() {
        return Ok(search.found);
    }
    // A commit asked for by its hash is found also where the graph does not show it: reset away,
    // of a hidden branch or of another program's refs. Which ones there are is read first, so
    // that the walk tells whether it goes through them.
    let asked = query
        .only_a_hash()
        .filter(|hash| hash.len() >= LOST_HASH_CHARS);
    let by_hash = asked.map_or(Ok(()), |hash| {
        let out = git_exec(root, &["rev-parse", &format!("--disambiguate={hash}")])?;
        let hashes: Vec<String> = out.lines().map(|line| line.trim().to_string()).collect();
        if hashes.is_empty() {
            return Ok(());
        }
        // The files and folders of that name are passed over, a tag gives its commit.
        search.walk(&["--no-walk".to_string()], &hashes, Walk::ByHash)
    });
    // The graph is searched also when that failed, a tag whose commit is missing: others name it.
    let mut in_the_graph = || {
        search.walk(&searched.args, &searched.stdin_tips, Walk::Graph)?;
        let based: Vec<String> = searched
            .stashes_if_based
            .iter()
            .filter(|stash| {
                (stash.parent_hash.as_ref()).is_some_and(|base| search.bases.contains(base))
            })
            .map(|stash| stash.hash.clone())
            .collect();
        if based.is_empty() || search.found.more {
            return Ok(());
        }
        search.walk(&["--no-walk".to_string()], &based, Walk::Graph)
    };
    let walked = in_the_graph().and(by_hash);
    if walked.is_ok() && !search.found.more {
        for (mut commit, seen) in std::mem::take(&mut search.by_hash) {
            if (search.found.commits.iter()).any(|found| found.hash == commit.hash) {
                continue;
            }
            if !seen {
                commit.description = OUTSIDE_THE_GRAPH.to_string();
                search.found.outside += 1;
            }
            search.found.commits.push(commit);
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Err(AppError::GitError(GIT_CANCELLED.to_string()));
    }
    let mut found = search.found;
    found.error = walked.err().map(|error| match error {
        AppError::GitError(said) => said,
        other => other.to_string(),
    });
    found
        .commits
        .sort_by_key(|commit| std::cmp::Reverse(commit.date));
    Ok(found)
}

/// What a walk goes through.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// Commits the graph shows: those the question matches are found.
    Graph,
    /// Those git has for the hash asked for, a tag's commit too.
    ByHash,
}

struct Search<'a> {
    root: &'a str,
    query: &'a CommitSearchQuery,
    searched: &'a Searched<'a>,
    limit: usize,
    stop: &'a AtomicBool,
    /// The commits walked that a stash was made on.
    bases: HashSet<String>,
    /// The commits with the hash asked for, and whether the graph shows them.
    by_hash: Vec<(Commit, bool)>,
    found: Found,
}

impl Search<'_> {
    /// Looks at the commits `git log <args>` lists from `tips`.
    fn walk(&mut self, args: &[String], tips: &[String], walk: Walk) -> AppResult<()> {
        let mut log = vec![
            "log".to_string(),
            "-z".to_string(),
            "--encoding=UTF-8".to_string(),
            format!("--format={SEARCH_FORMAT}"),
        ];
        log.extend(args.iter().cloned());
        if !tips.is_empty() {
            log.push("--stdin".to_string());
        }
        if let Some(path) = self.searched.path.as_ref().filter(|_| walk == Walk::Graph) {
            log.extend(["--".to_string(), path.clone()]);
        }
        let input = crate::interactive_rebase::stdin_lines(tips.iter().map(String::as_str));
        let enough = AtomicBool::new(false);
        let stop = self.stop;
        // The end of the last piece git wrote, whose commit is not whole yet.
        let mut rest: Vec<u8> = Vec::new();
        let ended = git_exec_stream_until(
            self.root,
            &log,
            &[],
            (!tips.is_empty()).then_some(input.as_bytes()),
            &|| enough.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed),
            &mut |written| {
                let mut written = written;
                while let Some(end) = written.iter().position(|b| *b == 0) {
                    if rest.is_empty() {
                        self.look_at(&written[..end], walk);
                    } else {
                        rest.extend_from_slice(&written[..end]);
                        self.look_at(&rest, walk);
                        rest.clear();
                    }
                    written = &written[end + 1..];
                    if self.found.more {
                        enough.store(true, Ordering::Relaxed);
                        return;
                    }
                }
                rest.extend_from_slice(written);
            },
        );
        if ended.is_ok() && !self.found.more && !rest.is_empty() && !stop.load(Ordering::Relaxed) {
            self.look_at(&rest, walk);
        }
        ended
    }

    fn look_at(&mut self, record: &[u8], walk: Walk) {
        let record = String::from_utf8_lossy(record);
        let mut fields = record.trim_start_matches('\n').splitn(9, FIELD_SEP);
        let mut field = || fields.next().unwrap_or_default();
        let (hash, parents) = (field(), field());
        let (author, email, name, address) = (field(), field(), field(), field());
        let (date, subject, body) = (field(), field(), field());
        if hash.is_empty() || self.searched.internal.contains(hash) {
            return;
        }
        if walk == Walk::Graph {
            let based_here = |stash: &Stash| stash.parent_hash.as_deref() == Some(hash);
            if self.searched.stashes_if_based.iter().any(based_here) {
                self.bases.insert(hash.to_string());
            }
            for (asked, seen) in &mut self.by_hash {
                *seen |= asked.hash == hash;
            }
        }
        let commit = SearchedCommit {
            hash,
            subject,
            author,
            email,
            date: date.parse().unwrap_or(0),
            mapped: ((name, address) != (author, email)).then_some((name, address)),
            body,
            refs: self.searched.names.get(hash).map_or(&[], Vec::as_slice),
        };
        if walk == Walk::Graph && !self.query.matches(&commit) {
            return;
        }
        let made = Commit {
            hash: hash.to_string(),
            parents: parents.split_whitespace().map(str::to_string).collect(),
            author: author.to_string(),
            email: email.to_string(),
            date: commit.date,
            subject: subject.to_string(),
            description: self
                .query
                .found_in(&commit)
                .unwrap_or_else(|| description_preview(body)),
        };
        if walk == Walk::ByHash {
            self.by_hash.push((made, false));
        } else if self.found.commits.len() == self.limit {
            self.found.more = true;
        } else {
            self.found.commits.push(made);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(filter: Option<SearchFilter>, value: &str) -> Token<'_> {
        Token { filter, value }
    }

    #[test]
    fn a_question_is_cut_at_the_spaces_outside_quotes_and_slashes() {
        use SearchFilter::*;
        let cases: [(&str, Vec<Token>); 9] = [
            ("usb  fix", vec![token(None, "usb"), token(None, "fix")]),
            (
                "\"usb fix\" hub",
                vec![token(None, "usb fix"), token(None, "hub")],
            ),
            (
                "AUTHOR:\"Ana Rossi\" x",
                vec![token(Some(Author), "Ana Rossi"), token(None, "x")],
            ),
            (
                "/fix bug/ x",
                vec![token(Some(Regex), "fix bug"), token(None, "x")],
            ),
            (r"/a\/ b/", vec![token(Some(Regex), r"a\/ b")]),
            ("/usr/bin a/b/", vec![token(Some(Regex), "usr/bin a/b")]),
            (
                "/usr/bin // x",
                vec![token(Some(Regex), "usr/bin /"), token(None, "x")],
            ),
            ("5\" say", vec![token(None, "5\""), token(None, "say")]),
            (
                "regex:a\"b \"not closed yet",
                vec![token(Some(Regex), "a\"b"), token(None, "not closed yet")],
            ),
        ];
        for (query, expected) in cases {
            assert_eq!(tokens(query), expected, "{query}");
        }
    }

    #[test]
    fn a_question_that_cannot_be_asked_says_why() {
        for (query, said, unfinished) in [
            ("author:", "author: wants a name or an email", true),
            ("x author:\"\"", "author: wants a name or an email", true),
            ("since:", "since: wants a date, as 2026-01-31", true),
            ("since:2026-0", "since: wants a date, as 2026-01-31", true),
            (
                "before:2026-13-01",
                "until: wants a date, as 2026-01-31",
                false,
            ),
            (
                "since:20260101",
                "since: wants a date, as 2026-01-31",
                false,
            ),
            (
                "since:26-01-01",
                "since: wants a date, as 2026-01-31",
                false,
            ),
            ("since:2026", "since: wants a date, as 2026-01-31", true),
            ("regex:", "regex: wants a pattern", true),
            ("author: regex:[", "regex: unclosed character class", false),
            ("\"", "Type what to search for", true),
            ("usb Path:src", "path: goes alone, then Enter", false),
        ] {
            let parsed = CommitSearchQuery::parse(query);
            assert_eq!(
                parsed.problem(),
                Some(&QueryProblem {
                    text: said.to_string(),
                    unfinished
                }),
                "{query}"
            );
            assert!(!parsed.matches(&SearchedCommit {
                subject: "anything",
                ..SearchedCommit::default()
            }));
        }
        for query in [
            "since:1767225600",
            "since:2026-01-31 until:2026-02-01",
            "a:b",
        ] {
            assert_eq!(CommitSearchQuery::parse(query).problem(), None, "{query}");
        }
    }

    #[test]
    fn letters_are_the_same_in_any_case_and_a_phrase_goes_over_a_line_end() {
        let finds = |query: &str, body: &str| {
            CommitSearchQuery::parse(query).matches(&SearchedCommit {
                body,
                ..SearchedCommit::default()
            })
        };
        assert!(finds("perché", "PERCHÉ"));
        assert!(finds("ΟΔΌΣ", "οδός"));
        assert!(finds("\"one two\"", "x one\n  two"));
        assert!(!finds("\"one two\"", "two one"));
        // As written: no accent is no accent.
        assert!(!finds("perche", "perché"));
        assert!(finds("a.b*c [x", "[x a.b*c"));
        assert!(!finds("a.b", "axb"));
        // A pattern sees one line, as git's.
        assert!(finds("regex:^two$", "one\ntwo\nthree"));
        assert!(!finds("regex:one.two", "one\ntwo"));
    }

    #[test]
    fn a_name_and_an_email_are_found_together_as_git_writes_them() {
        let ana = SearchedCommit {
            author: "Ana Rossi",
            email: "ana@example.invalid",
            ..SearchedCommit::default()
        };
        for query in [
            "author:\"Rossi <ana@\"",
            "\"ana rossi <ana@example.invalid>\"",
        ] {
            assert!(CommitSearchQuery::parse(query).matches(&ana), "{query}");
        }
    }

    #[test]
    fn the_line_a_word_was_found_in_is_shown_from_near_it() {
        let body = format!("first\n{}zebra and more\nlast", "é ".repeat(80));
        let at = body.find("zebra").expect("there");
        let line = line_around(&body, at..at + 5);
        assert!(line.starts_with("…"), "{line}");
        assert!(line.ends_with("zebra and more"), "{line}");
        assert_eq!(line_around("a\nb zebra\nc", 4..9), "b zebra");
    }
}
