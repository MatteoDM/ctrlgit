//! The search of the whole history (`graph.filter-search`, the funnel of the graph's search box):
//! what it finds, question by question. The table these tests answer to is 1.2 of
//! `docs/reviews/ANALISI_F1_F6_dati/opzione2-ricerca.md`, tried again in
//! `docs/reviews/STUDIO_RICERCA_0.36.md`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::repo::assemble_repo_state;
use ctrlgit_core::types::{Filter, RepoState, Scope};
use ctrlgit_core::{CommitSearchQuery, CtrlGitConfig};
use std::io::Write;
use std::path::PathBuf;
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
        let out = common::git()
            .args(args)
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

    fn search_in(&self, query: &str, limit: usize, scope: Option<&Scope>) -> RepoState {
        let filter = Filter::Message {
            query: query.to_string(),
            path: None,
        };
        assemble_repo_state(
            self.root(),
            limit,
            Some(&filter),
            scope,
            &CtrlGitConfig::default(),
        )
        .expect("search")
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

/// A refresh of a search whose history did not move keeps its answer: no `git log`. Whatever
/// moves makes it search again.
#[test]
fn graph_filter_search__a_refresh_searches_again_only_when_something_moved() {
    if !in_a_process_with(
        "graph_filter_search__a_refresh_searches_again_only_when_something_moved",
        &[],
    ) {
        return;
    }
    use ctrlgit_core::repo::{KnownSearch, RefreshOutcome, refresh_repo_state_until};
    let repo = TestRepo::with("known", &[made("okapi one"), made("other")]);
    let read = |query: &str, before: Option<&RepoState>| -> (RepoState, usize) {
        ctrlgit_core::clear_git_command_log();
        let filter = Filter::Message {
            query: query.to_string(),
            path: None,
        };
        let never = std::sync::atomic::AtomicBool::new(false);
        let (outcome, _) = refresh_repo_state_until(
            repo.root(),
            1000,
            Some(&filter),
            None,
            &CtrlGitConfig::default(),
            None,
            before.and_then(KnownSearch::of),
            &never,
        )
        .expect("read");
        let RefreshOutcome::Full(state) = outcome else {
            panic!("a full read");
        };
        let logs = ctrlgit_core::get_git_command_log()
            .iter()
            .filter(|entry| entry.command.contains("log -z"))
            .count();
        (*state, logs)
    };
    let (first, logs) = read("okapi", None);
    assert_eq!((subjects(&first).len(), logs), (1, 1));
    std::fs::write(repo.0.join("src/main.txt"), "edited\n").expect("edit");
    repo.git(&["add", "-A"]);
    let (staged, logs) = read("okapi", Some(&first));
    assert_eq!((subjects(&staged), logs), (subjects(&first), 0));
    assert_eq!(staged.search, first.search);
    assert_eq!(staged.working.staged.len(), 1, "the rest is read");
    let (other, logs) = read("other", Some(&staged));
    assert_eq!((subjects(&other), logs), (vec!["other".to_string()], 1));
    repo.git(&["commit", "-qm", "okapi two"]);
    let (committed, logs) = read("okapi", Some(&staged));
    assert_eq!((subjects(&committed).len(), logs), (2, 1));
    repo.git(&["branch", "okapi-branch", "main~1"]);
    let (named, logs) = read("okapi", Some(&committed));
    assert_eq!((subjects(&named).len(), logs), (3, 1));
    std::fs::write(
        repo.0.join(".mailmap"),
        "Okapi <o@x> <ana@example.invalid>\n",
    )
    .expect("write .mailmap");
    let (_, logs) = read("okapi", Some(&named));
    assert_eq!(logs, 1);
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

#[test]
fn graph_filter_search__more_than_the_cap_is_said_with_a_filter_too() {
    let repo = long_history("cap");
    let state = repo.search("author:rossi work");
    assert_eq!(state.rows.len(), 2000);
    assert!(state.has_more);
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
fn graph_filter_search__a_git_that_fails_is_said_not_zero_results() {
    let repo = TestRepo::with(
        "missing",
        &[
            made("oldest zebra"),
            made("lost"),
            // git reads a commit's parents before it writes the commit: not this one either.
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
    assert_eq!(subjects(&state), ["newest zebra"], "what was found is kept");
    let error = state.search.expect("a search").error.expect("said");
    assert!(error.contains(&lost), "{error}");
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

/// One `git log` a search, whatever it asks.
#[test]
fn graph_filter_search__a_search_is_one_git_log() {
    if !in_a_process_with("graph_filter_search__a_search_is_one_git_log", &[]) {
        return;
    }
    let repo = with_a_mailmap();
    for query in ["one", "author:nuovo two", "since:2020-01-01 /o/", "dead"] {
        ctrlgit_core::clear_git_command_log();
        repo.search(query);
        let ran: Vec<String> = ctrlgit_core::get_git_command_log()
            .into_iter()
            .map(|entry| entry.command)
            .collect();
        assert_eq!(ran.len(), 1, "{query}: {ran:?}");
        assert!(ran[0].contains("log -z"), "{ran:?}");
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

#[test]
fn graph_filter_search__with_a_path_only_its_commits_are_searched() {
    let repo = TestRepo::with("path", &[made("okapi one")]);
    std::fs::write(repo.0.join("other.txt"), "x\n").expect("write");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "okapi two"]);
    let filter = Filter::Message {
        query: "okapi".to_string(),
        path: Some("other.txt".to_string()),
    };
    let state = assemble_repo_state(
        repo.root(),
        1000,
        Some(&filter),
        None,
        &CtrlGitConfig::default(),
    )
    .expect("search");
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
            .commit_down(repo.root(), hash, most)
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
    assert!(matches!(
        down(&read(None, false), &kept, 1000),
        CommitDown::After(_)
    ));
}

/// Stopping a search ends git and the read, whatever is left to look at.
#[test]
fn graph_filter_search__a_search_stopped_ends_at_once() {
    let commits: Vec<Made> = (0..60_000).map(|n| made(&format!("work {n}"))).collect();
    let repo = TestRepo::with("stopped", &commits);
    let filter = Filter::Message {
        query: "nothing has this".to_string(),
        path: None,
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    let search = || {
        ctrlgit_core::repo::refresh_repo_state_until(
            repo.root(),
            1000,
            Some(&filter),
            None,
            &CtrlGitConfig::default(),
            None,
            None,
            &stop,
        )
    };
    let start = std::time::Instant::now();
    search().expect("not stopped");
    let whole = start.elapsed();
    std::thread::scope(|scope| {
        let searching = scope.spawn(|| {
            let start = std::time::Instant::now();
            (search(), start.elapsed())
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
            .into_iter()
            .map(|r| r.hash)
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
