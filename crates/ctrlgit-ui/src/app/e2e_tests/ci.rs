//! The CI status marks: which commits are asked of the hosting service (the branch tips, HEAD,
//! the pushed branches and the pull requests, never the whole history), the marks drawn from
//! its answers in the graph, the sidebar and the pull requests dialog, the page a click opens,
//! the note that says what is missing, the setting and the palette commands. Tests read nothing
//! from a server: they answer the batches the app starts (`CiReader::answer`).

use super::*;
use crate::modals::PaletteCommand;
use ctrlgit_core::ci_status::{CiCheck, CiError, CiState, CiStatus};

const REMOTE: &str = "https://github.example.invalid/acme/widgets.git";

/// Three commits on `main`, pushed (its upstream at HEAD); `feature` at the second, not pushed.
/// Returns the repository and the ids of the commits, oldest first.
fn pushed_repo(area: &Path) -> (PathBuf, [String; 3]) {
    pushed_repo_at(area, REMOTE)
}

/// [`pushed_repo`], with `remote` as `origin`.
fn pushed_repo_at(area: &Path, remote: &str) -> (PathBuf, [String; 3]) {
    let repo = area.join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Tester"]);
    git(&repo, &["config", "user.email", "test@example.com"]);
    for name in ["one", "two", "three"] {
        fs::write(repo.join(format!("{name}.txt")), format!("{name}\n")).unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", name]);
    }
    git(&repo, &["branch", "feature", "HEAD~1"]);
    // A remote whose host never answers.
    git(&repo, &["remote", "add", "origin", remote]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&repo, &["config", "branch.main.remote", "origin"]);
    git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
    let id = |rev: &str| git_stdout(&repo, &["rev-parse", rev]).trim().to_string();
    let ids = [id("HEAD~2"), id("HEAD~1"), id("HEAD")];
    // The driver waits for a change in the working tree.
    fs::write(
        repo.join("wip.txt"),
        "wip
",
    )
    .unwrap();
    // The path the app opens it under (`repo_root`), as `fixture_repo` returns: on macOS the
    // temporary directory is under `/var`, a link to `/private/var`.
    let repo = canonical_path(&repo).expect("canonicalize repository");
    (repo, ids)
}

fn check(name: &str, state: CiState) -> CiCheck {
    CiCheck {
        name: name.to_string(),
        state,
        detail: String::new(),
    }
}

fn passed(sha: &str) -> CiStatus {
    CiStatus {
        state: Some(CiState::Success),
        checks: vec![check("build", CiState::Success)],
        url: Some(format!(
            "https://github.example.invalid/acme/widgets/commit/{sha}/checks"
        )),
        truncated: false,
    }
}

fn failed() -> CiStatus {
    CiStatus {
        state: Some(CiState::Failure),
        checks: vec![
            check("build", CiState::Success),
            check("test", CiState::Failure),
        ],
        url: Some("https://github.example.invalid/acme/widgets/runs/7".to_string()),
        truncated: false,
    }
}

fn mark_of(what: &str, summary: &str) -> String {
    format!("CI status of {what}: {summary}")
}

#[test]
fn e2e_ci_status_marks_the_branch_tips_the_pushed_branches_and_the_pull_requests() {
    run_isolated!(
        "e2e_ci_status_marks_the_branch_tips_the_pushed_branches_and_the_pull_requests",
        |area| {
            let (repo, [first, second, head]) = pushed_repo(area);
            let mut d = Driver::open(&repo);
            let _ = crate::external::take_opened();
            d.run_until("a batch of CI reads", |app| !app.ci.asked.is_empty());

            // HEAD (main, origin/main) and feature's tip: not the commit without a branch.
            let mut asked = d.app.ci.asked[0].clone();
            asked.sort();
            let mut tips = vec![second.clone(), head.clone()];
            tips.sort();
            assert_eq!(asked, tips, "first commit {first}");
            assert_eq!(d.app.ci.asked.len(), 1, "one batch at a time");

            d.app.ci.answer(&head, Ok(passed(&head)));
            d.app.ci.answer(&second, Ok(failed()));
            d.app.ci.finish(true);
            d.settle();
            let head_mark = mark_of(&format!("commit {}", &head[..7]), "1 check passed");
            let second_mark = mark_of(&format!("commit {}", &second[..7]), "1 of 2 checks failed");
            assert!(d.has(&head_mark), "{:?}", d.visible_labels());
            assert!(d.has(&second_mark), "{:?}", d.visible_labels());
            assert!(d.has(&mark_of("branch main", "1 check passed")));
            assert!(
                !d.has_text_starting_with("CI status of branch feature"),
                "not pushed: no status of its own"
            );
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:#?}");

            // A click opens the failed run on the server.
            d.click_label(&second_mark);
            assert_eq!(
                crate::external::take_opened(),
                ["https://github.example.invalid/acme/widgets/runs/7"]
            );
            d.settle();
            assert_eq!(
                d.app.ci.asked.len(),
                1,
                "finished statuses are not read again right away"
            );

            // A pull request whose head is feature's tip, in the sidebar and in the dialog. The
            // repository's opening read its pull requests (they load by themselves): its answer,
            // late under load, would replace the list set here with its own (an error, as no
            // `gh` is installed for the test), so it is waited for first.
            d.run_until("the pull requests read at the opening to answer", |app| {
                app.sidebar_state.pull_requests_loaded && !app.sidebar_state.pull_requests_loading
            });
            d.app.sidebar_state.pull_requests_loading = false;
            d.app.sidebar_state.pull_requests_error = None;
            d.app.sidebar_state.pull_requests_open = true;
            d.app.sidebar_state.pull_requests_filter_state = Some("all".to_string());
            d.app.sidebar_state.pull_requests = vec![ctrlgit_core::PullRequestItem {
                number: 42,
                title: "Add the feature".to_string(),
                author: "alice".to_string(),
                head_ref: "feature".to_string(),
                base_ref: "main".to_string(),
                state: ctrlgit_core::PullRequestState::Open,
                is_draft: false,
                url: "https://github.example.invalid/acme/widgets/pull/42".to_string(),
                updated_at: String::new(),
                head_sha: second.clone(),
                head_repo: String::new(),
            }];
            d.settle();
            let pr_mark = mark_of("Pull Request #42", "1 of 2 checks failed");
            assert_eq!(
                d.widget_matches(&pr_mark).len(),
                1,
                "{:?}",
                d.visible_labels()
            );
            d.app
                .execute_palette_command(PaletteCommand::CheckoutPullRequest);
            d.settle();
            assert!(d.has("Add the feature"));
            assert_eq!(
                d.widget_matches(&pr_mark).len(),
                2,
                "the dialog's row has it too: {:?}",
                d.visible_labels()
            );
        }
    );
}

#[test]
fn e2e_ci_status_says_what_is_missing_and_follows_its_setting_and_the_palette() {
    run_isolated!(
        "e2e_ci_status_says_what_is_missing_and_follows_its_setting_and_the_palette",
        |area| {
            let (repo, [_, second, head]) = pushed_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("a batch of CI reads", |app| !app.ci.asked.is_empty());

            // A private repository without an account: said where the marks would be.
            let private = "This GitHub repository is private or needs a sign-in: add an account for github.example.invalid in Settings → Cloud & Forge Integrations to see its CI status.";
            d.app
                .ci
                .answer(&head, Err(CiError::NeedsAccount(private.to_string())));
            d.app.ci.finish(false);
            d.settle();
            assert!(d.has(private), "{:?}", d.visible_labels());
            d.settle();
            assert_eq!(
                d.app.ci.asked.len(),
                1,
                "nothing more is asked until it is fixed"
            );

            // Its button opens the page where the account and the setting are.
            d.click_label("Add Account…");
            assert_eq!(d.app.active_tab, AppTab::Settings);
            assert_eq!(
                d.app.settings_state.active_category,
                crate::settings::SettingsCategory::Integrations
            );
            // Whether Git Credential Manager is installed is asked on a thread, and where it is
            // not (Linux without it) its answer adds a line to the accounts card, above CI Status:
            // a late answer would move the toggle between finding it and clicking it.
            d.run_until("the Git Credential Manager check", |app| {
                app.settings_state.gcm.installed.is_some()
            });
            d.settle();
            // The accounts are at the top; the setting is found by its name.
            assert!(d.has("GitHub Account & Token"), "{:?}", d.visible_labels());
            d.app.settings_state.search_query = "ci status".to_string();
            d.settle();
            assert!(d.has("CI Status"), "{:?}", d.visible_labels());
            d.click_label("CI Status");
            assert!(!d.app.config.forge_ci_status);
            assert!(
                ctrlgit_core::config::load_config().forge_ci_status == d.app.config.forge_ci_status,
                "saved"
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Graph);
            d.settle();
            assert!(d.app.ci.cache.is_empty(), "turned off, its memory is freed");
            assert!(!d.has(private));
            assert_eq!(
                PaletteCommand::RefreshCiStatus.unavailable(&d.app.palette_context()),
                Some("CI status is off: turn it on in Settings → Cloud & Forge Integrations")
            );
            assert_eq!(
                PaletteCommand::ToggleCiStatus.state(&d.app.palette_context()),
                Some(false)
            );

            // Back on from the palette: the marks are read again.
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("Toggle CI Status");
            d.key(Key::Enter, Modifiers::NONE);
            assert!(d.app.config.forge_ci_status);
            d.run_until("a new batch", |app| app.ci.asked.len() == 2);
            d.app.ci.answer(&head, Ok(passed(&head)));
            d.app.ci.answer(&second, Ok(failed()));
            d.app.ci.finish(true);
            d.settle();
            assert!(d.has(&mark_of("branch main", "1 check passed")));

            // A rate limit stops the reads; Refresh CI Status starts them again.
            let pending = CiStatus {
                state: Some(CiState::Pending),
                checks: vec![check("deploy", CiState::Pending)],
                url: None,
                truncated: false,
            };
            d.app
                .ci
                .cache
                .record(&head, Ok(pending), std::time::Instant::now());
            d.app
                .ci
                .cache
                .record(&head, Err(CiError::RateLimited("GitHub allows no more requests for now (rate limit): CI status pauses for a while.".into())), std::time::Instant::now());
            d.settle();
            assert!(d.has_text_starting_with("GitHub allows no more requests"));
            assert!(d.app.palette_context().ci_status);
            assert_eq!(
                PaletteCommand::RefreshCiStatus.unavailable(&d.app.palette_context()),
                None
            );
            let batches = d.app.ci.asked.len();
            d.app
                .execute_palette_command(PaletteCommand::RefreshCiStatus);
            d.run_until("the running status read again", |app| {
                app.ci.asked.len() > batches
            });
            // The running one, and the finished one on screen (asked again by the user).
            let mut asked = d.app.ci.asked.last().unwrap().clone();
            asked.sort();
            let mut tips = vec![second.clone(), head.clone()];
            tips.sort();
            assert_eq!(asked, tips);
            assert!(!d.has_text_starting_with("GitHub allows no more requests"));
        }
    );
}

/// Opens `pushed_repo` and answers its first batch: HEAD passed, feature's tip failed, read
/// `with_token` or not. Returns the driver and the ids of feature's tip and HEAD.
fn failed_and_passed(area: &Path, with_token: bool) -> (Driver, String, String) {
    let (repo, [_, second, head]) = pushed_repo(area);
    let mut d = Driver::open(&repo);
    d.run_until("a batch of CI reads", |app| !app.ci.asked.is_empty());
    d.app.ci.answer(&head, Ok(passed(&head)));
    d.app.ci.answer(&second, Ok(failed()));
    d.app.ci.finish(with_token);
    d.settle();
    let failed_mark = mark_of(&format!("commit {}", &second[..7]), "1 of 2 checks failed");
    assert!(d.has(&failed_mark), "{:?}", d.visible_labels());
    (d, second, head)
}

/// A failed job run again on the same commit (GitHub's Re-run jobs) turns its ✗ into ✓ with no
/// new commit: Refresh CI Status reads again the finished commits on screen, passed and failed,
/// also without a token, and then nothing more.
#[test]
fn e2e_refresh_ci_status_reads_again_the_finished_commits_on_screen() {
    run_isolated!(
        "e2e_refresh_ci_status_reads_again_the_finished_commits_on_screen",
        |area| {
            let (mut d, second, head) = failed_and_passed(area, false);
            d.settle();
            assert_eq!(
                d.app.ci.asked.len(),
                1,
                "finished: not read again by itself"
            );

            d.app
                .execute_palette_command(PaletteCommand::RefreshCiStatus);
            d.run_until("the finished commits read again", |app| {
                app.ci.asked.len() == 2
            });
            let mut asked = d.app.ci.asked[1].clone();
            asked.sort();
            let mut tips = vec![second.clone(), head.clone()];
            tips.sort();
            assert_eq!(asked, tips);

            d.app.ci.answer(&head, Ok(passed(&head)));
            d.app.ci.answer(&second, Ok(passed(&second)));
            d.app.ci.finish(false);
            d.settle();
            let now_passed = mark_of(&format!("commit {}", &second[..7]), "1 check passed");
            assert!(d.has(&now_passed), "{:?}", d.visible_labels());
            assert!(
                !d.has_text_starting_with(&format!("CI status of commit {}: 1 of 2", &second[..7]))
            );
            d.app.ci.clock_ahead = std::time::Duration::from_secs(24 * 3600);
            d.settle();
            d.settle();
            assert_eq!(
                d.app.ci.asked.len(),
                2,
                "read once, then never again by itself"
            );
        }
    );
}

/// With a token a failed commit on screen is read again by itself after 5 minutes (a job run
/// again turns it ✓); a passed one is not.
#[test]
fn e2e_a_failed_commit_is_read_again_by_itself_with_a_token() {
    run_isolated!(
        "e2e_a_failed_commit_is_read_again_by_itself_with_a_token",
        |area| {
            let (mut d, second, _) = failed_and_passed(area, true);
            // The window comes back by itself for it, with no input: the frames of a test run
            // whether asked for or not, so what the app asked for is checked here.
            let wait = d
                .app
                .ci
                .wakes_at
                .expect("a repaint asked for the failed commit")
                .saturating_duration_since(d.app.ci.now());
            assert!(
                wait > std::time::Duration::from_secs(4 * 60)
                    && wait <= std::time::Duration::from_secs(5 * 60),
                "{wait:?}"
            );
            d.app.ci.clock_ahead = std::time::Duration::from_secs(4 * 60);
            d.settle();
            d.settle();
            assert_eq!(d.app.ci.asked.len(), 1, "not before 5 minutes");

            d.app.ci.clock_ahead = std::time::Duration::from_secs(5 * 60);
            d.run_until("the failed commit read again", |app| {
                app.ci.asked.len() == 2
            });
            assert_eq!(
                d.app.ci.asked[1],
                std::slice::from_ref(&second),
                "the failed one alone"
            );
            d.app.ci.answer(&second, Ok(passed(&second)));
            d.app.ci.finish(true);
            d.settle();
            let now_passed = mark_of(&format!("commit {}", &second[..7]), "1 check passed");
            assert!(d.has(&now_passed), "{:?}", d.visible_labels());
            assert_eq!(d.app.ci.wakes_at, None, "nothing due: no repaint asked for");
            d.app.ci.clock_ahead = std::time::Duration::from_secs(24 * 3600);
            d.settle();
            d.settle();
            assert_eq!(d.app.ci.asked.len(), 2, "passed: never again by itself");
        }
    );
}

/// A tag pushed on a commit already passed starts its CI (a release workflow) there: once the
/// push worked, the commit the tag points at (an annotated tag, peeled) is read again a minute
/// later, without a token too, and a failed release shows. A push the server refuses reads
/// nothing again.
#[test]
fn e2e_a_tag_pushed_reads_its_commit_again() {
    run_isolated!("e2e_a_tag_pushed_reads_its_commit_again", |area| {
        let (repo, [_, second, head]) = pushed_repo(area);
        git(&repo, &["tag", "-a", "v1.0.0", "-m", "Release", &head]);
        git(&repo, &["tag", "v0.9", &head]);
        // Pushes go to a repository on disk; the remote's address stays the server's. It
        // already has a v0.9 elsewhere: pushing ours is refused.
        let server = area.join("server.git");
        let server = server.to_string_lossy().into_owned();
        git(area, &["init", "-q", "--bare", &server]);
        git(
            &repo,
            &["push", "-q", &server, &format!("{second}:refs/tags/v0.9")],
        );
        git(&repo, &["config", "remote.origin.pushurl", &server]);
        let mut d = Driver::open(&repo);
        d.run_until("a batch of CI reads", |app| !app.ci.asked.is_empty());
        d.app.ci.answer(&head, Ok(passed(&head)));
        d.app.ci.answer(&second, Ok(passed(&second)));
        d.app.ci.finish(false);
        d.settle();
        let ctx = d.ctx.clone();
        let ahead = |secs: u64| std::time::Duration::from_secs(secs);

        d.app
            .handle_sidebar_action(&ctx, SidebarAction::PushTags(vec!["v0.9".to_string()]));
        d.run_until("the refused push", |app| app.local_jobs_pending == 0);
        d.settle();
        d.app.ci.clock_ahead = ahead(120);
        d.settle();
        d.settle();
        assert_eq!(
            d.app.ci.asked.len(),
            1,
            "a refused push reads nothing again"
        );

        d.app
            .handle_sidebar_action(&ctx, SidebarAction::PushTag("v1.0.0".to_string()));
        d.run_until("the tag pushed", |app| app.local_jobs_pending == 0);
        d.settle();
        assert_eq!(
            git_stdout(&repo, &["ls-remote", &server, "refs/tags/v1.0.0^{}"])
                .split_whitespace()
                .next(),
            Some(head.as_str()),
            "pushed"
        );
        d.app.ci.clock_ahead = ahead(120 + 50);
        d.settle();
        d.settle();
        assert_eq!(d.app.ci.asked.len(), 1, "not before a minute");
        d.app.ci.clock_ahead = ahead(120 + 61);
        d.run_until("the tagged commit read again", |app| {
            app.ci.asked.len() == 2
        });
        assert_eq!(
            d.app.ci.asked[1],
            std::slice::from_ref(&head),
            "the commit, not the tag object"
        );
        d.app.ci.answer(&head, Ok(failed()));
        d.app.ci.finish(false);
        d.settle();
        let release_failed = mark_of(&format!("commit {}", &head[..7]), "1 of 2 checks failed");
        assert!(d.has(&release_failed), "{:?}", d.visible_labels());
    });
}

/// A token added in Settings, where no mark is drawn: back on the graph, the commits drawn are
/// read again (finished ones too), which also says the reads are signed now, and the failed
/// one is then read again by itself.
#[test]
fn e2e_a_token_added_in_settings_reads_the_commits_on_screen_once_back() {
    run_isolated!(
        "e2e_a_token_added_in_settings_reads_the_commits_on_screen_once_back",
        |area| {
            let (mut d, second, head) = failed_and_passed(area, false);
            d.app
                .open_settings_page(crate::settings::SettingsCategory::Integrations);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Settings);
            d.app.config.integrations.github.token = "a-token".to_string();
            d.settle();
            d.settle();
            assert_eq!(d.app.ci.asked.len(), 1, "nothing drawn in Settings");

            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Graph);
            d.run_until("the commits on screen read again", |app| {
                app.ci.asked.len() == 2
            });
            let mut asked = d.app.ci.asked[1].clone();
            asked.sort();
            let mut tips = vec![second.clone(), head.clone()];
            tips.sort();
            assert_eq!(asked, tips);
            d.app.ci.answer(&head, Ok(passed(&head)));
            d.app.ci.answer(&second, Ok(failed()));
            d.app.ci.finish(true);
            d.settle();
            assert!(
                d.app.ci.wakes_at.is_some(),
                "signed now: the failed commit is read again by itself"
            );
        }
    );
}

/// Without a token a failed commit is never read again by itself: GitHub allows 60 requests an
/// hour without one, kept for the commits not known yet.
#[test]
fn e2e_a_failed_commit_is_not_read_again_by_itself_without_a_token() {
    run_isolated!(
        "e2e_a_failed_commit_is_not_read_again_by_itself_without_a_token",
        |area| {
            let (mut d, _, _) = failed_and_passed(area, false);
            assert_eq!(d.app.ci.wakes_at, None, "no repaint asked for");
            for minutes in [5, 60, 24 * 60] {
                d.app.ci.clock_ahead = std::time::Duration::from_secs(minutes * 60);
                d.settle();
                d.settle();
                assert_eq!(d.app.ci.asked.len(), 1, "after {minutes} minutes");
            }
        }
    );
}

/// A Bitbucket Data Center clone URL (`/scm/`) whose host never answers.
const BITBUCKET_REMOTE: &str = "https://bitbucket.example.invalid/scm/ACME/widgets.git";

/// Bitbucket's commits and pull requests get their marks as the other services' do: the build
/// statuses read for the branch tips, the failed build's page opened from the mark, the pull
/// request's head marked in the sidebar, and Refresh CI Status offered.
#[test]
fn e2e_ci_status_marks_bitbucket_commits_and_pull_requests() {
    run_isolated!(
        "e2e_ci_status_marks_bitbucket_commits_and_pull_requests",
        |area| {
            let (repo, [_, second, head]) = pushed_repo_at(area, BITBUCKET_REMOTE);
            let mut d = Driver::open(&repo);
            let _ = crate::external::take_opened();
            d.run_until("a batch of CI reads", |app| !app.ci.asked.is_empty());
            assert_eq!(
                d.app.sidebar_state.forge_provider,
                ctrlgit_core::ForgeProvider::BitbucketDataCenter
            );
            let mut asked = d.app.ci.asked[0].clone();
            asked.sort();
            let mut tips = vec![second.clone(), head.clone()];
            tips.sort();
            assert_eq!(asked, tips);
            assert_eq!(
                PaletteCommand::RefreshCiStatus.unavailable(&d.app.palette_context()),
                None,
                "Bitbucket's CI status is read"
            );

            let commit_page = format!(
                "https://bitbucket.example.invalid/projects/ACME/repos/widgets/commits/{head}"
            );
            d.app.ci.answer(
                &head,
                Ok(CiStatus {
                    state: Some(CiState::Success),
                    checks: vec![check("PLAN-1-42", CiState::Success)],
                    url: Some(commit_page.clone()),
                    truncated: false,
                }),
            );
            let failed_build =
                "https://bitbucket.example.invalid/plugins/servlet/builds/app-7".to_string();
            d.app.ci.answer(
                &second,
                Ok(CiStatus {
                    state: Some(CiState::Failure),
                    checks: vec![
                        check("PLAN-1-41", CiState::Success),
                        check("app #7", CiState::Failure),
                    ],
                    url: Some(failed_build.clone()),
                    truncated: false,
                }),
            );
            d.app
                .ci
                .finish_on(true, ctrlgit_core::ForgeProvider::BitbucketDataCenter);
            d.settle();
            let head_mark = mark_of(&format!("commit {}", &head[..7]), "1 check passed");
            assert!(d.has(&head_mark), "{:?}", d.visible_labels());
            assert!(d.has(&mark_of("branch main", "1 check passed")));
            let second_mark = mark_of(&format!("commit {}", &second[..7]), "1 of 2 checks failed");
            assert!(d.has(&second_mark), "{:?}", d.visible_labels());
            d.click_label(&head_mark);
            assert_eq!(crate::external::take_opened(), [commit_page]);

            // A pull request whose head is feature's tip. The app's own read of the pull
            // requests fails on the host that never answers: where that is quick its late
            // answer would replace the list below with its error, between finding the mark and
            // clicking it.
            d.run_until("the pull requests read", |app| {
                app.sidebar_state.pull_requests_loaded
            });
            d.app.sidebar_state.pull_requests_loading = false;
            d.app.sidebar_state.pull_requests_error = None;
            d.app.sidebar_state.pull_requests_open = true;
            d.app.sidebar_state.pull_requests_filter_state = Some("all".to_string());
            d.app.sidebar_state.pull_requests = vec![ctrlgit_core::PullRequestItem {
                number: 7,
                title: "Add the feature".to_string(),
                author: "Ada L".to_string(),
                head_ref: "feature".to_string(),
                base_ref: "main".to_string(),
                state: ctrlgit_core::PullRequestState::Open,
                is_draft: false,
                url:
                    "https://bitbucket.example.invalid/projects/ACME/repos/widgets/pull-requests/7"
                        .to_string(),
                updated_at: String::new(),
                head_sha: second.clone(),
                head_repo: String::new(),
            }];
            d.settle();
            let pr_mark = mark_of("Pull Request #7", "1 of 2 checks failed");
            assert_eq!(
                d.widget_matches(&pr_mark).len(),
                1,
                "{:?}",
                d.visible_labels()
            );
            d.click_label(&pr_mark);
            assert_eq!(crate::external::take_opened(), [failed_build]);
            d.settle();
            assert_eq!(
                d.app.ci.asked.len(),
                1,
                "finished statuses are not read again right away"
            );
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// A visit to a repository opened for the first time keeps the statuses read in the others:
/// back in the first, nothing it had is read again (review 2026-11-16, W23).
#[test]
fn e2e_ci_statuses_survive_a_first_visit_to_another_repository() {
    run_isolated!(
        "e2e_ci_statuses_survive_a_first_visit_to_another_repository",
        |area| {
            let (first, second) = (area.join("first"), area.join("second"));
            fs::create_dir(&first).unwrap();
            fs::create_dir(&second).unwrap();
            let (first, first_ids) = pushed_repo_at(&first, REMOTE);
            let (second, _) =
                pushed_repo_at(&second, "https://github.example.invalid/acme/gadgets.git");
            let answer_all = |d: &mut Driver| {
                let batch = d.app.ci.asked.last().cloned().unwrap_or_default();
                for sha in batch {
                    d.app.ci.answer(&sha, Ok(passed(&sha)));
                }
                d.app.ci.finish(false);
                d.settle();
            };

            let mut d = Driver::open(&first);
            d.run_until("the first repository's reads", |app| {
                !app.ci.asked.is_empty()
            });
            answer_all(&mut d);
            let asked_in_first = d.app.ci.asked.len();

            d.app.open_repository(second.to_string_lossy().into_owned());
            d.run_until("the second repository's reads", |app| {
                app.ci.asked.len() > asked_in_first
            });
            answer_all(&mut d);
            let asked_until_back = d.app.ci.asked.len();

            d.app.open_repository(first.to_string_lossy().into_owned());
            d.run_until("the first repository again", |app| {
                app.repo_root == first.to_string_lossy() && app.repo_state.is_some()
            });
            for _ in 0..3 {
                d.settle();
            }
            let again: Vec<_> = d.app.ci.asked[asked_until_back..]
                .iter()
                .flatten()
                .filter(|sha| first_ids.contains(sha))
                .collect();
            assert!(
                again.is_empty(),
                "finished statuses of the first repository read again: {again:?}"
            );
        }
    );
}

/// Review 2026-11-18, B20: the CI statuses ask the GitHub CLI for a token when nothing else
/// answers, and an isolated test started the `gh` installed on the machine, which went on
/// writing in the test's home after the test had ended (its cleanup failed 1 time in 20, and
/// every run left a folder in the temporary directory). The isolated app looks for the CLIs
/// only in the test's own folder: a `gh` and a `glab` on PATH and in the usual installation
/// folders are not found, and not started; a stand-in in that folder is.
#[cfg(unix)]
#[test]
fn e2e_an_isolated_test_never_finds_the_installed_gh_or_glab() {
    use std::os::unix::fs::PermissionsExt;
    run_isolated!(
        "e2e_an_isolated_test_never_finds_the_installed_gh_or_glab",
        |area| {
            let started = area.join("started.txt");
            let install = |dir: &Path, name: &str| {
                fs::create_dir_all(dir).unwrap();
                let program = dir.join(name);
                fs::write(
                    &program,
                    format!(
                        "#!/bin/sh\necho \"$0\" >> '{}'\necho installed-token\n",
                        started.display()
                    ),
                )
                .unwrap();
                fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
                program
            };
            // Installed as on a developer's machine: on PATH and in `~/.local/bin`.
            let on_path = area.join("usr-bin");
            let home_bin = area.join(".local/bin");
            for name in ["gh", "glab"] {
                install(&on_path, name);
                install(&home_bin, name);
            }
            let path = format!(
                "{}:{}",
                on_path.display(),
                std::env::var("PATH").unwrap_or_default()
            );
            // SAFETY: the child test process, before any thread starts.
            unsafe {
                std::env::set_var("PATH", &path);
                for token in [
                    "GH_TOKEN",
                    "GITHUB_TOKEN",
                    "GH_ENTERPRISE_TOKEN",
                    "GITHUB_ENTERPRISE_TOKEN",
                ] {
                    std::env::remove_var(token);
                }
            }
            assert!(which::which("gh").is_ok_and(|gh| gh.starts_with(&on_path)));

            assert_eq!(ctrlgit_core::forge::find_cli_binary("gh"), None);
            assert_eq!(ctrlgit_core::forge::find_cli_binary("glab"), None);
            let info = ctrlgit_core::forge::ForgeRemoteInfo {
                provider: ctrlgit_core::forge::ForgeProvider::GitHub,
                host: "github.example.invalid".to_string(),
                project_path: "acme/widgets".to_string(),
                remote_name: "origin".to_string(),
            };
            assert_eq!(ctrlgit_core::ci_status::ci_token(&info), None);
            assert!(
                !started.exists(),
                "a CLI was started: {:?}",
                fs::read_to_string(&started)
            );

            // A test's stand-in is found where the isolated app looks.
            let stand_in = install(&cli_folder(area), "gh");
            assert_eq!(ctrlgit_core::forge::find_cli_binary("gh"), Some(stand_in));
        }
    );
}
