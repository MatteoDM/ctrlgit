//! The Performance Report (`app/perf_report.rs`): it measures, copies its text, and changes
//! nothing in the repository — no file of the working tree or of `.git` is written, created or
//! removed, however the stage and the discard it times are asked.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use crate::app::perf_report::PerfReportWindow;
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

/// The opening it times is one: every commit is read from the repository, not taken from the graph on
/// screen, whose history did not move.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn large_repo_performance_report__e2e_the_opening_timed_reads_the_history() {
    run_isolated!(
        "large_repo_performance_report__e2e_the_opening_timed_reads_the_history",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            d.settle();
            let rows = |d: &Driver| d.app.repo_state.as_ref().expect("read").rows.clone();
            let shown = rows(&d);
            d.click_label("Help");
            d.click_label("Performance Report");
            run_report(&mut d);
            let read = rows(&d);
            assert!(!read.same_history(&shown));
            let each = |(now, was): (&std::sync::Arc<Row>, &std::sync::Arc<Row>)| {
                now.hash == was.hash && !std::sync::Arc::ptr_eq(now, was)
            };
            assert!(read.len() == shown.len() && read.iter().zip(&shown).all(each));
        }
    );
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
                "CtrlGit Performance Report\n",
                "debug build",
                "  Repository      3 tracked files",
                "\n1. Open until the graph is drawn ",
                "\n2. Status read again ",
                "\n3. Scrolling, the longest frame\n",
                "\n   graph (",
                "\n   lists (",
                "\n4. Clicks, the window stopped at most\n",
                "\n   stage ",
                "\n   discard ",
                "\n   diff ",
                "\n   the refresh after them ",
                "stage: on a changed file, from the click to the job queue, not run",
                "discard: on a changed file, its question included",
                "diff: a changed file, ",
                "Nothing in the repository was changed",
            ] {
                assert!(text.contains(line), "{line:?} not in:\n{text}");
            }
            assert!(!text.contains("not measured"), "{text}");
            assert!(!text.contains("\nNotes\n"), "{text}");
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

            let (frame, _) = d.window("Performance Report").expect("the report's window");
            assert!(
                frame.contains(d.target("Close").expect("Close")),
                "{frame:?}"
            );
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
                text.contains("\nNotes\n  - Timing a discard (1 of 3): gave up"),
                "{text}"
            );
            assert!(!text.contains("not measured"), "{text}");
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
                text.contains("\nNotes\n  - Timing a discard (2 of 3): gave up"),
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
                status_text(&d.app).starts_with(crate::app::PERF_REPORT_STOPPED),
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
                        d.app.auto_fetch_running.is_none(),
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
                app.auto_fetch_running.is_none() && app.next_auto_fetch > std::time::Instant::now()
            });
            d.settle();
            assert_ne!(remote(), before, "fetched after the report");
        }
    );
}

/// A finished report with every measure: a near one and a failed one among them.
fn finished_report() -> ctrlgit_core::perf_report::Report {
    use ctrlgit_core::perf_report::{Click, Facts, Frames, Report, Samples, StatusTimes};
    let ms = Duration::from_millis;
    let click = |stopped| Click {
        handler: ms(stopped),
        detail: "on a changed file".to_string(),
        ..Click::default()
    };
    Report {
        ctrlgit: "0.32.0, debug build".to_string(),
        facts: Some(Facts {
            git: "git version 2.47.1".to_string(),
            system: "Windows 11 Pro 10.0.22631".to_string(),
            cpu: "13th Gen Intel(R) Core(TM) i7-1365U (12 threads)".to_string(),
            antivirus: vec!["Contoso Endpoint (on)".to_string()],
            tracked: Ok(ctrlgit_core::git::inproc::TrackedFiles {
                count: 100_001,
                sparse: false,
                first_file: None,
            }),
            git_settings: "core.fscache=true core.untrackedCache=- core.fsmonitor=- \
                           index.sparse=- feature.manyFiles=-"
                .to_string(),
            status_reader: Default::default(),
        }),
        commits_loaded: 12_345,
        changes_listed: 3,
        open: Some(Samples(vec![ms(1_840), ms(1_910), ms(1_800)])),
        status: Some(StatusTimes {
            in_process: Ok(Samples(vec![ms(230); 9])),
            git: Ok(Samples(vec![ms(221); 9])),
        }),
        graph_frames: Frames::of(&[ms(12); 180], &[ms(17)]),
        list_frames: Frames::of(&[ms(47); 90], &[ms(17)]),
        stage: Some(click(8)),
        discard: Some(click(8)),
        diff: Some(Click {
            handler: Duration::from_micros(100_400),
            ..Click::default()
        }),
        refresh_after: Some(click(61)),
        notes: vec!["one step waited over 60 s and was left out".to_string()],
    }
}

/// The phase 2 of 0.32: the window shows the report as a table, each measure on a line with
/// its value, limit and result under their headings, in a window as narrow as CtrlGit's own
/// smallest; nothing is cut at the edge of its column.
#[test]
fn large_repo_performance_report__the_window_shows_each_measure_as_a_table_row() {
    run_isolated!(
        "large_repo_performance_report__the_window_shows_each_measure_as_a_table_row",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let window = PerfReportWindow::of(&finished_report());
            let rows = window.shown.rows.clone();
            let text = window.text.clone();
            for (size, name) in [(VIEWPORT, "wide"), (vec2(800.0, 500.0), "narrow")] {
                d.viewport = size;
                d.app.perf_report_window = None;
                d.settle();
                let before = d.texts.clone();
                d.app.perf_report_window = Some(PerfReportWindow::of(&finished_report()));
                d.settle();
                let header = d
                    .texts
                    .iter()
                    .find(|hit| hit.text == "Measure")
                    .unwrap_or_else(|| panic!("{name}: no header: {:?}", d.visible_labels()))
                    .clone();
                let column = |title: &str| {
                    d.texts
                        .iter()
                        .find(|hit| {
                            hit.text == title && (hit.center.y - header.center.y).abs() < 2.0
                        })
                        .map(|hit| hit.rect.left())
                        .unwrap_or_else(|| panic!("{name}: no {title:?} heading"))
                };
                let columns = [column("Value"), column("Limit"), column("Result")];
                // Each row's cells on its line, read wherever the row is fully in view; the view
                // is scrolled down to the end, the problems of the layout checked at each step.
                let mut read: BTreeMap<String, [String; 3]> = BTreeMap::new();
                let mut seen: HashSet<String> = HashSet::new();
                let over = d.text_center("Measure").expect("the header");
                for _ in 0..20 {
                    for row in &rows {
                        let Some(hit) = d.texts.iter().find(|hit| {
                            hit.text == row.measure && hit.clip.contains_rect(hit.rect)
                        }) else {
                            continue;
                        };
                        let on_its_line = |left: f32| {
                            d.texts
                                .iter()
                                .find(|other| {
                                    (other.center.y - hit.center.y).abs() < 2.0
                                        && (other.rect.left() - left).abs() < 1.0
                                })
                                .map_or(String::new(), |other| {
                                    // Shortened with "…": fewer characters laid out than held.
                                    assert_eq!(
                                        other.rows.iter().sum::<usize>(),
                                        other.text.chars().count(),
                                        "{name}: {:?} cut short",
                                        other.text
                                    );
                                    other.text.clone()
                                })
                        };
                        assert_eq!(
                            hit.rows.iter().sum::<usize>(),
                            hit.text.chars().count(),
                            "{name}: {:?} cut short",
                            hit.text
                        );
                        read.insert(row.measure.clone(), columns.map(on_its_line));
                    }
                    seen.extend(d.texts.iter().map(|hit| hit.text.clone()));
                    let problems = d.overlay_problems(&before);
                    assert!(problems.is_empty(), "{name}: {problems:#?}");
                    d.step(vec![Event::PointerMoved(over)]);
                    d.step(vec![Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, -60.0),
                        phase: egui::TouchPhase::Move,
                        modifiers: Modifiers::NONE,
                        source: egui::MouseWheelSource::Wheel,
                    }]);
                    d.settle();
                }
                let expected: BTreeMap<String, [String; 3]> = rows
                    .iter()
                    .map(|row| {
                        (
                            row.measure.clone(),
                            [
                                row.value.clone(),
                                row.limit.clone(),
                                row.result().to_string(),
                            ],
                        )
                    })
                    .collect();
                assert_eq!(read, expected, "{name}");
                let results: Vec<&str> = rows.iter().map(|row| row.result()).collect();
                assert!(
                    results.contains(&"pass")
                        && results.contains(&"near")
                        && results.contains(&"FAIL"),
                    "{results:?}"
                );
                // Below the table, in the same scrolled view.
                for label in [
                    "Context",
                    "How it was measured",
                    "Notes",
                    "Contoso Endpoint (on)",
                ] {
                    assert!(seen.contains(label), "{name}: {label:?} not drawn");
                }
                let (frame, _) = d.window("Performance Report").expect("the report's window");
                for button in ["Copy", "Close"] {
                    let at = d.target(button).expect("its buttons");
                    assert!(
                        frame.contains(at),
                        "{name}: {button} at {at:?}, out of {frame:?}"
                    );
                }
            }
            // Copy gives the same aligned text.
            d.click_label("Copy");
            assert_eq!(d.copied.as_deref(), Some(text.as_str()));
            // Over its limit, said with the decimal that shows it.
            let diff = format!("\n{:<32}  100.4 ms  100 ms  FAIL\n", "   diff");
            assert!(text.contains(&diff), "{text}");
        }
    );
}

/// The targeted review of 0.32, minor 11: on a 1080p screen the report of a small repository is
/// read whole, down to its notes, without scrolling; in CtrlGit's smallest window at a 180 % zoom
/// (404×252 points) the window stays inside the screen with its buttons in it.
#[test]
fn large_repo_performance_report__the_window_fits_the_screen_and_shows_what_fits() {
    run_isolated!(
        "large_repo_performance_report__the_window_fits_the_screen_and_shows_what_fits",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let last_note = "one step waited over 60 s and was left out";
            for (size, name) in [
                (vec2(1920.0, 1040.0), "1080p"),
                (vec2(404.0, 252.0), "smallest at 180 %"),
            ] {
                d.viewport = size;
                d.app.perf_report_window = None;
                d.settle();
                d.app.perf_report_window = Some(PerfReportWindow::of(&finished_report()));
                d.settle();
                d.assert_window_on_screen("Performance Report", name);
                let (frame, _) = d.window("Performance Report").expect("the report's window");
                for button in ["Copy", "Close"] {
                    let at = d
                        .target(button)
                        .unwrap_or_else(|| panic!("{name}: no {button}"));
                    assert!(
                        frame.contains(at),
                        "{name}: {button} at {at:?}, out of {frame:?}"
                    );
                }
                if name == "1080p" {
                    for label in ["Measure", "Context", "How it was measured", last_note] {
                        let hit = d
                            .texts
                            .iter()
                            .find(|hit| hit.text == label)
                            .unwrap_or_else(|| panic!("{name}: {label:?} not drawn"));
                        assert!(
                            hit.clip.contains_rect(hit.rect),
                            "{name}: {label:?} only by scrolling ({:?} out of {:?})",
                            hit.rect,
                            hit.clip
                        );
                    }
                }
            }
        }
    );
}

/// A click while a timed read is under way: the read waits for the button, and the report goes on to its end.
/// The read asked for after the release took the place of the one it waited for.
#[test]
fn large_repo_performance_report__e2e_a_click_while_it_measures_does_not_stop_it() {
    run_isolated!(
        "large_repo_performance_report__e2e_a_click_while_it_measures_does_not_stop_it",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.only_refreshes_asked_for();
            d.settle();
            d.click_label("Help");
            d.click_label("Performance Report");
            d.run_until("a timed read", |app| {
                app.is_refreshing && app.perf_report.is_some()
            });
            let pos = pos2(700.0, 420.0);
            let press = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            d.step(vec![Event::PointerMoved(pos), press(true)]);
            d.run_until("the read, held", |app| !app.refresh_rx.is_empty());
            d.step(vec![press(false)]);
            d.run_until("the end of the report", |app| app.perf_report.is_none());
        }
    );
}
