# Pull requests and merge requests

The pull requests of a repository's hosting service (merge requests on GitLab): the list in the sidebar and in the
dialog, turning them on or off and when they load, creating one from a branch, and checking one out. The guide
describes them in [§22](../../USER_GUIDE.md#22-pull-requests--code-review-workspace), with the account they need in
[§20](../../USER_GUIDE.md#20-cloud--forge-integrations-github-gitlab-bitbucket-azure-devops) and the drop menu in
[§19](../../USER_GUIDE.md#19-cross-branch-drag-and-drop-operations).

Secrets: the requests carry the account's token (`account.api-token`) in a header, to the repository's own server
only, through curl's standard input; nothing of this area writes a token anywhere. When the `gh`, `glab` or `az` CLI
is installed, listing and checking out go through it first, with the CLI's own sign-in.

### `pr.list` — Pull requests in the sidebar

The sidebar's **PULL REQUESTS** section (**MERGE REQUESTS** on GitLab) lists the repository's pull requests with their
state filter, drafts and CI marks, and reads them again on request.

- **Kind**: View
- **Function**: `ctrlgit_core::forge::list_pull_requests(root, provider, state_filter) -> Result<Vec<PullRequest>,
  String>` (the app always asks `"all"` and filters in memory).
- **Implemented in**: `crates/ctrlgit-ui/src/sidebar/mod.rs` (`render_sidebar`, the pull request section);
  `crates/ctrlgit-ui/src/app.rs` (`load_pull_requests_async`, `load_pull_requests_in`, `pull_requests_account_note`).
- **Entry points**: the sidebar section; its refresh arrow; the right-click menu of its header, which holds what acts
  on the whole list: **Browse All Pull Requests…**, **Refresh Pull Requests**, then **Pull Request & Cloud
  Settings…** (*Merge Requests* on GitLab; the settings entry opens Cloud & Forge Integrations with the search `pull`;
  interface review 0.33, B6); the palette, *Git: Refresh Pull Requests*.
- **Commands**: `PaletteCommand::RefreshPullRequests` (found by *refresh merge requests* too, GitLab's name).
- **Offered when**: pull requests are on and the repository has a remote on a hosting service.
- **Reads**: GitHub: `gh pr list --json
  number,title,headRefName,baseRefName,author,state,url,updatedAt,isDraft,headRefOid --limit 50 --state all` when
  `gh` is installed, else (or when it fails) the REST API with the token; GitLab: `glab mr list -F json --per-page 50
  --state all`, else REST; Bitbucket and Azure DevOps: REST only (Bitbucket up to 100).
- **Thread**: background (thread `ctrlgit-pull-requests`); an answer that arrives after the pull requests were turned
  off is ignored. Finding the service runs on the window thread from the remotes in memory, or reads `.git/config`
  when no remote names one.
- **After**: the header counts the pull requests that match the filter (no count until loaded); pills **Open**,
  **All**, **Merged**, **Closed** and **Drafts**; *Show {next} more ({visible} of {total})* adds 25; **Browse
  All...** opens the dialog (`pr.checkout`). States: *Not loaded yet* with **Load Pull Requests**, *Loading...*,
  *(No pull requests)*, *(No {state} pull requests)* with *Show all ({total})*, an error with **Retry**. A row: click
  shows it in the dialog, double-click checks it out; its menu acts on that pull request only: **Check Out Pull Request
  #<n>**, **Open in Browser**, **Copy Pull Request URL**, **Copy Branch Name (<branch>)**, **Copy Title** (the list's
  actions moved to the header). What leaves the computer: the repository's path on
  the service and the token, to that service (or to the CLI, which uses its own sign-in).
- **Refuses**: the palette: "Open a repository first", "This repository has no remote", "Pull requests are off: turn
  them on in Settings → Cloud & Forge Integrations". An error names the CLI only when signing in to it would help:
  *Run 'gh auth login' in a terminal, then Retry.* Bitbucket without an account: *No Bitbucket account in Settings:
  only a public repository's pull requests are listed. Add one, then refresh.*; Data Center: *No account for {host}
  in Settings: Bitbucket Data Center lists pull requests to signed-in users. Add one, then refresh.*
- **Settings**: `ctrlgit.forge.pullRequests`, `ctrlgit.integrations.pr_state_filter` (default `open`),
  `ctrlgit.integrations.pr_sidebar_limit` (25; 0 = **All (No limit)**), `ctrlgit.integrations.pr_include_drafts`
  (default on).
- **Uses**: `pr.toggle`, `pr.auto-load`, `account.api-token`, `ci.marks`, `forge.service-of-remote`.
- **Tested by**: `crates/ctrlgit-ui/src/modals/command_palette.rs::pr_create__the_palette_finds_it_by_gitlabs_name`
  (found by GitLab's name), `crates/ctrlgit-core/src/forge.rs::github_pull_requests_are_read_with_the_token_and_without_it_if_refused`,
  `forge.rs::a_pull_request_list_error_names_the_cli_only_when_signing_in_to_it_would_help`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_forge_pull_requests_listing_and_checkout`,
  `remotes.rs::e2e_bitbucket_pull_requests_come_from_the_server_of_an_account`,
  `remotes.rs::e2e_the_pull_requests_header_refreshes_with_an_arrow_and_creates_with_a_plus`,
  `remotes.rs::e2e_pull_requests_turned_off_mid_read_ignore_the_late_answer`.
- **Differs**: the `gh pr list` and `glab mr list` reads run through `Command::new`, not `git/exec.rs`, so they never
  appear in the Git Console, against product.md's "shows the command it runs in the Git Console"
  (`crates/ctrlgit-core/src/forge.rs:2161`, `forge.rs:2223`).

Acceptance:

- [ ] A GitHub repository without `gh` reads `GET repos/<owner>/<repo>/pulls` with the account's token, and without
      it when the token is refused.
- [ ] The header shows **PULL REQUESTS** with the count of the open ones; GitLab shows **MERGE REQUESTS**.
- [ ] With the filter on **Open**, a merged one is hidden and *Show all ({total})* shows it.
- [ ] **Refresh Pull Requests** with pull requests off is dimmed with "Pull requests are off: turn them on in
      Settings → Cloud & Forge Integrations".
- [ ] A Bitbucket Cloud repository without an account lists public pull requests and shows the note.
- [ ] Right-clicking the **PULL REQUESTS** header offers *Browse All Pull Requests…*, *Refresh Pull Requests* and
      *Pull Request & Cloud Settings…*; a row's menu has none of them.

### `pr.toggle` — Turn pull requests on or off

Turns every pull request request off (or on again), for users whose service should not be called.

- **Kind**: Operation
- **Function**: `CtrlGitApp::set_pull_requests_enabled(on) -> Option<String>`, `forget_pull_requests`.
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs`; `crates/ctrlgit-ui/src/app/actions.rs` (the palette);
  `crates/ctrlgit-ui/src/settings/integrations.rs` (card **Pull Requests, Merge Requests & CI**, **Pull requests and
  merge requests**).
- **Entry points**: the Settings toggle; the palette, *View: Toggle Pull Requests* (shows On/Off).
- **Commands**: `PaletteCommand::TogglePullRequests` (found by *toggle merge requests* too, GitLab's name).
- **Offered when**: always (no repository needed).
- **Thread**: window (saves `config.json`).
- **Danger**: None. Turning off closes the **Create Pull Request** window, whose text is kept.
- **Undo**: toggle again.
- **After**: *Pull requests turned on*, or *Pull requests turned off: no request is sent for them* followed by what
  closing the window did. Off: the list is forgotten, the dialog and the Create Pull Request window close, a read
  still running is ignored, and nothing is sent.
- **Settings**: `ctrlgit.forge.pullRequests` (default on).
- **Uses**: `pr.list`, `pr.create`.
- **Tested by**: `crates/ctrlgit-ui/src/modals/command_palette.rs::pr_create__the_palette_finds_it_by_gitlabs_name`
  (found by GitLab's name), `remotes.rs::e2e_pull_requests_off_send_nothing_and_load_only_when_asked`,
  `remotes.rs::e2e_pull_requests_turned_off_mid_read_ignore_the_late_answer`,
  `crates/ctrlgit-ui/src/app/e2e_tests/pull_request_window.rs::e2e_create_pull_request_window_closes_when_pull_requests_are_turned_off`.

Acceptance:

- [ ] Off, opening a repository sends no pull request request and the section is hidden.
- [ ] Off, the Create Pull Request window closes and the status message says so.
- [ ] A read still running when turned off does not fill the list.
- [ ] The palette shows the toggle On or Off.

### `pr.auto-load` — Load pull requests automatically

Chooses whether the pull requests are read when a repository opens or refreshes, or only when the user asks.

- **Kind**: Operation
- **Function**: `CtrlGitApp::auto_load_pull_requests()`.
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs`, `crates/ctrlgit-ui/src/app/actions.rs`,
  `crates/ctrlgit-ui/src/settings/integrations.rs` (**Load the list automatically**).
- **Entry points**: the Settings toggle; the palette, *View: Toggle Automatic Loading of Pull Requests* (On/Off).
- **Commands**: `PaletteCommand::TogglePullRequestsAutoLoad`.
- **Offered when**: pull requests are on.
- **Thread**: window (saves `config.json`); turning it on starts a read in the background.
- **Danger**: None.
- **Undo**: toggle again.
- **After**: *Pull requests are read when a repository opens or refreshes*, or *Pull requests are read only when you
  refresh their section*; off, the section says *Not loaded yet* until **Load Pull Requests**.
- **Refuses**: "Pull requests are off: turn them on in Settings → Cloud & Forge Integrations".
- **Settings**: `ctrlgit.forge.pullRequestsAutoLoad` (default on).
- **Uses**: `pr.list`.
- **Tested by**: `remotes.rs::e2e_pull_requests_off_send_nothing_and_load_only_when_asked`.

Acceptance:

- [ ] Off, opening a repository sends no pull request request and the section shows **Load Pull Requests**.
- [ ] **Load Pull Requests** then reads them once.
- [ ] Turning it on reads the list of the repository open.

### `pr.create` — Create a pull request

Proposes the current branch (or a dragged one) into another on the service, with a title and description written from
its commits and the repository's template, publishing the branch first when needed.

- **Kind**: Operation
- **Function**: `ctrlgit_core::forge::create_pr::create_pull_request(access, info, request) -> Result<CreatedPullRequest,
  CreatePullRequestError>` (REST only: GitHub `POST repos/{project}/pulls`, GitLab `POST
  projects/{source}/merge_requests`, Azure DevOps `POST .../_apis/git/repositories/{repo}/pullrequests?api-version=6.0`,
  Bitbucket Cloud `POST repositories/{workspace}/{repo}/pullrequests`, Data Center `POST
  projects/{KEY}/repos/{repo}/pull-requests`); `PullRequestAccess::for_remote`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/create_pull_request.rs` (`open_create_pull_request(head, base)`,
  `create_pull_request_now`, `send_pull_request_request`); `crates/ctrlgit-ui/src/modals/create_pull_request.rs` (the
  window, `blocker()`).
- **Entry points**: a branch's right-click menu, **Create Pull Request…**; the drop menu of a branch dragged on
  another, **Create Pull Request ('{head}' → '{base}')…**; the **+** of the sidebar section; the palette, *Git: Create
  Pull Request…*.
- **Commands**: `PaletteCommand::CreatePullRequest` (found by *create merge request* and *new merge request* too,
  GitLab's name, and by *new pull request*).
- **Offered when**: pull requests are on, `HEAD` is on a branch, and a remote is on a hosting service; the **+** is
  disabled with *{Create X}: the repository has no commit yet* or *…: HEAD is not on a branch; check out a branch
  first*.
- **Asks**: the window: the target branch (bases sorted: `upstream`, the head's remote, `origin`, then `main` or
  `master`, then `develop` or `dev`), title, description (from `pr.proposal`), draft; **Publish and Create** when the
  branch has no upstream or is ahead, else **Create {item}**; **Cancel (Esc)**. Text typed is kept when the window
  closes.
- **Reads**: the account and the token on a thread (`PullRequestAccess::for_remote`); the commits and the template
  (`pr.proposal`).
- **Plan**: with **Publish and Create**: `git push [--set-upstream] <remote> refs/heads/<local>:refs/heads/<branch>`
  (a branch tracking the main line is published under its own name), then the REST request.
- **Thread**: background: the push through the job runner; the request on thread `ctrlgit-create-pull-request`, which
  can be cancelled.
- **Danger**: None: the window is the confirmation; the pull request is visible to the service's users once created.
- **Undo**: none in CtrlGit: a created pull request is closed on the service (**Open in Browser**).
- **After**: *Created {item} #n* (*Created draft …*), or *A {} for these branches was already open: #n*, with **Open
  in Browser**; the list is read again. What leaves the computer: the branch (pushed by git), the title, description,
  branches and draft flag, with the token, to the repository's service only.
- **Refuses**: the palette: "Pull requests are off: turn them on in Settings → Cloud & Forge Integrations", "HEAD is
  not on a branch", "No GitHub, GitLab, Bitbucket or Azure DevOps remote". The window, before sending: "No branch of a
  GitHub, GitLab, Bitbucket or Azure DevOps remote to propose it into: fetch, or add the remote.", "Choose the branch
  it goes into", "Azure DevOps: CtrlGit does not create pull requests from a fork yet. Use Open on Web.", "'{}' and
  '{}/{}' have diverged ({ahead} ahead, {behind} behind): pull, then publish it.", "No remote to publish the branch
  to: add one, or set remote.pushDefault.", "A {item} can't go into its own branch: choose another one.", "'{}' has
  no commits that '{}' lacks: there is nothing to propose.", "Write a title for the {item}", "Azure DevOps takes a
  description of at most 4000 characters; this one has {length}."; without an account or permission, **Add
  Account…**. After a push: "The push was cancelled: nothing was created", "The server refused the push of '{}': it
  has commits this branch lacks. Pull them, then try again.", "Another Git operation is running in this repository:
  wait for it, then try again".
- **Settings**: `ctrlgit.forge.pullRequests`, `ctrlgit.integrations`.
- **Uses**: `pr.proposal`, `sync.push`, `account.api-token`, `account.connect`.
- **Tested by**: `pull_request_window.rs::e2e_a_pull_request_is_proposed_from_the_commits_and_the_template_and_created_on_the_server`,
  `pull_request_window.rs::e2e_publish_and_create_pushes_the_branch_first_and_a_request_can_be_cancelled`,
  `pull_request_window.rs::e2e_what_stops_a_merge_request_is_said_when_the_window_opens`,
  `pull_request_window.rs::e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name`,
  `crates/ctrlgit-core/src/forge/create_pr_tests.rs::github_says_which_branch_is_missing_and_what_the_token_lacks`,
  `create_pr_tests.rs::nothing_is_sent_without_a_token_or_with_the_same_branch_on_both_sides`,
  `crates/ctrlgit-ui/src/modals/command_palette.rs::pr_create__the_palette_finds_it_by_gitlabs_name`.

Acceptance:

- [ ] **Create Pull Request** on a published branch sends one `POST repos/o/r/pulls` with the title, body, `head` and
      `base`, and says *Created pull request #n*.
- [ ] **Publish and Create** runs `git push --set-upstream origin refs/heads/f:refs/heads/f` before the request.
- [ ] Without a token nothing is sent and the window offers **Add Account…**.
- [ ] A GitLab token without `api` is said before sending.
- [ ] A pull request already open for the same branches is returned as *already open*, not an error.
- [ ] The palette's command on a detached `HEAD` is dimmed with "HEAD is not on a branch".
- [ ] Typing *create merge request* in the palette puts *Create Pull Request…* first; *check out merge request*,
      *refresh merge requests* and *toggle merge requests* find the other pull request commands.

### `pr.proposal` — Title and description of a new pull request

Writes the title and description a new pull request starts with, from the branch's commits and the service's
template.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::forge::proposal` (at most 1000 commits read, `PROPOSAL_MAX_COMMITS`; 100 subjects
  listed, `LISTED_SUBJECTS`; a template of at most 64 KB, `TEMPLATE_MAX_BYTES`).
- **Implemented in**: `crates/ctrlgit-core/src/forge/proposal.rs`; read on a thread for the Create Pull Request
  window.
- Rules of its result:
  - One commit: its subject is the title and its body the description.
  - Several commits: the branch name is the title, the subjects are listed oldest first.
  - GitLab fills in its variables in the default template; Azure DevOps takes the target branch's template, then the
    default, in its order; Bitbucket Cloud reads the source branch's template; Data Center has none.
  - A template replaces a template, and a description the user wrote is kept.
  - The branch must be published when it has no upstream or is ahead.
  - The subjects and bodies are git's text (`--encoding=UTF-8`): a commit in ISO-8859-1 read in process is decoded as
    `git log` decodes it, one in another encoding sends the range to git.
- **Uses**: `pr.create`.
- **Tested by**: `crates/ctrlgit-core/tests/pull_request_proposal.rs::one_commit_proposes_its_subject_and_body`,
  `pull_request_proposal.rs::several_commits_propose_the_branch_name_and_their_subjects_oldest_first`,
  `pull_request_proposal.rs::gitlab_fills_in_its_variables_in_the_default_template`,
  `pull_request_proposal.rs::azure_devops_takes_the_target_branchs_template_then_the_default_in_its_order`,
  `pull_request_proposal.rs::bitbucket_cloud_reads_the_source_branchs_template_and_data_center_none`,
  `pull_request_proposal.rs::a_branch_must_be_published_when_it_has_no_upstream_or_is_ahead`,
  `crates/ctrlgit-core/tests/inproc_vs_cli.rs::pr_proposal__a_latin1_commit_gives_the_title_and_body_git_gives`.

Acceptance:

- [ ] A branch with one commit `Fix login` proposes the title `Fix login` and that commit's body.
- [ ] A commit with `encoding ISO-8859-1` gives the title and body `git log` gives (*Cafè crème …*).
- [ ] A branch `feature/x` with three commits proposes `feature/x` and the three subjects oldest first.
- [ ] A GitHub `.github/pull_request_template.md` fills the description.

### `pr.checkout` — Check out a pull request

Checks out a pull request's branch locally, from the sidebar or from the dialog that browses every pull request.

- **Kind**: Operation
- **Function**: `ctrlgit_core::forge::checkout_pull_request(root, provider, number, head, head_repo) -> Result<String,
  String>`, `checkout_pull_request_with_git`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs` (`SidebarAction::CheckoutPullRequest`,
  `pull_request_checkout_run`, queued by `queue_asking_git_autostash`); `crates/ctrlgit-ui/src/app.rs`
  (`open_pull_requests_modal`); `crates/ctrlgit-ui/src/app/prompt_modal.rs` (`PromptModal::PullRequests`).
- **Entry points**: a row's double-click or menu **Check Out Pull Request #<n>** in the sidebar; **Checkout** in the
  dialog; the palette, *Git: Browse & Check Out Pull Requests…*, which opens the dialog (search *Search by {sign}number,
  title, author, branch...*, states **OPEN**, **MERGED**, **CLOSED**, **ALL**, **Refresh**, and **Web**, **Copy**,
  **Checkout** on each).
- **Commands**: `PaletteCommand::CheckoutPullRequest` (found by *check out merge request* too, GitLab's name).
- **Offered when**: pull requests are on and the repository has a remote.
- **Asks**: with uncommitted changes, the autostash question of `branch.checkout`.
- **Plan**: first the CLI when installed: `gh pr checkout <n>`, `glab mr checkout <n>`, `az repos pr checkout --id
  <n>` (with `core.fsmonitor=false`, `GIT_TERMINAL_PROMPT=0`); else git: GitHub `git fetch <remote>
  refs/pull/<n>/head:refs/heads/pr-<n>` then `git checkout pr-<n>`; GitLab `refs/merge-requests/<n>/head` →
  `mr-<n>`; Bitbucket Data Center `refs/pull-requests/<n>/from` → `pr-<n>`; Azure DevOps and Bitbucket Cloud `git
  fetch <remote> +refs/heads/<b>:refs/remotes/<remote>/<b>` then a checkout of the tracking branch; a Bitbucket fork
  is fetched from its own URL into `pr-<n>`. Already on that branch: `git fetch` then `git merge --ff-only
  FETCH_HEAD`. Before the CLI, only when a submodule's folder holds a repository (the index and those folders, in
  process): the CLI is asked for the commit (`gh pr view <n> --json …`, `glab mr view <n> -F json`, `az repos pr show
  --id <n>`), `git fetch --no-tags` of the pull request from its repository when the commit is not here, `git ls-remote`
  of its branch once it is closed, and always for `az` (they check out the branch), and the check of `branch.checkout` against the
  commit and against the local branch of that name, which the CLI checks out first. Where the commit is not told or
  cannot be fetched, git does the checkout instead of the CLI, and looks once it has fetched; refused when git would take
  the number from another repository. The submodules are fetched after, as `sync.fetch` says. With a
  nested repository that runs commands of its own (`repo.trust`), git and not the CLI: what the CLI runs cannot be looked
  at first.
- **Thread**: background (*Checking out PR #n*, *MR !n* on GitLab), through the job runner.
- **Danger**: None: uncommitted changes go through the autostash question. A repository where the pull request has a
  file refuses it, as `branch.checkout`, before the CLI runs. A commit pushed to the pull request between that look and
  the CLI's own fetch, a second or two later, is not seen.
- **Undo**: `undo.undo` takes the checkout back; the `pr-<n>` branch stays.
- **After**: *Checked out PR #n: {message}*. What leaves the computer: a fetch from the remote, by git or the CLI.
- **Refuses**: while an operation is stopped, before the CLI or git runs, as `branch.checkout`; the palette: "Open a
  repository first", "This repository has no remote", "Pull requests are off: turn them on in Settings → Cloud & Forge
  Integrations"; the dialog without a service: *No GitHub, GitLab, Bitbucket or Azure DevOps remote detected for this
  repository.*; the handler: "'{local_branch}' already exists with commits the pull request does not have; rename or
  delete it first.", "The pull request's branch '{branch}' is no longer on '{remote}' (…)", "The pull request's source
  branch is not known: refresh the pull requests and try again"; a repository in the way, *'lib/' is a Git repository
  where 'Pull Request #7' has a file: git would delete it with its uncommitted work …* (the words of
  `branch.checkout`; *'pr-7' was not updated: …* on that branch, with git alone, which leaves a `pr-<n>` it fetched);
  in a sparse checkout, an untracked file the pull request has, with git alone, as `branch.checkout` and
  `branch.track-remote`; with a submodule checked out, a pull request of a repository no remote is and git cannot
  fetch from, *Nothing was checked out: Pull Request #7 is of '<address>', which no remote here is, …*; a failure is
  *Failed to checkout PR #n* and *Nothing was checked out*.
- **Uses**: `pr.list`, `branch.checkout`, `undo.undo`.
- **Tested by**: `crates/ctrlgit-ui/src/modals/command_palette.rs::pr_create__the_palette_finds_it_by_gitlabs_name`
  (found by GitLab's name), `remotes.rs::e2e_forge_pull_requests_listing_and_checkout`,
  `pull_request_window.rs::e2e_a_merge_request_clicked_in_the_sidebar_is_shown_and_found_by_its_number`,
  `crates/ctrlgit-core/tests/forge_cli_environment.rs::the_pull_request_checkout_of_a_cli_runs_git_without_the_file_system_monitor`,
  `pull_request_over_a_gitlink.rs::pr_checkout__refuses_before_the_cli_runs_where_a_repository_is_in_the_way`,
  `pull_request_over_a_gitlink.rs::pr_checkout__refuses_to_bring_the_branch_checked_out_over_a_repository`,
  `pull_request_over_a_gitlink.rs::pr_checkout__looks_at_the_local_branch_the_cli_checks_out_first`,
  `pull_request_over_a_gitlink.rs::pr_checkout__does_not_look_at_a_local_branch_the_cli_leaves`,
  `pull_request_over_a_gitlink.rs::pr_checkout__looks_at_the_tip_of_the_branch_that_moved_on`,
  `pull_request_over_a_gitlink.rs::pr_checkout__looks_at_the_commit_the_cli_says_wherever_it_is`,
  `pull_request_over_a_gitlink.rs::pr_checkout__does_not_run_the_cli_where_a_submodule_moves_to_a_commit_not_here`,
  `pull_request_over_a_gitlink.rs::pr_checkout__does_not_run_the_cli_on_a_commit_it_cannot_look_at`,
  `pull_request_over_a_gitlink.rs::pr_checkout__runs_the_cli_where_nothing_is_in_the_way`,
  `crates/ctrlgit-core/tests/sparse_keeps_untracked.rs::pr_checkout__in_a_sparse_checkout_does_not_update_the_branch_over_an_untracked_file`,
  `sparse_keeps_untracked.rs::pr_checkout__in_a_sparse_checkout_a_branch_ahead_of_the_pull_request_is_not_refused`,
  `forge.rs::a_number_is_written_and_found_as_the_service_writes_it`.
- **Differs**: `gh pr checkout`, `glab mr checkout` and `az repos pr checkout` run through `Command::new`, outside
  `git/exec.rs`: neither they nor the git commands they run appear in the Git Console
  (`crates/ctrlgit-core/src/forge.rs:2325`), against product.md's "shows the command it runs in the Git Console". In a
  sparse checkout the CLI's git writes over an untracked file the pull request has (`branch.checkout` refuses it): it
  is not looked at before the CLI runs.

Acceptance:

- [ ] Without `gh`, checking out GitHub PR 7 runs `git fetch origin refs/pull/7/head:refs/heads/pr-7` and `git
      checkout pr-7`.
- [ ] A GitLab merge request 3 is checked out as `mr-3` and the status says *Checked out MR !3*.
- [ ] Already on `pr-7`, it runs `git fetch` and `git merge --ff-only FETCH_HEAD`.
- [ ] A local `pr-7` with commits the pull request lacks is refused with "'pr-7' already exists with commits the pull
      request does not have; rename or delete it first."
- [ ] Typing `!3` in the dialog's search finds merge request 3.
- [ ] Undo after the checkout returns to the previous branch.
- [ ] With the submodule `lib` checked out and a file `lib` in pull request 7, neither `gh`, `glab` nor `az` checks
      anything out, the status names `lib/`, and the work in it stays.
