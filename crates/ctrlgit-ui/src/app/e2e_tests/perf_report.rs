//! The Performance Report (`app/perf_report.rs`): it measures, copies its text, and changes
//! nothing in the repository — no file of the working tree or of `.git` is written, created or
//! removed, however the stage and the discard it times are asked.

use super::*;
use std::collections::BTreeMap;

/// Every file under `repo`, `.git` included: its bytes and its modification time.
fn snapshot(repo: &Path) -> BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .expect("list a folder of the repository")
            .map(|entry| entry.expect("an entry").path())
            .collect();
        entries.sort();
        for path in entries {
            let relative = path.strip_prefix(root).expect("inside").to_path_buf();
            let meta = fs::symlink_metadata(&path).expect("metadata");
            if meta.is_dir() {
                out.insert(relative, (Vec::new(), None));
                walk(&path, root, out);
            } else {
                let bytes = fs::read(&path).expect("read a file of the repository");
                out.insert(relative, (bytes, meta.modified().ok()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(repo, repo, &mut out);
    out
}

/// What differs between two snapshots, to say in a failure.
fn differences(
    before: &BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)>,
    after: &BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (path, was) in before {
        match after.get(path) {
            None => out.push(format!("removed {}", path.display())),
            Some(now) if now.0 != was.0 => out.push(format!("rewritten {}", path.display())),
            Some(now) if now.1 != was.1 => out.push(format!("touched {}", path.display())),
            _ => {}
        }
    }
    for path in after.keys().filter(|path| !before.contains_key(*path)) {
        out.push(format!("created {}", path.display()));
    }
    out
}

/// Steps frames until the report is done (a debug build on a loaded machine is slow).
fn run_report(d: &mut Driver) {
    let deadline = std::time::Instant::now() + Duration::from_secs(240);
    while d.app.perf_report.is_some() {
        assert!(
            std::time::Instant::now() < deadline,
            "the report did not end: {:?}",
            d.app.status_message
        );
        d.step(Vec::new());
    }
}

#[test]
fn e2e_the_performance_report_measures_and_changes_nothing_in_the_repository() {
    run_isolated!(
        "e2e_the_performance_report_measures_and_changes_nothing_in_the_repository",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            // A commit selected, as the report found the window: it is given back.
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            d.app.select_commit_in_graph(head.clone());
            d.run_until("HEAD's details", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
            let status = git_stdout(&repo, &["status", "--porcelain=v1"]);
            let before = snapshot(&repo);

            d.click_label("Help");
            d.click_label("Performance Report");
            assert!(d.app.perf_report.is_some(), "{:?}", d.app.status_message);
            d.step(Vec::new());
            assert!(d.has("Cancel"), "{:?}", d.visible_labels());
            run_report(&mut d);

            let text = d.copied.clone().expect("the report copied");
            for line in [
                "CtrlGit Performance Report",
                "debug build",
                "Repository: 3 tracked files",
                "- Open until the graph is drawn: ",
                "- Status read again: in process ",
                "- Scrolling, the longest frame: graph ",
                "lists ",
                "- Clicks, the window stopped at most: stage ",
                "discard ",
                "diff ",
                "the refresh after them ",
                "stage: on a changed file, from the click to the job queue, not run",
                "discard: on a changed file, its question included",
                "diff: a changed file, ",
                "Nothing in the repository was changed",
            ] {
                assert!(text.contains(line), "{line:?} not in:\n{text}");
            }
            assert!(!text.contains("not measured"), "{text}");
            assert!(!text.contains("Note:"), "{text}");
            // It names no file or repository.
            let folder = repo
                .file_name()
                .and_then(|name| name.to_str())
                .expect("a name");
            assert!(
                !text.contains("b.txt") && !text.contains(&format!("{folder}/")),
                "{text}"
            );

            // Shown, with Copy.
            d.settle();
            assert!(d.app.perf_report_window.is_some());
            assert!(d.has("Copy"), "{:?}", d.visible_labels());

            // Nothing in the repository changed, nothing was queued, nothing is asked.
            let after = snapshot(&repo);
            assert!(
                differences(&before, &after).is_empty(),
                "{:?}",
                differences(&before, &after)
            );
            // Without refreshing the index, so the snapshot taken after Close still compares.
            assert_eq!(
                git_stdout(&repo, &["--no-optional-locks", "status", "--porcelain=v1"]),
                status
            );
            assert_eq!(d.app.local_jobs_pending, 0);
            assert!(d.app.prompt_modal.is_none());
            assert!(d.app.measure_only.is_none());
            // The view given back: the commit selected, its details, the graph.
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([head.clone()]),
                "the selection given back"
            );
            d.run_until("HEAD's details again", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
            assert!(d.app.inspector_state.selected_file.is_none());

            d.click_label("Close");
            d.settle();
            assert!(d.app.perf_report_window.is_none());
            assert!(differences(&before, &snapshot(&repo)).is_empty());
        }
    );
}

#[test]
fn e2e_the_performance_report_of_a_clean_tree_times_a_tracked_file_without_its_question() {
    run_isolated!(
        "e2e_the_performance_report_of_a_clean_tree_times_a_tracked_file_without_its_question",
        |area| {
            let repo = fixture_repo(area);
            let config = CtrlGitConfig {
                confirm_discard_files: false,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&repo, config);
            git(&repo, &["checkout", "--", "dir/b.txt"]);
            d.app.refresh_state();
            d.run_until("the clean tree", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0) && !app.is_refreshing
            });
            d.settle();
            let before = snapshot(&repo);

            d.app
                .execute_palette_command(PaletteCommand::PerformanceReport);
            run_report(&mut d);

            let text = d.copied.clone().expect("the report copied");
            for line in [
                "stage: on a tracked file with no change (none listed), from the click to the job queue, not run",
                "discard: on a tracked file with no change (none listed), its question turned off in Settings",
                "diff: a file of HEAD's commit",
            ] {
                assert!(text.contains(line), "{line:?} not in:\n{text}");
            }
            assert!(!text.contains("Note:"), "{text}");
            let after = snapshot(&repo);
            assert!(
                differences(&before, &after).is_empty(),
                "{:?}",
                differences(&before, &after)
            );
            assert_eq!(
                git_stdout(&repo, &["--no-optional-locks", "status", "--porcelain=v1"]),
                "",
                "still clean"
            );
            assert_eq!(d.app.local_jobs_pending, 0);
        }
    );
}

#[test]
fn e2e_the_performance_report_can_be_cancelled_and_says_when_it_cannot_start() {
    run_isolated!(
        "e2e_the_performance_report_can_be_cancelled_and_says_when_it_cannot_start",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let before = snapshot(&repo);

            // A dialog open: said, nothing started.
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec![
                    "dir/b.txt".to_string(),
                ]));
            d.step(Vec::new());
            assert_eq!(
                d.app.palette_context().perf_report_blocked,
                Some("Answer the open dialog first")
            );
            d.app.start_perf_report();
            assert!(d.app.perf_report.is_none());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            d.app.start_perf_report();
            assert!(d.app.perf_report.is_some());
            // While it runs it can't start again, and its window offers Cancel.
            assert_eq!(
                d.app.palette_context().perf_report_blocked,
                Some("A Performance Report is already running")
            );
            for _ in 0..3 {
                d.step(Vec::new());
            }
            d.click_label("Cancel");
            assert!(d.app.perf_report.is_none());
            assert!(d.app.measure_only.is_none());
            d.settle();
            assert!(d.app.perf_report_window.is_none());
            assert!(d.copied.is_none());
            assert!(differences(&before, &snapshot(&repo)).is_empty());
        }
    );
}

#[test]
fn e2e_the_performance_report_giving_up_on_the_discard_question_closes_it_and_ends() {
    run_isolated!(
        "e2e_the_performance_report_giving_up_on_the_discard_question_closes_it_and_ends",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let before = snapshot(&repo);

            d.app.start_perf_report();
            // Up to the discard's question, as its guard reads.
            let deadline = std::time::Instant::now() + Duration::from_secs(240);
            while !matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm { .. })
            ) {
                assert!(d.app.perf_report.is_some(), "it ended before the discard");
                assert!(std::time::Instant::now() < deadline, "no discard question");
                d.step(Vec::new());
            }
            // Every step gives up from now on (as a guard read slower than a minute would).
            d.app
                .perf_report
                .as_mut()
                .expect("running")
                .set_step_limit(Duration::ZERO);
            let mut frames = 0;
            while d.app.perf_report.is_some() {
                frames += 1;
                assert!(frames < 200, "the report did not end after giving up");
                d.step(Vec::new());
            }

            // The question was closed, never left for a click; the report ended with what it had.
            assert!(d.app.prompt_modal.is_none());
            assert!(d.app.measure_only.is_none());
            let text = d.copied.clone().expect("the report copied");
            assert!(
                text.contains("Note: Timing a discard (1 of 3): gave up"),
                "{text}"
            );
            assert!(!text.contains("Scrolling the graph"), "{text}");
            assert_eq!(d.app.local_jobs_pending, 0);
            assert!(differences(&before, &snapshot(&repo)).is_empty());
        }
    );
}

#[test]
fn e2e_the_performance_report_times_a_diff_too_large_to_show_without_waiting() {
    run_isolated!(
        "e2e_the_performance_report_times_a_diff_too_large_to_show_without_waiting",
        |area| {
            let repo = fixture_repo(area);
            // The only change: over the size a diff is shown at.
            let line = "a line of text that makes the file over the limit\n";
            let lines = (ctrlgit_core::ops::DIFF_SIZE_LIMIT as usize) / line.len() + 2;
            fs::write(repo.join("dir/b.txt"), line.repeat(lines)).expect("grow dir/b.txt");
            let mut d = Driver::open(&repo);
            d.settle();
            let before = snapshot(&repo);

            let started = std::time::Instant::now();
            d.app.start_perf_report();
            run_report(&mut d);
            assert!(
                started.elapsed() < Duration::from_secs(55),
                "it waited for a diff that is never drawn"
            );
            let text = d.copied.clone().expect("the report copied");
            assert!(
                text.contains("diff: a changed file, too large to show, its notice, drawn "),
                "{text}"
            );
            assert!(!text.contains("gave up"), "{text}");
            assert!(differences(&before, &snapshot(&repo)).is_empty());
        }
    );
}

#[test]
fn e2e_the_performance_report_giving_up_on_a_later_run_leaves_nothing_to_the_next_step() {
    run_isolated!(
        "e2e_the_performance_report_giving_up_on_a_later_run_leaves_nothing_to_the_next_step",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let before = snapshot(&repo);

            d.app.start_perf_report();
            // Up to the second discard's question: the first one's guard time is gathered.
            let deadline = std::time::Instant::now() + Duration::from_secs(240);
            let mut questions = 0;
            let mut asking = false;
            while questions < 2 {
                assert!(
                    d.app.perf_report.is_some(),
                    "it ended before the second discard"
                );
                assert!(
                    std::time::Instant::now() < deadline,
                    "no second discard question"
                );
                d.step(Vec::new());
                let now = matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::DestructiveConfirm { .. })
                );
                questions += usize::from(now && !asking);
                asking = now;
            }
            let report = d.app.perf_report.as_mut().expect("running");
            assert!(report.gathered().0 > 0, "the first guard time is kept");
            // That run gives up; the steps after it wait as long as usual.
            report.set_step_limit(Duration::ZERO);
            d.step(Vec::new());
            let report = d.app.perf_report.as_mut().expect("running");
            assert_eq!(
                report.gathered(),
                (0, Duration::ZERO),
                "carried to the next step"
            );
            report.set_step_limit(Duration::from_secs(60));
            run_report(&mut d);

            let text = d.copied.clone().expect("the report copied");
            assert!(
                text.contains("Note: Timing a discard (2 of 3): gave up"),
                "{text}"
            );
            assert!(text.contains("the refresh after them "), "{text}");
            assert!(d.app.prompt_modal.is_none());
            assert!(differences(&before, &snapshot(&repo)).is_empty());
        }
    );
}

#[test]
fn e2e_a_switch_stops_the_performance_report_and_gives_the_view_back() {
    run_isolated!(
        "e2e_a_switch_stops_the_performance_report_and_gives_the_view_back",
        |area| {
            let a = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("a folder for B");
            let b = fixture_repo(&other);
            let key = ctrlgit_core::trust::trust_key(b.to_str().expect("utf-8")).expect("a key");
            let config = CtrlGitConfig {
                trusted_repositories: vec![key],
                ..test_config()
            };
            let mut d = Driver::open_with_config(&a, config);
            d.settle();
            let head = git_stdout(&a, &["rev-parse", "HEAD"]).trim().to_string();
            d.app.select_commit_in_graph(head.clone());
            d.run_until("HEAD's details", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
            let before = snapshot(&a);

            d.app.start_perf_report();
            // While it scrolls the graph (its window says so).
            let deadline = std::time::Instant::now() + Duration::from_secs(240);
            while !d.has("Scrolling the graph…") {
                assert!(d.app.perf_report.is_some(), "it ended before scrolling");
                assert!(std::time::Instant::now() < deadline, "never scrolled");
                d.step(Vec::new());
            }
            d.app.open_repository_now(b.to_string_lossy().into_owned());
            assert!(d.app.perf_report.is_none(), "stopped at the switch");
            assert!(d.app.measure_only.is_none());
            assert!(
                status_text(&d.app).contains("the Performance Report"),
                "{}",
                status_text(&d.app)
            );
            d.run_until("B", |app| {
                Path::new(&app.repo_root) == b && app.repo_state.is_some() && !app.is_refreshing
            });
            d.settle();
            assert!(d.copied.is_none(), "no report copied");

            // Back to A: its selection as the report found it.
            d.app.open_repository_now(a.to_string_lossy().into_owned());
            d.run_until("A", |app| {
                Path::new(&app.repo_root) == a && app.repo_state.is_some() && !app.is_refreshing
            });
            d.settle();
            assert_eq!(d.app.selected_hashes, HashSet::from([head.clone()]));
            d.run_until("HEAD's details again", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
            assert!(differences(&before, &snapshot(&a)).is_empty());
        }
    );
}

/// The release review of 0.31, I2: the background fetch, due while the report measured, ran in
/// it: it rewrote `origin/main` and the report still said "Nothing in the repository was
/// changed". Now it waits for the report, and runs when it ends.
#[test]
fn e2e_the_performance_report_holds_the_background_fetch_until_it_ends() {
    run_isolated!(
        "e2e_the_performance_report_holds_the_background_fetch_until_it_ends",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            fs::write(other.join("b.txt"), "b\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "ahead"]);
            git(&other, &["push", "-q", "origin", "main"]);
            // A changed file, for the stage and the discard the report times.
            fs::write(me.join("a.txt"), "changed\n").expect("write");
            let remote = || git_stdout(&me, &["rev-parse", "refs/remotes/origin/main"]);
            let before = remote();

            let mut d = Driver::open(&me);
            d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
            d.settle();
            assert!(d.app.config.auto_fetch_interval_minutes > 0);
            let snapshot_before = snapshot(&me);

            d.click_label("Help");
            d.click_label("Performance Report");
            assert!(d.app.perf_report.is_some(), "{:?}", d.app.status_message);
            d.step(Vec::new());
            // The fetch falls due while the report measures.
            d.app.next_auto_fetch = std::time::Instant::now();
            let deadline = std::time::Instant::now() + Duration::from_secs(240);
            while d.app.perf_report.is_some() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the report did not end"
                );
                d.step(Vec::new());
                if d.app.perf_report.is_some() {
                    assert!(
                        !d.app.auto_fetch_running,
                        "a fetch while the report measures"
                    );
                }
            }
            let text = d.copied.clone().expect("the report copied");
            assert!(
                text.contains("Nothing in the repository was changed"),
                "{text}"
            );
            assert!(
                differences(&snapshot_before, &snapshot(&me)).is_empty(),
                "{:?}",
                differences(&snapshot_before, &snapshot(&me))
            );
            assert_eq!(remote(), before);

            // Then it runs.
            d.run_until("the fetch held for the report", |app| {
                !app.auto_fetch_running && app.next_auto_fetch > std::time::Instant::now()
            });
            d.settle();
            assert_ne!(remote(), before, "fetched after the report");
        }
    );
}
