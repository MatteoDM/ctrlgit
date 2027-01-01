//! The search of the whole history (`graph.filter-search`, the funnel of the graph's search box):
//! what it finds, question by question. The table these tests answer to is 1.2 of
//! `docs/reviews/ANALISI_F1_F6_dati/opzione2-ricerca.md`, tried again in
//! `docs/reviews/STUDIO_RICERCA_0.36.md`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::history_search::{
    Found, HitPlace, Hits, SearchAnswer, catch_up, found_rows, search,
};
use ctrlgit_core::repo::{GraphView, assemble_repo_state};
use ctrlgit_core::types::{Filter, RepoState, Row, Scope, SearchEnd};
use ctrlgit_core::{CommitSearchQuery, CtrlGitConfig};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// 2023-11-14 22:13:20 UTC.
const T0: i64 = 1_700_000_000;
const DAY: i64 = 86_400;

struct TestRepo(PathBuf);

/// A commit to import: `git commit` once per commit would take minutes for the long histories.
#[derive(Clone)]
struct Made {
    message: String,
    author: (&'static str, &'static str),
    authored: i64,
    committed: i64,
}

fn made(message: &str) -> Made {
    Made {
        message: message.to_string(),
        author: ("Ana Rossi", "ana@example.invalid"),
        authored: T0,
        committed: T0,
    }
}

impl Made {
    fn by(mut self, name: &'static str, email: &'static str) -> Self {
        self.author = (name, email);
        self
    }

    fn on(mut self, date: i64) -> Self {
        self.authored = date;
        self.committed = date;
        self
    }

    fn authored(mut self, date: i64) -> Self {
        self.authored = date;
        self
    }
}

impl TestRepo {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_commit_search_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create repository");
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "ctrlgit-test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo
    }

    /// A repository whose `main` has `commits`, the oldest first, a second apart when they have
    /// the same date.
    fn with(name: &str, commits: &[Made]) -> Self {
        let repo = Self::new(name);
        repo.import("main", commits);
        repo.git(&["reset", "-q", "--hard"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 temp path")
    }

    fn git(&self, args: &[&str]) -> String {
        self.git_with(args, &[])
    }

    fn git_with(&self, args: &[&str], envs: &[(&str, &str)]) -> String {
        let out = common::git()
            .args(args)
            .envs(envs.iter().copied())
            .current_dir(&self.0)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// `commits` on the new branch `branch`, one after the other, with `git fast-import`.
    fn import(&self, branch: &str, commits: &[Made]) {
        let mut stream = Vec::new();
        for (n, commit) in commits.iter().enumerate() {
            let n = n as i64;
            let (name, email) = commit.author;
            write!(
                stream,
                "commit refs/heads/{branch}\nauthor {name} <{email}> {} +0000\n\
                 committer CtrlGit Test <ctrlgit-test@example.invalid> {} +0000\ndata {}\n{}\n\
                 M 100644 inline src/{branch}.txt\ndata <<END\n{n}\nEND\n\n",
                commit.authored + n,
                commit.committed + n,
                commit.message.len(),
                commit.message,
            )
            .expect("write the stream");
        }
        let mut child = common::git()
            .args(["fast-import", "--quiet", "--date-format=raw"])
            .current_dir(&self.0)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("start git fast-import");
        child
            .stdin
            .take()
            .expect("its input")
            .write_all(&stream)
            .expect("feed git fast-import");
        assert!(child.wait().expect("wait for git fast-import").success());
    }

    fn state(&self, scope: Option<&Scope>) -> RepoState {
        assemble_repo_state(self.root(), 10, None, scope, &CtrlGitConfig::default()).expect("read")
    }

    /// What the graph shows while `query` is asked: `limit` rows of those found.
    fn search_in(&self, query: &str, limit: usize, scope: Option<&Scope>) -> RepoState {
        self.searched(query, limit, self.state(scope))
    }

    fn searched(&self, query: &str, limit: usize, mut state: RepoState) -> RepoState {
        let (found, answer) = self.look(query, limit, &GraphView::of(&state));
        state.has_more = found.rows.len() < found.hits.len();
        state.search = Some(SearchEnd {
            error: answer.error.clone(),
            outside: answer.outside(),
            found: found.hits.len(),
            walked: answer.walked,
            running: false,
        });
        state.rows = found.rows.into();
        state
    }

    fn look(&self, query: &str, limit: usize, view: &GraphView) -> (Found, SearchAnswer) {
        let query = CommitSearchQuery::parse(query);
        let mut all = Found::default();
        let never = std::sync::atomic::AtomicBool::new(false);
        let answer = search(self.root(), &query, view, limit, &never, &mut |found| {
            all.rows.extend(found.rows);
            all.hits.append(&found.hits);
            all.walked = found.walked;
        })
        .expect("search");
        for outside in answer.place_the_named(&mut all.hits) {
            if let Some(row) = all.rows.iter_mut().find(|row| row.hash == outside.hash) {
                *row = outside;
            }
        }
        let listed = all.rows.iter().map(|row| row.hash.clone());
        assert!(
            listed
                .enumerate()
                .all(|(at, hash)| all.hits.hash(at) == hash)
        );
        (all, answer)
    }

    fn search(&self, query: &str) -> RepoState {
        self.search_in(query, 1000, None)
    }

    /// The subjects of the commits `query` finds, sorted.
    fn found(&self, query: &str) -> Vec<String> {
        subjects(&self.search(query))
    }
}

fn subjects(state: &RepoState) -> Vec<String> {
    let mut subjects: Vec<String> = state.rows.iter().map(|row| row.subject.clone()).collect();
    subjects.sort();
    subjects
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn graph_filter_search__several_words_are_found_in_any_order() {
    let repo = TestRepo::with(
        "words",
        &[
            made("fix usb hub"),
            made("usb fix"),
            made("usb only"),
            made("net\n\nA fix for the usb stack"),
        ],
    );
    assert_eq!(repo.found("usb fix"), ["fix usb hub", "net", "usb fix"]);
    // Each word wherever it is: one in the author's name, the other in the message.
    assert_eq!(repo.found("rossi only"), ["usb only"]);
}

#[test]
fn graph_filter_search__a_phrase_in_quotes_is_found_as_written() {
    let repo = TestRepo::with(
        "phrase",
        &[
            made("oggetto uno"),
            made("uno, un altro oggetto"),
            made("corpo\n\nqui c'è un oggetto\nuno su due righe"),
        ],
    );
    assert_eq!(repo.found("\"oggetto uno\""), ["corpo", "oggetto uno"]);
}

#[test]
fn graph_filter_search__a_short_word_of_hex_digits_is_no_hash() {
    let commits: Vec<Made> = (0..600)
        .map(|n| made(&format!("commit number {n}")))
        .collect();
    let repo = TestRepo::with("short_hash", &commits);
    let hashes = repo.git(&["rev-list", "main"]);
    let some = hashes.lines().next().expect("a commit");
    // Three characters are no hash; four are the start of one, never its middle.
    let three: String = some.chars().take(3).collect();
    assert!(
        repo.search(&three)
            .rows
            .iter()
            .all(|row| row.subject.contains(&three)),
        "{three}"
    );
    let four: String = some.chars().take(4).collect();
    let found = repo.search(&four);
    assert!(found.rows.iter().any(|row| row.hash == some), "{four}");
    let middle: String = some.chars().skip(10).take(7).collect();
    assert_eq!(repo.found(&middle), Vec::<String>::new(), "{middle}");
}

#[test]
fn graph_filter_search__a_hash_and_a_word_find_the_commit_with_both() {
    let repo = TestRepo::with("hash_word", &[made("fix one"), made("two")]);
    let short = &repo.git(&["rev-parse", "main~1"])[..7];
    assert_eq!(repo.found(&format!("{short} fix")), ["fix one"]);
    assert_eq!(repo.found(&format!("{short} two")), Vec::<String>::new());
}

#[test]
fn graph_filter_search__the_name_of_a_ref_not_shown_finds_nothing() {
    let repo = TestRepo::with("hidden_ref", &[made("base")]);
    repo.git(&["checkout", "-q", "-b", "wip/zebra"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "on the branch"]);
    repo.git(&["checkout", "-q", "main"]);
    assert_eq!(repo.found("zebra"), ["on the branch"]);
    let solo = Scope::Refs {
        refs: vec!["refs/heads/main".to_string()],
    };
    assert_eq!(
        subjects(&repo.search_in("zebra", 1000, Some(&solo))),
        Vec::<String>::new()
    );
    let muted = Scope::Muted {
        visible_refs: Vec::new(),
        muted_branches: vec!["wip/zebra".to_string()],
        muted_tags: Vec::new(),
        muted_stashes: Vec::new(),
        hide_tags: false,
        hide_stashes: false,
    };
    assert_eq!(
        subjects(&repo.search_in("zebra", 1000, Some(&muted))),
        Vec::<String>::new()
    );
    // On a commit the graph shows for another branch, its name is still not shown.
    repo.git(&["merge", "-q", "wip/zebra"]);
    assert_eq!(repo.found("wip/zebra"), ["on the branch"]);
    for scope in [&solo, &muted] {
        assert_eq!(
            subjects(&repo.search_in("wip/zebra", 1000, Some(scope))),
            Vec::<String>::new()
        );
    }
}

fn with_a_mailmap() -> TestRepo {
    let repo = TestRepo::with(
        "mailmap",
        &[
            made("one").by("Vecchio Nome", "vecchio@example.invalid"),
            made("two").by("Nuovo Nome", "nuovo@example.invalid"),
            made("three").by("Another", "another@example.invalid"),
        ],
    );
    std::fs::write(
        repo.0.join(".mailmap"),
        "Nuovo Nome <nuovo@example.invalid> Vecchio Nome <vecchio@example.invalid>\n",
    )
    .expect("write .mailmap");
    repo
}

#[test]
fn graph_filter_search__a_name_from_the_mailmap_and_the_one_in_the_commit_both_match() {
    let repo = with_a_mailmap();
    assert_eq!(repo.found("author:vecchio"), ["one"]);
    assert_eq!(repo.found("author:nuovo"), ["one", "two"]);
    assert_eq!(repo.found("vecchio@example"), ["one"]);
    assert_eq!(repo.found("nuovo"), ["one", "two"]);
}

#[test]
fn graph_filter_search__a_commit_found_by_another_name_or_its_body_says_why() {
    let repo = with_a_mailmap();
    repo.git(&["branch", "release/zebra", "main~1"]);
    let long = "x ".repeat(300);
    repo.git(
        &["commit", "-q", "--allow-empty", "-m", "four", "-m"]
            .into_iter()
            .chain([format!("{long}\nReviewed-by: Zoe Giraffe").as_str()])
            .collect::<Vec<_>>(),
    );
    let why = |query: &str| {
        let state = repo.search(query);
        let row = state.rows.last().expect("a commit found");
        (row.subject.clone(), row.description.clone())
    };
    let (subject, description) = why("author:nuovo one");
    assert_eq!(subject, "one");
    assert!(description.contains("Nuovo Nome"), "{description}");
    let (subject, description) = why("giraffe");
    assert_eq!(subject, "four");
    assert!(
        description.contains("Reviewed-by: Zoe Giraffe"),
        "{description}"
    );
    let (subject, description) = why("zebra");
    assert_eq!(subject, "two");
    assert!(description.contains("release/zebra"), "{description}");
}

/// 2 200 commits of Ana over one old commit with the word looked for.
fn long_history(name: &str) -> TestRepo {
    let mut commits = vec![
        made("login page").on(T0),
        made("Login of Bruno")
            .on(T0)
            .by("Bruno", "b@example.invalid"),
    ];
    commits.extend((0..2200).map(|n| made(&format!("work {n}")).on(T0 + DAY)));
    TestRepo::with(name, &commits)
}

#[test]
fn graph_filter_search__an_author_and_a_word_are_searched_in_all_the_authors_commits() {
    let repo = long_history("author_word");
    assert_eq!(repo.found("author:rossi login"), ["login page"]);
}

#[test]
fn graph_filter_search__a_regex_match_older_than_the_newest_2050_commits_is_found() {
    let repo = long_history("old_regex");
    assert_eq!(repo.found("regex:^login"), ["Login of Bruno", "login page"]);
    assert_eq!(repo.found("/^login.*page$/"), ["login page"]);
    // As typed: `\S` is not `\s`.
    assert_eq!(repo.found(r"regex:login\s\S+\sBruno"), ["Login of Bruno"]);
}

/// Whatever a question finds is counted whole, a page of it listed, and the next page read by its
/// hashes (D22): the rows are those a longer list has.
#[test]
fn graph_filter_search__a_query_that_matches_everything_counts_all_and_lists_a_page() {
    let repo = long_history("count");
    let query = CommitSearchQuery::parse("author:rossi work");
    let view = GraphView::of(&repo.state(None));
    let (found, answer) = repo.look("author:rossi work", 500, &view);
    assert_eq!((found.rows.len(), found.hits.len()), (500, 2200));
    assert_eq!(answer.walked, 2202);
    let page = found_rows(repo.root(), &query, &view, &found.hits, 500..1000).expect("a page");
    let (whole, _) = repo.look("author:rossi work", 5000, &view);
    let rows: Vec<Arc<Row>> = found.rows.into_iter().chain(page).collect();
    assert_eq!(seen(&rows), seen(&whole.rows[..1000]));
    // The place of each in the graph is known from the walk.
    assert_eq!(whole.hits.place(0), HitPlace::Down(0));
    assert_eq!(whole.hits.place(2199), HitPlace::Down(2199));
    assert_eq!(whole.hits.position(&whole.rows[700].hash), Some(700));
}

/// All a row shows.
fn seen(rows: &[Arc<Row>]) -> Vec<(String, Vec<String>, String, String, i64, String, String)> {
    rows.iter()
        .map(|row| {
            (
                row.hash.clone(),
                row.parents.clone(),
                row.author.to_string(),
                row.email.to_string(),
                row.date,
                row.subject.clone(),
                row.description.clone(),
            )
        })
        .collect()
}

#[test]
fn graph_filter_search__dates_are_the_author_s() {
    let repo = TestRepo::with(
        "dates",
        &[
            made("clock behind")
                .authored(T0 + 40 * DAY)
                .on(T0 + 40 * DAY),
            made("old commit date").authored(T0 + 41 * DAY),
            made("written before, rebased after")
                .on(T0 + 80 * DAY)
                .authored(T0),
            made("newest").on(T0 + 80 * DAY),
        ],
    );
    let (month_later, two_months) = (day(T0 + 30 * DAY), day(T0 + 60 * DAY));
    assert_eq!(
        repo.found(&format!("since:{month_later} until:{two_months}")),
        ["clock behind", "old commit date"]
    );
    assert_eq!(
        repo.found(&format!("until:{month_later}")),
        ["written before, rebased after"]
    );
}

/// The day of `date` on this machine's clock, as `since:` and `until:` take it.
fn day(date: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(date, 0)
        .unwrap()
        .format("%Y-%m-%d")
        .to_string()
}

#[test]
fn graph_filter_search__a_filter_s_name_is_read_in_any_case() {
    let repo = TestRepo::with(
        "case",
        &[made("one"), made("two").by("Bruno", "b@example.invalid")],
    );
    assert_eq!(repo.found("Author:Ana"), ["one"]);
}

#[test]
fn graph_filter_search__a_regex_between_slashes_may_hold_spaces() {
    let repo = TestRepo::with("slashes", &[made("fix bug"), made("fix the bug")]);
    assert_eq!(repo.found("/fix bug/"), ["fix bug"]);
}

#[test]
fn graph_filter_search__a_word_of_the_body_is_found_beside_a_filter() {
    let repo = TestRepo::with(
        "body_filter",
        &[made("one\n\nabout the giraffe"), made("two")],
    );
    assert_eq!(repo.found("author:rossi giraffe"), ["one"]);
    assert_eq!(repo.found("regex:gir.ffe"), ["one"]);
    assert_eq!(
        repo.found("author:ana@example.invalid regex:example"),
        ["one", "two"]
    );
}

/// Two `author:` name one person: a name and an address, both of them.
#[test]
fn graph_filter_search__two_authors_are_one_person() {
    let repo = TestRepo::with(
        "two_authors",
        &[
            made("one"),
            made("two").by("Ana Verdi", "verdi@example.invalid"),
        ],
    );
    assert_eq!(repo.found("author:ana author:rossi"), ["one"]);
}

#[test]
fn graph_filter_search__a_commit_missing_is_said_not_zero_results() {
    // Reads without git are turned off for a while.
    if !in_a_process_with(
        "graph_filter_search__a_commit_missing_is_said_not_zero_results",
        &[],
    ) {
        return;
    }
    let repo = TestRepo::with(
        "missing",
        &[
            made("oldest zebra"),
            made("lost"),
            made("over the hole zebra"),
            made("newest zebra"),
        ],
    );
    repo.git(&["repack", "-qad"]);
    repo.git(&["prune-packed"]);
    // The commit in the middle is gone, as after a disk error.
    let lost = repo.git(&["rev-parse", "main~2"]);
    let pack = std::fs::read_dir(repo.0.join(".git/objects/pack"))
        .expect("packs")
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|path| path.extension().is_some_and(|e| e == "pack"))
        .expect("a pack");
    let kept = repo.0.join("kept.pack");
    std::fs::rename(&pack, &kept).expect("take the pack away");
    let _ = std::fs::remove_file(pack.with_extension("idx"));
    let _ = std::fs::remove_file(pack.with_extension("rev"));
    let out = common::git()
        .args(["unpack-objects", "-q"])
        .stdin(std::fs::File::open(&kept).expect("the pack"))
        .current_dir(&repo.0)
        .status()
        .expect("unpack");
    assert!(out.success());
    let object = repo
        .0
        .join(".git/objects")
        .join(&lost[..2])
        .join(&lost[2..]);
    let _ = std::fs::remove_file(&object);
    assert!(!object.exists());
    let state = repo.search("zebra");
    assert_eq!(
        subjects(&state),
        ["newest zebra", "over the hole zebra"],
        "what was found is kept"
    );
    let error = state.search.expect("a search").error.expect("said");
    assert!(error.contains(&lost), "{error}");
    // The other branches are searched all the same, though newer commits end at the hole.
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    let apart = repo.git(&["commit-tree", &tree, "-m", "apart zebra"]);
    repo.git(&["update-ref", "refs/heads/apart", &apart]);
    assert_eq!(repo.found("zebra").len(), 3);
    // git reads a commit's parents before it writes the commit, and stops there: the commits
    // above the hole's child are what it gives.
    ctrlgit_core::git::inproc::set_enabled(false);
    let state = repo.search_in("zebra", 1000, Some(&solo_main()));
    ctrlgit_core::git::inproc::set_enabled(true);
    assert_eq!(subjects(&state), ["newest zebra"], "what was found is kept");
    let error = state.search.expect("a search").error.expect("said");
    assert!(error.contains(&lost), "{error}");
}

fn solo_main() -> Scope {
    Scope::Refs {
        refs: vec!["refs/heads/main".to_string()],
    }
}

/// The hash asked for is a tag's whose commit is missing: that is said, and the commits that name
/// the tag are found all the same.
#[test]
fn graph_filter_search__a_tag_with_no_commit_does_not_stop_the_search() {
    let repo = TestRepo::with("tag_missing", &[made("one")]);
    let text = format!(
        "object {}\ntype commit\ntag gone\ntagger T <t@example.invalid> {T0} +0000\n\ngone\n",
        "1".repeat(40)
    );
    std::fs::write(repo.0.join("tag.txt"), text).expect("the tag");
    let tag = repo.git(&["hash-object", "-t", "tag", "-w", "--literally", "tag.txt"]);
    let word = &tag[..10];
    let message = format!("names it\n\nsee {word}");
    repo.git(&["commit", "-q", "--allow-empty", "-m", &message]);
    let state = repo.search(word);
    assert_eq!(subjects(&state), ["names it"]);
    assert!(state.search.expect("a search").error.is_some());
}

/// Runs the test named `name` again in a process of its own with `envs`, and says whether it is
/// that process: the environment belongs to the whole process.
fn in_a_process_with(name: &str, envs: &[(&str, &str)]) -> bool {
    if std::env::var_os("CTRLGIT_TEST_CHILD").is_some() {
        return true;
    }
    let out = std::process::Command::new(std::env::current_exe().expect("the test"))
        .args(["--exact", name, "--nocapture"])
        .env("CTRLGIT_TEST_CHILD", "1")
        .envs(envs.iter().copied())
        .output()
        .expect("run the test again");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    false
}

/// git folds the letters of the system's language only: with one that is not UTF-8 `perché` did
/// not find `PERCHÉ`.
#[test]
fn graph_filter_search__letters_with_accents_match_whatever_the_system_s_language() {
    if !in_a_process_with(
        "graph_filter_search__letters_with_accents_match_whatever_the_system_s_language",
        &[("LC_ALL", "C"), ("LANG", "C")],
    ) {
        return;
    }
    let repo = TestRepo::with(
        "accents",
        &[
            made("PERCHÉ no"),
            made("perché sì"),
            made("author").by("Élodie Ça", "elodie@example.invalid"),
        ],
    );
    assert_eq!(repo.found("perché"), ["PERCHÉ no", "perché sì"]);
    assert_eq!(repo.found("élodie"), ["author"]);
    // As the guide says, an accent left out is not the same letter.
    assert_eq!(repo.found("perche"), Vec::<String>::new());
}

#[test]
fn graph_filter_search__a_message_in_another_encoding_is_found_by_its_text() {
    let repo = TestRepo::with("encodings", &[made("base")]);
    repo.git(&["config", "i18n.commitEncoding", "ISO-8859-1"]);
    let file = repo.0.join("message");
    std::fs::write(&file, b"perch\xe9\n\ncorpo citt\xe0\n").expect("write the message");
    let file = file.to_str().expect("UTF-8");
    repo.git(&["commit", "-q", "--allow-empty", "-F", file]);
    assert_eq!(repo.found("PERCHÉ"), ["perché"]);
    assert_eq!(repo.found("author:test città"), ["perché"]);
}

#[test]
fn graph_filter_search__a_hash_outside_the_graph_is_found_and_said() {
    let repo = TestRepo::with("outside", &[made("base")]);
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    let lost = repo.git(&["commit-tree", &tree, "-p", "HEAD", "-m", "lost work"]);
    let file = repo.git(&["rev-parse", "HEAD:src/main.txt"]);
    let state = repo.search(&lost[..12]);
    assert_eq!(subjects(&state), ["lost work"]);
    assert_eq!(state.search.expect("a search").outside, 1);
    assert_eq!(
        state.rows[0].description,
        "Not in the commits the graph shows"
    );
    // By the hash of an annotated tag's own object too.
    repo.git(&["tag", "-a", "-m", "release", "outside-1", &lost]);
    let tag = repo.git(&["rev-parse", "outside-1"]);
    repo.git(&["tag", "-d", "outside-1"]);
    assert_eq!(repo.found(&tag), ["lost work"]);
    // One whose commit the graph shows is not outside.
    repo.git(&["tag", "-a", "-m", "release", "shown-1", "HEAD"]);
    let state = repo.search(&repo.git(&["rev-parse", "shown-1"]));
    assert_eq!(subjects(&state), ["base"]);
    assert_eq!(state.search.expect("a search").outside, 0);
    // Nor is one inside for the tag on it, when the graph shows another branch alone.
    repo.git(&["tag", "elsewhere", &lost]);
    let solo = Scope::Refs {
        refs: vec!["refs/heads/main".to_string()],
    };
    let state = repo.search_in(&lost, 1000, Some(&solo));
    assert_eq!(state.search.expect("a search").outside, 1);
    repo.git(&["tag", "-d", "elsewhere"]);
    // Too short to be a hash looked for elsewhere, a file's hash, and one the graph shows.
    assert_eq!(repo.found(&lost[..5]), Vec::<String>::new());
    assert_eq!(repo.found(&file), Vec::<String>::new());
    let shown = repo.search(&repo.git(&["rev-parse", "HEAD"]));
    assert_eq!(subjects(&shown), ["base"]);
    assert_eq!(shown.search.expect("a search").outside, 0);
}

/// A commit asked for by its hash is the first found, given before the walk comes to it; how many are
/// found, and where the graph has it, are those of the walk.
#[test]
fn graph_filter_search__a_commit_asked_for_by_its_hash_is_the_first_found() {
    if !in_a_process_with(
        "graph_filter_search__a_commit_asked_for_by_its_hash_is_the_first_found",
        &[],
    ) {
        return;
    }
    let repo = long_history("by_hash");
    let old = repo.git(&["rev-list", "--max-parents=0", "HEAD"]);
    // One above it speaks of it.
    let said = format!("goes back to {}", &old[..10]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", &said]);
    let view = GraphView::of(&repo.state(None));
    for in_process in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        let query = CommitSearchQuery::parse(&old[..10]);
        let never = std::sync::atomic::AtomicBool::new(false);
        let mut news: Vec<Found> = Vec::new();
        search(repo.root(), &query, &view, 500, &never, &mut |found| {
            news.push(found);
        })
        .expect("search");
        let first = &news[0];
        assert_eq!(
            (first.walked, first.hits.len()),
            (0, 1),
            "in process {in_process}"
        );
        assert_eq!(first.rows[0].hash, old);
        let found: Vec<&str> = (news.iter())
            .flat_map(|found| found.rows.iter().map(|row| row.subject.as_str()))
            .collect();
        assert_eq!(
            found[1..],
            [said.as_str()],
            "once each, in process {in_process}"
        );

        let (found, answer) = repo.look(&old[..10], 500, &view);
        assert_eq!((found.hits.len(), answer.outside()), (2, 0));
        // A row further down than all the others, as the walk counted them.
        let place = found.hits.place(0);
        assert_eq!(place, HitPlace::Down(answer.walked - 1));
        assert_eq!(found.hits.place(1), HitPlace::Down(0));
        // In capitals, and whole.
        let whole = repo.look(&old.to_uppercase(), 500, &view).0;
        assert_eq!(whole.rows[0].hash, old);
    }
}

/// No git a search, whatever it asks; where git reads the history, one.
#[test]
fn graph_filter_search__a_search_starts_no_git_and_one_where_git_reads_the_history() {
    if !in_a_process_with(
        "graph_filter_search__a_search_starts_no_git_and_one_where_git_reads_the_history",
        &[],
    ) {
        return;
    }
    let repo = with_a_mailmap();
    let view = GraphView::of(&repo.state(None));
    for on in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(on);
        for query in ["one", "author:nuovo two", "since:2020-01-01 /o/", "dead"] {
            ctrlgit_core::clear_git_command_log();
            repo.look(query, 500, &view);
            let ran: Vec<String> = ctrlgit_core::get_git_command_log()
                .into_iter()
                .map(|entry| entry.command)
                .collect();
            assert_eq!(ran.len(), usize::from(!on), "{query}: {ran:?}");
            assert!(ran.iter().all(|ran| ran.contains("log -z")), "{ran:?}");
        }
    }
}

/// In solo a stash is in the graph when the commit it was made on is: the search finds it then,
/// and never the commits git keeps inside it.
#[test]
fn graph_filter_search__a_stash_is_found_where_the_graph_shows_it() {
    let repo = TestRepo::with("stashes", &[made("base")]);
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "side work"]);
    std::fs::write(repo.0.join("src/main.txt"), "edited\n").expect("edit");
    repo.git(&["stash", "push", "-q", "-m", "okapi"]);
    let solo = |branch: &str| Scope::Refs {
        refs: vec![format!("refs/heads/{branch}")],
    };
    assert_eq!(repo.found("okapi"), ["On side: okapi"]);
    assert_eq!(repo.found("\"index on\""), Vec::<String>::new());
    let found = |scope: Scope| subjects(&repo.search_in("okapi", 1000, Some(&scope)));
    assert_eq!(found(solo("side")), ["On side: okapi"]);
    assert_eq!(found(solo("main")), Vec::<String>::new());
}

/// With a path and a branch alone, a stash is found when it changes something of the path, as the graph
/// shows it, and not for the commit it was made on.
#[test]
fn graph_filter_search__a_stash_of_a_solo_is_found_under_a_path_only_when_it_changes_it() {
    let repo = TestRepo::with("solo_path_stash", &[made("okapi base")]);
    std::fs::write(repo.0.join("other.txt"), "x\n").expect("write");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "other"]);
    let solo = solo_main();
    let filter = Filter::Path {
        path: "src".to_string(),
        renamed_from: Vec::new(),
    };
    let config = CtrlGitConfig::default();
    // Made on a commit the path leaves out, neither would be in the graph.
    repo.git(&["checkout", "-q", "-B", "main", "HEAD~1"]);
    for (file, there) in [("other.txt", false), ("src/main.txt", true)] {
        std::fs::write(repo.0.join(file), "edited\n").expect("edit");
        repo.git(&["add", "-A"]);
        std::fs::write(repo.0.join(file), "edited again\n").expect("edit");
        repo.git(&["stash", "push", "-q", "-m", "okapi work"]);
        let state = || {
            assemble_repo_state(repo.root(), 10, Some(&filter), Some(&solo), &config).expect("read")
        };
        let mut wanted = vec!["okapi base".to_string()];
        wanted.extend(there.then(|| "On main: okapi work".to_string()));
        let sorted = |state: RepoState| {
            let mut subjects = subjects(&state);
            subjects.sort_by_key(|subject| subject != "okapi base");
            subjects
        };
        assert_eq!(sorted(state()), wanted, "the graph, {file}");
        let found = repo.searched("okapi", 1000, state());
        assert_eq!(sorted(found), wanted, "the search, {file}");
        repo.git(&["stash", "drop", "-q"]);
    }
}

#[test]
fn graph_filter_search__with_a_path_only_its_commits_are_searched() {
    let repo = TestRepo::with("path", &[made("okapi one")]);
    std::fs::write(repo.0.join("other.txt"), "x\n").expect("write");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "okapi two"]);
    let filter = Filter::Path {
        path: "other.txt".to_string(),
        renamed_from: Vec::new(),
    };
    let config = CtrlGitConfig::default();
    let state = assemble_repo_state(repo.root(), 10, Some(&filter), None, &config).expect("read");
    let state = repo.searched("okapi", 1000, state);
    assert_eq!(subjects(&state), ["okapi two"]);
}

/// On a branch with no commit yet, the others are searched, whatever is hidden.
#[test]
fn graph_filter_search__a_branch_with_no_commit_yet_does_not_fail_it() {
    let repo = TestRepo::with("unborn", &[made("okapi one")]);
    repo.git(&["branch", "hidden"]);
    repo.git(&["checkout", "-q", "--orphan", "fresh"]);
    let muted = Scope::Muted {
        visible_refs: Vec::new(),
        muted_branches: vec!["hidden".to_string()],
        muted_tags: Vec::new(),
        muted_stashes: Vec::new(),
        hide_tags: false,
        hide_stashes: false,
    };
    // A branch in solo that is gone: `HEAD` is walked instead, and finds nothing.
    let gone = Scope::Refs {
        refs: vec!["refs/heads/gone".to_string()],
    };
    for (scope, found) in [
        (None, 1),
        (Some(&muted), 1),
        (Some(&Scope::Current), 0),
        (Some(&gone), 0),
    ] {
        let state = repo.search_in("okapi", 1000, scope);
        assert_eq!(state.search.as_ref().expect("a search").error, None);
        assert_eq!(state.rows.len(), found, "{scope:?}");
    }
}

#[test]
fn graph_filter_search__where_a_commit_is_down_the_history() {
    use ctrlgit_core::repo::{CommitDown, GraphView};
    let commits: Vec<Made> = (0..30).map(|n| made(&format!("work {n}"))).collect();
    let repo = TestRepo::with("down", &commits);
    let hash = |rev: &str| repo.git(&["rev-parse", rev]);
    let read = |scope: Option<&Scope>, first_parent: bool| {
        let mut config = CtrlGitConfig::default();
        if first_parent {
            config.graph_first_parent.insert(repo.root().to_string());
        }
        assemble_repo_state(repo.root(), 1000, None, scope, &config).expect("read")
    };
    let down = |state: &RepoState, hash: &str, most: usize| {
        GraphView::of(state)
            .commit_down(
                repo.root(),
                hash,
                most,
                &std::sync::atomic::AtomicBool::new(false),
            )
            .expect("asked")
    };
    let state = read(None, false);
    assert_eq!(down(&state, &hash("main"), 100), CommitDown::After(0));
    assert_eq!(down(&state, &hash("main~29"), 30), CommitDown::After(29));
    assert_eq!(down(&state, &hash("main~29"), 29), CommitDown::Farther);
    // A recent fix on an old branch is near the top, however many commits it does not have.
    repo.git(&["checkout", "-q", "-b", "old-release", "main~28"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "hotfix"]);
    let hotfix = hash("HEAD");
    std::fs::write(repo.0.join("src/main.txt"), "edited\n").expect("edit");
    repo.git(&["commit", "-qam", "kept by a stash alone"]);
    let kept = hash("HEAD");
    std::fs::write(repo.0.join("src/main.txt"), "edited again\n").expect("edit");
    repo.git(&["stash", "push", "-q", "-m", "over it"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["merge", "-q", "-s", "ours", "-m", "merged", "old-release"]);
    repo.git(&["branch", "-D", "old-release"]);
    let rows_and_down = |state: &RepoState, of: &str| {
        // The commits git keeps inside a stash are walked and not shown.
        let row = state.rows.iter().position(|row| row.hash == of);
        (row, down(state, of, 1000))
    };
    for state in [read(None, false), read(None, true)] {
        for of in [&hotfix, &kept, &hash("main~30")] {
            match rows_and_down(&state, of) {
                (Some(row), CommitDown::After(before)) => {
                    assert!((row..=row + 2).contains(&before), "{row} {before}");
                }
                (None, CommitDown::NotShown) => {}
                other => panic!("{other:?}"),
            }
        }
    }
    // The merge gone too, only the stash holds them.
    let gone_merge = hash("HEAD");
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let state = read(None, false);
    let by_a_stash = GraphView::of(&state).is_held(repo.root(), &kept);
    assert!(by_a_stash.expect("asked"));
    assert!(matches!(down(&state, &kept, 1000), CommitDown::After(_)));
    let solo = Scope::Refs {
        refs: vec!["refs/heads/main".to_string()],
    };
    let state = read(Some(&solo), false);
    assert_eq!(down(&state, &kept, 1000), CommitDown::NotShown);
    // Merged, with no name of its own: the first-parent history passes it by.
    repo.git(&["merge", "-q", "-s", "ours", "-m", "merged again", &kept]);
    repo.git(&["stash", "drop", "-q"]);
    assert_eq!(down(&read(None, true), &kept, 1000), CommitDown::NotShown);
    let held = |state: &RepoState, hash: &str| GraphView::of(state).is_held(repo.root(), hash);
    for state in [read(None, true), read(Some(&solo), false)] {
        assert!(
            held(&state, &kept).expect("asked"),
            "it is a parent of main's"
        );
        assert!(!held(&state, &gone_merge).expect("asked"));
    }
    assert!(!held(&state, &"1".repeat(40)).expect("asked"), "pruned");
    // A stash dropped and pruned since the references were read.
    let mut before = read(None, false);
    before.stashes.push(ctrlgit_core::types::Stash {
        r#ref: "stash@{0}".into(),
        hash: "2".repeat(40),
        parent_hash: None,
        snapshot_parents: Vec::new(),
        message: "gone".into(),
        date: 0,
    });
    assert!(held(&before, &kept).expect("asked"));
    assert!(!held(&before, &gone_merge).expect("asked"));
    // Several at once: each as by itself.
    let pruned = "1".repeat(40);
    let view = GraphView::of(&state);
    for asked in [
        vec![kept.clone(), gone_merge.clone(), hash("main~5")],
        vec![gone_merge.clone(), pruned.clone(), kept.clone()],
        vec![pruned.clone()],
        vec![kept.clone()],
    ] {
        let alone = asked
            .iter()
            .filter(|one| !held(&state, one).expect("asked"));
        let alone: std::collections::HashSet<String> = alone.cloned().collect();
        let lost = view.not_held(repo.root(), &asked).expect("asked");
        assert_eq!(lost, alone, "{asked:?}");
    }
    assert!(matches!(
        down(&read(None, false), &kept, 1000),
        CommitDown::After(_)
    ));
}

/// Under a path and *First-Parent History* together git lists other commits when it is not asked for
/// their parents, which the graph is read with: a commit the graph has was not found in it.
#[test]
fn graph_first_parent__a_commit_of_a_path_is_found_where_the_graph_has_it() {
    use ctrlgit_core::repo::CommitDown;
    let repo = TestRepo::new("first_parent_path");
    // Each commit's parents, and what it writes in the folder.
    let commits: [(&[usize], u8); 7] = [
        (&[], 2),
        (&[1], 2),
        (&[2, 1], 3),
        (&[3], 2),
        (&[4], 2),
        (&[4, 2], 0),
        (&[1, 5], 1),
    ];
    let mut made: Vec<String> = Vec::new();
    for (n, (parents, src)) in commits.iter().enumerate() {
        std::fs::create_dir_all(repo.0.join("src")).expect("create folder");
        std::fs::write(repo.0.join("src/a.txt"), format!("{src}\n")).expect("write");
        std::fs::write(repo.0.join("other.txt"), format!("{n}\n")).expect("write");
        repo.git(&["add", "-A"]);
        let tree = repo.git(&["write-tree"]);
        let subject = format!("c{}", n + 1);
        let mut args = vec!["commit-tree", &tree, "-m", &subject];
        for parent in *parents {
            args.extend(["-p", &made[parent - 1]]);
        }
        let date = format!("{} +0000", T0 + n as i64);
        let id = repo.git_with(&args, &[("GIT_COMMITTER_DATE", &date)]);
        made.push(id);
    }
    repo.git(&["update-ref", "refs/heads/main", &made[6]]);
    repo.git(&["update-ref", "refs/heads/side", &made[5]]);
    repo.git(&["reset", "-q", "--hard"]);
    let filter = Filter::Path {
        path: "src".to_string(),
        renamed_from: Vec::new(),
    };
    for first_parent in [true, false] {
        let mut config = CtrlGitConfig::default();
        if first_parent {
            config.graph_first_parent.insert(repo.root().to_string());
        }
        let state =
            assemble_repo_state(repo.root(), 100, Some(&filter), None, &config).expect("read");
        assert!(state.rows.len() > 3, "{:?}", subjects(&state));
        for (at, row) in state.rows.iter().enumerate() {
            let down = GraphView::of(&state)
                .commit_down(
                    repo.root(),
                    &row.hash,
                    100,
                    &std::sync::atomic::AtomicBool::new(false),
                )
                .expect("asked");
            assert_eq!(
                down,
                CommitDown::After(at),
                "{}, first parents: {first_parent}",
                row.subject
            );
        }
    }
}

/// Stopping a search ends git and the read, whatever is left to look at.
#[test]
fn graph_filter_search__a_search_stopped_ends_at_once() {
    let commits: Vec<Made> = (0..60_000).map(|n| made(&format!("work {n}"))).collect();
    let repo = TestRepo::with("stopped", &commits);
    let view = GraphView::of(&repo.state(None));
    let query = CommitSearchQuery::parse("nothing has this");
    let stop = std::sync::atomic::AtomicBool::new(false);
    let look = || search(repo.root(), &query, &view, 500, &stop, &mut |_| {});
    let start = std::time::Instant::now();
    look().expect("not stopped");
    let whole = start.elapsed();
    std::thread::scope(|scope| {
        let searching = scope.spawn(|| {
            let start = std::time::Instant::now();
            (look(), start.elapsed())
        });
        std::thread::sleep(whole / 4);
        stop.store(true, Ordering::Relaxed);
        let (ended, took) = searching.join().expect("the search");
        let error = ended.map(|_| ()).expect_err("stopped").to_string();
        assert!(ctrlgit_core::git::exec::is_cancelled(&error), "{error}");
        assert!(took < whole, "{took:?} of {whole:?}");
    });
}

/// A small generator (xorshift): the same cases on every machine.
struct Cases(u64);

impl Cases {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn one_of<'a, T: ?Sized>(&mut self, of: &[&'a T]) -> &'a T {
        of[self.below(of.len())]
    }
}

const WORDS: [&str; 12] = [
    "usb", "fix", "FIX", "perché", "PERCHÉ", "[WIP]", "a.b*c", "dead", "beef", "login", "hub:",
    "5\"",
];
const PEOPLE: [(&str, &str); 5] = [
    ("Ana Rossi", "ana@example.invalid"),
    ("Vecchio Nome", "vecchio@example.invalid"),
    ("Élodie Fix", "ELODIE@example.invalid"),
    ("usb", "login@example.invalid"),
    ("Bruno", "shared@example.invalid"),
];

fn generated(cases: &mut Cases) -> TestRepo {
    let text = |cases: &mut Cases, most: usize| {
        let words: Vec<&str> = (0..=cases.below(most))
            .map(|_| cases.one_of(&WORDS))
            .collect();
        words.join(" ")
    };
    let commits: Vec<Made> = (0..120)
        .map(|_| {
            let subject = text(cases, 4);
            let body = match cases.below(3) {
                0 => String::new(),
                1 => format!("\n\n{}", text(cases, 5)),
                _ => format!("\n\n{}\n{}\n", text(cases, 3), text(cases, 3)),
            };
            let (name, email) = PEOPLE[cases.below(PEOPLE.len())];
            made(&format!("{subject}{body}"))
                .by(name, email)
                .on(T0 + cases.below(400) as i64 * DAY)
        })
        .collect();
    let repo = TestRepo::with("generated", &commits);
    repo.git(&["branch", "fix/usb", "main~7"]);
    repo.git(&["tag", "login-1.0", "main~20"]);
    std::fs::write(
        repo.0.join(".mailmap"),
        "Nuovo Nome <nuovo@example.invalid> <VECCHIO@example.invalid>\n\
         Hub <hub@example.invalid> bruno <shared@example.invalid>\n",
    )
    .expect("write .mailmap");
    repo
}

/// The two searches ask one question: among the commits loaded, the funnel finds what *Find*
/// finds, and besides only commits found by their body or by the name of a branch or a tag.
#[test]
fn graph_find__finds_what_the_funnel_finds_but_for_bodies_and_names_of_refs() {
    let mut cases = Cases(0x9E37_79B9_7F4A_7C15);
    let mut found_by_both = 0;
    for _ in 0..3 {
        let repo = generated(&mut cases);
        let loaded = assemble_repo_state(repo.root(), 1000, None, None, &CtrlGitConfig::default())
            .expect("read");
        assert!(!loaded.has_more);
        let hash = &loaded.rows[5].hash;
        // One git for all: a process each is minutes on Windows.
        let log = repo.git(&["log", "--branches", "--tags", "--format=%x01%H%x02%b"]);
        let bodies: std::collections::HashMap<&str, String> = log
            .split('\x01')
            .filter_map(|commit| commit.split_once('\x02'))
            .map(|(hash, body)| (hash, body.split_whitespace().collect::<Vec<_>>().join(" ")))
            .collect();
        for _ in 0..60 {
            let mut parts = Vec::new();
            for _ in 0..=cases.below(2) {
                parts.push(match cases.below(9) {
                    0 => format!(
                        "author:{}",
                        cases.one_of(&["ana", "NUOVO", "vecchio@", "fix"])
                    ),
                    1 => format!("since:{}", day(T0 + cases.below(400) as i64 * DAY)),
                    2 => format!("until:{}", day(T0 + cases.below(400) as i64 * DAY)),
                    3 => format!(
                        "regex:{}",
                        cases.one_of(&[r"^\S+$", "^usb", "fix$", r"(usb|hub)\W", "@example"])
                    ),
                    4 => format!(
                        "\"{} {}\"",
                        cases.one_of(&WORDS[..9]),
                        cases.one_of(&WORDS[..9])
                    ),
                    5 => hash[..4 + cases.below(8)].to_string(),
                    _ => cases.one_of(&WORDS).to_string(),
                });
            }
            let query = parts.join(" ");
            let parsed = CommitSearchQuery::parse(&query);
            assert_eq!(parsed.problem(), None, "{query}");
            let mut find: Vec<&str> = parsed
                .rows_found(&loaded.rows, &loaded.mailmap)
                .into_iter()
                .map(|row| row.hash.as_str())
                .collect();
            find.sort_unstable();
            let funnel = repo.search(&query);
            let mut same: Vec<&str> = Vec::new();
            for row in &funnel.rows {
                // The rows the funnel found say so when it was by what the graph's row lacks.
                let body = &bodies[row.hash.as_str()];
                let why = &row.description;
                let by_body = !why.is_empty() && body.contains(why.as_str());
                let by_name = ["main", "fix/usb", "login-1.0"]
                    .iter()
                    .any(|name| why.split(" · ").any(|place| place == *name));
                if find.contains(&row.hash.as_str()) {
                    same.push(&row.hash);
                } else {
                    assert!(
                        by_body || by_name || why.contains(" · "),
                        "{query}: {} found by {why:?}",
                        row.subject
                    );
                }
            }
            same.sort_unstable();
            assert_eq!(same, find, "{query}");
            found_by_both += same.len();
        }
    }
    assert!(found_by_both > 250, "too few to tell: {found_by_both}");
}

/// Where git asks the same question (one word without accents, in a message or as an author; one
/// regular expression), the answers are the same.
#[test]
fn graph_filter_search__one_word_finds_what_git_finds() {
    let mut cases = Cases(0xD1B5_4A32_D192_ED03);
    let repo = generated(&mut cases);
    // The names of the refs are not git's to look at.
    repo.git(&["branch", "-D", "fix/usb"]);
    repo.git(&["tag", "-d", "login-1.0"]);
    let git = |options: &[&str]| -> Vec<String> {
        let mut args = vec!["log", "-i", "--format=%H", "main"];
        args.extend(options);
        repo.git(&args).lines().map(str::to_string).collect()
    };
    let ours = |query: &str| -> Vec<String> {
        let mut found: Vec<String> = repo
            .search(query)
            .rows
            .iter()
            .map(|r| r.hash.clone())
            .collect();
        found.sort();
        found
    };
    for word in [
        "usb", "fix", "[WIP]", "a.b*c", "login", "hub:", "nuovo", "5\"",
    ] {
        let mut expected = git(&["-F", &format!("--grep={word}")]);
        // `.mailmap`'s names, then the ones in the commits.
        expected.extend(git(&["-F", &format!("--author={word}")]));
        expected.extend(git(&["-F", "--no-mailmap", &format!("--author={word}")]));
        expected.sort();
        expected.dedup();
        assert!(!expected.is_empty(), "{word}");
        assert_eq!(ours(word), expected, "{word}");
    }
    for pattern in [r"^usb.*fix$", "fix( |$)", r"^\[wip\]", "usb (fix|login)"] {
        let mut expected = git(&["-E", &format!("--grep={pattern}")]);
        expected.extend(git(&["-E", &format!("--author={pattern}")]));
        expected.sort();
        expected.dedup();
        assert_eq!(ours(&format!("/{pattern}/")), expected, "{pattern}");
    }
}

/// The names *Find* takes from `.mailmap` are git's, whatever the file.
#[test]
fn graph_find__the_mailmap_is_read_as_git_reads_it() {
    let mut cases = Cases(0xA076_1D64_78BD_642F);
    let repo = TestRepo::with("mailmap_generated", &[made("one")]);
    repo.git(&["config", "mailmap.file", "more-names"]);
    let names = ["Ana", "ana", "Bruno B", "ÉLODIE", "", "  Zoe  "];
    let emails = ["a@x", "A@X", "b@x", "É@x", "", " a@x "];
    for _ in 0..60 {
        let mut file = |lines: usize| {
            let mut text = String::new();
            for _ in 0..lines {
                let mut who = || format!("{}<{}>", cases.one_of(&names), cases.one_of(&emails));
                let (one, two) = (who(), who());
                text.push_str(&match cases.below(7) {
                    0 => one,
                    1 => format!("{one} {two} # said"),
                    2 => format!("# {one}"),
                    3 => format!(" {one}{two}\r"),
                    4 => "no address".to_string(),
                    _ => format!("{one} {two}"),
                });
                text.push('\n');
            }
            text
        };
        let (own, more) = (file(4), file(2));
        std::fs::write(repo.0.join(".mailmap"), &own).expect("write .mailmap");
        std::fs::write(repo.0.join("more-names"), &more).expect("write more-names");
        let map = assemble_repo_state(repo.root(), 10, None, None, &CtrlGitConfig::default())
            .expect("read")
            .mailmap;
        let people: Vec<(&str, &str)> = ["Ana", "BRUNO B", "élodie", "Zoe"]
            .into_iter()
            .flat_map(|name| ["a@x", "B@x", "É@x", "none@x"].map(|email| (name, email)))
            .collect();
        let mut args = vec!["check-mailmap".to_string()];
        args.extend(
            people
                .iter()
                .map(|(name, email)| format!("{name} <{email}>")),
        );
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let git = repo.git(&args);
        let ours: Vec<String> = people
            .iter()
            .map(|(name, email)| match map.mapped(name, email) {
                Some((name, email)) => format!("{name} <{email}>"),
                None => format!("{name} <{email}>"),
            })
            .collect();
        assert_eq!(
            ours,
            git.lines().collect::<Vec<_>>(),
            "{own:?} then {more:?}"
        );
    }
}

/// A history of merges, dates out of order and texts in several encodings, with branches, tags and
/// stashes, to ask the same questions of the two engines and before and after it moves.
struct Tangle {
    repo: TestRepo,
    cases: Cases,
    /// Counts the marks of the stream: a commit is told from another by its message too.
    made: usize,
    dates: Dates,
}

/// How the commits of a [`Tangle`] are dated.
#[derive(Clone, Copy, PartialEq)]
enum Dates {
    /// Some after their children, some of the same second.
    Any,
    /// Some after their children, no two of the same second.
    Apart,
    /// All after their parents, or of the same second.
    InOrder,
}

impl Tangle {
    fn new(seed: u64) -> Self {
        Self::dated(seed, Dates::Any)
    }

    fn dated(seed: u64, dates: Dates) -> Self {
        let repo = TestRepo::new("tangle");
        std::fs::write(
            repo.0.join(".mailmap"),
            "Nuovo Nome <nuovo@example.invalid> <VECCHIO@example.invalid>\n",
        )
        .expect("write .mailmap");
        let mut tangle = Self {
            repo,
            cases: Cases(seed),
            made: 0,
            dates,
        };
        let commits = 60 + tangle.cases.below(200);
        tangle.grow(commits, &["main", "side", "fix/usb", "perché"]);
        tangle.repo.git(&["reset", "-q", "--hard"]);
        tangle
    }

    /// The date of a commit made now.
    fn date(&mut self) -> i64 {
        let any = T0 + self.cases.below(40) as i64 * DAY / 4;
        match self.dates {
            Dates::Any => any,
            Dates::Apart => any + self.made as i64,
            Dates::InOrder => T0 + (self.made / 3) as i64 * 60,
        }
    }

    /// `git` making a commit, dated [`Self::date`].
    fn commit(&mut self, args: &[&str]) {
        let date = format!("@{} +0000", self.date());
        self.made += 1;
        self.repo.git_with(
            args,
            &[("GIT_COMMITTER_DATE", &date), ("GIT_AUTHOR_DATE", &date)],
        );
    }

    /// `count` commits on `branches`, one after the other or merged, with `git fast-import`.
    fn grow(&mut self, count: usize, branches: &[&str]) {
        let mut stream: Vec<u8> = Vec::new();
        let known: Vec<String> = self
            .repo
            .git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
            .lines()
            .map(str::to_string)
            .collect();
        let mut begun: Vec<&str> = branches
            .iter()
            .copied()
            .filter(|branch| known.iter().any(|known| known == branch))
            .collect();
        let before = begun.clone();
        for _ in 0..count {
            self.made += 1;
            let branch = if begun.is_empty() {
                branches[0]
            } else {
                self.cases.one_of(branches)
            };
            let text = |cases: &mut Cases, most: usize| {
                let words: Vec<&str> = (0..=cases.below(most))
                    .map(|_| cases.one_of(&WORDS))
                    .collect();
                words.join(" ")
            };
            let mut message = text(&mut self.cases, 4);
            if self.cases.below(2) == 0 {
                message.push_str(&format!(
                    "\n\n{}\n{}",
                    text(&mut self.cases, 5),
                    text(&mut self.cases, 5)
                ));
            }
            // Its message in UTF-8, in ISO-8859-1, which is read in process, or in an encoding
            // git converts.
            let (encoding, bytes): (Option<&str>, Vec<u8>) = match self.cases.below(12) {
                0 | 1 => (
                    Some("ISO-8859-1"),
                    message
                        .chars()
                        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                        .collect(),
                ),
                2 => (
                    Some("ISO-8859-2"),
                    message
                        .chars()
                        .map(|c| {
                            if c == 'é' {
                                0xe9
                            } else {
                                u8::try_from(u32::from(c)).unwrap_or(b'?')
                            }
                        })
                        .collect(),
                ),
                _ => (None, message.into_bytes()),
            };
            let (name, email) = PEOPLE[self.cases.below(PEOPLE.len())];
            let (authored, committed) = (self.date(), self.date());
            write!(
                stream,
                "commit refs/heads/{branch}\nmark :{}\nauthor {name} <{email}> {authored} +0000\n\
                 committer Ctrl Git <c@example.invalid> {committed} +0000\n",
                self.made
            )
            .expect("write");
            if let Some(encoding) = encoding {
                writeln!(stream, "encoding {encoding}").expect("write");
            }
            writeln!(stream, "data {}", bytes.len()).expect("write");
            stream.extend_from_slice(&bytes);
            stream.push(b'\n');
            if before.contains(&branch) {
                // Goes on from where the repository has it, once.
                if !began_in(&stream, branch) {
                    writeln!(stream, "from refs/heads/{branch}^0").expect("write");
                }
            } else if !begun.contains(&branch) && !begun.is_empty() {
                writeln!(stream, "from refs/heads/{}", self.cases.one_of(&begun)).expect("write");
            }
            if begun.contains(&branch) && self.cases.below(5) == 0 {
                let other = self.cases.one_of(&begun);
                if other != branch {
                    writeln!(stream, "merge refs/heads/{other}").expect("write");
                }
            }
            if !begun.contains(&branch) {
                begun.push(branch);
            }
            write!(
                stream,
                "M 100644 inline {branch}.txt\ndata 2\n{}\n\n",
                self.made % 10
            )
            .expect("write");
        }
        let mut child = common::git()
            .args(["fast-import", "--quiet", "--force", "--date-format=raw"])
            .current_dir(&self.repo.0)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("start git fast-import");
        let mut input = child.stdin.take().expect("its input");
        input.write_all(&stream).expect("feed git fast-import");
        drop(input);
        assert!(child.wait().expect("wait for git fast-import").success());
    }

    fn question(&mut self) -> String {
        let cases = &mut self.cases;
        let mut parts = Vec::new();
        for _ in 0..=cases.below(3) {
            parts.push(match cases.below(8) {
                0 => format!(
                    "author:{}",
                    cases.one_of(&["ana", "NUOVO", "vecchio@", "fix", "élodie"])
                ),
                1 => format!("since:{}", day(T0 + cases.below(10) as i64 * DAY)),
                2 => format!("until:{}", day(T0 + cases.below(10) as i64 * DAY)),
                3 => format!(
                    "regex:{}",
                    cases.one_of(&[r"^\S+$", "^usb", "fix$", "perch.$"])
                ),
                4 => format!(
                    "\"{} {}\"",
                    cases.one_of(&WORDS[..9]),
                    cases.one_of(&WORDS[..9])
                ),
                _ => cases.one_of(&WORDS).to_string(),
            });
        }
        parts.join(" ")
    }

    fn scopes(&self) -> Vec<Option<Scope>> {
        let muted = |branches: &[&str], hide_tags, hide_stashes| Scope::Muted {
            visible_refs: Vec::new(),
            muted_branches: branches.iter().map(|b| b.to_string()).collect(),
            muted_tags: Vec::new(),
            muted_stashes: Vec::new(),
            hide_tags,
            hide_stashes,
        };
        vec![
            None,
            Some(Scope::Refs {
                refs: vec!["refs/heads/side".to_string()],
            }),
            Some(muted(&["side", "perché"], false, true)),
            Some(muted(&["main"], true, false)),
            Some(Scope::From {
                commit: self.repo.git(&["rev-parse", "main~3"]),
            }),
        ]
    }

    fn stash(&mut self) {
        let text = format!("edited {}\n", self.made);
        std::fs::write(self.repo.0.join("main.txt"), text).expect("edit");
        let message = self.cases.one_of(&["usb work", "fix"]).to_string();
        self.commit(&["stash", "push", "-q", "-m", &message]);
    }
}

/// Whether `stream` has a commit of `branch` that goes on from the repository's.
fn began_in(stream: &[u8], branch: &str) -> bool {
    let from = format!("from refs/heads/{branch}^0\n");
    stream.windows(from.len()).any(|w| w == from.as_bytes())
}

/// Read in process and by git, the same question finds the same commits, in the same order and with
/// the same words beside them: several words, encodings, solo, hidden branches, first parents,
/// stashes, the history from a commit.
#[test]
fn graph_filter_search__in_process_and_git_find_the_same_commits() {
    if !in_a_process_with(
        "graph_filter_search__in_process_and_git_find_the_same_commits",
        &[],
    ) {
        return;
    }
    let mut compared = 0;
    for seed in 1..=6 {
        let mut tangle = Tangle::new(0x9E37_79B9_7F4A_7C15 ^ (seed << 20));
        tangle.stash();
        tangle.stash();
        tangle.repo.git(&["tag", "login-1.0", "main~4"]);
        for scope in tangle.scopes() {
            for first_parent in [false, true] {
                let root = tangle.repo.root().to_string();
                let mut config = CtrlGitConfig::default();
                if first_parent {
                    config.graph_first_parent.insert(root.clone());
                }
                let state =
                    assemble_repo_state(&root, 10, None, scope.as_ref(), &config).expect("read");
                assert_eq!(state.first_parent, first_parent);
                let view = GraphView::of(&state);
                for _ in 0..8 {
                    let query = tangle.question();
                    let look = |on: bool| {
                        ctrlgit_core::git::inproc::set_enabled(on);
                        ctrlgit_core::clear_git_command_log();
                        let (found, answer) = tangle.repo.look(&query, 1000, &view);
                        assert_eq!(answer.error, None);
                        let walked = ctrlgit_core::get_git_command_log().iter().any(|ran| {
                            ran.command.contains("log -z") && !ran.command.contains("--no-walk")
                        });
                        assert_eq!(walked, !on, "{query}: read by the other engine");
                        (seen(&found.rows), found.hits, answer.walked)
                    };
                    let (inproc, git) = (look(true), look(false));
                    assert_eq!(inproc, git, "seed {seed}, {scope:?}: {query}");
                    compared += inproc.0.len();
                }
            }
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    assert!(compared > 2_000, "too few to tell: {compared}");
}

/// Many commits in an encoding only git converts are not a git process each block: git goes on with
/// the search from where they are too many, and what is found is the same.
#[test]
fn graph_filter_search__a_history_in_an_encoding_git_converts_is_searched_by_git_from_there() {
    if !in_a_process_with(
        "graph_filter_search__a_history_in_an_encoding_git_converts_is_searched_by_git_from_there",
        &[],
    ) {
        return;
    }
    let repo = TestRepo::new("encoded");
    let mut stream = Vec::new();
    for n in 0..6_000 {
        write!(
            stream,
            "commit refs/heads/main\nauthor A <a@example.invalid> {0} +0000\ncommitter A <a@example.invalid> {0} +0000\n\
             encoding ISO-8859-2\ndata 8\nperch\u{0}{1}\n",
            T0 + n,
            n % 2
        )
        .expect("write");
    }
    // The letter as ISO-8859-2 has it.
    stream
        .iter_mut()
        .filter(|b| **b == 0)
        .for_each(|b| *b = 0xe9);
    let mut child = common::git()
        .args(["fast-import", "--quiet"])
        .current_dir(&repo.0)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    child
        .stdin
        .take()
        .expect("its input")
        .write_all(&stream)
        .expect("feed it");
    assert!(child.wait().expect("wait").success());
    let view = GraphView::of(&repo.state(None));
    ctrlgit_core::clear_git_command_log();
    let (found, answer) = repo.look("PERCHÉ1", 500, &view);
    assert_eq!((found.hits.len(), answer.walked), (3_000, 6_000));
    let ran = ctrlgit_core::get_git_command_log().len();
    assert!(ran <= 12, "{ran} git processes");
    let places: Vec<HitPlace> = (0..3_000).map(|at| found.hits.place(at)).collect();
    assert_eq!(
        places,
        (0..3_000)
            .map(|n| HitPlace::Down(2 * n))
            .collect::<Vec<_>>()
    );
}

/// After each move of the history, what was found brought up to date is what a search of the whole
/// history finds: commits, amends, resets, branches made, renamed, moved and deleted, tags, stashes.
#[test]
fn graph_filter_search__catching_up_finds_what_a_whole_search_finds() {
    if !in_a_process_with(
        "graph_filter_search__catching_up_finds_what_a_whole_search_finds",
        &[],
    ) {
        return;
    }
    let (mut caught_up, mut again, mut changed) = (0, 0, 0);
    for seed in 1..=15 {
        // git tells what changed only where the dates are in order.
        let on = seed % 4 != 0;
        let dates = match seed % 3 != 0 || !on {
            true => Dates::InOrder,
            false => Dates::Apart,
        };
        let mut tangle = Tangle::dated(0xD1B5_4A32_D192_ED03 ^ (seed << 20), dates);
        tangle.stash();
        let scopes = tangle.scopes();
        let scope = &scopes[seed as usize % 5];
        let queries: Vec<String> = ["fix", "usb", "okapi", "perché author:ana"]
            .into_iter()
            .map(str::to_string)
            .chain([tangle.question()])
            .collect();
        ctrlgit_core::git::inproc::set_enabled(on);
        let view = GraphView::of(&tangle.repo.state(scope.as_ref()));
        let mut known: Vec<(Vec<Arc<Row>>, Hits, SearchAnswer)> = queries
            .iter()
            .map(|query| {
                let (found, answer) = tangle.repo.look(query, 20, &view);
                (found.rows, found.hits, answer)
            })
            .collect();
        for step in 0..14 {
            let n = tangle.made;
            let down = |tangle: &mut Tangle| format!("main~{}", tangle.cases.below(12));
            let what = match tangle.cases.below(13) {
                0 | 1 => {
                    let message = format!("okapi fix {n}\n\nusb");
                    tangle.commit(&["commit", "-q", "--allow-empty", "-m", &message]);
                    "commit"
                }
                2 => {
                    let message = format!("usb amended {n}");
                    tangle.commit(&["commit", "-q", "--allow-empty", "--amend", "-m", &message]);
                    "amend"
                }
                3 => {
                    tangle.repo.git(&["reset", "-q", "--hard", "HEAD~2"]);
                    "reset"
                }
                4 => {
                    let at = down(&mut tangle);
                    tangle.repo.git(&["branch", "-f", "okapi-branch", &at]);
                    "branch"
                }
                5 => {
                    let back = ["update-ref", "refs/heads/side", "side~1"];
                    tangle.repo.git(&back);
                    "a branch back by one"
                }
                6 => {
                    let git = |args: &[&str]| tangle.repo.git(args);
                    let there = git(&["for-each-ref", "refs/heads/fix/usb"]);
                    match there.is_empty() {
                        true => git(&["branch", "fix/usb", "main~5"]),
                        false => git(&["branch", "-D", "fix/usb"]),
                    };
                    "a branch deleted, or made"
                }
                7 => {
                    let at = down(&mut tangle);
                    tangle.repo.git(&["tag", "-f", "okapi-tag", &at]);
                    "tag"
                }
                8 => {
                    let git = |args: &[&str]| tangle.repo.git(args);
                    if !git(&["tag", "--list", "okapi-tag"]).is_empty() {
                        git(&["tag", "-d", "okapi-tag"]);
                    }
                    "tag deleted"
                }
                9 => {
                    tangle.stash();
                    "stash"
                }
                10 => {
                    if !tangle.repo.git(&["stash", "list"]).is_empty() {
                        tangle.repo.git(&["stash", "drop", "-q"]);
                    }
                    "stash dropped"
                }
                11 => {
                    if !tangle.repo.git(&["stash", "list"]).is_empty() {
                        let there = ["update-ref", "refs/heads/side", "stash@{0}"];
                        tangle.repo.git(&there);
                    }
                    "a branch on a stash"
                }
                _ => {
                    // As a fetch: older and newer than what is there.
                    let count = 5 + tangle.cases.below(20);
                    tangle.grow(count, &["perché", "fetched"]);
                    "fetch"
                }
            };
            tangle.made += 1;
            let view = GraphView::of(&tangle.repo.state(scope.as_ref()));
            for (query, known) in queries.iter().zip(&mut known) {
                let what = format!("seed {seed}, step {step}, {what}, {scope:?}: {query}");
                let parsed = CommitSearchQuery::parse(query);
                let never = std::sync::atomic::AtomicBool::new(false);
                let (rows, hits, answer) = known;
                let shown = rows.len().max(20);
                let caught = catch_up(
                    tangle.repo.root(),
                    &parsed,
                    (answer, hits),
                    &view,
                    shown,
                    &never,
                )
                .expect("catch up");
                let (whole, fresh) = tangle.repo.look(query, 1000, &view);
                let Some(caught) = caught else {
                    // A commit dated before its parent came, or left.
                    assert!(dates == Dates::Apart, "{what}: the whole history again");
                    *known = (whole.rows, whole.hits, fresh);
                    again += 1;
                    continue;
                };
                caught_up += 1;
                let hashes = |hits: &Hits| -> Vec<String> {
                    (0..hits.len()).map(|at| hits.hash(at)).collect()
                };
                // Two of the same second may stay as they were.
                let mut listed = [hashes(&caught.hits), hashes(&whole.hits)];
                if dates == Dates::InOrder {
                    let when = tangle
                        .repo
                        .git(&["log", "--all", "--reflog", "--format=%H %ct"]);
                    let when: HashMap<&str, &str> = when
                        .lines()
                        .filter_map(|line| line.split_once(' '))
                        .collect();
                    let [caught, whole] = &listed;
                    assert!(
                        (caught.iter().zip(whole))
                            .all(|(a, b)| when[a.as_str()] == when[b.as_str()]),
                        "{what}"
                    );
                    listed.iter_mut().for_each(|listed| listed.sort());
                }
                assert_eq!(listed[0], listed[1], "{what}");
                assert_eq!(caught.answer.walked, fresh.walked, "{what}");
                changed += usize::from(caught.hits != *hits);
                // The rows it did not have come with it, and each says what a new search says.
                let mut now = Vec::new();
                for at in 0..caught.hits.len().min(shown) {
                    let hash = caught.hits.hash(at);
                    let row = caught
                        .rows
                        .get(&hash)
                        .or(rows.iter().find(|row| row.hash == hash));
                    let Some(row) = row else { break };
                    let same = whole
                        .rows
                        .iter()
                        .find(|row| row.hash == hash)
                        .expect("found");
                    assert_eq!(
                        seen(std::slice::from_ref(row)),
                        seen(std::slice::from_ref(same)),
                        "{what}"
                    );
                    now.push(row.clone());
                }
                *known = (now, caught.hits, caught.answer);
            }
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    assert_eq!(caught_up + again, 15 * 14 * 5);
    assert!(
        caught_up > 700 && changed > 250,
        "too few to tell: {caught_up}, {changed}"
    );
}

/// `query` asked of a repository of `commits`, then again once `act` moved it: brought up to date,
/// the list is the one of a search from the start, in its order too.
#[track_caller]
fn caught_up_as_searched(repo: &TestRepo, scope: Option<&Scope>, act: impl Fn()) -> Option<usize> {
    let what = std::panic::Location::caller();
    let (query, never) = ("fix", std::sync::atomic::AtomicBool::new(false));
    let (before, answer) = repo.look(query, 500, &GraphView::of(&repo.state(scope)));
    act();
    let view = GraphView::of(&repo.state(scope));
    let caught = catch_up(
        repo.root(),
        &CommitSearchQuery::parse(query),
        (&answer, &before.hits),
        &view,
        500,
        &never,
    )
    .expect("catch up")?;
    let list = |hits: &Hits| -> Vec<String> { (0..hits.len()).map(|at| hits.hash(at)).collect() };
    let whole = repo.look(query, 500, &view).0;
    assert_eq!(list(&caught.hits), list(&whole.hits), "{what}");
    Some(caught.hits.len())
}

fn fixes(dates: &[i64]) -> Vec<Made> {
    let fix = |(n, date): (usize, &i64)| made(&format!("fix {n}")).on(*date);
    dates.iter().enumerate().map(fix).collect()
}

/// A tag or a branch put on, or taken from, a commit in the middle of the history shown: the commit
/// stays among those found. It is at no tip of a branch shown alone, nor of the graph from a commit.
#[test]
fn graph_filter_search__a_name_put_on_a_commit_found_keeps_it() {
    let repo = TestRepo::with("named", &fixes(&[T0; 6]));
    let from = Scope::From {
        commit: repo.git(&["rev-parse", "HEAD"]),
    };
    for scope in [Some(&solo_main()), Some(&from), None] {
        for args in [
            ["tag", "v1", "main~2"],
            ["tag", "-d", "v1"],
            ["branch", "here", "main~3"],
            ["branch", "-D", "here"],
        ] {
            let all = caught_up_as_searched(&repo, scope, || {
                repo.git(&args);
            });
            assert_eq!(all, Some(6), "{scope:?}, {args:?}");
        }
    }
}

/// With one branch shown alone, a stash a branch goes on from is a commit of the history: dropped, or
/// with more commits after it, it stays where it was among those found. Those the branch does not
/// have are listed after it, in the order of the stashes whatever their dates.
#[test]
fn graph_filter_search__a_stash_in_a_branch_shown_alone_stays_in_its_place() {
    if !in_a_process_with(
        "graph_filter_search__a_stash_in_a_branch_shown_alone_stays_in_its_place",
        &[],
    ) {
        return;
    }
    for in_process in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        let repo = TestRepo::with("stashed", &fixes(&[T0, T0 + 10, T0 + 20]));
        let dated = |args: &[&str], date: i64| {
            let date = format!("@{date} +0000");
            repo.git_with(
                args,
                &[("GIT_COMMITTER_DATE", &date), ("GIT_AUTHOR_DATE", &date)],
            );
        };
        let stash = |message: &str, date: i64| {
            std::fs::write(repo.0.join("src/main.txt"), message).expect("edit");
            dated(&["stash", "push", "-q", "-m", message], date);
        };
        let commit = |date: i64| {
            let message = format!("fix at {date}");
            dated(&["commit", "-q", "--allow-empty", "-m", &message], date);
        };
        stash("fix rescued", T0 + 100);
        repo.git(&["checkout", "-q", "-b", "rescue", "stash@{0}"]);
        commit(T0 + 200);
        let alone = Scope::Refs {
            refs: vec!["refs/heads/rescue".to_string()],
        };
        let follow = |act: &dyn Fn()| caught_up_as_searched(&repo, Some(&alone), act);
        assert_eq!(follow(&|| commit(T0 + 300)), Some(6));
        let drop = || {
            repo.git(&["stash", "drop", "-q"]);
        };
        // And git's own commit inside it, *index on main: … fix 2*, is one of the branch now.
        assert_eq!(follow(&drop), Some(7), "in process {in_process}");
        stash("fix one", T0 + 500);
        stash("fix two", T0 + 400);
        assert_eq!(follow(&|| commit(T0 + 600)), Some(10));
        assert_eq!(follow(&|| stash("fix three", T0 + 450)), Some(11));
        assert_eq!(follow(&drop), Some(10));
    }
    ctrlgit_core::git::inproc::set_enabled(true);
}

/// Commits of a machine whose clock was years behind: git's own list of what a branch left takes for
/// gone commits that others still have, once six or more are so. None found is lost for it, read in
/// process and by git; and where the others are listed in another order for it, the whole history is
/// searched again.
#[test]
fn graph_filter_search__a_clock_behind_loses_no_commit_found() {
    if !in_a_process_with(
        "graph_filter_search__a_clock_behind_loses_no_commit_found",
        &[],
    ) {
        return;
    }
    for wrong in [1, 4, 6, 8, 40] {
        let mut dates: Vec<i64> = (0..30).map(|n| T0 + n * 100).collect();
        dates.extend((0..wrong).map(|n| 1_000_000_000 + n * 100));
        dates.extend([T0 + DAY, T0 + 2 * DAY]);
        for in_process in [true, false] {
            ctrlgit_core::git::inproc::set_enabled(in_process);
            // The branch deleted has the commits before the wrong ones, some of these, or all.
            for down in [1, 2, wrong + 1, wrong + 2, wrong + 9] {
                let repo = TestRepo::with("clock", &fixes(&dates));
                repo.git(&["branch", "done", &format!("main~{down}")]);
                let what = format!("{wrong} commits, {down} down, in process {in_process}");
                let all = caught_up_as_searched(&repo, None, || {
                    repo.git(&["branch", "-D", "done"]);
                });
                let told = in_process && down < wrong + 2;
                assert_eq!(all, told.then_some(dates.len()), "{what}");
                // What comes, and goes, on top of them moves none.
                let all = caught_up_as_searched(&repo, None, || {
                    repo.git(&["commit", "-q", "--allow-empty", "-m", "fix more"]);
                });
                assert_eq!(all, in_process.then_some(dates.len() + 1), "{what}");
                let all = caught_up_as_searched(&repo, None, || {
                    let again = ["commit", "-q", "--allow-empty", "--amend", "-m", "fix it"];
                    repo.git(&again);
                });
                assert_eq!(all, in_process.then_some(dates.len() + 1), "{what}");
            }
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    for (dates, new, told) in [
        // Dated between the two there are, the last one years ahead.
        (vec![T0, T0 + 9_000 * DAY], T0 + DAY, false),
        // Of the same second as the last one.
        (vec![T0, T0 + DAY], T0 + DAY, true),
    ] {
        let repo = TestRepo::with("clock_new", &fixes(&dates));
        // `fixes` dates them a second apart.
        let date = format!("@{} +0000", new + 1);
        let date = [("GIT_COMMITTER_DATE", date.as_str())];
        let all = caught_up_as_searched(&repo, None, || {
            for n in 0..8 {
                let message = format!("fix again {n}");
                repo.git_with(&["commit", "-q", "--allow-empty", "-m", &message], &date);
            }
        });
        assert_eq!(all, told.then_some(10));
    }
}

/// A hash asked for is followed too: its commit left by its branch is outside the graph, and back
/// in it with another.
#[test]
fn graph_filter_search__catching_up_says_when_the_commit_of_a_hash_leaves_the_graph() {
    let repo = TestRepo::with("leaves", &[made("base")]);
    repo.git(&["branch", "work"]);
    repo.git(&["checkout", "-q", "work"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "of work"]);
    let hash = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "main"]);
    let query = CommitSearchQuery::parse(&hash);
    let never = std::sync::atomic::AtomicBool::new(false);
    let (found, mut answer) = repo.look(&hash, 500, &GraphView::of(&repo.state(None)));
    let mut hits = found.hits;
    for (args, outside) in [
        (vec!["branch", "-D", "work"], 1),
        (vec!["tag", "kept", hash.as_str()], 0),
    ] {
        repo.git(&args);
        let view = GraphView::of(&repo.state(None));
        let caught = catch_up(repo.root(), &query, (&answer, &hits), &view, 500, &never)
            .expect("catch up")
            .expect("only commits changed");
        assert_eq!((caught.hits.len(), caught.answer.outside()), (1, outside));
        assert_eq!(caught.hits.place(0) == HitPlace::Outside, outside == 1);
        (hits, answer) = (caught.hits, caught.answer);
    }
}

/// A missing commit that is back (a `git fetch`, its object copied from another clone) moves no
/// branch: the next read shows the history past it all the same.
#[test]
fn graph_show__a_missing_commit_back_shows_what_comes_before_it() {
    let repo = TestRepo::with("back_again", &fixes(&[T0]));
    for n in 0..6 {
        repo.git(&["commit", "-q", "--allow-empty", "-m", &format!("later {n}")]);
    }
    let lost = repo.git(&["rev-parse", "main~3"]);
    let (dir, file) = lost.split_at(2);
    let (object, away) = (
        repo.0.join(".git/objects").join(dir).join(file),
        repo.0.join(".git/away"),
    );
    std::fs::rename(&object, &away).expect("lose the commit");
    assert_eq!(repo.state(None).rows.len(), 3);
    std::fs::rename(&away, &object).expect("find it again");
    let state = repo.state(None);
    assert_eq!((state.rows.len(), state.unread.len()), (7, 0));
}

/// A commit missing from the middle of the history, as after a disk error: the graph has the commits
/// down to it and the other branches, a note says which is missing, and what is done goes on. Read in
/// process, by git, and a page past the first.
#[test]
fn graph_show__a_commit_missing_leaves_the_commits_above_it_and_is_named() {
    if !in_a_process_with(
        "graph_show__a_commit_missing_leaves_the_commits_above_it_and_is_named",
        &[],
    ) {
        return;
    }
    use ctrlgit_core::types::RepoPart;
    let repo = TestRepo::with("cut_short", &[made("base")]);
    for n in 0..30 {
        repo.git(&["commit", "-q", "--allow-empty", "-m", &format!("later {n}")]);
    }
    let lost = repo.git(&["rev-parse", "main~20"]);
    let (dir, file) = lost.split_at(2);
    let object = repo.0.join(".git/objects").join(dir).join(file);
    let mut permissions = std::fs::metadata(&object).expect("loose").permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&object, permissions).expect("make it writable");
    std::fs::remove_file(&object).expect("lose the commit");
    let read = |limit| {
        assemble_repo_state(repo.root(), limit, None, None, &CtrlGitConfig::default())
            .expect("read")
    };
    let cut_short = |state: &RepoState| {
        let part = state
            .unread
            .iter()
            .find(|part| part.part == RepoPart::History);
        part.map(|part| (part.only.clone(), part.why.clone()))
    };
    for in_process in [true, false] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        let state = read(1000);
        let later = state
            .rows
            .iter()
            .filter(|row| row.subject.starts_with("later"));
        // git reads a commit's parents before it writes the commit.
        let above = if in_process { 20 } else { 19 };
        assert_eq!(later.count(), above, "in process {in_process}");
        assert!(!state.has_more);
        let (_, why) = cut_short(&state).expect("said");
        assert!(why.contains(&lost), "{why}");
        // Part of it: the history is not one that can't be read.
        assert!(state.unread(RepoPart::History).is_none());
        // The next read shows what there is, not what an earlier one had.
        let mut before = state;
        before.unread.clear();
        before.rows.edit().truncate(3);
        let mut again = read(1000);
        again.keep_what_was_read(&mut before);
        assert!(again.rows.len() > 3);
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    ctrlgit_core::repo::set_history_lookahead(2);
    let state = read(5);
    assert_eq!(cut_short(&state), None, "not come to yet");
    let page =
        ctrlgit_core::repo::load_more_history(repo.root(), state.history.expect("more"), 100);
    let ctrlgit_core::repo::HistoryPage::More {
        rows, cut_short, ..
    } = page
    else {
        panic!("a page");
    };
    assert_eq!(
        rows.iter()
            .filter(|row| row.subject.starts_with("later"))
            .count(),
        15
    );
    assert!(cut_short.expect("said").why.contains(&lost));
    ctrlgit_core::repo::set_history_lookahead(usize::MAX);
}

/// In solo a stash asked for by its hash is in the graph while it is there with its base.
#[test]
fn graph_filter_search__a_stash_of_a_solo_asked_for_by_its_hash_is_followed() {
    if !in_a_process_with(
        "graph_filter_search__a_stash_of_a_solo_asked_for_by_its_hash_is_followed",
        &[],
    ) {
        return;
    }
    let repo = TestRepo::with("solo_hash", &fixes(&[T0, T0 + 10, T0 + 20]));
    std::fs::write(repo.0.join("src/main.txt"), "x").expect("edit");
    repo.git(&["stash", "push", "-q", "-m", "work"]);
    let hash = repo.git(&["rev-parse", "stash@{0}"]);
    let scope = solo_main();
    let never = std::sync::atomic::AtomicBool::new(false);
    let query = CommitSearchQuery::parse(&hash);
    let (found, answer) = repo.look(&hash, 500, &GraphView::of(&repo.state(Some(&scope))));
    let (mut hits, mut answer) = (found.hits, answer);
    let mut bad = Vec::new();
    for args in [
        vec!["stash", "drop", "-q"],
        vec!["stash", "store", "-m", "back", hash.as_str()],
    ] {
        repo.git(&args);
        let view = GraphView::of(&repo.state(Some(&scope)));
        let caught = catch_up(repo.root(), &query, (&answer, &hits), &view, 500, &never)
            .expect("catch up")
            .expect("only commits changed");
        let (_, fresh) = repo.look(&hash, 500, &view);
        if caught.answer.outside() != fresh.outside() {
            bad.push(args[1].to_string());
        }
        (hits, answer) = (caught.hits, caught.answer);
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// What the search of a hash finds, brought up to date through random moves, held to a search from the
/// start: the order, how many, and which the graph does not show. Six histories: they have the solo and the
/// other scopes, git's walk (4) and dates apart (3 and 6); on Windows each takes twenty-five seconds.
#[test]
fn graph_filter_search__catching_up_on_a_hash_finds_what_a_whole_search_finds() {
    if !in_a_process_with(
        "graph_filter_search__catching_up_on_a_hash_finds_what_a_whole_search_finds",
        &[],
    ) {
        return;
    }
    let mut caught_up = 0;
    let mut wrong: std::collections::BTreeMap<String, usize> = Default::default();
    for seed in 1..=6u64 {
        let on = seed % 4 != 0;
        let dates = match seed % 3 != 0 || !on {
            true => Dates::InOrder,
            false => Dates::Apart,
        };
        let mut tangle = Tangle::dated(0xA1B5_4A32_D192_ED03 ^ (seed << 20), dates);
        tangle.stash();
        tangle
            .repo
            .git(&["tag", "-a", "-m", "annotated", "v0", "main~2"]);
        let scopes = tangle.scopes();
        let alone = Some(solo_main());
        let scope = if seed % 5 == 1 || seed % 5 == 2 {
            &alone
        } else {
            &scopes[seed as usize % 5]
        };
        let r = |tangle: &Tangle, rev: &str| tangle.repo.git(&["rev-parse", rev]);
        let lost = {
            let tree = r(&tangle, "HEAD^{tree}");
            tangle
                .repo
                .git(&["commit-tree", &tree, "-p", "HEAD", "-m", "lost work"])
        };
        let main = r(&tangle, "main");
        let saying = format!("speaks of {}", &main[..12]);
        tangle.commit(&["commit", "-q", "--allow-empty", "-m", &saying]);
        let mut queries: Vec<(String, String)> = vec![
            ("main".into(), main[..12].into()),
            ("deep".into(), r(&tangle, "main~7")),
            ("side".into(), r(&tangle, "side")[..10].into()),
            ("side~1".into(), r(&tangle, "side~1").to_uppercase()),
            ("stash".into(), r(&tangle, "stash@{0}")),
            ("index of the stash".into(), r(&tangle, "stash@{0}^2")),
            ("tag".into(), r(&tangle, "v0")),
            ("lost".into(), lost[..9].into()),
        ];
        queries.push(("tree".into(), r(&tangle, "HEAD^{tree}")));
        ctrlgit_core::git::inproc::set_enabled(on);
        let view = GraphView::of(&tangle.repo.state(scope.as_ref()));
        let mut known: Vec<(Vec<Arc<Row>>, Hits, SearchAnswer)> = queries
            .iter()
            .map(|(_, q)| {
                let (f, a) = tangle.repo.look(q, 20, &view);
                (f.rows, f.hits, a)
            })
            .collect();
        let mut dropped: Option<String> = None;
        for _ in 0..14 {
            let n = tangle.made;
            let git = |args: &[&str]| tangle.repo.git(args);
            let what = match tangle.cases.below(12) {
                0 | 1 => {
                    let m = format!("okapi {n}");
                    tangle.commit(&["commit", "-q", "--allow-empty", "-m", &m]);
                    "commit"
                }
                2 => {
                    let m = format!("amended {n}");
                    tangle.commit(&["commit", "-q", "--allow-empty", "--amend", "-m", &m]);
                    "amend"
                }
                3 => {
                    git(&["reset", "-q", "--hard", "HEAD~2"]);
                    "reset"
                }
                4 => {
                    git(&["branch", "-f", "okapi-branch", &lost]);
                    "a branch on the lost"
                }
                5 => {
                    git(&["update-ref", "refs/heads/side", "side~1"]);
                    "side back by one"
                }
                6 => {
                    if !git(&["branch", "--list", "okapi-branch"]).is_empty() {
                        git(&["branch", "-D", "okapi-branch"]);
                    }
                    "okapi deleted"
                }
                7 => {
                    if !git(&["tag", "--list", "v0"]).is_empty() {
                        git(&["tag", "-d", "v0"]);
                    }
                    "tag deleted"
                }
                8 => {
                    if git(&["stash", "list"]).is_empty() {
                        tangle.stash();
                        "stash"
                    } else {
                        dropped = Some(git(&["rev-parse", "stash@{0}"]));
                        git(&["stash", "drop", "-q"]);
                        "stash dropped"
                    }
                }
                9 => {
                    if let Some(d) = dropped.take() {
                        git(&["stash", "store", "-m", "back", &d]);
                    }
                    "stash back"
                }
                10 => {
                    if !git(&["stash", "list"]).is_empty() {
                        git(&["update-ref", "refs/heads/side", "stash@{0}"]);
                    }
                    "side on a stash"
                }
                _ => {
                    let count = 5 + tangle.cases.below(20);
                    tangle.grow(count, &["perché", "fetched"]);
                    "fetch"
                }
            };
            tangle.made += 1;
            let view = GraphView::of(&tangle.repo.state(scope.as_ref()));
            for ((name, query), known) in queries.iter().zip(&mut known) {
                let never = std::sync::atomic::AtomicBool::new(false);
                let (rows, hits, answer) = known;
                let caught = catch_up(
                    tangle.repo.root(),
                    &CommitSearchQuery::parse(query),
                    (answer, hits),
                    &view,
                    20,
                    &never,
                )
                .expect("catch up");
                let (whole, fresh) = tangle.repo.look(query, 1000, &view);
                let Some(caught) = caught else {
                    *known = (whole.rows, whole.hits, fresh);
                    continue;
                };
                caught_up += 1;
                let list = |h: &Hits| -> Vec<(String, bool)> {
                    (0..h.len())
                        .map(|at| (h.hash(at), h.place(at) == HitPlace::Outside))
                        .collect()
                };
                let mut now = Vec::new();
                for at in 0..caught.hits.len().min(20) {
                    let hash = caught.hits.hash(at);
                    if let Some(row) = caught
                        .rows
                        .get(&hash)
                        .or(rows.iter().find(|r| r.hash == hash))
                    {
                        now.push(row.clone());
                    }
                }
                let ok = list(&caught.hits) == list(&whole.hits)
                    && seen(&now) == seen(&whole.rows)
                    && caught.answer.outside() == fresh.outside()
                    && caught.answer.walked == fresh.walked;
                if !ok {
                    let key = format!(
                        "{name} / {what} / {}",
                        match scope {
                            None => "all",
                            Some(Scope::Refs { .. }) => "solo",
                            Some(Scope::From { .. }) => "from",
                            _ => "muted",
                        }
                    );
                    let n = wrong.entry(key.clone()).or_default();
                    *n += 1;
                    // Go on from the right one, to find others.
                    *known = (whole.rows, whole.hits, fresh);
                    continue;
                }
                *known = (now, caught.hits, caught.answer);
            }
        }
    }
    assert!(caught_up > 250, "{caught_up} brought up to date");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// All of it staged, a stash is as its second parent: with the first parents alone it still changes the path.
#[test]
fn graph_filter_search__a_stash_under_a_path_is_found_with_first_parents_only() {
    let repo = TestRepo::with("stash_first_parents", &[made("okapi base")]);
    let solo = solo_main();
    let filter = Filter::Path {
        path: "src".to_string(),
        renamed_from: Vec::new(),
    };
    let mut bad = Vec::new();
    for first in [false, true] {
        for staged_only in [true, false] {
            let mut config = CtrlGitConfig::default();
            if first {
                config.graph_first_parent.insert(repo.root().to_string());
            }
            std::fs::write(repo.0.join("src/main.txt"), "edited\n").expect("edit");
            if staged_only {
                repo.git(&["add", "-A"]);
            }
            repo.git(&["stash", "push", "-q", "-m", "okapi work"]);
            let state = || {
                assemble_repo_state(repo.root(), 10, Some(&filter), Some(&solo), &config)
                    .expect("read")
            };
            let sorted = |state: RepoState| {
                let mut subjects = subjects(&state);
                subjects.sort();
                subjects
            };
            let (graph, found) = (
                sorted(state()),
                sorted(repo.searched("okapi", 1000, state())),
            );
            if graph != found {
                bad.push(format!(
                    "first parent {first}, staged {staged_only}: {graph:?} {found:?}"
                ));
            }
            repo.git(&["stash", "drop", "-q"]);
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
