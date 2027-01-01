//! The graph's search box (`Ctrl+F`): *Find* among the commits loaded (`graph.find`) and the
//! funnel over the whole history (`graph.filter-search`).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

const FUNNEL: &str = "Show only matching commits (searches the whole history)";
const SEARCH_ALL: &str = "Search the whole history";

/// The fixture over `count` older commits, the oldest first: `subject(n)` by `author(n)`.
fn repo_over(area: &Path, commits: &[(String, &str)]) -> PathBuf {
    let repo = area.join("history");
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let mut stream = String::new();
    for (n, (message, author)) in commits.iter().enumerate() {
        let date = 1_700_000_000 + 60 * n as i64;
        stream.push_str(&format!(
            "commit refs/heads/main\nauthor {author} {date} +0000\n\
             committer E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n\
             M 100644 inline a.txt\ndata <<END\n{n}\nEND\n\n",
            message.len()
        ));
    }
    let mut import = Command::new("git")
        .args(["fast-import", "--quiet"])
        .current_dir(&repo)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .expect("its input")
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    git(&repo, &["reset", "-q", "--hard"]);
    fs::write(repo.join("a.txt"), "changed here\n").expect("a change");
    canonical_path(&repo).expect("canonicalize repository")
}

const ANA: &str = "Ana Rossi <ana@example.invalid>";
const BRUNO: &str = "Bruno Bianchi <bruno@example.invalid>";

/// `giraffe` at the bottom, 118 commits of Bruno's over it, `giraffe again` on top.
fn a_hundred_commits(area: &Path) -> PathBuf {
    let mut commits = vec![("giraffe\n\nabout the okapi".to_string(), ANA)];
    commits.extend((0..118).map(|n| (format!("work {n}"), BRUNO)));
    commits.push(("giraffe again".to_string(), ANA));
    repo_over(area, &commits)
}

fn few_loaded(repo: &Path) -> Driver {
    let config = CtrlGitConfig {
        initial_load_commits: 50,
        repository_refresh_interval_seconds: 3600,
        ..test_config()
    };
    let mut d = Driver::open_with_config(repo, config);
    d.settle();
    // The graph asks for a page only near its end.
    assert_eq!(d.app.repo_state.as_ref().expect("read").rows.len(), 50);
    d
}

pub(super) fn search_for(d: &mut Driver, query: &str) {
    if !d.app.graph_search_open {
        d.key(Key::F, Modifiers::CTRL);
    }
    d.app.search_query.clear();
    d.app.graph_search_focus = true;
    d.settle();
    d.type_text(query);
    d.settle();
}

/// Why the graph did not go to the commit selected; empty when nothing is said.
fn said_above_the_graph(d: &Driver) -> String {
    let missed = d.app.graph_not_reached.as_ref();
    missed.map(|missed| missed.why.clone()).unwrap_or_default()
}

/// The one line git answers with.
pub(super) fn git_line(repo: &Path, args: &[&str]) -> String {
    git_stdout(repo, args).trim().to_string()
}

pub(super) fn subjects(app: &CtrlGitApp) -> Vec<String> {
    app.repo_state
        .as_ref()
        .map(|repo| repo.rows.iter().map(|row| row.subject.clone()).collect())
        .unwrap_or_default()
}

/// Clicks the funnel when it is off, once no refresh is under way: the rows it brings change the words
/// before the funnel, which moves, and the click can miss it (the Windows runner, after
/// `set_first_parent_history`). Rows that come during the click are
/// `graph_filter_search__rows_that_come_during_the_click_do_not_lose_it`'s.
fn turn_the_funnel_on(d: &mut Driver) {
    if d.app.graph_search_filter {
        return;
    }
    d.run_until("no refresh under way", |app| {
        !app.is_refreshing && !app.pending_full_refresh
    });
    d.settle();
    d.click_label(FUNNEL);
}

/// Turns the funnel on and waits for the rows to be `query`'s.
pub(super) fn filter_by(d: &mut Driver, query: &str) {
    search_for(d, query);
    turn_the_funnel_on(d);
    let query = query.to_string();
    d.run_until("the commits found", move |app| found_all(app, &query));
    d.settle();
}

/// The search for `query` came to the end of the history, as it is now.
fn found_all(app: &CtrlGitApp, query: &str) -> bool {
    !app.is_refreshing
        && !app.pending_full_refresh
        && (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_done())
        && app.repo_state.as_ref().is_some_and(
            |repo| matches!(&repo.filter, Some(Filter::Message { query: q, .. }) if q == query),
        )
}

fn whole_history(app: &CtrlGitApp) -> bool {
    !app.is_refreshing
        && !app.pending_full_refresh
        && app
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.filter.is_none())
}

/// `Esc`, then the history back and every read of where the commit chosen is answered.
fn close_the_search(d: &mut Driver) {
    d.key(Key::Escape, Modifiers::NONE);
    d.run_until("the whole history", whole_history);
    d.settle();
    all_read(d);
}

/// A refresh of everything, as F5, to its end.
fn refresh_all(d: &mut Driver) {
    let epoch = d.app.refresh_epoch;
    d.app.refresh_state();
    d.run_until("the refresh", move |app| app.refresh_epoch > epoch);
    all_read(d);
}

pub(super) fn all_read(d: &mut Driver) {
    d.run_until("every read", |app| {
        // A page of commits too: on a loaded machine it comes after the rest.
        !app.is_refreshing
            && !app.pending_full_refresh
            && app.reads_pending == 0
            && app.more_commits_epoch.is_none()
    });
    d.settle();
}

pub(super) fn selected(app: &CtrlGitApp) -> Option<String> {
    (app.selected_hashes.len() == 1)
        .then(|| app.selected_hashes.iter().next().cloned())
        .flatten()
}

#[test]
fn graph_find__no_match_says_it_looked_in_the_loaded_commits_only() {
    run_isolated!(
        "graph_find__no_match_says_it_looked_in_the_loaded_commits_only",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = few_loaded(&repo);
            search_for(&mut d, "giraffe");
            assert!(d.has("1 of 1 in 50 loaded"), "{:?}", d.visible_labels());
            // In the body of a commit not loaded: neither place is one *Find* looks in.
            search_for(&mut d, "okapi");
            assert!(d.has("None in 50 loaded"), "{:?}", d.visible_labels());
            d.click_label(SEARCH_ALL);
            assert!(d.app.graph_search_filter);
            d.run_until("the commit found", |app| {
                !app.is_refreshing && subjects(app) == ["giraffe"]
            });
            d.settle();
            assert!(d.has("1 of 1"), "{:?}", d.visible_labels());
        }
    );
}

/// The longest words beside the box, in a narrow window: nothing over anything else.
#[test]
fn graph_find__what_is_said_fits_a_narrow_window() {
    run_isolated!("graph_find__what_is_said_fits_a_narrow_window", |area| {
        let repo = a_hundred_commits(area);
        let mut d = few_loaded(&repo);
        for width in [1440.0, 1000.0, 800.0] {
            d.viewport = vec2(width, 700.0);
            if width < 1000.0 {
                // With both panels the graph's own rows have no room there.
                d.app.toggle_inspector();
            }
            for query in ["okapi", "since:20260101", "path:src", "giraffe"] {
                search_for(&mut d, query);
                d.settle_until_still();
                assert_eq!(
                    d.layout_problems(),
                    Vec::<String>::new(),
                    "{query} at {width}"
                );
                // Nothing found: the way on is there at any width.
                assert_eq!(
                    d.has(SEARCH_ALL) || d.has("Search all"),
                    query == "okapi",
                    "{query} at {width}: {:?}",
                    d.visible_labels()
                );
            }
        }
    });
}

#[test]
fn graph_filter_search__the_palette_opens_it() {
    run_isolated!("graph_filter_search__the_palette_opens_it", |area| {
        use crate::modals::command_palette::PaletteCommand;
        let repo = a_hundred_commits(area);
        let mut d = Driver::open(&repo);
        d.app.execute_palette_command(PaletteCommand::SearchHistory);
        d.settle();
        assert!(d.app.graph_search_open && d.app.graph_search_filter);
        d.type_text("okapi");
        d.run_until("the commit found", |app| {
            !app.is_refreshing && subjects(app) == ["giraffe"]
        });
    });
}

#[test]
fn graph_find__a_short_word_of_hex_digits_is_no_hash() {
    run_isolated!(
        "graph_find__a_short_word_of_hex_digits_is_no_hash",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            let hash = head_hash(&repo);
            for (part, found) in [
                (&hash[..3], false),
                (&hash[..4], true),
                (&hash[9..16], false),
            ] {
                search_for(&mut d, part);
                assert_eq!(
                    d.app.graph_search_hits.contains(&hash),
                    found,
                    "{part} of {hash}"
                );
            }
        }
    );
}

#[test]
fn graph_find__a_regex_is_read_as_typed_and_sees_the_email() {
    run_isolated!(
        "graph_find__a_regex_is_read_as_typed_and_sees_the_email",
        |area| {
            let repo = repo_over(
                area,
                &[
                    ("two words".to_string(), ANA),
                    ("one".to_string(), BRUNO),
                    ("fix bug".to_string(), BRUNO),
                ],
            );
            let mut d = Driver::open(&repo);
            for (query, found) in [
                // As `\s` it matched the two subjects with a space.
                (r"regex:^\S+$", 3),
                (r"regex:^\S+$ one", 1),
                ("regex:^ana@", 1),
                ("/fix bug/", 1),
                ("Author:bruno", 2),
            ] {
                search_for(&mut d, query);
                assert_eq!(d.app.graph_search_hits.len(), found, "{query}");
            }
        }
    );
}

/// What is not understood is said, and neither lights every commit nor moves the selection.
#[test]
fn graph_find__a_filter_not_understood_is_said_and_selects_nothing() {
    run_isolated!(
        "graph_find__a_filter_not_understood_is_said_and_selects_nothing",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            let before = d.app.selected_hashes.clone();
            for (query, said) in [
                ("author:", "author: wants a name or an email"),
                ("since:", "since: wants a date, as 2026-01-31"),
                ("since:20260101", "since: wants a date, as 2026-01-31"),
                ("until:ieri work", "until: wants a date, as 2026-01-31"),
                ("regex:[", "regex: unclosed character class"),
                ("path:src", "Enter shows only this path"),
                ("-- src", "Enter shows only this path"),
            ] {
                search_for(&mut d, query);
                assert!(d.has(said), "{query}: {:?}", d.visible_labels());
                assert!(!d.has("No results"), "{query}");
                assert!(d.app.graph_search_hits.is_empty(), "{query}");
                assert_eq!(d.app.graph_state.search_matches, None, "{query}: dimmed");
                assert_eq!(d.app.selected_hashes, before, "{query}: selected");
                // The funnel asks git nothing for it either.
                let asked = last_git_command_id();
                d.app.graph_search_filter = true;
                d.key(Key::Enter, Modifiers::NONE);
                if !query.starts_with("path:") && !query.starts_with("--") {
                    d.settle_until_still();
                    let logs = git_commands_since(&repo, asked);
                    assert!(
                        logs.iter().all(|command| !command.contains("log")),
                        "{query}: {logs:?}"
                    );
                }
                d.app.graph_search_filter = false;
                if d.app.graph_path_filter.is_some() {
                    d.app.set_graph_path_filter(None);
                }
                d.run_until("the whole history", whole_history);
            }
        }
    );
}

#[test]
fn graph_find__a_name_of_the_mailmap_is_found_as_the_one_in_the_commit() {
    run_isolated!(
        "graph_find__a_name_of_the_mailmap_is_found_as_the_one_in_the_commit",
        |area| {
            let repo = a_hundred_commits(area);
            fs::write(
                repo.join(".mailmap"),
                "Zoe Verdi <zoe@example.invalid> <ana@example.invalid>\n",
            )
            .expect("write .mailmap");
            let mut d = Driver::open(&repo);
            for query in ["author:zoe", "zoe@example", "author:rossi"] {
                search_for(&mut d, query);
                assert_eq!(d.app.graph_search_hits.len(), 2, "{query}");
            }
        }
    );
}

/// A refresh (here a stage's) with the funnel on keeps the commit chosen (D13): it went back to
/// the first one found. Closing the search stays on it too, and shows it.
#[test]
fn graph_filter_search__a_refresh_keeps_the_commit_selected_and_closing_stays_on_it() {
    run_isolated!(
        "graph_filter_search__a_refresh_keeps_the_commit_selected_and_closing_stays_on_it",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            filter_by(&mut d, "giraffe");
            let oldest = git_line(&repo, &["rev-list", "--max-parents=0", "HEAD"]);
            assert_ne!(selected(&d.app).as_deref(), Some(oldest.as_str()));
            d.app.select_commit(oldest.clone());
            d.settle();
            let epoch = d.app.refresh_epoch;
            d.app.refresh_state();
            d.run_until("the refresh", move |app| {
                !app.is_refreshing && app.refresh_epoch > epoch
            });
            d.settle();
            assert_eq!(selected(&d.app).as_deref(), Some(oldest.as_str()));
            assert!(d.has("2 of 2"), "{:?}", d.visible_labels());

            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("the whole history", whole_history);
            d.settle_until_still();
            assert_eq!(selected(&d.app).as_deref(), Some(oldest.as_str()));
            assert!(
                d.text_center("giraffe").is_some(),
                "scrolled to: {:?}",
                d.visible_labels()
            );
        }
    );
}

/// A commit chosen that the search did not find (a branch clicked in the sidebar) stays chosen,
/// over a refresh and over a visit to another tab: not found is not gone.
#[test]
fn graph_filter_search__a_commit_not_among_the_found_stays_selected() {
    run_isolated!(
        "graph_filter_search__a_commit_not_among_the_found_stays_selected",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["branch", "elsewhere", "HEAD~5"]);
            let elsewhere = git_line(&repo, &["rev-parse", "elsewhere"]);
            let other = fixture_repo(area);
            let mut d = Driver::open(&repo);
            filter_by(&mut d, "giraffe");
            d.app.select_commit(elsewhere.clone());
            d.settle();
            assert!(d.has("? of 2"), "{:?}", d.visible_labels());
            git(&repo, &["add", "-A"]);
            let epoch = d.app.refresh_epoch;
            d.app.refresh_after_git_action();
            d.run_until("the refresh", move |app| {
                !app.is_refreshing && app.refresh_epoch > epoch
            });
            assert_eq!(selected(&d.app).as_deref(), Some(elsewhere.as_str()));
            // History that moved is read again: not then either.
            git(&repo, &["commit", "-qm", "giraffe three"]);
            fs::write(repo.join("a.txt"), "changed again\n").expect("a change");
            d.app.refresh_state();
            d.run_until("the new commit", |app| {
                !app.is_refreshing && subjects(app).len() == 3
            });
            assert_eq!(selected(&d.app).as_deref(), Some(elsewhere.as_str()));

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                !app.is_refreshing && subjects(app).len() == 2
            });
            d.app.open_repository(repo.to_string_lossy().into_owned());
            d.run_until("the commits found again", |app| {
                !app.is_refreshing && subjects(app).len() == 3
            });
            d.settle();
            assert_eq!(selected(&d.app).as_deref(), Some(elsewhere.as_str()));
        }
    );
}

/// The search closed and the tab left before the history is back: on the return it is whole.
#[test]
fn graph_filter_search__a_tab_left_as_the_search_closes_comes_back_whole() {
    run_isolated!(
        "graph_filter_search__a_tab_left_as_the_search_closes_comes_back_whole",
        |area| {
            let repo = a_hundred_commits(area);
            let other = fixture_repo(area);
            let mut d = Driver::open(&repo);
            filter_by(&mut d, "giraffe");
            d.app.close_graph_search();
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                !app.is_refreshing && subjects(app).len() == 2
            });
            d.app.open_repository(repo.to_string_lossy().into_owned());
            d.run_until("the first repository", |app| {
                !app.is_refreshing && app.repo_root.ends_with("history")
            });
            assert_eq!(subjects(&d.app).len(), 120);
        }
    );
}

/// Near the end of a list cut at its limit, more of the found come: the first two times there
/// were none, after a search each.
#[test]
fn graph_filter_search__the_end_of_the_found_brings_more_of_them() {
    run_isolated!(
        "graph_filter_search__the_end_of_the_found_brings_more_of_them",
        |area| {
            let commits: Vec<(String, &str)> =
                (0..2700).map(|n| (format!("work {n}"), ANA)).collect();
            let repo = repo_over(area, &commits);
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            filter_by(&mut d, "work");
            // All counted, a page listed.
            d.settle();
            assert!(d.has("1 of 2700"), "{:?}", d.visible_labels());
            assert_eq!(subjects(&d.app).len(), 500);
            let (epoch, asked, limit) = (
                d.app.refresh_epoch,
                last_git_command_id(),
                d.app.commit_limit,
            );
            // Scrolled to the end of the list, the next page comes, read by its hashes.
            d.app.graph_state.pending_scroll_y = Some(1e6);
            d.run_until("more of them", |app| subjects(app).len() == 1000);
            d.settle();
            assert!(d.has("1 of 2700"), "{:?}", d.visible_labels());
            let expected: Vec<String> = (1700..2700).rev().map(|n| format!("work {n}")).collect();
            assert_eq!(subjects(&d.app), expected);
            // The keys go on past the last one listed.
            let last = d.app.repo_state.as_ref().expect("read").rows[999]
                .hash
                .clone();
            d.app.select_commit_in_graph(last);
            d.app.step_graph_search(true);
            d.run_until("the one after it", |app| {
                let row = app.repo_state.as_ref().and_then(|repo| repo.rows.get(1000));
                row.is_some_and(|row| app.selected_hashes.contains(&row.hash))
            });
            assert_eq!(d.app.refresh_epoch, epoch, "no refresh");
            assert_eq!(git_commands_since(&repo, asked), Vec::<String>::new());
            assert_eq!(d.app.commit_limit, limit, "of the graph, not of the list");
        }
    );
}

/// The chosen commit is past the rows loaded: closing the search loads the pages up to it.
#[test]
fn graph_filter_search__closing_on_a_commit_not_loaded_reaches_it() {
    run_isolated!(
        "graph_filter_search__closing_on_a_commit_not_loaded_reaches_it",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = few_loaded(&repo);
            filter_by(&mut d, "okapi");
            let oldest = git_line(&repo, &["rev-list", "--max-parents=0", "HEAD"]);
            assert_eq!(selected(&d.app).as_deref(), Some(oldest.as_str()));
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("the pages up to it", |app| {
                whole_history(app) && subjects(app).iter().any(|s| s == "giraffe")
            });
            d.settle_until_still();
            assert_eq!(selected(&d.app).as_deref(), Some(oldest.as_str()));
            assert!(d.text_center("giraffe").is_some(), "in view");
        }
    );
}

/// Point 1 of *Che cosa insegna alla 0.36*: with the funnel on and the diff of a change open, a
/// stage and a commit of the terminal's leave both open.
#[test]
fn graph_filter_search__a_stage_and_a_commit_of_the_terminal_leave_the_diff_open() {
    run_isolated!(
        "graph_filter_search__a_stage_and_a_commit_of_the_terminal_leave_the_diff_open",
        |area| {
            let repo = a_hundred_commits(area);
            fs::write(repo.join("b.txt"), "another\n").expect("write b.txt");
            let mut d = Driver::open(&repo);
            filter_by(&mut d, "giraffe");
            open_working_changes(&mut d.app);
            d.settle();
            open_unstaged_diff(&mut d, "a.txt", "changed here");
            let open = |d: &Driver, after: &str| {
                let inspector = &d.app.inspector_state;
                assert_eq!(
                    inspector.selected_file.as_ref().map(|f| f.path.as_str()),
                    Some("a.txt"),
                    "{after}"
                );
                assert!(
                    inspector
                        .diff_content
                        .as_deref()
                        .is_some_and(|diff| diff.contains("changed here")),
                    "{after}"
                );
                assert_eq!(selected(&d.app).as_deref(), Some("WORKTREE"), "{after}");
                assert!(d.app.graph_filter_active(), "{after}");
            };
            open(&d, "before");
            let epoch = d.app.refresh_epoch;
            d.app.stage_paths(vec!["b.txt".into()]);
            d.run_until("b.txt staged", move |app| {
                app.refresh_epoch > epoch
                    && jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.working.staged.len() == 1)
            });
            d.settle();
            open(&d, "after the stage");

            git(&repo, &["commit", "-qm", "giraffe from the terminal"]);
            d.app.refresh_incremental();
            d.run_until("the commit", |app| {
                !app.is_refreshing
                    && subjects(app)
                        .iter()
                        .any(|s| s == "giraffe from the terminal")
            });
            d.settle();
            open(&d, "after the commit");
        }
    );
}

#[test]
fn graph_filter_search__enter_goes_to_the_next_found() {
    run_isolated!(
        "graph_filter_search__enter_goes_to_the_next_found",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            filter_by(&mut d, "giraffe");
            let rows = graph_hashes(&d.app);
            assert_eq!(rows.len(), 2);
            assert_eq!(selected(&d.app).as_ref(), Some(&rows[0]));
            let epoch = d.app.refresh_epoch;
            for (key, shift, at) in [
                (Key::Enter, false, 1),
                (Key::Enter, false, 0),
                (Key::Enter, true, 1),
                (Key::ArrowUp, false, 0),
                (Key::ArrowDown, false, 1),
            ] {
                let modifiers = if shift {
                    Modifiers::SHIFT
                } else {
                    Modifiers::NONE
                };
                d.key(key, modifiers);
                d.settle();
                assert_eq!(
                    selected(&d.app).as_ref(),
                    Some(&rows[at]),
                    "{key:?} {shift}"
                );
                assert!(
                    d.has(&format!("{} of 2", at + 1)),
                    "{:?}",
                    d.visible_labels()
                );
            }
            assert_eq!(d.app.refresh_epoch, epoch, "no search again");
        }
    );
}

#[test]
fn graph_filter_search__turning_the_funnel_off_keeps_the_commit_selected() {
    run_isolated!(
        "graph_filter_search__turning_the_funnel_off_keeps_the_commit_selected",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            filter_by(&mut d, "giraffe");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let on = selected(&d.app).expect("a commit");
            d.click_label(FUNNEL);
            d.run_until("the whole history", whole_history);
            d.settle();
            assert_eq!(selected(&d.app).as_ref(), Some(&on));
            assert!(d.has("2 of 2"), "{:?}", d.visible_labels());
            // And on again.
            d.click_label(FUNNEL);
            d.run_until("the commits found", |app| {
                !app.is_refreshing && subjects(app).len() == 2
            });
            d.settle();
            assert_eq!(selected(&d.app).as_ref(), Some(&on));
        }
    );
}

/// A path filter on when the funnel is turned on: the funnel searched nothing and counted the
/// path's commits.
#[test]
fn graph_filter_search__with_a_path_filter_it_searches_the_commits_of_the_path() {
    run_isolated!(
        "graph_filter_search__with_a_path_filter_it_searches_the_commits_of_the_path",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["checkout", "-q", "a.txt"]);
            fs::write(repo.join("other.txt"), "x\n").expect("write other.txt");
            git(&repo, &["add", "other.txt"]);
            git(&repo, &["commit", "-qm", "giraffe elsewhere"]);
            fs::write(repo.join("a.txt"), "changed here\n").expect("a change");
            let mut d = Driver::open(&repo);
            d.app.set_graph_path_filter(Some("other.txt".into()));
            d.run_until("the path's commits", |app| {
                !app.is_refreshing && subjects(app) == ["giraffe elsewhere"]
            });
            d.app.set_graph_path_filter(Some("a.txt".into()));
            search_for(&mut d, "giraffe");
            turn_the_funnel_on(&mut d);
            d.run_until("the commits found", |app| {
                !app.is_refreshing && subjects(app) == ["giraffe again", "giraffe"]
            });
            assert!(d.has("Path Filter:"));
            // Closing the search leaves the path filter on.
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("the path's commits again", |app| {
                !app.is_refreshing && subjects(app).len() == 120
            });
            assert!(d.app.graph_path_filter.is_some());
        }
    );
}

/// A git that starts, says it is searching in `area/searching` and waits for `area/go`.
#[cfg(unix)]
fn git_that_waits_to_search(area: &Path, app: &mut CtrlGitApp) {
    git_that_waits_for("*--grep=*|*%aN*", area, app);
}

/// The same for the commands `case` matches, as the shell's own.
#[cfg(unix)]
fn git_that_waits_for(case: &str, area: &Path, app: &mut CtrlGitApp) {
    use std::os::unix::fs::PermissionsExt;
    let real = ctrlgit_core::git::exec::find_system_git().expect("git");
    let script = area.join("git-that-waits");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\ncase \"$*\" in\n{case})\n  echo $$ >> '{area}/searching'\n  \
             while [ ! -e '{area}/go' ]; do sleep 0.02; done;;\nesac\nexec '{}' \"$@\"\n",
            real.display(),
            area = area.display()
        ),
    )
    .expect("write the script");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("make it run");
    app.config.git_use_custom_executable = true;
    app.config.git_executable_path = script.to_string_lossy().into_owned();
    ctrlgit_core::git::exec::set_git_executable(Some(&script));
}

/// The gits that said they search, as [`git_that_waits_to_search`] writes them.
#[cfg(unix)]
fn searching(area: &Path) -> Vec<i32> {
    fs::read_to_string(area.join("searching"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.parse().ok())
        .collect()
}

#[cfg(unix)]
fn runs(pid: i32) -> bool {
    // SAFETY: signal 0 only asks whether the process is there.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// A search held, once its git runs.
#[cfg(unix)]
fn a_search_held(area: &Path, d: &mut Driver, query: &str) -> i32 {
    // Read by git, as where only git can.
    d.app.config.git_in_process_reads = false;
    git_that_waits_to_search(area, &mut d.app);
    let before = searching(area).len();
    search_for(d, query);
    turn_the_funnel_on(d);
    let at = area.to_path_buf();
    d.run_until("git searching", move |_| searching(&at).len() > before);
    *searching(area).last().expect("a git")
}

#[cfg(unix)]
#[test]
fn graph_filter_search__the_counter_says_searching_until_the_rows_are_the_querys() {
    run_isolated!(
        "graph_filter_search__the_counter_says_searching_until_the_rows_are_the_querys",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            a_search_held(area, &mut d, "giraffe");
            d.settle();
            assert!(d.has("Searching…"), "{:?}", d.visible_labels());
            assert!(!d.has("120"), "the count of the rows before");
            fs::write(area.join("go"), "").expect("let git go");
            d.run_until("the commits found", |app| {
                !app.is_refreshing && subjects(app).len() == 2
            });
            d.settle();
            assert!(d.has("1 of 2"), "{:?}", d.visible_labels());
            assert!(!d.has("Searching…"));
        }
    );
}

#[cfg(unix)]
#[test]
fn graph_filter_search__esc_during_a_search_brings_the_whole_history_back() {
    run_isolated!(
        "graph_filter_search__esc_during_a_search_brings_the_whole_history_back",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            let git = a_search_held(area, &mut d, "giraffe");
            d.key(Key::Escape, Modifiers::NONE);
            assert!(!d.app.graph_search_open);
            // Its git is stopped, not waited for: nobody lets it go. Nothing failed.
            d.run_until("the whole history", |app| {
                whole_history(app) && subjects(app).len() == 120
            });
            assert!(!runs(git), "git still searches");
            assert!(
                !status_text(&d.app).contains("Failed"),
                "{}",
                status_text(&d.app)
            );
            assert!(!d.app.graph_filter_active());
        }
    );
}

/// Everything that makes an answer useless stops the git looking for it: another letter, another
/// tab, the window closing. Not a refresh, however many.
#[cfg(unix)]
#[test]
fn graph_filter_search__a_search_nobody_waits_for_is_stopped() {
    run_isolated!(
        "graph_filter_search__a_search_nobody_waits_for_is_stopped",
        |area| {
            let repo = a_hundred_commits(area);
            let other = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let gone = |d: &mut Driver, git: i32, why: &str| {
                d.run_until(why, move |_| !runs(git));
            };
            let first = a_search_held(area, &mut d, "gir");
            let second = a_search_held(area, &mut d, "giraffe");
            gone(&mut d, first, "a letter typed stops the search before");
            // A stage, a commit and what they read again leave it alone: it would never end.
            assert!(runs(second));
            for _ in 0..2 {
                git(&repo, &["commit", "-q", "--allow-empty", "-m", "newer"]);
                d.app.refresh_after_git_action();
                d.run_until("the refresh", |app| !app.is_refreshing);
            }
            assert!(runs(second));
            assert_eq!(searching(area).len(), 2);
            d.app.open_repository(other.to_string_lossy().into_owned());
            gone(&mut d, second, "another tab stops it");
            d.run_until("the other repository", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 2)
            });
            // Back, it searches again.
            d.app.open_repository(repo.to_string_lossy().into_owned());
            let at = area.to_path_buf();
            d.run_until("the search again", move |_| searching(&at).len() == 3);
            let third = searching(area)[2];
            eframe::App::on_exit(&mut d.app);
            assert!(!runs(third), "closing the window stops it");
        }
    );
}

/// Back on a tab left with the funnel on, its first read is a search: one stopped there is no
/// failure either.
#[cfg(unix)]
#[test]
fn graph_filter_search__a_search_stopped_on_the_way_back_to_a_tab_is_no_failure() {
    run_isolated!(
        "graph_filter_search__a_search_stopped_on_the_way_back_to_a_tab_is_no_failure",
        |area| {
            let repo = a_hundred_commits(area);
            let other = fixture_repo(area);
            let mut d = Driver::open(&repo);
            filter_by(&mut d, "work");
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                !app.is_refreshing && subjects(app).len() == 2
            });
            d.app.config.git_in_process_reads = false;
            git_that_waits_to_search(area, &mut d.app);
            d.app.open_repository(repo.to_string_lossy().into_owned());
            let at = area.to_path_buf();
            d.run_until("git searching", move |_| !searching(&at).is_empty());
            d.app.close_graph_search();
            let mut said = Vec::new();
            let until = std::time::Instant::now() + Duration::from_secs(20);
            while !(whole_history(&d.app) && subjects(&d.app).len() == 120) {
                assert!(std::time::Instant::now() < until, "the whole history");
                d.step(Vec::new());
                said.push(status_text(&d.app));
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(!said.iter().any(|s| s.contains("Failed")), "{said:?}");
        }
    );
}

/// Another path, solo or a branch hidden: the search running is for other commits, and stops.
#[cfg(unix)]
#[test]
fn graph_filter_search__other_commits_asked_for_stop_the_search_running() {
    run_isolated!(
        "graph_filter_search__other_commits_asked_for_stop_the_search_running",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["branch", "side", "HEAD~3"]);
            let mut d = Driver::open(&repo);
            a_search_held(area, &mut d, "giraffe");
            type Change = fn(&mut CtrlGitApp);
            let changes: [(&str, Change); 3] = [
                ("a path", |app| {
                    app.set_graph_path_filter(Some("a.txt".into()))
                }),
                ("solo", |app| app.set_solo(Some("refs/heads/side".into()))),
                ("solo left", |app| app.set_solo(None)),
            ];
            for (what, change) in changes {
                let running = searching(area);
                let last = *running.last().expect("a git");
                change(&mut d.app);
                let at = area.to_path_buf();
                d.run_until(what, move |_| {
                    !runs(last) && searching(&at).len() > running.len()
                });
            }
            fs::write(area.join("go"), "").expect("let git go");
            d.run_until("the commits found", |app| {
                !app.is_refreshing && subjects(app) == ["giraffe again", "giraffe"]
            });
        }
    );
}

/// `path:` of the path already filtered: the search over it goes, its rows do not stay.
#[test]
fn graph_filter_search__the_same_path_typed_again_leaves_the_search() {
    run_isolated!(
        "graph_filter_search__the_same_path_typed_again_leaves_the_search",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            d.app.set_graph_path_filter(Some("a.txt".into()));
            filter_by(&mut d, "giraffe");
            search_for(&mut d, "Path:a.txt");
            d.key(Key::Enter, Modifiers::NONE);
            assert!(!d.app.graph_search_open);
            d.run_until("the path's commits", |app| {
                !app.is_refreshing && subjects(app).len() == 120
            });
        }
    );
}

/// The commit chosen is rewritten or reset away while the search shows it: closed, nothing is
/// selected rather than another commit, and no history is loaded to look for it. A lost commit
/// chosen from elsewhere stays, and so does one only a stash holds.
#[test]
fn graph_filter_search__closing_on_a_commit_gone_selects_no_other() {
    run_isolated!(
        "graph_filter_search__closing_on_a_commit_gone_selects_no_other",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["checkout", "-q", "a.txt"]);
            fs::write(repo.join("new.txt"), "x\n").expect("a change that stays");
            let mut d = few_loaded(&repo);
            filter_by(&mut d, "again");
            let was = selected(&d.app).expect("the commit found");
            git(&repo, &["commit", "-q", "--amend", "-m", "elephant"]);
            d.app.refresh_state();
            d.run_until("the search without it", |app| {
                !app.is_refreshing && subjects(app).is_empty()
            });
            assert_eq!(selected(&d.app).as_ref(), Some(&was), "while it is on");
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("nothing selected", |app| {
                whole_history(app) && app.selected_hashes.is_empty()
            });
            assert!(
                subjects(&d.app).len() < 119,
                "the history was loaded for it"
            );

            // Rewritten while another question does not find it: gone all the same.
            filter_by(&mut d, "elephant");
            let was_too = selected(&d.app).expect("the commit found");
            filter_by(&mut d, "nothing has this");
            assert_eq!(selected(&d.app).as_ref(), Some(&was_too));
            git(&repo, &["commit", "-q", "--amend", "-m", "elephant two"]);
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("nothing selected", |app| {
                whole_history(app) && app.selected_hashes.is_empty()
            });

            // Chosen from the reflog with the funnel on: never the graph's, it stays.
            filter_by(&mut d, "elephant");
            d.app.select_commit(was.clone());
            d.settle();
            close_the_search(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&was));
            assert!(
                subjects(&d.app).len() < 119,
                "the history was loaded for it"
            );
        }
    );
}

/// The words beside the box change with the rows: rows read between the press on the funnel and its
/// release gave the click to *Next Result*, which did nothing, or to *Close search*.
#[test]
fn graph_filter_search__rows_that_come_during_the_click_do_not_lose_it() {
    run_isolated!(
        "graph_filter_search__rows_that_come_during_the_click_do_not_lose_it",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["checkout", "-q", "a.txt"]);
            git(&repo, &["checkout", "-q", "-b", "side"]);
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "okapi there"],
            );
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["merge", "-q", "--no-ff", "-m", "merged", "side"]);
            git(&repo, &["branch", "-D", "side"]);
            fs::write(repo.join("a.txt"), "changed here\n").expect("a change");
            // Found, then not among first parents; and the other way round.
            for (few, first_parent) in [(false, true), (false, false), (true, true), (true, false)]
            {
                for during_the_press in [true, false] {
                    let case = format!("few {few}, first {first_parent}, press {during_the_press}");
                    let mut d = if few {
                        few_loaded(&repo)
                    } else {
                        Driver::open(&repo)
                    };
                    d.only_refreshes_asked_for();
                    d.app.set_first_parent_history(!first_parent);
                    d.run_until("the rows before", whole_history);
                    search_for(&mut d, "okapi there");
                    let funnel = d.target(FUNNEL).expect("the funnel");

                    // The answer of the refresh is held, and given in the middle of the click.
                    d.app.set_first_parent_history(first_parent);
                    let (give, held) = crossbeam_channel::unbounded();
                    let answers = std::mem::replace(&mut d.app.refresh_rx, held);
                    let answer = answers
                        .recv_timeout(Duration::from_secs(30))
                        .expect("the refresh");
                    d.clock += 1.0;
                    d.step(vec![Event::PointerMoved(funnel)]);
                    let mut answer = Some(answer);
                    for pressed in [true, false] {
                        if pressed == during_the_press {
                            give.send(answer.take().expect("once")).expect("give it");
                        }
                        d.step(vec![Event::PointerButton {
                            pos: funnel,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }]);
                        if during_the_press {
                            assert!(!d.app.refresh_rx.is_empty(), "it waits: {case}");
                        }
                    }
                    d.step(Vec::new());
                    assert!(d.app.refresh_rx.is_empty(), "taken: {case}");
                    d.app.refresh_rx = answers;
                    assert!(d.app.graph_search_open, "still open: {case}");
                    assert!(d.app.graph_search_filter, "the funnel is on: {case}");
                    filter_by(&mut d, "okapi there");
                    assert_eq!(subjects(&d.app), ["okapi there"], "{case}");
                    close_the_search(&mut d);
                    d.app.set_first_parent_history(false);
                    d.run_until("every parent", whole_history);
                }
            }
        }
    );
}

/// Following first parents, the graph passes by the commits of a merged branch, which the search
/// finds: closed on one, it stays selected, for it is not gone.
#[test]
fn graph_filter_search__closing_on_a_commit_first_parents_pass_by_keeps_it() {
    run_isolated!(
        "graph_filter_search__closing_on_a_commit_first_parents_pass_by_keeps_it",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["checkout", "-q", "a.txt"]);
            let other = fixture_repo(area);
            git(&repo, &["checkout", "-q", "-b", "side"]);
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "okapi there"],
            );
            let side = head_hash(&repo);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["merge", "-q", "--no-ff", "-m", "merged", "side"]);
            git(&repo, &["branch", "-D", "side"]);
            fs::write(repo.join("a.txt"), "changed here\n").expect("a change");
            for few in [false, true] {
                let mut d = if few {
                    few_loaded(&repo)
                } else {
                    Driver::open(&repo)
                };
                d.app.set_first_parent_history(true);
                filter_by(&mut d, "okapi there");
                assert_eq!(selected(&d.app).as_ref(), Some(&side));
                close_the_search(&mut d);
                assert_eq!(selected(&d.app).as_ref(), Some(&side), "few {few}");
                refresh_all(&mut d);
                assert_eq!(selected(&d.app).as_ref(), Some(&side), "F5, few {few}");
                // Nor is it over a visit to another tab, or once its merge is written again.
                d.app.open_repository(other.to_string_lossy().into_owned());
                d.run_until("the other repository", |app| {
                    !app.is_refreshing && subjects(app).len() == 2
                });
                d.app.open_repository(repo.to_string_lossy().into_owned());
                d.run_until("back", |app| {
                    whole_history(app) && app.repo_root.ends_with("history")
                });
                all_read(&mut d);
                refresh_all(&mut d);
                assert_eq!(selected(&d.app).as_ref(), Some(&side), "tab, few {few}");
                let merge = head_hash(&repo);
                git(&repo, &["commit", "-q", "--amend", "-m", "merged again"]);
                refresh_all(&mut d);
                assert_eq!(selected(&d.app).as_ref(), Some(&side), "amend, few {few}");
                // The merge gone, nothing has it.
                git(&repo, &["reset", "-q", "HEAD~1"]);
                refresh_all(&mut d);
                assert_eq!(selected(&d.app), None, "gone, few {few}");
                git(&repo, &["reset", "-q", &merge]);
                refresh_all(&mut d);
                d.app.set_first_parent_history(false);
                d.run_until("every parent", whole_history);
            }
        }
    );
}

/// The search finds commits the graph does not show once it is closed, and none of them is gone:
/// a lost one found by its hash, one of a branch left out by solo meanwhile.
#[test]
fn graph_filter_search__closing_on_a_commit_the_graph_does_not_show_keeps_it() {
    run_isolated!(
        "graph_filter_search__closing_on_a_commit_the_graph_does_not_show_keeps_it",
        |area| {
            let repo = a_hundred_commits(area);
            let on_top = |message: &str| {
                let args = ["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", message];
                git_line(&repo, &args)
            };
            let (lost, side) = (on_top("lost work"), on_top("okapi there"));
            git(&repo, &["branch", "side", &side]);
            for few in [false, true] {
                let mut d = if few {
                    few_loaded(&repo)
                } else {
                    Driver::open(&repo)
                };
                filter_by(&mut d, &lost[..10]);
                assert_eq!(selected(&d.app).as_ref(), Some(&lost));
                filter_by(&mut d, "nothing has this");
                filter_by(&mut d, "nor this");
                close_the_search(&mut d);
                assert_eq!(selected(&d.app).as_ref(), Some(&lost), "few {few}");

                filter_by(&mut d, "okapi there");
                assert_eq!(selected(&d.app).as_ref(), Some(&side));
                d.app.set_solo(Some("refs/heads/main".into()));
                d.run_until("the search without it", |app| {
                    !app.is_refreshing && subjects(app).is_empty()
                });
                close_the_search(&mut d);
                assert_eq!(selected(&d.app).as_ref(), Some(&side), "solo, few {few}");
                d.app.set_solo(None);
                d.run_until("every branch", whole_history);
            }
        }
    );
}

/// Another tab, or a refresh, before git said where the commit chosen is: it is not taken for
/// gone meanwhile. Once the graph shows it again it is a commit like the others, followed to its
/// new version.
#[cfg(unix)]
#[test]
fn graph_filter_search__a_commit_being_looked_for_is_not_taken_for_gone() {
    run_isolated!(
        "graph_filter_search__a_commit_being_looked_for_is_not_taken_for_gone",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["checkout", "-q", "a.txt"]);
            git(&repo, &["checkout", "-q", "-b", "side"]);
            let okapi = ["commit", "-q", "--allow-empty", "-m", "okapi there"];
            git(&repo, &okapi);
            fs::write(repo.join("new.txt"), "x\n").expect("a change that stays");
            let side = head_hash(&repo);
            let other = fixture_repo(area);
            let mut d = Driver::open(&repo);
            filter_by(&mut d, "okapi there");
            d.app.set_solo(Some("refs/heads/main".into()));
            d.run_until("the search without it", |app| {
                !app.is_refreshing && subjects(app).is_empty()
            });
            git_that_waits_for("*rev-list*--not*", area, &mut d.app);
            d.key(Key::Escape, Modifiers::NONE);
            let at = area.to_path_buf();
            d.run_until("git being asked", move |app| {
                whole_history(app) && searching(&at).len() == 1
            });
            let epoch = d.app.refresh_epoch;
            d.app.refresh_state();
            d.run_until("a refresh meanwhile", move |app| {
                whole_history(app) && app.refresh_epoch > epoch
            });
            assert_eq!(selected(&d.app).as_ref(), Some(&side));
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                !app.is_refreshing && subjects(app).len() == 2
            });
            d.app.open_repository(repo.to_string_lossy().into_owned());
            d.run_until("back", |app| {
                whole_history(app) && app.repo_root.ends_with("history")
            });
            assert_eq!(selected(&d.app).as_ref(), Some(&side));
            fs::write(area.join("go"), "").expect("let git go");
            all_read(&mut d);
            refresh_all(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&side));
            assert_eq!(
                searching(area).len(),
                2,
                "asked at Esc and on the return alone"
            );
            // Its branch clicked again changes nothing of what is known of it.
            d.app.select_commit(side.clone());
            all_read(&mut d);
            refresh_all(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&side));

            filter_by(&mut d, "nothing has this");
            d.app.set_solo(None);
            d.run_until("every branch searched", |app| {
                !app.is_refreshing && !app.pending_full_refresh
            });
            close_the_search(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&side));
            let amend = [
                "commit",
                "-q",
                "--amend",
                "--allow-empty",
                "-m",
                "okapi two",
            ];
            git(&repo, &amend);
            refresh_all(&mut d);
            assert_eq!(selected(&d.app), Some(head_hash(&repo)));

            // Shown again among the found, it is followed there too.
            filter_by(&mut d, "\"okapi t\"");
            d.app.set_solo(Some("refs/heads/main".into()));
            d.run_until("the search without it", |app| {
                !app.is_refreshing && subjects(app).is_empty()
            });
            close_the_search(&mut d);
            filter_by(&mut d, "\"okapi t\"");
            assert_eq!(selected(&d.app), Some(head_hash(&repo)));
            d.app.set_solo(None);
            d.run_until("it is found again", |app| {
                !app.is_refreshing && subjects(app) == ["okapi two"]
            });
            let amend = [
                "commit",
                "-q",
                "--amend",
                "--allow-empty",
                "-m",
                "okapi three",
            ];
            git(&repo, &amend);
            refresh_all(&mut d);
            assert_eq!(subjects(&d.app), ["okapi three"]);
            assert_eq!(selected(&d.app), Some(head_hash(&repo)));
        }
    );
}

/// In a history longer than what is looked through, a commit too far down is said and stays,
/// also when the history moves; one rewritten is not taken for one too far down.
#[test]
fn graph_filter_search__a_commit_gone_from_a_long_history_is_not_too_far_down() {
    run_isolated!(
        "graph_filter_search__a_commit_gone_from_a_long_history_is_not_too_far_down",
        |area| {
            let mut commits = vec![("giraffe".to_string(), ANA)];
            commits.extend((0..50_100).map(|n| (format!("work {n}"), BRUNO)));
            commits.push(("okapi".to_string(), ANA));
            let repo = repo_over(area, &commits);
            git(&repo, &["checkout", "-q", "a.txt"]);
            fs::write(repo.join("new.txt"), "x\n").expect("a change that stays");
            let mut d = few_loaded(&repo);
            filter_by(&mut d, "giraffe");
            let oldest = selected(&d.app).expect("the commit found");
            close_the_search(&mut d);
            let said = said_above_the_graph(&d);
            assert!(
                said.contains("more than 50000 commits down the graph"),
                "{said}"
            );
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "newer"]);
            refresh_all(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&oldest));
            git(&repo, &["reset", "-q", "HEAD~1"]);

            filter_by(&mut d, "okapi");
            git(&repo, &["commit", "-q", "--amend", "-m", "elephant"]);
            d.app.refresh_state();
            d.run_until("the search without it", |app| {
                !app.is_refreshing && subjects(app).is_empty()
            });
            close_the_search(&mut d);
            assert_eq!(selected(&d.app), None);
            assert_eq!(said_above_the_graph(&d), "");
        }
    );
}

/// The commit found is rewritten while another tab is on screen: closed on the return, the search
/// lets it go as it does when the tab was never left.
#[test]
fn graph_filter_search__a_commit_rewritten_behind_another_tab_is_let_go() {
    run_isolated!(
        "graph_filter_search__a_commit_rewritten_behind_another_tab_is_let_go",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["checkout", "-q", "a.txt"]);
            fs::write(repo.join("new.txt"), "x\n").expect("a change that stays");
            let other = fixture_repo(area);
            let mut d = few_loaded(&repo);
            // The second question chooses the commit with the funnel on already.
            filter_by(&mut d, "work 7");
            filter_by(&mut d, "again");
            let was = selected(&d.app).expect("the commit found");
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                !app.is_refreshing && subjects(app).len() == 2
            });
            git(&repo, &["commit", "-q", "--amend", "-m", "elephant"]);
            d.app.open_repository(repo.to_string_lossy().into_owned());
            d.run_until("the search without it", |app| {
                !app.is_refreshing && app.repo_root.ends_with("history") && subjects(app).is_empty()
            });
            all_read(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&was), "while it is on");
            close_the_search(&mut d);
            assert_eq!(selected(&d.app), None);
        }
    );
}

/// `path:` and Enter read the repository once.
#[test]
fn graph_path_filter__a_path_typed_reads_the_repository_once() {
    run_isolated!(
        "graph_path_filter__a_path_typed_reads_the_repository_once",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            for funnel in [false, true] {
                d.app.set_graph_path_filter(None);
                d.run_until("the whole history", whole_history);
                if funnel {
                    filter_by(&mut d, "giraffe");
                }
                search_for(&mut d, "path:a.txt");
                d.settle_until_still();
                let epoch = d.app.refresh_epoch;
                d.key(Key::Enter, Modifiers::NONE);
                d.run_until("the path's commits", |app| {
                    !app.is_refreshing
                        && !app.pending_full_refresh
                        && app.graph_path_filter.is_some()
                });
                d.settle_until_still();
                assert_eq!(d.app.refresh_epoch, epoch + 1, "funnel {funnel}");
                d.app.graph_search_filter = false;
            }
        }
    );
}

/// A branch clicked that the search did not find brings no more of the found, and *Find* taking
/// over an empty box is on the first match of what is typed next.
#[test]
fn graph_filter_search__a_branch_clicked_loads_nothing_more() {
    run_isolated!(
        "graph_filter_search__a_branch_clicked_loads_nothing_more",
        |area| {
            let mut commits: Vec<(String, &str)> = vec![("bottom".to_string(), ANA)];
            commits.extend((0..2300).map(|n| (format!("work {n}"), ANA)));
            let repo = repo_over(area, &commits);
            git(&repo, &["branch", "deep", "HEAD~2300"]);
            let deep = git_line(&repo, &["rev-parse", "deep"]);
            let mut d = few_loaded(&repo);
            d.only_refreshes_asked_for();
            filter_by(&mut d, "work");
            let (limit, epoch) = (d.app.commit_limit, d.app.refresh_epoch);
            d.app.select_commit(deep.clone());
            d.settle_until_still();
            assert_eq!((d.app.commit_limit, d.app.refresh_epoch), (limit, epoch));
            assert_eq!(selected(&d.app).as_deref(), Some(deep.as_str()));

            // A row of the found, still on screen: the graph does not move for the click.
            let row_deep = git_line(&repo, &["rev-parse", "HEAD~700"]);
            d.app.close_graph_search();
            d.app.select_commit_in_graph(row_deep.clone());
            d.run_until("the pages up to it", |app| {
                whole_history(app) && graph_hashes(app).contains(&row_deep)
            });
            filter_by(&mut d, "work");
            // Clicked while the history is on its way back too, also one that was found.
            let found_deep = git_line(&repo, &["rev-parse", "HEAD~1500"]);
            d.app.close_graph_search();
            d.app.select_commit(found_deep.clone());
            d.run_until("the pages up to it", |app| {
                whole_history(app) && graph_hashes(app).contains(&found_deep)
            });
            filter_by(&mut d, "work");
            d.app.close_graph_search();
            d.app.select_commit(deep.clone());
            d.run_until("the pages up to it", |app| {
                whole_history(app) && subjects(app).iter().any(|s| s == "bottom")
            });
            d.app.set_graph_search_filter(true);
            d.app.set_graph_search_filter(false);
            search_for(&mut d, "1");
            assert_eq!(d.app.graph_search_current, Some(0));
        }
    );
}

/// The letters of a word typed at once are one search, and no git.
#[test]
fn graph_filter_search__a_word_typed_is_one_search() {
    run_isolated!("graph_filter_search__a_word_typed_is_one_search", |area| {
        let repo = a_hundred_commits(area);
        let mut d = Driver::open(&repo);
        filter_by(&mut d, "work");
        d.app.search_query.clear();
        d.app.graph_search_focus = true;
        d.settle();
        let asked = last_git_command_id();
        let searches = d.app.graph_funnel.searches_started;
        for letter in "giraffe".chars() {
            d.step(vec![Event::Text(letter.to_string())]);
        }
        d.run_until("the commits found", |app| {
            !app.is_refreshing && subjects(app).len() == 2
        });
        d.settle_until_still();
        let logs: Vec<String> = git_commands_since(&repo, asked)
            .into_iter()
            .filter(|command| command.contains("log ") && !command.contains("%G?"))
            .collect();
        assert_eq!(logs, Vec::<String>::new());
        assert_eq!(d.app.graph_funnel.searches_started, searches + 1);
    });
}

/// A commit missing from the disk: what was found before it stays, and that is said.
#[test]
fn graph_filter_search__a_commit_missing_is_said_not_zero_results() {
    run_isolated!(
        "graph_filter_search__a_commit_missing_is_said_not_zero_results",
        |area| {
            let repo = fixture_repo(area);
            let base = git_line(&repo, &["rev-parse", "HEAD~1"]);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "third is"]);
            let mut d = Driver::open(&repo);
            let object = repo.join(".git/objects").join(&base[..2]).join(&base[2..]);
            #[cfg(windows)]
            {
                let mut permissions = fs::metadata(&object).expect("the object").permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                fs::set_permissions(&object, permissions).expect("make it writable");
            }
            fs::remove_file(&object).expect("lose the first commit");
            // Read as the repository was opened, it is still in memory.
            ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
            search_for(&mut d, "s");
            d.click_label(FUNNEL);
            d.run_until("the end of the search", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.filter.is_some())
            });
            d.settle();
            d.settle();
            assert!(d.has("1 of 2, then it stopped"), "{:?}", d.visible_labels());
            assert_eq!(subjects(&d.app), ["third is", "second"]);
            assert!(
                status_text(&d.app).contains("The search stopped before the end"),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

#[test]
fn graph_filter_search__a_hash_outside_the_graph_is_found_and_said() {
    run_isolated!(
        "graph_filter_search__a_hash_outside_the_graph_is_found_and_said",
        |area| {
            let repo = fixture_repo(area);
            let lost = git_line(
                &repo,
                &[
                    "commit-tree",
                    "HEAD^{tree}",
                    "-p",
                    "HEAD",
                    "-m",
                    "lost work",
                ],
            );
            let mut d = Driver::open(&repo);
            filter_by(&mut d, &lost[..10]);
            assert_eq!(subjects(&d.app), ["lost work"]);
            assert!(
                d.has("1 of 1, not in the graph"),
                "{:?}",
                d.visible_labels()
            );
            // In the graph, nothing is said of it.
            let head = head_hash(&repo);
            filter_by(&mut d, &head);
            assert!(d.has("1 of 1"), "{:?}", d.visible_labels());
        }
    );
}

/// Commits that come while the funnel is on are looked at alone: the list has them where their date
/// puts them, the commit chosen stays, one rewritten is followed, and no search starts again.
#[test]
fn graph_filter_search__new_commits_are_added_and_the_choice_follows() {
    run_isolated!(
        "graph_filter_search__new_commits_are_added_and_the_choice_follows",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = few_loaded(&repo);
            filter_by(&mut d, "giraffe");
            let started = d.app.graph_funnel.searches_started;
            let newest = selected(&d.app).expect("the first found");
            let read = |d: &mut Driver| {
                d.app.refresh_state();
                all_read(d);
                d.run_until("the search in step", |app| {
                    app.graph_funnel
                        .search
                        .as_ref()
                        .is_some_and(|s| s.is_done())
                });
                d.settle();
            };
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "a giraffe more"],
            );
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "nothing"]);
            read(&mut d);
            assert_eq!(
                subjects(&d.app),
                ["a giraffe more", "giraffe again", "giraffe"]
            );
            assert_eq!(selected(&d.app), Some(newest.clone()));
            assert!(d.has("2 of 3"), "{:?}", d.visible_labels());
            // By the name of a branch, and then not any more.
            git(&repo, &["branch", "giraffes", "HEAD~7"]);
            read(&mut d);
            assert_eq!(subjects(&d.app).len(), 4);
            git(&repo, &["branch", "-D", "giraffes"]);
            read(&mut d);
            assert_eq!(subjects(&d.app).len(), 3);
            // Rewritten: the new version is chosen in its place.
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            read(&mut d);
            let top = d.app.repo_state.as_ref().expect("read").rows[0]
                .hash
                .clone();
            d.app.select_commit(top);
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--amend",
                    "--allow-empty",
                    "-m",
                    "a giraffe less",
                ],
            );
            read(&mut d);
            assert_eq!(subjects(&d.app)[0], "a giraffe less");
            assert_eq!(
                selected(&d.app),
                Some(git_line(&repo, &["rev-parse", "HEAD"]))
            );
            assert_eq!(
                d.app.graph_funnel.searches_started, started,
                "no search again"
            );
            // *Refresh* looks through all of it again, the list staying meanwhile.
            d.app.refresh_asked();
            all_read(&mut d);
            assert_eq!(d.app.graph_funnel.searches_started, started + 1);
            d.run_until("the search again", |app| found_all(app, "giraffe"));
            assert_eq!(subjects(&d.app).len(), 3);
        }
    );
}

/// Scrolled down the list, commits found above do not move the ones under the pointer.
#[test]
fn graph_filter_search__commits_that_come_do_not_move_the_list_under_the_pointer() {
    run_isolated!(
        "graph_filter_search__commits_that_come_do_not_move_the_list_under_the_pointer",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = few_loaded(&repo);
            filter_by(&mut d, "work");
            d.app.graph_state.pending_scroll_y = Some(1_400.0);
            d.settle();
            let on_top = |d: &Driver| {
                let repo = d.app.repo_state.as_ref().expect("read");
                d.app.graph_state.top_row(repo).expect("a row")
            };
            let before = on_top(&d);
            for n in 0..3 {
                let message = format!("work of now {n}");
                git(&repo, &["commit", "-q", "--allow-empty", "-m", &message]);
            }
            d.app.refresh_state();
            d.run_until("the new ones", |app| subjects(app).len() == 121);
            d.settle();
            assert_eq!(on_top(&d), before);
        }
    );
}

/// Two commits found, the older by its date the child of the other, as after a rebase of an old
/// commit: they are compared from the parent to the child.
#[test]
fn graph_filter_search__two_found_are_compared_by_their_history() {
    run_isolated!(
        "graph_filter_search__two_found_are_compared_by_their_history",
        |area| {
            let repo = a_hundred_commits(area);
            let commit = |message: &str, date: i64| {
                fs::write(repo.join("a.txt"), message).expect("edit");
                git(&repo, &["add", "-A"]);
                let tree = git_line(&repo, &["write-tree"]);
                let out = Command::new("git")
                    .args(["commit-tree", &tree, "-p", "HEAD", "-m", message])
                    .env("GIT_AUTHOR_DATE", format!("{date} +0000"))
                    .env("GIT_COMMITTER_DATE", format!("{date} +0000"))
                    .current_dir(&repo)
                    .output()
                    .expect("git commit-tree");
                let made = String::from_utf8_lossy(&out.stdout).trim().to_string();
                git(&repo, &["reset", "-q", "--hard", &made]);
                made
            };
            // The child is found first, newer; a tag brings the parent before it.
            let parent = commit("gnu parent", 1_900_000_000);
            let child = commit("gnu child", 1_800_000_000);
            git(&repo, &["tag", "there", &parent]);
            fs::write(repo.join("new.txt"), "x\n").expect("a change");
            let mut d = few_loaded(&repo);
            filter_by(&mut d, "gnu");
            assert_eq!(subjects(&d.app), ["gnu parent", "gnu child"]);
            d.app.selected_hashes = HashSet::from([parent.clone(), child.clone()]);
            d.app.update_commit_selection_details();
            d.run_until("the files", |app| {
                (app.multi_commit_detail.as_ref()).is_some_and(|detail| !detail.loading)
            });
            let detail = d.app.multi_commit_detail.as_ref().expect("two commits");
            assert_eq!((&detail.base, &detail.target), (&parent, &child));
            d.app.compare_commits(child.clone(), parent.clone());
            all_read(&mut d);
            assert_eq!(d.app.active_tab, AppTab::Compare);
            assert_eq!(
                (&d.app.compare_base, &d.app.compare_target),
                (&parent, &child)
            );
        }
    );
}

/// *Refresh* where the history can't be read keeps what was found and says the search stopped; once
/// it can be, and a commit came, the list is whole and no longer says so.
#[test]
fn graph_filter_search__once_the_history_is_read_again_nothing_is_said_of_a_stop() {
    run_isolated!(
        "graph_filter_search__once_the_history_is_read_again_nothing_is_said_of_a_stop",
        |area| {
            let repo = long_history_repo(area);
            let mut d = few_loaded(&repo);
            filter_by(&mut d, "regex:69[0-9]$");
            assert_eq!(subjects(&d.app).len(), 10);
            let (packs, away) = (repo.join(".git/objects/pack"), area.join("packs"));
            ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
            fs::rename(&packs, &away).expect("take the packs away");
            d.app.graph_funnel.search_again = true;
            d.app.go_on_searching();
            let done = |app: &CtrlGitApp| {
                (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_done())
            };
            d.run_until("the search that fails", done);
            d.settle();
            assert!(
                d.has("1 of 10, then it stopped"),
                "{:?}",
                d.visible_labels()
            );
            let _ = fs::remove_dir_all(&packs);
            fs::rename(&away, &packs).expect("bring them back");
            ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "again main 690"],
            );
            refresh_all(&mut d);
            d.run_until("what came", done);
            d.settle();
            assert!(d.has("2 of 11"), "{:?}", d.visible_labels());
        }
    );
}

/// Out of the funnel with the branches unread, the graph has the history it had before the search,
/// not nothing.
#[test]
fn graph_filter_search__leaving_it_with_the_branches_unread_shows_the_history_of_before() {
    run_isolated!(
        "graph_filter_search__leaving_it_with_the_branches_unread_shows_the_history_of_before",
        |area| {
            let repo = a_hundred_commits(area);
            git(&repo, &["branch", "hidden", "HEAD~3"]);
            git(&repo, &["pack-refs", "--all"]);
            let mut d = few_loaded(&repo);
            // Hidden branches are not known without the branches: the history can't be read.
            d.app.muted_branches.insert("hidden".into());
            refresh_all(&mut d);
            let before = subjects(&d.app);
            filter_by(&mut d, "giraffe");
            let packed = fs::read(repo.join(".git/packed-refs")).expect("packed-refs");
            fs::write(repo.join(".git/packed-refs"), "not a reference\n").expect("damage it");
            ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
            refresh_all(&mut d);
            assert_eq!(
                subjects(&d.app),
                ["giraffe again", "giraffe"],
                "the found stay"
            );
            close_the_search(&mut d);
            assert_eq!(subjects(&d.app), before);
            assert!(
                d.has_text_starting_with("Can't read"),
                "{:?}",
                d.visible_labels()
            );
            // The graph draws them, with their lines.
            assert_eq!(d.app.graph_state.last_rows_len, before.len());
            assert!(!d.app.graph_state.last_search_results);
            fs::write(repo.join(".git/packed-refs"), packed).expect("mend it");
            ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
            refresh_all(&mut d);
            assert_eq!(subjects(&d.app), before);
        }
    );
}

/// A repository with a merge of `side` into `main`, whose graph follows first parents.
fn first_parents(area: &Path) -> (PathBuf, Driver, [String; 2]) {
    let repo = a_hundred_commits(area);
    git(&repo, &["checkout", "-q", "a.txt"]);
    git(&repo, &["checkout", "-q", "-b", "side", "HEAD~2"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "okapi one"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "okapi two"]);
    let hashes = ["side~1", "side"].map(|rev| git_line(&repo, &["rev-parse", rev]));
    git(&repo, &["checkout", "-q", "main"]);
    git(
        &repo,
        &["merge", "-q", "--no-ff", "-m", "merge side", "side"],
    );
    git(&repo, &["branch", "-q", "-D", "side"]);
    fs::write(repo.join("new.txt"), "x\n").expect("a change");
    let mut d = Driver::open(&repo);
    d.app.set_first_parent_history(true);
    all_read(&mut d);
    assert!(!subjects(&d.app).contains(&"okapi two".to_string()));
    (repo, d, hashes)
}

/// With *First-Parent History*, a commit of a merged branch chosen among those found stays chosen
/// when the search closes and another tab is shown before the history is back.
#[test]
fn graph_filter_search__a_commit_first_parents_pass_by_stays_over_a_tab_left_at_once() {
    run_isolated!(
        "graph_filter_search__a_commit_first_parents_pass_by_stays_over_a_tab_left_at_once",
        |area| {
            let (repo, mut d, [_, two]) = first_parents(area);
            let other = fixture_repo(area);
            filter_by(&mut d, "okapi two");
            assert_eq!(selected(&d.app).as_ref(), Some(&two));
            d.app.close_graph_search();
            assert!(d.app.is_refreshing, "the history is on its way");
            d.app.open_repository(other.to_string_lossy().into_owned());
            all_read(&mut d);
            d.app.open_repository(repo.to_string_lossy().into_owned());
            all_read(&mut d);
            refresh_all(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&two));
            // Gone meanwhile, it is let go.
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            refresh_all(&mut d);
            assert_eq!(selected(&d.app), None);
        }
    );
}

/// The same for two commits chosen, and *Refresh* after; one of them that no branch has any more is
/// let go alone.
#[test]
fn graph_filter_search__two_commits_first_parents_pass_by_stay_over_a_refresh() {
    run_isolated!(
        "graph_filter_search__two_commits_first_parents_pass_by_stay_over_a_refresh",
        |area| {
            let (repo, mut d, [one, two]) = first_parents(area);
            filter_by(&mut d, "okapi");
            d.app.selected_hashes = HashSet::from([one.clone(), two.clone()]);
            d.app.update_commit_selection_details();
            close_the_search(&mut d);
            for _ in 0..2 {
                refresh_all(&mut d);
                assert_eq!(d.app.selected_hashes.len(), 2);
            }
            let other = fixture_repo(&area.join("other"));
            for tab in [&other, &repo] {
                d.app.open_repository(tab.to_string_lossy().into_owned());
                all_read(&mut d);
            }
            assert_eq!(d.app.selected_hashes.len(), 2, "back on the tab");
            // `main` goes back before the merge; a tag keeps the first of the two.
            git(&repo, &["tag", "kept", &one]);
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            refresh_all(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&one));
        }
    );
}

/// The search is closed on a commit far down, and opened again while the graph is still on its way to
/// it: it goes there no more. The jump waited under the search, to move the graph later.
#[test]
fn graph_load_more__a_search_opened_again_ends_the_jump_to_the_commit_chosen() {
    run_isolated!(
        "graph_load_more__a_search_opened_again_ends_the_jump_to_the_commit_chosen",
        |area| {
            let repo = a_hundred_commits(area);
            let mut d = few_loaded(&repo);
            d.only_refreshes_asked_for();
            filter_by(&mut d, "okapi");
            assert_eq!(subjects(&d.app), ["giraffe"]);
            assert!(selected(&d.app).is_some(), "the one found is chosen");
            // The page that brings it is held.
            let none = crossbeam_channel::unbounded().1;
            let pages = std::mem::replace(&mut d.app.more_commits_rx, none);
            d.app.close_graph_search();
            d.run_until("the way to the commit", |app| app.graph_jump.is_some());
            d.app.graph_search_open = true;
            d.app.search_query = "work 7".into();
            d.app.graph_search_filter = false;
            d.app.set_graph_search_filter(true);
            assert!(d.app.graph_jump.is_none(), "still on its way");
            d.app.more_commits_rx = pages;
            d.run_until("the commits found", |app| found_all(app, "work 7"));
        }
    );
}

/// Commits chosen among those found, far down the history: whether they are still there is asked of one git
/// for them all, as the search closes and each time a reference moves. It was one for each.
#[test]
fn graph_filter_search__e2e_many_commits_chosen_cost_one_git() {
    run_isolated!(
        "graph_filter_search__e2e_many_commits_chosen_cost_one_git",
        |area| {
            let repo = long_history_repo(area);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.only_refreshes_asked_for();
            filter_by(&mut d, "main 1");
            let rows = d.app.repo_state.as_ref().unwrap().rows.clone();
            let chosen: HashSet<String> = rows
                .iter()
                .rev()
                .take(20)
                .map(|row| row.hash.clone())
                .collect();
            assert_eq!(chosen.len(), 20);
            d.app.selected_hashes = chosen.clone();
            d.settle();
            let held = |command: &&String| command.contains("--not --branches");
            let asked = |d: &mut Driver, what: &str, act: &mut dyn FnMut(&mut Driver)| {
                let before = last_git_command_id();
                act(d);
                d.run_until(what, |app| {
                    whole_history(app) && app.reads_pending == 0 && !app.is_refreshing
                });
                d.settle();
                let commands = git_commands_since(&repo, before);
                assert_eq!(d.app.selected_hashes, chosen, "{what}: still chosen");
                let gits = commands.iter().filter(held).count();
                assert!((1..=2).contains(&gits), "{what}: {commands:?}");
            };
            asked(&mut d, "the search closed", &mut |d| {
                d.app.close_graph_search()
            });
            asked(&mut d, "a commit", &mut |d| {
                git(&repo, &["commit", "-q", "--allow-empty", "-m", "came"]);
                d.app.refresh_state();
            });
        }
    );
}

/// `↓` on the last commit listed waits for the next page of them, and another is chosen meanwhile: it stays
/// so. The one under it was chosen as the page came.
#[test]
fn graph_filter_search__e2e_one_chosen_while_a_page_comes_stays_chosen() {
    run_isolated!(
        "graph_filter_search__e2e_one_chosen_while_a_page_comes_stays_chosen",
        |area| {
            let repo = long_history_repo(area);
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            filter_by(&mut d, "main");
            let rows = |d: &Driver| d.app.repo_state.as_ref().unwrap().rows.clone();
            let listed = rows(&d);
            assert_eq!(listed.len(), 500);
            for stays in [true, false] {
                let last = rows(&d).last().unwrap().hash.clone();
                d.app.select_commit_in_graph(last.clone());
                d.app.step_graph_search(true);
                if stays {
                    d.app.select_commit_in_graph(listed[10].hash.clone());
                }
                let before = rows(&d).len();
                if stays {
                    d.run_until("the page", |app| {
                        app.repo_state.as_ref().unwrap().rows.len() > before
                    });
                    d.settle();
                    assert_eq!(selected(&d.app), Some(listed[10].hash.clone()));
                    // Listed again from the first page, for the other way.
                    d.app.close_graph_search();
                    d.run_until("the history", whole_history);
                    filter_by(&mut d, "main");
                } else {
                    d.run_until("the next one", |app| {
                        selected(app).is_some_and(|hash| hash != last)
                    });
                    assert_eq!(selected(&d.app), Some(rows(&d)[500].hash.clone()));
                }
            }
        }
    );
}
