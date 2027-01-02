# Fetch, pull and push

Bringing the remotes' commits in (fetch, the background fetch, pull and pull from a branch) and sending commits out
(push, push to another branch, the refused push and its dialogs, force push with lease, submodules pushed first), and
**Cancel**, which stops what runs in the repository. The guide describes them in [§1 Workbench
Overview](../../USER_GUIDE.md#1-workbench-overview) (*Fetch*, *Push*, *Pull From*, *Running and Cancel*) and [§7 Safe
Force Push with Lease](../../USER_GUIDE.md#7-safe-force-push-with-lease). A credential, a key's passphrase or a new
host asked during any of them is `account.credential-prompt`, `ssh.passphrase-prompt` and `ssh.known-host-prompt`.

### `sync.fetch` — Fetch all remotes

Brings every remote's branches and tags up to date without touching the local branches.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::fetch(root, prune) -> AppResult<NotEntered>`
- **Implemented in**: `CtrlGitApp::run_toolbar_fetch(ToolbarFetchMode::FetchAll)` (`crates/ctrlgit-ui/src/app.rs`).
- **Entry points**: the action bar's **Fetch** (when its arrow is set to *Fetch All*); *Repository → Fetch All
  Remotes*; the palette.
- **Commands**: `PaletteCommand::Fetch` (*Git: Fetch All Remotes*).
- **Plan**: `git fetch --all [--prune]` (`--prune` while `ctrlgit.fetch.autoPrune` is on, and only for what is under
  `refs/remotes/`: a remote whose `remote.<name>.fetch` also writes tags, notes or branches of this repository is left to
  git's own settings, and asked first which branches are gone, `git remote prune --dry-run <name>` with git's prompts off, of
  which only those its own settings write under `refs/remotes/` are deleted, `git update-ref --stdin` (`ops::prune`: one process
  more, two with something to delete, for such a remote alone, or for each remote of a trusted repository where a submodule keeps
  git from pruning; a branch left there also stops the fetch once the remote has `a/b` where `a` was. One that needs an answer or
  can't be reached keeps its branches, and *Prune Stale Branches* takes them); the
  others then get `-c remote.<name>.prune=true` in its place; with `fetch.pruneTags`,
  `-c remote.<name>.pruneTags=false`, but where git's own settings prune), then `git ls-remote --tags
  <remote>` for each remote, for `tag.remote-tags`: also when the fetch failed for one remote (*could not fetch
  <remote>*, or *could not fetch '<remote>' (exit code: <n>)* with `fetch.parallel`: the others' lists are read, that one keeps its last list and is not asked again); none when the fetch
  failed without naming a remote (the only one could not be reached), or was cancelled. Then **the submodules** whose
  commits the new commits change, as git's own fetch does (`fetch.recurseSubmodules`, `submodule.recurse`,
  `submodule.<name>.fetchRecurseSubmodules`, `submodule.<name>.active`, `submodule.fetchJobs`; one not checked out in
  its clone, a commit on no branch by its id, those inside a submodule too): git fetches the repository alone (`-c
  fetch.recurseSubmodules=false`, given to every fetch of CtrlGit and not shown in the Git Console), then CtrlGit runs
  `git fetch [--prune]` in each of them, as its own remotes allow, unless `repo.trust` found that it runs commands (`ops::submodule_fetch`). In a repository
  the user trusts, git does it all by itself, with no `--prune` where a submodule's fetch writes more than remote
  branches: the stale branches of the submodules then stay, those of the repository go first, as above.
- **Thread**: background, as a git action (*Fetch all remotes*); cancellable (`sync.cancel`).
- **Danger**: None: only remote branches and tags move; with prune, the remote branches the remote no longer has go, and
  nothing that is only here (`ops::prune`).
- **Undo**: nothing to undo.
- **After**: *Fetch all remotes completed*; the ahead/behind counts and the remote tags are read again
  (not those of a remote with `skipFetchAll`, which git skips too). A submodule whose folder was a repository with commands
  of its own already is left out, and said: *Fetch all remotes completed. The submodule '<path>' has settings or hooks of its own
  that run commands: it was not fetched (open it and trust it first)*; the same after every action that fetches
  (`sync.pull`, `sync.pull-from`, `remote.fetch`, `large-repo.fetch-full-history`, `tag.restore`, `pr.checkout`). Failure *Fetch
  all remotes failed: <message>*.
- **Refuses**: palette: "Open a repository first", "This repository has no remote". Handler: "A Git operation is
  already running".
- **Settings**: `ctrlgit.fetch.autoPrune`.
- **Uses**: `branch.tracking-status`, `tag.remote-tags`, `account.credential-prompt`, `ssh.passphrase-prompt`,
  `ssh.known-host-prompt`.
- **Tested by**: `crates/ctrlgit-core/tests/fetch_keeps_what_is_only_here.rs::sync_fetch__sync_pull__a_branch_in_the_place_of_one_deleted_stops_nothing`,
  `fetch_keeps_what_is_only_here.rs::sync_fetch__only_a_remote_that_fetches_more_is_asked_first`,
  `fetch_keeps_what_is_only_here.rs::sync_background_fetch__sync_fetch__sync_pull__forget_a_branch_the_remote_deleted`,
  `crates/ctrlgit-core/tests/test_push_ops.rs::auto_prune_removes_the_remote_branches_deleted_on_the_remote_and_only_when_asked`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::branch_tag_remote_and_pull_workflows_use_local_remotes`,
  `crates/ctrlgit-core/tests/refresh_ops.rs::tags_deleted_locally_stay_visible_as_remote_tags_until_restored`,
  `refresh_ops.rs::tag_remote_tags__a_fetch_failing_for_one_remote_still_lists_the_others`,
  `refresh_ops.rs::tag_remote_tags__a_parallel_fetch_failing_for_one_remote_still_lists_the_others`,
  `refresh_ops.rs::tag_remote_tags__a_fetch_of_an_unreachable_only_remote_lists_nothing`,
  `ordinary_submodules.rs::sync_fetch__brings_what_git_brings_of_ordinary_submodules`,
  `crates/ctrlgit-core/tests/fetch_keeps_what_is_only_here.rs::sync_fetch__keeps_what_exists_only_here`,
  `fetch_keeps_what_is_only_here.rs::sync_fetch__a_fetch_asked_for_follows_the_users_own_settings`,
  `fetch_keeps_what_is_only_here.rs::sync_fetch__a_remote_that_fetches_tags_does_not_stop_the_others_pruning`,
  `fetch_keeps_what_is_only_here.rs::sync_fetch__keeps_what_exists_only_in_a_submodule`.

Acceptance:

- [ ] *Git: Fetch All Remotes* runs `git fetch --all --prune` with auto-prune on and the status says *Fetch all remotes
      completed*.
- [ ] With auto-prune off a branch deleted on the remote keeps its `refs/remotes/origin/<b>`.
- [ ] No local branch moves.
- [ ] With auto-prune on and `fetch.pruneTags=true`, or a remote that fetches `refs/tags/*`, `refs/notes/*` or branches of this
      repository, a tag, a note and a branch never pushed are still there after the fetch.
- [ ] Without a remote the command is dimmed with "This repository has no remote".
- [ ] After a fetch that brings a commit recording a new commit of the submodule `lib`, `lib` has that commit.
- [ ] From a remote that also fetches tags or notes, a branch deleted there goes from the sidebar, and a fetch works
      when the remote has `a/b` where `a` was.

### `sync.background-fetch` — Background fetch

Every few minutes, fetches the remotes of the repository shown, so remote branches and ahead/behind counts stay
current; it never asks anything.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::fetch_in_background(root, prune) -> AppResult<()>`,
  `ops::background_fetch_needs_an_answer(error)`.
- **Implemented in**: `CtrlGitApp::maybe_start_auto_fetch` (`crates/ctrlgit-ui/src/app/refresh.rs`), its result in
  `app/messages.rs`.
- **Entry points**: none: a timer.
- **Offered when**: `ctrlgit.fetch.autoIntervalMinutes` is not 0, the interval has passed, no fetch or git action runs
  in the repository, no Performance Report measures (the fetch runs when it ends), and it has a remote. Only the
  repository shown is fetched.
- **Reads**: an `Instant` per frame, no git and no file.
- **Plan**: `git -c fetch.recurseSubmodules=false fetch --all --no-write-fetch-head --quiet [--prune]`, pruning as
  `sync.fetch`, but nothing that is only here even where git's own settings say so (`-c remote.<name>.prune=false`:
  nobody asked for this fetch; Matteo, 27/12/2026), with git's prompts off: the background fetch never fetches inside submodules (over `submodule.recurse` and
  `fetch.recurseSubmodules`), so a submodule's own settings and hooks never run unasked; its commits come with *Update
  Submodule* (`submodule.update`) or the user's own Fetch or Pull (`sync.fetch`, `sync.pull`); then `git ls-remote
  --tags <remote>` for each remote (`tag.remote-tags`), also when the fetch failed for one of them, as `sync.fetch`
  does (the remote that failed is not asked again).
- **Thread**: background, on a thread of its own, after the writes queued in the repository and never beside one;
  **Cancel** stops it (*Background fetch* in the status bar). It keeps its repository busy, and only it: once another
  repository is shown, that one's bar has no *Background fetch*, its Cancel does not touch the fetch, and what waits for
  nothing to run there (the palette's git commands, *Run without hooks*) does not wait for it. The Performance Report
  does not start while it runs, in any repository: its processes would be in the times measured.
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: the remote branches and counts are read again; nothing is said when it works. A remote that needs an
  answer: *Background fetch skipped a remote that needs an answer (a key's passphrase, a new host or a sign-in): Fetch
  to give it*; another failure: *Background fetch failed: <message>*, said once; then *Background fetch is working
  again*.
- **Settings**: `ctrlgit.fetch.autoIntervalMinutes` (5; 0 turns it off; 0–60 in *Settings → General → Remote
  Updates*), `ctrlgit.fetch.autoPrune`.
- **Uses**: `sync.fetch`, `branch.tracking-status`.
- **Tested by**: `crates/ctrlgit-core/tests/refresh_ops.rs::background_fetch_updates_remote_branches_without_writing_fetch_head`,
  `refresh_ops.rs::a_background_fetch_stopped_by_a_question_is_told_apart_from_a_failure`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_a_background_fetch_that_needs_a_passphrase_is_skipped_not_failed`,
  `crates/ctrlgit-core/tests/test_push_ops.rs::force_with_lease_refuses_after_a_background_fetch`,
  `e2e_tests/perf_report.rs::e2e_the_performance_report_holds_the_background_fetch_until_it_ends`,
  `refresh_ops.rs::tag_remote_tags__a_background_fetch_failing_for_one_remote_still_lists_the_others`,
  `e2e_tests/remote_tags.rs::tag_delete__a_tag_deleted_from_the_graph_stays_as_the_remotes_after_a_failed_background_fetch`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::sync_background_fetch__a_fetch_of_the_repository_left_keeps_it_busy_and_not_the_one_shown`,
  `crates/ctrlgit-core/tests/refresh_ops.rs::sync_background_fetch__never_fetches_inside_a_submodule`,
  `crates/ctrlgit-core/tests/fetch_keeps_what_is_only_here.rs::sync_background_fetch__keeps_what_exists_only_here`,
  `fetch_keeps_what_is_only_here.rs::sync_background_fetch__sync_fetch__sync_pull__forget_a_branch_the_remote_deleted`.

Acceptance:

- [ ] After the interval a commit pushed by someone else shows as `origin/main` without a click, and `FETCH_HEAD` is
      not written.
- [ ] With `fetch.prune` and `fetch.pruneTags` on, a tag never pushed is still there after it.
- [ ] A remote whose key needs a passphrase is skipped with the *needs an answer* message, never a dialog.
- [ ] With `ctrlgit.fetch.autoIntervalMinutes` at 0 no background fetch runs.
- [ ] A force push with lease after a background fetch still refuses the commits the branch never had.
- [ ] With A's background fetch running and B shown, B is not busy and its bar has no *Background fetch*; A is busy
      until the fetch ends.
- [ ] With `submodule.recurse=true` and `fetch.recurseSubmodules=true` in the repository, a background fetch leaves the
      remote branches of a submodule as they were; the user's Fetch then updates them.

### `sync.fetch-button` — The Fetch button and its arrow

The action bar's first remote button runs a fetch or a pull, as its arrow chose.

- **Kind**: View
- **Function**: the action bar in `crates/ctrlgit-ui/src/app.rs` (`ToolbarFetchMode`, `run_toolbar_fetch`).
- **Entry points**: the **Fetch** / **Pull** button and the arrow beside it; the same choice on *Settings → General →
  Remote Updates*, row **Fetch button**.
- **Offered when**: a repository is open.
- **After**: the arrow's menu, titled *Select a default pull/fetch operation to execute when clicking this button*,
  offers *Fetch All*, *Pull (as set in Settings)*, *Pull (merge)*, *Pull (fast-forward only)*, *Pull (rebase)*
  (`ToolbarFetchMode::menu_label`; *Pull (merge)* is new in 0.33); a choice says *The toolbar button now runs:
  <choice>* and is saved. Set to a pull the button reads *Pull*, *Pull ↓N* with commits to
  pull; set to *Fetch All* it reads *Fetch*, and its tooltip says *N commit(s) to pull: choose a Pull from the arrow
  beside this button*.
- **Settings**: `ctrlgit.toolbar.fetchAction` (`fetchAll`, `pull`, `pullMerge`, `pullFfOnly`, `pullRebase`).
- **Uses**: `sync.fetch`, `sync.pull`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_fetch_button_arrow_chooses_the_default_operation`,
  `remotes.rs::e2e_the_toolbar_counts_the_commits_to_pull_and_to_push`.

Acceptance:

- [ ] Choosing *Pull (rebase)* says *The toolbar button now runs: Pull (rebase)*, saves `pullRebase` and relabels the
      button *Pull*.
- [ ] Clicking it then runs `git pull --rebase`.
- [ ] With 2 commits to pull and a pull chosen the button reads *Pull ↓2*.
- [ ] Choosing *Pull (merge)*, from the arrow or from *Settings → General → Fetch button*, saves `pullMerge`; the
      button then runs `git pull --no-rebase`.

### `sync.pull` — Pull

Brings the upstream's commits into the branch checked out, by merge, rebase or fast-forward only.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::pull(root, mode, options) -> AppResult<NotEntered>` (`PullMode::GitConfig`, `Merge`,
  `Rebase`, `FastForwardOnly`; `PullOptions { autostash, prune }`).
- **Implemented in**: `CtrlGitApp::start_pull` (`crates/ctrlgit-ui/src/app/hooks.rs`), with `GitAutostashRun::pull`
  (`app/git_autostash.rs`); `pull_with`, `configured_pull` (`crates/ctrlgit-ui/src/app.rs`).
- **Entry points**: the action bar's button set to a pull (`sync.fetch-button`); the *Repository* menu's pull entry;
  **Pull** in **Push Rejected** and in the **Force Push** dialog of a rewritten branch; the palette.
- **Commands**: `PaletteCommand::Pull` (*Git: Pull (as Set in Settings → General)*), `PaletteCommand::PullMerge`
  (*Git: Pull (Merge)*), `PaletteCommand::PullRebase` (*Git: Pull (Rebase)*), `PaletteCommand::PullFastForwardOnly`
  (*Git: Pull (Fast-forward Only)*).
- **Asks**: **Autostash Would Delete Files** (or **Autostash Can't Run**) when git's autostash would delete files the
  stash does not save.
- **Reads**: `git branch --show-current` and `git config --list`, for the branch's `pull.rebase`, `branch.<b>.rebase`
  and `pull.ff`.
- **Plan**: `git pull` with, by mode: as set in git (adds `--no-rebase` only when neither `pull.rebase`,
  `branch.<b>.rebase` nor `pull.ff` is set), `--no-rebase`, `--rebase` (`--rebase=merges` when the configuration says
  merges), `--ff-only`; then `--autostash` with `ctrlgit.pull.autostash`, `--prune` with `ctrlgit.fetch.autoPrune`,
  as `sync.fetch` prunes.
  When the pull fetched (`FETCH_HEAD` written, even if a conflict or a hook stopped it after),
  `git ls-remote --tags <remote>` of the remote it fetched from (`branch.<b>.remote`, else `origin`;
  `tag.remote-tags`), on the pull's thread; the other remotes' lists stay as the last fetch read them. Then the
  submodules, fetched as `sync.fetch` says. With a nested repository that runs commands of its own (`repo.trust`), a
  submodule checked out, or, for a pull that merges, files that a merge git refuses would lose (`merge.into-current`),
  the pull runs as the steps `git pull` takes itself (`ops::pull_steps`): `git merge-base --fork-point` (a rebase),
  `git fetch --update-head-ok [--prune]`, then, once the commit fetched was looked at,
  `git merge [--ff-only | --ff | --no-ff] [--autostash] FETCH_HEAD` or
  `git rebase [--rebase-merges] [--autostash] --onto <fetched> <fork point>`: the same commits, files, stash and
  reflog. A commit that has it as a submodule stops it there (*Fetched, and nothing was pulled into the branch: …*),
  and the question follows. With `submodule.recurse` on the submodules are updated after it, as git does. CtrlGit does
  that update (`submodule.update`, with `--checkout`, or `--rebase` after a rebase), and refuses it where it would
  delete a repository a submodule has in it: *Pulled. Nothing was updated: …*.
- **Thread**: background, as a git action labelled *Pull*, *Pull (merge)*, *Pull (rebase)*, *Pull (fast-forward only)*;
  cancellable.
- **Danger**: None: nothing is thrown away; a conflict stops it as git does. A repository where what was fetched has a
  file refuses the merge or the rebase, as `merge.into-current`, after the fetch: *Fetched, and nothing was pulled
  into the branch: 'lib/' is a Git repository where …*. A merge git would refuse at the cost of files is refused as
  `merge.into-current`, after the fetch too.
- **Undo**: not undone: Undo refuses with *Cannot undo "pull": only a commit, an amend, a reset, a checkout or a drop
  of commits can be undone. Use Reset on a commit of the graph to move the branch.* (`reset.to-commit`).
- **After**: *<label> completed*; with files the bin took, *…; '<path>' is in the Trash*; a conflict opens the merge or
  rebase in progress (`operation.*`). Failure *<label> failed: <message>*, with `hooks.retry-without-hooks` when a hook
  stopped it. When the branch moved and the submodules were then not fetched, or not updated, their remote out of reach
  or *Cancel*: *Pulled. The submodules were not fetched: <message>*, *Pulled. The submodules were not updated:
  <message>*, never *failed* or *cancelled* (*Already up to date.* in place of *Pulled.* when nothing was new). A pull
  that fails or is cancelled before it began (a file another program holds open, a filter that fails) with your changes
  set aside by git: `git merge --quit`, or `git rebase --quit` for a rebase that never began, then the stash is applied
  when the tracked files are as the last commit has them. Said first: *<label> failed: Your uncommitted changes are
  back in the files.*, with the new files git had already written named (they stop the next pull), or *… Your
  uncommitted changes are in the stash (its 'autostash' entry): discard what is left in the files, then apply it to
  have them back.*; after a cancel, *<label> cancelled. Your uncommitted changes are back in the files.* Cancelled once
  the branch had moved, in a `post-merge` hook: *Pulled, but Git was stopped before its end, as it ran a hook or put
  your changes back.* A pull that rebases and leaves out commits the remote branch was rewritten without (`git rebase`
  takes them for the remote's to drop): *… 1 commit no longer in the branch (<hash> <subject>): 'origin/main' was
  rewritten without it, and the Reflog still has it.* Said too when a fetch before the pull brought the rewritten
  branch, for another branch than the upstream, and for an upstream of this repository. Not said: one whose author's
  date and subject a new commit of the branch has (the remote changed it: a file taken out of it goes with no word), and
  a remote with no `remote.<name>.fetch` for that branch.
- **Refuses**: the branch checked out can't be read: *Nothing was pulled: branch 'main' can't be read, …*, before the fetch
  (as `merge.into-current`); palette: "This repository has no remote", "HEAD is not on a branch", "Finish or abort the operation in
  progress first". Core, with changes an earlier pull or merge left aside (`stash.autostash-left`), which git up to 2.43
  writes over: *Nothing was pulled: a pull or a merge was stopped here before, and your uncommitted changes of then are
  still set aside, in no list. Put Them in the Stash List first (above the graph).* Core, before anything is fetched, while an operation is stopped: *A git am is in progress: Continue or
  Abort it first, then pull. Nothing was changed.* (git merges inside a stopped patch, whose *Continue* then commits the
  merge under its name; decision D32). Handler: "A Git operation is
  already running". The branch on screen at the click no longer checked out when the pull starts: *Nothing was pulled:
  '<b>' is no longer checked out. Check it out and pull again.* Core, for a pull in steps, as git: *Fetched, and nothing
  was pulled into the branch: commits not pushed yet record submodule commits, and git does not rebase them with
  submodule.recurse on. Pull with a merge instead.* (not for a commit that only takes a submodule away).
- **Settings**: `ctrlgit.pull.mode` (`gitConfig`, `merge`, `rebase`, `ffOnly`), `ctrlgit.pull.autostash`,
  `ctrlgit.fetch.autoPrune`.
- **Uses**: `conflict.resolve`, `operation.continue-operation`, `operation.abort`, `hooks.retry-without-hooks`,
  `stash.autostash-left`.
- **Tested by**: `crates/ctrlgit-core/tests/left_behind.rs::sync_pull__a_rebase_that_drops_a_published_commit_says_it`,
  `crates/ctrlgit-core/tests/unread_parts.rs::merge_into_current__a_damaged_branch_is_refused_before_git_writes`,
  `crates/ctrlgit-core/tests/fetch_keeps_what_is_only_here.rs::sync_fetch__sync_pull__a_branch_in_the_place_of_one_deleted_stops_nothing`,
  `crates/ctrlgit-core/tests/hidden_autostash.rs::sync_pull__stopped_midway_puts_the_changes_back`,
  `hidden_autostash.rs::sync_pull__stopped_midway_with_a_file_in_use_puts_them_in_the_stash_list`,
  `hidden_autostash.rs::sync_pull__a_refusal_of_git_says_nothing_of_the_changes`,
  `hidden_autostash.rs::sync_pull__cancelled_in_the_merge_puts_the_changes_back`,
  `hidden_autostash.rs::sync_pull__cancelled_in_its_post_merge_hook_says_it_pulled`,
  `crates/ctrlgit-core/tests/history_moves.rs::every_merge_pull_and_rebase_brings_back_the_changes_git_set_aside`,
  `crates/ctrlgit-ui/src/app/e2e_tests/hidden_autostash.rs::sync_pull__e2e_a_failed_pull_says_the_changes_are_back`,
  `hidden_autostash.rs::sync_pull__e2e_a_cancelled_pull_says_the_changes_are_back`,
  `crates/ctrlgit-core/tests/refused_merges.rs::sync_pull__a_merge_git_refuses_keeps_the_changes_of_an_assume_unchanged_file`,
  `refused_merges.rs::sync_pull__a_merge_commit_asked_for_by_pull_ff_is_looked_at_too`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::sync_pull__refuses_to_integrate_a_file_where_a_repository_is`,
  `crates/ctrlgit-core/tests/pull_config.rs::pull_follows_the_git_configuration_unless_a_mode_is_chosen`,
  `crates/ctrlgit-core/tests/git_autostash.rs::a_pull_autostashes_as_pull_autostash_and_the_branch_options_say_with_each_git`,
  `crates/ctrlgit-ui/src/app/e2e_tests/autostash.rs::e2e_a_pull_whose_autostash_would_delete_an_ignored_file_asks_first`,
  `autostash.rs::e2e_a_pull_reads_with_git_only_when_the_list_may_be_old`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::branch_tag_remote_and_pull_workflows_use_local_remotes`,
  `crates/ctrlgit-core/tests/refresh_ops.rs::tag_remote_tags__a_pull_lists_the_remotes_tags`,
  `crates/ctrlgit-core/tests/ordinary_submodules.rs::sync_pull__a_rebase_of_recorded_submodules_is_refused_as_git_does`,
  `ordinary_submodules.rs::sync_pull__submodules_not_fetched_are_said_beside_what_was_pulled`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::sync_pull__e2e_a_pull_clicked_during_a_checkout_never_moves_the_other_branch`,
  `remotes.rs::sync_pull__e2e_a_checkout_asked_right_after_never_changes_what_is_pulled`,
  `pull_steps_as_git.rs::sync_pull__the_steps_of_a_pull_leave_what_git_pull_leaves`,
  `submodule_over_a_gitlink.rs::sync_pull__does_not_delete_a_repository_in_a_submodule_with_submodule_recurse`,
  `submodule_over_a_gitlink.rs::sync_pull__with_submodule_recurse_git_fetches_and_refuses_as_ever`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::operation_banner__nothing_else_starts_while_an_operation_is_stopped`,
  `crates/ctrlgit-core/tests/sparse_writes_over_nothing.rs::sync_pull__and_the_others_in_a_sparse_checkout_refuse_over_an_untracked_file`,
  `sparse_writes_over_nothing.rs::sync_pull__the_first_one_in_a_sparse_checkout_refuses_over_an_untracked_file`,
  `crates/ctrlgit-core/tests/fetch_keeps_what_is_only_here.rs::sync_pull__without_an_upstream_keeps_what_exists_only_here`.

Acceptance:

- [ ] *Git: Pull (Rebase)* runs `git pull --rebase --autostash --prune` with both settings on.
- [ ] With `pull.rebase=true` in git and `ctrlgit.pull.mode` at `gitConfig`, *Git: Pull* runs `git pull` without
      `--no-rebase`; with nothing set it adds `--no-rebase`.
- [ ] *Git: Pull (Fast-forward Only)* on a diverged branch fails with *Pull (fast-forward only) failed: …* and changes
      nothing.
- [ ] With a patch or another operation stopped, no pull is offered and the core fetches nothing.
- [ ] A pull whose autostash would delete an ignored file opens **Autostash Would Delete Files** before git runs.
- [ ] On a detached HEAD the four commands are dimmed with "HEAD is not on a branch".
- [ ] *Pull* clicked on `main` while the checkout of `other` is queued or running: `other` does not move, and the status
      says *Nothing was pulled: 'main' is no longer checked out…*, unless the pull ran first, into `main`.
- [ ] A pull whose new commit records a submodule commit that is on no remote says *Pulled. The submodules were not
      fetched: …*, and the branch is at that commit.

### `sync.pull-from` — Pull from another branch

Pulls a branch of a remote that is not the upstream, leaving the upstream as it is.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::pull_from(root, mode, options, remote, branch) -> AppResult<NotEntered>`
- **Implemented in**: `CtrlGitApp::open_pull_from` (`crates/ctrlgit-ui/src/app.rs`), `PromptModal::PullFrom`
  (`app/prompt_modal.rs`).
- **Entry points**: *Repository → Pull From…*; the palette.
- **Commands**: `PaletteCommand::PullFrom` (*Git: Pull From…*).
- **Asks**: **Pull From**: *<mode> from a branch of a remote; the upstream stays as it is.*, the remote and the branch,
  **Pull from <remote>/<branch>** or *Cancel*.
- **Plan**: `git pull <flags of sync.pull> <remote> refs/heads/<branch>` (the branch, never a tag of its name; a
  name given in full, `refs/…`, as it is); then the tag list of `<remote>` and the submodules, as `sync.pull`.
- **Thread**: background; cancellable.
- **Danger**: None.
- **Undo**: not undone, as `sync.pull`.
- **After**: *Pulled <remote>/<branch>*; failure *Pull from <remote>/<branch> failed: <message>*; *Pulled. The
  submodules were not fetched: …* as `sync.pull`.
- **Refuses**: palette: "This repository has no remote". Handler: *No remote is configured*. Core: *Choose a remote and
  a branch to pull from.*, *'<remote> <branch>' is not a remote branch.* (a name starting with `-`).
- **Settings**: `ctrlgit.pull.mode`, `ctrlgit.pull.autostash`, `ctrlgit.fetch.autoPrune`.
- **Uses**: `sync.pull`.
- **Tested by**: `crates/ctrlgit-core/tests/test_push_ops.rs::pull_from_brings_the_branch_the_user_picks`,
  `crates/ctrlgit-core/tests/test_push_ops.rs::sync_pull_from__takes_the_branch_not_a_tag_of_its_name`.

Acceptance:

- [ ] Pulling `origin` `feature` into `main` brings `feature`'s commits and `main` keeps tracking `origin/main`.
- [ ] An empty branch field keeps the button off; a `-x` branch is refused with *'origin -x' is not a remote branch.*
- [ ] The status says *Pulled origin/feature*.
- [ ] With a tag `feature` beside the branch on the remote, pulling `feature` brings the branch's commits.

### `sync.push` — Push

Pushes the branch checked out to where git pushes it; a branch without upstream is published and gets one.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::push(root, None) -> AppResult<()>` (`push_with`), `ops::push_remote`.
- **Implemented in**: `CtrlGitApp::push_current` (`crates/ctrlgit-ui/src/app/push_refusal.rs`), `start_push`
  (`PushRequest::Current`, `app/submodule_push.rs`); the result in `app/messages.rs`.
- **Entry points**: the action bar's **Push ↑N** / **Publish**; *Repository → Push* (*Publish* there too when the
  branch has no upstream: A5); **Push to <upstream>** / **Push
  and set upstream** in the branch's menu; *Commit and Push*; the palette.
- **Commands**: `PaletteCommand::Push` (*Git: Push to Remote*).
- **Offered when**: a branch is checked out. When it was rewritten here and its upstream has the old version, the
  button reads **Force Push ↑N** and opens the **Force Push** dialog of `sync.push-refused` instead.
- **Reads**: the submodules' recorded commits the remote lacks (`submodule.push-first`).
- **Plan**: with an upstream `git push`; without, `git push --set-upstream <remote> refs/heads/<b>`, the remote chosen as
  `branch.<b>.pushRemote`, `remote.pushDefault`, `branch.<b>.remote`, then `origin` or the only remote.
- **Thread**: background, as a git action (*Push*); cancellable.
- **Danger**: None: a push that would replace commits is refused by git and opens `sync.push-refused`.
- **Undo**: not undone: a pushed commit is on the remote; Undo of a pushed commit says so.
- **After**: *Push completed*; the button's count goes. git refusing for the upstream's name opens **Where to Push?**
  (`sync.where-to-push`); a rejection opens **Push Rejected** or the **Force Push** dialog (`sync.push-refused`).
- **Refuses**: palette: "This repository has no remote", "HEAD is not on a branch". Core: *Cannot push from detached
  HEAD; check out a local branch first.*, *No remote is configured; add a remote before pushing.*, *This branch has no
  upstream and multiple remotes are configured. Set branch.<name>.pushRemote or remote.pushDefault.* Handler: "A Git
  operation is already running". The branch on screen at the click no longer checked out when the push starts (a checkout
  queued or running, a switch in a terminal not read yet): *Nothing was pushed: '<b>' is no longer checked out. Check it
  out and push again.*
- **Uses**: `submodule.push-first`, `sync.push-refused`, `sync.where-to-push`, `hooks.retry-without-hooks`,
  `account.credential-prompt`, `ssh.passphrase-prompt`, `ssh.known-host-prompt`.
- **Tested by**: `crates/ctrlgit-core/tests/test_push_ops.rs::first_push_sets_upstream_and_later_shows_ahead_count`,
  `test_push_ops.rs::sync_push__the_tags_a_push_sends_are_recorded_with_one_git_process`,
  `test_push_ops.rs::push_without_any_remote_returns_clear_error`,
  `crates/ctrlgit-core/tests/current_branch_named_like_a_tag.rs::the_first_push_of_the_branch_sets_its_upstream`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_the_toolbar_counts_the_commits_to_pull_and_to_push`,
  `remotes.rs::e2e_a_rejected_push_offers_pull_before_force`,
  `remotes.rs::sync_push__e2e_a_push_clicked_during_a_checkout_never_sends_the_other_branch`,
  `remotes.rs::sync_push__e2e_a_checkout_asked_right_after_never_changes_what_is_sent`.

Acceptance:

- [ ] The first push of `feature` runs `git push --set-upstream origin refs/heads/feature` and the button then reads
      *Push ↑N* for later commits.
- [ ] A branch with an upstream is pushed with a plain `git push` and the status says *Push completed*.
- [ ] With two remotes, no upstream and nothing set, it fails with *This branch has no upstream and multiple remotes
      are configured. Set branch.<name>.pushRemote or remote.pushDefault.*
- [ ] A push without remotes says *No remote is configured; add a remote before pushing.*
- [ ] A push rejected for a colleague's commit opens **Push Rejected** with **Pull** as the main button.
- [ ] *Push ↑1* clicked on `main` while the checkout of `other` is queued or running never sends `other`.

### `sync.push-to` — Push to another branch

Pushes the branch checked out to a remote and branch the user names, which may have another name.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::push_to(root, remote, remote_branch, set_upstream) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::open_push_to(false)` (`crates/ctrlgit-ui/src/app.rs`), `PromptModal::PushTo`,
  `PushRequest::To` (`app/submodule_push.rs`).
- **Entry points**: **Push To…** in the Push button's right-click menu and in the *Repository* menu; the palette.
- **Commands**: `PaletteCommand::PushTo` (*Git: Push To…*).
- **Asks**: **Push To**: *Push '<b>' to:*, the **Remote** (the upstream's, else `origin`, else the first) and the
  **Branch** (the upstream's name, else the branch's), *Make it the upstream of '<b>'*, **Push to <remote>/<target>**
  or *Cancel*.
- **Plan**: `git push [--set-upstream] <remote> refs/heads/<b>:refs/heads/<target>`.
- **Thread**: background, as a git action (*Push to <remote>/<target>*); cancellable.
- **Danger**: None: git refuses what would replace commits.
- **Undo**: not undone.
- **After**: *Pushed to <remote>/<target>*; failure *Push to <remote>/<target> failed: <message>*. A tag
  `push.followTags` sent along is recorded as the remote's, as `sync.push-refused` says.
- **Refuses**: palette: "This repository has no remote", "HEAD is not on a branch". Handler: *Check out a branch to
  push it*; the branch the dialog names no longer checked out: *Nothing was pushed: '<b>' is no longer checked out. …*
  Core: *Choose a remote to push to.*, *'<target>' is not a valid branch name.*
- **Uses**: `submodule.push-first`, `hooks.retry-without-hooks`.
- **Tested by**: `crates/ctrlgit-core/tests/test_push_ops.rs::a_branch_whose_upstream_has_another_name_is_pushed_where_the_user_says`,
  `test_push_ops.rs::sync_push__the_tags_a_push_sends_are_recorded_with_one_git_process`,
  `crates/ctrlgit-core/tests/current_branch_named_like_a_tag.rs::a_push_to_a_branch_of_another_name_sends_the_branch_not_heads_slash_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_push_to_asks_about_a_commit_on_no_branch_and_pushes_anyway_on_request`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::sync_push_to__e2e_the_branch_the_dialog_names_is_the_only_one_sent`.

Acceptance:

- [ ] Pushing `feature` to `origin` `review/feature` runs `git push origin refs/heads/feature:refs/heads/review/feature`.
- [ ] Ticking *Make it the upstream of 'feature'* adds `--set-upstream`.
- [ ] The status says *Pushed to origin/review/feature*.
- [ ] On a detached HEAD *Git: Push To…* is dimmed with "HEAD is not on a branch".
- [ ] With the dialog open on `main` and `other` checked out in a terminal, its button sends nothing.

### `sync.where-to-push` — Where to push a branch whose upstream has another name

When git refuses a plain push because the upstream's name is not the branch's (`push.default=simple`), CtrlGit asks
where to push instead of showing the error.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::is_upstream_name_mismatch(error)`, then `ops::push_to`.
- **Implemented in**: the push's result in `crates/ctrlgit-ui/src/app/messages.rs`, `CtrlGitApp::open_push_to(true)`
  (`crates/ctrlgit-ui/src/app.rs`), `PromptModal::PushTo` with the refusal.
- **Entry points**: opens by itself after `sync.push` failed with *upstream branch of your current branch does not
  match*.
- **Asks**: **Where to Push?**: *The upstream of '<b>' is '<remote>/<u>', which has another name, so git does not guess
  where to push (push.default is 'simple').*; *Push to the upstream, <remote>/<u>* (chosen) or *Push to <remote>/<b> and
  make it the upstream*; *Cancel*.
- **Plan**: `git push <remote> refs/heads/<b>:refs/heads/<u>`, or `git push --set-upstream <remote>
  refs/heads/<b>:refs/heads/<b>`.
- **Thread**: background.
- **Danger**: None.
- **Undo**: not undone.
- **After**: as `sync.push-to`. Other `push.default` values are left to git.
- **Uses**: `sync.push-to`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_a_push_git_refuses_for_the_upstream_name_asks_where_to_push`,
  `crates/ctrlgit-core/tests/test_push_ops.rs::a_branch_whose_upstream_has_another_name_is_pushed_where_the_user_says`.

Acceptance:

- [ ] `feature`, created from `origin/main` and tracking it, opens **Where to Push?** on Push, not an error.
- [ ] The first choice pushes `feature` to `origin/main`; the second to `origin/feature`, which becomes its upstream.
- [ ] *Cancel* pushes nothing.

### `sync.push-refused` — A refused push: Push Rejected and Force Push

When the remote branch has commits the branch does not, CtrlGit fetches it, reads whose they are and asks what fits,
never forcing silently.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::explain_push_refusal`, `ops::fetch_push_target`, `ops::push_destination`;
  `ops::push_replacing(root, …) -> AppResult<()>` for the replacement.
- **Implemented in**: `crates/ctrlgit-ui/src/app/push_refusal.rs` (`push_current`, `replace_failed`),
  `PromptModal::PushRejected` and `PromptModal::ReplaceRemote` (`app/prompt_modal.rs`).
- **Entry points**: a rejected push of `sync.push`; the **Force Push ↑N** button (rewritten here, opens the **Force
  Push** dialog without running git).
- **Asks**: rewritten here, or commits all with the user's email: **Force Push** (*Leaves '<remote/b>' (N commits):*,
  *Arrives: …*), **Force Push with Lease**, **Compare…**, **Pull**, *Cancel (Esc)*; with commits from another computer
  **Pull** is the main button and **Force Push with Lease** asks first (`sync.force-push`). The dialog was called
  `"Replace the Remote Branch"` before 0.33. Someone else's commits: **Push
  Rejected**, naming them with their authors, **Integrate and Replace** (`sync.integrate-and-replace`), **Pull**,
  **Force Push…** (`sync.force-push`), *Cancel (Esc)*. When the same push sent something else, as a tag of
  `push.followTags`, both say it under their first line: *The tag 'v1' was sent: only the branch was refused.*
  (`ops::sent_beside_a_refused_branch`; three names, then how many more; *The ref '<r>'* for one that is neither, or
  moved by force or deleted, which git's report does not say to be a tag or a branch).
- **Reads**: the push target fetched first, from where the push goes (a `pushurl` when the remote has one); the commits
  only it has, their authors and whether the branch ever contained them (its reflog). Their authors and subjects are
  git's text in UTF-8 (`--encoding=UTF-8`); the *Force Push ↑N* look of the refresh (`ops::rewritten_here`, in
  process) decodes a commit in ISO-8859-1 as git does and asks git for one in another encoding.
- **Plan**: replacement: `git push --force-with-lease=<remote ref>:<tip listed> [--set-upstream] <remote>
  refs/heads/<b>:<remote ref>`.
- **Thread**: background (the read and the push).
- **Danger**: Confirm: the dialog is the confirmation and lists what leaves the remote; the lease replaces only the
  commit listed.
- **Undo**: not undone: the old version is on the remote's reflog only.
- **After**: *Force-pushed '<b>' (--force-with-lease) successfully*. The remote moved since: *Nothing pushed:
  '<remote/b>' changed since it was last fetched. It is fetched now: push again to see what is new there*. Each button
  acts only on the branch it is about: *Nothing was pushed: '<b>' is no longer checked out. Check it out and push
  again.* A refusal says *Nothing pushed* only when git updated nothing on the remote: a tag `push.followTags` sent in
  the same push is said first (*Pushed tag 'v1'; not done: …*, `ops::what_a_push_sent`, from the report git
  writes on its standard error) and recorded among the remote's tags, their commits read in one `git rev-parse`
  (`remote_tags::remember_remote_tags`, one write of the list).
- **Uses**: `sync.pull`, `compare.range-diff`, `sync.integrate-and-replace`, `sync.force-push`.
- **Tested by**: `crates/ctrlgit-core/tests/replay_with_staged_changes.rs::sync_push_refused__integrating_several_with_something_staged_keeps_it`,
  `crates/ctrlgit-core/tests/test_push_ops.rs::a_push_refused_after_a_rewrite_here_is_explained_and_replaces_the_old_version`,
  `test_push_ops.rs::a_push_refused_for_a_colleagues_commit_is_explained_as_theirs`,
  `test_push_ops.rs::replacing_refuses_when_the_remote_moved_since_the_last_fetch_until_it_is_fetched`,
  `test_push_ops.rs::sync_push_refused__the_report_of_a_push_names_only_the_refs_git_updated`,
  `test_push_ops.rs::sync_push_refused__a_stale_replacement_that_sent_a_tag_records_it`,
  `test_push_ops.rs::sync_push_refused__a_rewritten_latin1_commit_is_named_as_git_names_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_a_push_refused_after_a_rewrite_offers_to_replace_the_remote_branch`,
  `remotes.rs::sync_push_refused__e2e_the_dialog_says_the_tag_the_push_sent`,
  `remotes.rs::e2e_own_commits_from_another_computer_are_pulled_first_and_replaced_only_when_confirmed`,
  `remotes.rs::e2e_a_force_push_or_pull_asked_for_a_branch_never_acts_on_one_checked_out_since`.

Acceptance:

- [ ] After an amend of a pushed commit the button reads *Force Push ↑1* and its click opens the **Force Push** dialog
      before any git command.
- [ ] **Force Push with Lease** runs `git push --force-with-lease=refs/heads/<b>:<old sha>` and the remote then has
      the new commit.
- [ ] If someone pushed after the last fetch, nothing is replaced and the status says *Nothing pushed: … push again to
      see what is new there*.
- [ ] A colleague's commit on the remote opens **Push Rejected** naming its author.
- [ ] A rewritten commit written in ISO-8859-1 by *José Müller* is named so in the **Force Push** dialog, as `git log`
      names it.
- [ ] A branch checked out elsewhere since the dialog opened is not pushed, and the status says so.
- [ ] With `push.followTags` and a new annotated tag, a push refused because the remote moved says *Pushed tag 'v1';
      not done: …*, not *Nothing pushed*, and the tag shows as on the remote; the dialog that opens says *The tag 'v1'
      was sent: only the branch was refused.*

### `sync.integrate-and-replace` — Integrate a colleague's commits, then replace

After a rewrite here, re-applies the commits someone pushed on the old version onto the new one, then replaces the
remote branch.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::integrate_and_replace(root, …) -> AppResult<()>`
- **Implemented in**: `PushRequest::Integrate` (`crates/ctrlgit-ui/src/app/submodule_push.rs`), **Push Rejected**
  (`app/prompt_modal.rs`), `INTEGRATE_STOPPED` (`app/push_refusal.rs`).
- **Entry points**: **Integrate and Replace** in **Push Rejected**.
- **Offered when**: the branch was rewritten here and the others' commits are on its old version; not when it would
  delete a commit pulled and dropped, nor when one of them is a merge.
- **Plan**: `git cherry-pick -x <commit>…` oldest first (an empty commit, or one whose change is already here, kept as
  an empty commit), then the leased push of `sync.push-refused`.
- **Thread**: background (*Integrating*).
- **Danger**: Confirm: the dialog says what it does before it runs.
- **Undo**: not undone; the cherry-picks are commits Undo takes back one by one before the push.
- **After**: the remote has the new version with their commits on top. A conflict: *Integrating stopped on a
  conflict*; resolve, continue, push again, and the **Force Push** dialog offers the force push.
- **Uses**: `pick.cherry-pick`, `conflict.resolve`, `operation.continue-operation`, `sync.push-refused`.
- **Tested by**: `crates/ctrlgit-core/tests/test_push_ops.rs::integrate_and_replace_reapplies_the_colleagues_commits_on_the_new_version`,
  `test_push_ops.rs::integrate_and_replace_stops_on_a_conflict_and_the_next_push_offers_to_replace`,
  `test_push_ops.rs::integrate_is_not_offered_when_it_would_delete_a_commit_pulled_and_dropped`,
  `test_push_ops.rs::integrate_and_replace_keeps_a_colleagues_empty_commit`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_a_colleagues_commit_on_the_old_version_is_integrated_before_replacing_it`,
  `remotes.rs::e2e_integrate_stopped_by_a_conflict_says_to_push_again_and_then_replaces`.

Acceptance:

- [ ] A colleague's commit on the old version ends on top of the rewritten branch, its message with *(cherry picked
      from commit …)*, and the remote has both.
- [ ] A colleague's empty commit is kept, never skipped.
- [ ] A conflict stops it with *Integrating stopped on a conflict* and nothing is pushed.
- [ ] It is not offered when a commit pulled and then reset away would be deleted.

### `sync.force-push` — Force push with lease

Replaces the remote branch with the branch checked out, after a confirmation; *Force Push with Lease* refuses to delete
commits the branch never had.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::push(root, Some("forceWithLease" | "force")) -> AppResult<()>` (`push_with`,
  `lease_on_integrated_tip`); `ops::push_destination` for the dialog.
- **Implemented in**: `CtrlGitApp::open_force_push` and `force_push_reason` (`crates/ctrlgit-ui/src/app.rs`),
  `PromptModal::ForcePushConfirm` (`app/prompt_modal.rs`), `PushRequest::Force` (`app/submodule_push.rs`).
- **Entry points**: **Force Push…** in the Push button's right-click menu and in the *Repository* menu (after a
  separator, in the warning's color: X12); **Force Push '<b>'…** in a branch's menu; **Force Push…** in **Push
  Rejected**; *Force Push '<b>' to '<origin/x>'…* of the drop menu (`branch.drag-and-drop`), which asks about the remote
  branch dropped on and has no plain `--force`; **Force Push with Lease** of the **Force Push** dialog of
  `sync.push-refused` when the remote's commits may be the user's from another computer; the palette. Every entry is
  drawn in the warning's color (rule R10.13).
- **Commands**: `PaletteCommand::ForcePush` (*Git: Force Push…*).
- **Asks**: **Force Push**: *Force push '<b>'?*, then where it goes (*Replaces '<origin/b>' with '<b>': the commits
  only '<origin/b>' has are deleted from it. Force Push with Lease refuses when one of them was never in '<b>' (someone
  else's), or when the remote changed since it was last fetched.*), **Force Push with Lease**, **Force Push
  (--force)**, *Cancel (Esc)*. No setting turns it off.
- **Reads**: where the push goes (`push_destination`), on a thread, before the dialog opens.
- **Plan**: `git push --force-with-lease=<remote ref>:<tip the branch contained>` (with `<remote>
  refs/heads/<b>:<remote ref>` when a branch is named), never a bare `--force-with-lease`; or `git push --force`.
- **Thread**: background (*Force pushing*); cancellable.
- **Danger**: Destructive, because the remote's commits the branch does not have are deleted for everyone; always
  confirmed.
- **Undo**: not undone.
- **After**: *Force-pushed '<b>' (--force-with-lease) successfully* or *(--force)*; failure *Force push failed:
  <message>*.
- **Refuses**: palette: "This repository has no remote", "HEAD is not on a branch". Handler: *Nothing was pushed:
  answer the dialog open first, then force push again*. Lease, before git runs, said as it is and as a failure (what
  matters first, for a status bar 1280 pixels wide): *Nothing pushed: '<origin/b>' has N commit(s) '<b>'
  never had, which a force push would delete. Pull them first, or use Force Push (--force) if they must go.* After
  the **Force Push** dialog of `sync.push-refused`, **Force Push (--force)** pushes in the repository asked about only,
  as **Force Push with Lease** does: answered with another repository shown, *Nothing was pushed: the question was about <repository>, which is no
  longer shown; push again there*.
- **Uses**: `submodule.push-first`, `sync.push-refused`, `hooks.retry-without-hooks`.
- **Tested by**: `crates/ctrlgit-core/tests/test_push_ops.rs::force_with_lease_refuses_when_the_remote_moved_since_the_last_fetch`,
  `crates/ctrlgit-ui/src/app/e2e_tests/menus.rs::sync_force_push__e2e_the_repository_menu_sets_force_push_apart`,
  `e2e_tests/palette.rs::sync_force_push__e2e_the_palette_shows_it_in_the_warning_color`,
  `test_push_ops.rs::force_with_lease_pushes_a_rewritten_branch_nobody_else_touched`,
  `test_push_ops.rs::force_with_lease_protects_a_branch_without_an_upstream`,
  `test_push_ops.rs::a_force_push_of_a_named_branch_pushes_it_where_git_does_and_only_while_checked_out`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_force_push_with_lease_refuses_a_colleagues_work_and_force_overwrites_it`,
  `remotes.rs::e2e_a_forks_force_push_confirmation_names_the_fork_it_replaces`,
  `e2e_tests/dialogs.rs::sync_force_push__the_plain_force_of_a_question_about_another_repository_pushes_nothing`,
  `e2e_tests/branch_drag_and_drop.rs::branch_drag_and_drop__a_refused_force_push_says_to_merge_or_rebase_first`.

Acceptance:

- [ ] *Git: Force Push…* opens **Force Push** and nothing is pushed before a button.
- [ ] With a colleague's commit on the remote, **Force Push with Lease** refuses with *Nothing pushed: … commit(s) by
      someone else that '<b>' never had …*, red in the status bar and readable there at 1280 pixels, and the remote is
      unchanged.
- [ ] **Force Push (--force)** of a confirmation that followed the **Force Push** dialog of `sync.push-refused` in
      another repository than the one shown pushes nothing.
- [ ] **Force Push (--force)** then replaces it and the status says *Force-pushed '<b>' (--force) successfully*.
- [ ] A branch whose push goes to a fork names the fork's branch in the dialog.
- [ ] On a detached HEAD the command is dimmed with "HEAD is not on a branch".

### `sync.cancel` — Cancel what runs in the repository

Stops the git command running in the repository shown, with what waits after it, and cleans the lock files only git
left.

- **Kind**: Operation
- **Function**: `RepoWork::cancel(root)` (`crates/ctrlgit-ui/src/app/repo_work.rs`), `ctrlgit_core::git::exec::cancellable`,
  `ctrlgit_core::git::left_locks`.
- **Implemented in**: `CtrlGitApp::cancel_repo_work` (`crates/ctrlgit-ui/src/app.rs`), `cancelled_message`.
- **Entry points**: **Cancel** at the end of the status bar while a command runs (tooltip *Stop the Git command running
  in this repository, and the ones waiting to run after it*).
- **Offered when**: a fetch, pull, push, queued job or the background fetch runs in the repository shown.
- **Plan**: git is asked to stop (SIGTERM on Linux and macOS, stopped at once on Windows), with what it started (ssh,
  Git LFS, the git that writes a submodule's files); what has not ended after 2 seconds is stopped by force. A command
  that may be in a hook of the repository (a commit, a merge, a pull, a rebase, a cherry-pick, a revert, `git am`, a
  checkout or a worktree where the repository has a hook that runs; a push where it has a `pre-push`) is interrupted
  first on Linux and macOS, as `Ctrl+C` does (SIGINT), and gets 10 seconds before SIGTERM: a hook that put the
  unstaged changes aside (the pre-commit framework) puts them back then; a hook set in the settings
  (`hook.<name>.command`) too. What it had written is kept, everywhere. Then
  only `index.lock` and `HEAD.lock` git left are removed: not one there before the command, not one another program
  holds, not one found after a forced stop on Unix, not one born before a pull's fetch ended (a `git commit -a` waiting
  for its editor in a terminal); a submodule's only after a command that updates submodules.
- **Thread**: background; the window keeps drawing.
- **Danger**: None. A checkout stopped while writing is `branch.cancelled-checkout`.
- **Undo**: nothing to undo.
- **After**: *Cancelling…*, then *<what> cancelled* (*Checkout cancelled*), or *Cancelled*, once all of it has ended:
  up to 2 seconds on Linux and macOS when something ignores the request, 12 when a hook does. When a hook had written
  something, the message adds the line that matters: *. Before it stopped it wrote: <line> (all of it in the Git
  Console)*, with **Show Output** for a commit. A lock left is offered for removal 30 seconds later.
- **Uses**: `branch.cancelled-checkout`, `operation.*`.
- **Tested by**: `crates/ctrlgit-core/tests/cancelled_hooks.rs::commit_create__cancelled_in_a_hook_that_put_the_changes_aside_gives_them_back`,
  `cancelled_hooks.rs::commit_create__cancelled_in_a_hook_of_the_settings_gives_the_changes_back`,
  `cancelled_hooks.rs::commit_create__cancelled_in_a_hook_keeps_what_it_wrote`,
  `crates/ctrlgit-core/src/git/left_locks.rs::sync_cancel__a_lock_born_while_a_pull_fetched_is_never_removed`,
  `cancelled_hooks.rs::commit_create__cancelled_in_a_silent_hook_says_only_that`,
  `cancelled_hooks.rs::sync_push__cancelled_in_its_hook_gives_the_changes_back`,
  `cancelled_hooks.rs::sync_cancel__a_hook_that_ignores_the_interrupt_is_stopped_all_the_same`,
  `crates/ctrlgit-ui/src/app/e2e_tests/hooks.rs::commit_create__e2e_cancelled_in_a_hook_says_what_the_hook_wrote`,
  `crates/ctrlgit-ui/src/app/e2e_tests/jobs.rs::e2e_cancel_stops_the_git_action_running`,
  `jobs.rs::e2e_a_lock_file_left_by_an_interrupted_command_can_be_removed`,
  `crates/ctrlgit-core/tests/cancelled_checkout.rs::a_cancelled_checkout_leaves_head_and_no_lock_and_says_it_stopped_while_writing`,
  `cancelled_checkout.rs::a_lock_another_program_took_while_a_command_that_does_not_write_ran_is_left_alone`,
  `crates/ctrlgit-core/src/git/exec.rs` (`sync_cancel__what_git_started_gets_the_time_to_remove_its_lock`,
  `sync_cancel__what_ignores_sigterm_is_stopped_by_force_after_two_seconds`,
  `sync_cancel__the_wait_ends_with_the_last_process_not_with_the_two_seconds`).
- **Differs**: **Cancel** has no palette command, while the feature-completeness skill wants every action of the
  status bar reachable there (`crates/ctrlgit-ui/src/modals/command_palette.rs`, no `PaletteCommand` for it).

Acceptance:

- [ ] **Cancel** of a commit whose `pre-commit` hook put the unstaged changes in a patch: on Linux and macOS they are
      back in the files, also when it takes the hook 3 seconds; on Windows, where the hook is stopped at once, the
      message names the patch.
- [ ] **Cancel** during a slow fetch ends it and the status says *Fetch all remotes cancelled*.
- [ ] A job queued after the cancelled command does not run.
- [ ] An `index.lock` that existed before the command is still there afterwards.
- [ ] A cancelled checkout leaves HEAD on the old branch and no `index.lock`.
- [ ] A cancelled *Update Submodule* leaves no `index.lock` in `.git/modules/<name>` on Linux and macOS, also when git
      is slow to remove it (less than 2 seconds).
