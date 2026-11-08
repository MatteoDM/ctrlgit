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
