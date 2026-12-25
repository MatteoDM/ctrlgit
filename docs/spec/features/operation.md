# Operation in progress

A merge, rebase, drop of commits, cherry-pick, revert or patch (`am`) that git stopped in the middle of, on a
conflict, an `edit` step, a failing `exec` or a hook: the banner above the graph, the operation panel in the
inspector, and continuing, continuing without hooks, skipping the commit or aborting it; a checkout cancelled halfway
and a lock file left by a git command that stopped. The guide describes them in
[Merge and Stash Conflict Resolution](../../USER_GUIDE.md#merge-and-stash-conflict-resolution),
[Messages while a rebase, cherry-pick or revert is stopped](../../USER_GUIDE.md#messages-while-a-rebase-cherry-pick-or-revert-is-stopped)
and the action bar's *Running and Cancel* in [Workbench Overview](../../USER_GUIDE.md#1-workbench-overview).
Resolving the conflicted files is `conflict.`; a hook that stopped an action with nothing left in progress is
`hooks.retry-without-hooks`.

### `operation.banner` — Operation in progress banner

The bar above the graph that says an operation is in progress, how far it is and what is left, with the buttons to
go on or abort.

- **Kind**: View
- **Function**: `CtrlGitApp::render_operation_banner` (`crates/ctrlgit-ui/src/app/conflicts.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/conflicts.rs`, drawn from `crates/ctrlgit-ui/src/app/graph_tab.rs`.
- **Entry points**: shown above the graph while git reports an operation or files in conflict.
- **Offered when**: `RepoState::operation` is set or the working changes have conflicts.
- **Reads**: nothing of its own: the operation, its detail and the conflicts come from the refresh (`repo.refresh`).
- **Thread**: *window*, drawing only: no git process and no file read per frame.
- **After**: the title is **Drop in progress**, **Merge in progress**, **Rebase in progress**, **Patch in progress
  (am)**, **Revert in progress**, **Cherry-pick in progress**, or **Conflicts in the working tree** (no operation, as
  after a stash apply); the detail is *<subtitle> · <step> · <status>*, the status *1 conflicted file*, *N conflicted
  files*, *all conflicts resolved* or *stopped by a hook*; a rebase half made (`operation.abort`) *under way, or
  interrupted*, with **Continue Rebase…** off (*There is nothing to continue: Abort ends it*); a rebase stopped at an `edit` *stopped at <hash>*, at a
  `break` *nothing to resolve*. Buttons: **Resolve Conflicts (N)** (opens the next
  conflicted file), or, with none left, **<finish>…** (*Commit and Merge…*, *Continue Rebase…*, …), which continues
  with the panel's message (`operation.continue-operation`) or says *Enter a commit summary in the panel to continue*
  when it is empty, and shows the panel, keeping the file open in the centre when the working changes are already
  shown; **Undo Stash Apply…** (no operation, `stash.apply`); **Restart Conflicts**; **Abort** (hover *Stop
  the <kind> and go back to where it started*, for a drop *Stop the drop and put the branch back as it was, the commits
  you were dropping included*).
- **Uses**: `operation.panel`, `operation.continue-operation`, `operation.abort`, `conflict.resolve`.
- **Tested by**: `app/e2e_tests/rewrite.rs::e2e_rebase_in_progress_shows_a_bar_to_resolve_or_abort_it`,
  `app/e2e_tests/rewrite.rs::e2e_a_drop_stopped_by_a_conflict_says_so_in_the_operation_panel`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_rebase_stopped_at_an_edit_or_a_break_says_no_conflict`.

Acceptance:

- [ ] A rebase stopped on one conflicted file shows **Rebase in progress** with *1 conflicted file* and **Resolve
      Conflicts (1)**.
- [ ] Once the file is marked resolved, the button reads **Continue Rebase…**.
- [ ] A drop stopped on a conflict reads **Drop in progress**, and **Abort**'s hover speaks of the drop.
- [ ] With no operation and no conflict, no banner is drawn.
- [ ] A rebase stopped at an `edit` reads *… · stopped at <hash>*, at a `break` *… · nothing to resolve*, never
      *all conflicts resolved*.

### `operation.panel` — Operation panel

The inspector's view of an operation in progress: what is merged or replayed onto what, the step, the message of the
commit being made, the conflicted, resolved and unstaged files, and the buttons to continue, skip or abort.

- **Kind**: View
- **Function**: `crate::inspector::operation_panel::render_operation_panel`
  (`crates/ctrlgit-ui/src/inspector/operation_panel.rs`); the detail `ctrlgit_core::ops::operation_detail(root, kind)`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/operation_panel.rs`, `crates/ctrlgit-ui/src/app/conflicts.rs`
  (the actions it returns).
- **Entry points**: the inspector while an operation is in progress (the WIP row), **Resolve Conflicts (N)** of the
  banner. It shows by itself when an operation stops, from any view (the graph with a commit selected, *Compare*,
  *Reflog*, a file open): the graph, the working changes selected, the right panel shown, with the first conflicted
  file in the merge tool (`conflict.resolve`), which fills the window by default (`ctrlgit.conflicts.fillWindow`: the
  panel steps aside under the operation's bar until the tool closes), as soon as git stops, before the repository is read again; for a rebase
  stopped at an `edit` or a `break` (CtrlGit's or a terminal's), the panel without the merge tool; a rebase read between
  two of its steps in a terminal (an `exec`, a `reword` in its editor) leaves the window alone, and so does an `exec`
  that failed there: git leaves no `stopped-sha`, `REBASE_HEAD` or `amend` for it, the same files as while one runs,
  and showing the panel then would take the window at every step of whoever works in it; the bar above the graph says
  the rebase is in progress (a known limit, Matteo's decision D6 of 14/12/2026). A terminal's `--continue` a hook
  refused is a stop. Once per stop: closed, it stays closed until the next stop. Another tab shown
  meanwhile, the repository comes back as it was left at the same stop: the merge tool closed stays closed, open it
  comes back on the file it showed, if that is still in conflict (Matteo's decision D3 of 14/12/2026), else on the next
  conflict, as after that file is resolved in it (review of the 0.33, minor 17); closing the tab forgets it. A stop in another repository opens nothing: the status bar says *'<name>' stopped on
  N conflicted file(s): switch to it to resolve them, then continue, or abort* (*Stopped at … (in <name>)* for an
  `edit`), and the view opens when that repository is shown again.
- **Offered when**: `RepoState::operation` is set.
- **Reads**: the operation's detail read by the refresh (the sides, the step, the stopped commit and its message from
  `rebase-merge/message` or `MERGE_MSG`, without git's `# Conflicts:` block; whether a rebase waits for the user, from
  its files: `rebase-merge/amend`, `stopped-sha`, a `break` as the last line done, a `reword` CtrlGit could not finish,
  or a step a hook refused that git put back on the todo list); the rerere state
  (`ctrlgit_core::ops::get_rerere_info`), read again per repository, message, number of conflicts and of staged files,
  and after each read of the repository or job there.
- **Thread**: *window*: drawing; *background*: the rerere state, the line as last read staying until then.
- **After**: title **Merge Conflicts**, **Rebase Conflicts**, **Drop Conflicts**, **Patch Conflicts (am)**, **Revert
  Conflicts**, **Cherry-pick Conflicts** (*… Stopped by a Hook* when a hook stopped it; a rebase stopped at an `edit`
  **Rebase Stopped at <hash>**, at a `break` **Rebase Stopped**, with no **Conflicted Files** list and the staged
  files under **Staged Files**, as for a hook); subtitle *Merging <source>
  into <target>*, *Rebasing <source> onto <target>*, *Dropping commits from <source>: replaying the ones after them
  onto <target>*, *Applying patch: <source>*, *Reverting <source> on <target>*, *Picking <source> onto <target>*; step
  *Commit i of n* / *Patch i of n*; the message boxes under **Message of commit <hash>** (rebase, cherry-pick, revert),
  **Commit Message** (merge) or **Patch Commit Message**; **Skip commit <hash>** / **Skip this commit** / **Skip this
  patch** (not for a merge, `operation.skip`); the lists **Conflicted Files** (*Mark all resolved*, *Open in Merge
  Editor*, *Mark resolved*), **Resolved Files** (*Restart conflicts*), **Unstaged Files** (*Stage all*); the finish
  button (**Commit and Merge**, **Continue Rebase**, **Continue Drop**, **Continue Patch**, **Continue Revert**,
  **Continue Cherry-pick**), disabled with *Resolve every conflicted file first* or *Write a commit summary first*;
  **Continue without hooks** / **Commit merge without hooks**; **Abort <Merge|Rebase|Drop|Revert|Cherry-pick>** or
  **Abort Patch**; *rerere: active (N cached)* when rerere is on or has records.
- **Uses**: `operation.continue-operation`, `operation.continue-without-hooks`, `operation.skip`, `operation.abort`,
  `conflict.resolve`, `conflict.open-in-merge-tool`.
- **Tested by**: `app/e2e_tests/conflicts.rs::e2e_merge_conflict_is_resolved_and_committed_from_the_conflicts_panel`,
  `app/e2e_tests/rewrite.rs::e2e_rebase_stop_lets_the_replayed_commit_message_be_edited`,
  `app/e2e_tests/rewrite.rs::e2e_a_drop_stopped_by_a_conflict_says_so_in_the_operation_panel`,
  `tests/test_conflict_ops.rs::merge_detail_names_both_branches_and_continue_commits_the_given_message`,
  `tests/test_conflict_ops.rs::rebase_conflict_is_described_labelled_and_can_be_continued_or_aborted`,
  `crates/ctrlgit-core/tests/test_conflict_ops.rs::operation_panel__a_stopped_patch_has_its_number`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_merge_stopped_on_conflicts_shows_at_once_from_compare`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_rebase_stopped_on_conflicts_shows_at_once_from_a_selected_commit`,
  `app/e2e_tests/stop_view.rs::operation_panel__an_interactive_rebase_stopped_on_conflicts_shows_at_once`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_cherry_pick_stopped_on_conflicts_shows_at_once_from_reflog`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_revert_stopped_on_conflicts_shows_at_once_from_compare`,
  `app/e2e_tests/stop_view.rs::operation_panel__an_interactive_rebase_stopped_at_an_edit_shows_its_panel`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_rebase_stopped_in_another_repository_is_said_and_opens_on_return`,
  `app/e2e_tests/stop_view.rs::operation_panel__the_merge_tool_closed_before_the_read_stays_closed`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_rebase_a_terminal_stopped_at_a_break_shows_its_panel`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_terminal_rebase_between_its_steps_leaves_the_window_alone`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_stop_over_before_the_read_lets_the_next_one_show`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_rebase_stopped_at_an_edit_or_a_break_says_no_conflict`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_terminal_continue_a_hook_refused_shows_its_panel`,
  `app/e2e_tests/stop_view.rs::operation_panel__a_stop_at_an_edit_after_a_conflict_closes_the_merge_tool`,
  `app/e2e_tests/stop_view.rs::operation_panel__continue_with_no_summary_keeps_the_open_diff`,
  `app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_as_it_was_left`,
  `app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_on_the_next_conflict_if_its_file_was_resolved`,
  `app/e2e_tests/window_thread.rs::operation_panel__e2e_the_rerere_line_is_read_off_the_window_thread`,
  `tests/test_hooks.rs::a_reword_refused_by_prepare_commit_msg_keeps_its_message`.

Acceptance:

- [ ] A `git am` of two patches stopped on the first shows *Patch 1 of 2*, and after *Skip this patch* *Patch 2 of 2*.
- [ ] A merge of `feature` into `main` stopped on a conflict shows **Merge Conflicts**, *Merging feature into main*,
      the file under **Conflicted Files**, and **Commit and Merge** disabled with *Resolve every conflicted file
      first*.
- [ ] A rebase stopped at a commit shows **Message of commit <hash>** with that commit's message, without the `#
      Conflicts:` block.
- [ ] A rebase of three commits stopped at the second shows *Commit 2 of 3*.
- [ ] A merge shows no Skip link; a rebase shows **Skip commit <hash>**.
- [ ] A drop stopped on a conflict is titled **Drop Conflicts** with **Continue Drop** and **Abort Drop**.
- [ ] A merge, rebase, interactive rebase, cherry-pick or revert started from *Compare*, *Reflog* or a selected commit
      that stops on a conflict shows the graph with the working changes selected and the merge tool on the first
      conflicted file before the repository is read again.
- [ ] An interactive rebase stopped at an **Edit** shows the working changes and **Continue Rebase**, with no merge
      tool open.
- [ ] A rebase stopped at an `edit` is titled **Rebase Stopped at <hash>**, at a `break` **Rebase Stopped**; neither
      the panel nor the bar above the graph says "conflict".
- [ ] The merge tool closed before the repository is read again after the stop stays closed once it is read.
- [ ] A rebase run in a terminal, read between two of its steps, leaves the selected commit selected.
- [ ] A rebase that stops on a conflict in a repository not shown says *'<name>' stopped on 1 conflicted file…* in
      the status bar, not a failure; showing that repository again opens the merge tool.
- [ ] A `git rebase --continue` in a terminal that a `prepare-commit-msg` hook refuses shows the panel once read.
- [ ] A file resolved with rerere on and resolutions recorded: the line *rerere: active (N cached)* is read with no
      read of the disk on the window's thread.
- [ ] The banner's finish button with no summary typed, the working changes shown, keeps the file open in the centre.

### `operation.continue-operation` — Continue the operation

Commits the resolved step and lets git go on: the merge commit for a merge, `--continue` for the others, with the
message typed in the panel.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::continue_operation(root, kind, message) -> AppResult<()>`
  (`crates/ctrlgit-core/src/ops/operation.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/conflicts.rs` (`continue_operation`),
  `crates/ctrlgit-ui/src/app/messages.rs` (what is said after), `crates/ctrlgit-ui/src/app/actions.rs` (the palette).
- **Entry points**: the panel's finish button (**Commit and Merge**, **Continue Rebase**, **Continue Drop**,
  **Continue Patch**, **Continue Revert**, **Continue Cherry-pick**); the banner's **<finish>…**; the command palette.
- **Commands**: `PaletteCommand::ContinueOperation` (*Git: Continue Merge / Rebase / Cherry-pick / Revert*; during a
  merge *Git: Commit and Merge*, otherwise *Git: Continue Rebase*, *Git: Continue Drop*, …).
- **Offered when**: an operation is in progress and no file is left in conflict; the panel's button also needs a
  summary for a merge.
- **Asks**: nothing.
- **Plan**: a merge: `git commit --cleanup=whitespace -F -` with the typed message on standard input, or `git commit
  --no-edit` (git's `MERGE_MSG`) without one. A rebase or drop: the typed message written to `rebase-merge/message`,
  then `git rebase --continue` (`GIT_EDITOR=true`); at an `edit` stop with nothing staged, where git's continue reads
  no message, a message other than the commit's (read with `git log -1 --encoding=UTF-8 --format=%B HEAD`, and without
  the signature's check, so `i18n.logOutputEncoding` or `log.showSignature` never make an unchanged message look
  changed) is first amended into it (`git commit --amend --only -n --allow-empty
  <the rebase's signing option> --cleanup=whitespace -F rebase-merge/message`, only while HEAD is the commit the `edit`
  made and nothing is changed and not staged, which git's continue refuses; `-n` leaves `prepare-commit-msg` alone, the
  hook of a rebase continued and of CtrlGit's rewords, none with the hooks off; a refusal is told as git's continue
  tells one, *could not commit staged changes*, and leaves the stop as it was); a step a hook or a failed signature refused, which git before
  2.56 puts back at the top of the todo list with its changes staged, is first made the stop git 2.56 makes of it (its
  line taken off the todo, `message` and `stopped-sha` written where git did not write them: 2.39 does, and still puts
  it back), with something staged. One rule for every git: the step is the last line of `done` (or the one before it:
  2.39 adds the step before it after it) and the first of the todo list, a pick of `REBASE_HEAD` (read from the files: a conflict stop starts no git process for it); then either
  `CHERRY_PICK_HEAD` is `REBASE_HEAD` (git writes it only when the pick's merge ran, and removes it at a conflict
  stop), and `stopped-sha` is missing or the lines of `done` and of the todo list outnumber `end` (a stop of 2.56
  before a second pick of the same commit is not taken) — whatever is staged is then the step's fix, even on a file
  it adds; or the lines outnumber `end` and every file that commit changes is staged, those it adds as it has them (a
  pick git could not start is put back too, without `CHERRY_PICK_HEAD`, with the user's own changes staged). Left to
  git: with Git 2.39, after a `git rebase --continue` refused in a terminal (git then counts the step twice in `end`
  and keeps `stopped-sha`), a fix staged on a file the step adds is committed by git, which picks the commit again and
  stops on its conflict with the fix, and `operation.skip` picks the step again (as `git rebase --skip` does then). A
  cherry-pick
  or revert with a typed message: `git commit
  --no-edit --cleanup=whitespace`, then `git cherry-pick --continue` / `git revert --continue` if it is still in
  progress. A patch: `git am --continue`.
- **Thread**: *background* (`run_git_action_async`, thread `ctrlgit-git-action`), cancellable from the action bar.
- **Danger**: None. A repository where a commit still to apply has a file refuses it before anything is committed, as
  `merge.into-current`.
- **Undo**: not by `undo.undo`: the operation's entries are refused, except the end of a drop, which Undo takes back
  as a drop (`rebase.drop-commits`).
- **After**: **Commit merge completed** / **Continue rebase completed** / **Continue drop completed** / **Continue
  cherry-pick completed** / **Continue revert completed** / **Continue patch completed**; a new stop: *Rebase paused
  at conflicts in the next commit; resolve them and continue* (*Drop paused …*) and the next conflicted file opens; an
  emptied commit: *Nothing is left to commit once the conflicts were resolved: skip this commit, or abort*; a lock
  file: *<label> failed: a Git lock file is in the way* with `operation.stale-lock-file`; a hook: its note, with
  `operation.continue-without-hooks`.
- **Refuses**: palette: *No merge, rebase, cherry-pick or revert in progress*, *Resolve the conflicts first, then
  mark them resolved*. Core, a rebase half made (`operation.abort`): *Nothing was continued: Git was stopped where this
  rebase can neither go on nor back. Abort ends it; changes Git had set aside go to the
  stash.* Handler: *A Git operation is already running*; a failure: **<label> failed: <error>** (*Commit
  merge failed: …*).
- **Settings**: `ctrlgit.git.skipHooksWhenReplaying` (the commit of the stopped step and the rest run without hooks,
  except a merge).
- **Uses**: `operation.panel`, `operation.continue-without-hooks`, `operation.skip`, `operation.stale-lock-file`,
  `conflict.resolve`.
- **Tested by**: `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::operation_continue__skip_and_abort_look_at_what_is_left`,
  `tests/rebase_rescheduled_step.rs::operation_continue_operation__keeps_a_second_pick_of_the_commit_stopped_on`,
  `tests/rebase_rescheduled_step.rs::operation_continue_operation__never_takes_a_pick_git_could_not_start_for_one_a_hook_refused`,
  `tests/rebase_rescheduled_step.rs::operation_continue_operation__finishes_a_step_after_a_failed_continue_in_a_terminal`,
  `tests/rebase_rescheduled_step.rs::operation_continue_operation__finishes_a_step_a_hook_refused_twice`,
  `tests/rebase_rescheduled_step.rs::operation_continue_operation__commits_the_fix_staged_on_a_file_the_step_adds`,
  `tests/rebase_rescheduled_step.rs::operation_continue_operation__commits_the_fix_staged_on_a_file_a_second_step_adds`,
  `tests/rebase_rescheduled_step.rs::operation_continue_operation__finishes_a_second_step_a_hook_refused_in_an_interactive_rebase`,
  `app/e2e_tests/palette.rs::e2e_the_palette_continues_or_aborts_a_merge_stopped_at_conflicts`,
  `app/e2e_tests/conflicts.rs::e2e_merge_conflict_is_resolved_and_committed_from_the_conflicts_panel`,
  `tests/test_conflict_ops.rs::merge_detail_names_both_branches_and_continue_commits_the_given_message`,
  `tests/test_conflict_ops.rs::rebase_conflict_is_described_labelled_and_can_be_continued_or_aborted`,
  `tests/test_conflict_ops.rs::test_am_conflict_detection_abort_and_continue`,
  `app/e2e_tests/rewrite.rs::e2e_rebase_stop_lets_the_replayed_commit_message_be_edited`,
  `tests/rebase_edit_stop_message.rs::operation_continue_operation__a_message_changed_at_an_edit_stop_with_nothing_staged_is_kept`,
  `tests/rebase_edit_stop_message.rs::operation_continue_operation__an_edit_stop_with_its_message_unchanged_keeps_the_commit`,
  `tests/rebase_edit_stop_message.rs::operation_continue_operation__changes_not_staged_at_an_edit_stop_leave_the_commit_until_git_goes_on`,
  `tests/rebase_edit_stop_message.rs::operation_continue_operation__a_hook_that_refuses_a_message_changed_at_an_edit_stop_leaves_the_stop`,
  `crates/ctrlgit-core/tests/rebase_edit_stop_message.rs::operation_continue_operation__an_edit_stop_with_its_message_unchanged_keeps_the_commit_whatever_the_log_prints`.

Acceptance:

- [ ] A merge with its conflict resolved and *Merge feature* typed runs `git commit --cleanup=whitespace -F -` and
      says **Commit merge completed**; the merge commit's message is *Merge feature*.
- [ ] A rebase stopped at a commit whose message was edited in the panel ends with the edited message on that commit,
      at an `edit` stop with nothing staged too.
- [ ] At an `edit` stop with the message unchanged and nothing staged, with `i18n.logOutputEncoding` set to another
      encoding or `log.showSignature` on, **Continue Rebase** keeps the commit: same id, a signed commit keeps its
      signature.
- [ ] A rebase whose next commit conflicts too says *Rebase paused at conflicts in the next commit; resolve them and
      continue*.
- [ ] The palette shows *Git: Commit and Merge* during a merge, *Git: Continue Rebase* during a rebase, and is
      dimmed with *Resolve the conflicts first, then mark them resolved* while a file is in conflict.
- [ ] A second Continue while the first runs says *A Git operation is already running*.
- [ ] With every Git from 2.39, a rebase step a `prepare-commit-msg` hook refused is committed once by Continue after
      the hook is gone, also after a `git rebase --continue` refused in a terminal, and with a fix staged on a file
      the step adds (with Git 2.39 not after that terminal continue).

### `operation.continue-without-hooks` — Continue without hooks

Continues the operation once without the repository's hooks, when a hook (`pre-commit`, `commit-msg`,
`prepare-commit-msg`, …) stopped it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::continue_operation_without_hooks(root, kind, message) -> AppResult<()>`
  (`crates/ctrlgit-core/src/ops/operation.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/hooks.rs` (`continue_without_hooks`),
  `crates/ctrlgit-ui/src/app/conflicts.rs` (`continue_operation` with `skip_hooks`).
- **Entry points**: the panel's **Continue without hooks** (a merge: **Commit merge without hooks**); the command
  palette.
- **Commands**: `PaletteCommand::ContinueWithoutHooks` (*Git: Continue Without Hooks*; during a merge *Git: Commit and
  Merge Without Hooks*, otherwise *Git: Continue Rebase Without Hooks*, …).
- **Offered when**: an operation is in progress, no file is in conflict, and the repository runs hooks.
- **Plan**: as `operation.continue-operation`, each git command prefixed with `-c core.hooksPath=<an empty folder>`
  (and the settings that turn hooks off), for this continue only.
- **Thread**: *background*, cancellable.
- **Danger**: None: the hooks are skipped once, at the user's request.
- **Undo**: as `operation.continue-operation`.
- **After**: as `operation.continue-operation`; the Git Console shows the commands ran without hooks.
- **Refuses**: palette: *Nothing in progress to continue: <command> runs again what the hook stopped* (a hook stopped
  an action that left nothing in progress; `<command>` is the retry as the palette lists it then, such as *Git: Push
  Without Hooks*), *No merge, rebase, cherry-pick or revert in progress*,
  *Resolve the conflicts first, then mark them resolved*, *This repository runs no hooks*. Core: *A <kind> is not
  continued without hooks.*, *Could not create an empty hooks folder.*
- **Uses**: `operation.continue-operation`, `hooks.retry-without-hooks`.
- **Tested by**: `app/e2e_tests/rewrite.rs::e2e_a_rebase_stopped_by_a_hook_continues_without_hooks`.

Acceptance:

- [ ] A rebase stopped by a `prepare-commit-msg` hook continues with **Continue without hooks**, and the hook does not
      run for that step.
- [ ] In a repository with no hooks, the palette command is dimmed with *This repository runs no hooks*.
- [ ] With nothing in progress after a hook refused a commit, the palette says *Nothing in progress to continue: Git:
      Retry Without Hooks runs again what the hook stopped*.

### `operation.skip` — Skip the commit the operation stopped at

Drops the commit a rebase, drop, cherry-pick, revert or patch stopped at, with how its conflicts were resolved, and
goes on with the next one.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::skip_operation_asked(root, kind, shown) -> AppResult<bool>`, after
  `ops::leave_operation_preview`; `ops::skip_operation(root, kind)` without a question
  (`crates/ctrlgit-core/src/ops/operation.rs`).
- **Implemented in**: `PromptModal::SkipCommitConfirm` in `crates/ctrlgit-ui/src/app/prompt_modal.rs`, the panel's link
  in `crates/ctrlgit-ui/src/inspector/operation_panel.rs`, `crates/ctrlgit-ui/src/app/actions.rs` (the palette).
- **Entry points**: the panel's **Skip commit <hash>** / **Skip this commit** / **Skip this patch** (hover *Drop this
  commit (and any resolution of its conflicts) and go on with the next one*); the command palette.
- **Commands**: `PaletteCommand::SkipCommit` (*Git: Skip the Commit the Operation Stopped At…*; during a rebase *Git:
  Skip the Commit the Rebase Stopped At…*; while patches are applied, *Git: Skip Patch…*, targeted review of 0.33,
  minor 16).
- **Offered when**: a rebase, cherry-pick, revert or `am` is in progress (not a merge).
- **Asks**: **Skip Commit**: *Skip commit <hash> and go on with the <rebase|drop|cherry-pick|revert>? Its changes, and
  how you resolved its conflicts, are dropped.* (*Skip this commit …* without a hash); then what goes with it that is
  not the commit's, as `operation.abort`; **Keep commit** (or `Esc`) and **Skip commit**. For `am`, **Skip Patch**:
  *Skip this patch and go on with the next one? Its changes, and how you resolved its conflicts, are dropped.*, **Keep
  patch** and **Skip patch**; the link's hover says *Drop this patch …*.
- **Plan**: `git rebase --skip`, `git cherry-pick --skip`, `git revert --skip` or `git am --skip` (`GIT_EDITOR=true`;
  a drop keeps `GIT_REFLOG_ACTION=ctrlgit-drop`). A rebase step a hook or a failed signature refused, which git before
  2.56 puts back at the top of the todo list (where `--skip` alone picks it again, and the hook stops it again), has
  its line taken off the todo list first: only that step, recognized as `operation.continue-operation` does (nothing
  staged needed), never a second pick of the same commit next. Left to git: with Git 2.39, after a `git rebase
  --continue` refused in a terminal, the step is not recognized and `--skip` picks it again.
- **Thread**: *background*, on the repository's serial worker; cancellable.
- **Danger**: Destructive, because the commit's changes and their resolution are dropped, and with them the changes
  `operation.abort` names, which go to the bin first; always asked. Refused as `operation.continue-operation` where a
  repository is in the way.
- **Undo**: none: the skipped commit is left out of the result (it is still reachable from the reflog of the original
  tip).
- **After**: **Skipped commit <hash>** (*Skipped this commit*, *Skipped this patch*); the next stop, if any, is shown: with the merge tool
  open on the skipped commit's file, the tool goes to the next stop's first conflicted file (it stays on that file
  when it is in conflict again, with the new conflict), beside the panel or filling the window.
- **Refuses**: palette: *No rebase, cherry-pick or revert stopped at a commit*. Core: *A <kind> has no commit to
  skip.*; a failure: **Could not skip commit <hash>: <error>**.
- **Uses**: `operation.panel`.
- **Tested by**: `crates/ctrlgit-core/tests/leaving_an_operation.rs::operation_skip__one_that_stops_at_the_next_commit_is_no_failed_discard`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::operation_skip__looks_at_what_it_goes_back_to`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::operation_continue__skip_and_abort_look_at_what_is_left`,
  `tests/interrupted_ops.rs::skipping_drops_the_conflicting_commit_of_a_rebase_and_refuses_a_merge`,
  `crates/ctrlgit-ui/src/modals/command_palette.rs::operation_skip__a_patch_of_git_am_is_skipped_as_a_patch`,
  `tests/rebase_rescheduled_step.rs::operation_skip__goes_on_with_the_commit_after_the_one_a_hook_refused`,
  `tests/rebase_rescheduled_step.rs::operation_skip__keeps_a_second_pick_of_the_commit_a_hook_refused`,
  `tests/rebase_rescheduled_step.rs::operation_skip__goes_on_after_a_second_commit_a_hook_refused`,
  `tests/rebase_rescheduled_step.rs::operation_skip__keeps_a_second_pick_of_the_commit_skipped`,
  `app/e2e_tests/hooks.rs::e2e_a_skipped_commit_takes_its_hook_note_along`,
  `tests/interrupted_ops.rs::a_cherry_pick_emptied_by_its_resolution_is_skipped_and_the_rest_applied`,
  `app/e2e_tests/rewrite.rs::e2e_a_cherry_pick_left_empty_by_its_resolution_is_skipped`,
  `app/e2e_tests/stop_view.rs::operation_skip__with_the_merge_tool_open_opens_the_next_stops_file`,
  `app/e2e_tests/hooks.rs::e2e_a_skip_that_stops_on_the_same_file_shows_its_new_conflict`,
  `app/e2e_tests/stop_view.rs::operation_skip__a_patch_is_skipped_as_a_patch`.

Acceptance:

- [ ] A rebase stopped on its second commit, skipped with **Skip commit**, ends without that commit's changes and
      with the third applied.
- [ ] **Keep commit** changes nothing.
- [ ] During a merge the palette command is dimmed with *No rebase, cherry-pick or revert stopped at a commit*, and
      the core refuses *A merge has no commit to skip.*
- [ ] A cherry-pick left empty by its resolution is skipped and the rest applied.
- [ ] A rebase stopped on `f.txt`, skipped with the merge tool open on it, stops on `h.txt`: the merge tool shows
      `h.txt`, with `ctrlgit.conflicts.fillWindow` on and off.
- [ ] With every Git from 2.39, **Skip commit** on a rebase step a hook refused, the first or a later one, goes on
      with the next commit.
- [ ] A patch of `git am` stopped on a conflict asks **Skip Patch** with **Keep patch** and **Skip patch**, and says
      *Skipped this patch*; the palette lists *Git: Skip Patch…*.

### `operation.abort` — Abort the operation

Stops the operation and puts the branch, the index and the files back as they were before it started.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::abort_operation_asked(root, kind, shown) -> AppResult<bool>`, after
  `ops::leave_operation_preview` (`crates/ctrlgit-core/src/ops/leaving.rs`); `ops::abort_operation(root, kind)`
  without a question (`crates/ctrlgit-core/src/ops/operation.rs`).
- **Implemented in**: `PromptModal::AbortOperationConfirm` in `crates/ctrlgit-ui/src/app/prompt_modal.rs`; the banner
  (`crates/ctrlgit-ui/src/app/conflicts.rs`), the panel, `crates/ctrlgit-ui/src/app/actions.rs` (the palette).
- **Entry points**: the banner's **Abort**; the panel's **Abort Merge** / **Abort Rebase** / **Abort Drop** / **Abort
  Revert** / **Abort Cherry-pick** / **Abort Patch** (hover *Stop and return to the state before it started*); the
  command palette.
- **Commands**: `PaletteCommand::AbortOperation` (*Git: Abort Merge / Rebase / Cherry-pick / Revert…*; during a rebase
  *Git: Abort Rebase…*).
- **Offered when**: an operation is in progress.
- **Asks**: **Abort Merge** / **Abort Rebase** / **Abort Cherry-pick** / **Abort Revert** / **Abort Patch** / **Abort
  Drop**: *Abort the in-progress <merge|rebase|cherry-pick|revert|patch>? This will discard its conflict-resolution
  progress.*, for a drop *Abort the drop? The branch goes back to where it was, the commits you were dropping
  included, and what you resolved of its conflicts is discarded.*; then what goes with it that is not the operation's,
  read on a thread (*Checking what goes with it…*, the button off until then): *Thrown away too, as no commit holds it
  (1 file). It goes to the <bin> first as it is now, where you can restore it.* and the files, or *With Move discarded
  files to the <bin> off, it is lost for good.* For a merge, cherry-pick, revert or patch they are the changes staged
  since it stopped or before it; for a rebase every change; for all, an ignored file where git writes one back. The
  files the operation merged by itself are not named: running it again gives them back; **Keep operation** and **Abort
  <name>**. The read writes nothing in the working tree. For a rebase git was stopped in where it
  can neither go on nor back (`rebase-merge` without `head-name`, `onto` or `orig-head`, or a `rebase-apply` of a rebase
  without them: *Cancel* at its start, CtrlGit closed; with `rebase.backend = apply` anywhere on the way, as git writes
  them only once it stops by itself): *Git was stopped where this rebase can neither go on nor back. Aborting ends it there: no
  commit and no file is touched, and changes Git had set aside go to the stash. If a terminal is still running this
  rebase, or its pre-rebase hook, let it finish instead: aborting takes away what it works with.* (git leaves nothing
  that tells the two apart).
- **Plan**: `git merge --abort`, `git rebase --abort`, `git cherry-pick --abort`, `git revert --abort` or `git am
  --abort`; after a rebase, the untracked files set aside are put back. A rebase half made, which `--abort` cannot end:
  `git rebase --quit`, which puts git's autostash in the list of stashes.
- **Thread**: *background*, on the repository's serial worker; cancellable.
- **Danger**: Destructive, because the resolutions made so far are discarded, and with them every staged change
  (`git reset --merge`; for a rebase every change): always asked, with no setting; what is not the operation's is
  named and goes to the bin first (`ctrlgit.discard.moveToTrash`). A repository where the branch gone back to has a
  file refuses it, as `merge.into-current`: deinitialize it, or move it away, then abort again.
- **Undo**: none (the operation's work is gone; the branch is back where it started); the files thrown away are in the
  bin.
- **After**: **<name> aborted** (*merge aborted*, *drop aborted*), with *; the changes that were not its own are in
  the <bin>* when the bin took some; the merge tool closes; files set aside that cannot be put back: *The rebase was
  aborted, but …*. A rebase half made, when git had set changes aside: *The rebase was ended, and your uncommitted
  changes are in the stash (its 'autostash' entry): apply it to have them back. Nothing else was touched.*; stopped on the
  way, *… No branch is checked out: Git had been stopped before the end. If you had a branch checked out, it still has its
  commits: discard what the rebase left in the files, if anything, and check it out, then apply the stash.*; in the colour of a warning.
- **Refuses**: changes staged since the question was read: *Nothing was aborted: the working tree changed since the
  question. …*; a rebase half made at the question and begun since, or the other way round: *Nothing was aborted: the
  rebase went on since the question, maybe in a terminal. …*; a file staged and changed again, or one not tracked where git writes one back, which git does not go
  over (*Nothing was aborted: 'keep.txt' is not tracked, and git, which writes files back there, refuses to write over
  it. Move it away, then try again.*): before the bin takes anything; palette: *No merge, rebase, cherry-pick or
  revert in progress*. Core: *No <kind> in progress to abort.*; a failure: **Could not abort <name>: <error>**.
- **Uses**: `operation.panel`, `operation.banner`.
- **Tested by**: `crates/ctrlgit-core/tests/leaving_an_operation.rs::operation_abort__on_generated_repositories_loses_only_what_it_named`,
  `leaving_an_operation.rs::operation_abort__what_was_staged_meanwhile_is_named_and_goes_to_the_bin`,
  `leaving_an_operation.rs::operation_abort__names_nothing_when_only_the_operation_changed_files`,
  `leaving_an_operation.rs::operation_abort__changes_not_staged_are_named_only_for_a_rebase`,
  `leaving_an_operation.rs::operation_abort__refuses_what_was_staged_since_the_question`,
  `leaving_an_operation.rs::operation_abort__a_file_not_tracked_in_the_way_refuses_it_before_the_bin`,
  `leaving_an_operation.rs::operation_abort__what_any_step_made_is_not_named`,
  `leaving_an_operation.rs::operation_abort__with_the_bin_off_the_files_are_named_all_the_same`,
  `leaving_an_operation.rs::operation_abort__a_rebase_stopped_before_it_began_ends_and_its_changes_are_in_the_stash`,
  `leaving_an_operation.rs::operation_abort__a_rebase_stopped_on_the_way_says_that_no_branch_is_checked_out`,
  `leaving_an_operation.rs::operation_abort__a_rebase_that_went_on_since_the_question_is_left_alone`,
  `leaving_an_operation.rs::operation_abort__the_question_leaves_a_deleted_file_deleted`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::operation_abort__e2e_names_the_staged_work_and_moves_it_to_the_bin`,
  `app/e2e_tests/conflicts.rs::operation_abort__e2e_a_rebase_stopped_before_it_began_is_ended`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::operation_continue__skip_and_abort_look_at_what_is_left`,
  `app/e2e_tests/conflicts.rs::e2e_merge_can_be_aborted_from_the_conflicts_panel`,
  `app/e2e_tests/conflicts.rs::e2e_aborting_closes_the_open_conflict_editor`,
  `app/e2e_tests/conflicts.rs::e2e_apply_patch_conflict_shows_patch_operation_and_aborts_cleanly`,
  `app/e2e_tests/palette.rs::e2e_the_palette_continues_or_aborts_a_merge_stopped_at_conflicts`,
  `tests/test_conflict_ops.rs::merge_can_be_aborted_after_conflicts`.

Acceptance:

- [ ] A merge stopped on `a.txt`, then `notes.txt` staged: **Abort Merge** names `notes.txt` and says that it goes to
      the bin; afterwards it is there as it was. Without it, nothing is named and the question is the one line.
- [ ] **Abort** during a merge asks **Abort Merge** first; **Keep operation** changes nothing.
- [ ] **Abort merge** runs `git merge --abort`, says **merge aborted**, and `MERGE_HEAD` is gone.
- [ ] Aborting a drop puts the branch back with the commits that were being dropped.
- [ ] Aborting closes the merge tool open on a conflicted file.
- [ ] A rebase with `rebase.autoStash` cancelled before `rebase-merge/head-name` is written: **Abort** ends it, the
      changes are in STASHES, and a checkout works again.
- [ ] With nothing in progress, the palette command is dimmed with *No merge, rebase, cherry-pick or revert in
      progress*.

### `operation.stale-lock-file` — Remove a stale Git lock file

When a git command fails because `index.lock` or `HEAD.lock` is in the way, in the repository or in a submodule of it,
and no git of CtrlGit runs there, offers to remove the lock file a stopped command left behind.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stale_lock_file(root, error) -> Option<(PathBuf, Duration)>` and
  `ctrlgit_core::ops::remove_stale_lock_file(root, lock) -> AppResult<String>`
  (`crates/ctrlgit-core/src/ops/operation.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs` (`offer_stale_lock_removal`), `may_hold_lock` in
  `crates/ctrlgit-ui/src/app.rs`,
  `PromptModal::RemoveStaleLock` in `crates/ctrlgit-ui/src/app/prompt_modal.rs`,
  `crates/ctrlgit-ui/src/app/dialog_runs.rs` (`DialogRun::RemoveLockFile`).
- **Entry points**: offered by itself after a git command fails with a lock file error (*Unable to create
  '…/index.lock': File exists*, *Another git process*), or after CtrlGit refused a discard because of one (*another git
  command is at work in this repository ('…/index.lock' is there)*).
- **Offered when**: the lock file is at least 30 seconds old (`STALE_LOCK_AGE`) and no git command of CtrlGit runs in
  that repository, nor in another one open that may hold it (the submodule in a tab of its own, or the repository that
  has it). The lock file is the one the error names, when it is the repository's own or of a submodule of it
  (`.git/modules/<name>`, nested ones too, or a `.git` folder in the submodule); else the repository's own. One of
  another worktree, of a repository that is no submodule, or a tool's file of that name is never offered. With the
  reads in process off (*Read backend*, `ctrlgit.git.inProcessReads`), that of a submodule with a `.git` folder of its
  own is offered only with the submodule open: its parent's `.gitmodules` is not read with git on the window's thread.
- **Asks**: **Remove Git Lock File**: *A Git lock file has been in this repository since <N min ago|less than a
  minute ago>: a Git command stopped midway left it behind (CtrlGit or a terminal closed while it ran), or a Git
  program outside CtrlGit is still working here. Until it is gone, every change to this repository fails.*, the path,
  *Remove it only if no other Git program is working on this repository right now.* (for a submodule's: *in a submodule
  of this repository*, *every change to that submodule fails*, *working on that submodule*); **Keep it** and **Remove
  lock file**.
- **Reads**: the modification time of the lock file the error names, or of `index.lock` and `HEAD.lock` in the Git
  directory, after the failure only; the submodules are not searched.
- **Plan**: the file is deleted (no git command).
- **Thread**: *window*: a few looks at the disk after a failure, however many submodules there are, and one delete on
  the click.
- **Danger**: Confirm, because removing the lock while another git program works can corrupt its result: asked each
  time.
- **Undo**: none (a lock file holds nothing to restore).
- **After**: *Removed <path>; try again*; the status of the failed command says *<label> failed: a Git lock file is in
  the way*.
- **Refuses**: *Could not remove the lock file: No stale Git lock file to remove.* (gone or fresh again) or the error.
- **Uses**: `app.status-message`.
- **Tested by**: `tests/interrupted_ops.rs::a_lock_file_is_stale_only_once_old_and_is_removed_on_request`,
  `interrupted_ops.rs::operation_stale_lock_file__a_submodules_lock_is_the_one_the_error_names`,
  `interrupted_ops.rs::operation_stale_lock_file__nested_submodules_and_ones_with_their_own_git_folder_count`,
  `interrupted_ops.rs::operation_stale_lock_file__a_lock_of_another_repository_or_worktree_is_never_offered`,
  `crates/ctrlgit-core/src/ops/tests.rs::operation_stale_lock_file__an_error_that_repeats_a_lock_names_it_once`,
  `app/e2e_tests/submodules.rs::operation_stale_lock_file__e2e_a_submodules_lock_is_offered_for_removal`,
  `submodules.rs::operation_stale_lock_file__e2e_nothing_is_offered_while_the_parent_repository_is_at_work`,
  `app/e2e_tests/jobs.rs::e2e_a_lock_file_left_by_an_interrupted_command_can_be_removed`.

Acceptance:

- [ ] A Continue that fails on an `index.lock` 2 minutes old says *Continue rebase failed: a Git lock file is in the
      way* and opens **Remove Git Lock File**.
- [ ] A lock file younger than 30 seconds is not offered for removal.
- [ ] **Remove lock file** deletes it and says *Removed <path>; try again*; **Keep it** leaves it.
- [ ] While a git command of CtrlGit runs in the repository, nothing is offered.
- [ ] *Update Submodule* and *Discard Submodule Changes* stopped by an old `.git/modules/<name>/index.lock` offer to
      remove that file; once it is removed, both work.
