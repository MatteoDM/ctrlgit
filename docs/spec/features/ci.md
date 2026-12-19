# CI status

Whether the checks of a commit or a pull request passed, as the hosting service reports it: read in the background
for what is on screen, drawn as a mark beside branch tips, pushed branches and pull requests, read again on request,
and turned off by a setting. The guide describes it in
[§20](../../USER_GUIDE.md#20-cloud--forge-integrations-github-gitlab-bitbucket-azure-devops) and
[§22](../../USER_GUIDE.md#22-pull-requests--code-review-workspace).

Secrets: a request carries the account's token (`account.api-token`) or, on GitHub without one, the token of the `gh`
CLI (`gh auth token --hostname <host>`, read without the environment's tokens, kept in memory for the session and
forgotten by **Refresh CI Status**). The token goes in a header, through curl's standard input, to the repository's
own server only. Nothing of this area writes a token to a file or logs it.

### `ci.status` — Read the CI status of commits

Asks the hosting service whether the checks of the commits on screen passed, failed, are running or were skipped,
within the service's limits.

- **Kind**: Read
- **Function**: `ctrlgit_core::ci_status::read_ci_status(info, sha, token, cancel) -> Result<CiStatus, CiError>`,
  `ci_token(info)`, `read_again_after(state, tries)`, `unauthenticated_reads_per_hour(provider)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/ci_status.rs` (`ci_status_logic`, `ci_due`, `start_ci_batch`:
  batches of 8, one second apart, on thread `ctrlgit-ci-status`).
- **Entry points**: none of its own: it follows the commits `ci.marks` draws.
- **Offered when**: CI status is on and the repository has a remote on a hosting service.
- **Reads**: GitHub `commits/{sha}/check-runs?per_page=100` and the commit statuses; GitLab the pipelines of the
  commit (the latest of each ref); Azure DevOps the commit statuses; Bitbucket the commit statuses. At most 100 checks
  (`CHECK_LIMIT`).
- **Thread**: background; the cache holds 2 MB at most (`CI_CACHE_BYTES`) and drops the oldest.
- **After**: each commit is *Passed*, *Failed*, *Running* or *Skipped*. Read again: running every 15 s, growing up to 5
  minutes; no checks yet every 60 s up to 30 minutes; failed every 5 minutes up to an hour, only with a token; passed
  never unless asked. A commit seen running and then finished is read once more 3 minutes later (`SETTLE_PAUSE`); the
  commit of a tag just pushed is read again after 60 s (`PUSHED_PAUSE`). What leaves the computer: the commit id and the
  repository's path on the service, with the token if there is one, to that server
  only; a check's page opens only on the repository's server.
- **Refuses**: without a token, GitHub is read at most 25 times an hour and Bitbucket 50. A rate limit stops every
  request for 15 minutes or until the user asks again: *{service} allows no more requests for now (rate limit): CI
  status pauses for a while.{hint}*. A private repository without an account pauses 30 minutes: *This {service}
  repository is private or needs a sign-in: add an account for {host} in Settings → Cloud & Forge Integrations to see
  its CI status.*
- **Settings**: `ctrlgit.forge.ciStatus`, `ctrlgit.integrations`.
- **Uses**: `account.api-token`, `forge.service-of-remote`.
- **Tested by**: `crates/ctrlgit-core/src/ci_status/tests.rs::github_joins_the_check_runs_and_the_statuses_and_opens_the_failed_run`,
  `ci_status/tests.rs::only_a_commit_id_goes_into_a_request`,
  `ci_status/tests.rs::a_page_is_opened_only_on_the_repositorys_server`,
  `ci_status/tests.rs::a_passed_status_is_not_read_again_by_itself_and_a_pending_one_after_a_growing_pause`,
  `ci_status/tests.rs::without_a_token_the_reads_keep_within_the_hours_budget`,
  `ci_status/tests.rs::the_cache_keeps_within_its_bound_dropping_the_oldest`.

Acceptance:

- [ ] A GitHub commit with one failed check run and one successful status is *Failed*, and its mark opens the failed
      run.
- [ ] A request carries only the commit id of the repository, nothing else of it.
- [ ] Without a token, no more than 25 GitHub reads go out in an hour.
- [ ] A rate limit stops every request until it passes or the user refreshes, and says so once.
- [ ] A failed commit is not read again by itself without a token.
- [ ] A passed commit is not read again unless the user refreshes.

### `ci.marks` — CI marks

A small mark beside a branch tip in the graph, a branch in the sidebar and a pull request, coloured by the state of its
checks, that opens the checks in the browser.

- **Kind**: View
- **Function**: `crate::ci_marks::mark(ui, rect, id, status, what)`, `tooltip(status)`, `state_color(state)`.
- **Implemented in**: `crates/ctrlgit-ui/src/ci_marks.rs` (at most 64 marks drawn are followed, `MAX_DRAWN`); drawn
  by `crates/ctrlgit-ui/src/graph/canvas.rs`, `crates/ctrlgit-ui/src/sidebar/mod.rs` (branches and pull requests) and
  the pull request dialog (`app/prompt_modal.rs`).
- **Entry points**: the branch tips of the graph, the pushed branches of the sidebar, the pull request rows and the
  dialog.
- **Offered when**: CI status is on and a status is known.
- **Thread**: window; it only reads the cache, the reads are `ci.status`'s.
- **After**: the tooltip says *CI: {summary}* and *Click to open the checks in the browser*; the accessible name is
  *CI status of {what}: {summary}*. A click opens the check's page on the repository's server.
- **Settings**: `ctrlgit.forge.ciStatus`.
- **Uses**: `ci.status`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/ci.rs::e2e_ci_status_marks_the_branch_tips_the_pushed_branches_and_the_pull_requests`,
  `ci.rs::e2e_ci_status_marks_bitbucket_commits_and_pull_requests`,
  `ci.rs::e2e_ci_statuses_survive_a_first_visit_to_another_repository`.

Acceptance:

- [ ] A branch tip whose commit passed has a mark whose accessible name is *CI status of {branch}: …*.
- [ ] A pull request row has the mark of its head commit.
- [ ] Clicking a failed mark opens the failed run's page.
- [ ] Only the commits drawn are read; at most 64 are followed.

### `ci.refresh` — Refresh the CI status

Reads again the status of the finished commits on screen, and lifts a rate-limit pause the user wants to try past.

- **Kind**: Operation
- **Function**: `CtrlGitApp::refresh_ci_status()`, `ctrlgit_core::ci_status::forget_cli_tokens()`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/ci_status.rs`; `crates/ctrlgit-ui/src/app/actions.rs` (the palette).
- **Entry points**: the palette, *Git: Refresh CI Status*.
- **Commands**: `PaletteCommand::RefreshCiStatus`.
- **Offered when**: a repository with a remote on a hosting service, CI status on.
- **Thread**: window to start; the reads are `ci.status`'s, in the background.
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: *Reading the CI status again…*; the finished commits in view, and only those, are read again; the `gh`
  token is read again. A tag pushed reads its commit again by itself; a token added in Settings reads the commits on
  screen again once back.
- **Refuses**: "Open a repository first", "This repository has no remote", "No GitHub, GitLab, Bitbucket or Azure
  DevOps remote", "CI status is off: turn it on in Settings → Cloud & Forge Integrations".
- **Uses**: `ci.status`.
- **Tested by**: `ci.rs::e2e_refresh_ci_status_reads_again_the_finished_commits_on_screen`,
  `ci.rs::e2e_a_tag_pushed_reads_its_commit_again`,
  `ci.rs::e2e_a_token_added_in_settings_reads_the_commits_on_screen_once_back`,
  `ci.rs::e2e_a_failed_commit_is_read_again_by_itself_with_a_token`,
  `crates/ctrlgit-core/src/ci_status/tests.rs::asked_again_the_finished_commits_in_view_are_read_again_and_only_those`,
  `ci_status/tests.rs::a_rate_limit_stops_every_request_until_it_passes_or_the_user_asks_again`.

Acceptance:

- [ ] **Refresh CI Status** says *Reading the CI status again…* and reads again the passed commits on screen, not the
      others.
- [ ] With CI status off the palette lists it dimmed with "CI status is off: turn it on in Settings → Cloud & Forge
      Integrations".
- [ ] After a rate limit, refreshing sends requests again.

### `ci.toggle` — Show or hide the CI status

Turns the CI status off (no request is sent) or on again.

- **Kind**: Operation
- **Function**: `CtrlGitApp::toggle_ci_status()`, `ci_status_enabled()`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/ci_status.rs`; `crates/ctrlgit-ui/src/settings/integrations.rs`
  (**CI Status** in the card **Pull Requests, Merge Requests & CI**).
- **Entry points**: the Settings toggle; the palette, *View: Toggle CI Status of Commits and Pull Requests* (shows
  On/Off).
- **Commands**: `PaletteCommand::ToggleCiStatus` (found by *ci status merge requests* too, GitLab's name).
- **Offered when**: always (no repository needed).
- **Thread**: window (saves `config.json`).
- **Danger**: None.
- **Undo**: toggle again.
- **After**: *CI status shown* or *CI status hidden*; off, the marks disappear, the cache is cleared and no request is
  sent.
- **Settings**: `ctrlgit.forge.ciStatus` (default on).
- **Uses**: `ci.status`, `ci.marks`.
- **Tested by**: `ci.rs::e2e_ci_status_says_what_is_missing_and_follows_its_setting_and_the_palette`.

Acceptance:

- [ ] The palette's toggle off says *CI status hidden* and the marks disappear.
- [ ] Off, no CI request is sent.
- [ ] On again, the commits on screen are read.
