//! Review 2026-11-16, user flows (b): exploratory tests, removed after the review.

use super::*;
use crate::modals::code_search::MAX_HITS;

fn ctrl_shift() -> Modifiers {
    Modifiers {
        ctrl: true,
        shift: true,
        ..Default::default()
    }
}

fn palette(d: &mut Driver, text: &str) {
    d.key(Key::P, ctrl_shift());
    d.type_text(text);
    d.settle();
    d.key(Key::Enter, Modifiers::NONE);
    d.settle();
}

fn init_repo(dir: &Path) {
    fs::create_dir_all(dir).expect("create repository");
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "CtrlGit UI E2E"]);
    git(dir, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(dir, &["config", "core.autocrlf", "false"]);
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", message]);
}

/// The window `title` is there, whole, inside the viewport, and taller than its title bar.
fn assert_window_whole(d: &Driver, title: &str, step: &str) {
    let Some((rect, widgets)) = d.window(title) else {
        panic!(
            "[{step}] no window `{title}`; visible: {:?}",
            d.visible_labels()
        )
    };
    assert!(
        rect.height() > 150.0 && widgets.len() >= 3,
        "[{step}] `{title}` folded: {rect:?} with {} widgets",
        widgets.len()
    );
    if let Some(problem) = window_overflow(d, title) {
        eprintln!("FLOWS_B OVERFLOW [{step}] {problem}");
    }
}

fn window_overflow(d: &Driver, title: &str) -> Option<String> {
    let (rect, _) = d.window(title)?;
    let view = Rect::from_min_size(Pos2::ZERO, d.viewport);
    (rect.left() < -1.0 || rect.right() > view.right() + 1.0).then(|| {
        format!(
            "`{title}` sticks out of the {:.0} px window: {rect:?}",
            view.width()
        )
    })
}

#[test]
fn flows_b_windows_fit_a_320_px_window() {
    run_isolated!("flows_b_windows_fit_a_320_px_window", |area| {
        let repo = preview_repo(area);
        git(&repo, &["branch", "topic", "feat"]);
        let mut d = Driver::open(&repo);
        d.viewport = vec2(320.0, 600.0);
        d.settle_until_still();
        let mut problems = Vec::new();
        palette(&mut d, "search code at");
        d.settle_until_still();
        problems.extend(window_overflow(&d, "Search Code"));
        d.key(Key::Escape, Modifiers::NONE);
        d.app
            .open_range_diff("feat~1".into(), "feat".into(), "main".into());
        d.run_until("the comparison", range_ready);
        d.settle_until_still();
        problems.extend(window_overflow(&d, "Range-Diff"));
        d.key(Key::Escape, Modifiers::NONE);
        d.app.open_conflict_preview("feat".into());
        d.run_until("the preview", |app| {
            matches!(app.prompt_modal, Some(PromptModal::ConflictPreview(_)))
        });
        d.settle_until_still();
        problems.extend(window_overflow(&d, "Conflict Preview"));
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

// -------------------------------------------------------------------------------------------
// Search Code
// -------------------------------------------------------------------------------------------

fn search_repo(area: &Path) -> PathBuf {
    let repo = area.join("search");
    init_repo(&repo);
    fs::write(
        repo.join("a.txt"),
        "needle one\n\tneedle tabbed\nNeedle Upper\nneedles plural\n",
    )
    .unwrap();
    fs::create_dir_all(repo.join("dir with space")).unwrap();
    fs::write(
        repo.join("dir with space/café ü.txt"),
        "été needle\nnothing\n",
    )
    .unwrap();
    fs::write(repo.join("-dash.txt"), "-flag here\n").unwrap();
    fs::write(repo.join("bin.dat"), b"needle\0binary\n").unwrap();
    fs::write(repo.join("many.txt"), "x\n".repeat(25_000)).unwrap();
    // Lines git's regex engine takes a long time over, for Stop.
    let mut slow = String::new();
    let mut seed = 7u64;
    for _ in 0..300 {
        for _ in 0..300 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            slow.push(if seed >> 63 == 0 { 'a' } else { 'b' });
        }
        slow.push('\n');
    }
    fs::write(repo.join("slow.txt"), slow).unwrap();
    commit_all(&repo, "search base");
    fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();
    canonical_path(&repo).unwrap()
}

/// `(path, line)` of `git grep` with these flags at HEAD.
fn git_grep(repo: &Path, flags: &[&str], query: &str) -> Vec<(String, u32)> {
    let mut args = vec!["-c", "core.quotePath=false", "grep", "-I", "-n", "-z"];
    args.extend(flags);
    args.extend(["-e", query, "HEAD", "--"]);
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(&args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\0');
            let path = f.next()?.strip_prefix("HEAD:")?.to_string();
            let n = f.next()?.parse().ok()?;
            Some((path, n))
        })
        .collect()
}

fn search_hits(app: &CtrlGitApp) -> Vec<(String, u32)> {
    app.code_search
        .as_ref()
        .map(|s| {
            s.modal
                .hits
                .iter()
                .map(|h| (h.path.clone(), h.line))
                .collect()
        })
        .unwrap_or_default()
}

fn search_done(app: &CtrlGitApp) -> bool {
    app.code_search
        .as_ref()
        .is_some_and(|s| s.modal.searched.is_some() && !s.modal.searching)
}

fn set_query(d: &mut Driver, query: &str) {
    d.app.code_search.as_mut().unwrap().modal.query = query.to_string();
    d.settle();
}

fn click_in_window(d: &mut Driver, title: &str, label: &str) {
    let (_, widgets) = d.window(title).expect("the window");
    // The toolbar behind the window is inside its rectangle too: the lowest one.
    let pos = widgets
        .iter()
        .filter(|w| w.label == label)
        .max_by(|a, b| a.center.y.total_cmp(&b.center.y))
        .unwrap_or_else(|| panic!("no `{label}` in `{title}`"))
        .center;
    d.click(pos);
}

fn run_search(d: &mut Driver, query: &str) {
    set_query(d, query);
    click_in_window(d, "Search Code", "Search");
    d.run_until("the search to end", search_done);
    d.settle();
}

/// The text the window selected in the file of the hit picked, as the file has it.
fn selected_in_preview(app: &CtrlGitApp) -> Option<String> {
    let modal = &app.code_search.as_ref()?.modal;
    let contents = modal.preview.as_ref()?.contents.as_ref().ok()?.clone();
    let selection = modal.view.selection?;
    let raw = contents.lines().nth(selection.anchor.line as usize)?;
    let from = crate::inspector::code_view::raw_offset(raw, selection.start().col);
    let to = crate::inspector::code_view::raw_offset(raw, selection.end().col);
    raw.get(from..to).map(str::to_string)
}

#[test]
fn flows_b_search_code_options_and_results_match_git_grep() {
    run_isolated!(
        "flows_b_search_code_options_and_results_match_git_grep",
        |area| {
            let repo = search_repo(area);
            let mut d = Driver::open(&repo);
            palette(&mut d, "search code at");
            assert!(d.app.code_search.is_some(), "the palette opens it");
            assert_window_whole(&d, "Search Code", "opened");

            // Enter on an empty query: nothing runs.
            d.key(Key::Enter, Modifiers::NONE);
            assert!(d.app.code_search.as_ref().unwrap().modal.searched.is_none());
            assert_window_whole(&d, "Search Code", "empty query");

            // Typed, then Enter, as a user does.
            d.type_text("needle");
            let typed_after_empty_enter = d.app.code_search.as_ref().unwrap().modal.query.clone();
            if typed_after_empty_enter.is_empty() {
                d.click_label("Search code");
                d.type_text("needle");
            }
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the search to end", search_done);
            d.settle();
            assert_eq!(
                search_hits(&d.app),
                git_grep(&repo, &["-i", "-F"], "needle")
            );
            assert!(
                !search_hits(&d.app).iter().any(|(p, _)| p == "bin.dat"),
                "binary left out"
            );
            assert!(d.has("5 lines in 2 files"), "{:?}", d.visible_labels());
            assert_window_whole(&d, "Search Code", "searched");

            // The unicode path with spaces: its file, its match selected.
            d.click_label("dir with space/café ü.txt:1");
            d.run_until("the unicode file", |app| {
                app.code_search.as_ref().is_some_and(|s| {
                    s.modal.preview.as_ref().is_some_and(|p| {
                        p.path == "dir with space/café ü.txt" && p.contents.is_ok()
                    })
                })
            });
            assert_eq!(selected_in_preview(&d.app).as_deref(), Some("needle"));

            // The line indented by a tab: its match selected.
            d.click_label("a.txt:2");
            d.run_until("a.txt", |app| {
                app.code_search.as_ref().is_some_and(|s| {
                    s.modal
                        .preview
                        .as_ref()
                        .is_some_and(|p| p.path == "a.txt" && p.contents.is_ok())
                        && s.modal.selected.is_some_and(|i| s.modal.hits[i].line == 2)
                })
            });
            d.settle();
            let tabbed = selected_in_preview(&d.app);
            eprintln!("FLOWS_B tabbed selection: {tabbed:?}");

            // Each option searches again, as git would.
            d.click_label("Aa");
            d.run_until("the case-sensitive search", search_done);
            assert_eq!(search_hits(&d.app), git_grep(&repo, &["-F"], "needle"));
            assert_window_whole(&d, "Search Code", "match case");
            d.click_label("Aa");
            d.run_until("search", search_done);
            d.click_label("ab");
            d.run_until("the whole-word search", search_done);
            assert_eq!(
                search_hits(&d.app),
                git_grep(&repo, &["-i", "-w", "-F"], "needle")
            );
            d.click_label("ab");
            d.run_until("search", search_done);
            d.click_label(".*");
            d.run_until("the regex search", search_done);
            assert_eq!(
                search_hits(&d.app),
                git_grep(&repo, &["-i", "-E"], "needle")
            );
            assert_window_whole(&d, "Search Code", "regex");

            // A regex git rejects: its words, in the window.
            run_search(&mut d, "need(le");
            let error = d.app.code_search.as_ref().unwrap().modal.error.clone();
            {
                let m = &d.app.code_search.as_ref().unwrap().modal;
                eprintln!(
                    "FLOWS_B bad regex: {error:?} query={:?} searched={:?} hits={} summary={:?}",
                    m.query,
                    m.searched,
                    m.hits.len(),
                    m.summary()
                );
            }
            assert!(error.is_some(), "git's error is said");
            assert_window_whole(&d, "Search Code", "bad regex");
            d.click_label(".*");
            d.run_until("search", search_done);

            // A query that starts with `-`.
            run_search(&mut d, "-flag");
            assert_eq!(
                search_hits(&d.app),
                vec![("-dash.txt".to_string(), 1)],
                "{:?}",
                d.app.code_search.as_ref().unwrap().modal.error
            );

            // Nothing found.
            run_search(&mut d, "zzzz-not-there");
            assert!(d.has("No line matches"), "{:?}", d.visible_labels());

            // More than the window lists: it says so.
            run_search(&mut d, "x");
            assert_eq!(search_hits(&d.app).len(), MAX_HITS);
            assert!(d.app.code_search.as_ref().unwrap().modal.truncated);
            assert!(
                d.has_text_starting_with("The first 20000 lines"),
                "{:?}",
                d.visible_labels()
            );
            assert_window_whole(&d, "Search Code", "truncated");
            // Exactly as many as the limit is not more.
            let exact = "needle\n".repeat(MAX_HITS);
            let _ = exact;

            // Esc closes; reopened, the query and options are back.
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.code_search.is_none());
            palette(&mut d, "search code at");
            assert_eq!(d.app.code_search.as_ref().unwrap().modal.query, "x");
            assert_window_whole(&d, "Search Code", "reopened");
            assert_eq!(
                typed_after_empty_enter, "needle",
                "typing after Enter on the empty field reaches it"
            );
        }
    );
}

#[test]
fn flows_b_search_code_exactly_the_limit_is_not_truncated() {
    run_isolated!(
        "flows_b_search_code_exactly_the_limit_is_not_truncated",
        |area| {
            let repo = area.join("exact");
            init_repo(&repo);
            fs::write(repo.join("y.txt"), "y\n".repeat(MAX_HITS)).unwrap();
            commit_all(&repo, "exact");
            fs::write(repo.join("scratch.txt"), "x\n").unwrap();
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            palette(&mut d, "search code at");
            d.type_text("y");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the search to end", search_done);
            d.settle();
            assert_eq!(search_hits(&d.app).len(), MAX_HITS);
            assert_eq!(git_grep(&repo, &["-F"], "y").len(), MAX_HITS);
            let modal = &d.app.code_search.as_ref().unwrap().modal;
            assert!(
                !modal.truncated,
                "all {MAX_HITS} lines git finds are listed, yet: {}",
                modal.summary()
            );
        }
    );
}

#[test]
fn flows_b_search_code_tab_indented_match_is_selected() {
    run_isolated!(
        "flows_b_search_code_tab_indented_match_is_selected",
        |area| {
            let repo = search_repo(area);
            let mut d = Driver::open(&repo);
            palette(&mut d, "search code at");
            d.type_text("needle tabbed");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the line and its file", |app| {
                app.code_search.as_ref().is_some_and(|s| {
                    !s.modal.searching
                        && s.modal
                            .preview
                            .as_ref()
                            .is_some_and(|p| p.path == "a.txt" && p.contents.is_ok())
                })
            });
            d.settle();
            assert_eq!(
                selected_in_preview(&d.app).as_deref(),
                Some("needle tabbed"),
                "the match on a line indented by a tab"
            );
        }
    );
}

#[test]
fn flows_b_search_code_stop_says_the_search_was_stopped() {
    run_isolated!(
        "flows_b_search_code_stop_says_the_search_was_stopped",
        |area| {
            let repo = search_repo(area);
            let mut d = Driver::open(&repo);
            palette(&mut d, "search code at");
            d.type_text(r"(.*)(.*)\2\1z");
            d.click_label(".*");
            d.click_label("Search code");
            d.key(Key::Enter, Modifiers::NONE);
            assert!(
                d.app.code_search.as_ref().unwrap().modal.searching,
                "still searching"
            );
            assert_window_whole(&d, "Search Code", "searching");
            d.click_label("Stop");
            d.run_until("the search to stop", search_done);
            d.settle();
            let summary = d.app.code_search.as_ref().unwrap().modal.summary();
            eprintln!("FLOWS_B after Stop: {summary}");
            assert_ne!(
                summary, "No line matches",
                "a stopped search is not one that found nothing"
            );
        }
    );
}

#[test]
fn flows_b_search_code_small_window_and_tab_switch() {
    run_isolated!("flows_b_search_code_small_window_and_tab_switch", |area| {
        let repo = search_repo(area);
        let other = area.join("other");
        init_repo(&other);
        fs::write(other.join("o.txt"), "needle\n").unwrap();
        commit_all(&other, "other");
        let other = canonical_path(&other).unwrap();
        let mut d = Driver::open(&repo);
        palette(&mut d, "search code at");
        d.type_text("needle");
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("the search to end", search_done);

        // Another repository's tab, and back.
        d.app.open_repository(other.to_string_lossy().into_owned());
        d.settle();
        d.run_until("the other repository", |app| {
            !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
        });
        assert!(d.app.code_search.is_none(), "not over the other repository");
        d.app.open_repository(repo.to_string_lossy().into_owned());
        d.settle();
        d.run_until("back", |app| {
            !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
        });
        palette(&mut d, "search code at");
        assert_eq!(
            d.app.code_search.as_ref().unwrap().modal.query,
            "needle",
            "its last query"
        );

        // 320 px wide.
        for size in [vec2(320.0, 600.0), vec2(700.0, 420.0)] {
            d.viewport = size;
            d.settle_until_still();
            assert_window_whole(&d, "Search Code", &format!("{size:?}"));
            let problems = d.layout_problems();
            eprintln!("FLOWS_B search code {size:?} problems: {problems:?}");
        }
    });
}

#[test]
fn flows_b_search_code_detached_merge_and_empty_repo() {
    run_isolated!(
        "flows_b_search_code_detached_merge_and_empty_repo",
        |area| {
            // During a merge: HEAD is searched.
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge", in_merge_with_conflicts);
            palette(&mut d, "search code at");
            d.type_text("current");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            {
                let m = &d.app.code_search.as_ref().unwrap().modal;
                eprintln!(
                    "FLOWS_B merge search: commit={} head={} query={:?} searched={:?} err={:?} hits={}",
                    m.commit,
                    head_hash(&repo),
                    m.query,
                    m.searched,
                    m.error,
                    m.hits.len()
                );
            }
            d.run_until("the search to end", search_done);
            {
                let m = &d.app.code_search.as_ref().unwrap().modal;
                eprintln!(
                    "FLOWS_B merge search done: commit={} query={:?} searched={:?} err={:?} hits={:?} op={:?}",
                    m.commit,
                    m.query,
                    m.searched,
                    m.error,
                    m.hits,
                    d.app.repo_state.as_ref().map(|r| r.operation.clone())
                );
            }
            assert_eq!(
                search_hits(&d.app),
                git_grep(&repo, &["-i", "-F"], "current")
            );
            d.key(Key::Escape, Modifiers::NONE);
            git(&repo, &["merge", "--abort"]);
            git(&repo, &["checkout", "-q", "--detach", "HEAD~1"]);
            fs::write(repo.join("scratch.txt"), "x\n").unwrap();
            d.app.refresh_state();
            d.run_until("detached", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.branch.is_none())
            });
            palette(&mut d, "search code at");
            let commit = d.app.code_search.as_ref().map(|s| s.modal.commit.clone());
            assert_eq!(commit, Some(head_hash(&repo)));
            d.type_text("base");
            let typed = d.app.code_search.as_ref().unwrap().modal.query.clone();
            set_query(&mut d, "base");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the search to end", search_done);
            assert_eq!(search_hits(&d.app), git_grep(&repo, &["-i", "-F"], "base"));
            d.key(Key::Escape, Modifiers::NONE);

            // An empty repository: the palette says why.
            let empty = area.join("empty");
            init_repo(&empty);
            fs::write(empty.join("new.txt"), "x\n").unwrap();
            let empty = canonical_path(&empty).unwrap();
            d.app.open_repository(empty.to_string_lossy().into_owned());
            d.settle();
            d.run_until("the empty repository", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            assert_eq!(
                crate::modals::PaletteCommand::SearchCode
                    .unavailable(&d.app.palette_context())
                    .is_some(),
                true
            );
            palette(&mut d, "search code at");
            assert!(d.app.code_search.is_none());
            assert_eq!(
                typed, "base",
                "what is typed in the reopened window is the query"
            );
        }
    );
}

// -------------------------------------------------------------------------------------------
// Range-Diff
// -------------------------------------------------------------------------------------------

/// `(kind sign, subject)` of each row of `git range-diff args`.
fn git_range_diff(repo: &Path, args: &[&str]) -> Vec<(String, String)> {
    let mut all = vec!["range-diff", "--no-color"];
    all.extend(args);
    git_stdout(repo, &all)
        .lines()
        .filter(|l| !l.starts_with("    ") && !l.is_empty())
        .map(|l| {
            let parts: Vec<&str> = l.split_whitespace().collect();
            (parts[2].to_string(), parts[5..].join(" "))
        })
        .collect()
}

fn app_range_diff(app: &CtrlGitApp) -> Vec<(String, String)> {
    use ctrlgit_core::ops::RangeDiffKind::*;
    match app
        .range_diff
        .as_ref()
        .and_then(|r| r.window.pairs.as_ref())
    {
        Some(Ok(pairs)) => pairs
            .iter()
            .map(|p| {
                let sign = match p.kind {
                    Same => "=",
                    Changed => "!",
                    Removed => "<",
                    Added => ">",
                };
                (sign.to_string(), p.subject.clone())
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn range_ready(app: &CtrlGitApp) -> bool {
    app.range_diff
        .as_ref()
        .is_some_and(|r| !r.window.reading && r.window.pairs.is_some())
}

/// main: base, second. topic (12 commits off base), then rewritten in one step on main: the
/// third changed, the last one dropped, a new one added.
fn range_repo(area: &Path) -> PathBuf {
    let repo = area.join("range");
    init_repo(&repo);
    fs::write(repo.join("a.txt"), "one\n").unwrap();
    commit_all(&repo, "base");
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    for i in 1..=12 {
        let lines: String = (0..20).map(|n| format!("t{i} line {n}\n")).collect();
        fs::write(repo.join(format!("t{i}.txt")), lines).unwrap();
        commit_all(&repo, &format!("topic {i}"));
    }
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
    commit_all(&repo, "second");
    // The rewrite, detached so that topic moves once.
    git(&repo, &["checkout", "-q", "--detach", "main"]);
    for i in 1..=11 {
        let hash = git_stdout(&repo, &["rev-parse", &format!("topic~{}", 12 - i)]);
        git(&repo, &["cherry-pick", hash.trim()]);
        if i == 3 {
            let lines: String = (0..20)
                .map(|n| if n == 10 { "t3 changed\n".to_string() } else { format!("t3 line {n}\n") })
                .collect();
            fs::write(repo.join("t3.txt"), lines).unwrap();
            git(&repo, &["commit", "-q", "-a", "--amend", "--no-edit"]);
        }
    }
    fs::write(repo.join("n.txt"), "new\n").unwrap();
    commit_all(&repo, "topic new");
    git(&repo, &["branch", "-f", "topic", "HEAD"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();
    canonical_path(&repo).unwrap()
}

#[test]
fn flows_b_range_diff_previous_version_matches_git() {
    run_isolated!("flows_b_range_diff_previous_version_matches_git", |area| {
        let repo = range_repo(area);
        let mut d = Driver::open(&repo);
        d.context_click_label("Local branch topic");
        d.click_label("\u{E0A0} Range-Diff with Previous Version…");
        d.run_until("the comparison", range_ready);
        d.settle();
        assert_window_whole(&d, "Range-Diff", "opened");
        let expected = git_range_diff(&repo, &["main", "topic@{1}", "topic"]);
        assert_eq!(app_range_diff(&d.app), expected);
        eprintln!("FLOWS_B range-diff pairs: {:?}", app_range_diff(&d.app));
        assert!(
            d.has("10 the same, 1 changed, 1 only in the old version, 1 only in the new one"),
            "{:?}",
            d.visible_labels()
        );
        // The changed one is picked first, with its interdiff.
        let window = &d.app.range_diff.as_ref().unwrap().window;
        let picked = window.selected.unwrap();
        assert_eq!(app_range_diff(&d.app)[picked].1, "topic 3");

        // Arrows go through the pairs.
        d.key(Key::ArrowDown, Modifiers::NONE);
        let after = d.app.range_diff.as_ref().unwrap().window.selected;
        assert_eq!(after, Some(picked + 1), "↓ picks the next pair");
        d.key(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(
            d.app.range_diff.as_ref().unwrap().window.selected,
            Some(picked)
        );

        // A pair only in the old version, shown in the graph.
        d.click_label("Only in the old version: topic 12");
        d.settle();
        assert_window_whole(&d, "Range-Diff", "old-only pair");
        let old12 = git_stdout(&repo, &["rev-parse", "topic@{1}"])
            .trim()
            .to_string();
        d.click_label("Show in Graph");
        d.settle();
        assert!(d.app.range_diff.is_none());
        let in_graph = d
            .app
            .repo_state
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .any(|r| r.hash == old12);
        eprintln!(
            "FLOWS_B old-only commit in the graph: {in_graph}; selected {:?}",
            d.app.selected_hashes
        );

        // A version that starts with `-`, and the two versions from where they part.
        d.app
            .open_range_diff("--output=x".into(), "topic".into(), "main".into());
        d.run_until("the refusal", range_ready);
        let refusal = d.app.range_diff.as_ref().unwrap().window.summary();
        eprintln!("FLOWS_B leading dash: {refusal}");
        assert!(refusal.contains("option"), "{refusal}");
        assert!(!repo.join("x").exists());
        d.key(Key::Escape, Modifiers::NONE);
        d.app
            .open_range_diff("topic@{1}".into(), "topic".into(), String::new());
        d.run_until("the symmetric comparison", range_ready);
        assert_eq!(
            app_range_diff(&d.app),
            git_range_diff(&repo, &["topic@{1}...topic"])
        );

        // Small windows.
        for size in [vec2(320.0, 600.0), vec2(800.0, 420.0)] {
            d.viewport = size;
            d.settle_until_still();
            assert_window_whole(&d, "Range-Diff", &format!("{size:?}"));
            eprintln!(
                "FLOWS_B range-diff {size:?} problems: {:?}",
                d.layout_problems()
            );
        }
        d.viewport = VIEWPORT;
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.range_diff.is_none());
    });
}

#[test]
fn flows_b_range_diff_a_bad_revision_keeps_the_fields_in_view() {
    run_isolated!(
        "flows_b_range_diff_a_bad_revision_keeps_the_fields_in_view",
        |area| {
            let repo = range_repo(area);
            let mut d = Driver::open(&repo);
            d.context_click_label("Local branch topic");
            d.click_label("\u{E0A0} Range-Diff with Previous Version…");
            d.run_until("the comparison", range_ready);
            d.settle_until_still();
            let (before, _) = d.window("Range-Diff").unwrap();
            // A typo in the old version, then Enter in its field.
            d.click_label("Old version");
            d.key(Key::A, Modifiers::CTRL);
            d.type_text("topci@{1}");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("git's answer", |app| {
                range_ready(app)
                    && matches!(app.range_diff.as_ref().unwrap().window.pairs, Some(Err(_)))
            });
            d.settle_until_still();
            let (after, _) = d.window("Range-Diff").unwrap();
            eprintln!("FLOWS_B range-diff window before {before:?} after {after:?}");
            assert!(
                d.has("Old version") && d.has("Compare"),
                "the fields to correct the typo are out of view: window {after:?} (was {before:?})"
            );
        }
    );
}

#[test]
fn flows_b_range_diff_with_upstream_matches_git() {
    run_isolated!("flows_b_range_diff_with_upstream_matches_git", |area| {
        let (origin, me) = origin_and_clone(area, "me");
        let _ = origin;
        git(&me, &["checkout", "-q", "-b", "feature"]);
        for i in 1..=3 {
            fs::write(me.join(format!("f{i}.txt")), format!("f{i}\n")).unwrap();
            commit_all(&me, &format!("feature {i}"));
        }
        git(&me, &["push", "-q", "-u", "origin", "feature"]);
        // Rewritten locally: the second one reworded.
        git(&me, &["checkout", "-q", "--detach", "HEAD~1"]);
        git(
            &me,
            &["commit", "-q", "--amend", "-m", "feature 2, reworded"],
        );
        git(&me, &["cherry-pick", "feature"]);
        git(&me, &["branch", "-f", "feature", "HEAD"]);
        git(&me, &["checkout", "-q", "feature"]);
        fs::write(me.join("scratch.txt"), "untracked\n").unwrap();
        let mut d = Driver::open(&me);
        d.context_click_label("Local branch feature");
        d.click_label("\u{E0A0} Range-Diff with 'origin/feature'…");
        d.run_until("the comparison", range_ready);
        d.settle();
        assert_window_whole(&d, "Range-Diff", "upstream");
        let window = &d.app.range_diff.as_ref().unwrap().window;
        let (old, new, base) = (window.old.clone(), window.new.clone(), window.base.clone());
        eprintln!("FLOWS_B upstream range-diff: {old} {new} since {base:?}");
        let mut args = vec![];
        if !base.is_empty() {
            args.push(base.as_str());
            args.push(old.as_str());
            args.push(new.as_str());
        }
        let symmetric = format!("{old}...{new}");
        if base.is_empty() {
            args.push(&symmetric);
        }
        assert_eq!(app_range_diff(&d.app), git_range_diff(&me, &args));
        assert_eq!(
            app_range_diff(&d.app),
            vec![
                ("=".to_string(), "feature 1".to_string()),
                ("!".to_string(), "feature 2".to_string()),
                ("=".to_string(), "feature 3".to_string()),
            ]
        );
    });
}

// -------------------------------------------------------------------------------------------
// Line History
// -------------------------------------------------------------------------------------------

#[test]
fn flows_b_line_history_follows_a_rename_and_matches_git() {
    run_isolated!(
        "flows_b_line_history_follows_a_rename_and_matches_git",
        |area| {
            use crate::inspector::code_view::{TextPos, TextSelection};
            let repo = area.join("lines");
            init_repo(&repo);
            fs::create_dir_all(repo.join("src")).unwrap();
            let body = |three: &str, one: &str| {
                format!(
                    "{one}\nfn two() {{}}\n{three}\nfn four() {{}}\nfn five() {{}}\nfn six() {{}}\nfn seven() {{}}\nfn eight() {{}}\n"
                )
            };
            fs::write(
                repo.join("src/old.rs"),
                body("fn three() {}", "fn one() {}"),
            )
            .unwrap();
            commit_all(&repo, "c1 create");
            fs::write(
                repo.join("src/old.rs"),
                body("fn three() { 3 }", "fn one() {}"),
            )
            .unwrap();
            commit_all(&repo, "c2 three");
            git(&repo, &["mv", "src/old.rs", "src/café.rs"]);
            commit_all(&repo, "c3 rename");
            fs::write(
                repo.join("src/café.rs"),
                body("fn three() { 33 }", "fn one() {}"),
            )
            .unwrap();
            commit_all(&repo, "c4 three again");
            fs::write(
                repo.join("src/café.rs"),
                body("fn three() { 33 }", "fn one() { 1 }"),
            )
            .unwrap();
            commit_all(&repo, "c5 one");
            fs::write(repo.join("bin.dat"), b"\0\x01\x02bin").unwrap();
            commit_all(&repo, "c6 binary");
            fs::write(repo.join("scratch.txt"), "x\n").unwrap();
            let repo = canonical_path(&repo).unwrap();
            let c5 = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let expected: Vec<String> = git_stdout(
                &repo,
                &["log", "-L3,3:src/café.rs", "--format=%s", "-s", "HEAD"],
            )
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
            assert_eq!(expected, ["c4 three again", "c2 three", "c1 create"]);

            let mut d = Driver::open_with(&repo, |app| app.config.files_tree_view = false);
            open_diff_in_commit(&mut d, &c5, "src/café.rs");
            d.click_label("File History");
            d.click_label("Show the File as Committed");
            d.run_until("the committed file", |app| app.diff_file_mode);
            d.settle();
            d.app.diff_file_view.selection = Some(TextSelection {
                side: 0,
                anchor: TextPos::new(2, 0),
                caret: TextPos::new(2, 5),
            });
            d.settle();
            palette(&mut d, "history of selected lines");
            d.run_until("the history of line 3", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.lines == Some((3, 3))
                        && !h.loading
                        && h.diff.as_ref().is_some_and(|(_, d)| d.is_ok())
                })
            });
            d.settle();
            assert_eq!(history_subjects(&d.app), expected);
            assert!(d.has("3 commits of line 3"), "{:?}", d.visible_labels());

            // Down to the oldest, across the rename: its diff is of src/old.rs.
            for _ in 0..2 {
                d.key(Key::ArrowDown, Modifiers::NONE);
            }
            d.run_until("the oldest commit's diff", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.selected == 2 && h.diff.as_ref().is_some_and(|(_, d)| d.is_ok())
                })
            });
            let h = d.app.file_history.as_ref().unwrap();
            let diff = h.diff.as_ref().unwrap().1.as_deref().unwrap().to_string();
            eprintln!("FLOWS_B oldest line diff:\n{diff}");
            assert!(diff.contains("old.rs"), "the name it had: {diff}");
            assert!(diff.contains("+fn three() {}"), "{diff}");
            assert!(!diff.contains("fn five"), "only line 3: {diff}");
            d.settle();
            eprintln!("FLOWS_B line history layout: {:?}", d.layout_problems());

            // Back up and Esc: the file's diff again.
            d.key(Key::ArrowUp, Modifiers::NONE);
            d.run_until("the second", |app| {
                app.file_history.as_ref().is_some_and(|h| h.selected == 1)
            });

            // A binary file has no lines to pick.
            let c6 = head_hash(&repo);
            open_diff_in_commit(&mut d, &c6, "bin.dat");
            d.settle();
            let why = d.app.line_history_target().err();
            eprintln!("FLOWS_B binary: {why:?}");
            assert!(why.is_some());

            // Small window.
            open_diff_in_commit(&mut d, &c5, "src/café.rs");
            d.click_label("File History");
            d.click_label("Show the File as Committed");
            d.run_until("the committed file", |app| app.diff_file_mode);
            d.app.diff_file_view.selection = Some(TextSelection {
                side: 0,
                anchor: TextPos::new(0, 0),
                caret: TextPos::new(2, 5),
            });
            d.settle();
            d.app.show_selected_lines_history();
            d.run_until("the history of lines 1-3", |app| {
                app.file_history
                    .as_ref()
                    .is_some_and(|h| h.lines == Some((1, 3)) && !h.loading)
            });
            let expected13: Vec<String> = git_stdout(
                &repo,
                &["log", "-L1,3:src/café.rs", "--format=%s", "-s", &c5],
            )
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
            assert_eq!(history_subjects(&d.app), expected13);
            d.viewport = vec2(320.0, 600.0);
            d.settle_until_still();
            eprintln!(
                "FLOWS_B line history 320 problems: {:?}",
                d.layout_problems()
            );
        }
    );
}

// -------------------------------------------------------------------------------------------
// Conflict preview
// -------------------------------------------------------------------------------------------

/// main: base, m1 (m1.txt), m2 (conflict.txt), m3 (m3.txt); feat: f1 (conflict.txt), f2.
fn preview_repo(area: &Path) -> PathBuf {
    let repo = area.join("preview");
    init_repo(&repo);
    fs::write(repo.join("conflict.txt"), "a\nb\nc\n").unwrap();
    fs::write(repo.join("other conflict é.txt"), "a\n").unwrap();
    commit_all(&repo, "base");
    git(&repo, &["checkout", "-q", "-b", "feat"]);
    fs::write(repo.join("conflict.txt"), "a\nFEAT\nc\n").unwrap();
    fs::write(repo.join("other conflict é.txt"), "feat\n").unwrap();
    commit_all(&repo, "f1");
    fs::write(repo.join("f2.txt"), "f2\n").unwrap();
    commit_all(&repo, "f2");
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("m1.txt"), "m1\n").unwrap();
    commit_all(&repo, "m1");
    fs::write(repo.join("conflict.txt"), "a\nMAIN\nc\n").unwrap();
    commit_all(&repo, "m2");
    fs::write(repo.join("other conflict é.txt"), "main\n").unwrap();
    commit_all(&repo, "m3");
    fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();
    canonical_path(&repo).unwrap()
}

fn open_preview(d: &mut Driver, branch: &str) {
    d.context_click_label(&format!("Local branch {branch}"));
    d.click_label(crate::branch_menu::PREVIEW_CONFLICTS);
    d.run_until("the preview", |app| {
        matches!(app.prompt_modal, Some(PromptModal::ConflictPreview(_)))
    });
    d.settle();
}

#[test]
fn flows_b_conflict_preview_matches_what_git_does() {
    run_isolated!("flows_b_conflict_preview_matches_what_git_does", |area| {
        let repo = preview_repo(area);
        // What git does: merge-tree's list, and where a real rebase stops (in a clone).
        let merge_tree = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args([
                "merge-tree",
                "--write-tree",
                "--name-only",
                "--no-messages",
                "-z",
                "HEAD",
                "feat",
            ])
            .output()
            .unwrap();
        let listed: Vec<String> = String::from_utf8_lossy(&merge_tree.stdout)
            .split('\0')
            .skip(1)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect();
        let clone = area.join("clone");
        git(
            area,
            &[
                "clone",
                "-q",
                repo.to_str().unwrap(),
                clone.to_str().unwrap(),
            ],
        );
        git(&clone, &["config", "user.name", "x"]);
        git(&clone, &["config", "user.email", "x@example.invalid"]);
        let stopped = !git_output_ok(&clone, &["rebase", "origin/feat"]);
        let msgnum = fs::read_to_string(clone.join(".git/rebase-merge/msgnum")).unwrap_or_default();
        eprintln!("FLOWS_B real rebase stopped={stopped} at {msgnum:?}; merge-tree {listed:?}");

        let mut d = Driver::open(&repo);
        open_preview(&mut d, "feat");
        let Some(PromptModal::ConflictPreview(form)) = d.app.prompt_modal.as_ref() else {
            unreachable!()
        };
        let merge = form.merge.clone().unwrap();
        let rebase = form.rebase.clone().unwrap();
        assert_eq!(merge.conflicts, listed);
        let stop = rebase.stop.clone().expect("the rebase stops");
        assert_eq!(
            stop.index.to_string(),
            msgnum.trim(),
            "where git's rebase stops"
        );
        assert_eq!(rebase.commits, 3);
        assert_window_whole(&d, "Conflict Preview", "opened");
        for size in [vec2(320.0, 600.0), vec2(700.0, 420.0)] {
            d.viewport = size;
            d.settle_until_still();
            assert_window_whole(&d, "Conflict Preview", &format!("{size:?}"));
            eprintln!(
                "FLOWS_B preview {size:?} problems: {:?}",
                d.layout_problems()
            );
        }
        d.viewport = VIEWPORT;
        d.settle_until_still();
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.prompt_modal.is_none());
        assert!(!has_unmerged_files(&repo));

        // Detached HEAD.
        git(&repo, &["checkout", "-q", "--detach", "HEAD~1"]);
        d.app.refresh_state();
        d.run_until("detached", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.branch.is_none())
        });
        d.settle();
        d.context_click_label("Local branch feat");
        let offered = d.has(crate::branch_menu::PREVIEW_CONFLICTS);
        eprintln!("FLOWS_B detached: preview offered={offered}");
        if offered {
            d.click_label(crate::branch_menu::PREVIEW_CONFLICTS);
            d.settle();
            eprintln!("FLOWS_B detached status: {}", status_text(&d.app));
            assert!(d.app.prompt_modal.is_none() || !status_text(&d.app).is_empty());
        } else {
            d.key(Key::Escape, Modifiers::NONE);
        }
    });
}

#[test]
fn flows_b_conflict_preview_during_a_merge() {
    run_isolated!("flows_b_conflict_preview_during_a_merge", |area| {
        let repo = merge_conflict_repo(area);
        git(&repo, &["branch", "other", "HEAD~1"]);
        let mut d = Driver::open(&repo);
        d.run_until("the merge", in_merge_with_conflicts);
        // The branches list is behind the conflict view: the branch menu's action directly.
        d.app.open_conflict_preview("other".to_string());
        d.settle_until_still();
        let opened = matches!(d.app.prompt_modal, Some(PromptModal::ConflictPreview(_)));
        eprintln!(
            "FLOWS_B merge in progress: opened={opened} status={:?}",
            status_text(&d.app)
        );
        if opened {
            let labels = d.visible_labels();
            eprintln!("FLOWS_B merge in progress labels: {labels:?}");
            let before = last_git_command_id();
            d.click_label("Merge 'other'");
            d.settle_until_still();
            d.run_until("the merge job", |app| !app.is_refreshing);
            d.settle_until_still();
            eprintln!(
                "FLOWS_B merge in progress ran: {:?}",
                git_commands_since(&repo, before)
                    .into_iter()
                    .filter(|c| c.contains("merge"))
                    .collect::<Vec<_>>()
            );
            let message = status_text(&d.app);
            assert!(
                !message.starts_with("Stopped on"),
                "Merge 'other' did not run (a merge is in progress), yet the status reads: {message}"
            );
            eprintln!(
                "FLOWS_B merge in progress after Merge: modal={:?} status={:?}",
                d.app.prompt_modal.is_some(),
                status_text(&d.app)
            );
            assert!(
                in_merge_with_conflicts(&d.app),
                "the merge in progress is kept"
            );
        }
    });
}

// -------------------------------------------------------------------------------------------
// First-parent graph
// -------------------------------------------------------------------------------------------

#[test]
fn flows_b_first_parent_graph_matches_git_log() {
    run_isolated!("flows_b_first_parent_graph_matches_git_log", |area| {
        let repo = area.join("fp");
        init_repo(&repo);
        fs::write(repo.join("a.txt"), "a\n").unwrap();
        commit_all(&repo, "base");
        for (branch, n) in [("one", 2), ("two", 3)] {
            git(&repo, &["checkout", "-q", "-b", branch, "main"]);
            for i in 0..n {
                fs::write(repo.join(format!("{branch}{i}.txt")), "x\n").unwrap();
                commit_all(&repo, &format!("{branch} {i}"));
            }
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join(format!("main-{branch}.txt")), "m\n").unwrap();
            commit_all(&repo, &format!("main before {branch}"));
            git(
                &repo,
                &[
                    "merge",
                    "-q",
                    "--no-ff",
                    "-m",
                    &format!("merge {branch}"),
                    branch,
                ],
            );
        }
        // A branch merged main into itself: its first parents are its own.
        git(&repo, &["checkout", "-q", "-b", "side", "main~2"]);
        fs::write(repo.join("side.txt"), "s\n").unwrap();
        commit_all(&repo, "side 0");
        git(
            &repo,
            &[
                "merge",
                "-q",
                "--no-ff",
                "-m",
                "merge main into side",
                "main",
            ],
        );
        git(&repo, &["checkout", "-q", "main"]);
        git(&repo, &["tag", "v1", "one"]);
        fs::write(repo.join("a.txt"), "stashed\n").unwrap();
        git(&repo, &["stash", "-q"]);
        fs::write(repo.join("scratch.txt"), "x\n").unwrap();
        let repo = canonical_path(&repo).unwrap();
        let expected: Vec<String> = git_stdout(
            &repo,
            &[
                "log",
                "--first-parent",
                "--format=%H",
                "--branches",
                "--remotes",
                "--tags",
                "HEAD",
            ],
        )
        .lines()
        .map(str::to_string)
        .collect();

        let mut d = Driver::open(&repo);
        d.click_label("View");
        d.click_label("First-Parent History");
        d.run_until("the first-parent history", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.first_parent)
        });
        d.settle_until_still();
        let mut shown: Vec<String> = graph_hashes(&d.app);
        let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
            .trim()
            .to_string();
        shown.retain(|h| *h != stash);
        let mut sorted_expected = expected.clone();
        sorted_expected.sort();
        let mut sorted_shown = shown.clone();
        sorted_shown.sort();
        assert_eq!(
            sorted_shown, sorted_expected,
            "the same commits as git log --first-parent"
        );
        assert!(d.has("First-parent history:"));

        // The bar's close button: the whole history.
        d.click_label("Show the whole history");
        d.run_until("the whole history", |app| {
            app.repo_state.as_ref().is_some_and(|r| !r.first_parent)
        });
        assert!(!d.has("First-parent history:"));
        d.viewport = vec2(320.0, 600.0);
        d.click_label("View");
        d.settle();
        let has = d.has("First-Parent History");
        eprintln!("FLOWS_B view menu at 320: first-parent entry visible={has}");
    });
}
