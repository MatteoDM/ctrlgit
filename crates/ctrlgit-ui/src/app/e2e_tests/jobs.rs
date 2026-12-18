//! Git actions and background jobs: order, cancel, locks, panics.

use super::*;

#[test]
fn e2e_local_git_jobs_run_in_click_order() {
    run_isolated!("e2e_local_git_jobs_run_in_click_order", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("the repository to load", |app| !app.is_refreshing);

        // A stage and a commit clicked back to back: the commit must see the staged file.
        let paths = vec!["dir/b.txt".to_string()];
        d.app.queue_local_job("Staging", None, move |root| {
            stage_files(root, &paths)
                .map(|_| "Staged".into())
                .map_err(|e| e.to_string())
        });
        d.app.queue_local_job("Committing", None, |root| {
            commit_changes(root, "queued commit", false)
                .map(|_| "Changes committed".into())
                .map_err(|e| e.to_string())
        });
        assert_eq!(d.app.local_jobs_pending, 2);

        d.run_until("both jobs and the refresh to finish", |app| {
            app.local_jobs_pending == 0
                && app.repo_state.as_ref().is_some_and(|r| {
                    r.changes == 0
                        && r.rows
                            .first()
                            .is_some_and(|row| row.subject == "queued commit")
                })
        });
        assert_eq!(
            git_stdout(&repo, &["show", "--name-only", "--format=", "HEAD"]).trim(),
            "dir/b.txt"
        );
    });
}

#[test]
fn e2e_a_lock_file_left_by_an_interrupted_command_can_be_removed() {
    run_isolated!(
        "e2e_a_lock_file_left_by_an_interrupted_command_can_be_removed",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let lock = repo.join(".git/index.lock");
            let file = fs::File::create(&lock).expect("leave a lock file");
            file.set_modified(SystemTime::now() - Duration::from_secs(600))
                .expect("age it");
            drop(file);

            d.click_label("Stage all");
            d.run_until("staging to fail on the lock", |app| {
                matches!(app.prompt_modal, Some(PromptModal::RemoveStaleLock { .. }))
            });
            d.settle();
            assert!(d.has("Remove Git Lock File"), "{:?}", d.visible_labels());
            d.click_label("Remove lock file");
            assert!(!lock.exists());
            d.click_label("Stage all");
            d.run_until("staging to work", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.unstaged.is_empty())
            });
        },
    );
}

/// Cancel stops the Git action running in the repository, with what it started, at once.
#[test]
fn e2e_cancel_stops_the_git_action_running() {
    run_isolated!("e2e_cancel_stops_the_git_action_running", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let started = std::time::Instant::now();
        d.app.run_git_action_async("Fetch", |root| {
            ctrlgit_core::git_exec(&root, &["-c", "alias.wait=!sleep 30", "wait"])
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        d.settle();
        assert!(d.has("Fetch…"), "{:?}", d.visible_labels());
        // Not again while it runs: one action at a time per repository.
        d.app.run_git_action_async("Push", |_| Ok(()));
        assert_eq!(status_text(&d.app), "A Git operation is already running");
        d.click_label("Cancel");
        d.run_until("the action to stop", |app| !app.git_action_running());
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "stopped, not waited for: {:?}",
            started.elapsed()
        );
        assert_eq!(status_text(&d.app), "Fetch cancelled");

        // What runs after it is not cancelled.
        d.app.run_git_action_async("Fetch", |root| {
            ctrlgit_core::git_exec(&root, &["status"])
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        d.run_until("the next action", |app| {
            !app.git_action_running() && !app.is_refreshing
        });
        assert!(
            status_text(&d.app).contains("Fetch completed"),
            "{}",
            status_text(&d.app)
        );
    });
}

/// A panic in a background job still ends it, as an error: the app doesn't wait for it forever,
/// and the next action and job run.
#[test]
fn e2e_a_panic_in_a_background_job_is_reported_and_work_goes_on() {
    run_isolated!(
        "e2e_a_panic_in_a_background_job_is_reported_and_work_goes_on",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app
                .run_git_action_async("Push", |_| panic!("a bug in the push"));
            // The outcome shows once the refresh after the action lands.
            d.run_until("the action to end", |app| {
                !app.git_action_running() && !app.is_refreshing
            });
            let status = status_text(&d.app);
            assert!(status.contains("internal error"), "{status}");
            assert!(status.contains("a bug in the push"), "{status}");

            d.app
                .queue_local_job("Staging", None, |_| panic!("a bug in the job"));
            d.app
                .queue_local_job("Staging", None, |_| Ok("the next job ran".into()));
            d.run_until("both jobs", |app| app.local_jobs_pending == 0);
            assert!(
                status_text(&d.app).contains("the next job ran"),
                "{}",
                status_text(&d.app)
            );
        },
    );
}

/// A panic while Compare reads its list of files ends the loading and says what happened,
/// as a failed `git diff` does: the spinner never stays (QA43).
#[test]
fn e2e_a_panic_reading_the_list_of_compare_ends_the_loading_and_says_so() {
    run_isolated!(
        "e2e_a_panic_reading_the_list_of_compare_ends_the_loading_and_says_so",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            crate::app::compare_view::PANIC_READING_COMPARE_FILES
                .store(true, std::sync::atomic::Ordering::Relaxed);
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            d.click_label("Compare");
            d.run_until("the list to stop loading", |app| !app.compare_files_loading);
            let error = d.app.compare_error.clone().unwrap_or_default();
            assert!(error.contains("internal error"), "{error}");
            assert!(error.contains("a bug in the list of Compare"), "{error}");

            // The next comparison reads its list.
            crate::app::compare_view::PANIC_READING_COMPARE_FILES
                .store(false, std::sync::atomic::Ordering::Relaxed);
            d.app.start_compare();
            d.run_until("the list", |app| {
                !app.compare_files_loading && !app.compare_files.is_empty()
            });
            assert!(d.app.compare_error.is_none());
        },
    );
}

/// A panic while the graph reads its next page is said, and the rows are read again whole
/// with the larger limit: never a page asked for and never answered, after which every page
/// was read again whole (QA43).
#[test]
fn e2e_a_panic_reading_a_page_of_the_history_is_said_and_the_rows_are_read_again() {
    run_isolated!(
        "e2e_a_panic_reading_a_page_of_the_history_is_said_and_the_rows_are_read_again",
        |area| {
            let repo = long_history_repo(area);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            crate::app::refresh::PANIC_READING_A_HISTORY_PAGE
                .store(true, std::sync::atomic::Ordering::Relaxed);
            let mut d = Driver::open_with_config(&repo, config);
            d.run_until("the first rows", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.has_more)
            });
            let limit = d.app.commit_limit;
            d.app.load_more_commits(crate::app::MORE_COMMITS_PAGE);
            d.run_until("the page's answer", |app| {
                app.more_commits_epoch.is_none() && !app.is_refreshing
            });
            let status = status_text(&d.app);
            assert!(status.contains("internal error"), "{status}");
            assert!(status.contains("a bug in the history page"), "{status}");
            assert!(d.app.commit_limit >= limit + crate::app::MORE_COMMITS_PAGE);
            d.run_until("the rows read again whole", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.len() >= limit + crate::app::MORE_COMMITS_PAGE)
            });
        },
    );
}

/// A refresh that started while a local job ran read the repository before it finished: its
/// answer is dropped, and a new refresh reads the result.
#[test]
fn e2e_a_refresh_started_before_a_local_job_finished_is_not_shown() {
    run_isolated!(
        "e2e_a_refresh_started_before_a_local_job_finished_is_not_shown",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            d.app.refresh_incremental();
            let stale = d.app.refresh_epoch;
            assert!(d.app.is_refreshing);
            d.app.queue_local_job("Staging", None, |root| {
                ctrlgit_core::ops::stage_files(root, &["dir/b.txt".to_string()])
                    .map(|_| "Staged".to_string())
                    .map_err(|e| e.to_string())
            });
            d.run_until("the job", |app| app.local_jobs_pending == 0);
            assert_ne!(
                d.app.refresh_epoch, stale,
                "the refresh in flight is dropped"
            );
            d.run_until("the new refresh", |app| !app.is_refreshing);
            assert!(
                d.app.repo_state.as_ref().is_some_and(|r| r
                    .working
                    .staged
                    .iter()
                    .any(|f| f.path == "dir/b.txt")),
                "the state shown is the one after the job"
            );
        },
    );
}

/// How many files `slow` adds; each one git writes takes a fifth of a second.
const SLOW_FILES: usize = 40;

/// The fixture with a branch `slow` that adds [`SLOW_FILES`] files under `many/`, opened on
/// `main` (with the fixture's change of `dir/b.txt`); a checkout of `slow` started and cancelled
/// once git has written a few of them, and the dialog it leaves on screen. Returns the files git
/// had written by then.
fn cancel_a_slow_checkout(d: &mut Driver, repo: &Path) -> usize {
    d.run_until("the repository", |app| !app.is_refreshing);
    // Set once the repository is open: a filter that runs a program would be asked about first.
    fs::write(repo.join(".git/info/attributes"), "many/* filter=slow\n").unwrap();
    git(repo, &["config", "filter.slow.smudge", "sleep 0.2; cat"]);
    let written = |repo: &Path| {
        (0..SLOW_FILES)
            .filter(|i| repo.join(format!("many/f{i:02}.txt")).is_file())
            .count()
    };
    d.app.checkout_branch("slow");
    d.run_until("git writing the files", |_| written(repo) >= 3);
    d.click_label("Cancel");
    d.run_until("what the cancel left", |app| {
        app.local_jobs_pending == 0
            && !app.is_refreshing
            && status_text(app).contains("git had already changed")
    });
    d.settle();
    let count = d
        .app
        .repo_state
        .as_ref()
        .map(|repo| {
            repo.working
                .unstaged
                .iter()
                .filter(|file| file.path.starts_with("many/"))
                .count()
        })
        .unwrap_or_default();
    assert!((3..SLOW_FILES).contains(&count), "{count}");
    count
}

fn slow_branch(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["checkout", "-q", "-b", "slow"]);
    fs::create_dir_all(repo.join("many")).unwrap();
    for i in 0..SLOW_FILES {
        fs::write(
            repo.join(format!("many/f{i:02}.txt")),
            format!("slow {i}\n"),
        )
        .unwrap();
    }
    git(&repo, &["add", "many"]);
    git(&repo, &["commit", "-qm", "slow"]);
    git(&repo, &["checkout", "-q", "main"]);
    repo
}

/// Case 46 (docs/reviews/GIT_SEMANTICS_AUDIT.md): *Cancel* during a long checkout kills git
/// halfway. HEAD stays on `main`, the files git had already written stay and look like changes
/// of the user's on it, and git's `index.lock` would stop every later command. The lock is
/// removed at once, the status says what was left instead of only "Checkout cancelled" (the
/// user's own change, `dir/b.txt`, not counted), and the *Checkout Cancelled* dialog finishes the
/// checkout: those files put back, then the checkout again, carrying the user's change.
#[test]
fn e2e_a_checkout_cancelled_halfway_says_what_git_had_already_changed() {
    run_isolated!(
        "e2e_a_checkout_cancelled_halfway_says_what_git_had_already_changed",
        |area| {
            let repo = slow_branch(area);
            let mut d = Driver::open(&repo);
            let count = cancel_a_slow_checkout(&mut d, &repo);
            assert_eq!(
                status_text(&d.app),
                format!(
                    "Checkout cancelled: git had already changed {count} files, which \
                     now show as changes on 'main'. Discard them to go back to where you were \
                     (your changes listed before are not among them)."
                )
            );
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.branch.as_deref()),
                Some("main")
            );
            assert!(
                !repo.join(".git/index.lock").exists(),
                "CtrlGit's own lock is removed at once"
            );

            assert_eq!(d.dialog_title().as_deref(), Some("Checkout Cancelled"));
            assert!(
                d.has(&format!(
                    "git had already changed {count} files, which now show as changes on \
                     'main'. Your changes listed before the checkout are not among them."
                )),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Finish Checking Out 'slow'");
            d.run_until("the checkout finished", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("slow")
            });
            for i in 0..SLOW_FILES {
                assert_eq!(
                    fs::read_to_string(repo.join(format!("many/f{i:02}.txt"))).unwrap(),
                    format!("slow {i}\n")
                );
            }
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n",
                "the user's own change follows the checkout"
            );
            let unstaged: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .map(|r| r.working.unstaged.iter().map(|f| f.path.clone()).collect())
                .unwrap_or_default();
            assert_eq!(unstaged, ["dir/b.txt"]);
        }
    );
}

/// The *Checkout Cancelled* dialog's *Put Back 'main'*: the files git had written go (they were
/// new on `slow`), the user's own change stays, HEAD is still on `main`, and nothing is in the
/// bin: none of it was the user's work.
#[test]
fn e2e_put_back_after_a_cancelled_checkout_leaves_only_the_users_change() {
    run_isolated!(
        "e2e_put_back_after_a_cancelled_checkout_leaves_only_the_users_change",
        |area| {
            let repo = slow_branch(area);
            let mut d = Driver::open(&repo);
            cancel_a_slow_checkout(&mut d, &repo);
            d.click_label("Put Back 'main'");
            d.run_until("the files put back", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).starts_with("Put back")
            });
            assert!(
                status_text(&d.app).ends_with("'main' is as it was before the checkout"),
                "{}",
                status_text(&d.app)
            );
            assert!(
                !repo
                    .join("many")
                    .read_dir()
                    .is_ok_and(|mut dir| dir.any(|entry| entry.is_ok_and(|e| e.path().is_file())))
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            let unstaged: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .map(|r| r.working.unstaged.iter().map(|f| f.path.clone()).collect())
                .unwrap_or_default();
            assert_eq!(unstaged, ["dir/b.txt"]);
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.branch.as_deref()),
                Some("main")
            );
        }
    );
}

/// [`slow_branch`] with `a.txt` changed on `slow` too, and on `main` the user's own change of
/// its first line, in a hunk of its own: the checkout of `slow` refuses to carry it over and goes
/// through the autostash, whose pop on `slow` merges cleanly. `dir/b.txt` is the fixture's change.
fn slow_branch_over_the_users_change(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-q", "-b", "slow"]);
    fs::create_dir_all(repo.join("many")).unwrap();
    for i in 0..SLOW_FILES {
        fs::write(
            repo.join(format!("many/f{i:02}.txt")),
            format!("slow {i}\n"),
        )
        .unwrap();
    }
    fs::write(repo.join("a.txt"), "one\ntwo\nslow\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "slow"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["stash", "pop", "-q"]);
    fs::write(repo.join("a.txt"), "zero\none\ntwo\n").unwrap();
    repo
}

/// A checkout of `slow` with the autostash (on by default), cancelled once git has written a
/// few files: `a.txt`, first in the index, already has `slow`'s version.
fn cancel_a_slow_autostash_checkout(d: &mut Driver, repo: &Path) {
    assert!(d.app.config.checkout_autostash, "on by default");
    cancel_a_slow_checkout(d, repo);
    assert_eq!(d.dialog_title().as_deref(), Some("Checkout Cancelled"));
    assert!(
        status_text(&d.app).contains("Your own changes are kept in the stash"),
        "{}",
        status_text(&d.app)
    );
    assert_eq!(stash_count(repo), 1, "the autostash");
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "one\ntwo\nslow\n",
        "git had written slow's a.txt"
    );
}

fn stash_count(repo: &Path) -> usize {
    git_stdout(repo, &["stash", "list"]).lines().count()
}

/// Code review 2026-11-25, A8: *Put Back 'main'* after a checkout with the autostash was
/// cancelled said "'main' is as it was before the checkout" and left `a.txt` with `slow`'s
/// version (listed before, so not counted as written) and the user's changes in the stash. It
/// puts back what git wrote over the user's files too, then applies the autostash.
#[test]
fn e2e_put_back_after_a_cancelled_autostash_checkout_brings_the_users_changes_back() {
    run_isolated!(
        "e2e_put_back_after_a_cancelled_autostash_checkout_brings_the_users_changes_back",
        |area| {
            let repo = slow_branch_over_the_users_change(area);
            let mut d = Driver::open(&repo);
            cancel_a_slow_autostash_checkout(&mut d, &repo);
            d.click_label("Put Back 'main'");
            d.run_until("the files put back", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).starts_with("Put back")
            });
            let status = status_text(&d.app);
            assert!(
                status.contains("applied your changes again from the stash")
                    && status.ends_with("'main' is as it was before the checkout"),
                "{status}"
            );
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "zero\none\ntwo\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            assert!(
                !repo
                    .join("many")
                    .read_dir()
                    .is_ok_and(|mut dir| dir.any(|entry| entry.is_ok_and(|e| e.path().is_file()))),
                "slow's new files went"
            );
            assert_eq!(stash_count(&repo), 0, "the autostash applied and dropped");
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.branch.as_deref()),
                Some("main")
            );
        }
    );
}

/// Phase 6 of the plan after review 2026-11-25 (left open by the review's phase 6): with an
/// older stash of the same message in the list (a checkout of the same branch cancelled
/// before), the autostash of the cancelled checkout dropped by hand was found by its message:
/// Put Back applied that older stash. It is named, and found, by the id git gave it: the
/// dialog names it so, and Put Back says it is gone and applies nothing.
#[test]
fn e2e_put_back_never_applies_an_older_stash_with_the_autostashs_message() {
    run_isolated!(
        "e2e_put_back_never_applies_an_older_stash_with_the_autostashs_message",
        |area| {
            let repo = slow_branch_over_the_users_change(area);
            let message = "CtrlGit autostash before checking out 'slow'";
            fs::write(repo.join("older.txt"), "an older autostash\n").unwrap();
            git(
                &repo,
                &[
                    "stash",
                    "push",
                    "-q",
                    "-u",
                    "-m",
                    message,
                    "--",
                    "older.txt",
                ],
            );
            let older = git_stdout(&repo, &["rev-parse", "stash@{0}"]);
            let mut d = Driver::open(&repo);
            cancel_a_slow_checkout(&mut d, &repo);
            assert_eq!(d.dialog_title().as_deref(), Some("Checkout Cancelled"));
            let short = git_stdout(&repo, &["rev-parse", "--short", "stash@{0}"])
                .trim()
                .to_string();
            assert!(
                d.has_text_starting_with(&format!(
                    "Your own changes are kept in the stash '{message}' ({short})"
                )),
                "{:?}",
                d.visible_labels()
            );
            // Dropped by hand, in a terminal.
            git(&repo, &["stash", "drop", "-q", "stash@{0}"]);
            d.click_label("Put Back 'main'");
            d.run_until("the files put back", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).starts_with("Put back")
            });
            let status = status_text(&d.app);
            assert!(
                status.contains(&format!(
                    "The stash '{message}' ({short}) is no longer in the list of stashes: nothing \
                     was applied from it"
                )),
                "{status}"
            );
            assert!(!repo.join("older.txt").exists(), "the older stash applied");
            assert_eq!(stash_count(&repo), 1, "the older stash kept");
            assert_eq!(git_stdout(&repo, &["rev-parse", "stash@{0}"]), older);
        }
    );
}

/// Code review 2026-11-25, A8: *Finish Checking Out* after a checkout with the autostash was
/// cancelled stashed `slow`'s `a.txt` as if it were the user's, said "your uncommitted changes
/// were stashed and applied again", and left the real ones in the first stash. It finishes the
/// checkout and applies that autostash, as the checkout would have.
#[test]
fn e2e_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes() {
    run_isolated!(
        "e2e_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes",
        |area| {
            let repo = slow_branch_over_the_users_change(area);
            let mut d = Driver::open(&repo);
            cancel_a_slow_autostash_checkout(&mut d, &repo);
            d.click_label("Finish Checking Out 'slow'");
            d.run_until("the checkout finished", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("slow")
            });
            let status = status_text(&d.app);
            assert!(
                status.contains("your uncommitted changes were applied again from the stash"),
                "{status}"
            );
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "zero\none\ntwo\nslow\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            assert_eq!(stash_count(&repo), 0, "no stash left behind");
            assert_eq!(
                (0..SLOW_FILES)
                    .filter(|i| repo.join(format!("many/f{i:02}.txt")).is_file())
                    .count(),
                SLOW_FILES
            );
        }
    );
}

/// Code review 2026-11-26, M7: a checkout with the autostash cancelled, whose stash conflicts
/// on `slow` (the user changed the line `slow` changes), then *Finish Checking Out*: the
/// checkout is done and the stash kept, and the status said so with its id until the generic
/// conflict stop replaced it with "Stopped on 1 conflicted file: … then continue, or abort",
/// with no operation in progress and the stash no longer named. Said as it is; *Undo Stash
/// Apply* takes the stash back.
#[test]
fn flowb_finish_after_a_cancel_whose_autostash_conflicts_is_undone() {
    run_isolated!(
        "flowb_finish_after_a_cancel_whose_autostash_conflicts_is_undone",
        |area| {
            let repo = slow_branch_over_the_users_change(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nmine\n").unwrap();
            let mut d = Driver::open(&repo);
            cancel_a_slow_checkout(&mut d, &repo);
            assert_eq!(d.dialog_title().as_deref(), Some("Checkout Cancelled"));
            d.click_label("Finish Checking Out 'slow'");
            d.run_until("the checkout finished", |app| {
                jobs_and_their_refresh_done(app)
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("slow")
            });
            d.settle_until_still();
            let status = status_text(&d.app);
            assert!(has_unmerged_files(&repo), "{status}");
            assert_eq!(stash_count(&repo), 1);
            let named = git_stdout(&repo, &["rev-parse", "--short", "stash@{0}"])
                .trim()
                .to_string();
            assert!(
                status.contains(&format!("({named})")) && !status.contains("continue, or abort"),
                "the stash keeping the user's changes is not named, and an operation to \
                 continue or abort is said: {status}"
            );
            assert!(d.app.undoable_stash_apply().is_some(), "undo offered");
            d.click_label("Undo Stash Apply…");
            d.run_until("the question", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::UndoStashApplyConfirm(..))
                )
            });
            d.settle_until_still();
            d.click_label("Undo Apply");
            d.run_until("the undo", jobs_and_their_refresh_done);
            assert!(!has_unmerged_files(&repo), "{}", status_text(&d.app));
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\nslow\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee\n",
                "the user's other change taken back too, in the stash"
            );
            assert_eq!(stash_count(&repo), 1);
            assert_eq!(
                (0..SLOW_FILES)
                    .filter(|i| repo.join(format!("many/f{i:02}.txt")).is_file())
                    .count(),
                SLOW_FILES
            );
        }
    );
}
