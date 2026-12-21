//! What the repository left keeps doing once another one is shown: nothing that acts on the
//! repository shown, and nothing said as if it were about it (phases 2b and 2c of the 0.34 plan,
//! from the read-only checks of the registry of `app/repo_windows.rs` of 2026-12-16 and
//! 2026-12-17). Each test goes from a repository A to a repository B and looks for A's state there.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use crate::app::KeptVersion;

/// `fixture_repo` in the folder `name` of `area`: a repository whose name tells it from the
/// fixture's `repo` in the status bar.
fn named_fixture(area: &Path, name: &str) -> PathBuf {
    let made = fixture_repo(&area.join(format!("{name}-area")));
    let repo = area.join(name);
    fs::rename(&made, &repo).expect("rename the fixture");
    canonical_path(&repo).expect("canonicalize")
}

/// Shows the repository at `repo` and waits until it is read.
fn show(d: &mut Driver, repo: &Path) {
    let root = repo.to_string_lossy().into_owned();
    d.app.open_repository(root.clone());
    d.run_until("the repository shown", |app| {
        app.repo_root == root
            && app.repo_state.as_ref().is_some_and(|r| r.root == root)
            && !app.is_refreshing
    });
    d.settle();
}

/// The sidebar's keyboard cursor is the repository left's: a click on `feature` in A, `Ctrl+Tab`
/// to B, `Enter` checked out B's `feature`, a branch the user never chose there.
#[test]
fn repo_switch_tab__the_sidebar_cursor_of_the_repository_left_acts_on_nothing() {
    run_isolated!(
        "repo_switch_tab__the_sidebar_cursor_of_the_repository_left_acts_on_nothing",
        |area| {
            let a = named_fixture(area, "alpha");
            commit_on_branch(&a, "feature", "f.txt");
            let b = named_fixture(area, "beta");
            commit_on_branch(&b, "feature", "f.txt");
            let mut d = Driver::open(&a);
            d.app.open_repo_tabs = vec![
                a.to_string_lossy().into_owned(),
                b.to_string_lossy().into_owned(),
            ];
            d.settle();
            d.click_label("Local branch feature");
            d.settle();
            assert!(d.app.sidebar_state.keys.active, "the sidebar has the keys");

            d.key(Key::Tab, Modifiers::COMMAND);
            d.run_until("the other repository", |app| {
                Path::new(&app.repo_root) == b && app.repo_state.is_some() && !app.is_refreshing
            });
            d.settle();
            assert!(
                !d.app.sidebar_state.keys.active,
                "the cursor stayed with the repository left"
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            d.run_until("nothing queued", |app| {
                app.local_jobs_pending == 0 && app.reads_pending == 0
            });
            assert_eq!(
                git_stdout(&b, &["branch", "--show-current"]).trim(),
                "main",
                "Enter checked out nothing in B"
            );
            assert_eq!(git_stdout(&a, &["branch", "--show-current"]).trim(), "main");
        },
    );
}

/// A repository whose bisect, started from the command line, tests one of the commits
/// `<name> step 1..8`; an untracked file so the app opens on a change.
fn bisecting_repo(area: &Path, name: &str) -> PathBuf {
    let repo = area.join(name);
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    for i in 1..=8 {
        fs::write(repo.join("state.txt"), format!("{i}\n")).unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", &format!("{name} step {i}")]);
    }
    let first = git_stdout(&repo, &["rev-list", "--max-parents=0", "HEAD"]);
    git(&repo, &["bisect", "start", "HEAD", first.trim()]);
    fs::write(repo.join("notes.txt"), "notes\n").unwrap();
    canonical_path(&repo).expect("canonicalize")
}

/// With A and B both in a bisect, back to B its panel showed A's candidates until B's were read,
/// and a Good or Bad then marked one of A's commits in B.
#[test]
fn repo_switch_tab__the_bisect_view_of_the_repository_left_is_not_shown() {
    run_isolated!(
        "repo_switch_tab__the_bisect_view_of_the_repository_left_is_not_shown",
        |area| {
            let a = bisecting_repo(area, "alpha");
            let b = bisecting_repo(area, "beta");
            // B shown first, with its bisect view: kept for the return, as it was left.
            let mut d = Driver::open(&b);
            d.click_label("Open Bisect");
            d.run_until("B's bisect view", |app| {
                app.bisect_view
                    .as_ref()
                    .is_some_and(|v| v.current.is_some())
            });
            show(&mut d, &a);
            if !d.app.bisect_open {
                d.click_label("Open Bisect");
            }
            d.run_until("A's bisect view", |app| {
                app.bisect_view
                    .as_ref()
                    .is_some_and(|v| v.current.is_some())
            });
            d.settle();
            assert!(
                d.has_text_starting_with("alpha step"),
                "{:?}",
                d.visible_labels()
            );

            // B's own bisect is read on a thread: held back, as on a slow disk.
            let held = std::mem::replace(&mut d.app.bisect_rx, crossbeam_channel::unbounded().1);
            show(&mut d, &b);
            if !d.app.bisect_open {
                d.click_label("Open Bisect");
                d.settle();
            }
            let a_commits: Vec<String> = git_stdout(&a, &["rev-list", "HEAD"])
                .lines()
                .map(str::to_string)
                .collect();
            let shown = d.app.bisect_view.as_ref().and_then(|v| v.current.clone());
            assert!(
                shown.is_none_or(|commit| !a_commits.contains(&commit.hash)),
                "B shows A's commit to test"
            );
            assert!(
                !d.has_text_starting_with("alpha step"),
                "{:?}",
                d.visible_labels()
            );

            d.app.bisect_rx = held;
            d.run_until("B's bisect view", |app| {
                app.bisect_view
                    .as_ref()
                    .and_then(|v| v.current.as_ref())
                    .is_some_and(|c| !a_commits.contains(&c.hash))
            });
            d.settle();
            assert!(
                d.has_text_starting_with("beta step"),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

/// A merge of `incoming` stopped on `a.txt` and `b.txt` in the folder `name` of `area`.
fn two_file_conflicts_in(area: &Path, name: &str) -> PathBuf {
    let made = two_file_merge_conflict_repo(&area.join(format!("{name}-area")));
    let repo = area.join(name);
    fs::rename(&made, &repo).expect("rename the fixture");
    canonical_path(&repo).expect("canonicalize")
}

/// A *Save* confirmed in A while a version of another file was being kept there waited for it;
/// once B was shown, it saved B's file of the same path, with the picks made in B, and marked it
/// resolved (the release review of 2026-12-07, minor 21).
#[test]
fn conflict_save__a_save_waiting_in_a_repository_never_saves_in_another() {
    use ctrlgit_core::ai::{AiConfidence, AiResolution};
    run_isolated!(
        "conflict_save__a_save_waiting_in_a_repository_never_saves_in_another",
        |area| {
            let a = two_file_conflicts_in(area, "alpha");
            let b = two_file_conflicts_in(area, "beta");
            // Only `b.txt` left in conflict in B: its merge tool opens on it.
            git(&b, &["checkout", "--theirs", "--", "a.txt"]);
            git(&b, &["add", "--", "a.txt"]);
            let a_root = a.to_string_lossy().into_owned();
            let mut d = Driver::open_with(&a, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "stub".into();
                app.config.ai.endpoint = "http://127.0.0.1:9".into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            // `b.txt` with an answer of the AI of low confidence, then Save anyway: it waits.
            d.click_label("C b.txt");
            d.settle();
            let _ = d
                .app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .ai_asked(7, 1);
            d.app
                .ai_conflicts_tx
                .send((
                    a_root.clone(),
                    "b.txt".into(),
                    7,
                    Ok(vec![AiResolution {
                        number: 1,
                        text: Some("incoming\n".into()),
                        summary: "Kept the incoming line".into(),
                        confidence: AiConfidence::Low,
                    }]),
                ))
                .expect("send");
            d.settle();
            d.click_label("Save and mark resolved");
            d.settle();
            assert!(d.has("Save anyway"), "{:?}", d.visible_labels());
            // While the question is open, a version of `a.txt` is kept (waiting for A's write
            // lock): the Save confirmed then waits for it.
            let lock = d.app.repo_work.locks.of(&a_root);
            let writing = crate::app::repo_work::hold(&lock);
            d.app
                .keep_conflict_version("a.txt".into(), KeptVersion::Incoming);
            assert!(
                d.app.conflict_jobs.contains_key(&a_root),
                "a side is being kept"
            );
            d.click_label("Save anyway");
            d.settle();
            assert!(
                d.app.merge_save_queued.is_some(),
                "the save waits for the side"
            );

            // B, leaving the picks not saved, and its `b.txt` in the merge tool.
            d.app.open_repository(b.to_string_lossy().into_owned());
            d.settle();
            d.click_label("Leave anyway");
            d.run_until("B shown", |app| {
                Path::new(&app.repo_root) == b && in_merge_with_conflicts(app)
            });
            d.run_until("B's merge tool on b.txt", |app| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.path == "b.txt")
            });
            d.settle();
            d.settle();
            assert!(
                !status_text(&d.app).contains("before saving this file"),
                "A's Save was tried on B's b.txt: {}",
                status_text(&d.app)
            );
            let b_root = b.to_string_lossy().into_owned();
            d.run_until("nothing queued in B", |app| {
                app.repo_work.pending_in(&b_root) == 0 && !app.is_refreshing
            });
            assert!(
                git_stdout(&b, &["ls-files", "--unmerged", "--", "b.txt"])
                    .lines()
                    .count()
                    > 0,
                "B's b.txt was saved and marked resolved by A's Save"
            );
            assert!(
                fs::read_to_string(b.join("b.txt"))
                    .unwrap()
                    .contains("<<<<<<<"),
                "B's b.txt was written"
            );

            drop(writing);
            d.run_until("A's side kept", |app| app.local_jobs_pending == 0);
            assert!(
                git_stdout(&a, &["ls-files", "--unmerged", "--", "b.txt"])
                    .lines()
                    .count()
                    > 0,
                "nothing saved in A either: its picks were left unsaved on purpose"
            );
        },
    );
}

/// *Cancel* while a side or a *Restart* waits in the queue: the bar says *Cancelled*, and the
/// job must not run after (the release review of 2026-12-07, minor 14).
#[test]
fn conflict_use_side__cancel_stops_a_side_and_a_restart_waiting_in_the_queue() {
    run_isolated!(
        "conflict_use_side__cancel_stops_a_side_and_a_restart_waiting_in_the_queue",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let root = repo.to_string_lossy().into_owned();
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            let lock = d.app.repo_work.locks.of(&root);
            let writing = crate::app::repo_work::hold(&lock);
            d.click_label("C a.txt");
            d.settle();
            d.app
                .keep_conflict_version("a.txt".into(), KeptVersion::Incoming);
            d.settle();
            assert!(d.app.conflict_jobs.contains_key(&root), "the side waits");
            d.click_label("Cancel");
            d.settle();
            drop(writing);
            d.run_until("the side's answer", |app| {
                app.local_jobs_pending == 0 && !app.conflict_jobs.contains_key(&root)
            });
            assert!(
                status_text(&d.app).to_lowercase().contains("cancelled"),
                "{}",
                status_text(&d.app)
            );
            assert!(
                git_stdout(&repo, &["ls-files", "--unmerged", "--", "a.txt"])
                    .lines()
                    .count()
                    > 0,
                "the side ran after Cancel"
            );
            assert!(
                fs::read_to_string(repo.join("a.txt"))
                    .unwrap()
                    .contains("<<<<<<<"),
                "the file kept its conflict"
            );

            // A restart waiting behind a write, cancelled: the resolved file stays resolved.
            git(&repo, &["checkout", "--theirs", "--", "b.txt"]);
            git(&repo, &["add", "--", "b.txt"]);
            d.run_until("b.txt resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.iter().all(|c| c.path != "b.txt"))
                    && !app.is_refreshing
            });
            let writing = crate::app::repo_work::hold(&lock);
            d.app
                .restart_conflicts(&root, Some(vec!["b.txt".to_string()]));
            d.settle();
            d.click_label("Cancel");
            d.settle();
            drop(writing);
            d.run_until("the restart's answer", |app| {
                app.local_jobs_pending == 0 && !app.conflict_jobs.contains_key(&root)
            });
            assert_eq!(
                fs::read_to_string(repo.join("b.txt")).unwrap(),
                "incoming\n",
                "the restart ran after Cancel"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--unmerged", "--", "b.txt"]).trim(),
                ""
            );
        },
    );
}

/// The message of an action of A said again once A is read (*Push completed*): with B shown
/// first, B's read said it, as if it were about B, and A never did.
#[test]
fn repo_switch_tab__a_message_waiting_for_the_repository_left_names_it() {
    run_isolated!(
        "repo_switch_tab__a_message_waiting_for_the_repository_left_names_it",
        |area| {
            let a = named_fixture(area, "alpha");
            let b = named_fixture(area, "beta");
            let mut d = Driver::open(&a);
            // A's read after the action is held back, as on a large repository.
            let held = std::mem::replace(&mut d.app.refresh_rx, crossbeam_channel::unbounded().1);
            d.app.run_git_action_async("Push", |_| Ok(()));
            d.run_until("the push to end", |app| {
                !app.git_action_running()
                    && app
                        .status_after_refresh
                        .as_ref()
                        .map(|said| said.message.as_str())
                        == Some("Push completed")
            });
            assert!(
                d.app.status_after_refresh.is_some(),
                "said again after A's read"
            );

            d.app.open_repository(b.to_string_lossy().into_owned());
            d.settle();
            assert_eq!(status_text(&d.app), "Push completed (in alpha)");
            d.app.refresh_rx = held;
            d.run_until("B read", |app| {
                Path::new(&app.repo_root) == b
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| Path::new(&r.root) == b)
                    && !app.is_refreshing
            });
            d.settle();
            assert_ne!(
                status_text(&d.app),
                "Push completed",
                "B's read says A's message as B's"
            );
        },
    );
}

/// A double-click on a commit opens its first file once its details come: the details of another
/// commit, after a click elsewhere or in another repository, opened theirs instead.
#[test]
fn repo_switch_tab__a_double_click_opens_the_first_file_of_its_own_commit_only() {
    run_isolated!(
        "repo_switch_tab__a_double_click_opens_the_first_file_of_its_own_commit_only",
        |area| {
            let a = named_fixture(area, "alpha");
            let b = named_fixture(area, "beta");
            let mut d = Driver::open(&a);
            d.settle();
            let second = head_hash(&a);
            let row = d
                .commit_row(&second[..7], "second")
                .expect("the commit's row");

            // Its details held back, then another commit clicked in the same repository.
            let held = std::mem::replace(
                &mut d.app.commit_detail_rx,
                crossbeam_channel::unbounded().1,
            );
            d.double_click(row);
            d.settle();
            let base = git_stdout(&a, &["rev-parse", "HEAD~1"]).trim().to_string();
            // ↓ selects the commit below, `base`, before the double-clicked one's details come.
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert!(d.app.selected_hashes.contains(&base), "↓ selected base");
            d.app.commit_detail_rx = held;
            d.run_until("base's details", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == base)
            });
            d.settle();
            assert!(
                d.app.inspector_state.selected_file.is_none(),
                "a click opened the first file of the commit clicked: {:?}",
                d.app.inspector_state.selected_file
            );

            // The same in another repository.
            let row = d
                .commit_row(&second[..7], "second")
                .expect("the commit's row");
            let held = std::mem::replace(
                &mut d.app.commit_detail_rx,
                crossbeam_channel::unbounded().1,
            );
            d.double_click(row);
            d.settle();
            show(&mut d, &b);
            d.app.commit_detail_rx = held;
            let b_head = head_hash(&b);
            let b_row = d
                .commit_row(&b_head[..7], "second")
                .expect("B's commit row");
            d.click(b_row);
            d.run_until("B's details", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == b_head)
            });
            d.settle();
            assert!(
                d.app.inspector_state.selected_file.is_none(),
                "a click in B opened a file: {:?}",
                d.app.inspector_state.selected_file
            );
        },
    );
}

/// What a Settings action queued in A said (*Updated the repository's commit template*) came
/// on B's Settings page without naming A.
#[test]
fn repo_switch_tab__the_settings_page_names_the_repository_its_action_ended_in() {
    run_isolated!(
        "repo_switch_tab__the_settings_page_names_the_repository_its_action_ended_in",
        |area| {
            let a = named_fixture(area, "alpha");
            let b = named_fixture(area, "beta");
            let a_root = a.to_string_lossy().into_owned();
            let mut d = Driver::open(&a);
            let lock = d.app.repo_work.locks.of(&a_root);
            let writing = crate::app::repo_work::hold(&lock);
            fs::write(a.join("template.txt"), "Subject\n").expect("write the template");
            d.app.settings_state.commit_template_input = "template.txt".into();
            d.app
                .apply_commit_template(crate::settings::IdentityScope::Repository);
            d.settle();
            show(&mut d, &b);
            drop(writing);
            d.run_until("A's job", |app| app.local_jobs_pending == 0);
            d.settle();
            let said = d
                .app
                .settings_state
                .feedback_message
                .as_ref()
                .map(|(message, _)| message.clone())
                .unwrap_or_default();
            assert_eq!(said, "Updated the repository's commit template (in alpha)");
            assert_eq!(
                git_stdout(&a, &["config", "--local", "commit.template"]).trim(),
                "template.txt"
            );
        },
    );
}

/// Holds the write lock of the repository at `root` on a thread of its own until the sender
/// returned is used or dropped: what queues a write there waits for it.
fn hold_writes(lock: crate::app::repo_work::WriteLock) -> std::sync::mpsc::Sender<()> {
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let _writing = crate::app::repo_work::hold(&lock);
        held_tx.send(()).unwrap();
        let _ = release_rx.recv();
    });
    held_rx.recv().unwrap();
    release_tx
}

/// A's background fetch, still running once B is shown, made B busy (the toolbar said
/// *Background fetch…*, and its Cancel stopped B's work, not the fetch) and A not.
#[test]
fn sync_background_fetch__a_fetch_of_the_repository_left_keeps_it_busy_and_not_the_one_shown() {
    run_isolated!(
        "sync_background_fetch__a_fetch_of_the_repository_left_keeps_it_busy_and_not_the_one_shown",
        |area| {
            let (_origin, a) = origin_and_clone(area, "alpha");
            fs::write(a.join("new.txt"), "new\n").expect("write new.txt");
            let b = named_fixture(area, "beta");
            let a_root = a.to_string_lossy().into_owned();
            let b_root = b.to_string_lossy().into_owned();
            let mut d = Driver::open(&a);
            d.run_until("A read", |app| !app.is_refreshing);
            // A write of CtrlGit's holds A: its fetch starts and waits for it.
            let release = hold_writes(d.app.repo_work.locks.of(&a_root));
            d.app.next_auto_fetch = std::time::Instant::now();
            d.run_until("A's background fetch", |app| {
                app.running_here().as_deref() == Some("Background fetch")
            });

            show(&mut d, &b);
            assert!(
                !d.app.repo_busy(&b_root),
                "B is busy with A's background fetch"
            );
            assert_eq!(d.app.running_here(), None);
            assert!(
                !d.has("Background fetch…"),
                "B's toolbar says A's fetch: {:?}",
                d.visible_labels()
            );
            assert!(d.app.repo_busy(&a_root), "A's fetch holds A");

            release.send(()).unwrap();
            d.run_until("A's fetch to end", |app| !app.repo_busy(&a_root));
        },
    );
}

/// With the blame on in the diff of `dir/b.txt` in A, B's `dir/b.txt` opened in blame mode was
/// taken for the file blamed: its blame was never asked, and the spinner went on for ever.
#[test]
fn history_blame__the_file_of_the_same_path_in_the_repository_shown_gets_its_own_blame() {
    run_isolated!(
        "history_blame__the_file_of_the_same_path_in_the_repository_shown_gets_its_own_blame",
        |area| {
            let a = named_fixture(area, "alpha");
            let b = named_fixture(area, "beta");
            fs::write(b.join("dir/b.txt"), "bee in beta\n").expect("edit B's dir/b.txt");
            let mut d = Driver::open(&a);
            open_unstaged_diff(&mut d, "dir/b.txt", "bee changed");
            d.click_label("Toggle Git Blame");
            d.run_until("A's blame", |app| {
                app.diff_blame
                    .result
                    .as_ref()
                    .is_some_and(|blame| blame.content.iter().any(|l| l == "bee changed"))
            });

            show(&mut d, &b);
            open_unstaged_diff(&mut d, "dir/b.txt", "bee in beta");
            assert!(d.app.diff_blame_active, "the blame stays on, as chosen");
            d.run_until("B's blame", |app| {
                app.diff_blame
                    .result
                    .as_ref()
                    .is_some_and(|blame| blame.content.iter().any(|l| l == "bee in beta"))
            });
        },
    );
}

/// A job of A still queued or running kept B's merge tool open on a file no longer in conflict:
/// the read of B took it for one of B's jobs between two stops.
#[test]
fn conflict_resolve__the_merge_tool_closes_on_a_resolved_file_while_another_repository_has_a_job() {
    run_isolated!(
        "conflict_resolve__the_merge_tool_closes_on_a_resolved_file_while_another_repository_has_a_job",
        |area| {
            let a = named_fixture(area, "alpha");
            let b = two_file_conflicts_in(area, "beta");
            let a_root = a.to_string_lossy().into_owned();
            let mut d = Driver::open(&a);
            // A job of A waits for A's write lock.
            let release = hold_writes(d.app.repo_work.locks.of(&a_root));
            assert!(
                d.app
                    .queue_local_job("Slow job", None, |_| Ok(String::new()))
            );
            assert_eq!(d.app.repo_work.pending_in(&a_root), 1);

            show(&mut d, &b);
            d.run_until("B's merge", in_merge_with_conflicts);
            d.click_label("C b.txt");
            d.run_until("B's merge tool on b.txt", |app| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.path == "b.txt")
            });

            // `b.txt` resolved from a terminal.
            git(&b, &["checkout", "--theirs", "--", "b.txt"]);
            git(&b, &["add", "--", "b.txt"]);
            d.app.refresh_state_with_status(false);
            d.run_until("B read", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.iter().all(|c| c.path != "b.txt"))
            });
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_none(),
                "B's merge tool stayed open on a resolved file while A's job waited"
            );
            assert_eq!(
                d.app.repo_work.pending_in(&a_root),
                1,
                "A's job still waits"
            );

            release.send(()).unwrap();
            d.run_until("A's job", |app| app.local_jobs_pending == 0);
        },
    );
}

/// The last sentence of A (*Staged 3 files*) stayed under B, back from the cache with no
/// *Repository refreshed*, as if about B. Said again naming A; and a sentence that names its
/// repository already is not named again by the next switch.
#[test]
fn app_status_message__the_last_sentence_of_the_repository_left_names_it() {
    run_isolated!(
        "app_status_message__the_last_sentence_of_the_repository_left_names_it",
        |area| {
            let a = named_fixture(area, "alpha");
            let b = named_fixture(area, "beta");
            let c = named_fixture(area, "gamma");
            let mut d = Driver::open(&a);
            // All three read once: shown again from the cache, without "Repository refreshed".
            show(&mut d, &b);
            show(&mut d, &c);
            show(&mut d, &a);
            assert!(
                d.app
                    .queue_local_job("Stage", None, |_| Ok("Staged 3 files".into()))
            );
            d.run_until("the job and its read", jobs_and_their_refresh_done);
            assert_eq!(status_text(&d.app), "Staged 3 files");
            // Still on screen at the switch, however slow the machine was to get here.
            d.app.status_message.as_mut().expect("said").1 = std::time::Instant::now();

            show(&mut d, &b);
            assert_eq!(status_text(&d.app), "Staged 3 files (in alpha)");
            show(&mut d, &c);
            assert_eq!(
                status_text(&d.app),
                "Staged 3 files (in alpha)",
                "named again for the repository it was said in"
            );
        },
    );
}

/// A job of A still running as B is shown: the bar says so, named (*Staging… (in alpha)*), and
/// says how it ended once it has, named, instead of staying on *Staging…* (review of the 0.34,
/// minor 21). Never over what was said since.
#[test]
fn app_status_message__a_job_of_the_repository_left_says_how_it_ended() {
    run_isolated!(
        "app_status_message__a_job_of_the_repository_left_says_how_it_ended",
        |area| {
            let a = named_fixture(area, "alpha");
            let b = named_fixture(area, "beta");
            let a_root = a.to_string_lossy().into_owned();
            let mut d = Driver::open(&a);
            show(&mut d, &b);
            show(&mut d, &a);
            for said_since in [false, true] {
                let release = hold_writes(d.app.repo_work.locks.of(&a_root));
                assert!(
                    d.app
                        .queue_local_job("Staging", None, |_| Ok("Staged 3 file(s)".into()))
                );
                assert_eq!(status_text(&d.app), "Staging…");
                show(&mut d, &b);
                assert_eq!(status_text(&d.app), "Staging… (in alpha)");
                if said_since {
                    d.app.set_status("Copied the path");
                }
                release.send(()).unwrap();
                d.run_until("A's job", |app| app.local_jobs_pending == 0);
                d.settle();
                assert_eq!(
                    status_text(&d.app),
                    if said_since {
                        "Copied the path"
                    } else {
                        "Staged 3 file(s) (in alpha)"
                    }
                );
                show(&mut d, &a);
            }
        },
    );
}

/// A repository whose `topic` has two commits to cherry-pick onto `main`, as `fixture_repo`
/// in the folder `name` of `area`: the hashes of those two.
fn repo_to_cherry_pick(area: &Path, name: &str) -> (PathBuf, HashSet<String>) {
    let repo = named_fixture(area, name);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
    fs::write(repo.join("one.txt"), "one\n").unwrap();
    git(&repo, &["add", "one.txt"]);
    git(&repo, &["commit", "-qm", "topic one"]);
    fs::write(repo.join("two.txt"), "two\n").unwrap();
    git(&repo, &["add", "two.txt"]);
    git(&repo, &["commit", "-qm", "topic two"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["stash", "pop", "-q"]);
    let picked = ["topic", "topic~1"]
        .iter()
        .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
        .collect();
    (repo, picked)
}

/// A cherry-pick of A that ended while B was shown left its commits to select: back in A, the
/// first job of A to end selected them over the commit the user had clicked since. Now they are
/// selected on the return, as if A had stayed shown, and never after.
#[test]
fn pick_cherry_pick__the_commits_made_while_another_repository_is_shown_never_replace_a_later_selection()
 {
    run_isolated!(
        "pick_cherry_pick__the_commits_made_while_another_repository_is_shown_never_replace_a_later_selection",
        |area| {
            let (a, picked) = repo_to_cherry_pick(area, "alpha");
            let b = named_fixture(area, "beta");
            let a_root = a.to_string_lossy().into_owned();
            let mut d = Driver::open(&a);
            d.app.selected_hashes = picked.clone();
            // The cherry-pick waits for A's write lock: still running when B is shown.
            let release = hold_writes(d.app.repo_work.locks.of(&a_root));
            d.context_click_label("topic two");
            d.click_label("\u{E830} Cherry-Pick 2 commit(s)...");
            d.click_label("Start Cherry-Pick");
            d.run_until("the cherry-pick queued", |app| {
                app.rebase_editor.is_none() && app.repo_work.pending_in(&a_root) == 1
            });

            show(&mut d, &b);
            release.send(()).unwrap();
            d.run_until("A's cherry-pick", |app| app.local_jobs_pending == 0);
            assert_eq!(
                git_stdout(&a, &["log", "--format=%s", "-2", "main"]).trim(),
                "topic two\ntopic one"
            );
            let made: HashSet<String> = ["main", "main~1"]
                .iter()
                .map(|rev| git_stdout(&a, &["rev-parse", rev]).trim().to_string())
                .collect();

            // Back in A, its selection as left: the commits made take its place.
            show(&mut d, &a);
            assert_eq!(d.app.selected_hashes, made, "as if A had stayed shown");

            // The user clicks another commit; a job of A ends after.
            let base = git_stdout(&a, &["rev-parse", "main~2"]).trim().to_string();
            let row = d
                .commit_row(&base[..7], "second")
                .expect("the commit's row");
            d.click(row);
            d.settle();
            assert_eq!(d.app.selected_hashes, HashSet::from([base.clone()]));
            assert!(
                d.app
                    .queue_local_job("Stage", None, |_| Ok("Staged 1 file".into()))
            );
            d.run_until("the job and its read", jobs_and_their_refresh_done);
            d.settle();
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([base]),
                "the job selected the commits made over the user's"
            );
        },
    );
}
