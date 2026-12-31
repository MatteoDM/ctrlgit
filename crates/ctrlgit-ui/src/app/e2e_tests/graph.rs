//! The commit graph and the history: selection, scrolling, search, reflog.

use super::*;

/// A repository without commits and without changes shows why its graph is empty, not column
/// headers over nothing.
#[test]
fn e2e_an_empty_graph_says_why() {
    run_isolated!("e2e_an_empty_graph_says_why", |area| {
        let repo = area.join("new");
        fs::create_dir_all(&repo).expect("create the repository folder");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        // A change to open it on (the driver waits for one), then none.
        fs::write(repo.join("notes.txt"), "draft\n").expect("write notes.txt");
        let repo = canonical_path(&repo).expect("canonical repository");
        let mut d = Driver::open(&repo);
        assert!(!d.has("No commits to show"), "the change has its row");

        fs::remove_file(repo.join("notes.txt")).expect("remove notes.txt");
        d.app.refresh_state();
        d.run_until("a repository with nothing to list", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.changes == 0 && r.rows.is_empty())
        });
        d.settle();
        assert!(d.has("No commits to show"), "{:?}", d.visible_labels());
        assert_eq!(d.layout_problems(), Vec::<String>::new());
    });
}

#[test]
fn e2e_shift_click_starts_from_the_commit_clicked_after_new_commits_arrive() {
    run_isolated!(
        "e2e_shift_click_starts_from_the_commit_clicked_after_new_commits_arrive",
        |area| {
            // The range started from a row number: a commit added on top moved it to another
            // commit (docs/reviews/CODE_REVIEW_2026-11.md, 5.6).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let base = d.target("base").expect("the root commit");
            d.click(base);
            fs::write(repo.join("late.txt"), "late\n").expect("write late.txt");
            git(&repo, &["add", "late.txt"]);
            git(&repo, &["commit", "-qm", "late commit"]);
            d.app.refresh_state();
            d.run_until("the new commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.subject == "late commit"))
            });
            d.settle_until_still();
            let second = d.target("second").expect("the second commit");
            d.shift_click(second);
            let picked: HashSet<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .filter(|row| d.app.selected_hashes.contains(&row.hash))
                .map(|row| row.subject.clone())
                .collect();
            assert_eq!(
                picked,
                ["second", "base"].iter().map(|s| s.to_string()).collect()
            );
        },
    );
}

#[test]
fn e2e_shift_click_selects_the_history_and_ctrl_click_compares_any_two_commits() {
    run_isolated!(
        "e2e_shift_click_selects_the_history_and_ctrl_click_compares_any_two_commits",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "-b", "feature", "HEAD~1"]);
            fs::write(repo.join("f.txt"), "feature\n").expect("write f.txt");
            git(&repo, &["add", "f.txt"]);
            git(&repo, &["commit", "-qm", "feature one"]);
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "feature two"],
            );
            git(&repo, &["checkout", "-q", "main"]);
            let mut d = Driver::open(&repo);
            d.run_until("the history", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.rows
                        .iter()
                        .filter(|row| row.hash != "WORKTREE")
                        .count()
                        == 4
                })
            });
            let rows: Vec<(String, String, Vec<String>)> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .filter(|row| row.hash != "WORKTREE")
                .map(|row| (row.subject.clone(), row.hash.clone(), row.parents.clone()))
                .collect();
            let hash = |subject: &str| rows.iter().find(|r| r.0 == subject).unwrap().1.clone();
            // The newest commit and the root, with the other branch's commits drawn somewhere
            // in between: only the newest one's history is selected.
            let top = rows[0].0.clone();
            let history: HashSet<String> = if top == "feature two" {
                ["feature two", "feature one", "base"]
                    .iter()
                    .map(|s| hash(s))
                    .collect()
            } else {
                ["second", "base"].iter().map(|s| hash(s)).collect()
            };
            let top_pos = d.target(&top).expect("the newest commit");
            d.click(top_pos);
            let base_pos = d.target("base").expect("the root commit");
            d.shift_click(base_pos);
            assert_eq!(d.app.selected_hashes, history);
            d.run_until("the files of the range", |app| {
                app.multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| !md.loading)
            });
            assert_eq!(
                d.app.multi_commit_detail.as_ref().unwrap().pair,
                history.len() == 2
            );

            // Ctrl+click compares the first commit with any other, on whatever branch.
            let second_pos = d.target("second").expect("the main commit");
            d.click(second_pos);
            let feature_pos = d.target("feature one").expect("the feature commit");
            d.ctrl_click(feature_pos);
            assert_eq!(
                d.app.selected_hashes,
                [hash("second"), hash("feature one")].into_iter().collect()
            );
            d.run_until("the files of the comparison", |app| {
                app.multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| !md.loading)
            });
            let md = d.app.multi_commit_detail.as_ref().unwrap();
            assert!(md.pair);
            let older = rows.iter().position(|r| r.0 == "second").unwrap()
                > rows.iter().position(|r| r.0 == "feature one").unwrap();
            let (from, to) = if older {
                (hash("second"), hash("feature one"))
            } else {
                (hash("feature one"), hash("second"))
            };
            assert_eq!(
                (md.base.clone(), md.target.clone()),
                (from, to),
                "from the older to the newer"
            );
            let mut paths: Vec<&str> = md.files.iter().map(|f| f.path.as_str()).collect();
            paths.sort_unstable();
            // `git diff second "feature one"`: the feature adds f.txt and lacks second's changes.
            assert_eq!(paths, ["a.txt", "dir/c.txt", "f.txt"]);
        },
    );
}

#[test]
fn e2e_graph_selects_a_commit_row() {
    run_isolated!("e2e_graph_selects_a_commit_row", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();

        d.click_label("second");
        d.run_until("the commit detail to load", |app| {
            app.commit_detail
                .as_ref()
                .is_some_and(|detail| detail.hash == head)
        });
        assert!(d.app.selected_hashes.contains(&head));
    });
}

#[test]
fn e2e_incremental_refresh_picks_up_external_edits_and_commits() {
    run_isolated!(
        "e2e_incremental_refresh_picks_up_external_edits_and_commits",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the initial refresh to finish", |app| !app.is_refreshing);
            let rows_before = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .len();
            assert!(d.app.refresh_cursor.is_some());

            fs::write(repo.join("a.txt"), "edited outside CtrlGit\n").expect("edit a.txt");
            d.app.refresh_incremental();
            d.run_until("the external edit to be listed", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 2)
            });
            assert_eq!(
                d.app
                    .repo_state
                    .as_ref()
                    .expect("repository state")
                    .rows
                    .len(),
                rows_before,
                "a working-tree refresh keeps the history"
            );

            d.run_until("the edit refresh to finish", |app| !app.is_refreshing);
            git(&repo, &["commit", "-qam", "committed outside CtrlGit"]);
            d.app.refresh_incremental();
            d.run_until("the external commit to appear in the graph", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.len() == rows_before + 1 && r.changes == 0)
            });
            assert!(
                d.app.auto_fetch_running.is_none(),
                "a repository without remotes is never fetched"
            );
        },
    );
}

#[test]
fn e2e_returning_to_a_repository_shows_it_at_once_and_picks_up_new_commits() {
    run_isolated!(
        "e2e_returning_to_a_repository_shows_it_at_once_and_picks_up_new_commits",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("o.txt"), "other\n").expect("write o.txt");
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "other base"]);
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            d.run_until("the first repository to load", |app| !app.is_refreshing);
            let rows_before = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .len();

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository to load", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
            });

            git(
                &repo,
                &["commit", "-qam", "committed while away", "--allow-empty"],
            );
            d.app.open_repository(repo.to_string_lossy().into_owned());
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.len() == rows_before),
                "the cached graph is shown without waiting for git"
            );
            d.run_until("the revalidation to show the new commit", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.rows.len() == rows_before + 1 && r.rows[0].subject == "committed while away"
                })
            });
        },
    );
}

#[test]
fn e2e_graph_is_drawn_after_reopening_a_repository() {
    run_isolated!("e2e_graph_is_drawn_after_reopening_a_repository", |area| {
        let repo = fixture_repo(area);
        let other = area.join("other");
        fs::create_dir_all(&other).expect("create second repository");
        git(&other, &["init", "-q", "-b", "main"]);
        git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
        fs::write(other.join("x.txt"), "x\n").expect("write x.txt");
        git(&other, &["add", "-A"]);
        git(&other, &["commit", "-qm", "other"]);
        fs::write(other.join("x.txt"), "x changed\n").expect("edit x.txt");

        let mut d = Driver::open(&repo);
        let repo_root = d.app.repo_root.clone();
        let graph_drawn = |app: &CtrlGitApp| {
            app.repo_state.as_ref().is_some_and(|state| {
                state.root == app.repo_root
                    && !app.is_refreshing
                    && app.graph_state.layouts.len() == state.rows.len() + 1
            })
        };
        d.run_until("the graph of the first repository", graph_drawn);

        // Opening the repository that is already shown.
        d.app.open_repository(repo_root.clone());
        d.run_until("the graph after reopening the same repository", graph_drawn);

        // Leaving for another repository and returning before it was ever drawn.
        d.app.open_repository(other.to_string_lossy().to_string());
        d.app.open_repository(repo_root);
        d.run_until(
            "the graph after returning to a cached repository",
            graph_drawn,
        );
    });
}

#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_refresh__e2e_a_still_history_keeps_its_lines_and_f5_lays_them_out_again() {
    run_isolated!(
        "repo_refresh__e2e_a_still_history_keeps_its_lines_and_f5_lays_them_out_again",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            let mut d = Driver::open(&repo);
            d.settle();
            assert_eq!(d.app.graph_state.max_lanes, 2);

            // The refresh an action ends with finds the history where it was: the very rows, and
            // the lines made of them.
            d.app.graph_state.max_lanes = 99;
            d.app.refresh_state();
            d.run_until("the refresh", solo_loaded);
            d.settle();
            assert_eq!(d.app.graph_state.max_lanes, 99, "not laid out again");

            // A reload can bring rows that start at the same commit, with the same count and HEAD
            // (solo mode on the newest branch of a history longer than the commit limit): what
            // the graph shows must come from the new rows, never from the old layout.
            d.key(Key::F5, Modifiers::NONE);
            d.run_until("the reload", solo_loaded);
            d.settle();
            assert_eq!(d.app.graph_state.max_lanes, 2);
            assert_eq!(
                d.app.graph_state.lane_scroll_bar,
                Rect::NOTHING,
                "two lanes fit: no sideways scroll bar"
            );
        },
    );
}

/// The first frame is laid out for the window there is: egui took it for one some 9,000 points tall
/// when the zoom was set as a change (`theme::start_at_zoom`), and rows read by then were all in
/// view, their end too, so the graph asked for a page nobody had scrolled to (macOS on CI, 0.36).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_load_more__rows_read_before_the_first_frame_ask_for_no_page() {
    run_isolated!(
        "graph_load_more__rows_read_before_the_first_frame_ask_for_no_page",
        |area| {
            let repo = long_history_repo(area);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..test_config()
            };
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut app = CtrlGitApp::started(&ctx, Some(repo.clone()), config);
            only_refreshes_asked_for(&mut app);
            assert!(app.is_refreshing, "the opening read has not begun");
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while app.refresh_rx.is_empty() {
                assert!(std::time::Instant::now() < deadline, "never read");
                std::thread::sleep(Duration::from_millis(5));
            }
            let mut d = Driver::around(ctx, app);
            d.step(Vec::new());
            assert_eq!(d.ctx.content_rect().size(), VIEWPORT, "the first frame");
            let rows = |d: &Driver| d.app.repo_state.as_ref().map(|repo| repo.rows.len());
            assert_eq!(rows(&d), Some(50), "shown on the first frame");
            d.settle();
            assert_eq!(
                (rows(&d), d.app.commit_limit),
                (Some(50), 50),
                "a page asked for:\n{}",
                crate::test_trace::notes("graph")
            );
        }
    );
}

#[test]
fn e2e_scrolling_to_the_end_of_the_graph_appends_pages_without_reading_the_history_again() {
    run_isolated!(
        "e2e_scrolling_to_the_end_of_the_graph_appends_pages_without_reading_the_history_again",
        |area| {
            let repo = long_history_repo(area);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            // Compared with the read that opened it: taken after the first `settle`, a history
            // read again whole during that settle would go unseen.
            let (mut d, refreshes, opened_rows) =
                Driver::open_with_config_and_its_rows(&repo, config);
            d.settle();
            // The opening read brings the 50 commits asked for. The graph may already have asked
            // for the next page and appended it here (the suite once found 550 rows on a loaded
            // machine, probably from what the test above has): appended, as the scrolling below
            // appends, never read again whole nor read with a larger limit.
            let rows = d.app.repo_state.as_ref().unwrap().rows.len();
            let appended = u64::from(rows != 50);
            let scroll = (
                d.app.graph_state.current_scroll_y,
                d.app.graph_state.pending_top.clone(),
                d.app.graph_state.scroll_to_hash.clone(),
            );
            assert!(
                rows == 50 || rows == 50 + crate::app::MORE_COMMITS_PAGE,
                "{rows} rows: the 50 read, or a page appended to them; scroll {scroll:?}"
            );
            assert_eq!(
                d.app.refresh_epoch, refreshes,
                "the opening read only, the history not read again; scroll {scroll:?}"
            );
            assert_eq!(
                (d.app.graph_rows_epoch, d.app.commit_limit),
                (opened_rows + appended, rows),
                "the 50 read, then {appended} page appended; scroll {scroll:?}"
            );

            d.step(vec![Event::PointerMoved(pos2(
                VIEWPORT.x / 2.0,
                VIEWPORT.y / 2.0,
            ))]);
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while d.app.repo_state.as_ref().is_some_and(|r| r.has_more) {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the end of the history was not reached"
                );
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -100_000.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                std::thread::sleep(Duration::from_millis(5));
            }
            d.settle();
            assert_eq!(
                d.app.refresh_epoch, refreshes,
                "the pages were appended, not read again whole"
            );

            let state = d.app.repo_state.as_ref().unwrap();
            let full = ctrlgit_core::repo::assemble_repo_state(
                &d.app.repo_root,
                10_000,
                None,
                None,
                &CtrlGitConfig::default(),
            )
            .expect("read the whole history");
            let hashes = |rows: &[std::sync::Arc<Row>]| {
                rows.iter().map(|r| r.hash.clone()).collect::<Vec<_>>()
            };
            assert_eq!(hashes(&state.rows), hashes(&full.rows));
            assert_eq!(
                state.rows.len(),
                704,
                "the fixture's 2, the side branch's, 700 and the merge"
            );
            assert_eq!(
                d.app.commit_limit, 1050,
                "a full read later keeps every row shown"
            );

            let stashes = state.stashes.iter().map(|s| s.hash.clone()).collect();
            let laid_out = crate::graph::lanes::compute_graph_lanes(
                &state.rows,
                state.head.as_deref(),
                state.changes > 0,
                &stashes,
            );
            assert_eq!(
                d.app.graph_state.layouts.to_vec(),
                laid_out,
                "the lanes continue across the pages"
            );
            // Each page was laid out by the thread that read it, not here.
            assert_eq!(d.app.graph_state.pages_laid_out_here, 0);
            assert_eq!(d.app.graph_state.full_layouts_here, 0);
            assert!(d.app.graph_state.page_ahead.is_none());
            assert_eq!(
                d.app.graph_state.max_lanes,
                crate::graph::lanes::max_lane_count(&laid_out)
            );
            assert_eq!(d.app.graph_state.max_lanes, 2);
            assert_eq!(d.app.graph_state.hash_to_idx.len(), 704);
            assert_eq!(d.app.graph_state.hash_to_idx[&state.rows[703].hash], 703);
        },
    );
}

#[test]
fn e2e_selecting_a_commit_past_the_loaded_rows_loads_the_pages_up_to_it() {
    run_isolated!(
        "e2e_selecting_a_commit_past_the_loaded_rows_loads_the_pages_up_to_it",
        |area| {
            let repo = long_history_repo(area);
            let fork = git_stdout(&repo, &["rev-parse", "main~701"])
                .trim()
                .to_string();
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            d.only_refreshes_asked_for();
            let refreshes = d.app.refresh_epoch;
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .unwrap()
                    .rows
                    .iter()
                    .all(|r| r.hash != fork)
            );

            d.app.select_commit(fork.clone());
            d.run_until("the commit's page", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.hash == fork))
            });
            d.settle();
            assert_eq!(
                d.app.refresh_epoch, refreshes,
                "the rows up to it were appended"
            );
            assert!(d.app.selected_hashes.contains(&fork));
            let state = d.app.repo_state.as_ref().unwrap();
            let full = ctrlgit_core::repo::assemble_repo_state(
                &d.app.repo_root,
                d.app.commit_limit,
                None,
                None,
                &CtrlGitConfig::default(),
            )
            .expect("read the history up to the commit limit");
            let hashes = |rows: &[std::sync::Arc<Row>]| {
                rows.iter().map(|r| r.hash.clone()).collect::<Vec<_>>()
            };
            assert_eq!(hashes(&state.rows), hashes(&full.rows));
            assert_eq!(state.has_more, full.has_more);
        },
    );
}

#[test]
fn e2e_commit_details_show_people_dates_refs_and_parents() {
    run_isolated!(
        "e2e_commit_details_show_people_dates_refs_and_parents",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.click_label("second");
            d.run_until("the commit details", |app| app.commit_detail.is_some());
            d.settle();

            let labels = d.visible_labels();
            let has =
                |predicate: &dyn Fn(&str) -> bool| labels.iter().any(|label| predicate(label));
            assert!(has(&|l| l == "CtrlGit UI E2E"), "author name: {labels:?}");
            assert!(has(&|l| l == "ui-e2e@example.invalid"), "author email");
            let year = chrono::Local::now().format("%Y").to_string();
            assert!(
                has(&|l| l.starts_with("Authored ")
                    && l.contains(&year)
                    && l.contains(':')
                    && l.ends_with("just now")),
                "authored date, time and age: {labels:?}"
            );
            assert!(!has(&|l| l.contains('\0')), "no stray NUL from git show -z");
            assert_eq!(
                labels.iter().filter(|l| l.as_str() == "second").count(),
                2,
                "subject shown once in the details (and once in the graph): {labels:?}"
            );
            assert!(
                has(&|l| l == "On") && has(&|l| l == "main"),
                "the branch on the commit"
            );
            assert!(has(&|l| l == "Parent"), "the parent heading");
            assert!(
                has(&|l| l == "2 modified" || l == "1 added"),
                "the change summary: {labels:?}"
            );

            d.click_label(&base[..7]);
            assert!(
                d.app.selected_hashes.contains(&base),
                "clicking the parent selects it"
            );
        },
    );
}

#[test]
fn e2e_arrow_keys_move_through_the_graph() {
    run_isolated!("e2e_arrow_keys_move_through_the_graph", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let hashes: Vec<String> = d
            .app
            .repo_state
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| r.hash.clone())
            .collect();
        assert_eq!(hashes.len(), 2, "second, then base");
        let selected = |d: &Driver| d.app.selected_hashes.iter().cloned().collect::<Vec<_>>();
        let detail_of = |d: &mut Driver, hash: &str| {
            let hash = hash.to_string();
            d.run_until("the selected commit's details", move |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == hash)
            });
        };

        d.click_label("second");
        detail_of(&mut d, &hashes[0]);
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            selected(&d),
            vec![hashes[1].clone()],
            "↓ selects the next commit"
        );
        detail_of(&mut d, &hashes[1]);
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            selected(&d),
            vec![hashes[1].clone()],
            "the last commit stays selected"
        );
        d.key(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(selected(&d), vec![hashes[0].clone()], "↑ goes back");
        d.key(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(
            selected(&d),
            vec!["WORKTREE".to_string()],
            "above the commits are the working changes"
        );
        d.key(Key::End, Modifiers::NONE);
        assert_eq!(selected(&d), vec![hashes[1].clone()]);
        d.key(Key::Home, Modifiers::NONE);
        assert_eq!(selected(&d), vec!["WORKTREE".to_string()]);

        // Keys typed into a text field don't move the selection.
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.key(Key::F, Modifiers::COMMAND);
        let before = selected(&d);
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            selected(&d),
            before,
            "arrows in the search field stay there"
        );
    });
}

#[test]
fn e2e_graph_search_follows_a_rewritten_history() {
    run_isolated!("e2e_graph_search_follows_a_rewritten_history", |area| {
        let repo = fixture_repo(area);
        // A side branch with an old commit, so the newest commit (the first row) stays "second".
        let old_commit = |message: &str| {
            let out = Command::new("git")
                .args([
                    "commit-tree",
                    "HEAD~1^{tree}",
                    "-p",
                    "HEAD~1",
                    "-m",
                    message,
                ])
                .current_dir(&repo)
                .env("GIT_AUTHOR_DATE", "2001-01-01T00:00:00Z")
                .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z")
                .output()
                .expect("run git commit-tree");
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let side = old_commit("side work");
        git(&repo, &["branch", "side", &side]);
        let mut d = Driver::open(&repo);
        d.key(Key::F, Modifiers::CTRL);
        d.type_text("side");
        d.settle();
        assert_eq!(d.app.graph_search_hits, std::slice::from_ref(&side));
        let first_row = |app: &CtrlGitApp| {
            app.repo_state
                .as_ref()
                .and_then(|r| r.rows.first())
                .map(|row| row.hash.clone())
        };
        let first = first_row(&d.app);

        // The side branch rewritten (say a force-push fetched): as many commits, the same
        // first row, but another commit where "side work" was.
        let reworded = old_commit("side work, reworded");
        git(&repo, &["branch", "-f", "side", &reworded]);
        d.app.refresh_state();
        d.run_until("the reworded commit", |app| {
            !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.hash == reworded))
        });
        d.settle();
        assert_eq!(first_row(&d.app), first);
        assert_eq!(
            d.app.graph_search_hits,
            [reworded],
            "the search runs again over the new commits"
        );
    });
}

#[test]
fn e2e_graph_search_highlights_matching_commits_and_steps_through_them() {
    run_isolated!(
        "e2e_graph_search_highlights_matching_commits_and_steps_through_them",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::F, Modifiers::CTRL);
            assert!(d.app.graph_search_open);
            d.type_text("s");
            d.settle();
            // "second" and "base" both have an s: the newest is selected first.
            assert_eq!(d.app.graph_search_hits.len(), 2);
            assert!(d.has("1 of 2"), "{:?}", d.visible_labels());
            let first = d
                .app
                .selected_hashes
                .iter()
                .next()
                .cloned()
                .expect("a selected commit");
            assert_eq!(first, d.app.graph_search_hits[0]);
            d.click_label("Next Result (Enter, Down)");
            assert!(d.has("2 of 2"), "current={:?}", d.app.graph_search_current);
            assert!(d.app.selected_hashes.contains(&d.app.graph_search_hits[1]));
            assert_eq!(
                d.app.graph_state.search_matches.as_ref().map(|m| m.len()),
                Some(2)
            );

            d.click_label("Subject, author, email or start of a hash");
            d.type_text("ec");
            d.settle();
            assert_eq!(
                d.app.graph_search_hits.len(),
                1,
                "only \"second\" has \"sec\""
            );

            // The filter button shows only the matching commits, read by git.
            d.click_label("Show only matching commits (searches the whole history)");
            assert!(d.app.graph_search_filter);
            assert!(d.app.graph_state.search_matches.is_none());
            d.run_until("the filtered graph", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.rows.iter().all(|r| r.subject != "base"))
            });
            // What it found is drawn as dots, with no line down to the parents left out.
            d.settle();
            let layouts = d.app.graph_state.layouts.to_vec();
            assert!(!layouts.is_empty());
            assert!(
                layouts
                    .iter()
                    .all(|l| l.col == 0 && l.top.is_empty() && l.bottom.is_empty()),
                "{layouts:?}"
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert!(!d.app.graph_search_open);
            d.run_until("every commit again", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.rows.iter().any(|r| r.subject == "base"))
            });
        },
    );
}

#[test]
fn e2e_the_history_opened_again_has_the_commits_made_since() {
    run_isolated!(
        "e2e_the_history_opened_again_has_the_commits_made_since",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("a.txt".into());
            d.settle();
            d.click_label("File History");
            d.run_until("the history", |app| history_subjects(app).len() == 2);
            d.click_label("File History");
            d.settle();

            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("write");
            git(&repo, &["commit", "-qam", "third"]);
            d.click_label("File History");
            d.run_until("the new commit", |app| history_subjects(app).len() == 3);
            assert_eq!(history_subjects(&d.app)[0], "third");
        },
    );
}

#[test]
fn e2e_a_commit_deep_in_the_history_is_brought_into_view() {
    run_isolated!(
        "e2e_a_commit_deep_in_the_history_is_brought_into_view",
        |area| {
            // The list draws only the rows in view: the row selected can't scroll itself there.
            let repo = fixture_repo(area);
            let mut text = String::new();
            let mut oldest = String::new();
            for number in 0..60 {
                text.push_str("line\n");
                fs::write(repo.join("long.txt"), &text).expect("write");
                git(&repo, &["add", "long.txt"]);
                git(&repo, &["commit", "-qm", &format!("step {number}")]);
                if number == 0 {
                    oldest = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
                }
            }
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &oldest, "long.txt");
            d.click_label("File History");
            d.run_until("the history", |app| history_subjects(app).len() == 60);
            d.settle();
            assert_eq!(d.app.file_history.as_ref().unwrap().selected, 59);
            assert!(
                d.has("step 0") && !d.has("step 59"),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

#[test]
fn e2e_a_closed_history_stops_reading_and_lets_go_of_its_commits() {
    run_isolated!(
        "e2e_a_closed_history_stops_reading_and_lets_go_of_its_commits",
        |area| {
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[1], "new.txt");
            d.click_label("File History");
            let cancel = d
                .app
                .file_history
                .as_ref()
                .expect("the history")
                .cancel
                .clone();
            d.run_until("the history", |app| history_subjects(app).len() == 3);
            assert!(!cancel.load(std::sync::atomic::Ordering::Relaxed));

            d.click_label("File History");
            d.settle();
            assert!(d.app.file_history.is_none(), "a closed view keeps nothing");
            assert!(
                cancel.load(std::sync::atomic::Ordering::Relaxed),
                "and git is told to stop"
            );

            // Back in the same place.
            d.click_label("File History");
            d.run_until("the history again", |app| {
                history_subjects(app).len() == 3
                    && app.file_history.as_ref().is_some_and(|h| h.selected == 1)
            });
        },
    );
}

#[test]
fn e2e_opening_a_history_starts_a_few_git_commands() {
    run_isolated!("e2e_opening_a_history_starts_a_few_git_commands", |area| {
        let (repo, commits) = repo_with_a_file_on_another_branch(area);
        let mut d = Driver::open(&repo);
        open_diff_in_commit(&mut d, &commits[1], "new.txt");
        let before = last_git_command_id();
        d.click_label("File History");
        d.run_until("the history and its diff", |app| {
            app.file_history
                .as_ref()
                .is_some_and(|h| h.diff.is_some() && !h.loading)
        });
        let commands = git_commands_since(&repo, before);
        assert!(commands.len() <= 3, "{commands:?}");
    });
}

#[test]
fn e2e_signed_commit_displays_verified_badge_in_graph_and_details() {
    run_isolated!(
        "e2e_signed_commit_displays_verified_badge_in_graph_and_details",
        |area| {
            let repo = fixture_repo(area);
            let key_path = area.join("test_ssh_key");
            let mut keygen = Command::new("ssh-keygen");
            keygen.args([
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-f",
                key_path.to_str().unwrap(),
            ]);
            assert!(keygen.status().expect("run ssh-keygen").success());

            let pub_key =
                fs::read_to_string(format!("{}.pub", key_path.display())).expect("read pubkey");
            let allowed_file = area.join("allowed_signers");
            fs::write(&allowed_file, format!("signer@example.invalid {pub_key}\n"))
                .expect("write allowed_signers");

            git(&repo, &["config", "user.name", "Signer Test"]);
            git(&repo, &["config", "user.email", "signer@example.invalid"]);
            git(&repo, &["config", "gpg.format", "ssh"]);
            git(
                &repo,
                &["config", "user.signingkey", key_path.to_str().unwrap()],
            );
            git(
                &repo,
                &[
                    "config",
                    "gpg.ssh.allowedSignersFile",
                    allowed_file.to_str().unwrap(),
                ],
            );

            fs::write(repo.join("signed_file.txt"), "signed content\n").expect("write file");
            git(&repo, &["add", "signed_file.txt"]);
            git(
                &repo,
                &["commit", "-S", "-m", "A cryptographically signed commit"],
            );
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();

            let mut d = Driver::open(&repo);
            d.settle();

            // The graph row gets its "Verified" badge once git checked the signature in the background.
            d.run_until("the signature badge", |app| {
                app.graph_state
                    .signatures
                    .get(&head)
                    .is_some_and(|s| *s == ctrlgit_core::types::SignatureStatus::Good)
            });
            d.settle();
            assert!(
                d.has("Verified"),
                "Graph should display 'Verified' badge: {:?}",
                d.visible_labels()
            );

            // Select the signed commit by clicking on its subject
            d.click_label("A cryptographically signed commit");
            d.settle();

            // Wait for commit details to load and verify signature status
            d.run_until("commit detail to show signature", |app| {
                app.commit_detail.as_ref().is_some_and(|detail| {
                    detail.hash == head && detail.signature_status.is_verified()
                })
            });
            d.settle();
            assert!(
                d.has("Signature"),
                "Commit detail should have 'Signature' heading: {:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Verified"),
                "Commit detail should display 'Verified' chip: {:?}",
                d.visible_labels()
            );
        },
    );
}

#[test]
fn e2e_graph_path_filter_isolates_commits_and_renders_dashed_lines() {
    run_isolated!(
        "e2e_graph_path_filter_isolates_commits_and_renders_dashed_lines",
        |area| {
            let repo = fixture_repo(area);

            // Add a commit that only touches dir/c.txt
            fs::write(repo.join("dir/c.txt"), "cee modified\n").expect("modify dir/c.txt");
            git(&repo, &["add", "dir/c.txt"]);
            git(&repo, &["commit", "-qm", "third commit touching c"]);

            // Add a commit that only touches a.txt
            fs::write(repo.join("a.txt"), "a modified again\n").expect("modify a.txt");
            git(&repo, &["add", "a.txt"]);
            git(&repo, &["commit", "-qm", "fourth commit touching a"]);

            let mut d = Driver::open(&repo);
            d.settle();

            // 1. Initially all 4 commits are shown
            let initial_rows = d.app.repo_state.as_ref().unwrap().rows.len();
            assert_eq!(initial_rows, 4, "Initial commit count should be 4");
            // Layout lines in unfiltered graph should NOT be dashed, but for the working changes'
            // line down to HEAD (the fixture edits dir/b.txt).
            let layouts = d.app.graph_state.layouts.to_vec();
            assert!(d.app.graph_state.last_has_wip);
            assert!(
                layouts[0].bottom.iter().all(|line| line.is_dashed),
                "the working changes' line is dashed"
            );
            assert!(
                layouts[1..]
                    .iter()
                    .all(|l| l.bottom.iter().all(|line| !line.is_dashed)),
                "Unfiltered commits should have solid lines"
            );

            // 2. Set graph path filter to dir/c.txt
            d.app.set_graph_path_filter(Some("dir/c.txt".to_string()));
            d.run_until("path filtered to dir/c.txt", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 2)
            });
            d.settle();

            assert_eq!(d.app.graph_path_filter.as_deref(), Some("dir/c.txt"));
            let filtered_rows = &d.app.repo_state.as_ref().unwrap().rows;
            assert_eq!(
                filtered_rows.len(),
                2,
                "Only commits modifying dir/c.txt should be shown (third and second)"
            );
            assert_eq!(filtered_rows[0].subject, "third commit touching c");
            assert_eq!(filtered_rows[1].subject, "second");

            // 3. Verify path filter banner is displayed
            assert!(d.has("Path Filter:"), "Banner must show 'Path Filter:'");
            assert!(d.has("dir/c.txt"), "Banner must show the filtered path");

            // 4. Verify lines between commits in path filter mode are dashed Bézier connectors
            let filtered_layouts = d.app.graph_state.layouts.to_vec();
            assert!(
                filtered_layouts
                    .iter()
                    .any(|l| l.bottom.iter().any(|line| line.is_dashed && !line.is_stash)),
                "Path-filtered layout must produce dashed lines for temporal skips"
            );

            // 5. Filter by directory "dir/"
            d.app.set_graph_path_filter(Some("dir/".to_string()));
            d.run_until("path filtered to dir/", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 3)
            });
            d.settle();
            let dir_rows = &d.app.repo_state.as_ref().unwrap().rows;
            // third (touched c.txt), second (touched c.txt), base (touched b.txt) - fourth only touched a.txt
            assert_eq!(dir_rows.len(), 3, "Commits touching 'dir/' should be 3");

            // 6. Clear path filter
            d.app.set_graph_path_filter(None);
            d.run_until("path filter cleared", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 4)
            });
            d.settle();

            assert!(d.app.graph_path_filter.is_none());
            assert_eq!(
                d.app.repo_state.as_ref().unwrap().rows.len(),
                4,
                "All 4 commits should be restored"
            );
            assert!(
                d.app.graph_state.layouts.to_vec()[1..]
                    .iter()
                    .all(|l| l.bottom.iter().all(|line| !line.is_dashed)),
                "Restored graph must have solid lines again"
            );
        },
    );
}

#[test]
fn e2e_context_menu_filter_graph_by_file() {
    run_isolated!("e2e_context_menu_filter_graph_by_file", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.settle();

        // Right-click dir/b.txt in working changes
        d.context_click_label("b.txt");
        d.settle();
        assert!(
            d.has("Filter Graph by 'dir/b.txt'"),
            "Context menu should have 'Filter Graph by ...': {:?}",
            d.visible_labels()
        );

        // Click it
        d.click_label("Filter Graph by 'dir/b.txt'");
        d.run_until("graph filtered by dir/b.txt", |app| {
            app.graph_path_filter.as_deref() == Some("dir/b.txt")
        });
        d.settle();

        // Verify banner
        assert!(d.has("Path Filter:"));
        assert!(d.has("dir/b.txt"));

        // Press Escape to clear
        d.key(Key::Escape, Modifiers::NONE);
        d.run_until("path filter cleared", |app| app.graph_path_filter.is_none());

        // Re-apply path filter, from the row of the list: the diff's header names the file too.
        let row = d
            .texts
            .iter()
            .filter(|hit| hit.text == "b.txt")
            .map(|hit| hit.center)
            .max_by(|a, b| a.x.total_cmp(&b.x));
        d.click_with(row.expect("the file's row"), PointerButton::Secondary);
        d.settle();
        d.click_label("Filter Graph by 'dir/b.txt'");
        d.run_until("graph filtered by dir/b.txt", |app| {
            app.graph_path_filter.as_deref() == Some("dir/b.txt")
        });
        d.settle();

        // Clear via Command Palette
        d.key(
            Key::P,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );
        d.settle();
        assert!(d.app.command_palette.is_open);
        d.type_text("clear path");
        d.settle();
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("path filter cleared via command palette", |app| {
            app.graph_path_filter.is_none()
        });
        assert!(!d.app.command_palette.is_open);
    });
}

#[test]
fn e2e_arrow_key_file_and_list_navigation() {
    run_isolated!("e2e_arrow_key_file_and_list_navigation", |area| {
        let repo = fixture_repo(area);
        // Add multiple files and commit them to test multi-file stepping
        let f1 = repo.join("alpha.txt");
        let f2 = repo.join("beta.txt");
        let f3 = repo.join("gamma.txt");
        std::fs::write(&f1, "alpha content\n").unwrap();
        std::fs::write(&f2, "beta content\n").unwrap();
        std::fs::write(&f3, "gamma content\n").unwrap();
        // The fixture's own working-tree change stays: the driver waits for one.
        git(&repo, &["add", "alpha.txt", "beta.txt", "gamma.txt"]);
        git(&repo, &["commit", "-qm", "add multiple files"]);

        let mut d = Driver::open(&repo);
        d.settle();

        // 1. Commit details file navigation
        let latest_hash = d.app.repo_state.as_ref().unwrap().rows[0].hash.clone();
        d.app.select_commit_internal(latest_hash, false);
        d.run_until("the commit details", |app| app.commit_detail.is_some());
        d.settle();

        let files_count = d.app.commit_detail.as_ref().unwrap().files.len();
        assert!(files_count >= 3, "commit should have at least 3 files");

        // Stepping forward selects the first file
        d.app.step_inspector_file(true);
        d.settle();
        assert!(d.app.inspector_state.selected_file.is_some());
        let first_selected = d
            .app
            .inspector_state
            .selected_file
            .as_ref()
            .unwrap()
            .path
            .clone();

        // Stepping forward again selects the second file
        d.app.step_inspector_file(true);
        d.settle();
        let second_selected = d
            .app
            .inspector_state
            .selected_file
            .as_ref()
            .unwrap()
            .path
            .clone();
        assert_ne!(first_selected, second_selected);

        // Stepping backward returns to the first file
        d.app.step_inspector_file(false);
        d.settle();
        assert_eq!(
            d.app.inspector_state.selected_file.as_ref().unwrap().path,
            first_selected
        );

        // 2. Working tree unstaged and staged file stepping
        std::fs::write(&f1, "alpha modified unstaged\n").unwrap();
        std::fs::write(&f2, "beta modified to stage\n").unwrap();
        git(&repo, &["add", "beta.txt"]); // staged
        // alpha.txt remains unstaged; the fixture's change is put back so it is the only one
        git(&repo, &["checkout", "--", "dir/b.txt"]);
        d.app.refresh_state();
        d.run_until("the two working-tree changes", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.len() == 1 && r.working.staged.len() == 1)
        });

        // Clear commit details selection and test WIP stepping
        d.app.commit_detail = None;
        d.app.multi_commit_detail = None;
        d.app.inspector_state.selected_file = None;

        // Step into first working file (unstaged)
        d.app.step_inspector_file(true);
        d.settle();
        assert!(d.app.inspector_state.selected_file.is_some());
        assert!(
            !d.app.inspector_state.is_staged,
            "First file should be unstaged"
        );
        assert_eq!(
            d.app.inspector_state.selected_file.as_ref().unwrap().path,
            "alpha.txt"
        );

        // Step forward into second working file (staged)
        d.app.step_inspector_file(true);
        d.settle();
        assert!(d.app.inspector_state.selected_file.is_some());
        assert!(
            d.app.inspector_state.is_staged,
            "Second file should be staged"
        );
        assert_eq!(
            d.app.inspector_state.selected_file.as_ref().unwrap().path,
            "beta.txt"
        );

        // Step forward wraps back to first unstaged file
        d.app.step_inspector_file(true);
        d.settle();
        assert!(!d.app.inspector_state.is_staged);
        assert_eq!(
            d.app.inspector_state.selected_file.as_ref().unwrap().path,
            "alpha.txt"
        );

        // 3. Settings Category stepping with Arrow keys
        d.app.active_tab = AppTab::Settings;
        d.app.settings_state.active_category = crate::settings::SettingsCategory::General;
        d.settle();

        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.settings_state.active_category,
            crate::settings::SettingsCategory::Appearance
        );

        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.settings_state.active_category,
            crate::settings::SettingsCategory::GitIdentity
        );

        d.key(egui::Key::ArrowUp, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.settings_state.active_category,
            crate::settings::SettingsCategory::Appearance
        );

        // 4. Reflog View Arrow Key Navigation
        d.app.active_tab = AppTab::Reflog;
        d.app.load_reflog_if_needed();
        d.settle();

        assert!(
            !d.app.reflog_state.entries.is_empty(),
            "Reflog should have entries"
        );
        let initial_entry = d.app.reflog_state.entries[0].full_hash.clone();

        // Step down in reflog
        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.reflog_state.selected_hash.as_deref(),
            Some(initial_entry.as_str())
        );
        assert_eq!(d.app.reflog_state.selected.as_deref(), Some("HEAD@{0}"));
        // Entries of the same commit are still told apart: the selection moves to the next one.
        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(d.app.reflog_state.selected.as_deref(), Some("HEAD@{1}"));
    });
}

/// The bar's Find opens the same search as Ctrl+F.
#[test]
fn e2e_the_find_button_opens_the_search_of_the_view() {
    run_isolated!("e2e_the_find_button_opens_the_search_of_the_view", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        open_unstaged_diff(&mut d, "dir/b.txt", "+");
        d.click_label(&crate::keys::Shortcut::Find.hint("Find"));
        d.settle();
        assert!(d.app.inspector_state.diff_selection.view.find.open);
        d.key(Key::Escape, Modifiers::NONE);
        d.key(Key::Escape, Modifiers::NONE);

        d.app.open_editor_file("a.txt".into());
        d.settle();
        d.click_label(&crate::keys::Shortcut::Find.hint("Find"));
        d.settle();
        assert!(d.app.editor_view.find.open);
    });
}

/// Holding ↓ through the graph reads the details of the commit it stops at, without a read
/// per commit passed running at the same time.
#[test]
fn e2e_holding_an_arrow_key_reads_one_commit_at_a_time() {
    run_isolated!(
        "e2e_holding_an_arrow_key_reads_one_commit_at_a_time",
        |area| {
            let repo = fixture_repo(area);
            for n in 0..60 {
                git(
                    &repo,
                    &["commit", "-q", "--allow-empty", "-m", &format!("step {n}")],
                );
            }
            let mut d = Driver::open(&repo);
            d.click_label("step 59");
            for _ in 0..50 {
                d.key(Key::ArrowDown, Modifiers::NONE);
                assert!(
                    d.app.detail_reader.busy() <= 2,
                    "one read and one waiting at most"
                );
            }
            let last = d.app.selected_hashes.iter().next().cloned().unwrap();
            d.run_until("the details of the commit it stopped at", move |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == last)
            });
            assert_eq!(
                d.app.commit_detail.as_ref().map(|c| c.subject.as_str()),
                Some("step 9")
            );
        },
    );
}

/// An arrow key held down walks the Reflog list faster than its rows are drawn: the list
/// draws only the rows in view, so the selected one, out of it, never scrolled itself back
/// into view and the list stayed where it was.
#[test]
fn e2e_the_reflog_list_follows_an_arrow_key_held_down() {
    run_isolated!(
        "e2e_the_reflog_list_follows_an_arrow_key_held_down",
        |area| {
            let repo = fixture_repo(area);
            for i in 0..80 {
                git(
                    &repo,
                    &["commit", "-q", "--allow-empty", "-m", &format!("empty {i}")],
                );
            }
            let mut d = Driver::open(&repo);
            d.app.active_tab = AppTab::Reflog;
            d.app.load_reflog_if_needed();
            d.settle();
            assert!(d.app.reflog_state.entries.len() > 80);

            // As a held key repeats: a press every frame, without waiting for the list.
            for _ in 0..60 {
                d.step(vec![Event::Key {
                    key: Key::ArrowDown,
                    physical_key: Some(Key::ArrowDown),
                    pressed: true,
                    repeat: true,
                    modifiers: Modifiers::NONE,
                }]);
            }
            d.step(vec![Event::Key {
                key: Key::ArrowDown,
                physical_key: Some(Key::ArrowDown),
                pressed: false,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            d.settle();
            let selected = d.app.reflog_state.selected.clone().expect("a selection");
            assert_eq!(selected, "HEAD@{59}");
            assert!(
                place_in_view(&d, &selected).is_some(),
                "the selected entry is in view"
            );

            // And back up.
            for _ in 0..50 {
                d.step(vec![Event::Key {
                    key: Key::ArrowUp,
                    physical_key: Some(Key::ArrowUp),
                    pressed: true,
                    repeat: true,
                    modifiers: Modifiers::NONE,
                }]);
            }
            d.settle();
            let selected = d.app.reflog_state.selected.clone().expect("a selection");
            assert_eq!(selected, "HEAD@{9}");
            assert!(
                place_in_view(&d, &selected).is_some(),
                "the selected entry is in view"
            );
        },
    );
}

/// Shift+↓/↑ stretch the selection along the history as Shift+click does, and Enter opens the
/// selected commit's first file as a double-click does.
#[test]
fn e2e_shift_arrows_select_a_range_and_enter_opens_the_commit() {
    run_isolated!(
        "e2e_shift_arrows_select_a_range_and_enter_opens_the_commit",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();

            d.click_label("second");
            d.settle();
            assert_eq!(d.app.selected_hashes.len(), 1);
            d.key(Key::ArrowDown, Modifiers::SHIFT);
            d.settle();
            assert!(
                d.app.selected_hashes.contains(&head) && d.app.selected_hashes.contains(&base),
                "{:?}",
                d.app.selected_hashes
            );
            d.key(Key::ArrowUp, Modifiers::SHIFT);
            d.settle();
            assert_eq!(d.app.selected_hashes.iter().collect::<Vec<_>>(), [&head]);

            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the commit's first file to open", |app| {
                app.inspector_state.selected_file.is_some()
                    && app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
        },
    );
}

/// The first-parent history (`git log --first-parent`) from the View menu and the palette:
/// what a merge brought in leaves the graph, a bar above it says so, and the choice is kept
/// for the repository.
#[test]
fn e2e_the_graph_shows_the_first_parent_history_from_the_view_menu_and_the_palette() {
    run_isolated!(
        "e2e_the_graph_shows_the_first_parent_history_from_the_view_menu_and_the_palette",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "-b", "side", "HEAD~1"]);
            fs::write(repo.join("side.txt"), "side\n").expect("write side.txt");
            git(&repo, &["add", "side.txt"]);
            git(&repo, &["commit", "-qm", "side work"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(
                &repo,
                &["merge", "-q", "--no-ff", "-m", "merge side", "side"],
            );
            git(&repo, &["branch", "-q", "-D", "side"]);
            let shows = |app: &CtrlGitApp, subject: &str| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.subject == subject))
            };
            let mut d = Driver::open(&repo);
            d.run_until("the merged commit in the graph", |app| {
                shows(app, "side work") && shows(app, "merge side")
            });
            assert!(!d.has("First-parent history:"));

            d.click_label("View");
            d.click_label("First-Parent History");
            d.run_until("the first-parent history", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.first_parent)
                    && !shows(app, "side work")
                    && shows(app, "merge side")
            });
            assert!(d.has("First-parent history:"), "{:?}", d.visible_labels());
            let root = d.app.repo_root.clone();
            assert!(d.app.config.graph_first_parent.contains(&root));
            assert_eq!(
                crate::modals::PaletteCommand::ToggleFirstParent.state(&d.app.palette_context()),
                Some(true)
            );

            // The palette turns it off again: the whole history.
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("first-parent history");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the whole history", |app| {
                app.repo_state.as_ref().is_some_and(|r| !r.first_parent) && shows(app, "side work")
            });
            assert!(!d.app.config.graph_first_parent.contains(&root));
            assert!(!d.has("First-parent history:"));
        }
    );
}

/// *Search Code* (`git grep` at a commit) from the palette (on HEAD) and from a commit's menu:
/// the lines of the commit's files that match, and the file of the line picked as that commit
/// has it.
#[test]
fn e2e_search_code_finds_the_lines_of_a_commit_from_the_palette_and_the_commit_menu() {
    run_isolated!(
        "e2e_search_code_finds_the_lines_of_a_commit_from_the_palette_and_the_commit_menu",
        |area| {
            let repo = fixture_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);

            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("search code at");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(
                d.app.code_search.as_ref().map(|s| s.modal.commit.clone()),
                Some(head.clone())
            );
            assert!(d.has("Search Code"), "{:?}", d.visible_labels());
            // The field has the keys when the window opens.
            d.type_text("TWO");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the line found and its file shown", |app| {
                app.code_search.as_ref().is_some_and(|s| {
                    !s.modal.searching
                        && s.modal
                            .preview
                            .as_ref()
                            .is_some_and(|p| p.contents.as_deref().is_ok_and(|c| c == "one\ntwo\n"))
                })
            });
            let modal = &d.app.code_search.as_ref().unwrap().modal;
            assert_eq!(modal.hits.len(), 1);
            assert_eq!(
                (modal.hits[0].path.as_str(), modal.hits[0].line),
                ("a.txt", 2)
            );
            assert!(d.has("1 line in 1 file"), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.code_search.is_none());

            // The older commit, from its menu: the line isn't there yet. The last query stays.
            d.context_click_label("base");
            d.click_label("\u{E30C} Search Code at This Commit…");
            d.settle();
            assert_eq!(
                d.app.code_search.as_ref().map(|s| s.modal.commit.clone()),
                Some(base)
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the search to end", |app| {
                app.code_search
                    .as_ref()
                    .is_some_and(|s| s.modal.searched.is_some() && !s.modal.searching)
            });
            assert!(d.has("No line matches"), "{:?}", d.visible_labels());
        }
    );
}

/// `commits` commits on main and a branch off the 20th newest, among the first rows shown,
/// dated between the `older_than`th and the one after: git lists it after its parent, so the
/// page that brings it reads the history again (`HistoryPage::Reload`), and the full read moves
/// it above that parent.
fn repo_with_a_commit_dated_before_its_parent(
    area: &Path,
    commits: usize,
    older_than: usize,
) -> PathBuf {
    let repo = fixture_repo(area);
    let mut stream = String::new();
    let date = 1_900_000_000;
    for i in 0..commits {
        let message = format!("main {i}");
        let from = if i == 0 {
            "from refs/heads/main^0\n"
        } else {
            ""
        };
        stream.push_str(&format!(
                "commit refs/heads/main\nmark :{}\ncommitter E2E <e2e@example.invalid> {} +0000\ndata {}\n{message}\n{from}\n",
                i + 1,
                date + 60 * (i + 1),
                message.len()
            ));
    }
    stream.push_str(&format!(
            "commit refs/heads/skewed\ncommitter E2E <e2e@example.invalid> {} +0000\ndata 6\nskewed\nfrom :{}\n\n",
            date + 60 * older_than + 30,
            commits - 19
        ));
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    repo
}

/// Scrolls the graph down until every commit is loaded, a page at a time, calling `each` after
/// each frame.
fn load_every_commit(d: &mut Driver, mut each: impl FnMut(&mut Driver)) {
    d.step(vec![Event::PointerMoved(pos2(
        VIEWPORT.x / 2.0,
        VIEWPORT.y / 2.0,
    ))]);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while d.app.repo_state.as_ref().is_some_and(|r| r.has_more) {
        assert!(
            std::time::Instant::now() < deadline,
            "the end of the history was not reached"
        );
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -100_000.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
        each(d);
        std::thread::sleep(Duration::from_millis(5));
    }
    d.settle();
    each(d);
}

/// `commits` commits with branches left open and merges, about a third of them dated before
/// their parent (by a few commits, dozens or hundreds), the same history for the same `seed`.
#[allow(clippy::needless_range_loop)] // `i` is the commit's number: its mark, date and message
fn repo_with_many_commits_dated_before_their_parents(
    area: &Path,
    commits: usize,
    seed: u64,
) -> PathBuf {
    let repo = fixture_repo(area);
    let mut state = seed;
    let mut below = |n: usize| -> usize {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) as usize) % n.max(1)
    };
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); commits + 1];
    let mut stream = String::new();
    for i in 1..=commits {
        if i > 1 {
            let first = if below(100) < 75 {
                i - 1
            } else {
                i - 1 - below((i - 1).min(25))
            };
            parents[i].push(first);
            if i > 2 && below(100) < 15 {
                let second = i - 1 - below((i - 1).min(40));
                if second != first {
                    parents[i].push(second);
                }
            }
        }
        let skew = if below(100) < 30 {
            let reach = match below(100) {
                0..=69 => 5,
                70..=94 => 60,
                _ => 400,
            };
            (1 + below(reach)) as i64 * 100 + below(100) as i64
        } else {
            0
        };
        let date = 1_900_000_000 + 100 * i as i64 - skew;
        let message = format!("c{i}");
        stream.push_str(&format!(
            "commit refs/heads/scratch\nmark :{i}\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n",
            message.len()
        ));
        if let Some(first) = parents[i].first() {
            stream.push_str(&format!("from :{first}\n"));
        }
        for merged in parents[i].iter().skip(1) {
            stream.push_str(&format!("merge :{merged}\n"));
        }
        stream.push('\n');
    }
    let mut has_child = vec![false; commits + 1];
    for parent in parents.iter().flatten() {
        has_child[*parent] = true;
    }
    for i in (1..=commits).filter(|i| !has_child[*i]) {
        let branch = if i == commits {
            "skew-main".to_string()
        } else {
            format!("tip{i}")
        };
        stream.push_str(&format!("reset refs/heads/{branch}\nfrom :{i}\n\n"));
    }
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .output()
            .expect("run git");
        assert!(out.status.success(), "git {args:?}");
    };
    git(&["update-ref", "-d", "refs/heads/scratch"]);
    repo
}

#[test]
fn e2e_a_history_full_of_commits_dated_before_their_parents_is_drawn_as_a_full_read_draws_it() {
    run_isolated!(
        "e2e_a_history_full_of_commits_dated_before_their_parents_is_drawn_as_a_full_read_draws_it",
        |area| {
            // A short lookahead: the pages take in the near pairs and ask for the history again
            // for the others, both of them on this history.
            ctrlgit_core::repo::set_history_lookahead(8);
            let repo = repo_with_many_commits_dated_before_their_parents(area, 1500, 5);
            let config = CtrlGitConfig {
                initial_load_commits: 20,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let (mut d, refreshes) = Driver::open_with_config_and_its_read(&repo, config);
            d.settle();
            load_every_commit(&mut d, |_| {});
            // Both happened on this history: pages that took a child in with its parent (more
            // rows than the commit limit asked for) and full reads for the children out of reach.
            assert!(
                d.app.refresh_epoch > refreshes,
                "a child out of reach asked for the history again"
            );

            let state = d.app.repo_state.as_ref().unwrap();
            let full = ctrlgit_core::repo::assemble_repo_state(
                &d.app.repo_root,
                10_000,
                None,
                None,
                &CtrlGitConfig::default(),
            )
            .expect("read the whole history");
            let hashes = |rows: &[std::sync::Arc<Row>]| {
                rows.iter().map(|r| r.hash.clone()).collect::<Vec<_>>()
            };
            assert_eq!(hashes(&state.rows), hashes(&full.rows));
            // Every parent is drawn below its children.
            let at: std::collections::HashMap<&str, usize> = state
                .rows
                .iter()
                .enumerate()
                .map(|(i, r)| (r.hash.as_str(), i))
                .collect();
            for (i, row) in state.rows.iter().enumerate() {
                for parent in row.parents.iter().filter_map(|p| at.get(p.as_str())) {
                    assert!(*parent > i, "{} is above its parent", row.subject);
                }
            }
            let stashes = state.stashes.iter().map(|s| s.hash.clone()).collect();
            let laid_out = crate::graph::lanes::compute_graph_lanes(
                &state.rows,
                state.head.as_deref(),
                state.changes > 0,
                &stashes,
            );
            assert_eq!(
                d.app.graph_state.layouts.to_vec(),
                laid_out,
                "the lanes continue across the pages and the full reads"
            );
        }
    );
}

#[test]
fn e2e_a_commit_dated_before_its_parent_is_taken_in_with_the_parent_of_its_page() {
    run_isolated!(
        "e2e_a_commit_dated_before_its_parent_is_taken_in_with_the_parent_of_its_page",
        |area| {
            let repo = repo_with_a_commit_dated_before_its_parent(area, 300, 50);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            d.only_refreshes_asked_for();
            let refreshes = d.app.refresh_epoch;
            load_every_commit(&mut d, |_| {});
            assert_eq!(
                d.app.refresh_epoch, refreshes,
                "the history was not read again: the first read looked far enough ahead"
            );
            let full = ctrlgit_core::repo::assemble_repo_state(
                &d.app.repo_root,
                10_000,
                None,
                None,
                &CtrlGitConfig::default(),
            )
            .expect("read the whole history");
            let hashes = |rows: &[std::sync::Arc<Row>]| {
                rows.iter().map(|r| r.hash.clone()).collect::<Vec<_>>()
            };
            let state = d.app.repo_state.as_ref().unwrap();
            assert_eq!(hashes(&state.rows), hashes(&full.rows));
        }
    );
}

#[test]
fn e2e_a_history_read_again_is_drawn_with_the_layout_made_by_the_thread_that_read_it() {
    run_isolated!(
        "e2e_a_history_read_again_is_drawn_with_the_layout_made_by_the_thread_that_read_it",
        |area| {
            // The skewed commit is further from its parent than the lookahead: the page that
            // brings it cannot take it in and asks for the history again.
            ctrlgit_core::repo::set_history_lookahead(0);
            let repo = repo_with_a_commit_dated_before_its_parent(area, 300, 50);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            // Compared with the read that opened it: the page the graph asks for as soon as it
            // draws the first rows brings the skewed commit, and on a loaded machine it comes
            // back, and reads the history again, before the first `settle` ends.
            let (mut d, refreshes) = Driver::open_with_config_and_its_read(&repo, config);
            d.settle();
            load_every_commit(&mut d, |_| {});
            assert!(
                d.app.refresh_epoch > refreshes,
                "the skewed commit read the history again"
            );

            let state = d.app.repo_state.as_ref().unwrap();
            let subjects: Vec<&str> = state.rows.iter().map(|r| r.subject.as_str()).collect();
            let skewed = subjects.iter().position(|s| *s == "skewed").unwrap();
            assert_eq!(subjects[skewed + 1], "main 280", "moved above its parent");
            assert_eq!(state.rows.len(), 303);
            assert!(state.changes > 0, "the working-tree row is drawn too");

            // Every full layout came from the thread that read the rows, and it is the one
            // laying them out here gives.
            assert_eq!(d.app.graph_state.full_layouts_here, 0);
            assert!(d.app.graph_state.layout_ahead.is_none());
            let stashes = state.stashes.iter().map(|s| s.hash.clone()).collect();
            let laid_out = crate::graph::lanes::compute_graph_lanes(
                &state.rows,
                state.head.as_deref(),
                true,
                &stashes,
            );
            assert_eq!(d.app.graph_state.layouts.to_vec(), laid_out);
            assert_eq!(
                d.app.graph_state.max_lanes,
                crate::graph::lanes::max_lane_count(&laid_out)
            );
            assert_eq!(d.app.graph_state.hash_to_idx.len(), 303);
            assert_eq!(
                d.app.graph_state.hash_to_idx[&state.rows[skewed].hash],
                skewed
            );
        },
    );
}

/// A history read again while a commit's details are shown comes with whether that commit is on
/// HEAD's branch, and with the rows in HEAD's history for any other, walked on the refresh's
/// thread: the frame that shows the new rows walks nothing, and the answer is the one walking
/// them gives.
#[test]
fn e2e_a_history_read_again_comes_with_whether_the_commit_shown_is_on_head() {
    run_isolated!(
        "e2e_a_history_read_again_comes_with_whether_the_commit_shown_is_on_head",
        |area| {
            // The skewed commit is further from its parent than the lookahead: the page that
            // brings it cannot take it in and asks for the history again.
            ctrlgit_core::repo::set_history_lookahead(0);
            // Past the page the graph asks for as soon as it draws the first rows: only the
            // scrolling below, while the commit's details are shown, reads the history again.
            // Within that page, a loaded machine read it again before the details came.
            let repo = repo_with_a_commit_dated_before_its_parent(area, 1200, 150);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            let shown = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.rows.iter().find(|row| row.subject == "main 1197"))
                .map(|row| row.hash.clone())
                .expect("main 1197 among the first rows");
            d.app.select_commit(shown.clone());
            d.run_until("the commit's details", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == shown)
            });
            d.settle();
            let walks = d.app.graph_state.ancestry.walks();

            d.only_refreshes_asked_for();
            let refreshes = d.app.refresh_epoch;
            load_every_commit(&mut d, |_| {});
            assert!(
                d.app.refresh_epoch > refreshes,
                "the skewed commit read the history again"
            );
            assert_eq!(
                d.app.graph_state.ancestry.walks(),
                walks,
                "kept over the pages, walked on the refresh's thread for the rows read again"
            );
            let state = d.app.repo_state.as_ref().unwrap();
            assert_eq!(state.rows.len(), 1203);
            let head = state.head.clone().expect("HEAD");
            let walked = crate::branch_menu::is_ancestor(state, &shown, &head);
            assert_eq!(walked, Some(true));
            assert_eq!(
                d.app.inspector_state.cached_on_head,
                Some((shown, head, d.app.graph_rows_epoch, walked))
            );
        }
    );
}

/// While a commit that is not in HEAD's history is shown and HEAD's history goes past the rows
/// loaded, whether it is on HEAD's branch is unknown until the rows tell (the commit forked past
/// them): each page appended goes on with the walk of HEAD's history from where it left the
/// rows, with the graph's map of the rows, instead of walking them all again. After each frame
/// the answer is the one the rows so far give.
#[test]
fn e2e_whether_a_commit_off_head_is_on_head_goes_on_over_each_page_without_walking_all_again() {
    run_isolated!(
        "e2e_whether_a_commit_off_head_is_on_head_goes_on_over_each_page_without_walking_all_again",
        |area| {
            // Main's 1200 commits and `far`, off the 100th newest (past the first page) and
            // dated after them all: the first row, then pages of 500 appended without reading
            // the history again. Off a commit of the first page, the rows would tell at once
            // that it is not on HEAD's branch (the review of 0.32, I1).
            let repo = repo_with_a_commit_dated_before_its_parent(area, 1200, 1200);
            let tree = git_stdout(&repo, &["rev-parse", "main~100^{tree}"]);
            let output = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["commit-tree", tree.trim(), "-p", "main~100", "-m", "far"])
                .env("GIT_COMMITTER_DATE", "1900080000 +0000")
                .output()
                .expect("git commit-tree");
            assert!(output.status.success());
            let far = String::from_utf8_lossy(&output.stdout).trim().to_string();
            git(&repo, &["branch", "far", &far]);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            let shown = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.rows.first())
                .filter(|row| row.subject == "far")
                .map(|row| row.hash.clone())
                .expect("far is the first row");
            d.app.select_commit(shown.clone());
            d.run_until("the commit's details", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == shown)
            });
            d.settle();
            assert_eq!(
                d.app.inspector_state.cached_on_head.as_ref().map(|c| c.3),
                Some(None),
                "unknown on the first rows"
            );
            let walks = d.app.graph_state.ancestry.walks();

            d.only_refreshes_asked_for();
            let refreshes = d.app.refresh_epoch;
            let mut pages = 0;
            let mut rows = d.app.repo_state.as_ref().unwrap().rows.len();
            load_every_commit(&mut d, |d| {
                let state = d.app.repo_state.as_ref().unwrap();
                pages += usize::from(state.rows.len() != rows);
                rows = state.rows.len();
                let head = state.head.clone().expect("HEAD");
                let (hash, cached_head, epoch, answer) = d
                    .app
                    .inspector_state
                    .cached_on_head
                    .clone()
                    .expect("an answer");
                assert_eq!(
                    (hash.as_str(), cached_head.as_str()),
                    (shown.as_str(), head.as_str())
                );
                assert_eq!(epoch, d.app.graph_rows_epoch, "for these rows");
                assert_eq!(
                    answer,
                    crate::branch_menu::rows_tell(state, &shown, &head),
                    "over {} rows",
                    state.rows.len()
                );
            });
            assert_eq!(d.app.refresh_epoch, refreshes, "only pages appended");
            assert!(pages >= 2, "{pages} pages");
            assert_eq!(
                d.app.graph_state.ancestry.walks(),
                walks,
                "gone on over each page with the graph's map"
            );
            let state = d.app.repo_state.as_ref().unwrap();
            assert_eq!(state.rows.len(), 1204);
            assert_eq!(
                d.app.inspector_state.cached_on_head.as_ref().map(|c| c.3),
                Some(Some(false)),
                "known once the rows reach where it forked"
            );
        }
    );
}

/// With the graph search open, each page of commits appended is searched alone, and a history
/// read again is searched on the refresh's thread; the hits, the commits highlighted and the
/// one the search is on are those a search of every row gives.
#[test]
fn e2e_the_graph_search_searches_only_the_commits_appended_and_finds_what_searching_all_finds() {
    run_isolated!(
        "e2e_the_graph_search_searches_only_the_commits_appended_and_finds_what_searching_all_finds",
        |area| {
            // The skewed commit is further from its parent than the lookahead: the page that
            // brings it cannot take it in and asks for the history again.
            ctrlgit_core::repo::set_history_lookahead(0);
            // Two pages of 500 appended to the first 50 rows, then the one with the skewed
            // commit reads the history again.
            let repo = repo_with_a_commit_dated_before_its_parent(area, 1200, 150);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            d.key(Key::F, Modifiers::CTRL);
            d.type_text("main 1");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.app.graph_search_current, Some(1));
            let on = d.app.graph_search_hits[1].clone();
            assert!(d.app.selected_hashes.contains(&on));

            let searched = d.app.graph_search_rows_searched;
            d.only_refreshes_asked_for();
            let refreshes = d.app.refresh_epoch;
            let mut lengths = Vec::new();
            load_every_commit(&mut d, |d| {
                let rows = &d.app.repo_state.as_ref().unwrap().rows;
                let query = CommitSearchQuery::parse("main 1");
                let found: Vec<String> = rows
                    .iter()
                    .filter(|row| row.hash != "WORKTREE")
                    .filter(|row| {
                        !query
                            .rows_found(std::slice::from_ref(*row), &Default::default())
                            .is_empty()
                    })
                    .map(|row| row.hash.clone())
                    .collect();
                assert_eq!(d.app.graph_search_hits, found, "at {} rows", rows.len());
                assert_eq!(
                    d.app.graph_state.search_matches,
                    Some(found.iter().cloned().collect()),
                    "at {} rows",
                    rows.len()
                );
                assert_eq!(d.app.graph_search_current, Some(1), "still on it");
                assert!(d.app.selected_hashes.contains(&on));
                if lengths.last() != Some(&rows.len()) {
                    lengths.push(rows.len());
                }
            });
            assert!(
                d.app.refresh_epoch > refreshes,
                "the skewed commit read the history again"
            );
            let rows = d.app.repo_state.as_ref().unwrap().rows.len();
            assert_eq!(
                lengths,
                [50, 550, 1050, rows],
                "two pages appended, then all read again"
            );
            assert!(
                d.app.graph_search_hits.len() > 300,
                "hits on later pages too"
            );
            // Here each page's rows only, when it came; the rows read again were searched on the
            // refresh's thread. Searching every row for each page would search 2 803 here.
            let searched = d.app.graph_search_rows_searched - searched;
            assert_eq!(searched, 1000, "rows searched on the UI thread");
        }
    );
}

/// The commit at the top of the graph and how far into it the view starts.
fn graph_top(d: &Driver) -> (String, f32) {
    let row_h = crate::graph::canvas::ROW_HEIGHT;
    let y = d.app.graph_state.current_scroll_y;
    let wip = usize::from(d.app.graph_state.last_has_wip);
    let index = (y / row_h) as usize;
    let rows = &d.app.repo_state.as_ref().expect("a repository").rows;
    let hash = if index < wip {
        "WORKTREE".to_string()
    } else {
        rows[index - wip].hash.clone()
    };
    (hash, y - index as f32 * row_h)
}

/// Back on a repository scrolled past the commits it loads at first, the graph shows the same
/// commit at the top, even when commits arrived meanwhile: it went back to the end of the first
/// page (docs/reviews/PIANO_UI_2026-11-17.md, point 1).
#[test]
fn e2e_back_on_a_repository_the_graph_shows_the_same_commit_at_the_top() {
    run_isolated!(
        "e2e_back_on_a_repository_the_graph_shows_the_same_commit_at_the_top",
        |area| {
            let first = long_history_repo(area);
            let second_area = area.join("b");
            fs::create_dir_all(&second_area).unwrap();
            let second = fixture_repo(&second_area);
            let canonical =
                |path: &Path| canonical_path(path).unwrap().to_string_lossy().into_owned();
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&first, config);
            d.settle();
            let row_h = crate::graph::canvas::ROW_HEIGHT;

            d.step(vec![Event::PointerMoved(pos2(
                VIEWPORT.x / 2.0,
                VIEWPORT.y / 2.0,
            ))]);
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while d.app.graph_state.current_scroll_y < 300.0 * row_h + 10.0 {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the graph did not scroll that far"
                );
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -400.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                std::thread::sleep(Duration::from_millis(5));
            }
            d.settle_until_still();
            let left = graph_top(&d);
            let loaded = d.app.repo_state.as_ref().unwrap().rows.len();
            assert!(loaded > 300, "{loaded} rows");

            for arrived in [false, true] {
                d.app.open_repository(canonical(&second));
                d.run_until("the second repository", |app| {
                    app.repo_root == canonical(&second) && app.repo_state.is_some()
                });
                d.settle_until_still();
                if arrived {
                    // Commits on top while away: the rows below them move down.
                    fs::write(first.join("new.txt"), "new\n").unwrap();
                    git(&first, &["add", "new.txt"]);
                    git(&first, &["commit", "-qm", "while away"]);
                    git(
                        &first,
                        &["commit", "-q", "--allow-empty", "-m", "and another"],
                    );
                }
                d.app.open_repository(canonical(&first));
                d.run_until("back to the first", |app| {
                    app.repo_root == canonical(&first) && app.repo_state.is_some()
                });
                d.settle_until_still();
                assert_eq!(
                    graph_top(&d),
                    left,
                    "the same commit at the top (commits arrived meanwhile: {arrived}; \
                     scrolled to {} px over {} rows)",
                    d.app.graph_state.current_scroll_y,
                    d.app.repo_state.as_ref().unwrap().rows.len()
                );
            }
        }
    );
}

/// The row of the working tree's changes coming or going does not move the commits on screen,
/// unless the graph is at the top, where that row shows; nor on the return to a repository
/// whose changes went meanwhile (point 1 of docs/reviews/PIANO_UI_2026-11-17.md).
#[test]
fn e2e_the_changes_row_coming_or_going_leaves_the_commits_in_place() {
    run_isolated!(
        "e2e_the_changes_row_coming_or_going_leaves_the_commits_in_place",
        |area| {
            let first = long_history_repo(area);
            let second_area = area.join("b");
            fs::create_dir_all(&second_area).unwrap();
            let second = fixture_repo(&second_area);
            let canonical =
                |path: &Path| canonical_path(path).unwrap().to_string_lossy().into_owned();
            let config = CtrlGitConfig {
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&first, config);
            d.settle();
            let row_h = crate::graph::canvas::ROW_HEIGHT;
            let changes = |d: &mut Driver, on: bool| {
                if on {
                    fs::write(first.join("dir/b.txt"), "bee changed\n").unwrap();
                } else {
                    git(&first, &["checkout", "-q", "--", "dir/b.txt"]);
                }
                d.app.refresh_state();
                d.run_until("the changes read", |app| {
                    !app.is_refreshing
                        && app
                            .repo_state
                            .as_ref()
                            .is_some_and(|r| (r.changes > 0) == on)
                });
                d.settle_until_still();
            };

            d.app.graph_state.pending_scroll_y = Some(100.0 * row_h + 7.0);
            d.settle_until_still();
            let shown = graph_top(&d);
            assert!(shown.0 != "WORKTREE");
            changes(&mut d, false);
            assert_eq!(graph_top(&d), shown, "the changes went");
            changes(&mut d, true);
            assert_eq!(graph_top(&d), shown, "the changes came");

            // Left with changes, back once they went (the repository comes from the cache).
            d.app.open_repository(canonical(&second));
            d.run_until("the second repository", |app| {
                app.repo_root == canonical(&second) && app.repo_state.is_some()
            });
            d.settle_until_still();
            git(&first, &["checkout", "-q", "--", "dir/b.txt"]);
            d.app.open_repository(canonical(&first));
            d.run_until("back to the first, without changes", |app| {
                app.repo_root == canonical(&first)
                    && !app.is_refreshing
                    && app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            d.settle_until_still();
            assert_eq!(graph_top(&d), shown, "back after the changes went");

            // At the top the row of the changes shows when they come.
            d.app.graph_state.pending_scroll_y = Some(0.0);
            d.settle_until_still();
            changes(&mut d, true);
            assert_eq!(d.app.graph_state.current_scroll_y, 0.0);
            assert_eq!(graph_top(&d).0, "WORKTREE");
        }
    );
}

/// `long_history_repo` with three stashes made on `main~300`, dated just after it so their
/// rows sit by it, deep in the graph. Returns the stashes' hashes, `stash@{0}` first.
fn stashes_deep_in_history(repo: &Path) -> Vec<String> {
    let base = git_stdout(repo, &["rev-parse", "main~300"])
        .trim()
        .to_string();
    let date: i64 = git_stdout(repo, &["log", "-1", "--format=%ct", &base])
        .trim()
        .parse()
        .unwrap();
    git(repo, &["checkout", "-q", "--detach", &base]);
    for i in 0..3 {
        fs::write(repo.join("a.txt"), format!("stash {i}\n")).unwrap();
        let at = format!("{} +0000", date + 10 + i);
        let output = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args([
                "stash",
                "push",
                "-q",
                "-m",
                &format!("stash {i}"),
                "--",
                "a.txt",
            ])
            .env("GIT_AUTHOR_DATE", &at)
            .env("GIT_COMMITTER_DATE", &at)
            .output()
            .expect("run git stash");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    git(repo, &["checkout", "-q", "main"]);
    (0..3)
        .map(|i| {
            git_stdout(repo, &["rev-parse", &format!("stash@{{{i}}}")])
                .trim()
                .to_string()
        })
        .collect()
}

/// The row of `hash` in the graph's rows.
fn row_of(d: &Driver, hash: &str) -> usize {
    let rows = &d.app.repo_state.as_ref().unwrap().rows;
    rows.iter()
        .position(|row| row.hash == hash)
        .unwrap_or_else(|| panic!("{hash} is not in the graph"))
}

/// A stash dropped while selected leaves the graph where it was and selects the row that took
/// its place, as a file manager after a deletion, also for several stashes dropped together;
/// it jumped to the changes at the top (docs/reviews/PIANO_UI_2026-11-17.md, point 16).
#[test]
fn e2e_dropping_the_selected_stash_selects_the_row_in_its_place_without_moving() {
    run_isolated!(
        "e2e_dropping_the_selected_stash_selects_the_row_in_its_place_without_moving",
        |area| {
            let repo = long_history_repo(area);
            let stashes = stashes_deep_in_history(&repo);
            let mut d = Driver::open(&repo);
            d.run_until("the stashes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.stashes.len() == 3)
            });
            d.app.select_commit(stashes[1].clone());
            d.settle_until_still();
            let y = d.app.graph_state.current_scroll_y;
            assert!(y > 100.0, "the stash is deep in the graph: {y}");
            let index = row_of(&d, &stashes[1]);
            let after = d.app.repo_state.as_ref().unwrap().rows[index + 1]
                .hash
                .clone();

            d.app.drop_stash_shown("stash@{1}");
            d.settle();
            d.click_label("Drop Stash");
            d.run_until("the stash dropped", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.len() == 2)
            });
            d.settle_until_still();
            assert_eq!(d.app.graph_state.current_scroll_y, y, "the graph moved");
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([after.clone()]),
                "the row that took its place"
            );
            assert_eq!(row_of(&d, &after), index);
            assert_eq!(
                d.app.commit_detail.as_ref().map(|c| c.hash.as_str()),
                Some(after.as_str())
            );

            // Both stashes left, selected together and dropped together.
            let (first, last) = (stashes[0].clone(), stashes[2].clone());
            let top = row_of(&d, &first).min(row_of(&d, &last));
            let rows = &d.app.repo_state.as_ref().unwrap().rows;
            let after = rows
                .iter()
                .skip(top)
                .find(|row| row.hash != first && row.hash != last)
                .unwrap()
                .hash
                .clone();
            d.app.selected_hashes = HashSet::from([first, last]);
            let stashes = ["stash@{0}", "stash@{1}"]
                .map(|shown| d.app.picked_stash(shown))
                .to_vec();
            d.app
                .request_destructive(DestructiveAction::DropStashes { stashes });
            d.settle();
            d.click_label("Drop Stashes");
            d.run_until("the stashes dropped", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.is_empty())
            });
            d.settle_until_still();
            assert_eq!(d.app.graph_state.current_scroll_y, y, "the graph moved");
            assert_eq!(d.app.selected_hashes, HashSet::from([after.clone()]));
            assert_eq!(row_of(&d, &after), top);
        }
    );
}

/// Drops two stashes together, the one shown higher first, with `picked` of them selected in the
/// graph, and has a refresh read the repository between the two drops: the row now where the
/// higher one was is selected, as when no read lands there.
fn drop_two_stashes_with_a_read_in_between(area: &Path, picked: usize) {
    let repo = long_history_repo(area);
    let stashes = stashes_deep_in_history(&repo);
    git(&repo, &["stash", "drop", "-q", "stash@{1}"]);
    let (first, last) = (stashes[0].clone(), stashes[2].clone());
    let mut d = Driver::open(&repo);
    d.run_until("the stashes", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| r.stashes.len() == 2)
    });
    d.app.select_commit(first.clone());
    d.settle_until_still();
    let y = d.app.graph_state.current_scroll_y;
    assert!(y > 100.0, "the stash is deep in the graph: {y}");
    let top = row_of(&d, &first);
    assert_eq!(row_of(&d, &last), top + 1);
    let after = d.app.repo_state.as_ref().unwrap().rows[top + 2]
        .hash
        .clone();

    let both = [first.clone(), last.clone()];
    d.app.selected_hashes = both.into_iter().take(picked).collect();
    // What *Drop Stashes* runs, one job that drops them in turn, the second when the test says.
    let [higher, lower] = ["stash@{0}", "stash@{1}"].map(|shown| d.app.picked_stash(shown));
    let (dropped, first_dropped) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    d.app.queue_local_job("Drop Stashes", None, move |root| {
        ctrlgit_core::ops::drop_picked_stash(root, &higher).map_err(|e| e.to_string())?;
        dropped.send(()).map_err(|e| e.to_string())?;
        // A test that failed meanwhile let go of its end: this ends too.
        wait.recv().map_err(|e| e.to_string())?;
        ctrlgit_core::ops::drop_picked_stash(root, &lower).map_err(|e| e.to_string())
    });
    first_dropped
        .recv_timeout(Duration::from_secs(60))
        .expect("the first drop");
    let listed = |app: &CtrlGitApp| app.repo_state.as_ref().map_or(0, |r| r.stashes.len());
    // A read already in flight can be of before the drop: another is asked after it.
    d.app.refresh_state();
    d.run_until("a refresh in the middle", |app| {
        !app.is_refreshing && listed(app) == 1
    });
    assert!(d.app.local_jobs_pending > 0, "the second drop still runs");
    assert_eq!(d.app.selected_hashes, HashSet::from([last]));

    go.send(()).expect("let the second drop go on");
    d.run_until("the stashes dropped", |app| {
        app.local_jobs_pending == 0 && !app.is_refreshing && listed(app) == 0
    });
    d.settle_until_still();
    assert_eq!(d.app.graph_state.current_scroll_y, y, "the graph moved");
    assert_eq!(
        d.app.selected_hashes,
        HashSet::from([after.clone()]),
        "the row now where the higher stash was"
    );
    assert_eq!(row_of(&d, &after), top);
}

/// Both stashes selected: the read in the middle leaves the second selected, and the place of the
/// first is still the one that counts.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_select_commit__a_refresh_between_two_stash_drops_keeps_the_place_of_the_first() {
    run_isolated!(
        "graph_select_commit__a_refresh_between_two_stash_drops_keeps_the_place_of_the_first",
        |area| drop_two_stashes_with_a_read_in_between(area, 2)
    );
}

/// Only the first selected: the read in the middle gives the selection to the second, which goes
/// too.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_select_commit__a_stash_selected_by_a_refresh_between_two_drops_gives_its_place_on() {
    run_isolated!(
        "graph_select_commit__a_stash_selected_by_a_refresh_between_two_drops_gives_its_place_on",
        |area| drop_two_stashes_with_a_read_in_between(area, 1)
    );
}

/// A commit reworded while selected stays selected in its new version, deep in the graph or at
/// its top, and the graph does not move (point 16 of docs/reviews/PIANO_UI_2026-11-17.md).
#[test]
fn e2e_a_reworded_commit_stays_selected_in_its_new_version() {
    run_isolated!(
        "e2e_a_reworded_commit_stays_selected_in_its_new_version",
        |area| {
            let repo = long_history_repo(area);
            let mut d = Driver::open(&repo);
            // An older commit through a rebase, the last one through an amend.
            for (rev, subject, button) in [
                ("main~300", "main 399", "Rewrite Commit"),
                ("main", "merge", "Save Message"),
            ] {
                let old = git_stdout(&repo, &["rev-parse", rev]).trim().to_string();
                d.app.select_commit(old.clone());
                d.settle_until_still();
                let y = d.app.graph_state.current_scroll_y;
                let index = row_of(&d, &old);

                d.context_click_label(subject);
                d.click_label("\u{E3B4} Edit commit message...");
                d.run_until("what the rewrite involves", |app| {
                    !matches!(
                        app.prompt_modal,
                        Some(PromptModal::RewordCommit {
                            impact: RewordScope::Reading,
                            ..
                        })
                    )
                });
                match d.app.prompt_modal.as_mut() {
                    Some(PromptModal::RewordCommit { message, .. }) => {
                        *message = format!("{subject}, reworded");
                    }
                    other => panic!("expected the reword dialog, got {}", other.is_some()),
                }
                d.settle();
                d.click_label(button);
                d.run_until("the history rewritten", |app| {
                    app.prompt_modal.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
                });
                d.settle_until_still();
                let new = git_stdout(&repo, &["rev-parse", rev]).trim().to_string();
                assert_ne!(new, old);
                assert_eq!(
                    d.app.selected_hashes,
                    HashSet::from([new.clone()]),
                    "{subject}: the new version selected"
                );
                // Rewritten commits get a new committer date: the order around them may
                // change by a row or so (here the side branch, dated later, is passed).
                assert!(row_of(&d, &new).abs_diff(index) <= 1);
                // The commits in view that are not rewritten stay where they are, so the view moves
                // with that row.
                let moved = (d.app.graph_state.current_scroll_y - y).abs();
                assert!(
                    moved <= crate::graph::ROW_HEIGHT,
                    "{subject}: the graph moved by {moved}"
                );
            }
        }
    );
}

/// A stash applied or popped while selected shows the changes it brought back, without moving
/// the graph: the commits stay where they were on screen, also when the row of the changes
/// comes with them (point 16 of docs/reviews/PIANO_UI_2026-11-17.md).
#[test]
fn e2e_a_stash_applied_or_popped_shows_the_changes_without_moving_the_graph() {
    run_isolated!(
        "e2e_a_stash_applied_or_popped_shows_the_changes_without_moving_the_graph",
        |area| {
            let repo = long_history_repo(area);
            let stashes = stashes_deep_in_history(&repo);
            // Opened on a change (the driver waits for one), then none: the row of the changes
            // comes with the first stash applied.
            let mut d = Driver::open(&repo);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            d.app.refresh_state();
            d.run_until("the stashes and no changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.stashes.len() == 3 && r.changes == 0)
                    && !app.is_refreshing
            });
            for (label, stash) in [("Apply stash", &stashes[2]), ("Pop stash", &stashes[0])] {
                d.app.select_commit(stash.clone());
                d.settle_until_still();
                let shown = graph_top(&d);
                assert!(d.app.graph_state.current_scroll_y > 100.0);
                let stash_ref = if label == "Apply stash" {
                    "stash@{2}"
                } else {
                    "stash@{0}"
                };
                d.app.run_git_action_async(label, move |root| {
                    if label == "Apply stash" {
                        stash_apply(&root, stash_ref)
                    } else {
                        stash_pop(&root, stash_ref)
                    }
                    .map_err(|e| e.to_string())
                });
                d.run_until("the stash brought back", |app| {
                    app.git_actions.is_empty()
                        && !app.is_refreshing
                        && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
                });
                d.settle_until_still();
                assert_eq!(
                    d.app.selected_hashes,
                    HashSet::from(["WORKTREE".to_string()]),
                    "{label}: the changes shown"
                );
                assert_eq!(graph_top(&d), shown, "{label}: the graph moved");
                git(&repo, &["checkout", "-q", "--", "a.txt"]);
                d.app.refresh_state();
                d.run_until("the changes gone", |app| {
                    !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
                });
                d.settle_until_still();
            }
        }
    );
}

/// A commit deep in the graph that only a deleted branch, then only a deleted tag, kept: the
/// row that took its place is selected and the graph does not move (point 16 of
/// docs/reviews/PIANO_UI_2026-11-17.md).
#[test]
fn e2e_a_commit_gone_with_its_branch_or_tag_gives_the_selection_to_the_row_in_its_place() {
    run_isolated!(
        "e2e_a_commit_gone_with_its_branch_or_tag_gives_the_selection_to_the_row_in_its_place",
        |area| {
            let repo = long_history_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "main~300"])
                .trim()
                .to_string();
            let date: i64 = git_stdout(&repo, &["log", "-1", "--format=%ct", &base])
                .trim()
                .parse()
                .unwrap();
            let commit_on_base = |message: &str, offset: i64| {
                let at = format!("{} +0000", date + offset);
                let output = Command::new("git")
                    .arg("-C")
                    .arg(&repo)
                    .args([
                        "commit-tree",
                        &format!("{base}^{{tree}}"),
                        "-p",
                        &base,
                        "-m",
                        message,
                    ])
                    .env("GIT_AUTHOR_DATE", &at)
                    .env("GIT_COMMITTER_DATE", &at)
                    .output()
                    .expect("run git commit-tree");
                assert!(output.status.success());
                String::from_utf8_lossy(&output.stdout).trim().to_string()
            };
            let on_branch = commit_on_base("on a branch", 10);
            let on_tag = commit_on_base("on a tag", 20);
            git(&repo, &["branch", "topic", &on_branch]);
            git(&repo, &["tag", "only-tag", &on_tag]);
            let mut d = Driver::open(&repo);

            for (hash, delete) in [
                (&on_branch, ["branch", "-D", "topic"]),
                (&on_tag, ["tag", "-d", "only-tag"]),
            ] {
                d.app.select_commit(hash.clone());
                d.settle_until_still();
                let y = d.app.graph_state.current_scroll_y;
                assert!(y > 100.0, "deep in the graph: {y}");
                let index = row_of(&d, hash);
                let after = d.app.repo_state.as_ref().unwrap().rows[index + 1]
                    .hash
                    .clone();
                git(&repo, &delete);
                d.app.refresh_state();
                d.run_until("the commit gone", |app| {
                    !app.is_refreshing
                        && app
                            .repo_state
                            .as_ref()
                            .is_some_and(|r| r.rows.iter().all(|row| row.hash != *hash))
                });
                d.settle_until_still();
                assert_eq!(
                    d.app.selected_hashes,
                    HashSet::from([after.clone()]),
                    "{delete:?}"
                );
                assert_eq!(row_of(&d, &after), index);
                assert_eq!(
                    d.app.graph_state.current_scroll_y, y,
                    "{delete:?}: the graph moved"
                );
            }
        }
    );
}

/// A repository whose `main` is a line of `count` empty commits, `c 0` to `c <count-1>`, a
/// minute apart in 2023 (a commit made now comes on top of them), and an untracked file, which
/// `Driver::open` waits for.
fn line_of_commits(area: &Path, count: usize) -> PathBuf {
    let repo = area.join("line");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    let mut stream = String::new();
    for i in 0..count {
        let message = format!("c {i}");
        stream.push_str(&format!(
            "commit refs/heads/main\ncommitter E2E <e2e@example.invalid> {} +0000\ndata {}\n{message}\n\n",
            1_700_000_000 + 60 * i,
            message.len()
        ));
    }
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    fs::write(repo.join("notes.txt"), "draft\n").unwrap();
    canonical_path(&repo).unwrap()
}

/// Review 2026-11-18, A8: a commit's menu open, a commit arrives on top (made in a terminal, read
/// by the watcher) and every row moves down one: the menu still acts on the commit right-clicked.
/// It belonged to the row's place, and *Create Branch Here…* put the branch on the commit now
/// there.
#[test]
fn e2e_a_commit_menu_acts_on_its_commit_when_commits_arrive_on_top() {
    run_isolated!(
        "e2e_a_commit_menu_acts_on_its_commit_when_commits_arrive_on_top",
        |area| {
            let repo = line_of_commits(area, 40);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            let target = git_stdout(&repo, &["rev-parse", "main~9"])
                .trim()
                .to_string();
            let at = d.commit_row(&target[..7], "c 30").expect("the row of c 30");
            d.click_with(at, PointerButton::Secondary);
            d.settle();
            assert!(
                d.has("\u{E3D4} Create Branch Here…"),
                "{:?}",
                d.visible_labels()
            );

            git(&repo, &["commit", "-q", "--allow-empty", "-m", "outside"]);
            d.app.refresh_incremental();
            d.run_until("the new commit on top", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.first().is_some_and(|row| row.subject == "outside"))
            });
            d.settle_until_still();
            assert!(d.has("\u{E3D4} Create Branch Here…"), "the menu stays open");
            d.click_label("\u{E3D4} Create Branch Here…");
            d.settle();
            match &d.app.prompt_modal {
                Some(PromptModal::CreateBranch { at, .. }) => {
                    assert_eq!(at, &target, "the branch goes on the commit right-clicked")
                }
                other => panic!("no Create Branch prompt: {}", other.is_some()),
            }
        }
    );
}

/// Review 2026-11-18, M10: End (and Page Down) near the end of the rows loaded selects the row it
/// goes to; the infinite scroll asked for the next page in the same frame and replaced the key's
/// selection, so End scrolled to the end and left the selection where it was.
#[test]
fn e2e_end_selects_the_last_row_loaded() {
    run_isolated!("e2e_end_selects_the_last_row_loaded", |area| {
        let repo = line_of_commits(area, 2500);
        let mut d = Driver::open(&repo);
        d.run_until("the first page", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.has_more && !r.rows.is_empty())
        });
        d.settle_until_still();
        let top = d.app.repo_state.as_ref().unwrap().rows[0].hash.clone();
        let at = d.commit_row(&top[..7], "c 2499").expect("the top row");
        d.click(at);
        d.settle();
        let last = d
            .app
            .repo_state
            .as_ref()
            .unwrap()
            .rows
            .last()
            .unwrap()
            .hash
            .clone();
        d.key(Key::End, Modifiers::NONE);
        assert_eq!(
            d.app.selected_hashes.iter().collect::<Vec<_>>(),
            [&last],
            "End selects the last row loaded"
        );
    });
}

// ---------------------------------------------------------------------------------------------
// Review 2026-11-18, phase 7: the history in pages (M9, M11, M33, B16).
// ---------------------------------------------------------------------------------------------

const BASE_DATE: i64 = 1_900_000_000;

/// Feeds `stream` to `git fast-import` in `repo`.
fn fast_import(repo: &Path, stream: &str) {
    use std::io::Write as _;
    let mut import = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["fast-import", "--quiet", "--force"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
}

fn commit_cmd(branch: &str, mark: usize, date: i64, message: &str) -> String {
    format!(
        "commit refs/heads/{branch}\nmark :{mark}\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n",
        message.len()
    )
}

/// The fixture (two commits and an unstaged edit) with `n` more commits on `main`, one a
/// minute, subjects `line <i>`; every commit whose number is in `needles` says `needle` too.
fn line_repo(area: &Path, n: usize, needles: &[usize]) -> PathBuf {
    let repo = fixture_repo(area);
    let mut s = String::new();
    for i in 0..n {
        let msg = if needles.contains(&i) {
            format!("line {i} needle")
        } else {
            format!("line {i}")
        };
        s.push_str(&commit_cmd(
            "main",
            i + 1,
            BASE_DATE + 60 * (i as i64 + 1),
            &msg,
        ));
        if i == 0 {
            s.push_str("from refs/heads/main^0\n");
        }
        s.push('\n');
    }
    fast_import(&repo, &s);
    repo
}

/// `n` commits on `main` with a side commit merged every few commits, and a side branch
/// `topic` forked at the bottom that is never merged, its commits dated among main's.
fn merges_repo(area: &Path, n: usize) -> PathBuf {
    let repo = fixture_repo(area);
    let mut s = String::new();
    let mut mark = 0;
    let mut date = BASE_DATE;
    let mut main_tip: Option<usize> = None;
    let mut topic_tip: Option<usize> = None;
    let mut made = 0;
    while made < n {
        // A side commit off main, then two on main, then the merge.
        mark += 1;
        date += 60;
        let side = mark;
        s.push_str(&commit_cmd("side", side, date, &format!("side {made}")));
        match main_tip {
            Some(m) => s.push_str(&format!("from :{m}\n")),
            None => s.push_str("from refs/heads/main^0\n"),
        }
        s.push('\n');
        for _ in 0..2 {
            mark += 1;
            date += 60;
            s.push_str(&commit_cmd("main", mark, date, &format!("main {made}")));
            match main_tip {
                Some(m) => s.push_str(&format!("from :{m}\n")),
                None => s.push_str("from refs/heads/main^0\n"),
            }
            s.push('\n');
            main_tip = Some(mark);
            made += 1;
        }
        mark += 1;
        date += 60;
        s.push_str(&commit_cmd("main", mark, date, &format!("merge {made}")));
        s.push_str(&format!("from :{}\nmerge :{side}\n\n", main_tip.unwrap()));
        main_tip = Some(mark);
        made += 2;
        // The topic branch: one commit every four rounds, never merged.
        if made % 8 < 4 {
            mark += 1;
            date += 60;
            s.push_str(&commit_cmd("topic", mark, date, &format!("topic {made}")));
            match topic_tip {
                Some(t) => s.push_str(&format!("from :{t}\n")),
                None => s.push_str("from refs/heads/main^0\n"),
            }
            s.push('\n');
            topic_tip = Some(mark);
        }
    }
    fast_import(&repo, &s);
    git(&repo, &["update-ref", "-d", "refs/heads/side"]);
    repo
}

/// The commits of the graph's default view, in git's order, as (hash, parents): every branch,
/// remote branch and tag, HEAD and the stashes, without the stashes' index and untracked
/// snapshots. `extra` goes before the tips (`--first-parent`).
fn git_log_rows(repo: &Path, extra: &[&str]) -> Vec<(String, Vec<String>)> {
    let stashes: Vec<String> = git_stdout(repo, &["stash", "list", "--format=%H"])
        .lines()
        .map(str::to_string)
        .collect();
    let mut internal = HashSet::new();
    for stash in &stashes {
        let parents = git_stdout(repo, &["log", "-1", "--format=%P", stash]);
        for p in parents.split_whitespace().skip(1) {
            internal.insert(p.to_string());
        }
    }
    let mut args: Vec<&str> = vec!["log", "--format=%H %P"];
    args.extend_from_slice(extra);
    args.extend([
        "--branches",
        "--remotes",
        "--tags",
        "--ignore-missing",
        "HEAD",
    ]);
    args.extend(stashes.iter().map(String::as_str));
    git_stdout(repo, &args)
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut parts = l.split(' ').map(str::to_string);
            let hash = parts.next().unwrap();
            (hash, parts.filter(|p| !p.is_empty()).collect())
        })
        .filter(|(hash, _)| !internal.contains(hash))
        .collect()
}

fn app_rows(d: &Driver) -> Vec<(String, Vec<String>)> {
    d.app
        .repo_state
        .as_ref()
        .map(|r| {
            r.rows
                .iter()
                .map(|row| (row.hash.clone(), row.parents.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn loaded(d: &Driver) -> usize {
    d.app.repo_state.as_ref().map_or(0, |r| r.rows.len())
}

fn has_more(d: &Driver) -> bool {
    d.app.repo_state.as_ref().is_some_and(|r| r.has_more)
}

/// The rows shown are the first ones of git's list, each once, and "more" is offered exactly
/// while git has more.
fn assert_prefix_of_git(d: &Driver, expected: &[(String, Vec<String>)], what: &str) {
    let rows = app_rows(d);
    let unique: HashSet<&String> = rows.iter().map(|(h, _)| h).collect();
    assert_eq!(unique.len(), rows.len(), "{what}: a commit shown twice");
    assert!(
        rows.len() <= expected.len(),
        "{what}: {} rows, git has {}",
        rows.len(),
        expected.len()
    );
    if let Some(i) = (0..rows.len()).find(|&i| rows[i] != expected[i]) {
        panic!(
            "{what}: row {i} of {} is {:?}, git log has {:?}",
            rows.len(),
            rows[i],
            expected[i]
        );
    }
    assert_eq!(
        has_more(d),
        rows.len() < expected.len(),
        "{what}: has_more with {} of {} rows",
        rows.len(),
        expected.len()
    );
}

/// A turn of the wheel that scrolls `dy` points.
fn wheel(d: &mut Driver, dy: f32) {
    let delta = d.pixels_for_points(vec2(0.0, dy));
    d.step(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    }]);
}

fn point_at_graph(d: &mut Driver) {
    // Over a row of the graph: the middle of the window is another panel when it is narrow.
    let at = graph_hit_clip(d)
        .map(|clip| pos2(clip.left() + 40.0, clip.center().y))
        .unwrap_or(pos2(d.viewport.x / 2.0, d.viewport.y / 2.0));
    d.step(vec![Event::PointerMoved(at)]);
}

/// The clip of the graph's rows: that of the leftmost row subject drawn (the details panel,
/// on the right, draws the selected commit's subject too).
fn graph_hit_clip(d: &Driver) -> Option<Rect> {
    let r = d.app.repo_state.as_ref()?;
    let subjects: HashSet<&str> = r.rows.iter().map(|row| row.subject.as_str()).collect();
    d.texts
        .iter()
        .filter(|t| subjects.contains(t.text.as_str()) && t.clip.contains(t.center))
        .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .map(|t| t.clip)
}

fn config_with(initial: u32) -> CtrlGitConfig {
    CtrlGitConfig {
        initial_load_commits: initial,
        repository_refresh_interval_seconds: 3600,
        ..CtrlGitConfig::default()
    }
}

fn subject_of(d: &Driver, hash: &str) -> String {
    d.app
        .repo_state
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|r| r.hash == hash)
        .map(|r| r.subject.clone())
        .unwrap_or_else(|| panic!("{hash} not loaded"))
}

/// Scrolls with the wheel until the row of `hash` is drawn, and returns where.
fn scroll_to_row(d: &mut Driver, hash: &str) -> Pos2 {
    point_at_graph(d);
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        assert!(
            std::time::Instant::now() < deadline,
            "row {hash} never drawn"
        );
        let index = d
            .app
            .repo_state
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .position(|r| r.hash == hash);
        if let Some(index) = index {
            let subject = subject_of(d, hash);
            if let Some(pos) = d.commit_row(&hash[..7], &subject)
                && pos.y > 150.0
                && pos.y < d.viewport.y - 80.0
            {
                // The wheel's smooth scrolling goes on for a few frames: where it stops.
                d.settle_until_still();
                if let Some(pos) = d.commit_row(&hash[..7], &subject)
                    && pos.y > 150.0
                    && pos.y < d.viewport.y - 80.0
                {
                    return pos;
                }
            }
            let y = (index as f32 + 1.0) * crate::graph::canvas::ROW_HEIGHT - d.viewport.y / 3.0;
            let dy = (d.app.graph_state.current_scroll_y - y).clamp(-600.0, 600.0);
            wheel(d, if dy.abs() < 1.0 { -1.0 } else { dy });
        } else {
            wheel(d, -600.0);
        }
        std::thread::sleep(Duration::from_millis(2));
        d.step(Vec::new());
    }
}

fn detail_hash(d: &Driver) -> Option<String> {
    d.app.commit_detail.as_ref().map(|c| c.hash.clone())
}

fn wait_detail(d: &mut Driver, hash: &str) {
    let hash = hash.to_string();
    d.run_until("the details of the selected commit", move |app| {
        app.commit_detail.as_ref().is_some_and(|c| c.hash == hash)
    });
}

fn settled(app: &CtrlGitApp) -> bool {
    !app.is_refreshing && !app.pending_full_refresh && app.more_commits_epoch.is_none()
}

/// A root commit, `side` branches of one commit each on it dated after everything else, and
/// `main` commits on it dated in between: while the rows of `main` are drawn, `side` lanes are
/// open, waiting for the root (as the Linux kernel keeps 500-700 open).
fn repo_with_many_open_lanes(area: &Path, side: usize, main: usize) -> PathBuf {
    let repo = area.join("lanes");
    fs::create_dir_all(&repo).expect("create repository");
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "E2E"]);
    git(&["config", "user.email", "e2e@example.invalid"]);
    git(&["config", "core.autocrlf", "false"]);
    let mut stream = String::new();
    let commit = |stream: &mut String, branch: &str, mark: usize, date: i64, from: usize| {
        let message = format!("c{mark}");
        stream.push_str(&format!(
            "commit refs/heads/{branch}\nmark :{mark}\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n",
            message.len()
        ));
        if from > 0 {
            stream.push_str(&format!("from :{from}\n"));
        }
        stream.push('\n');
    };
    let base = 1_800_000_000;
    commit(&mut stream, "main", 1, base, 0);
    for i in 0..main {
        commit(&mut stream, "main", 2 + i, base + 10 + i as i64, 1 + i);
    }
    for s in 0..side {
        let mark = 2 + main + s;
        commit(
            &mut stream,
            &format!("side{s}"),
            mark,
            base + 100_000 + s as i64,
            1,
        );
    }
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    git(&["reset", "-q", "--hard", "main"]);
    // The driver waits for a working-tree change.
    fs::write(repo.join("untracked.txt"), "x\n").expect("write a change");
    repo
}

/// Shapes of `shape` (nested ones included) that are lines or curves drawn wholly outside `clip`.
fn lines_outside(shape: &Shape, clip: Rect, outside: &mut usize, all: &mut usize) {
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                lines_outside(shape, clip, outside, all);
            }
        }
        Shape::LineSegment { .. } | Shape::CubicBezier(_) | Shape::Path(_) => {
            *all += 1;
            if !clip.intersects(shape.visual_bounding_rect()) {
                *outside += 1;
            }
        }
        _ => {}
    }
}

/// Review 2026-11-18, M33: the rows paint only the lanes inside the graph column. Every open
/// lane of every row drawn was painted, also those right of the column that the clip rect
/// threw away: O(lanes) shapes a row, the frame cost that grew with depth in the Linux kernel
/// (500-700 lanes open; 8.6 ms a frame 240 000 rows deep against 1.7 ms at the top).
#[test]
fn e2e_graph_rows_paint_only_the_lanes_inside_the_graph_column() {
    run_isolated!(
        "e2e_graph_rows_paint_only_the_lanes_inside_the_graph_column",
        |area| {
            let repo = repo_with_many_open_lanes(area, 300, 200);
            let mut d = Driver::open(&repo);
            d.settle();
            let rows = d.app.repo_state.as_ref().unwrap().rows.len();
            assert_eq!(rows, 501, "every commit loaded");
            // Rows of `main`, below the side branches: 300 lanes open through them.
            d.app.graph_state.pending_scroll_y = Some(380.0 * crate::graph::ROW_HEIGHT);
            d.step(Vec::new());
            d.settle();
            assert!(
                d.app.graph_state.max_lanes >= 300,
                "{} lanes",
                d.app.graph_state.max_lanes
            );

            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, d.viewport)),
                focused: true,
                time: Some(d.clock),
                ..Default::default()
            };
            let app = &mut d.app;
            let frame = &mut d.frame;
            let output = d.ctx.run_ui(input, |ui| {
                eframe::App::logic(app, ui.ctx(), frame);
                eframe::App::ui(app, ui, frame);
            });
            let (mut outside, mut all) = (0, 0);
            for clipped in &output.shapes {
                lines_outside(&clipped.shape, clipped.clip_rect, &mut outside, &mut all);
            }
            eprintln!("lines and curves painted: {all}, wholly outside their clip rect: {outside}");
            assert!(
                outside < 200,
                "{outside} of {all} lines and curves painted outside the graph column"
            );
        }
    );
}

/// More lanes than the graph column is wide for (the Linux kernel has hundreds open) scroll
/// sideways inside it: Shift+wheel on the list and a scroll bar at the bottom of the column,
/// dragged or clicked, reach the last lane and move what is drawn; a commit selected with the
/// keyboard has its lane brought into view.
#[test]
fn e2e_graph_lanes_past_the_column_scroll_sideways() {
    run_isolated!("e2e_graph_lanes_past_the_column_scroll_sideways", |area| {
        let repo = repo_with_many_open_lanes(area, 300, 200);
        let mut d = Driver::open(&repo);
        d.settle();
        d.app.graph_state.pending_scroll_y = Some(380.0 * crate::graph::ROW_HEIGHT);
        d.step(Vec::new());
        d.settle();
        assert!(d.app.graph_state.max_lanes >= 300);
        let bar = d.app.graph_state.lane_scroll_bar;
        assert!(bar.is_positive(), "no lane scroll bar: {bar:?}");
        // The bar spans the graph column, 5 points in from each side.
        let column = Rect::from_x_y_ranges(bar.left() - 5.0..=bar.right() + 5.0, 0.0..=1.0);
        let graph_header = text_rect(&d, "GRAPH");
        assert!(
            column.x_range().contains(graph_header.left()),
            "the bar is under the GRAPH header: {bar:?}, header {graph_header:?}"
        );
        assert_eq!(d.app.graph_state.graph_scroll_x, 0.0);
        let list_y = d.app.graph_state.current_scroll_y;
        let dots_at_start = graph_dots(&mut d, column);
        assert!(dots_at_start.len() > 5, "{dots_at_start:?}");

        // Shift+wheel over the list.
        let over_list = pos2(bar.center().x, bar.top() - 120.0);
        d.step(vec![
            Event::PointerMoved(over_list),
            Event::ModifiersChanged(Modifiers::SHIFT),
        ]);
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::SHIFT,
            source: egui::MouseWheelSource::Wheel,
        }]);
        for _ in 0..30 {
            d.step(Vec::new());
        }
        d.step(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        let wheeled = d.app.graph_state.graph_scroll_x;
        assert!(wheeled > 0.0, "Shift+wheel scrolled the lanes: {wheeled}");
        assert_eq!(d.app.graph_state.current_scroll_y, list_y);

        // The handle dragged to the right end: every dot drawn moves left by the offset.
        let start = pos2(bar.left() + 4.0, bar.center().y);
        d.drag(start, pos2(bar.right() + 200.0, bar.center().y));
        let max = d.app.graph_state.graph_scroll_x;
        let lanes = d.app.graph_state.lanes_in_view as f32;
        let lane_width = d.app.graph_state.lane_width();
        assert!(lanes >= 300.0, "{lanes} lanes in view");
        assert!(
            max > lanes * lane_width - column.width(),
            "the last lanes are reachable: {max} for {lanes} lanes in {}",
            column.width()
        );
        let dots_at_end = graph_dots(&mut d, column);
        for dot in &dots_at_start {
            assert!(
                dots_at_end
                    .iter()
                    .any(|end| (end.y - dot.y).abs() < 0.5 && (end.x - (dot.x - max)).abs() < 0.5),
                "the dot at {dot:?} is not drawn {max} to the left: {dots_at_end:?}"
            );
        }
        assert_eq!(d.app.graph_state.current_scroll_y, list_y);

        // A press at the track's start goes back to the first lanes.
        pause_clicks(&mut d);
        d.click(pos2(bar.left() + 1.0, bar.center().y));
        assert!(
            d.app.graph_state.graph_scroll_x < max / 4.0,
            "a click at the track's start went back: {}",
            d.app.graph_state.graph_scroll_x
        );
        d.drag(
            pos2(bar.left() + 4.0, bar.center().y),
            pos2(bar.right() + 200.0, bar.center().y),
        );
        assert_eq!(d.app.graph_state.graph_scroll_x, max, "back at the end");

        // A commit whose dot is off the column, the row below one clicked, selected with ↓:
        // its lane comes into view.
        let row_h = crate::graph::ROW_HEIGHT;
        let first_row = dots_at_end
            .iter()
            .map(|dot| dot.y)
            .fold(f32::INFINITY, f32::min);
        let clicked = dots_at_end
            .iter()
            .filter(|dot| dot.x < column.left() && dot.y > first_row + 2.0 * row_h)
            .filter(|dot| dot.y < bar.top() - 3.0 * row_h)
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .copied()
            .expect("a dot scrolled out to the left");
        let below = clicked.y + row_h;
        assert!(
            dots_at_end
                .iter()
                .any(|dot| (dot.y - below).abs() < 0.5 && dot.x < column.left()),
            "the next row's dot is off the column before ↓: {dots_at_end:?}"
        );
        pause_clicks(&mut d);
        d.click(pos2(column.right() + 60.0, clicked.y));
        assert_eq!(
            d.app.graph_state.graph_scroll_x, max,
            "a row click keeps the lanes"
        );
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.settle();
        let revealed = graph_dots(&mut d, column);
        assert!(
            revealed.iter().any(|dot| (dot.y - below).abs() < 0.5
                && dot.x > column.left() + 1.0
                && dot.x < column.right()),
            "the selected commit's dot (at y {below}) is in the column {:?} after ↓: {revealed:?}",
            column.x_range()
        );
        assert_eq!(
            d.app.graph_state.current_scroll_y, list_y,
            "↓ kept the rows in place"
        );
    });
}

/// The centres of the circles drawn clipped to the graph column (`column`'s left and right):
/// the commits' dots and avatars, wherever their lane is.
fn graph_dots(d: &mut Driver, column: Rect) -> Vec<Pos2> {
    fn circles(shape: &Shape, out: &mut Vec<Pos2>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| circles(shape, out)),
            Shape::Circle(circle) => out.push(circle.center),
            _ => {}
        }
    }
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, d.viewport)),
        focused: true,
        time: Some(d.clock),
        ..Default::default()
    };
    d.clock += 1.0 / 60.0;
    let app = &mut d.app;
    let frame = &mut d.frame;
    let output = d.ctx.run_ui(input, |ui| {
        eframe::App::logic(app, ui.ctx(), frame);
        eframe::App::ui(app, ui, frame);
    });
    let mut dots = Vec::new();
    for clipped in &output.shapes {
        if (clipped.clip_rect.left() - column.left()).abs() < 1.0
            && (clipped.clip_rect.right() - column.right()).abs() < 1.0
        {
            circles(&clipped.shape, &mut dots);
        }
    }
    dots
}

/// `main` commits in a line, and `side` commits on its tip dated after all of them (the first
/// rows of the graph), in branch `side`; HEAD on `main`, a change in the working tree.
fn repo_with_a_side_branch_on_top(area: &Path, main: usize, side: usize) -> PathBuf {
    let repo = area.join("first");
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "E2E"]);
    git(&repo, &["config", "user.email", "e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let mut stream = String::new();
    let base = 1_800_000_000i64;
    for i in 1..=main + side {
        let (branch, date) = if i <= main {
            ("main", base + i as i64)
        } else {
            ("side", base + 100_000 + i as i64)
        };
        let message = format!("c{i}");
        stream.push_str(&format!(
            "commit refs/heads/{branch}\nmark :{i}\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n",
            message.len()
        ));
        if i > 1 {
            stream.push_str(&format!("from :{}\n", i - 1));
        }
        stream.push('\n');
    }
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    git(&repo, &["reset", "-q", "--hard", "main"]);
    fs::write(repo.join("untracked.txt"), "x\n").expect("write a change");
    repo
}

/// Review 2026-11-18, M9: back on a repository whose commit at the top of the graph is gone
/// (its branch deleted, rebased or reset while away), the graph looks for it one page past the
/// rows it had, then stays where it was left. `pending_top` asked for pages until the whole
/// history was loaded: on the Linux kernel 1.5 million rows and gigabytes, for a commit that
/// would never come.
#[test]
fn e2e_back_on_a_repository_whose_top_commit_is_gone_the_graph_loads_one_page_more() {
    run_isolated!(
        "e2e_back_on_a_repository_whose_top_commit_is_gone_the_graph_loads_one_page_more",
        |area| {
            let first = repo_with_a_side_branch_on_top(area, 4000, 400);
            let second_area = area.join("b");
            fs::create_dir_all(&second_area).unwrap();
            let second = fixture_repo(&second_area);
            let canonical = |path: &Path| {
                ctrlgit_core::git::discover::canonical_path(path)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            };
            let config = CtrlGitConfig {
                initial_load_commits: 100,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&first, config);
            d.settle();
            let row_h = crate::graph::canvas::ROW_HEIGHT;
            d.step(vec![Event::PointerMoved(pos2(
                VIEWPORT.x / 2.0,
                VIEWPORT.y / 2.0,
            ))]);
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while d.app.graph_state.current_scroll_y < 200.0 * row_h {
                assert!(std::time::Instant::now() < deadline, "did not scroll");
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -400.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                std::thread::sleep(Duration::from_millis(5));
            }
            d.settle_until_still();
            let loaded = d.app.repo_state.as_ref().unwrap().rows.len();
            let top = d
                .app
                .graph_state
                .top_row(d.app.repo_state.as_ref().unwrap());
            eprintln!("left with {loaded} rows, {top:?} at the top");

            d.app.open_repository(canonical(&second));
            d.run_until("the second repository", |app| {
                app.repo_root == canonical(&second) && app.repo_state.is_some()
            });
            d.settle_until_still();
            // The commits at the top of the graph go while away.
            git(&first, &["branch", "-D", "-q", "side"]);
            d.app.open_repository(canonical(&first));
            d.run_until("back to the first", |app| {
                app.repo_root == canonical(&first)
                    && app.repo_state.as_ref().is_some_and(|r| r.rows.len() > 1)
                    && !app.is_refreshing
            });
            for _ in 0..400 {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(5));
            }
            let repo = d.app.repo_state.as_ref().unwrap();
            assert!(
                repo.rows.len() <= loaded + 500,
                "{} rows loaded (has_more {}) for a commit at the top that is gone; {loaded} when left",
                repo.rows.len(),
                repo.has_more
            );
        }
    );
}

/// Review 2026-11-18, M11: a commit selected near the end of the loaded rows stays selected,
/// with its own details, when commits arrive on top of HEAD from outside (a pull, a commit in a
/// terminal): it still exists, only further down. The full read of `commit_limit` rows left it
/// past the rows, HEAD moved, so `follow_vanished_selection` took it for gone and selected the
/// row now in its place, another commit.
#[test]
fn e2e_a_deep_selection_stays_on_its_commit_when_commits_arrive_on_top() {
    run_isolated!(
        "e2e_a_deep_selection_stays_on_its_commit_when_commits_arrive_on_top",
        |area| {
            let repo = line_repo(area, 3000, &[]);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let rows = app_rows(&d);
            let target = rows[960].0.clone();
            let at = scroll_to_row(&mut d, &target);
            d.click(at);
            wait_detail(&mut d, &target);
            d.run_until("settled", settled);
            let index = app_rows(&d).iter().position(|(h, _)| *h == target).unwrap();
            let past = loaded(&d) - index;
            // As many commits on HEAD as there are rows below it, and a few more (a pull).
            let mut s = String::new();
            for i in 0..past + 5 {
                s.push_str(&commit_cmd(
                    "main",
                    900_000 + i,
                    BASE_DATE + 10_000_000 + 60 * i as i64,
                    &format!("pulled {i}"),
                ));
                if i == 0 {
                    s.push_str("from refs/heads/main^0\n");
                }
                s.push('\n');
            }
            fast_import(&repo, &s);
            d.app.refresh_incremental();
            d.run_until("the new commits", |app| {
                settled(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.rows
                            .first()
                            .is_some_and(|row| row.subject.starts_with("pulled"))
                    })
            });
            d.settle();
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([target.clone()]),
                "the commit selected ({}) is still in the history",
                &target[..7]
            );
            assert_eq!(
                detail_hash(&d),
                Some(target.clone()),
                "details of another commit"
            );
        }
    );
}

/// Review 2026-11-18, M11: the selected commit's branch deleted, deep in the history, the
/// commit left with no ref: the row in its place is selected and shown, the graph is git log
/// (`USER_GUIDE.md`). With more history to load and HEAD unchanged, `follow_vanished_selection`
/// took a commit missing from the new rows for "past the rows loaded", even one well inside
/// them: the deleted commit stayed selected and shown in the details.
#[test]
fn e2e_deleting_the_branch_of_a_deep_selected_commit_selects_the_row_in_its_place() {
    run_isolated!(
        "e2e_deleting_the_branch_of_a_deep_selected_commit_selects_the_row_in_its_place",
        |area| {
            let repo = merges_repo(area, 3000);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let expected = git_log_rows(&repo, &[]);
            let topic: Vec<String> = git_stdout(&repo, &["rev-list", "topic", "^main"])
                .lines()
                .map(str::to_string)
                .collect();
            // A topic commit past the first page.
            let target = expected
                .iter()
                .skip(1100)
                .find(|(h, _)| topic.contains(h))
                .unwrap()
                .0
                .clone();
            let at = scroll_to_row(&mut d, &target);
            d.click(at);
            wait_detail(&mut d, &target);
            d.run_until("settled", settled);
            let index = app_rows(&d).iter().position(|(h, _)| *h == target).unwrap();
            git(&repo, &["branch", "-q", "-D", "topic"]);
            d.app.refresh_incremental();
            d.run_until("topic gone", |app| {
                settled(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.iter().all(|row| row.hash != target))
            });
            d.settle();
            let expected = git_log_rows(&repo, &[]);
            assert_prefix_of_git(&d, &expected, "after the delete");
            let rows = app_rows(&d);
            let sel = d
                .app
                .selected_hashes
                .iter()
                .next()
                .cloned()
                .unwrap_or_default();
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([rows[index].0.clone()]),
                "the row in its place ({index}); selected row {:?}, subject {:?}, target subject {:?}",
                rows.iter().position(|(h, _)| *h == sel),
                git_stdout(&repo, &["log", "-1", "--format=%s %ct", &sel]),
                git_stdout(&repo, &["log", "-1", "--format=%s %ct", &target]),
            );
            wait_detail(&mut d, &rows[index].0);
        }
    );
}

/// Review 2026-11-18, B16: the commit menu of a row far down offers "Edit commit message..."
/// exactly when git says the commit is in HEAD's history (`git merge-base --is-ancestor`): a
/// topic commit in a later page is not. `is_ancestor` answers `None` for a row whose HEAD walk
/// reaches past the loaded rows, and the menu offered the rewrite entries on `!= Some(false)`;
/// git is now asked once when the menu opens.
#[test]
fn e2e_the_menu_of_a_deep_row_knows_whether_it_is_on_head() {
    run_isolated!(
        "e2e_the_menu_of_a_deep_row_knows_whether_it_is_on_head",
        |area| {
            let repo = merges_repo(area, 3000);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let expected = git_log_rows(&repo, &[]);
            let topic: Vec<String> = git_stdout(&repo, &["rev-list", "topic", "^main"])
                .lines()
                .map(str::to_string)
                .collect();
            let deep_topic = expected
                .iter()
                .skip(1400)
                .find(|(h, _)| topic.contains(h))
                .unwrap()
                .0
                .clone();
            let deep_main = expected
                .iter()
                .skip(1400)
                .find(|(h, _)| !topic.contains(h))
                .unwrap()
                .0
                .clone();
            for target in [deep_topic, deep_main] {
                let at = scroll_to_row(&mut d, &target);
                d.run_until("settled", settled);
                d.settle();
                let at = d
                    .commit_row(&target[..7], &subject_of(&d, &target))
                    .unwrap_or(at);
                d.click_with(at, PointerButton::Secondary);
                d.run_until("git's answer for the menu", |app| {
                    app.graph_state
                        .on_head_from_git
                        .borrow()
                        .values()
                        .all(|answer| answer.get().is_some())
                });
                d.settle();
                let on_head =
                    git_output_ok(&repo, &["merge-base", "--is-ancestor", &target, "HEAD"]);
                assert_eq!(
                    d.has("\u{E3B4} Edit commit message..."),
                    on_head,
                    "{}: on HEAD's branch per git: {on_head}",
                    &target[..7]
                );
                d.key(Key::Escape, Modifiers::NONE);
            }
        }
    );
}

/// Review 2026-11-18, B17: switching to another repository and back, scrolled past the first
/// 1 000 rows with a commit selected: the same commit at the top, the rows git log, and the
/// commit still selected with its details, as GUIs with tabs keep it (Matteo's choice). The
/// switch cleared the selection, which `RepoView` did not keep.
#[test]
fn e2e_back_on_a_repository_deep_in_its_history_the_same_commit_is_selected() {
    run_isolated!(
        "e2e_back_on_a_repository_deep_in_its_history_the_same_commit_is_selected",
        |area| {
            let repo = line_repo(area, 4000, &[]);
            let other_area = area.join("b");
            fs::create_dir_all(&other_area).unwrap();
            let other = fixture_repo(&other_area);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let expected = git_log_rows(&repo, &[]);
            let target = expected[1700].0.clone();
            let at = scroll_to_row(&mut d, &target);
            d.click(at);
            wait_detail(&mut d, &target);
            d.run_until("settled", settled);
            d.settle_until_still();
            let top = d.app.graph_state.current_scroll_y;
            let canonical = |p: &Path| canonical_path(p).unwrap().to_string_lossy().into_owned();
            d.app.open_repository(canonical(&other));
            d.run_until("other", |app| {
                app.repo_root == canonical(&other) && app.repo_state.is_some()
            });
            d.settle_until_still();
            d.app.open_repository(canonical(&repo));
            d.run_until("back", |app| {
                app.repo_root == canonical(&repo) && settled(app)
            });
            d.settle_until_still();
            assert_prefix_of_git(&d, &expected, "back");
            assert_eq!(d.app.graph_state.current_scroll_y, top, "the same place");
            assert!(
                d.commit_row(&target[..7], &subject_of(&d, &target))
                    .is_some(),
                "the commit selected is in view again"
            );
            // What a tab in other GUIs keeps too: the selection and its details.
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([target.clone()]),
                "the selection left there"
            );
            wait_detail(&mut d, &target);
        }
    );
}

/// While *File in Use* waits for an answer (a checkout is stopped on it), the graph's keys
/// do not act behind it: Delete does not ask to drop the selected commit, ↓ does not move the
/// selection (review 2026-11-25, M18).
#[test]
fn fd_file_in_use_keeps_the_graph_keys() {
    run_isolated!("fd_file_in_use_keeps_the_graph_keys", |area| {
        let repo = super::rewrite::drop_fixture(area);
        let mut d = Driver::open(&repo);
        super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
        let selected = d.app.selected_hashes.clone();
        let endpoint = d.app.askpass.as_ref().expect("askpass").endpoint().clone();
        let asked = std::thread::spawn(move || {
            ctrlgit_core::askpass::ask_in_command(
                &endpoint,
                "Unlink of file 'dir/b.txt' failed. Should I try again?",
                None,
                Some("1"),
            )
            .expect("asked")
        });
        d.run_until("the dialog", |app| app.askpass_dialog.is_some());
        d.settle();
        d.key(Key::Delete, Modifiers::NONE);
        d.settle();
        let drop_asked = d.app.prompt_modal.is_some();
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.settle();
        let moved = d.app.selected_hashes != selected;
        d.key(Key::Escape, Modifiers::NONE);
        assert_eq!(asked.join().unwrap(), None);
        assert!(
            !drop_asked && !moved,
            "behind File in Use: Delete asked to drop = {drop_asked}, ↓ moved the selection = {moved}"
        );
        // Answered, the keys are the graph's again.
        d.settle();
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.settle();
        assert_ne!(
            d.app.selected_hashes, selected,
            "↓ after the dialog moves the selection"
        );
    });
}

/// *Copy Commit Message* copies the whole message, subject and body; *Copy Subject* beside it
/// copies the first line; each says what it copied. The entry that opens the commit's first
/// file says so, not "in Stage" (interface review 0.33, B3).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_commit_menu__e2e_copy_commit_message_copies_the_whole_message() {
    run_isolated!(
        "graph_commit_menu__e2e_copy_commit_message_copies_the_whole_message",
        |area| {
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "Third subject",
                    "-m",
                    "The body\nof two lines",
                ],
            );
            let mut d = Driver::open(&repo);
            d.settle();

            d.context_click_label("Third subject");
            d.settle();
            assert!(
                d.has("\u{E23A} Open First Changed File"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("\u{E23A} View Diff in Stage"));
            d.click_label("\u{E1CA} Copy Commit Message");
            d.run_until("the message copied", |app| {
                status_text(app) == "Copied the commit message"
            });
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some("Third subject\n\nThe body\nof two lines")
            );

            d.context_click_label("Third subject");
            d.settle();
            d.click_label("\u{E1CA} Copy Subject");
            d.settle();
            assert_eq!(d.copied.as_deref(), Some("Third subject"));
            assert_eq!(status_text(&d.app), "Copied the commit subject");
        }
    );
}

/// The graph's column menu names what it does: *Reset Columns* gives back the widths and shows
/// the columns turned off (interface review 0.33, B3).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_columns__e2e_reset_columns_shows_the_columns_turned_off() {
    run_isolated!(
        "graph_columns__e2e_reset_columns_shows_the_columns_turned_off",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            d.app.graph_state.show_author = false;
            d.settle();
            assert!(!d.has("AUTHOR"), "{:?}", d.visible_labels());
            d.context_click_label("GRAPH");
            d.settle();
            assert!(!d.has("Reset Column Widths"));
            d.click_label("Reset Columns");
            d.settle();
            assert!(d.has("AUTHOR"), "{:?}", d.visible_labels());
        }
    );
}

/// With several commits selected, the menu on one of them offers only what acts on them all,
/// Cherry-Pick, Revert, Squash and Copy Hashes first; the single-commit entries, which would act
/// on the row clicked, are gone. Squash opens the rebase editor with the newer commits melded
/// into the oldest, and asks for commits next to each other (interface review 0.33, B5).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_commit_menu__e2e_several_commits_selected_offer_only_what_acts_on_them_all() {
    run_isolated!(
        "graph_commit_menu__e2e_several_commits_selected_offer_only_what_acts_on_them_all",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "third"]);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "fourth"]);
            let rev = |name: &str| git_stdout(&repo, &["rev-parse", name]).trim().to_string();
            let mut d = Driver::open(&repo);
            d.settle();
            d.app.selected_hashes = ["HEAD", "HEAD~1", "HEAD~2"]
                .iter()
                .map(|r| rev(r))
                .collect();
            d.settle();
            d.context_click_label("third");
            d.settle();
            let several = [
                "\u{E830} Cherry-Pick 3 commit(s)...",
                "\u{E08A} Revert 3 commit(s)",
                "\u{E466} Squash 3 Commits...",
                "\u{E1CA} Copy 3 Commit Hashes",
            ];
            for entry in several {
                assert!(d.has(entry), "{entry}: {:?}", d.visible_labels());
            }
            for single in [
                "\u{E182} Check Out Commit (Detached HEAD)",
                "\u{E038} Reset 'main' to Here",
                "\u{E0A0} Compare with HEAD",
                "\u{E1CA} Copy Commit Hash (SHA)",
                "\u{E1CA} Copy Commit Message",
                "\u{E3D4} Create Branch Here…",
                "\u{E3B4} Edit commit message...",
            ] {
                assert!(
                    !d.has(single),
                    "{single} acts on one commit: {:?}",
                    d.visible_labels()
                );
            }
            // The entries for all of them come first.
            assert!(
                text_rect(&d, several[0]).top() < text_rect(&d, "\u{E4A6} Drop 3 Commits...").top()
            );
            assert_eq!(d.enabled(several[2]), Some(true), "three commits in a row");

            d.click_label(several[3]);
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some(format!("{}\n{}\n{}", rev("HEAD"), rev("HEAD~1"), rev("HEAD~2")).as_str())
            );
            assert_eq!(status_text(&d.app), "Copied 3 commit hashes");

            d.context_click_label("third");
            d.settle();
            d.click_label(several[2]);
            d.run_until("the rebase editor", |app| app.rebase_editor.is_some());
            d.settle();
            let editor = d.app.rebase_editor.as_ref().expect("the editor");
            let actions: Vec<(String, ctrlgit_core::interactive_rebase::RebaseAction)> = editor
                .rows
                .iter()
                .map(|row| (row.commit.hash.clone(), row.action))
                .collect();
            use ctrlgit_core::interactive_rebase::RebaseAction::{Pick, Squash};
            assert_eq!(
                actions,
                [
                    (rev("HEAD"), Squash),
                    (rev("HEAD~1"), Squash),
                    (rev("HEAD~2"), Pick)
                ],
                "the newer two melded into the oldest"
            );
            d.app.rebase_editor = None;
            d.settle();

            // Two commits apart: nothing to squash them into but what is between.
            d.app.selected_hashes = ["HEAD", "HEAD~2"].iter().map(|r| rev(r)).collect();
            d.settle();
            d.context_click_label("fourth");
            d.settle();
            assert_eq!(d.enabled("\u{E466} Squash 2 Commits..."), Some(false));
            assert!(d.has("\u{E0A0} Compare these two commits"));
        }
    );
}

/// More rows than the limit can be loaded: a commit dated long before its parent brings the ones
/// between. A page that reads the history again counted from the limit, and took rows away.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_load_more__a_page_read_again_adds_to_the_rows_there_are() {
    run_isolated!(
        "graph_load_more__a_page_read_again_adds_to_the_rows_there_are",
        |area| {
            let repo = area.join("history");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            let mut stream = String::new();
            let mut commit = |branch: &str, mark: usize, date: usize, from: &str| {
                stream.push_str(&format!(
                    "commit refs/heads/{branch}\nmark :{mark}\n\
                     committer E2E <e2e@example.invalid> {date} +0000\ndata 1\nx\n{from}\n"
                ));
            };
            for at in 1..=400 {
                commit("main", at, 1_700_000_000 + 60 * at, "");
            }
            // On the last commit, and dated as the 250th before it.
            commit("late", 401, 1_700_000_000 + 60 * 150 + 30, "from :400\n");
            let mut import = Command::new("git")
                .args(["fast-import", "--quiet"])
                .current_dir(&repo)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .expect("start git fast-import");
            use std::io::Write;
            let mut stdin = import.stdin.take().expect("its input");
            stdin
                .write_all(stream.as_bytes())
                .expect("write the history");
            drop(stdin);
            assert!(import.wait().expect("git fast-import").success());
            fs::write(repo.join("a.txt"), "changed\n").expect("a change");
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.only_refreshes_asked_for();
            d.settle();
            let loaded = graph_hashes(&d.app).len();
            assert_eq!((loaded, d.app.commit_limit), (251, 50));
            // Nor are more and more asked for by the refreshes that find them where they were.
            d.app.refresh_state();
            d.run_until("a refresh", |app| !app.is_refreshing);
            assert_eq!(graph_hashes(&d.app).len(), loaded);
            assert_eq!(d.app.commit_limit, 50);
            // The rows cannot be gone on from: they are read again.
            d.app.repo_state.as_mut().expect("read").history = None;
            d.app.load_more_commits(20);
            d.run_until("the rows read again", |app| {
                !app.is_refreshing && !app.pending_full_refresh
            });
            assert_eq!(graph_hashes(&d.app).len(), loaded + 20);
        }
    );
}

/// A page of commits comes while the repository is being read again, for as many rows as there were
/// before it: the rows it brought stay.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_load_more__a_refresh_that_crosses_a_page_takes_no_rows_away() {
    run_isolated!(
        "graph_load_more__a_refresh_that_crosses_a_page_takes_no_rows_away",
        |area| {
            let repo = long_history_repo(area);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..test_config()
            };
            // Few commits read ahead, for a page to be one.
            ctrlgit_core::repo::set_history_lookahead(2);
            let mut d = Driver::open_with_config(&repo, config);
            d.only_refreshes_asked_for();
            d.settle();
            assert_eq!(graph_hashes(&d.app).len(), 50);
            d.app.load_more_commits(60);
            let answers =
                std::mem::replace(&mut d.app.refresh_rx, crossbeam_channel::unbounded().1);
            d.app.refresh_state();
            d.run_until("the page", |app| graph_hashes(app).len() == 110);
            d.app.refresh_rx = answers;
            let mut fewest = usize::MAX;
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while d.app.is_refreshing || d.app.pending_full_refresh {
                assert!(std::time::Instant::now() < deadline, "never read");
                d.step(Vec::new());
                fewest = fewest.min(graph_hashes(&d.app).len());
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!((fewest, graph_hashes(&d.app).len()), (110, 110));
        }
    );
}
