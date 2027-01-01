//! Bringing the graph to a commit chosen elsewhere (`graph.load-more`), and the graph from a commit
//! down (`graph.from-commit`). The defects are those of part (e) of
//! `docs/reviews/ANALISI_F1_F6_dati/inventario.md`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::commit_search::{all_read, filter_by, git_line, search_for, selected, subjects};
use super::*;
use crate::app::graph_jump::{
    REACHED_IN_TESTS, SHOW_GRAPH_FROM_HERE_ITEM, SHOW_IN_GRAPH_ITEM, SHOW_WHOLE_GRAPH,
};
use std::sync::atomic::Ordering;

/// `main` with 700 commits, 50 of them loaded; those of the first 300 reached by loading them.
fn opened(area: &Path) -> (PathBuf, Driver) {
    let repo = long_history_repo(area);
    let d = few(&repo);
    (repo, d)
}

fn few(repo: &Path) -> Driver {
    REACHED_IN_TESTS.store(300, Ordering::Relaxed);
    let config = CtrlGitConfig {
        initial_load_commits: 50,
        repository_refresh_interval_seconds: 3600,
        ..test_config()
    };
    let mut d = Driver::open_with_config(repo, config);
    // One the watcher asks for late has the pages of a jump read with it, not on their own.
    d.only_refreshes_asked_for();
    d.settle();
    assert_eq!(rows(&d), 50);
    d
}

fn rows(d: &Driver) -> usize {
    d.app.repo_state.as_ref().map_or(0, |repo| repo.rows.len())
}

fn hash_of(repo: &Path, rev: &str) -> String {
    git_line(repo, &["rev-parse", rev])
}

/// Whether the row of `hash` is among those on screen, the view at rest.
fn in_view(d: &Driver, hash: &str) -> bool {
    let repo = d.app.repo_state.as_ref().expect("read");
    let Some(at) = repo.rows.iter().position(|row| row.hash == hash) else {
        return false;
    };
    let (top, row) = (d.app.graph_state.current_scroll_y, crate::graph::ROW_HEIGHT);
    let y = at as f32 * row;
    y + 2.0 * row >= top && y < top + 700.0
}

/// The graph ends its way to `hash`: selected and in view, with no jump left on.
fn arrived(d: &mut Driver, hash: &str, what: &str) {
    all_read(d);
    let wanted = hash.to_string();
    d.run_until(what, move |app| {
        !app.is_refreshing
            && app.graph_jump.is_none()
            && app.graph_state.scroll_to_hash.is_none()
            && app.graph_state.target_scroll_y.is_none()
            && app.selected_hashes.contains(&wanted)
    });
    d.settle();
    assert_eq!(d.app.active_tab, AppTab::Graph, "{what}");
    assert!(in_view(d, hash), "{what}: not in view");
}

/// Why the graph did not go to the commit selected.
fn missed(d: &Driver) -> String {
    let missed = d.app.graph_not_reached.as_ref();
    missed.map(|missed| missed.why.clone()).unwrap_or_default()
}

fn from(d: &Driver) -> Option<&str> {
    d.app.graph_place.from.as_deref()
}

/// D1: from the history of a file and from *Range-Diff*, a commit not loaded is brought into view:
/// near, with the pages up to it; far, with the graph from it down.
#[test]
fn graph_load_more__show_in_graph_reaches_a_commit_not_loaded() {
    run_isolated!(
        "graph_load_more__show_in_graph_reaches_a_commit_not_loaded",
        |area| {
            let (repo, mut d) = opened(area);
            // A file's history lists `a.txt`'s first commit, 700 down.
            let base = git_line(
                &repo,
                &["log", "--format=%H", "-1", "main", "--", "dir/b.txt"],
            );
            d.click_label("b.txt");
            d.settle();
            d.click_label("File History");
            d.run_until("the file's history", |app| {
                (app.file_history.as_ref())
                    .is_some_and(|history| history.entries.is_some() && !history.loading)
            });
            d.settle();
            let subject = git_line(&repo, &["log", "-1", "--format=%s", &base]);
            d.context_click_label(&subject);
            d.settle();
            d.click_label("Show in Graph");
            arrived(&mut d, &base, "a file's history");
            assert_eq!(from(&d), Some(base.as_str()), "too far to load");
            assert!(rows(&d) < 50, "the rows above it are not loaded");
            d.click_label(SHOW_WHOLE_GRAPH);
            all_read(&mut d);
            assert_eq!((from(&d), rows(&d)), (None, 50));

            // *Range-Diff* of the commit 200 down with the one before it.
            let near = hash_of(&repo, "main~200");
            d.app
                .open_range_diff("main~202".into(), "main~200".into(), "main~203".into());
            d.run_until("the comparison", |app| {
                (app.range_diff.as_ref()).is_some_and(|range| !range.window.reading)
            });
            d.settle();
            let action = crate::modals::range_diff::RangeDiffAction::ShowCommit(near.clone());
            d.app.range_diff_action(action);
            assert!(d.app.range_diff.is_none());
            arrived(&mut d, &near, "Range-Diff");
            assert_eq!(from(&d), None, "near enough to load");
            assert!((200..=400).contains(&rows(&d)), "{}", rows(&d));
        }
    );
}

/// D2: the parent clicked in the details scrolls the graph to it, loaded or not.
#[test]
fn graph_load_more__a_parent_clicked_in_the_details_moves_the_graph() {
    run_isolated!(
        "graph_load_more__a_parent_clicked_in_the_details_moves_the_graph",
        |area| {
            let (repo, mut d) = opened(area);
            let merge = hash_of(&repo, "main");
            // The other parent of the merge is a commit older than the 700 before it.
            let side = hash_of(&repo, "main^2");
            d.app.select_commit(merge.clone());
            all_read(&mut d);
            d.click_label(&side[..7]);
            all_read(&mut d);
            assert_eq!(selected(&d.app), Some(side.clone()));
            // Past those reached by loading: the graph stays, and says why.
            assert!(
                missed(&d).contains("more than 300 commits down"),
                "{}",
                missed(&d)
            );
            assert_eq!((from(&d), rows(&d)), (None, 50));
            let first = hash_of(&repo, "main~1");
            d.app.select_commit(merge);
            all_read(&mut d);
            // Loaded, but scrolled away from.
            d.app.graph_state.pending_scroll_y = Some(900.0);
            d.settle();
            d.click_label(&first[..7]);
            arrived(&mut d, &first, "the first parent");
        }
    );
}

/// D3: *Finish and Show in Graph* goes to the first bad commit wherever the graph was scrolled.
#[test]
fn graph_load_more__finish_and_show_in_graph_goes_to_the_commit() {
    run_isolated!(
        "graph_load_more__finish_and_show_in_graph_goes_to_the_commit",
        |area| {
            let (repo, mut d) = opened(area);
            let bad = hash_of(&repo, "main~150");
            git(&repo, &["checkout", "-q", "dir/b.txt"]);
            git(&repo, &["bisect", "start", "main~150", "main~151"]);
            refresh(&mut d);
            d.run_until("the bisect", |app| app.bisect_view.is_some());
            all_read(&mut d);
            d.app.bisect_open = true;
            d.app.graph_state.pending_scroll_y = Some(0.0);
            d.settle();
            d.app
                .handle_bisect_action(crate::bisect_panel::BisectAction::Finish(Some(bad.clone())));
            d.run_until("the bisect to end", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && (app.repo_state.as_ref()).is_some_and(|repo| repo.bisect.is_none())
            });
            arrived(&mut d, &bad, "the first bad commit");
        }
    );
}

fn refresh(d: &mut Driver) {
    d.app.refresh_state();
    all_read(d);
}

/// D4, D6: a commit of a hidden branch is said not to be shown, with the reason and the way to it;
/// no jump stays on to move the view later, when a page brings it or the branch is shown again.
#[test]
fn graph_load_more__a_commit_of_a_hidden_branch_is_said_and_no_jump_stays_on() {
    run_isolated!(
        "graph_load_more__a_commit_of_a_hidden_branch_is_said_and_no_jump_stays_on",
        |area| {
            let repo = long_history_repo(area);
            // Newer than the commit it is made on, whose date is years ahead.
            let tree = hash_of(&repo, "main~10^{tree}");
            let date = "2000000000 +0000";
            let made = Command::new("git")
                .args(["commit-tree", &tree, "-p", "main~10", "-m", "apart"])
                .env("GIT_AUTHOR_DATE", date)
                .env("GIT_COMMITTER_DATE", date)
                .current_dir(&repo)
                .output()
                .expect("git commit-tree");
            let made = String::from_utf8_lossy(&made.stdout).trim().to_string();
            git(&repo, &["branch", "apart", &made]);
            let apart = hash_of(&repo, "apart");
            let mut d = few(&repo);
            d.app.muted_branches.insert("apart".into());
            refresh(&mut d);
            let before = rows(&d);
            d.app.select_commit(apart.clone());
            all_read(&mut d);
            // In a graph this long, where it is not can't be told from too far.
            assert!(!missed(&d).is_empty());
            assert_eq!(rows(&d), before, "nothing loaded for it");
            assert!(d.app.graph_state.scroll_to_hash.is_none(), "D6");
            // Shown again, the view does not jump away.
            d.app.graph_state.pending_scroll_y = Some(600.0);
            d.settle();
            d.app.muted_branches.clear();
            refresh(&mut d);
            assert!((d.app.graph_state.current_scroll_y - 600.0).abs() < 30.0);
            // The button beside the reason goes there.
            d.app.muted_branches.insert("apart".into());
            refresh(&mut d);
            d.app.select_commit(apart.clone());
            all_read(&mut d);
            d.click_label("Show in Graph");
            arrived(&mut d, &apart, "the button of the note");
            assert_eq!(from(&d), Some(apart.as_str()));
            assert_eq!(subjects(&d.app)[..2], ["apart", "main 690"]);
        }
    );
}

/// D5: with a branch alone the place of a commit is counted in what is shown: only the pages up to
/// it are read, however many commits the other branches have.
#[test]
fn graph_load_more__in_solo_only_the_pages_up_to_the_commit_are_read() {
    run_isolated!(
        "graph_load_more__in_solo_only_the_pages_up_to_the_commit_are_read",
        |area| {
            let repo = long_history_repo(area);
            // 100 commits from the start of the history, none of them among the 700.
            git(&repo, &["checkout", "-q", "-f", "-b", "old", "main~701"]);
            for n in 0..100 {
                git(
                    &repo,
                    &["commit", "-q", "--allow-empty", "-m", &format!("old {n}")],
                );
            }
            fs::write(repo.join("new.txt"), "x\n").expect("a change");
            let mut d = few(&repo);
            d.app.set_solo(Some("refs/heads/old".into()));
            all_read(&mut d);
            assert_eq!(rows(&d), 50);
            let wanted = hash_of(&repo, "old~60");
            d.app.select_commit(wanted.clone());
            arrived(&mut d, &wanted, "in solo");
            // `git rev-list --count --all` said some 740: the whole branch was read.
            assert!(rows(&d) >= 61, "{}", rows(&d));
            let limit = d.app.commit_limit;
            assert!(limit <= 61 + 150 + 50, "asked for {limit}");
        }
    );
}

/// D7, D30: an entry of the reflog. A lost commit loads nothing and is shown with what comes before
/// it; a stash with no row, hidden or not, is reached by the commit it was made on.
#[test]
fn graph_load_more__a_reflog_entry_brings_the_graph_to_its_commit() {
    run_isolated!(
        "graph_load_more__a_reflog_entry_brings_the_graph_to_its_commit",
        |area| {
            let repo = long_history_repo(area);
            git(&repo, &["checkout", "-q", "dir/b.txt"]);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "lost work"]);
            let lost = hash_of(&repo, "HEAD");
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            // A stash made 150 commits down.
            git(&repo, &["checkout", "-q", "main~150"]);
            fs::write(repo.join("dir/b.txt"), "stashed\n").expect("edit");
            git(&repo, &["stash", "push", "-q"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("new.txt"), "x\n").expect("a change");
            let (stash, base) = (hash_of(&repo, "stash@{0}"), hash_of(&repo, "main~150"));
            let mut d = few(&repo);
            // Chosen by itself: said, nothing loaded.
            d.app.select_commit(lost.clone());
            all_read(&mut d);
            assert!(!missed(&d).is_empty());
            assert_eq!(rows(&d), 50, "D7");
            // *View in Commit Graph*: the graph from it.
            d.app.show_in_graph(lost.clone());
            arrived(&mut d, &lost, "a lost commit");
            assert_eq!(subjects(&d.app)[..2], ["lost work", "merge"]);
            d.app.show_whole_graph();
            all_read(&mut d);
            // D19: the stashes hidden, its base not loaded.
            d.app.hide_stashes = true;
            refresh(&mut d);
            for asked in [false, true] {
                d.app.selected_hashes.clear();
                match asked {
                    true => d.app.show_in_graph(stash.clone()),
                    false => d.app.select_commit(stash.clone()),
                }
                arrived_beside(&mut d, &stash, &base);
                refresh(&mut d);
                d.app.graph_state.pending_scroll_y = Some(0.0);
                d.settle();
            }
        }
    );
}

/// `stash` is selected, and `base`, the commit it was made on, in view.
fn arrived_beside(d: &mut Driver, stash: &str, base: &str) {
    all_read(d);
    d.run_until("the base of the stash", |app| {
        app.graph_jump.is_none()
            && app.graph_state.scroll_to_hash.is_none()
            && app.graph_state.target_scroll_y.is_none()
    });
    d.settle();
    assert_eq!(selected(&d.app).as_deref(), Some(stash));
    assert!(in_view(d, base), "{}", missed(d));
    assert_eq!(from(d), None);
}

/// D29: an arrow held down in the reflog asks nothing for the entries it passes; back on the graph,
/// it goes to the last one, once.
#[test]
fn graph_load_more__the_arrows_in_the_reflog_count_nothing() {
    run_isolated!(
        "graph_load_more__the_arrows_in_the_reflog_count_nothing",
        |area| {
            let repo = long_history_repo(area);
            git(&repo, &["checkout", "-q", "dir/b.txt"]);
            for n in 0..30 {
                git(&repo, &["checkout", "-q", &format!("main~{}", 100 + n)]);
            }
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("new.txt"), "x\n").expect("a change");
            let mut d = few(&repo);
            d.click_label("Reflog");
            d.run_until("the reflog", |app| app.reflog_state.entries.len() > 30);
            all_read(&mut d);
            let asked = last_git_command_id();
            for _ in 0..20 {
                d.key(Key::ArrowDown, Modifiers::NONE);
            }
            all_read(&mut d);
            let counts = |since| -> Vec<String> {
                git_commands_since(&repo, since)
                    .into_iter()
                    .filter(|command| command.contains("rev-list"))
                    .collect()
            };
            assert_eq!(counts(asked), Vec::<String>::new());
            let last = selected(&d.app).expect("an entry");
            assert_ne!(last, hash_of(&repo, "main"));
            assert_eq!(rows(&d), 50);
            d.click_label("Graph");
            arrived(&mut d, &last, "back on the graph");
            assert_eq!(counts(asked).len(), 1, "{:?}", counts(asked));
        }
    );
}

/// D28: git can't say where the commit is: that is said, and *Show in Graph* shows it all the same.
#[cfg(unix)]
#[test]
fn graph_load_more__a_place_that_cannot_be_counted_is_said() {
    use std::os::unix::fs::PermissionsExt;
    run_isolated!(
        "graph_load_more__a_place_that_cannot_be_counted_is_said",
        |area| {
            let (repo, mut d) = opened(area);
            let real = ctrlgit_core::git::exec::find_system_git().expect("git");
            let script = area.join("git-that-fails");
            fs::write(
                &script,
                format!(
                    "#!/bin/sh\ncase \"$*\" in\n*rev-list*) echo 'fatal: no count today' >&2; exit 128;;\n\
                     esac\nexec '{}' \"$@\"\n",
                    real.display()
                ),
            )
            .expect("write the script");
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("make it run");
            d.app.config.git_use_custom_executable = true;
            d.app.config.git_executable_path = script.to_string_lossy().into_owned();
            ctrlgit_core::git::exec::set_git_executable(Some(&script));
            let near = hash_of(&repo, "main~200");
            d.app.select_commit(near.clone());
            all_read(&mut d);
            assert!(missed(&d).contains("no count today"), "{}", missed(&d));
            assert_eq!(rows(&d), 50);
            d.app.show_in_graph(near.clone());
            arrived(&mut d, &near, "from it down");
            assert_eq!(from(&d), Some(near.as_str()));
        }
    );
}

fn scroll_a_little(d: &mut Driver) {
    let center = Pos2::new(600.0, 500.0);
    d.step(vec![
        Event::PointerMoved(center),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -60.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        },
    ]);
}

/// The view moved by hand while a jump loads: it stays where the user put it.
#[test]
fn graph_load_more__scrolling_by_hand_ends_a_jump() {
    run_isolated!("graph_load_more__scrolling_by_hand_ends_a_jump", |area| {
        let (repo, mut d) = opened(area);
        let near = hash_of(&repo, "main~200");
        d.app.select_commit(near);
        assert!(d.app.graph_jump.is_some());
        scroll_a_little(&mut d);
        d.run_until("the pages", |app| {
            app.graph_jump.is_none() && app.reads_pending == 0
        });
        all_read(&mut d);
        assert!(d.app.graph_state.current_scroll_y < 1_000.0);
    });
}

/// *Show in Graph* on a commit of a hidden branch, and the last page of the graph comes before git says
/// where the commit is: the page has not got it, and took it for gone. Nothing was selected any more,
/// and the graph stayed where it was.
#[test]
fn graph_load_more__a_page_that_lacks_the_commit_gone_to_does_not_end_the_jump() {
    run_isolated!(
        "graph_load_more__a_page_that_lacks_the_commit_gone_to_does_not_end_the_jump",
        |area| {
            let (repo, mut d) = opened(area);
            let hidden = hash_of(&repo, "side");
            d.app.set_solo(Some("refs/heads/main".into()));
            all_read(&mut d);
            d.app.show_in_graph(hidden.clone());
            assert!(d.app.graph_jump.is_some(), "git is asked where it is");
            let mut page = d.app.repo_state.clone().expect("a repository");
            page.has_more = false;
            d.app.follow_commits_gone(&page, None);
            arrived(&mut d, &hidden, "from it down");
            assert_eq!(from(&d), Some(hidden.as_str()));
        }
    );
}

/// A stash dropped while the graph goes to it is let go, as at any other time.
#[test]
fn graph_load_more__a_stash_dropped_during_the_jump_to_it_is_let_go() {
    run_isolated!(
        "graph_load_more__a_stash_dropped_during_the_jump_to_it_is_let_go",
        |area| {
            let repo = long_history_repo(area);
            git(&repo, &["reset", "-q", "--hard"]);
            git(&repo, &["clean", "-fdq"]);
            git(&repo, &["checkout", "-q", "--detach", "main~200"]);
            fs::write(repo.join("a.txt"), "stashed\n").expect("write");
            git(&repo, &["add", "-A"]);
            git(&repo, &["stash", "push", "-q", "-m", "deep"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("new.txt"), "x\n").expect("write");
            let stash = hash_of(&repo, "stash@{0}");
            let mut d = few(&repo);
            // Held until the stash is seen gone: they end the jump.
            let pages = std::mem::replace(&mut d.app.more_commits_rx, crossbeam_channel::never());
            d.app.show_in_graph(stash.clone());
            assert!(d.app.graph_jump.is_some(), "its base is not loaded");
            d.run_until("the pages up to it", |app| app.more_commits_epoch.is_some());
            git(&repo, &["stash", "drop", "-q"]);
            d.app.refresh_state();
            d.run_until("the stash gone", |app| {
                let repo = app.repo_state.as_ref();
                !app.is_refreshing && repo.is_some_and(|repo| repo.stashes.is_empty())
            });
            d.app.more_commits_rx = pages;
            d.run_until("the end of the jump", |app| app.graph_jump.is_none());
            all_read(&mut d);
            assert!(!d.app.selected_hashes.contains(&stash));
            assert_eq!(from(&d), None);
        }
    );
}

/// The jump to `near` with its pages held back until the history moved, by a commit made in a terminal;
/// `meanwhile` comes before that.
fn history_moves_under_a_jump(area: &Path, asked: bool, meanwhile: fn(&mut Driver)) -> Driver {
    let area = area.join(format!("asked-{asked}"));
    fs::create_dir_all(&area).expect("create");
    let (repo, mut d) = opened(&area);
    let near = hash_of(&repo, "main~150");
    // Before they are asked for: they can come in the frame that asks.
    let pages = std::mem::replace(&mut d.app.more_commits_rx, crossbeam_channel::never());
    match asked {
        true => d.app.show_in_graph(near),
        false => d.app.select_commit(near),
    }
    d.run_until("its pages asked for", |app| {
        app.more_commits_epoch.is_some()
    });
    assert!(d.app.graph_jump.is_some(), "it is not loaded");
    meanwhile(&mut d);
    let new = ["commit", "-q", "--allow-empty", "-m", "in a terminal"];
    git(&repo, &new);
    d.app.refresh_state();
    d.run_until("the new commit", |app| {
        !app.is_refreshing && subjects(app).iter().any(|subject| subject == new[4])
    });
    d.app.more_commits_rx = pages;
    d
}

/// The history moves while the pages up to the commit gone to are read: they are of the one before,
/// and are thrown away. The jump starts again from the new one; it ended there, with a reason that
/// was not so, or with the graph from the commit though it is near.
#[test]
fn graph_load_more__a_jump_goes_on_when_the_history_moves_under_it() {
    run_isolated!(
        "graph_load_more__a_jump_goes_on_when_the_history_moves_under_it",
        |area| {
            for asked in [false, true] {
                let mut d = history_moves_under_a_jump(area, asked, |_| {});
                let near = selected(&d.app).expect("still selected");
                arrived(&mut d, &near, "the commit gone to");
                assert_eq!(from(&d), None, "asked {asked}");
                assert_eq!(missed(&d), "", "asked {asked}");
            }
        }
    );
}

/// Scrolled by hand meanwhile, the view stays where it was put: the jump does not start again.
#[test]
fn graph_load_more__a_jump_the_user_scrolled_away_from_does_not_start_again() {
    run_isolated!(
        "graph_load_more__a_jump_the_user_scrolled_away_from_does_not_start_again",
        |area| {
            for asked in [false, true] {
                let mut d = history_moves_under_a_jump(area, asked, |d| {
                    scroll_a_little(d);
                });
                all_read(&mut d);
                d.settle();
                assert!(d.app.graph_jump.is_none(), "asked {asked}");
                assert!(
                    d.app.graph_state.current_scroll_y < 1_000.0,
                    "asked {asked}"
                );
                assert_eq!(from(&d), None, "asked {asked}");
            }
        }
    );
}

/// A commit in the graph and rewritten while the graph goes to it is followed to its new version.
#[test]
fn graph_load_more__a_commit_rewritten_during_the_jump_is_followed() {
    run_isolated!(
        "graph_load_more__a_commit_rewritten_during_the_jump_is_followed",
        |area| {
            let (repo, mut d) = opened(area);
            let old = hash_of(&repo, "main");
            d.app.show_in_graph(hash_of(&repo, "main~200"));
            // The answer of the count is still to come.
            d.app.selected_hashes = [old.clone()].into();
            d.app.graph_jump.as_mut().expect("a jump").selected = old.clone();
            git(&repo, &["commit", "-q", "--amend", "-m", "written again"]);
            refresh(&mut d);
            let new = hash_of(&repo, "main");
            assert_eq!(selected(&d.app).as_deref(), Some(new.as_str()));
        }
    );
}

/// *Show Graph From Here*, on a commit, a branch and in the palette: the commit and what comes before
/// it, as `git log <commit>` lists them, without the row of the changes; a bar says so, and its
/// button, `Esc` and the palette bring the graph back where it was.
#[test]
fn graph_from_commit__shows_what_comes_before_it_and_goes_back_where_it_was() {
    run_isolated!(
        "graph_from_commit__shows_what_comes_before_it_and_goes_back_where_it_was",
        |area| {
            let (repo, mut d) = opened(area);
            // Scrolled down, two pages loaded.
            d.app.load_more_commits(100);
            all_read(&mut d);
            assert_eq!(rows(&d), 150);
            d.app.graph_state.pending_scroll_y = Some(2_000.0);
            d.settle();
            let place = d.app.graph_state.current_scroll_y;
            let limit = d.app.commit_limit;
            let commit = hash_of(&repo, "main~400");
            let log = git_stdout(&repo, &["log", "--format=%H", "-50", &commit]);
            for way in ["button", "esc", "palette"] {
                d.app.show_graph_from(commit.clone());
                all_read(&mut d);
                let shown = d.app.repo_state.as_ref().expect("read");
                let shown: Vec<&str> = shown.rows.iter().map(|row| row.hash.as_str()).collect();
                assert_eq!(shown, log.lines().collect::<Vec<_>>());
                assert_eq!(selected(&d.app).as_ref(), Some(&commit));
                assert_eq!(d.app.graph_state.current_scroll_y, 0.0);
                assert!(!d.app.graph_state.last_has_wip, "the changes came after");
                assert!(d.has("Graph from a commit:"), "{:?}", d.visible_labels());
                assert_eq!(d.layout_problems(), Vec::<String>::new());
                match way {
                    "button" => d.click_label(SHOW_WHOLE_GRAPH),
                    "esc" => d.key(Key::Escape, Modifiers::NONE),
                    _ => d.app.execute_palette_command(
                        crate::modals::command_palette::PaletteCommand::ShowWholeGraph,
                    ),
                }
                all_read(&mut d);
                assert_eq!((from(&d), rows(&d)), (None, 150), "{way}");
                assert_eq!(d.app.commit_limit, limit, "{way}");
                let now = d.app.graph_state.current_scroll_y;
                assert!((now - place).abs() < 2.0, "{way}: {now} for {place}");
            }
            // From the commit's menu and from a branch's.
            let short = hash_of(&repo, "main~62");
            d.app.graph_state.pending_scroll_y = Some(60.0 * crate::graph::ROW_HEIGHT);
            d.settle();
            let row = d.commit_row(&short[..7], "main 638").expect("its row");
            d.click_with(row, PointerButton::Secondary);
            d.settle();
            d.click_label(SHOW_GRAPH_FROM_HERE_ITEM);
            all_read(&mut d);
            assert_eq!(from(&d), Some(short.as_str()));
            d.app.show_whole_graph();
            all_read(&mut d);
            let side = hash_of(&repo, "side");
            let action = crate::branch_menu::BranchAction::ShowGraphFrom(side.clone());
            d.app
                .handle_branch_action(&egui::Context::default(), action);
            all_read(&mut d);
            assert_eq!(subjects(&d.app)[0], "side");
        }
    );
}

/// What was filtered stays as it was under the graph from a commit, and choosing another view
/// leaves it.
#[test]
fn graph_from_commit__solo_and_the_path_filter_come_back_after() {
    run_isolated!(
        "graph_from_commit__solo_and_the_path_filter_come_back_after",
        |area| {
            let (repo, mut d) = opened(area);
            d.app.set_solo(Some("refs/heads/side".into()));
            all_read(&mut d);
            let alone = subjects(&d.app);
            let commit = hash_of(&repo, "main~300");
            d.app.show_graph_from(commit.clone());
            all_read(&mut d);
            assert_eq!(subjects(&d.app)[0], "main 400");
            assert!(!d.has("Show All Branches"), "one bar at a time");
            // A refresh stays there.
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "newer"]);
            refresh(&mut d);
            assert_eq!(subjects(&d.app)[0], "main 400");
            // The way goes on from another commit, and back in one step.
            d.app.show_graph_from(hash_of(&repo, "main~500"));
            all_read(&mut d);
            d.app.show_whole_graph();
            all_read(&mut d);
            assert_eq!(subjects(&d.app), alone);
            d.app.set_solo(None);
            all_read(&mut d);
            d.app.set_graph_path_filter(Some("dir".into()));
            all_read(&mut d);
            let of_the_path = subjects(&d.app);
            assert!(d.has("Path Filter:"));
            d.app.show_graph_from(commit);
            all_read(&mut d);
            assert_eq!(rows(&d), 50);
            assert!(!d.has("Path Filter:"), "it is not filtered now");
            // Esc is the way back from there, not the end of the filter.
            d.key(Key::Escape, Modifiers::NONE);
            all_read(&mut d);
            assert_eq!(from(&d), None);
            assert_eq!(subjects(&d.app), of_the_path);
            // Another view chosen from there takes its place.
            d.app.show_graph_from(hash_of(&repo, "main~500"));
            all_read(&mut d);
            d.app.set_solo(Some("refs/heads/main".into()));
            all_read(&mut d);
            assert_eq!(from(&d), None);
            assert!(subjects(&d.app)[0] != "main 200");
        }
    );
}

/// The way of a search through the whole history: a commit found far down is shown in the graph
/// from the menu of its row, and what is searched there is what the graph shows.
#[test]
fn graph_from_commit__a_commit_found_far_down_is_shown_with_what_comes_before_it() {
    run_isolated!(
        "graph_from_commit__a_commit_found_far_down_is_shown_with_what_comes_before_it",
        |area| {
            let (repo, mut d) = opened(area);
            d.only_refreshes_asked_for();
            filter_by(&mut d, "\"main 100\"");
            let found = hash_of(&repo, "main~600");
            assert_eq!(selected(&d.app).as_ref(), Some(&found));
            let asked = last_git_command_id();
            let epoch = d.app.refresh_epoch;
            let row = d.commit_row(&found[..7], "main 100").expect("its row");
            d.click_with(row, PointerButton::Secondary);
            d.settle();
            d.click_label(SHOW_IN_GRAPH_ITEM);
            arrived(&mut d, &found, "a commit found");
            assert_eq!(from(&d), Some(found.as_str()));
            assert_eq!(d.app.refresh_epoch, epoch + 1, "one read");
            assert!(!d.app.graph_search_open);
            let counted = |command: &String| command.contains("rev-list");
            let counted = git_commands_since(&repo, asked).into_iter().find(counted);
            assert_eq!(counted, None, "its place is known");
            // A search from there is of what is shown.
            filter_by(&mut d, "\"main 300\"");
            assert_eq!(subjects(&d.app), Vec::<String>::new());
            search_for(&mut d, "\"main 90\"");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the commit found", |app| subjects(app) == ["main 90"]);
            d.key(Key::Escape, Modifiers::NONE);
            all_read(&mut d);
            assert_eq!(subjects(&d.app)[0], "main 100");
            // Near, the pages up to it are loaded instead.
            d.app.show_whole_graph();
            all_read(&mut d);
            filter_by(&mut d, "\"main 500\"");
            let near = selected(&d.app).expect("found");
            d.app.show_in_graph(near.clone());
            arrived(&mut d, &near, "a commit found near");
            assert_eq!(from(&d), None);
        }
    );
}

/// *Show in Graph* of a commit the graph from another one does not have goes back to the whole one
/// when it is near there.
#[test]
fn graph_from_commit__show_in_graph_goes_back_to_the_whole_graph_for_a_commit_after_it() {
    run_isolated!(
        "graph_from_commit__show_in_graph_goes_back_to_the_whole_graph_for_a_commit_after_it",
        |area| {
            let (repo, mut d) = opened(area);
            d.app.show_graph_from(hash_of(&repo, "main~400"));
            all_read(&mut d);
            let later = hash_of(&repo, "main~100");
            d.app.select_commit(later.clone());
            all_read(&mut d);
            assert!(!missed(&d).is_empty(), "chosen by the way: the graph stays");
            assert!(from(&d).is_some());
            d.click_label("Show in Graph");
            arrived(&mut d, &later, "after the one shown from");
            assert_eq!(from(&d), None);
        }
    );
}

/// Back to the whole graph the commit chosen stays chosen, also where that graph lacks it: one no
/// branch has any more, one of a hidden branch. Nor does HEAD take its place.
#[test]
fn graph_from_commit__the_commit_chosen_stays_on_the_way_back() {
    run_isolated!(
        "graph_from_commit__the_commit_chosen_stays_on_the_way_back",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "apart"]);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "apart"]);
            let hidden = hash_of(&repo, "HEAD");
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "lost work"]);
            let lost = hash_of(&repo, "HEAD");
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            fs::write(repo.join("new.txt"), "x\n").expect("a change");
            let mut d = Driver::open(&repo);
            d.app.muted_branches.insert("apart".into());
            refresh(&mut d);
            for commit in [&lost, &hidden] {
                d.app.show_in_graph(commit.clone());
                all_read(&mut d);
                assert_eq!(from(&d), Some(commit.as_str()));
                d.click_label(SHOW_WHOLE_GRAPH);
                all_read(&mut d);
                assert_eq!(from(&d), None);
                assert_eq!(selected(&d.app).as_ref(), Some(commit));
            }
            // It is let go once its branch is: nothing has it any more.
            refresh(&mut d);
            assert_eq!(selected(&d.app).as_ref(), Some(&hidden));
            git(&repo, &["branch", "-D", "apart"]);
            refresh(&mut d);
            assert_eq!(selected(&d.app), None);
        }
    );
}

/// From a commit found, the way back is to where the graph was before the search.
#[test]
fn graph_from_commit__from_a_commit_found_it_goes_back_where_the_graph_was() {
    run_isolated!(
        "graph_from_commit__from_a_commit_found_it_goes_back_where_the_graph_was",
        |area| {
            let (repo, mut d) = opened(area);
            d.app.load_more_commits(200);
            all_read(&mut d);
            d.app.graph_state.pending_scroll_y = Some(3000.0);
            d.settle();
            let at = d.app.graph_state.current_scroll_y;
            assert!(at > 2000.0, "{at}");
            filter_by(&mut d, "\"main 100\"");
            assert_eq!(selected(&d.app), Some(hash_of(&repo, "main~600")));
            d.app.show_graph_from(hash_of(&repo, "main~600"));
            all_read(&mut d);
            d.app.graph_state.pending_scroll_y = Some(700.0);
            d.settle();
            d.app.show_whole_graph();
            all_read(&mut d);
            assert_eq!(d.app.graph_state.current_scroll_y, at);
            // Another tab before the whole graph is back changes nothing.
            let other = repo_named(area, "other");
            d.app.show_graph_from(hash_of(&repo, "main~400"));
            all_read(&mut d);
            d.app.show_whole_graph();
            for tab in [&other, &repo] {
                d.app.open_repository(tab.to_string_lossy().into_owned());
                all_read(&mut d);
            }
            assert_eq!(d.app.graph_state.current_scroll_y, at, "another tab");
            assert_eq!(subjects(&d.app)[0], "merge");
            // Nor does opening again the repository shown.
            d.app.show_graph_from(hash_of(&repo, "main~400"));
            all_read(&mut d);
            d.app.show_whole_graph();
            d.app.open_repository(repo.to_string_lossy().into_owned());
            all_read(&mut d);
            // It opens with the first commits: the place comes with the page that has it.
            d.run_until("the page with the place", |app| {
                app.graph_state.pending_top.is_none() && app.more_commits_epoch.is_none()
            });
            d.settle();
            assert_eq!(d.app.graph_state.current_scroll_y, at, "opened again");
            // From the top, with the row of the changes there, it is the top.
            fs::write(repo.join("new.txt"), "x\n").expect("a change");
            refresh(&mut d);
            d.app.graph_state.pending_scroll_y = Some(0.0);
            d.settle();
            assert!(d.app.graph_state.last_has_wip);
            for search in [false, true] {
                if search {
                    filter_by(&mut d, "\"main 100\"");
                }
                d.app.show_graph_from(hash_of(&repo, "main~400"));
                all_read(&mut d);
                d.app.graph_state.pending_scroll_y = Some(700.0);
                d.settle();
                d.app.show_whole_graph();
                all_read(&mut d);
                assert_eq!(d.app.graph_state.current_scroll_y, 0.0, "search {search}");
            }
        }
    );
}

/// The history can't be read on the way back: the commits shown from one down are not passed off for
/// the whole graph, and it is said.
#[test]
fn graph_from_commit__its_commits_are_not_the_whole_graph_when_that_is_unread() {
    run_isolated!(
        "graph_from_commit__its_commits_are_not_the_whole_graph_when_that_is_unread",
        |area| {
            let repo = long_history_repo(area);
            git(&repo, &["branch", "hidden", "HEAD~3"]);
            git(&repo, &["pack-refs", "--all"]);
            let mut d = few(&repo);
            // Hidden branches are not known without the branches: the history can't be read.
            d.app.muted_branches.insert("hidden".into());
            refresh(&mut d);
            let whole = subjects(&d.app);
            d.app.show_graph_from(hash_of(&repo, "main~400"));
            all_read(&mut d);
            let packed = fs::read(repo.join(".git/packed-refs")).expect("packed-refs");
            fs::write(repo.join(".git/packed-refs"), "not a reference\n").expect("damage it");
            ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
            d.app.show_whole_graph();
            all_read(&mut d);
            assert_eq!(from(&d), None);
            assert_eq!(rows(&d), 0, "{:?}", subjects(&d.app).first());
            assert!(
                d.has_text_starting_with("Can't read"),
                "{:?}",
                d.visible_labels()
            );
            fs::write(repo.join(".git/packed-refs"), packed).expect("mend it");
            ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
            refresh(&mut d);
            assert_eq!(subjects(&d.app), whole);
        }
    );
}

/// The commit is not in the repository any more: the whole graph is shown, and that is said.
#[test]
fn graph_from_commit__a_commit_pruned_brings_the_whole_graph_back() {
    run_isolated!(
        "graph_from_commit__a_commit_pruned_brings_the_whole_graph_back",
        |area| {
            let repo = long_history_repo(area);
            git(&repo, &["checkout", "-q", "dir/b.txt"]);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "lost work"]);
            let lost = hash_of(&repo, "HEAD");
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            fs::write(repo.join("new.txt"), "x\n").expect("a change");
            let mut d = few(&repo);
            for in_process in [true, false] {
                let tree = hash_of(&repo, "HEAD^{tree}");
                let message = format!("lost {in_process}");
                let parent = hash_of(&repo, "HEAD");
                let lost = match in_process {
                    true => lost.clone(),
                    false => git_line(
                        &repo,
                        &["commit-tree", &tree, "-p", &parent, "-m", &message],
                    ),
                };
                d.app.config.git_in_process_reads = in_process;
                d.app.show_graph_from(lost.clone());
                all_read(&mut d);
                assert!(subjects(&d.app)[0].starts_with("lost"));
                git(&repo, &["reflog", "expire", "--expire=now", "--all"]);
                git(&repo, &["prune", "--expire=now"]);
                ctrlgit_core::git::inproc::forget_repository(&d.app.repo_root);
                refresh(&mut d);
                assert_eq!(from(&d), None, "in process {in_process}");
                assert_eq!(subjects(&d.app)[0], "merge");
                assert_eq!(selected(&d.app), None, "nothing in its place");
                let said = status_text(&d.app);
                assert!(said.contains("no longer in the repository"), "{said}");
            }
        }
    );
}

/// Tags and a remote branch on no commit, each with what it is said to name: git lets them name
/// anything (the Linux kernel's `v2.6.11` is of a folder).
fn tag_no_commits(repo: &Path) -> Vec<(&'static str, &'static str)> {
    git(repo, &["tag", "-a", "-m", "x", "folder", "HEAD^{tree}"]);
    git(repo, &["tag", "folder-light", "HEAD^{tree}"]);
    git(repo, &["tag", "-a", "-m", "x", "folder-again", "folder"]);
    git(repo, &["tag", "-a", "-m", "x", "file", "HEAD:a.txt"]);
    let tree = hash_of(repo, "HEAD^{tree}");
    git(repo, &["update-ref", "refs/remotes/origin/odd", &tree]);
    vec![
        ("folder", "a folder of files"),
        ("folder-light", "a folder of files"),
        ("folder-again", "a folder of files"),
        ("file", "a file"),
    ]
}

/// Two commits, all of them loaded.
fn short_history(area: &Path) -> PathBuf {
    let repo = repo_named(area, "short");
    fs::write(repo.join("a.txt"), "x\n").expect("write a file");
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-q", "-m", "a file"]);
    repo
}

/// A tag on no commit was said to be too far down the graph, or in no branch, after a walk of the
/// history, with *Show in Graph* beside it, which did nothing.
#[test]
fn graph_load_more__a_tag_on_no_commit_is_said_with_no_walk() {
    run_isolated!(
        "graph_load_more__a_tag_on_no_commit_is_said_with_no_walk",
        |area| {
            let long = long_history_repo(area);
            let short = short_history(area);
            let tags = tag_no_commits(&long);
            tag_no_commits(&short);
            let mut d = few(&long);
            d.click_label("TAGS section");
            for (repo, in_process) in [
                (&long, true),
                (&long, false),
                (&short, true),
                (&short, false),
            ] {
                d.app.config.git_in_process_reads = in_process;
                d.app.open_repository(repo.to_string_lossy().into_owned());
                refresh(&mut d);
                let more = d.app.repo_state.as_ref().is_some_and(|repo| repo.has_more);
                assert_eq!(more, repo == &long);
                let asked = last_git_command_id();
                let head = hash_of(repo, "HEAD");
                for (tag, names) in &tags {
                    d.app.select_commit_in_graph(head.clone());
                    d.click_label(tag);
                    d.settle();
                    let said = format!("The tag {tag} is on no commit: it names {names}");
                    assert_eq!(missed(&d), said);
                    assert!(d.has(&said), "{:?}", d.visible_labels());
                    assert!(!d.has("Show in Graph"), "there is no graph of it");
                    assert_eq!(selected(&d.app), None, "no commit is");
                }
                let odd = SidebarAction::SelectRef {
                    full: "refs/remotes/origin/odd".into(),
                    hash: hash_of(repo, "HEAD^{tree}"),
                };
                let ctx = d.ctx.clone();
                d.app.handle_sidebar_action(&ctx, odd);
                d.settle();
                let said =
                    "The remote branch origin/odd is on no commit: it names a folder of files";
                assert_eq!(missed(&d), said);
                let ran = git_commands_since(repo, asked);
                let about_it = |ran: &&String| ran.contains("rev-list") || ran.contains("cat-file");
                assert_eq!(ran.iter().find(about_it), None);
                // Another commit chosen: the line is gone.
                d.app.select_commit_in_graph(head);
                d.settle();
                assert_eq!(missed(&d), "");
            }
        }
    );
}

/// Whatever the id, and wherever it comes from: what the graph can't be shown from is said above
/// the whole graph, without the button that would end here again.
#[test]
fn graph_from_commit__an_id_that_is_no_commit_is_said() {
    run_isolated!(
        "graph_from_commit__an_id_that_is_no_commit_is_said",
        |area| {
            let long = long_history_repo(area);
            let short = short_history(area);
            let mut d = few(&long);
            for (repo, in_process) in [
                (&long, true),
                (&long, false),
                (&short, true),
                (&short, false),
            ] {
                d.app.config.git_in_process_reads = in_process;
                d.app.open_repository(repo.to_string_lossy().into_owned());
                refresh(&mut d);
                let whole = rows(&d);
                let (tree, blob) = (hash_of(repo, "HEAD^{tree}"), hash_of(repo, "HEAD:a.txt"));
                let gone = "12345678".repeat(5);
                for (id, why) in [
                    (&tree, "is no commit: it is a folder of files"),
                    (&blob, "is no commit: it is a file"),
                    (&gone, "is not in this repository"),
                ] {
                    let ways: [fn(&mut CtrlGitApp, String); 3] = [
                        CtrlGitApp::select_commit,
                        CtrlGitApp::show_in_graph,
                        CtrlGitApp::show_graph_from,
                    ];
                    for (at, way) in ways.iter().enumerate() {
                        way(&mut d.app, id.clone());
                        all_read(&mut d);
                        let what = format!("{at}, {why}, in process {in_process}");
                        assert_eq!(missed(&d), format!("{} {why}", &id[..7]), "{what}");
                        assert!(!d.has("Show in Graph"), "{what}");
                        assert_eq!((from(&d), rows(&d)), (None, whole), "{what}");
                        assert_eq!(selected(&d.app), None, "{what}");
                        let status = status_text(&d.app);
                        assert!(!status.contains("no longer"), "{what}: {status}");
                    }
                }
            }
        }
    );
}

/// From the first commit the graph is one row: the bar says that nothing comes before it, or, where a
/// shallow clone ends, that what does is not here.
#[test]
fn graph_from_commit__the_first_commit_says_that_nothing_comes_before_it() {
    run_isolated!(
        "graph_from_commit__the_first_commit_says_that_nothing_comes_before_it",
        |area| {
            let (repo, mut d) = opened(area);
            let first = git_line(&repo, &["rev-list", "--max-parents=0", "main"]);
            let second = hash_of(&repo, "main~700");
            let bar = |d: &mut Driver, commit: &str| {
                d.app.show_graph_from(commit.to_string());
                all_read(d);
                d.run_until("the kind of clone", |app| app.repo_health().is_some());
                d.settle();
                let labels = d.visible_labels();
                let of = |label: &&String| {
                    label.contains("What came after") || label.contains("not what came after")
                };
                labels
                    .iter()
                    .find(of)
                    .cloned()
                    .unwrap_or_else(|| panic!("{labels:?}"))
            };
            let said = bar(&mut d, &first);
            let wanted = format!("{} has no parent: nothing comes before it (", &first[..7]);
            assert!(said.starts_with(&wanted), "{said}");
            assert_eq!(rows(&d), 1);
            let said = bar(&mut d, &second);
            assert!(said.contains("and what comes before it"), "{said}");

            let shallow = area.join("shallow");
            let url = format!("file://{}", repo.to_string_lossy().replace('\\', "/"));
            let to = shallow.to_string_lossy().into_owned();
            git(
                area,
                &["clone", "-q", "--depth=3", "--single-branch", &url, &to],
            );
            d.app.open_repository(to);
            all_read(&mut d);
            let last = git_line(&shallow, &["rev-list", "--max-parents=0", "HEAD"]);
            let last = last.lines().next().expect("where it ends").to_string();
            let said = bar(&mut d, &last);
            assert!(said.contains("is where this shallow clone ends"), "{said}");
        }
    );
}

/// Back on a tab, the graph is in the view it was left in: the commits found, first parents, from a
/// commit; and the way back from each is the same.
#[test]
fn graph_from_commit__each_view_of_the_graph_comes_back_with_its_tab() {
    run_isolated!(
        "graph_from_commit__each_view_of_the_graph_comes_back_with_its_tab",
        |area| {
            let (repo, mut d) = opened(area);
            let other = repo_named(area, "other");
            let there_and_back = |d: &mut Driver| {
                for root in [&other, &repo] {
                    d.app.open_repository(root.to_string_lossy().into_owned());
                    all_read(d);
                    d.run_until("the search, if any", |app| {
                        let search = app.graph_funnel.search.as_ref();
                        search.is_none_or(|search| search.is_done())
                    });
                    d.settle();
                }
            };
            // The commits found, a page more than the first of them, scrolled down.
            let mut commits: Vec<String> = (0..700).rev().map(|n| format!("main {n}")).collect();
            // By the name of the branch on it.
            commits.insert(0, "merge".into());
            filter_by(&mut d, "main");
            d.app.next_page_of_the_found(500);
            d.run_until("the second page", |app| subjects(app).len() == 701);
            d.app.graph_state.pending_scroll_y = Some(550.0 * crate::graph::ROW_HEIGHT);
            d.settle();
            let place = d.app.graph_state.current_scroll_y;
            d.app.open_repository(other.to_string_lossy().into_owned());
            all_read(&mut d);
            d.app.open_repository(repo.to_string_lossy().into_owned());
            assert_eq!(d.app.listed_of_the_found(), 701, "as many are listed");
            there_and_back(&mut d);
            assert_eq!(subjects(&d.app), commits);
            assert_eq!(d.app.graph_state.current_scroll_y, place);
            d.key(Key::Escape, Modifiers::NONE);
            all_read(&mut d);
            assert_eq!(subjects(&d.app)[0], "merge");
            // From a commit.
            let commit = hash_of(&repo, "main~400");
            d.app.show_graph_from(commit.clone());
            all_read(&mut d);
            there_and_back(&mut d);
            assert_eq!(from(&d), Some(commit.as_str()));
            assert_eq!(subjects(&d.app)[0], "main 300");
            // Left before the history is back, it comes back whole.
            d.app.show_whole_graph();
            there_and_back(&mut d);
            assert_eq!(from(&d), None);
            assert_eq!(subjects(&d.app)[..2], ["merge", "main 699"]);
            assert!(!d.has("Graph from a commit:"));
            // First parents.
            d.app.set_first_parent_history(true);
            there_and_back(&mut d);
            assert!(!subjects(&d.app).contains(&"side".to_string()));
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.first_parent)
            );
            // First parents hold in the graph from a commit too.
            let merge = hash_of(&repo, "main");
            d.app.show_graph_from(merge);
            all_read(&mut d);
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.first_parent)
            );
        }
    );
}

fn repo_named(area: &Path, name: &str) -> PathBuf {
    let repo = area.join(name);
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "elsewhere"]);
    canonical_path(&repo).expect("canonicalize repository")
}

/// *First-Parent History* turned on while a refresh runs, and the tab left as that ends: the state kept
/// for the return is of the whole history, and is not shown for the other.
#[test]
fn graph_first_parent__a_tab_left_before_it_is_read_comes_back_with_it() {
    run_isolated!(
        "graph_first_parent__a_tab_left_before_it_is_read_comes_back_with_it",
        |area| {
            let (repo, mut d) = opened(area);
            let other = repo_named(area, "other");
            assert!(d.app.refresh_cursor.is_some(), "kept for the return");
            let root = d.app.repo_root.clone();
            d.app.config.graph_first_parent.insert(root);
            for tab in [&other, &repo] {
                d.app.open_repository(tab.to_string_lossy().into_owned());
                all_read(&mut d);
            }
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.first_parent)
            );
        }
    );
}

/// M7: *Search Code* of the palette searches the commit selected also when the graph has not loaded
/// it.
#[test]
fn history_search_code__the_palette_searches_the_commit_selected_when_it_is_not_loaded() {
    run_isolated!(
        "history_search_code__the_palette_searches_the_commit_selected_when_it_is_not_loaded",
        |area| {
            let (repo, mut d) = opened(area);
            let old = hash_of(&repo, "main~600");
            d.app.select_commit_in_graph(old.clone());
            all_read(&mut d);
            assert!(!in_view(&d, &old));
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::SearchCode,
            );
            let search = d.app.code_search.as_ref().expect("the window");
            assert_eq!(search.modal.commit, old);
            // The changes selected are no commit: `HEAD`.
            d.app.code_search = None;
            d.app.selected_hashes = HashSet::from(["WORKTREE".to_string()]);
            assert_eq!(d.app.code_search_target(), Some(hash_of(&repo, "main")));
        }
    );
}

/// B1: *Show in Graph* of *Range-Diff* and *Finish and Show in Graph* leave the picks of the merge
/// tool not saved where they are, and say so; the window they are in stays too.
#[test]
fn conflict_resolve__e2e_the_ways_to_a_commit_keep_picks_not_saved() {
    run_isolated!(
        "conflict_resolve__e2e_the_ways_to_a_commit_keep_picks_not_saved",
        |area| {
            let (repo, mut d) = super::conflicts::merge_tool_with_picks(area, true);
            let head = hash_of(&repo, "HEAD");
            let mine = super::conflicts::output(&d);
            d.app
                .open_range_diff("HEAD~1".into(), "HEAD".into(), String::new());
            all_read(&mut d);
            let action = crate::modals::range_diff::RangeDiffAction::ShowCommit(head.clone());
            d.app.range_diff_action(action);
            assert!(d.app.range_diff.is_some(), "the window stays");
            d.app.range_diff = None;
            super::conflicts::assert_picks_on_screen(&mut d, &mine, "Range-Diff", true);
            d.app.bisect_open = true;
            d.app.finish_bisect(Some(head.clone()));
            assert!(d.app.bisect_open, "the bisect is not ended");
            d.app.bisect_open = false;
            // The merge in progress is what keeps it on, and is said first.
            super::conflicts::assert_picks_on_screen(&mut d, &mine, "Finish", false);
            // Nor do the other ways go over them.
            for way in ["Show in Graph", "Show Graph From Here"] {
                match way {
                    "Show in Graph" => d.app.show_in_graph(head.clone()),
                    _ => d.app.show_graph_from(head.clone()),
                }
                super::conflicts::assert_picks_on_screen(&mut d, &mine, way, true);
                assert_eq!(from(&d), None);
            }
            // The funnel on, a refresh takes nothing away, picks or not.
            d.app.graph_search_open = true;
            d.app.search_query = "commit".into();
            d.app.set_graph_search_filter(true);
            d.run_until("the search", |app| {
                (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_done())
            });
            refresh(&mut d);
            super::conflicts::assert_picks_on_screen(&mut d, &mine, "the funnel", false);
        }
    );
}

/// B1, the other half: the merge tool open with nothing picked stays over the refreshes that come with
/// the funnel on.
#[test]
fn conflict_resolve__e2e_a_refresh_with_the_funnel_on_keeps_the_merge_tool_open() {
    run_isolated!(
        "conflict_resolve__e2e_a_refresh_with_the_funnel_on_keeps_the_merge_tool_open",
        |area| {
            let (_, mut d) = super::conflicts::merge_tool_with_picks(area, false);
            d.app.graph_search_open = true;
            d.app.search_query = "commit".into();
            d.app.set_graph_search_filter(true);
            let done = |app: &CtrlGitApp| {
                (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_done())
            };
            d.run_until("the search", done);
            // The first commit found is chosen for the question asked: back on the conflict.
            super::conflicts::merge_tool_on(&mut d, "a.txt");
            for _ in 0..2 {
                refresh(&mut d);
                d.run_until("the search in step", done);
                assert!(d.app.inspector_state.conflict_editor.is_some());
            }
        }
    );
}

/// A commit too far down, or not in the graph shown from another, stays chosen when a commit comes: the graph
/// said it does not show it, and missing it again is no news. Its details went, and the line with *Show in
/// Graph*.
#[test]
fn graph_load_more__a_commit_the_graph_does_not_come_to_stays_chosen() {
    run_isolated!(
        "graph_load_more__a_commit_the_graph_does_not_come_to_stays_chosen",
        |area| {
            let (repo, mut d) = opened(area);
            for from_a_commit in [false, true] {
                let chosen = if from_a_commit {
                    d.app.show_graph_from(hash_of(&repo, "main~20"));
                    all_read(&mut d);
                    hash_of(&repo, "main~3")
                } else {
                    hash_of(&repo, "main~600")
                };
                d.app.select_commit(chosen.clone());
                all_read(&mut d);
                d.run_until("the line", |app| app.graph_not_reached.is_some());
                git(&repo, &["commit", "-q", "--allow-empty", "-m", "came"]);
                d.app.refresh_state();
                all_read(&mut d);
                d.settle();
                assert_eq!(selected(&d.app), Some(chosen), "{from_a_commit}");
                assert!(!missed(&d).is_empty(), "{from_a_commit}");
                assert!(d.app.commit_detail.is_some(), "{from_a_commit}");
            }
            // Rewritten, no reference has it: it is not chosen any more, with what it said before.
            let chosen = hash_of(&repo, "main");
            d.app.select_commit(chosen.clone());
            all_read(&mut d);
            d.run_until("the line", |app| app.graph_not_reached.is_some());
            git(
                &repo,
                &["commit", "-q", "--amend", "--allow-empty", "-m", "better"],
            );
            d.app.refresh_state();
            all_read(&mut d);
            d.run_until("let go", |app| {
                app.reads_pending == 0 && !app.selected_hashes.contains(&chosen)
            });
            // One of the reflog, which none had, stays.
            d.app.select_commit(chosen.clone());
            all_read(&mut d);
            for _ in 0..2 {
                git(&repo, &["commit", "-q", "--allow-empty", "-m", "came"]);
                d.app.refresh_state();
                all_read(&mut d);
                d.settle();
                assert_eq!(selected(&d.app), Some(chosen.clone()), "a lost one");
            }
        }
    );
}
