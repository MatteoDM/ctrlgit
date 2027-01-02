# Bisect

Finding the first bad commit with `git bisect`: starting from a commit that worked or one that is broken, answering
good, bad or skip for each commit git checks out, the Bisect view with its candidates, and ending the bisect. The guide
describes it in
[Finding the commit that broke something (Bisect)](../../USER_GUIDE.md#finding-the-commit-that-broke-something-bisect).
A bisect started in a terminal shows up the same way. While a bisect runs, Undo and Redo refuse (`undo.undo`).

### `bisect.start` — Start a bisect

Starts `git bisect` with a bad commit and, when known, a good one, and opens the Bisect view on the commit git checks
out to test.

- **Kind**: Operation
- **Function**: `ctrlgit_core::bisect::bisect_start(root, bad, good) -> AppResult<String>`
  (`crates/ctrlgit-core/src/bisect.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/bisect.rs` (`start_bisect`), the graph menu in
  `crates/ctrlgit-ui/src/graph/canvas.rs`, `crates/ctrlgit-ui/src/app/actions.rs` (the palette).
- **Entry points**: a commit's right-click menu in the graph **Git Bisect** → **Start Bisect: It Worked Here** (hover
  *This commit is good and the checked-out one (HEAD) is bad: find the commit in between that broke it*) or **Start
  Bisect: It's Broken Here** (*This commit is bad: then pick a good one among its ancestors*); the command palette
  (`HEAD` is bad, a good commit is picked in the view).
- **Commands**: `PaletteCommand::BisectStart` (*Bisect: Start (the current commit is broken)*).
- **Offered when**: no bisect runs; **Start Bisect: It Worked Here** is greyed out on the checked-out commit (*This is
  the checked-out commit: start from an older commit that still worked*).
- **Asks**: nothing.
- **Plan**: `git bisect start HEAD <good>` (It Worked Here), `git bisect start <bad>` (It's Broken Here), `git bisect
  start <HEAD hash>` (palette).
- **Thread**: *background*, on the repository's serial worker; cancellable.
- **Danger**: None: git checks out a commit to test; it refuses when uncommitted changes would be overwritten, and CtrlGit
  those in a submodule it would move with `submodule.recurse` on (`branch.checkout`).
  Where a repository is and the commit git picks has a file, git deletes it: refused before git runs, as
  `merge.into-current`. git picks by itself, so the commit is found as git finds it (`git merge-base --all`, `git rev-list
  --bisect-vars`, `--bisect-all` with commits skipped), and only when one of those it could pick has a file there; in a
  bisect of some paths alone, started in a terminal, any of them counts.
- **Undo**: `bisect.stop` ends it and checks out the branch it started from.
- **After**: the Bisect view opens (`bisect.view`); the status message is git's line (*Bisecting: N revisions left to
  test after this (roughly M steps)*) or **Bisect started**; a file git could not check out is an error naming it.
- **Refuses**: palette: *The repository has no commit yet*, *A bisect is already running*, *Finish or abort the
  operation in progress first*. While an operation is stopped, before git runs, as `branch.checkout`. Handler: **Could
  not start the bisect: <error>**.
- **Uses**: `bisect.view`, `bisect.mark`, `bisect.stop`.
- **Tested by**: `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::bisect_start__downloads_no_more_than_git_in_a_treeless_clone`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::bisect_start__and_bisect_mark_refuse_the_commit_git_would_test`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::operations__are_refused_where_git_deletes_a_repository_and_only_there`,
  `app/e2e_tests/rewrite.rs::e2e_bisect_finds_the_commit_that_broke_it`,
  `app/e2e_tests/rewrite.rs::e2e_bisect_started_on_a_bad_commit_asks_for_a_good_one`,
  `app/e2e_tests/rewrite.rs::e2e_bisect_started_on_a_good_commit_asks_for_a_bad_one`,
  `tests/ops_workflows_e2e.rs::bisect_optional_arguments_and_checkout_undo_are_supported`,
  `tests/file_in_use.rs::a_bisect_step_with_a_file_in_use_is_an_error`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::bisect_start__recurse_refuses_over_submodule_changes`.

Acceptance:

- [ ] **Start Bisect: It Worked Here** on a commit 8 commits below `HEAD` runs `git bisect start HEAD <commit>`, opens
      the Bisect view and checks out a commit in between.
- [ ] **Start Bisect: It's Broken Here** runs `git bisect start <commit>` and the view says *Pick a commit where it
      still worked*.
- [ ] The entry **Start Bisect: It Worked Here** is disabled on the checked-out commit.
- [ ] While a bisect runs, the palette command is dimmed with *A bisect is already running*.

### `bisect.mark` — Mark a commit good, bad or skipped

Answers for the commit checked out (or a commit of the list): good, bad, or skipped when it cannot be tested; git then
checks out the next commit to test, until the first bad commit is found.

- **Kind**: Operation
- **Function**: `ctrlgit_core::bisect::bisect_mark(root, verdict, hash) -> AppResult<String>`
  (`crates/ctrlgit-core/src/bisect.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/bisect.rs` (`mark_bisect`, `handle_bisect_action`), the view
  `crates/ctrlgit-ui/src/bisect_panel.rs`.
- **Entry points**: the card **TEST THIS COMMIT**: **Good** (`G`, *The problem is not there (G)*), **Bad** (`B`, *The
  problem is there (B)*), **Skip** (`S`, *This commit can't be tested, for example it doesn't build (S)*); in the
  list, **Mark Good** / **Mark Bad** on a commit to pick, and a commit's right-click menu **Mark as Good**, **Mark as
  Bad**, **Skip**; the graph's **Git Bisect** menu during a bisect; the command palette, for the commit checked out.
- **Commands**: `PaletteCommand::BisectGood` (*Bisect: Mark the Commit Checked Out Good*), `PaletteCommand::BisectBad`
  (*Bisect: Mark the Commit Checked Out Bad*), `PaletteCommand::BisectSkip` (*Bisect: Skip the Commit Checked Out*).
- **Offered when**: a bisect runs. The keys `G`, `B`, `S` only with no modifier, while a commit is being tested, no
  answer is running, and no text field, dialog or menu has the keyboard. Off, with the reason, while an operation
  begun during the bisect is stopped (**Refuses**).
- **Plan**: `git bisect good [<hash>]`, `git bisect bad [<hash>]`, `git bisect skip [<hash>]`.
- **Thread**: *background*, on the repository's serial worker (labels *Marking good*, *Marking bad*, *Skipping*).
- **Danger**: None. The next commit to test is looked at as `bisect.start` does; refused, the mark is not made.
- **Undo**: none in CtrlGit; `git bisect` has its own log (`BISECT_LOG`), and `bisect.stop` ends the search.
- **After**: git's line (*Bisecting: …* or *<hash> is the first bad commit*) or **Bisect updated**; the next commit to
  test is selected in the view, or **FIRST BAD COMMIT** shows the result. A commit made on the commit under test and
  left by the step: *… 1 commit is on no branch now, <hash> <subject>: the Reflog has it, to create a branch there.*
- **Refuses**: palette: *No bisect is running*, *Finish or abort the operation in progress first*. While a merge, a
  rebase, a cherry-pick, a revert or a `git am` begun during the bisect is stopped (`bisect::step_off`, a few probes),
  as the step is a checkout: *A cherry-pick is in progress: Continue or Abort it first, then go on with the bisect*,
  on the entries that are off, and in the status bar for a key. A rebase, a `git am` or a series of commits stopped
  before the bisect was started, in a terminal, refuses nothing: the end of the bisect goes back to it. Nor does an
  empty `rebase-merge/` or `sequencer/todo` git left behind. Handler: **Bisect failed: <error>**; a file git could not
  check out is named.
- **Uses**: `bisect.view`.
- **Tested by**: `crates/ctrlgit-core/tests/left_behind.rs::bisect_stop__says_the_commits_made_during_it`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::bisect_start__and_bisect_mark_refuse_the_commit_git_would_test`,
  `app/e2e_tests/rewrite.rs::e2e_bisect_finds_the_commit_that_broke_it`,
  `tests/ops_workflows_e2e.rs::bisect_finds_the_first_bad_commit_step_by_step`,
  `tests/fsmonitor_missed_change.rs::bisect_never_overwrites_a_change_the_monitor_missed`,
  `tests/checkout_refusals.rs::bisect_mark__and_bisect_stop_are_refused_while_an_operation_begun_in_it_is_stopped`,
  `tests/checkout_refusals.rs::bisect_mark__is_refused_for_a_merge_begun_in_it_with_an_older_rebase_stopped`,
  `tests/checkout_refusals.rs::bisect_mark__the_commit_under_one_made_by_continue_is_answered_from_the_list`,
  `app/e2e_tests/rewrite.rs::bisect_mark__e2e_off_with_the_reason_while_a_cherry_pick_is_stopped`,
  `app/e2e_tests/rewrite.rs::bisect_mark__e2e_the_pick_of_the_list_is_off_while_a_merge_is_stopped`.

Acceptance:

- [ ] Pressing `G` while a commit is being tested runs `git bisect good` and the next commit to test is selected.
- [ ] A cherry-pick begun during the bisect and stopped: **Good**, **Bad**, **Skip** and **Stop Bisect** are off with
      *A cherry-pick is in progress: Continue or Abort it first, then go on with the bisect*, in the view, the graph's
      menu and the palette, and `G` says it. After *Abort* the bisect goes on to its end; after *Continue* too, with
      the commit under test marked from the list (**Good** and **Bad** are about the commit *Continue* made).
- [ ] `B` typed in the commit message box marks nothing.
- [ ] Answering until one candidate is left shows **FIRST BAD COMMIT** with that commit.
- [ ] **Mark Good** on a commit of the list after **Start Bisect: It's Broken Here** runs `git bisect good <hash>`.
- [ ] With no bisect, the palette's three commands are dimmed with *No bisect is running*.

### `bisect.stop` — Stop the bisect

Ends the bisect and checks out the branch it started from, at any time or once the first bad commit is found.

- **Kind**: Operation
- **Function**: `ctrlgit_core::bisect::bisect_reset(root) -> AppResult<Option<String>>`
  (`crates/ctrlgit-core/src/bisect.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/bisect.rs` (`finish_bisect`), the view
  `crates/ctrlgit-ui/src/bisect_panel.rs`, the banner in `crates/ctrlgit-ui/src/app/bisect.rs`
  (`render_bisect_banner`).
- **Entry points**: **Stop Bisect** in the view's header (hover *End the bisect and check out the branch it started
  from*); **Stop** on the graph's bisect banner; **Finish and Show in Graph** and **Finish** on the **FIRST BAD
  COMMIT** card; **Stop Bisect** in the graph's **Git Bisect** menu; the command palette.
- **Commands**: `PaletteCommand::BisectStop` (*Bisect: Stop and Go Back*).
- **Offered when**: a bisect runs; off, with the reason, as `bisect.mark`.
- **Asks**: nothing.
- **Plan**: `git bisect reset`.
- **Thread**: *background*, on the repository's serial worker.
- **Danger**: None: the bisect's answers are dropped, no file or commit. A repository where the branch gone back to has a
  file refuses it, as `merge.into-current`.
- **Undo**: none; a new bisect starts again.
- **After**: **Bisect finished**; the view closes; **Finish and Show in Graph** selects the first bad commit in the
  graph and goes to it (`graph.load-more`). With commits made during the bisect that nothing names, at any of its
  steps: *Bisect finished. 1 commit is on no branch now, <hash> <subject>: the Reflog has it, to create a branch
  there.*
- **Refuses**: palette: *No bisect is running*; an operation begun during the bisect and stopped, as `bisect.mark`:
  aborted after the end of the bisect, a cherry-pick of the graph would take the branch back to the commit under test.
  Handler: **Could not finish the bisect: <error>**; when the checkout failed and the bisect still runs: *the bisect
  is still running: git checked the branch out again, but its post-checkout hook failed and git stopped before ending
  the bisect. Fix the hook, then finish the bisect again.* (or *the bisect is still running: <git's message>*).
- **Uses**: `bisect.view`.
- **Tested by**: `crates/ctrlgit-core/tests/left_behind.rs::bisect_stop__says_the_commits_made_during_it`,
  `left_behind.rs::bisect_stop__says_nothing_when_no_commit_is_left`,
  `app/e2e_tests/rewrite.rs::e2e_bisect_finds_the_commit_that_broke_it`,
  `tests/test_hooks.rs::a_bisect_reset_whose_post_checkout_hook_failed_says_the_bisect_still_runs`,
  `tests/checkout_refusals.rs::bisect_stop__after_a_cherry_pick_begun_in_the_bisect_leaves_the_branch_where_it_was`,
  `tests/checkout_refusals.rs::bisect_stop__runs_with_a_rebase_that_was_stopped_before_the_bisect`,
  `tests/checkout_refusals.rs::bisect_stop__runs_with_a_series_of_picks_stopped_before_the_bisect`,
  `tests/checkout_refusals.rs::bisect_stop__is_refused_after_a_bisect_started_again_over_a_stopped_rebase`,
  `tests/checkout_refusals.rs::bisect_stop__runs_with_a_rebase_left_for_another_branch_before_the_bisect`,
  `tests/checkout_refusals.rs::bisect_stop__runs_with_an_empty_folder_of_an_operation_left_behind`.

Acceptance:

- [ ] **Stop Bisect** runs `git bisect reset`, checks out the branch of before and says **Bisect finished**.
- [ ] A cherry-pick begun during the bisect and stopped, then aborted or continued: **Stop Bisect** goes back to the
      branch of before, which has the commits it had.
- [ ] **Finish and Show in Graph** ends the bisect and selects the first bad commit in the graph.
- [ ] A `post-checkout` hook that fails during the reset leaves the banner and says *the bisect is still running: …*.

### `bisect.view` — The Bisect view

The view that replaces the graph during a bisect: how many commits are left, the commit to test, the candidates and the
good commits, and the first bad commit once found; with a banner on the graph and a **Bisect** tab in the top bar.

- **Kind**: View
- **Function**: `crate::bisect_panel::render_bisect_view` (`crates/ctrlgit-ui/src/bisect_panel.rs`); the read
  `ctrlgit_core::bisect::bisect_view(root) -> AppResult<Option<BisectView>>` (`crates/ctrlgit-core/src/bisect.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/bisect.rs` (`sync_bisect_view`, `render_bisect_banner`),
  `crates/ctrlgit-ui/src/app/graph_tab.rs`, `crates/ctrlgit-ui/src/app/top_bar.rs` (the **Bisect** tab).
- **Entry points**: opens when a bisect starts; **Open Bisect** on the graph's banner (**Bisect in progress**) and in
  the graph's **Git Bisect** menu; the **Bisect** tab next to *Graph* and *Compare*; the command palette.
- **Commands**: `PaletteCommand::BisectShow` (*Bisect: Show the Bisect View*).
- **Offered when**: a bisect runs (`RepoState::bisect`), started here or in a terminal.
- **Reads**: on its own thread (`ctrlgit-bisect`), once per change of the bisect refs or of `HEAD`: `git for-each-ref
  --format=%(refname) %(objectname) refs/bisect`, then the commits to list (at most 2000) or to pick from (300).
- **Thread**: *background* read; drawing only on the window.
- **After**: header **Bisect** with *N commits left to check · about M more answers*, *Search complete*, *Only skipped
  commits left*, *Searching for the first bad commit: mark a good one* (or *a bad one*); the cards **TEST THIS
  COMMIT**, **FIRST BAD COMMIT** (*Finishing ends the bisect and checks out the branch you started from.*), the notices
  *Only skipped commits are left*, *Pick a commit where it still worked*, *Pick a commit where it is broken*; the list
  **COMMITS TO PICK FROM** or **CANDIDATES (N) AND GOOD COMMITS**. The graph's banner, when the view is closed,
  reads **Bisect in progress** with *N commits left to check*, *first bad commit: <short hash>*, *mark a good commit to
  begin*, *mark a bad commit to begin* or *only skipped commits left*, and **Open Bisect** / **Stop**.
- **Refuses**: palette: *Open a repository first* only; a failed read: *Could not read the bisect: <error>*.
- **Uses**: `bisect.mark`, `bisect.stop`, `graph.select-commit`.
- **Tested by**: `app/e2e_tests/rewrite.rs::e2e_bisect_finds_the_commit_that_broke_it`,
  `app/e2e_tests/rewrite.rs::e2e_bisect_started_on_a_bad_commit_asks_for_a_good_one`,
  `app/e2e_tests/rewrite.rs::e2e_bisect_started_on_a_good_commit_asks_for_a_bad_one`.
- **Differs**: `PaletteCommand::BisectShow` has no unavailable reason when no bisect runs
  (`crates/ctrlgit-ui/src/modals/command_palette.rs:1098-1102` covers only the other bisect commands): it is offered
  in every repository and then only switches to the Graph tab, since the view is drawn only while a bisect runs
  (`crates/ctrlgit-ui/src/app/graph_tab.rs:441`); the feature-completeness skill wants the reason said.

Acceptance:

- [ ] A bisect started in a terminal shows the **Bisect in progress** banner and the **Bisect** tab on the next
      refresh.
- [ ] With 8 commits left, the header reads *8 commits left to check · about 3 more answers*.
- [ ] Clicking a commit of the list shows its details in the inspector; the commit to test is selected by itself
      after each answer.
- [ ] The **Graph** tab hides the view, and the banner's **Open Bisect** shows it again.
- [ ] No git process runs while the view is drawn without a change of the bisect refs or of `HEAD`.
