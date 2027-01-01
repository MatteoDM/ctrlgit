//! What a refresh keeps of the graph (`repo.refresh`, `crates/ctrlgit-core/src/rows.rs`): the rows and
//! the lines of a history that did not move, the commits of one that did, and the view of either.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::commit_search::{all_read, filter_by, git_line, selected, subjects};
use super::*;
use crate::graph::ROW_HEIGHT;
use ctrlgit_core::rows::Rows;
use std::sync::{Arc, Weak};

/// `main` with 700 commits, 50 of them loaded, and only the refreshes a test asks for.
fn opened(area: &Path) -> (PathBuf, Driver) {
    let repo = long_history_repo(area);
    let config = CtrlGitConfig {
        initial_load_commits: 50,
        repository_refresh_interval_seconds: 3600,
        ..test_config()
    };
    let mut d = Driver::open_with_config(&repo, config);
    d.only_refreshes_asked_for();
    all_read(&mut d);
    (repo, d)
}

fn rows(d: &Driver) -> Rows {
    (d.app.repo_state.as_ref()).map_or_else(Rows::default, |repo| repo.rows.clone())
}

fn page(d: &mut Driver, count: usize) {
    d.app.load_more_commits(count);
    all_read(d);
}

fn refresh(d: &mut Driver) {
    d.app.refresh_state();
    all_read(d);
}

/// A commit made in a terminal, of nothing, dated after them all.
fn commit_elsewhere(repo: &Path, subject: &str) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["commit", "-q", "--allow-empty", "-m", subject])
        .env("GIT_COMMITTER_DATE", "@2100000000 +0000")
        .output()
        .expect("run git");
    assert!(out.status.success(), "{out:?}");
    head_hash(repo)
}

/// After a stage the graph has the very rows, lines and answers it had, the pages loaded included, and
/// the page on its way to them still comes.
#[test]
fn repo_refresh__e2e_a_stage_keeps_the_rows_the_lines_and_the_page_on_its_way() {
    run_isolated!(
        "repo_refresh__e2e_a_stage_keeps_the_rows_the_lines_and_the_page_on_its_way",
        |area| {
            let (repo, mut d) = opened(area);
            page(&mut d, 200);
            let before = rows(&d);
            assert_eq!(before.len(), 250);
            let made = |d: &Driver| {
                let graph = &d.app.graph_state;
                (graph.full_layouts_here, d.app.graph_rows_epoch)
            };
            let was = made(&d);
            git(&repo, &["add", "-A"]);
            refresh(&mut d);
            assert!(rows(&d).same_history(&before));
            assert_eq!(rows(&d).as_ptr(), before.as_ptr(), "the list itself");
            assert_eq!(made(&d), was, "nothing laid out again");
            let staged = |app: &CtrlGitApp| {
                (app.repo_state.as_ref()).is_some_and(|repo| !repo.working.staged.is_empty())
            };
            assert!(staged(&d.app), "the changes are read");

            // A page asked for, and a refresh right after it: both are answered.
            d.app.load_more_commits(100);
            d.app.refresh_state();
            all_read(&mut d);
            assert_eq!(rows(&d).len(), 350);
            assert!(rows(&d).same_history(&before));
            assert_eq!(made(&d), (was.0, was.1 + 1), "a page more");
            let git_has = git_stdout(&repo, &["log", "--format=%H", "-350"]);
            assert_eq!(graph_hashes(&d.app), git_has.lines().collect::<Vec<_>>());
        }
    );
}

/// *Refresh Repository* reads every commit again from its object, a still history too, also when it is
/// asked with a refresh under way.
#[test]
fn repo_refresh__e2e_f5_reads_all_again_though_nothing_moved() {
    run_isolated!(
        "repo_refresh__e2e_f5_reads_all_again_though_nothing_moved",
        |area| {
            let (_, mut d) = opened(area);
            page(&mut d, 100);
            let read_again = |d: &Driver, before: &Rows| {
                let now = rows(d);
                let same = |(a, b): (&Arc<Row>, &Arc<Row>)| a.hash == b.hash;
                assert!(now.len() == before.len() && now.iter().zip(before).all(same));
                assert!(!now.same_history(before));
                now.iter().zip(before).all(|(a, b)| !Arc::ptr_eq(a, b))
            };
            let before = rows(&d);
            d.key(Key::F5, Modifiers::NONE);
            all_read(&mut d);
            assert!(read_again(&d, &before));

            let before = rows(&d);
            d.app.refresh_state();
            d.app.refresh_asked();
            all_read(&mut d);
            assert!(read_again(&d, &before));
            // And only that once.
            let before = rows(&d);
            refresh(&mut d);
            assert!(rows(&d).same_history(&before));
        }
    );
}

/// A commit that comes is read, and those the graph had are the same ones, not a second copy.
#[test]
fn repo_refresh__e2e_the_commits_shown_are_not_kept_twice() {
    run_isolated!(
        "repo_refresh__e2e_the_commits_shown_are_not_kept_twice",
        |area| {
            let (repo, mut d) = opened(area);
            page(&mut d, 300);
            let before = rows(&d);
            let made = commit_elsewhere(&repo, "came");
            d.app.refresh_incremental();
            all_read(&mut d);
            let now = rows(&d);
            assert_eq!(now[0].hash, made);
            assert_eq!(now.len(), before.len(), "as many as were asked for");
            assert!((now[1..].iter().zip(&before)).all(|(now, was)| Arc::ptr_eq(now, was)));
        }
    );
}

/// The rows of a repository left past its first page are nobody's: not of a refresh that was still
/// reading them either. One left at its first page is ready when it is gone back to.
#[test]
fn repo_switch_tab__e2e_a_repository_left_deep_down_keeps_no_commit_in_memory() {
    run_isolated!(
        "repo_switch_tab__e2e_a_repository_left_deep_down_keeps_no_commit_in_memory",
        |area| {
            let (repo, mut d) = opened(area);
            let other_area = area.join("b");
            fs::create_dir_all(&other_area).expect("a folder");
            let other = fixture_repo(&other_area);
            let held =
                |d: &Driver| -> Vec<Weak<Row>> { rows(d).iter().map(Arc::downgrade).collect() };
            let alive =
                |held: &[Weak<Row>]| held.iter().filter(|row| row.strong_count() > 0).count();
            let to = |d: &mut Driver, repo: &Path| {
                d.app.open_repository(repo.to_string_lossy().to_string());
                let root = canonical_path(repo).expect("its path");
                d.run_until("the other tab", move |app| {
                    Path::new(&app.repo_root) == root && app.repo_state.is_some()
                });
                d.only_refreshes_asked_for();
                all_read(d);
            };
            // At the first page it stays ready.
            let first = held(&d);
            to(&mut d, &other);
            assert_eq!(alive(&first), first.len());
            to(&mut d, &repo);
            assert_eq!(alive(&first), first.len(), "and is shown again as it was");

            page(&mut d, 400);
            let deep = held(&d);
            assert_eq!(deep.len(), 450);
            // Every commit read again, and the tab left meanwhile.
            commit_elsewhere(&repo, "came");
            d.app.refresh_state();
            to(&mut d, &other);
            d.run_until("the commits let go", |_| alive(&deep) == 0);
            // Read again there, and left without a read under way.
            to(&mut d, &repo);
            page(&mut d, 100);
            let deep = held(&d);
            to(&mut d, &other);
            d.run_until("the commits let go", |_| alive(&deep) == 0);
        }
    );
}

/// The commit at the top of the view, and where its row starts from there.
fn top(d: &Driver) -> (String, f32) {
    let repo = d.app.repo_state.as_ref().expect("read");
    d.app.graph_state.top_row(repo).expect("a commit on top")
}

fn scroll_to(d: &mut Driver, y: f32) {
    d.app.graph_state.pending_scroll_y = Some(y);
    d.settle_until_still();
}

/// Commits that come above those in view leave them where they are; a view at the top stays there, and
/// shows them.
#[test]
fn graph_show__e2e_commits_that_come_leave_those_in_view_where_they_are() {
    run_isolated!(
        "graph_show__e2e_commits_that_come_leave_those_in_view_where_they_are",
        |area| {
            let (repo, mut d) = opened(area);
            page(&mut d, 200);
            scroll_to(&mut d, 60.0 * ROW_HEIGHT + 9.0);
            let (was, y) = (top(&d), d.app.graph_state.current_scroll_y);
            for n in 0..3 {
                commit_elsewhere(&repo, &format!("came {n}"));
            }
            d.app.refresh_incremental();
            // Not in one frame somewhere else on the way.
            while d.app.is_refreshing {
                d.step(Vec::new());
                assert_eq!(top(&d), was);
            }
            d.settle_until_still();
            assert_eq!(top(&d), was);
            assert_eq!(d.app.graph_state.current_scroll_y, y + 3.0 * ROW_HEIGHT);

            // The row of the changes goes with the commit that saves them.
            git(&repo, &["add", "-A"]);
            commit_elsewhere(&repo, "saved");
            refresh(&mut d);
            assert!(!d.app.graph_state.last_has_wip);
            assert_eq!(top(&d), was);

            // The commit on top is one rewritten: the ones after it stay.
            scroll_to(&mut d, 2.0 * ROW_HEIGHT);
            let below = rows(&d)[4].hash.clone();
            let place = |d: &Driver| {
                let at = rows(d).iter().position(|row| row.hash == below);
                at.expect("still there") as f32 * ROW_HEIGHT - d.app.graph_state.current_scroll_y
            };
            let was = place(&d);
            git(&repo, &["reset", "-q", "--soft", "HEAD~3"]);
            for n in 0..5 {
                commit_elsewhere(&repo, &format!("rewritten {n}"));
            }
            refresh(&mut d);
            assert_eq!(place(&d), was);

            // With the graph not on screen, whatever comes and however often.
            let was = top(&d);
            d.app.active_tab = AppTab::Compare;
            d.settle();
            for n in 0..3 {
                commit_elsewhere(&repo, &format!("unseen {n}"));
                refresh(&mut d);
            }
            d.app.active_tab = AppTab::Graph;
            d.settle_until_still();
            assert_eq!(top(&d), was);

            // At the top, the new ones are seen.
            scroll_to(&mut d, 0.0);
            let made = commit_elsewhere(&repo, "seen");
            refresh(&mut d);
            assert_eq!(d.app.graph_state.current_scroll_y, 0.0);
            assert_eq!(top(&d).0, made);
        }
    );
}

/// The first change of a clean tree, and the last one that goes: the files are listed at once, and the
/// graph is drawn as it was until a thread has laid its rows out again, never the window. The commits in
/// view and the one selected stay where they are.
#[test]
fn graph_lanes__e2e_the_row_of_the_changes_comes_and_goes_with_the_window_free() {
    run_isolated!(
        "graph_lanes__e2e_the_row_of_the_changes_comes_and_goes_with_the_window_free",
        |area| {
            let (repo, mut d) = opened(area);
            git(&repo, &["reset", "-q", "--hard"]);
            git(&repo, &["clean", "-fdq"]);
            refresh(&mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 60.0 * ROW_HEIGHT + 9.0);
            let chosen = rows(&d)[70].hash.clone();
            d.app.select_commit_in_graph(chosen.clone());
            d.settle_until_still();
            let was = top(&d);
            let before = rows(&d);
            let here = |d: &Driver| {
                let graph = &d.app.graph_state;
                (graph.full_layouts_here, graph.pages_laid_out_here)
            };
            assert_eq!(here(&d), (0, 0));
            let file = repo.join("first.txt");
            // At the top, where that row is, it says so until it goes.
            scroll_to(&mut d, 0.0);
            fs::write(&file, "x\n").expect("write");
            refresh(&mut d);
            assert!(d.has(": Uncommitted changes (1 file modified)"));
            fs::remove_file(&file).expect("remove");
            d.app.refresh_state();
            d.run_until("the files", |app| {
                (app.repo_state.as_ref()).is_some_and(|repo| repo.changes == 0)
            });
            assert!(d.app.graph_state.last_has_wip);
            assert!(
                d.has(": No changes") && !d.has("+0"),
                "{:?}",
                d.visible_labels()
            );
            // With a commit being written too: there is nothing left for it.
            let under_way = d.app.graph_state.lines_under_way.as_mut().expect("asked");
            let held = std::mem::replace(&mut under_way.answer, crossbeam_channel::never());
            d.app.inspector_state.commit_message = "Being written".into();
            d.step(Vec::new());
            assert!(d.has(": No changes"), "{:?}", d.visible_labels());
            d.app.inspector_state.commit_message.clear();
            let under_way = d.app.graph_state.lines_under_way.as_mut();
            under_way.expect("still asked").answer = held;
            all_read(&mut d);
            assert!(!d.has(": No changes"));
            scroll_to(&mut d, 60.0 * ROW_HEIGHT + 9.0);
            // By the look the app has by itself, and by the whole refresh of an action.
            for whole in [false, true] {
                for comes in [true, false] {
                    match comes {
                        true => fs::write(&file, "x\n").expect("write"),
                        false => fs::remove_file(&file).expect("remove"),
                    }
                    match whole {
                        true => d.app.refresh_state(),
                        false => d.app.refresh_incremental(),
                    }
                    let changes = usize::from(comes);
                    d.run_until("the files", |app| {
                        (app.repo_state.as_ref()).is_some_and(|repo| repo.changes == changes)
                    });
                    // The very frame that lists them, the lines kept back.
                    let under_way = d.app.graph_state.lines_under_way.as_mut();
                    let none = crossbeam_channel::never();
                    let held = std::mem::replace(&mut under_way.expect("asked").answer, none);
                    for _ in 0..3 {
                        let graph = &d.app.graph_state;
                        assert_eq!(graph.last_has_wip, !comes, "as it was drawn");
                        assert_eq!(graph.layouts.len(), before.len() + usize::from(!comes));
                        assert_eq!(top(&d), was, "whole {whole}, comes {comes}");
                        d.step(Vec::new());
                    }
                    let under_way = d.app.graph_state.lines_under_way.as_mut();
                    under_way.expect("still asked").answer = held;
                    while d.app.graph_state.lines_under_way.is_some() {
                        d.step(Vec::new());
                        assert_eq!(top(&d), was, "whole {whole}, comes {comes}");
                    }
                    d.settle_until_still();
                    assert_eq!(d.app.graph_state.last_has_wip, comes);
                    assert_eq!(top(&d), was, "whole {whole}, comes {comes}");
                    assert_eq!(selected(&d.app), Some(chosen.clone()));
                    assert_eq!(rows(&d).as_ptr(), before.as_ptr(), "the list itself");
                    assert_eq!(here(&d), (0, 0), "never on the window's thread");
                }
            }
        }
    );
}

/// The row of the changes comes while the view is on its way to a commit: it ends on that one.
#[test]
fn graph_lanes__e2e_the_row_that_comes_on_the_way_to_a_commit_does_not_move_its_end() {
    run_isolated!(
        "graph_lanes__e2e_the_row_that_comes_on_the_way_to_a_commit_does_not_move_its_end",
        |area| {
            let (repo, mut d) = opened(area);
            git(&repo, &["reset", "-q", "--hard"]);
            git(&repo, &["clean", "-fdq"]);
            refresh(&mut d);
            page(&mut d, 250);
            let to = rows(&d)[200].hash.clone();
            let mut ends = Vec::new();
            for on_the_way in [false, true] {
                scroll_to(&mut d, 20.0 * ROW_HEIGHT);
                if on_the_way {
                    fs::write(repo.join("first.txt"), "x\n").expect("write");
                    d.app.refresh_incremental();
                    d.run_until("the files", |app| {
                        app.repo_state
                            .as_ref()
                            .is_some_and(|repo| repo.changes == 1)
                    });
                    let under_way = d.app.graph_state.lines_under_way.as_mut();
                    let under_way = under_way.expect("asked");
                    let never = crossbeam_channel::never();
                    let held = std::mem::replace(&mut under_way.answer, never);
                    d.app.graph_state.scroll_to_hash = Some(to.clone());
                    d.step(Vec::new());
                    assert!(d.app.graph_state.target_scroll_y.is_some(), "on its way");
                    let under_way = d.app.graph_state.lines_under_way.as_mut();
                    under_way.expect("still asked").answer = held;
                } else {
                    d.app.graph_state.scroll_to_hash = Some(to.clone());
                }
                all_read(&mut d);
                d.settle_until_still();
                let wip = f32::from(u8::from(d.app.graph_state.last_has_wip));
                assert_eq!(wip == 1.0, on_the_way);
                ends.push((200.0 + wip) * ROW_HEIGHT - d.app.graph_state.current_scroll_y);
            }
            assert_eq!(ends[0], ends[1], "as far from the top");
        }
    );
}

/// *First-Parent History* is turned off with a search asked for at once, and the tab left before either
/// is read: its rows are not those of the whole history, and it is read again on the return.
#[test]
fn graph_first_parent__e2e_a_tab_left_with_the_rows_of_before_is_read_again() {
    run_isolated!(
        "graph_first_parent__e2e_a_tab_left_with_the_rows_of_before_is_read_again",
        |area| {
            let other = area.join("b");
            fs::create_dir_all(&other).expect("a folder");
            let other = fixture_repo(&other);
            let (repo, mut d) = opened(area);
            git(&repo, &["checkout", "-q", "-f", "-b", "merged"]);
            let side = commit_elsewhere(&repo, "aside");
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["merge", "-q", "--no-ff", "-m", "joined", "merged"]);
            git(&repo, &["branch", "-D", "merged"]);
            d.app.set_first_parent_history(true);
            refresh(&mut d);
            let has = |d: &Driver| rows(d).iter().any(|row| row.hash == side);
            assert!(!has(&d));
            d.app.set_first_parent_history(false);
            d.app.graph_search_open = true;
            d.app.search_query = "nothing at all".into();
            d.app.graph_search_filter = false;
            d.app.set_graph_search_filter(true);
            // The repository is read, and the search finds nothing yet.
            let until = std::time::Instant::now() + Duration::from_secs(30);
            let first_parent = |d: &Driver| {
                let repo = d.app.repo_state.as_ref();
                repo.is_none_or(|repo| repo.first_parent)
            };
            while first_parent(&d) || d.app.is_refreshing {
                assert!(std::time::Instant::now() < until, "never read");
                if let Some(search) = &mut d.app.graph_funnel.search {
                    search.say_nothing();
                }
                d.step(Vec::new());
            }
            assert!(!has(&d), "the rows of before");
            assert_eq!(d.app.graph_state.full_layouts_here, 0);
            d.app.close_graph_search();
            d.app.open_repository(other.to_string_lossy().to_string());
            d.only_refreshes_asked_for();
            all_read(&mut d);
            d.app.open_repository(repo.to_string_lossy().to_string());
            d.only_refreshes_asked_for();
            all_read(&mut d);
            assert!(has(&d), "the commit merged is missing");
            assert_eq!(d.app.graph_state.full_layouts_here, 0);
        }
    );
}

/// The history moves while a search has found nothing yet, and the tab is left before the graph is read
/// for it: the rows are those of before, and it is read again on the return.
#[test]
fn repo_switch_tab__e2e_a_commit_that_came_under_a_search_is_there_on_the_return() {
    run_isolated!(
        "repo_switch_tab__e2e_a_commit_that_came_under_a_search_is_there_on_the_return",
        |area| {
            let other = area.join("b");
            fs::create_dir_all(&other).expect("a folder");
            let other = fixture_repo(&other);
            let (repo, mut d) = opened(area);
            d.app.graph_search_open = true;
            d.app.search_query = "nothing at all".into();
            d.app.graph_search_filter = false;
            d.app.set_graph_search_filter(true);
            let came = commit_elsewhere(&repo, "came");
            d.app.refresh_state();
            let until = std::time::Instant::now() + Duration::from_secs(30);
            let head = |d: &Driver| d.app.repo_state.as_ref().and_then(|repo| repo.head.clone());
            while head(&d).as_ref() != Some(&came) || d.app.is_refreshing {
                assert!(std::time::Instant::now() < until, "never read");
                if let Some(search) = &mut d.app.graph_funnel.search {
                    search.say_nothing();
                }
                d.step(Vec::new());
            }
            let has = |d: &Driver| rows(d).iter().any(|row| row.hash == came);
            assert!(!has(&d), "the rows of before");
            d.app.close_graph_search();
            d.app.open_repository(other.to_string_lossy().to_string());
            d.only_refreshes_asked_for();
            all_read(&mut d);
            d.app.open_repository(repo.to_string_lossy().to_string());
            d.only_refreshes_asked_for();
            all_read(&mut d);
            assert!(has(&d), "the commit that came is missing");
        }
    );
}

/// The row of the changes waits for a `HEAD` past the rows loaded: the page that brings it comes with
/// every row laid out again, and the window lays out none.
#[test]
fn graph_lanes__e2e_the_page_that_brings_head_leaves_the_window_free() {
    run_isolated!(
        "graph_lanes__e2e_the_page_that_brings_head_leaves_the_window_free",
        |area| {
            let repo = long_history_repo(area);
            git(&repo, &["branch", "newer"]);
            git(&repo, &["reset", "-q", "--hard", "main~300"]);
            fs::write(repo.join("first.txt"), "x\n").expect("write");
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.only_refreshes_asked_for();
            all_read(&mut d);
            assert!(d.app.graph_state.last_has_wip);
            let line = |d: &Driver| !d.app.graph_state.layouts.to_vec()[0].bottom.is_empty();
            assert!(!line(&d), "HEAD is not loaded");
            page(&mut d, 400);
            let head = head_hash(&repo);
            assert!(rows(&d).iter().any(|row| row.hash == head));
            assert!(line(&d));
            let graph = &d.app.graph_state;
            assert_eq!((graph.full_layouts_here, graph.pages_laid_out_here), (0, 0));
        }
    );
}

/// The menu of a commit goes by the commit it is of, not through the rows: a merge among them says
/// nothing of it (D18).
#[test]
fn graph_commit_menu__looks_only_at_the_parents_of_its_commit() {
    run_isolated!(
        "graph_commit_menu__looks_only_at_the_parents_of_its_commit",
        |area| {
            let (_, mut d) = opened(area);
            let commit = rows(&d)[3].clone();
            assert_eq!(commit.parents.len(), 1);
            // A merge with its id, which only going through the rows would find.
            let repo = d.app.repo_state.as_mut().expect("read");
            let mut merge = Row::clone(&commit);
            merge.parents.push(commit.hash.clone());
            *repo.rows.edit().last_mut().expect("a row") = Arc::new(merge);
            d.app.graph_state.invalidate_cache();
            d.settle();
            d.context_click_label(&commit.subject);
            let reverts: Vec<String> = (d.visible_labels().into_iter())
                .filter(|label| label.contains("Revert 1 commit(s)"))
                .collect();
            assert_eq!(reverts, ["\u{E08A} Revert 1 commit(s)"]);
        }
    );
}

/// The graph on its way to a commit goes to that one, though others come above it meanwhile.
#[test]
fn graph_load_more__e2e_a_way_to_a_commit_ends_there_though_others_come() {
    run_isolated!(
        "graph_load_more__e2e_a_way_to_a_commit_ends_there_though_others_come",
        |area| {
            let (repo, mut d) = opened(area);
            page(&mut d, 250);
            scroll_to(&mut d, 20.0 * ROW_HEIGHT);
            let to = rows(&d)[200].hash.clone();
            for n in 0..12 {
                commit_elsewhere(&repo, &format!("came {n}"));
            }
            // Read, but shown only once the view is on its way.
            let none = crossbeam_channel::unbounded().1;
            let held = std::mem::replace(&mut d.app.refresh_rx, none);
            d.app.refresh_state();
            let until = std::time::Instant::now() + Duration::from_secs(60);
            while held.is_empty() {
                assert!(std::time::Instant::now() < until, "never read");
                std::thread::sleep(Duration::from_millis(1));
            }
            d.app.select_commit_in_graph(to.clone());
            d.app.graph_state.scroll_to_hash = Some(to.clone());
            d.step(Vec::new());
            assert!(d.app.graph_state.target_scroll_y.is_some(), "on its way");
            d.app.refresh_rx = held;
            all_read(&mut d);
            d.settle_until_still();
            let at = rows(&d)
                .iter()
                .position(|row| row.hash == to)
                .expect("there");
            assert_eq!(at, 212);
            let middle = d.app.graph_state.current_scroll_y;
            let wip = f32::from(u8::from(d.app.graph_state.last_has_wip));
            let row = (at as f32 + wip) * ROW_HEIGHT;
            assert!(
                (row - middle) > 200.0 && (row - middle) < 500.0,
                "the row is {} below the top",
                row - middle
            );
            assert_eq!(selected(&d.app), Some(to));
        }
    );
}

/// Closing a search shows the graph as it was, the commits it had among them, and reads none.
#[test]
fn graph_filter_search__e2e_closing_it_reads_no_commit_again() {
    run_isolated!(
        "graph_filter_search__e2e_closing_it_reads_no_commit_again",
        |area| {
            let (_, mut d) = opened(area);
            page(&mut d, 300);
            let before = rows(&d);
            filter_by(&mut d, "\"main 420\"");
            assert_eq!(subjects(&d.app), ["main 420"]);
            d.app.close_graph_search();
            all_read(&mut d);
            assert!(rows(&d).same_history(&before));
            assert!(rows(&d).len() >= before.len());
            assert_eq!(d.app.graph_state.layouts.len(), rows(&d).len() + 1);
        }
    );
}

/// A tag hidden and then deleted hides nothing: the graph the search goes through is the same, and the
/// list stays where it is.
#[test]
fn graph_filter_search__e2e_a_hidden_tag_deleted_leaves_the_list_where_it_is() {
    run_isolated!(
        "graph_filter_search__e2e_a_hidden_tag_deleted_leaves_the_list_where_it_is",
        |area| {
            let (repo, mut d) = opened(area);
            git(&repo, &["tag", "gone", "main~3"]);
            refresh(&mut d);
            d.app.toggle_mute_tag("gone".into());
            all_read(&mut d);
            git(&repo, &["tag", "-d", "gone"]);
            // The read that finds the tag gone is still one with it hidden, and the search is of that.
            d.app.refresh_state();
            d.run_until("the tag gone", |app| {
                !app.is_refreshing && app.muted_tags.is_empty()
            });
            filter_by(&mut d, "main");
            scroll_to(&mut d, 60.0 * ROW_HEIGHT);
            let was = top(&d);
            refresh(&mut d);
            assert!(d.app.repo_state.as_ref().expect("read").scope.is_none());
            assert_eq!(top(&d), was);
            assert_eq!(d.app.graph_funnel.searches_started, 1);
            // Read again whole, it goes back there too.
            d.key(Key::F5, Modifiers::NONE);
            all_read(&mut d);
            d.run_until("the search done again", |app| {
                (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_still())
            });
            d.settle_until_still();
            assert_eq!(top(&d), was);
        }
    );
}

/// A commit asked for by its hash is in the list before the search has gone through the history, and
/// one the graph does not show says so once it has.
#[test]
fn graph_filter_search__e2e_a_commit_outside_the_graph_says_so_at_the_end() {
    run_isolated!(
        "graph_filter_search__e2e_a_commit_outside_the_graph_says_so_at_the_end",
        |area| {
            let (repo, mut d) = opened(area);
            let tree = git_line(&repo, &["rev-parse", "HEAD^{tree}"]);
            let lost = git_line(
                &repo,
                &["commit-tree", &tree, "-p", "HEAD", "-m", "lost work"],
            );
            filter_by(&mut d, &lost[..12]);
            assert_eq!(subjects(&d.app), ["lost work"]);
            let said = |d: &Driver| rows(d)[0].description.clone();
            assert_eq!(said(&d), "Not in the commits the graph shows");
            assert!(
                d.has("1 of 1, not in the graph"),
                "{:?}",
                d.visible_labels()
            );
            // Kept through the next refresh, and brought in by a branch.
            refresh(&mut d);
            assert_eq!(said(&d), "Not in the commits the graph shows");
            git(&repo, &["branch", "found-again", &lost]);
            refresh(&mut d);
            d.run_until("the search brought up to date", |app| {
                (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_done())
                    && app.repo_state.as_ref().is_some_and(|repo| {
                        repo.search
                            .as_ref()
                            .is_some_and(|search| search.outside == 0)
                    })
            });
            assert_ne!(said(&d), "Not in the commits the graph shows");
        }
    );
}

/// The menu of a commit found far below the rows loaded, which the branch checked out already has:
/// moving the branch there would do nothing, and is not offered. Of one ahead of it, it is.
#[test]
fn branch_fast_forward__e2e_is_offered_on_a_commit_found_only_where_the_branch_is_behind_it() {
    run_isolated!(
        "branch_fast_forward__e2e_is_offered_on_a_commit_found_only_where_the_branch_is_behind_it",
        |area| {
            let (repo, mut d) = opened(area);
            let ahead = git_line(&repo, &["rev-parse", "main"]);
            for (branch, offered) in [("main", false), ("old", true)] {
                if branch == "old" {
                    // Its files are the same: only the branch is another.
                    git(&repo, &["checkout", "-q", "-b", "old", "main~690"]);
                    refresh(&mut d);
                }
                filter_by(&mut d, "\"main 42\"");
                let from = d.app.graph_state.on_head_from_git.borrow().len();
                d.context_click_label("main 42");
                d.run_until("git's answers for the menu", |app| {
                    let asked = app.graph_state.on_head_from_git.borrow();
                    asked.values().all(|answer| answer.get().is_some())
                });
                d.settle();
                d.run_until("git's answers for the menu", |app| {
                    let asked = app.graph_state.on_head_from_git.borrow();
                    asked.values().all(|answer| answer.get().is_some())
                });
                d.settle();
                let label = format!("\u{E6A6} Fast-forward '{branch}' to this commit");
                // There all the same, off: gone at git's answer, those under it would move.
                assert_eq!(d.enabled(&label), Some(offered), "{:?}", d.visible_labels());
                // Asked once, however many frames the menu is open.
                let asked = d.app.graph_state.on_head_from_git.borrow().len() - from;
                assert!(asked <= 2, "{asked} questions to git");
                let before = last_git_command_id();
                for _ in 0..5 {
                    d.step(Vec::new());
                }
                assert_eq!(git_commands_since(&repo, before), Vec::<String>::new());
                d.key(Key::Escape, Modifiers::NONE);
                d.app.close_graph_search();
                all_read(&mut d);
            }
            assert_eq!(git_line(&repo, &["rev-parse", "main"]), ahead);
        }
    );
}

/// In a repository whose references are in a *reftable* git reads the history, and a commit shows in
/// the graph as elsewhere: one made here and one made in a terminal, with no F5.
#[test]
fn repo_refresh__e2e_commits_show_by_themselves_in_a_reftable_repository() {
    run_isolated!(
        "repo_refresh__e2e_commits_show_by_themselves_in_a_reftable_repository",
        |area| {
            let repo = area.join("tables");
            let made = Command::new("git")
                .args(["init", "-q", "-b", "main", "--ref-format=reftable"])
                .arg(&repo)
                .status()
                .expect("run git");
            if !made.success() {
                eprintln!("this git has no reftable");
                return;
            }
            git(&repo, &["config", "user.name", "E2E"]);
            git(&repo, &["config", "user.email", "e2e@example.invalid"]);
            fs::write(repo.join("a.txt"), "one\n").expect("write");
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "first"]);
            fs::write(repo.join("a.txt"), "two\n").expect("write");
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            all_read(&mut d);
            assert_eq!(subjects(&d.app), ["first"]);
            // What the app does by itself every few seconds.
            commit_elsewhere(&repo, "of a terminal");
            d.app.refresh_incremental();
            all_read(&mut d);
            assert_eq!(subjects(&d.app), ["of a terminal", "first"]);
            // Its own: the refresh every action ends with.
            git(&repo, &["add", "-A"]);
            refresh(&mut d);
            d.app.run_git_action_async("Commit", |root| {
                ctrlgit_core::git_exec(&root, &["commit", "-qm", "of the window"])
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            });
            d.run_until("the commit", |app| {
                !app.git_action_running() && subjects(app).len() == 3
            });
            assert_eq!(
                subjects(&d.app)[..],
                ["of the window", "of a terminal", "first"]
            );
        }
    );
}

fn subject_of(d: &Driver, hash: &str) -> String {
    let rows = rows(d);
    let row = rows.iter().find(|row| row.hash == hash);
    row.map_or("not loaded".into(), |row| row.subject.clone())
}

/// More commits come than there are rows loaded under the view: as many more are read.
#[test]
fn graph_show__e2e_more_commits_than_the_rows_below_the_view_leave_it_too() {
    run_isolated!(
        "graph_show__e2e_more_commits_than_the_rows_below_the_view_leave_it_too",
        |area| {
            let (repo, mut d) = opened(area);
            page(&mut d, 200);
            scroll_to(&mut d, 180.0 * ROW_HEIGHT);
            let was = top(&d);
            let subject = subject_of(&d, &was.0);
            for k in 0..80 {
                commit_elsewhere(&repo, &format!("came {k}"));
            }
            d.app.refresh_incremental();
            all_read(&mut d);
            d.settle_until_still();
            all_read(&mut d);
            let now = top(&d);
            assert_eq!(now, was, "was {subject}, now {}", subject_of(&d, &now.0));
        }
    );
}

/// The view held by the first commit in it that stays, through moves of every kind.
#[test]
fn graph_show__e2e_the_view_is_held_through_moves_of_every_kind() {
    run_isolated!(
        "graph_show__e2e_the_view_is_held_through_moves_of_every_kind",
        |area| {
            let (repo, mut d) = opened(area);
            page(&mut d, 400);
            let mut seed = 0x9E37_79B9u64;
            let mut next = |n: u64| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed % n
            };
            let mut bad = Vec::new();
            for step in 0..60 {
                let y = (2 + next(120)) as f32 * ROW_HEIGHT + next(28) as f32;
                scroll_to(&mut d, y);
                let y = d.app.graph_state.current_scroll_y;
                let wip = usize::from(d.app.graph_state.last_has_wip);
                let was: Vec<String> = rows(&d).iter().map(|r| r.hash.clone()).collect();
                let first = (y / ROW_HEIGHT) as usize - wip;
                let what = match next(6) {
                    0 => {
                        fs::write(repo.join("w.txt"), format!("{step}")).unwrap();
                        commit_elsewhere(&repo, "came");
                        "a commit, with changes"
                    }
                    1 => {
                        git(&repo, &["add", "-A"]);
                        commit_elsewhere(&repo, "all");
                        "the changes committed"
                    }
                    2 => {
                        git(
                            &repo,
                            &["reset", "-q", "--soft", &format!("HEAD~{}", 1 + next(4))],
                        );
                        "a reset"
                    }
                    3 => {
                        git(
                            &repo,
                            &["reset", "-q", "--hard", &format!("HEAD~{}", 1 + next(4))],
                        );
                        "a hard reset"
                    }
                    4 => {
                        git(
                            &repo,
                            &["reset", "-q", "--soft", &format!("HEAD~{}", 2 + next(6))],
                        );
                        commit_elsewhere(&repo, "squash");
                        "a squash"
                    }
                    _ => {
                        for _ in 0..next(9) {
                            commit_elsewhere(&repo, "many");
                        }
                        "many"
                    }
                };
                if next(3) == 0 {
                    d.app.active_tab = AppTab::Compare;
                    d.settle();
                    refresh(&mut d);
                    refresh(&mut d);
                    d.app.active_tab = AppTab::Graph;
                }
                refresh(&mut d);
                d.settle_until_still();
                let now: Vec<String> = rows(&d).iter().map(|r| r.hash.clone()).collect();
                let wip_now = usize::from(d.app.graph_state.last_has_wip);
                let kept = was[first..]
                    .iter()
                    .enumerate()
                    .find_map(|(past, h)| Some((past, now.iter().position(|n| n == h)?)));
                let Some((past, row)) = kept else { continue };
                let want = ((row + wip_now) as f32 * ROW_HEIGHT + y % ROW_HEIGHT
                    - past as f32 * ROW_HEIGHT)
                    .max(0.0);
                let got = d.app.graph_state.current_scroll_y;
                if (want - got).abs() > 0.6 && was != now {
                    bad.push(format!(
                        "step {step}, {what}: y {y} wip {wip}->{wip_now}, wanted {want}, is {got}"
                    ));
                }
            }
            assert!(bad.is_empty(), "{bad:#?}");
        }
    );
}

/// F5 with a search on reads no commit of the graph: they are read once the search is closed.
#[test]
fn repo_refresh__e2e_f5_with_a_search_on_reads_the_graph_once_it_is_closed() {
    run_isolated!(
        "repo_refresh__e2e_f5_with_a_search_on_reads_the_graph_once_it_is_closed",
        |area| {
            let (_, mut d) = opened(area);
            page(&mut d, 100);
            let before = rows(&d);
            filter_by(&mut d, "\"main 420\"");
            d.key(Key::F5, Modifiers::NONE);
            all_read(&mut d);
            d.run_until("search", |app| {
                (app.graph_funnel.search.as_ref()).is_some_and(|s| s.is_still())
            });
            d.app.close_graph_search();
            all_read(&mut d);
            let now = rows(&d);
            let shared = now
                .iter()
                .zip(&before)
                .filter(|(a, b)| Arc::ptr_eq(a, b))
                .count();
            assert_eq!(
                shared,
                0,
                "{shared} of {} rows are those read before F5",
                now.len()
            );
        }
    );
}

/// A commit lost on the disk is said by each F5, whatever was read of it before.
#[test]
fn repo_refresh__e2e_f5_says_a_commit_is_lost_each_time() {
    run_isolated!(
        "repo_refresh__e2e_f5_says_a_commit_is_lost_each_time",
        |area| {
            let repo = fixture_repo(area);
            for n in 0..6 {
                commit_elsewhere(&repo, &format!("loose {n}"));
            }
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            all_read(&mut d);
            let lost = git_stdout(&repo, &["rev-parse", "HEAD~3"])
                .trim()
                .to_string();
            let object = repo.join(".git/objects").join(&lost[..2]).join(&lost[2..]);
            fs::remove_file(&object).expect("a loose commit");
            let mut said = Vec::new();
            for _ in 0..8 {
                d.key(Key::F5, Modifiers::NONE);
                all_read(&mut d);
                let state = d.app.repo_state.as_ref().unwrap();
                said.push(!state.unread.is_empty());
            }
            assert!(said.iter().all(|said| *said), "F5 said it: {said:?}");
        }
    );
}

/// The disk does not answer for a moment while the graph is scrolled: the rows stay, and the history
/// goes on after them as soon as it does.
#[cfg(unix)]
#[test]
fn repo_refresh__e2e_a_history_unreadable_for_a_moment_does_not_end_there() {
    run_isolated!(
        "repo_refresh__e2e_a_history_unreadable_for_a_moment_does_not_end_there",
        |area| {
            use std::os::unix::fs::PermissionsExt;
            ctrlgit_core::repo::set_history_lookahead(2);
            let (repo, mut d) = opened(area);
            let objects = repo.join(".git/objects");
            let set =
                |mode| fs::set_permissions(&objects, fs::Permissions::from_mode(mode)).unwrap();
            let said = |d: &Driver| {
                let state = d.app.repo_state.as_ref().unwrap();
                (state.has_more || state.rows.len() > 700, state.unread.len())
            };
            set(0o000);
            ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
            page(&mut d, 100);
            set(0o755);
            refresh(&mut d);
            let healed = said(&d);
            git(&repo, &["add", "-A"]);
            refresh(&mut d);
            d.app.refresh_asked();
            all_read(&mut d);
            let f5 = said(&d);
            assert_eq!((healed, f5), ((true, 0), (true, 0)));
        }
    );
}

/// The last page comes while a refresh of a still history is under way.
#[test]
fn repo_refresh__e2e_the_last_page_that_comes_before_the_refresh_ends_the_history() {
    run_isolated!(
        "repo_refresh__e2e_the_last_page_that_comes_before_the_refresh_ends_the_history",
        |area| {
            let (_, mut d) = opened(area);
            d.app.load_more_commits(2_000);
            let none = crossbeam_channel::unbounded().1;
            let held = std::mem::replace(&mut d.app.refresh_rx, none);
            d.app.refresh_state();
            d.run_until("the page", |app| app.more_commits_epoch.is_none());
            let until = std::time::Instant::now() + Duration::from_secs(60);
            while held.is_empty() && std::time::Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
            d.app.refresh_rx = held;
            all_read(&mut d);
            let repo = d.app.repo_state.as_ref().unwrap();
            assert_eq!((repo.rows.len(), repo.has_more), (704, false));
        }
    );
}

/// Pages asked before, during and after refreshes of every kind.
#[test]
fn repo_refresh__e2e_pages_that_cross_refreshes_give_the_history_of_git() {
    run_isolated!(
        "repo_refresh__e2e_pages_that_cross_refreshes_give_the_history_of_git",
        |area| {
            let (repo, mut d) = opened(area);
            for round in 0..12 {
                scroll_to(&mut d, 20.0 * ROW_HEIGHT);
                let was = top(&d);
                match round % 6 {
                    0 => {
                        d.app.load_more_commits(4);
                        d.app.refresh_state();
                    }
                    1 => {
                        d.app.refresh_state();
                        d.app.load_more_commits(4);
                    }
                    2 => {
                        commit_elsewhere(&repo, "a");
                        d.app.load_more_commits(4);
                        d.app.refresh_state();
                    }
                    3 => {
                        d.app.refresh_state();
                        commit_elsewhere(&repo, "b");
                        d.app.load_more_commits(4);
                    }
                    4 => {
                        d.app.load_more_commits(4);
                        d.app.refresh_asked();
                    }
                    _ => {
                        fs::write(
                            repo.join(".mailmap"),
                            format!("Other{round} <e2e@example.invalid>\n"),
                        )
                        .unwrap();
                        d.app.load_more_commits(4);
                        d.app.refresh_state();
                    }
                }
                all_read(&mut d);
                d.settle_until_still();
                refresh(&mut d);
                let n = rows(&d).len();
                let git_has = git_stdout(&repo, &["log", "--format=%H", &format!("-{n}")]);
                assert_eq!(
                    graph_hashes(&d.app),
                    git_has.lines().collect::<Vec<_>>(),
                    "round {round}"
                );
                assert_eq!(d.app.graph_state.hash_to_idx.len(), n);
                assert!(
                    d.app.repo_state.as_ref().unwrap().has_more,
                    "round {round}, {n}"
                );
                assert_eq!(top(&d), was, "round {round}");
            }
        }
    );
}

/// *Find* by a name of `.mailmap`, changed with the history still.
#[test]
fn graph_find__e2e_follows_the_mailmap_though_the_history_is_still() {
    run_isolated!(
        "graph_find__e2e_follows_the_mailmap_though_the_history_is_still",
        |area| {
            let (repo, mut d) = opened(area);
            fs::write(
                repo.join(".mailmap"),
                "Renamed Person <e2e@example.invalid>\n",
            )
            .unwrap();
            refresh(&mut d);
            d.app.graph_search_open = true;
            d.app.search_query = "author:renamed".into();
            d.settle();
            let before = d.app.graph_search_hits.len();
            fs::write(
                repo.join(".mailmap"),
                "Somebody Else <e2e@example.invalid>\n",
            )
            .unwrap();
            refresh(&mut d);
            d.settle();
            let after = d.app.graph_search_hits.len();
            assert!(before > 0 && after == 0, "{before} then {after}");
        }
    );
}

/// A page that stops at a commit that is missing: the rows before it are not taken for the whole
/// history once the commit is back.
#[test]
fn repo_refresh__e2e_a_commit_missing_past_the_first_page_is_looked_for_again() {
    run_isolated!(
        "repo_refresh__e2e_a_commit_missing_past_the_first_page_is_looked_for_again",
        |area| {
            ctrlgit_core::repo::set_history_lookahead(2);
            let repo = fixture_repo(area);
            for n in 0..90 {
                commit_elsewhere(&repo, &format!("loose {n}"));
            }
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.only_refreshes_asked_for();
            all_read(&mut d);
            let lost = git_line(&repo, &["rev-parse", "HEAD~70"]);
            let object = repo.join(".git/objects").join(&lost[..2]).join(&lost[2..]);
            let aside = area.join("lost");
            fs::rename(&object, &aside).expect("a loose commit");
            page(&mut d, 100);
            assert_eq!(rows(&d).len(), 70, "down to the missing one");
            fs::rename(&aside, &object).expect("back");
            refresh(&mut d);
            assert_eq!(rows(&d).len(), 92);
            let unread = &d.app.repo_state.as_ref().expect("read").unread;
            assert!(unread.is_empty(), "{unread:?}");
        }
    );
}

fn top_said(d: &Driver) -> String {
    let y = d.app.graph_state.current_scroll_y;
    format!(
        "{} (y {y}, wip {}, {} rows, limit {})",
        subject_of(d, &top(d).0),
        d.app.graph_state.last_has_wip,
        rows(d).len(),
        d.app.commit_limit
    )
}

/// The changes saved: a clean tree.
fn clean(repo: &Path, d: &mut Driver) {
    git(repo, &["add", "-A"]);
    commit_elsewhere(repo, "clean");
    refresh(d);
}

/// A branch `name` of `count` commits of its own, older than the others, on `file`.
fn orphan(repo: &Path, name: &str, count: usize, file: &str) {
    orphan_from(repo, name, count, file, 1_500_000_000);
}

/// The first of them made at the second `from`.
fn orphan_from(repo: &Path, name: &str, count: usize, file: &str, from: i64) {
    use std::io::Write;
    let mut import = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = String::new();
    for i in 0..count {
        let m = format!("{name} {i}");
        stream.push_str(&format!("commit refs/heads/{name}\ncommitter E2E <e2e@example.invalid> {} +0000\ndata {}\n{m}\nM 100644 inline {file}\ndata {}\n{i}\n\n", from + 60 * i as i64, m.len(), i.to_string().len()));
    }
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(import.wait().unwrap().success());
}

/// The commits above the view are reset away: it is at the top, and the next one is seen.
#[test]
fn graph_show__e2e_a_view_a_reset_brought_to_the_top_shows_what_comes() {
    run_isolated!(
        "graph_show__e2e_a_view_a_reset_brought_to_the_top_shows_what_comes",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            scroll_to(&mut d, 2.0 * ROW_HEIGHT);
            git(&repo, &["reset", "-q", "--hard", "HEAD~3"]);
            refresh(&mut d);
            d.settle_until_still();
            let one = top_said(&d);
            assert_eq!(d.app.graph_state.current_scroll_y, 0.0);
            let made = commit_elsewhere(&repo, "new");
            refresh(&mut d);
            d.settle_until_still();
            assert_eq!(top(&d).0, made, "{one} then {}", top_said(&d));
        }
    );
}

/// All the commits in view are squashed in one: it is at the top, and the next one is seen.
#[test]
fn graph_show__e2e_a_view_a_squash_brought_to_the_top_shows_what_comes() {
    run_isolated!(
        "graph_show__e2e_a_view_a_squash_brought_to_the_top_shows_what_comes",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 5.0 * ROW_HEIGHT);
            git(&repo, &["reset", "-q", "--soft", "HEAD~100"]);
            let squashed = commit_elsewhere(&repo, "squashed");
            refresh(&mut d);
            d.settle_until_still();
            let one = top_said(&d);
            assert_eq!(top(&d).0, squashed);
            // One made with the window: selected or not, it is to be seen.
            let made = commit_elsewhere(&repo, "new");
            refresh(&mut d);
            d.settle_until_still();
            assert_eq!(top(&d).0, made, "{one} then {}", top_said(&d));
        }
    );
}

/// The same after another view was asked for.
#[test]
fn graph_show__e2e_at_the_top_of_another_view_what_comes_is_seen() {
    run_isolated!(
        "graph_show__e2e_at_the_top_of_another_view_what_comes_is_seen",
        |area| {
            let mut bad = Vec::new();
            for what in ["solo", "first parent", "search"] {
                let area = area.join(what.replace(' ', "_"));
                fs::create_dir_all(&area).unwrap();
                let (repo, mut d) = opened(&area);
                clean(&repo, &mut d);
                scroll_to(&mut d, 2.0 * ROW_HEIGHT);
                git(&repo, &["reset", "-q", "--hard", "HEAD~3"]);
                refresh(&mut d);
                d.settle_until_still();
                match what {
                    "solo" => d.app.set_solo(Some("refs/heads/main".into())),
                    "first parent" => d.app.set_first_parent_history(true),
                    _ => {
                        filter_by(&mut d, "\"main 420\"");
                        d.app.selected_hashes.clear();
                        d.app.close_graph_search();
                    }
                }
                all_read(&mut d);
                d.settle_until_still();
                let one = top_said(&d);
                let made = commit_elsewhere(&repo, "new");
                refresh(&mut d);
                d.settle_until_still();
                if top(&d).0 != made {
                    bad.push(format!("{what}: {one} then {}", top_said(&d)));
                }
            }
            assert!(bad.is_empty(), "{bad:#?}");
        }
    );
}

/// In solo a stash on a commit past the rows makes them be read again whole: the view stays.
#[test]
fn graph_solo__e2e_many_commits_leave_those_in_view_with_a_stash_further_down() {
    run_isolated!(
        "graph_solo__e2e_many_commits_leave_those_in_view_with_a_stash_further_down",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            // A stash made on main~260.
            let tree = git_stdout(&repo, &["rev-parse", "HEAD^{tree}"])
                .trim()
                .to_string();
            let base = git_stdout(&repo, &["rev-parse", "HEAD~260"])
                .trim()
                .to_string();
            let index = git_stdout(
                &repo,
                &["commit-tree", &tree, "-p", &base, "-m", "index on main"],
            )
            .trim()
            .to_string();
            let stash = git_stdout(
                &repo,
                &[
                    "commit-tree",
                    &tree,
                    "-p",
                    &base,
                    "-p",
                    &index,
                    "-m",
                    "On main: deep",
                ],
            )
            .trim()
            .to_string();
            git(&repo, &["stash", "store", "-m", "deep", &stash]);
            d.app.set_solo(Some("refs/heads/main".into()));
            all_read(&mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 180.0 * ROW_HEIGHT);
            let (was, one) = (top(&d), top_said(&d));
            for k in 0..100 {
                commit_elsewhere(&repo, &format!("came {k}"));
            }
            d.app.refresh_incremental();
            all_read(&mut d);
            d.settle_until_still();
            all_read(&mut d);
            assert_eq!(top(&d), was, "{one} then {}", top_said(&d));
        }
    );
}

/// Scrolled down, a path filter is asked: the commits in view are not looked for in it.
#[test]
fn graph_path_filter__e2e_scrolled_down_it_reads_no_more_than_it_shows() {
    run_isolated!(
        "graph_path_filter__e2e_scrolled_down_it_reads_no_more_than_it_shows",
        |area| {
            let (repo, mut d) = opened(area);
            orphan(&repo, "other", 6000, "deep.txt");
            git(&repo, &["branch", "old", "main~10"]);
            clean(&repo, &mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 180.0 * ROW_HEIGHT);
            let mut said = Vec::new();
            let before = last_git_command_id();
            d.app.set_graph_path_filter(Some("deep.txt".into()));
            all_read(&mut d);
            let logs: Vec<String> = git_commands_since(&repo, before)
                .into_iter()
                .filter(|c| c.contains("log"))
                .collect();
            said.push(format!(
                "path filter: {} rows, limit {}, {} git log: {:?}",
                rows(&d).len(),
                d.app.commit_limit,
                logs.len(),
                logs.iter()
                    .map(|l| l
                        .split_whitespace()
                        .filter(|w| w.starts_with("--skip")
                            || w.starts_with("--max-count")
                            || w.starts_with("-n"))
                        .collect::<Vec<_>>()
                        .join(" "))
                    .collect::<Vec<_>>()
            ));
            d.app.set_graph_path_filter(None);
            all_read(&mut d);
            said.push(format!(
                "no filter: {} rows, limit {}",
                rows(&d).len(),
                d.app.commit_limit
            ));
            assert!(logs.len() <= 1, "{said:#?}");
            assert_eq!(
                (rows(&d).len(), d.app.commit_limit),
                (250, 250),
                "{said:#?}"
            );
        }
    );
}

/// On its way to a commit that the ones that come push past the rows read.
#[test]
fn graph_load_more__e2e_a_way_to_a_commit_that_falls_past_the_rows_ends_there() {
    run_isolated!(
        "graph_load_more__e2e_a_way_to_a_commit_that_falls_past_the_rows_ends_there",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 250);
            scroll_to(&mut d, 0.0);
            let to = rows(&d)[240].hash.clone();
            for n in 0..90 {
                commit_elsewhere(&repo, &format!("came {n}"));
            }
            let none = crossbeam_channel::unbounded().1;
            let held = std::mem::replace(&mut d.app.refresh_rx, none);
            d.app.refresh_state();
            let until = std::time::Instant::now() + Duration::from_secs(60);
            while held.is_empty() && std::time::Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
            d.app.select_commit_in_graph(to.clone());
            d.app.graph_state.scroll_to_hash = Some(to.clone());
            d.step(Vec::new());
            assert!(d.app.graph_state.target_scroll_y.is_some());
            d.app.refresh_rx = held;
            all_read(&mut d);
            d.settle_until_still();
            all_read(&mut d);
            let at = rows(&d).iter().position(|r| r.hash == to);
            let y = d.app.graph_state.current_scroll_y;
            let seen = at.is_some_and(|at| {
                let r = at as f32 * ROW_HEIGHT;
                r >= y && r <= y + 600.0
            });
            assert!(
                seen,
                "row {at:?}, y {y}: {}; selected {:?}",
                top_said(&d),
                selected(&d.app) == Some(to)
            );
        }
    );
}

/// Pages asked while the refresh reads on for the commits in view.
#[test]
fn repo_refresh__e2e_pages_asked_while_it_reads_on_for_the_view_are_right() {
    run_isolated!(
        "repo_refresh__e2e_pages_asked_while_it_reads_on_for_the_view_are_right",
        |area| {
            let (repo, mut d) = opened(area);
            orphan(&repo, "other", 3000, "deep.txt");
            clean(&repo, &mut d);
            page(&mut d, 300);
            let mut bad = Vec::new();
            let mut reached = 0;
            for round in 0..12 {
                let n = rows(&d).len();
                scroll_to(&mut d, (n as f32 - 40.0) * ROW_HEIGHT);
                all_read(&mut d);
                let n = rows(&d).len();
                scroll_to(&mut d, (n as f32 - 60.0) * ROW_HEIGHT);
                all_read(&mut d);
                let was = top(&d);
                let one = top_said(&d);
                for k in 0..(80 + round * 5) {
                    commit_elsewhere(&repo, &format!("r{round} {k}"));
                }
                let limit = d.app.commit_limit;
                match round % 4 {
                    0 => {
                        d.app.refresh_incremental();
                    }
                    1 => {
                        d.app.refresh_incremental();
                        d.app.load_more_commits(7);
                    }
                    2 => {
                        d.app.load_more_commits(7);
                        d.app.refresh_incremental();
                    }
                    _ => {
                        d.app.refresh_incremental();
                        d.step(Vec::new());
                        d.app.refresh_asked();
                    }
                }
                all_read(&mut d);
                d.settle_until_still();
                all_read(&mut d);
                reached += usize::from(d.app.commit_limit > limit + 7);
                if top(&d) != was {
                    bad.push(format!("round {round}: {one} then {}", top_said(&d)));
                }
                let n = rows(&d).len();
                let git_has = git_stdout(
                    &repo,
                    &[
                        "log",
                        "--branches",
                        "--remotes",
                        "--tags",
                        "HEAD",
                        "--format=%H",
                        &format!("-{n}"),
                    ],
                );
                if graph_hashes(&d.app) != git_has.lines().collect::<Vec<_>>() {
                    bad.push(format!("round {round}: rows differ"));
                }
                if d.app.graph_state.hash_to_idx.len() != n {
                    bad.push(format!(
                        "round {round}: {} in the index of {n}",
                        d.app.graph_state.hash_to_idx.len()
                    ));
                }
                let more = d.app.repo_state.as_ref().unwrap().has_more;
                let before = rows(&d);
                refresh(&mut d);
                if !rows(&d).same_history(&before) || rows(&d).len() != before.len() {
                    bad.push(format!("round {round}: read again, more {more}"));
                }
            }
            assert!(bad.is_empty() && reached > 3, "reached {reached} {bad:#?}");
        }
    );
}

/// The page after the rows a refresh read on for.
#[test]
fn graph_load_more__e2e_the_page_after_the_rows_read_for_the_view_follows_them() {
    run_isolated!(
        "graph_load_more__e2e_the_page_after_the_rows_read_for_the_view_follows_them",
        |area| {
            let (repo, mut d) = opened(area);
            orphan(&repo, "other", 3000, "deep.txt");
            clean(&repo, &mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 180.0 * ROW_HEIGHT);
            for k in 0..100 {
                commit_elsewhere(&repo, &format!("came {k}"));
            }
            refresh(&mut d);
            let reached = rows(&d).len();
            assert!(reached > 300, "{reached}");
            page(&mut d, 60);
            let n = rows(&d).len();
            assert!(
                n > reached && d.app.repo_state.as_ref().unwrap().has_more,
                "{reached} then {n}"
            );
            let git_has = git_stdout(
                &repo,
                &["log", "--branches", "HEAD", "--format=%H", &format!("-{n}")],
            );
            assert_eq!(graph_hashes(&d.app), git_has.lines().collect::<Vec<_>>());
        }
    );
}

/// The commits in view are looked for as far as a commit chosen is, and no further: past that the rows
/// are as many as were asked for.
#[test]
fn repo_refresh__e2e_the_commits_in_view_are_not_looked_for_without_end() {
    run_isolated!(
        "repo_refresh__e2e_the_commits_in_view_are_not_looked_for_without_end",
        |area| {
            crate::app::graph_jump::REACHED_IN_TESTS
                .store(60, std::sync::atomic::Ordering::Relaxed);
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 100);
            scroll_to(&mut d, 100.0 * ROW_HEIGHT);
            for n in 0..200 {
                commit_elsewhere(&repo, &format!("came {n}"));
            }
            refresh(&mut d);
            assert_eq!((rows(&d).len(), d.app.commit_limit), (150, 150));
        }
    );
}

/// The commit at the top of the view is rewritten as many others come: the ones under it are looked for.
#[test]
fn graph_show__e2e_the_view_is_held_by_a_commit_under_one_rewritten() {
    run_isolated!(
        "graph_show__e2e_the_view_is_held_by_a_commit_under_one_rewritten",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 100);
            scroll_to(&mut d, 100.0 * ROW_HEIGHT);
            let kept = rows(&d)[103].hash.clone();
            let place = |d: &Driver| {
                let at = rows(d).iter().position(|row| row.hash == kept);
                at.expect("loaded") as f32 * ROW_HEIGHT - d.app.graph_state.current_scroll_y
            };
            let was = place(&d);
            git(&repo, &["reset", "-q", "--hard", &kept]);
            for n in 0..220 {
                commit_elsewhere(&repo, &format!("another {n}"));
            }
            refresh(&mut d);
            d.settle_until_still();
            assert_eq!(place(&d), was);
        }
    );
}

/// The commits that come leave the one at the top of the view among the rows read, near their end: more
/// are read, for the view to be there.
#[test]
fn graph_show__e2e_commits_that_come_leave_the_view_near_the_end_of_the_rows() {
    run_isolated!(
        "graph_show__e2e_commits_that_come_leave_the_view_near_the_end_of_the_rows",
        |area| {
            let mut bad = Vec::new();
            for came in [40, 55, 60, 65, 69, 75] {
                let area = area.join(came.to_string());
                fs::create_dir_all(&area).unwrap();
                let (repo, mut d) = opened(&area);
                clean(&repo, &mut d);
                page(&mut d, 200);
                scroll_to(&mut d, 180.0 * ROW_HEIGHT);
                let (was, one) = (top(&d), top_said(&d));
                for n in 0..came {
                    commit_elsewhere(&repo, &format!("came {n}"));
                }
                refresh(&mut d);
                d.settle_until_still();
                all_read(&mut d);
                if top(&d) != was {
                    bad.push(format!("{came}: {one} then {}", top_said(&d)));
                }
            }
            assert!(bad.is_empty(), "{bad:#?}");
        }
    );
}

/// A long branch in view is deleted, and the commits under it are loaded: nothing is read past them.
#[test]
fn graph_path_filter__e2e_a_long_branch_deleted_in_view_reads_no_further() {
    run_isolated!(
        "graph_path_filter__e2e_a_long_branch_deleted_in_view_reads_no_further",
        |area| {
            let (repo, mut d) = opened(area);
            orphan(&repo, "other", 6000, "deep.txt");
            orphan_from(&repo, "topic", 400, "deep.txt", 1_900_000_000);
            refresh(&mut d);
            d.app.set_graph_path_filter(Some("deep.txt".into()));
            all_read(&mut d);
            page(&mut d, 900);
            scroll_to(&mut d, 20.0 * ROW_HEIGHT);
            assert_eq!(subject_of(&d, &rows(&d)[380].hash), "topic 19");
            git(&repo, &["branch", "-q", "-D", "topic"]);
            let before = last_git_command_id();
            refresh(&mut d);
            let logs = git_commands_since(&repo, before);
            let logs: Vec<_> = logs.iter().filter(|c| c.contains("log ")).collect();
            assert_eq!(logs.len(), 1, "{logs:#?}");
        }
    );
}

/// The *Performance Report* times an open: the first rows, wherever the view is.
#[test]
fn large_repo_performance_report__e2e_an_open_reads_the_first_rows_only() {
    run_isolated!(
        "large_repo_performance_report__e2e_an_open_reads_the_first_rows_only",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 500);
            scroll_to(&mut d, 480.0 * ROW_HEIGHT);
            d.app.commit_limit = 50;
            d.app.start_whole_read();
            let read = d.app.refresh_epoch;
            d.run_until("the first rows", |app| !app.is_refreshing);
            assert_eq!((rows(&d).len(), d.app.commit_limit), (50, 50));
            assert_eq!(d.app.refresh_epoch, read, "read once");
        }
    );
}

/// The commits above the view are gone while the graph is not on screen, and the tab is left: back on it
/// the graph is at the top.
#[test]
fn repo_switch_tab__e2e_a_graph_brought_to_the_top_off_screen_is_found_there() {
    run_isolated!(
        "repo_switch_tab__e2e_a_graph_brought_to_the_top_off_screen_is_found_there",
        |area| {
            let other = area.join("b");
            fs::create_dir_all(&other).unwrap();
            let (repo, mut d) = opened(area);
            let other = fixture_repo(&other);
            clean(&repo, &mut d);
            scroll_to(&mut d, 3.0 * ROW_HEIGHT);
            git(&repo, &["reset", "-q", "--hard", "HEAD~3"]);
            d.app.active_tab = AppTab::Compare;
            refresh(&mut d);
            for repo in [&other, &repo] {
                d.app.open_repository(repo.to_string_lossy().to_string());
                let root = canonical_path(repo).expect("its path");
                d.run_until("the other tab", move |app| {
                    Path::new(&app.repo_root) == root && app.repo_state.is_some()
                });
                d.only_refreshes_asked_for();
                all_read(&mut d);
            }
            d.app.active_tab = AppTab::Graph;
            d.settle_until_still();
            assert_eq!(d.app.graph_state.current_scroll_y, 0.0, "{}", top_said(&d));
        }
    );
}

/// On its way to a commit that is not selected, which the ones that come push past the rows read.
#[test]
fn graph_load_more__e2e_a_way_to_a_place_that_falls_past_the_rows_ends_there() {
    run_isolated!(
        "graph_load_more__e2e_a_way_to_a_place_that_falls_past_the_rows_ends_there",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 250);
            scroll_to(&mut d, 0.0);
            let to = rows(&d)[240].hash.clone();
            for n in 0..90 {
                commit_elsewhere(&repo, &format!("came {n}"));
            }
            d.app.selected_hashes.clear();
            d.app.graph_state.scroll_to_hash = Some(to.clone());
            d.step(Vec::new());
            assert!(d.app.graph_state.target_scroll_y.is_some());
            refresh(&mut d);
            d.settle_until_still();
            let at = rows(&d).iter().position(|row| row.hash == to);
            let y = d.app.graph_state.current_scroll_y;
            let seen = at.is_some_and(|at| (y..y + 600.0).contains(&(at as f32 * ROW_HEIGHT)));
            assert!(seen, "row {at:?}, {}", top_said(&d));
        }
    );
}

/// In another view than the one shown nothing is looked for.
#[test]
fn graph_first_parent__e2e_the_commits_in_view_are_not_looked_for_in_another_view() {
    run_isolated!(
        "graph_first_parent__e2e_the_commits_in_view_are_not_looked_for_in_another_view",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 180.0 * ROW_HEIGHT);
            let places = |d: &Driver| d.app.commits_in_view(None, None).places.len();
            assert_eq!(places(&d), 1);
            let root = d.app.repo_root.clone();
            d.app.config.graph_first_parent.insert(root);
            assert_eq!(places(&d), 0);
            d.app.config.graph_first_parent.clear();
            let filter = ctrlgit_core::Filter::Path {
                path: "deep.txt".into(),
                renamed_from: Vec::new(),
            };
            assert!((d.app.commits_in_view(Some(&filter), None).places).is_empty());
        }
    );
}

/// Near the end of many rows, a few commits come: a page is read on, not as many rows again.
#[test]
fn graph_show__e2e_a_few_rows_short_of_the_view_a_page_is_read() {
    run_isolated!(
        "graph_show__e2e_a_few_rows_short_of_the_view_a_page_is_read",
        |area| {
            let (repo, mut d) = opened(area);
            orphan(&repo, "other", 12_000, "deep.txt");
            clean(&repo, &mut d);
            page(&mut d, 3000);
            let mut said = Vec::new();
            for _ in 0..3 {
                let n = rows(&d).len();
                scroll_to(&mut d, (n as f32 - 50.0) * ROW_HEIGHT);
                all_read(&mut d);
                let (was, before) = (top(&d), rows(&d).len());
                for n in 0..30 {
                    commit_elsewhere(&repo, &format!("came {n}"));
                }
                refresh(&mut d);
                d.settle_until_still();
                all_read(&mut d);
                let more = rows(&d).len() - before;
                said.push((before, more, d.app.commit_limit, top(&d) == was));
            }
            let right = |(_, more, _, held): &(usize, usize, usize, bool)| *held && *more <= 1000;
            assert!(said.iter().all(right), "{said:?}");
        }
    );
}

/// `F5` holds the view as commits come, and with none it reads no more rows than there were, the view at
/// the very end of them and off screen.
#[test]
fn repo_refresh__e2e_f5_holds_the_view_and_reads_no_further_than_it() {
    run_isolated!(
        "repo_refresh__e2e_f5_holds_the_view_and_reads_no_further_than_it",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 180.0 * ROW_HEIGHT);
            let was = top(&d);
            for n in 0..100 {
                commit_elsewhere(&repo, &format!("came {n}"));
            }
            d.app.refresh_asked();
            all_read(&mut d);
            d.settle_until_still();
            assert_eq!(top(&d), was, "{}", top_said(&d));
            let had = rows(&d).len();
            d.app.active_tab = AppTab::Compare;
            d.app.graph_state.current_scroll_y = d.app.graph_state.scroll_end;
            for _ in 0..2 {
                d.app.refresh_asked();
                all_read(&mut d);
            }
            assert_eq!(rows(&d).len(), had);
        }
    );
}

/// With a search on, `F5` lets go of what was read before once: the refreshes after it count no branch
/// again.
#[test]
fn repo_refresh__e2e_f5_with_a_search_on_reads_from_the_disk_once() {
    run_isolated!(
        "repo_refresh__e2e_f5_with_a_search_on_reads_from_the_disk_once",
        |area| {
            let counted = ctrlgit_core::git::inproc_state::branches_counted;
            let (repo, mut d) = opened(area);
            git(&repo, &["branch", "far", "HEAD~20"]);
            git(&repo, &["branch", "-q", "-u", "far"]);
            refresh(&mut d);
            filter_by(&mut d, "\"main 420\"");
            let search_over = |d: &mut Driver| {
                d.run_until("search", |app| {
                    (app.graph_funnel.search.as_ref()).is_some_and(|s| s.is_still())
                });
            };
            for asked in ["once", "again"] {
                let before = counted();
                d.key(Key::F5, Modifiers::NONE);
                all_read(&mut d);
                search_over(&mut d);
                assert_eq!(counted() - before, 1, "{asked}: F5 reads all again");
                for _ in 0..3 {
                    refresh(&mut d);
                }
                assert_eq!(
                    counted() - before,
                    1,
                    "{asked}: and what comes after does not"
                );
            }
        }
    );
}

/// As a refresh reads, the user scrolls to where the rows it will bring do not reach: the commits that
/// come leave those in view where they are.
#[test]
fn graph_show__e2e_a_view_scrolled_while_it_is_read_stays() {
    run_isolated!(
        "graph_show__e2e_a_view_scrolled_while_it_is_read_stays",
        |area| {
            let mut bad = Vec::new();
            for came in [5, 40, 100, 300] {
                let area = area.join(came.to_string());
                fs::create_dir_all(&area).unwrap();
                let (repo, mut d) = opened(&area);
                clean(&repo, &mut d);
                page(&mut d, 200);
                scroll_to(&mut d, 30.0 * ROW_HEIGHT);
                for n in 0..came {
                    commit_elsewhere(&repo, &format!("came {n}"));
                }
                d.app.refresh_state();
                d.app.graph_state.current_scroll_y = 200.0 * ROW_HEIGHT;
                let (was, one) = (top(&d), top_said(&d));
                all_read(&mut d);
                d.settle_until_still();
                if top(&d) != was {
                    bad.push(format!("{came}: {one} then {}", top_said(&d)));
                }
            }
            assert!(bad.is_empty(), "{bad:#?}");
        }
    );
}

/// `F5` as the user scrolls says that it is done, also when the graph is read once more for the view.
#[test]
fn repo_refresh__e2e_f5_while_scrolling_says_when_it_is_done() {
    run_isolated!(
        "repo_refresh__e2e_f5_while_scrolling_says_when_it_is_done",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 30.0 * ROW_HEIGHT);
            for n in 0..100 {
                commit_elsewhere(&repo, &format!("came {n}"));
            }
            d.app.status_message = None;
            let was = d.app.refresh_epoch;
            d.key(Key::F5, Modifiers::NONE);
            d.app.graph_state.current_scroll_y = 200.0 * ROW_HEIGHT;
            all_read(&mut d);
            assert_eq!(d.app.refresh_epoch - was, 2, "read once more");
            let said = format!("{:?}", d.app.status_message);
            assert!(said.contains("Repository refreshed"), "{said}");
        }
    );
}

/// Every commit in view is gone, and a refresh looked for them: it does not look again.
#[test]
fn graph_show__e2e_commits_in_view_that_are_gone_are_looked_for_once() {
    run_isolated!(
        "graph_show__e2e_commits_in_view_that_are_gone_are_looked_for_once",
        |area| {
            let (repo, mut d) = opened(area);
            git(&repo, &["add", "-A"]);
            commit_elsewhere(&repo, "clean");
            orphan_from(&repo, "topic", 400, "topic.txt", 2_110_000_000);
            refresh(&mut d);
            page(&mut d, 200);
            scroll_to(&mut d, 100.0 * ROW_HEIGHT);
            assert!(top_said(&d).starts_with("topic "), "{}", top_said(&d));
            git(&repo, &["branch", "-q", "-D", "topic"]);
            let was = d.app.refresh_epoch;
            refresh(&mut d);
            assert_eq!(d.app.refresh_epoch - was, 1);
        }
    );
}

/// What a read that ends before the view is read again for: the row on top, and the one it is on its way
/// to; not for a place asked for since, nor one the read looked for.
#[test]
fn graph_show__a_view_past_the_rows_read_is_told() {
    run_isolated!("graph_show__a_view_past_the_rows_read_is_told", |area| {
        let (repo, mut d) = opened(area);
        clean(&repo, &mut d);
        page(&mut d, 200);
        let shown = d.app.repo_state.clone().expect("read");
        let mut new = shown.clone();
        new.rows = shown.rows.first_ones(150);
        assert!(new.has_more);
        let row_of = |hash: &str| new.rows.iter().position(|row| row.hash == hash);
        let state = &mut d.app.graph_state;
        let view = |state: &mut crate::graph::GraphCanvasState, at: f32, to: Option<f32>| {
            state.current_scroll_y = at * ROW_HEIGHT;
            state.target_scroll_y = to.map(|to| to * ROW_HEIGHT);
            state.pending_scroll_y = None;
        };
        view(state, 10.0, None);
        assert!(state.can_be_held(&shown, &new, &[], row_of), "in them");
        view(state, 180.0, None);
        assert!(!state.can_be_held(&shown, &new, &[], row_of), "past them");
        assert!(
            state.can_be_held(&shown, &new, &[180], row_of),
            "looked for"
        );
        view(state, 10.0, Some(180.0));
        assert!(
            !state.can_be_held(&shown, &new, &[], row_of),
            "going past them"
        );
        state.pending_scroll_y = Some(0.0);
        assert!(
            state.can_be_held(&shown, &new, &[], row_of),
            "asked for since"
        );
        view(state, 180.0, None);
        let mut whole = new.clone();
        whole.has_more = false;
        assert!(
            state.can_be_held(&shown, &whole, &[], row_of),
            "no more of them"
        );
    });
}

/// Scrolled at each read, the graph is shown after one more: it does not wait for the user to stop.
#[test]
fn graph_show__e2e_scrolled_without_end_the_graph_is_read_once_more_only() {
    run_isolated!(
        "graph_show__e2e_scrolled_without_end_the_graph_is_read_once_more_only",
        |area| {
            let (repo, mut d) = opened(area);
            clean(&repo, &mut d);
            page(&mut d, 400);
            for round in 0..2 {
                scroll_to(&mut d, 30.0 * ROW_HEIGHT);
                for n in 0..100 {
                    commit_elsewhere(&repo, &format!("came {round} {n}"));
                }
                let tip = head_hash(&repo);
                let shows_it = |d: &Driver| rows(d).first().is_some_and(|row| row.hash == tip);
                d.app.refresh_state();
                let (mut reads, mut epoch) = (1, d.app.refresh_epoch);
                let mut down = rows(&d).len() - 60;
                let until = std::time::Instant::now() + Duration::from_secs(60);
                while !shows_it(&d) && std::time::Instant::now() < until {
                    if epoch != d.app.refresh_epoch {
                        (reads, epoch) = (reads + 1, d.app.refresh_epoch);
                        down += 10;
                    }
                    d.app.graph_state.current_scroll_y = down as f32 * ROW_HEIGHT;
                    d.step(Vec::new());
                }
                assert!(shows_it(&d), "{round}: {reads} reads");
                assert_eq!(reads, 2, "{round}");
                all_read(&mut d);
            }
        }
    );
}

mod reached {
    //! `reach_the_view` alone, on this thread.
    use super::*;
    use crate::app::refresh::{AskedOfTheRefresh, InView, reach_the_view};
    use crate::graph::canvas::PlaceKept;
    use ctrlgit_core::repo::{
        RefreshCursor, RefreshOutcome, history_commits_read_on_this_thread, refresh_what_is_shown,
    };
    use ctrlgit_core::rows::Shown;
    use ctrlgit_core::{RepoState, Scope};

    fn read(
        repo: &Path,
        limit: usize,
        scope: Option<&Scope>,
        at_hand: &Shown,
    ) -> (RepoState, RefreshCursor) {
        let root = repo.to_string_lossy();
        let config = CtrlGitConfig::default();
        let read = refresh_what_is_shown(&root, limit, None, scope, &config, None, at_hand);
        match read.expect("read") {
            (RefreshOutcome::Full(state), cursor) => (*state, cursor),
            (other, _) => panic!("{other:?}"),
        }
    }

    fn at_hand(state: &RepoState) -> Shown {
        Shown {
            rows: state.rows.clone(),
            has_more: state.has_more,
            history: state.history.clone(),
        }
    }

    fn over(state: &RepoState, places: &[usize]) -> InView {
        let place = |row: &usize| PlaceKept {
            row: *row,
            rows_under_it: 30.0,
        };
        InView {
            rows: state.rows.clone(),
            places: places.iter().map(place).collect(),
        }
    }

    /// `main` alone, with a stash on a commit far down: a page can't go after its rows.
    fn alone_with_a_stash(repo: &Path) -> Scope {
        let made = |args: &[&str]| git_stdout(repo, args).trim().to_string();
        let tree = made(&["rev-parse", "HEAD^{tree}"]);
        let base = made(&["rev-parse", "HEAD~400"]);
        let index = made(&["commit-tree", &tree, "-p", &base, "-m", "index on main"]);
        let stash = [
            "commit-tree",
            &tree,
            "-p",
            &base,
            "-p",
            &index,
            "-m",
            "deep",
        ];
        let stash = made(&stash);
        git(repo, &["stash", "store", "-m", "deep", &stash]);
        Scope::Refs {
            refs: vec!["refs/heads/main".into()],
        }
    }

    /// The commits of one place are gone, those of the other a page further: it is reached, and no more
    /// is kept than it takes. And of a branch deleted whose next commits are there, none is read.
    #[test]
    fn graph_show__of_two_places_the_one_that_is_gone_does_not_lose_the_other() {
        run_isolated!(
            "graph_show__of_two_places_the_one_that_is_gone_does_not_lose_the_other",
            |area| {
                let repo = long_history_repo(area);
                orphan(&repo, "older", 3000, "older.txt");
                orphan_from(&repo, "gone", 500, "gone.txt", 1_400_000_000);
                let (was, _) = read(&repo, 10_000, None, &Shown::default());
                let gone = was.rows.len() - 300;
                assert!(was.rows[gone].subject.starts_with("gone "));
                for n in 0..100 {
                    commit_elsewhere(&repo, &format!("came {n}"));
                }
                git(&repo, &["branch", "-q", "-D", "gone"]);
                let (now, cursor) = read(&repo, 250, None, &at_hand(&was));
                let root = repo.to_string_lossy();
                for places in [vec![180, gone], vec![gone, 180], vec![180]] {
                    let (mut now, mut cursor) = (now.clone(), cursor.clone());
                    let whole = |_: usize, _: &Shown| panic!("a page goes after the rows");
                    let in_view = over(&was, &places);
                    assert!(reach_the_view(
                        &root,
                        (&mut now, &mut cursor),
                        &in_view,
                        &whole
                    ));
                    let held = &was.rows[180].hash;
                    let at = now.rows.iter().position(|row| row.hash == *held);
                    assert_eq!((at, now.rows.len(), now.has_more), (Some(280), 750, true));
                    let git_has = ["log", "--branches", "HEAD", "--format=%H", "-750"];
                    let git_has = git_stdout(&repo, &git_has);
                    let rows: Vec<&str> = now.rows.iter().map(|row| &*row.hash).collect();
                    assert_eq!(rows, git_has.lines().collect::<Vec<_>>());
                }

                // The rows under the ones that are gone are there, few as they are: the view goes up
                // with them.
                let few = read(&repo, 20, None, &at_hand(&was));
                let many = read(&repo, 900, None, &at_hand(&was));
                orphan_from(&repo, "topic", 400, "topic.txt", 2_110_000_000);
                let (with_it, _) = read(&repo, 900, None, &Shown::default());
                assert!(with_it.rows[399].subject.starts_with("topic "));
                let before = history_commits_read_on_this_thread();
                let whole = |_: usize, _: &Shown| panic!("nothing is to be read");
                let in_view = over(&with_it, &[20]);
                for (mut now, mut cursor) in [few, many] {
                    let now = (&mut now, &mut cursor);
                    assert!(!reach_the_view(&root, now, &in_view, &whole));
                }
                assert_eq!(history_commits_read_on_this_thread(), before);
            }
        );
    }

    /// Where the rows are read again whole, the state is that of the read that has them, with its cursor;
    /// one that fails, or that brings no more, changes nothing.
    #[test]
    fn graph_solo__a_whole_read_for_the_view_takes_the_place_of_the_first_or_changes_nothing() {
        run_isolated!(
            "graph_solo__a_whole_read_for_the_view_takes_the_place_of_the_first_or_changes_nothing",
            |area| {
                let repo = long_history_repo(area);
                let scope = alone_with_a_stash(&repo);
                let (was, _) = read(&repo, 250, Some(&scope), &Shown::default());
                for n in 0..100 {
                    commit_elsewhere(&repo, &format!("came {n}"));
                }
                let root = repo.to_string_lossy();
                let first = read(&repo, 250, Some(&scope), &at_hand(&was));
                let in_view = over(&was, &[180]);
                for (what, reached) in [("reads", true), ("fails", false), ("no more", false)] {
                    let (mut now, mut cursor) = first.clone();
                    let whole = |limit: usize, rows: &Shown| {
                        let limit = if what == "no more" { 250 } else { limit };
                        let (mut state, _) = read(&repo, limit, Some(&scope), rows);
                        if what == "fails" {
                            state.unread.push(ctrlgit_core::UnreadPart {
                                part: ctrlgit_core::RepoPart::History,
                                why: "lost".into(),
                                only: Vec::new(),
                                kept: false,
                            });
                        }
                        let read_at = RefreshCursor::default();
                        Some((RefreshOutcome::Full(Box::new(state)), read_at))
                    };
                    let got = reach_the_view(&root, (&mut now, &mut cursor), &in_view, &whole);
                    assert_eq!(got, reached, "{what}");
                    let is_of_the_whole = cursor == RefreshCursor::default();
                    assert_eq!(is_of_the_whole, reached, "{what}");
                    let held = &was.rows[180].hash;
                    let there = now.rows.iter().any(|row| row.hash == *held);
                    assert_eq!((there, now.rows.len() > 250), (reached, reached), "{what}");
                    assert!(now.unread.is_empty(), "{what}");
                }
            }
        );
    }

    /// Commits come between the first read and the whole one: the place is where the whole one has it.
    #[test]
    fn graph_solo__a_place_that_moves_between_two_reads_is_looked_for_again() {
        run_isolated!(
            "graph_solo__a_place_that_moves_between_two_reads_is_looked_for_again",
            |area| {
                let repo = long_history_repo(area);
                let scope = alone_with_a_stash(&repo);
                let (was, _) = read(&repo, 250, Some(&scope), &Shown::default());
                let came = |count: usize| {
                    for n in 0..count {
                        commit_elsewhere(&repo, &format!("came {n}"));
                    }
                };
                came(60);
                // There, ten rows from the end; the whole read has it twenty from its own.
                let (mut now, mut cursor) = read(&repo, 250, Some(&scope), &at_hand(&was));
                let reads = std::cell::Cell::new(0);
                let whole = |limit: usize, rows: &Shown| {
                    if reads.replace(reads.get() + 1) == 0 {
                        came(limit - 20 - 240);
                    }
                    let (state, read_at) = read(&repo, limit, Some(&scope), rows);
                    Some((RefreshOutcome::Full(Box::new(state)), read_at))
                };
                let root = repo.to_string_lossy();
                let in_view = over(&was, &[180]);
                let read = (&mut now, &mut cursor);
                assert!(reach_the_view(&root, read, &in_view, &whole));
                let held = &was.rows[180].hash;
                let at = now.rows.iter().position(|row| row.hash == *held);
                let under = now.rows.len() - at.expect("loaded");
                let reads = reads.get();
                assert!(reads == 2 && under >= 30, "{under} rows, {reads} reads");
            }
        );
    }

    /// References that move at each read: it is read whole twice, and no more.
    #[test]
    fn graph_solo__references_that_keep_moving_are_not_read_whole_without_end() {
        run_isolated!(
            "graph_solo__references_that_keep_moving_are_not_read_whole_without_end",
            |area| {
                let repo = long_history_repo(area);
                let scope = alone_with_a_stash(&repo);
                let (was, _) = read(&repo, 250, Some(&scope), &Shown::default());
                let gone = InView {
                    rows: was.rows.first_ones(1),
                    places: over(&was, &[0]).places,
                };
                git(
                    &repo,
                    &["commit", "-q", "--amend", "--allow-empty", "-m", "another"],
                );
                let (mut now, mut cursor) = read(&repo, 60, Some(&scope), &at_hand(&was));
                let reads = std::cell::RefCell::new(Vec::new());
                let whole = |limit: usize, rows: &Shown| {
                    reads.borrow_mut().push(limit - rows.rows.len());
                    // A few more rows each time, and a history that is another one after.
                    let limit = rows.rows.len() + 20;
                    let read = read(&repo, limit, Some(&scope), rows);
                    commit_elsewhere(&repo, "moved");
                    Some((RefreshOutcome::Full(Box::new(read.0)), read.1))
                };
                let root = repo.to_string_lossy();
                assert!(!reach_the_view(
                    &root,
                    (&mut now, &mut cursor),
                    &gone,
                    &whole
                ));
                assert_eq!(*reads.borrow(), [500, 10_000], "rows more");
            }
        );
    }

    /// The commits of the first read are not read again by the whole one.
    #[test]
    fn graph_solo__a_whole_read_for_the_view_reads_no_commit_twice() {
        run_isolated!(
            "graph_solo__a_whole_read_for_the_view_reads_no_commit_twice",
            |area| {
                let repo = long_history_repo(area);
                let scope = alone_with_a_stash(&repo);
                let (was, _) = read(&repo, 250, Some(&scope), &Shown::default());
                for n in 0..100 {
                    commit_elsewhere(&repo, &format!("came {n}"));
                }
                let asked = AskedOfTheRefresh {
                    limit: 250,
                    filter: None,
                    scope: Some(scope),
                    config: CtrlGitConfig::default(),
                    cursor: None,
                    shown: None,
                    search: None,
                    at_hand: at_hand(&was),
                    drawn: None,
                    put_aside: Default::default(),
                    from_the_disk: false,
                    in_view: over(&was, &[180]),
                };
                let before = history_commits_read_on_this_thread();
                let (read, ahead) = asked.read(&repo.to_string_lossy());
                let read_now = history_commits_read_on_this_thread() - before;
                let Some((RefreshOutcome::Full(state), _)) = read else {
                    panic!("not read");
                };
                let (reached, rows) = (ahead.reached_the_view, state.rows.len());
                assert!(
                    reached && rows > 250,
                    "{reached}, {rows} rows of {}",
                    was.rows.len()
                );
                // Those that were not at hand, each once.
                let most = rows - was.rows.len();
                assert!(read_now <= most, "{read_now} read, {most} not at hand");
            }
        );
    }
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Steps with the window's clock still, until `done`: within the time of a click however long it takes.
fn in_the_time_of_a_click(d: &mut Driver, what: &str, done: impl Fn(&Driver) -> bool) {
    let (clock, until) = (d.clock, std::time::Instant::now());
    while !done(d) {
        assert!(until.elapsed() < Duration::from_secs(30), "{what}");
        d.clock = clock;
        d.step(Vec::new());
        std::thread::sleep(Duration::from_millis(1));
    }
    d.clock = clock;
}

fn is_read(d: &Driver) -> bool {
    !d.app.refresh_rx.is_empty()
}

/// A refresh that comes while a button is down, as with the click that brings the window back from an
/// editor, waits for it to be up: the click, or the menu, is of the row that was pressed, in the sidebar
/// too, and of the entry that was pressed in a menu. They were of what had come to that place.
#[test]
fn repo_refresh__e2e_a_click_is_on_what_was_pressed_though_a_refresh_comes() {
    run_isolated!(
        "repo_refresh__e2e_a_click_is_on_what_was_pressed_though_a_refresh_comes",
        |area| {
            let (repo, mut d) = opened(area);
            git(&repo, &["checkout", "-q", "--", "."]);
            for branch in ["mmm", "nnn"] {
                git(&repo, &["branch", branch, "main~1"]);
            }
            refresh(&mut d);
            d.settle_until_still();
            let press = |d: &mut Driver, pos: Pos2, how: PointerButton, comes: &mut dyn FnMut()| {
                d.clock += 2.0;
                d.step(vec![Event::PointerMoved(pos)]);
                d.step(vec![button(pos, how, true)]);
                comes();
                d.app.refresh_incremental();
                in_the_time_of_a_click(d, "the read", is_read);
                // Held, however long the button is, and what comes after is read too.
                fs::write(repo.join("later.txt"), "x\n").expect("write");
                for _ in 0..3 {
                    d.step(Vec::new());
                    assert!(is_read(d), "it waits for the button");
                }
                d.step(vec![button(pos, how, false)]);
                assert!(is_read(d), "the click is given out first");
                d.step(Vec::new());
                assert!(!is_read(d), "then it is taken");
                d.run_until("what came after", |app| {
                    let repo = app.repo_state.as_ref();
                    repo.is_some_and(|repo| {
                        let mut files = repo.working.unstaged.iter();
                        files.any(|file| file.path == "later.txt")
                    })
                });
                fs::remove_file(repo.join("later.txt")).expect("remove it");
                d.settle();
            };
            // The graph, left and right, under a commit that comes and under the first change of a file.
            for (case, how) in [
                (0, PointerButton::Primary),
                (1, PointerButton::Secondary),
                (2, PointerButton::Primary),
                (3, PointerButton::Secondary),
            ] {
                let wanted = rows(&d)[6].clone();
                let pos = d.commit_row(&wanted.hash[..7], &wanted.subject);
                let pos = pos.unwrap_or_else(|| panic!("{:?}", d.visible_labels()));
                press(&mut d, pos, how, &mut || match case < 2 {
                    true => drop(commit_elsewhere(&repo, "came")),
                    false => fs::write(repo.join("a.txt"), "changed\n").expect("write"),
                });
                let menu = ("graph-commit", &wanted.hash);
                let on = match how {
                    PointerButton::Primary => selected(&d.app) == Some(wanted.hash.clone()),
                    _ => crate::popup::context_menu_open(&d.ctx, menu),
                };
                assert!(on, "case {case}");
                d.key(Key::Escape, Modifiers::NONE);
                git(&repo, &["checkout", "-q", "--", "."]);
                refresh(&mut d);
                d.settle_until_still();
            }
            // A branch of the sidebar, one that comes above it.
            let pos = d.target("Local branch nnn").expect("the branch");
            press(&mut d, pos, PointerButton::Secondary, &mut || {
                git(&repo, &["branch", "aaa", "main~1"])
            });
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("'nnn'")),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle_until_still();
            // An entry of a menu, one that comes above it.
            let commit = rows(&d)[6].clone();
            let pos = d.commit_row(&commit.hash[..7], &commit.subject);
            d.click_with(pos.expect("the row"), PointerButton::Secondary);
            d.settle_until_still();
            let pos = d.text_center("\u{E3D4} Create Branch Here…");
            press(
                &mut d,
                pos.expect("the entry"),
                PointerButton::Primary,
                &mut || git(&repo, &["tag", "came", &commit.hash]),
            );
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::CreateBranch { .. })
            ));
            assert_eq!(
                git_line(&repo, &["symbolic-ref", "--short", "HEAD"]),
                "main"
            );
        }
    );
}

/// The button that is down never holds what was read for good: it is taken once the pointer or the focus
/// has left the window, where its release may not be said.
#[test]
fn repo_refresh__e2e_a_button_let_go_outside_the_window_holds_nothing() {
    run_isolated!(
        "repo_refresh__e2e_a_button_let_go_outside_the_window_holds_nothing",
        |area| {
            let (repo, mut d) = opened(area);
            let pos = pos2(700.0, 300.0);
            for focus_lost in [false, true] {
                d.step(vec![Event::PointerMoved(pos)]);
                d.step(vec![button(pos, PointerButton::Primary, true)]);
                let came = commit_elsewhere(&repo, "came");
                d.app.refresh_incremental();
                in_the_time_of_a_click(&mut d, "the read", is_read);
                // The window wakes by itself to look at the button again.
                d.step(Vec::new());
                assert!(is_read(&d));
                match focus_lost {
                    true => d.step_with(Vec::new(), |input| input.focused = false),
                    false => d.step(vec![Event::PointerGone]),
                }
                assert!(!is_read(&d), "focus lost: {focus_lost}");
                assert_eq!(rows(&d)[0].hash, came);
                // And the next ones, the release never said: with the pointer and the focus back too.
                let came = commit_elsewhere(&repo, "came again");
                d.app.refresh_incremental();
                let until = std::time::Instant::now() + Duration::from_secs(30);
                while rows(&d)[0].hash != came {
                    assert!(std::time::Instant::now() < until);
                    d.step(vec![Event::PointerMoved(pos)]);
                    std::thread::sleep(Duration::from_millis(1));
                }
                d.step(vec![Event::PointerMoved(pos)]);
                d.step(vec![button(pos, PointerButton::Primary, false)]);
                d.settle_until_still();
            }
        }
    );
}

/// The lines with the row of the changes come from their thread between the press and the release, and move
/// every commit down by a row: the click is on the one pressed.
#[test]
fn graph_select_commit__e2e_a_click_is_on_the_commit_pressed_though_the_graph_moves() {
    run_isolated!(
        "graph_select_commit__e2e_a_click_is_on_the_commit_pressed_though_the_graph_moves",
        |area| {
            let (repo, mut d) = opened(area);
            for how in [PointerButton::Primary, PointerButton::Secondary] {
                git(&repo, &["checkout", "-q", "--", "."]);
                git(&repo, &["clean", "-fdq"]);
                refresh(&mut d);
                d.settle_until_still();
                fs::write(repo.join("a.txt"), "changed\n").expect("write");
                d.app.refresh_incremental();
                d.run_until("the files", |app| {
                    let repo = app.repo_state.as_ref();
                    repo.is_some_and(|repo| repo.changes == 1)
                });
                let none = crossbeam_channel::never();
                let under_way = d.app.graph_state.lines_under_way.as_mut();
                let held = std::mem::replace(&mut under_way.expect("asked").answer, none);
                d.step(Vec::new());
                let wanted = rows(&d)[6].clone();
                let pos = d.commit_row(&wanted.hash[..7], &wanted.subject);
                let pos = pos.unwrap_or_else(|| panic!("{:?}", d.visible_labels()));
                d.clock += 2.0;
                d.step(vec![Event::PointerMoved(pos)]);
                d.step(vec![button(pos, how, true)]);
                let under_way = d.app.graph_state.lines_under_way.as_mut();
                under_way.expect("still asked").answer = held;
                in_the_time_of_a_click(&mut d, "the lines", |d| d.app.graph_state.last_has_wip);
                d.step(vec![button(pos, how, false)]);
                d.step(Vec::new());
                let menu = ("graph-commit", &wanted.hash);
                let on = match how {
                    PointerButton::Primary => selected(&d.app) == Some(wanted.hash.clone()),
                    _ => crate::popup::context_menu_open(&d.ctx, menu),
                };
                assert!(on, "{how:?}");
                d.key(Key::Escape, Modifiers::NONE);
            }
        }
    );
}

/// The repository goes (a network folder, a disk taken away) with the last rows loaded in view: one read
/// tells it, and no page is asked for until one can read it again. Each frame read all of it, for 500 commits
/// more than the one before. Not on Windows, which renames no folder with a file open in it.
#[cfg(not(windows))]
#[test]
fn graph_load_more__e2e_a_repository_that_is_gone_is_not_read_at_every_frame() {
    run_isolated!(
        "graph_load_more__e2e_a_repository_that_is_gone_is_not_read_at_every_frame",
        |area| {
            let (repo, mut d) = opened(area);
            let limit = d.app.commit_limit;
            fs::rename(repo.join(".git"), repo.join("gone")).expect("take it away");
            scroll_to(&mut d, 1.0e6);
            let reads = d.app.refresh_epoch;
            let until = std::time::Instant::now() + Duration::from_millis(1500);
            while std::time::Instant::now() < until {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(d.app.refresh_epoch - reads <= 2, "{}", d.app.refresh_epoch);
            assert!(d.app.commit_limit <= limit + MORE_COMMITS_PAGE);
            fs::rename(repo.join("gone"), repo.join(".git")).expect("put it back");
            // What the window does by itself every few seconds: then the pages go on.
            d.app.refresh_incremental();
            let loaded = rows(&d).len();
            d.run_until("more rows", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.rows.len() > loaded)
            });
        }
    );
}

/// Two clicks at one place, a commit come between them: no double click, as they are on two commits. The
/// second one's first file was opened.
#[test]
fn graph_select_commit__e2e_two_clicks_on_two_commits_open_no_file() {
    run_isolated!(
        "graph_select_commit__e2e_two_clicks_on_two_commits_open_no_file",
        |area| {
            let repo = fixture_repo(area);
            for n in 0..6 {
                fs::write(repo.join("n.txt"), format!("{n}\n")).expect("write");
                git(&repo, &["add", "n.txt"]);
                git(&repo, &["commit", "-q", "-m", &format!("commit {n}")]);
            }
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            d.settle();
            let shown = rows(&d);
            let pos = d.commit_row(&shown[3].hash[..7], &shown[3].subject);
            let pos = pos.expect("the row");
            let press = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            d.clock += 2.0;
            d.step(vec![Event::PointerMoved(pos)]);
            d.step(vec![press(true)]);
            d.step(vec![press(false)]);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "came"]);
            d.app.refresh_incremental();
            let (clock, until) = (d.clock, std::time::Instant::now());
            while rows(&d)[0].hash == shown[0].hash {
                assert!(until.elapsed() < Duration::from_secs(30));
                d.clock = clock;
                d.step(Vec::new());
            }
            d.clock = clock + 0.1;
            d.step(vec![press(true)]);
            d.step(vec![press(false)]);
            d.settle();
            assert!(d.app.inspector_state.selected_file.is_none());
            assert_eq!(selected(&d.app), Some(shown[2].hash.clone()));
            d.clock += 3.0;
            d.double_click(pos);
            d.run_until("the file", |app| {
                app.inspector_state.selected_file.is_some()
            });
        }
    );
}
