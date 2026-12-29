# Rebase

Rewriting the branch checked out: rebasing it onto another branch or commit, the interactive rebase editor (pick,
reword, edit, squash, fixup, fixup -C, drop, exec, reorder), dropping commits from the graph, squashing a commit into
another by dragging it, and the local branches stacked on the replayed commits that move with them
(`rebase.updateRefs`). The guide describes them in
[Interactive Cherry-Pick, Rebase & Reword](../../USER_GUIDE.md#6-interactive-cherry-pick-rebase--reword),
[Dropping commits from the graph](../../USER_GUIDE.md#dropping-commits-from-the-graph),
[Pull, Merge, Rebase and Drop with git's Autostash](../../USER_GUIDE.md#pull-merge-rebase-and-drop-with-gits-autostash)
and [Cross-Branch Drag and Drop Operations](../../USER_GUIDE.md#19-cross-branch-drag-and-drop-operations). A rebase
that stops is an operation (`operation.`); cherry-picks planned in the same editor are `pick.cherry-pick`; rewording a
single commit is `commit.reword`.

### `rebase.onto` — Rebase the current branch onto another

Replays the commits of the branch checked out on top of another branch or a commit of the graph, as `git rebase
<onto>` does, moving the branches stacked on those commits along.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::rebase(root, onto, branch) -> AppResult<Vec<String>>`
  (`crates/ctrlgit-core/src/ops/replay.rs`); it returns the stacked branches that moved.
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs` (`rebase_current_onto`, `DropAction::Rebase`),
  `crates/ctrlgit-ui/src/app/graph_tab.rs` (`GraphAction::Rebase`), `crates/ctrlgit-ui/src/app/branch_tools.rs`
  (`stacked_note`, `rebase_failed`).
- **Entry points**: a local or remote branch's right-click menu **Rebase '<current>' onto '<name>'**; a commit's
  right-click menu in the graph **Rebase '<current>' onto this**; dragging a branch onto another, then **Rebase
  '<branch>' onto '<onto>'** in the drop menu; **Rebase onto '<branch>'** in the Conflict Preview dialog; the command
  palette, then the branch picked in *Rebase '<current>' onto*.
- **Commands**: `PaletteCommand::RebaseCurrentOnto` (*Git: Rebase Current Branch onto…*).
- **Offered when**: a branch is checked out and the repository has a commit; the branch menus leave it out when the
  current branch already contains the other one or is behind it (a fast-forward is offered then), the graph menu for
  a commit the branch already contains; the drop menu leaves out a branch checked out in another worktree.
- **Asks**: nothing, unless `rebase.autoStash` is on and git's autostash would delete something: **Autostash Would
  Delete Files** (**Stash Anyway** / **Cancel**).
- **Reads**: `rebase.updateRefs` and the git version (`StackedBranches::read`), the local branch tips before and
  after, to name the branches that moved.
- **Plan**: `git rebase --update-refs <onto>` (without `--update-refs` when `rebase.updateRefs` is set, or git is
  older than 2.38), with `-c rebase.instructionFormat= -c i18n.logOutputEncoding=UTF-8` (decision D34); `<onto>` is
  `refs/heads/<name>` when a tag has the same name. A drop onto a branch not checked
  out checks it out first (`branch.checkout`). Untracked files that the replayed commits track only on their way are
  moved into `.git/ctrlgit-set-aside/` before and put back after.
- **Thread**: *background*, on the repository's serial worker; cancellable from the action bar.
- **Danger**: None asked: the replayed commits get new ids, and a branch already pushed then needs a force push, as
  the status message says. Nothing uncommitted is thrown away (git refuses, or the autostash keeps it).
  A repository where the new base, or a commit replayed, has a file refuses it, as `merge.into-current`; not when the
  branch is on that base already, nor for a commit the base has under another id, which git leaves out.
- **Undo**: not by `undo.undo`: Undo refuses *Cannot undo "rebase (finish)": only a commit, an amend, a reset, a
  checkout or a drop of commits can be undone. Use Reset on a commit of the graph to move the branch.* The old tip is
  in the reflog (`reflog.show`), and `reset.to-commit` moves the branch back.
- **After**: **Rebased onto '<name>'.<stacked> The remote branch may need a force push.**, where `<stacked>` is
  *'part1', stacked on its commits, moved with them.* or *N branches stacked on its commits moved with them: 'a',
  'b'.*; from the graph **Rebased onto <short hash>.<stacked>**; from a drop **Rebased '<branch>' onto
  '<onto>'.<stacked>**. On conflicts the rebase stops (`operation.panel`).
- **Refuses**: palette: *Open a repository first*, *The repository has no commit yet*, *HEAD is not on a branch*,
  *Finish or abort the operation in progress first*; the menus of a branch and of a commit say *A merge is in progress:
  Continue or Abort it first, then rebase*. Core, the same with *Nothing was changed.* (with `rebase.autoStash` git would
  forget a merge; decision D32). A file in the rebase's way that can't be set aside, or the folder
  `.git/ctrlgit-set-aside/` that can't be written: *Nothing was rebased: 'gen/f1' is in the rebase's way, and CtrlGit could
  not set it aside in '<folder>' (<error>): git would delete it. Fix what the error says, or move it away, then rebase
  again.* In a shallow clone, two branches whose common commit is beyond where the history stops: *Nothing was rebased: commit
  abc1234 is where the history of this shallow clone stops: …* (`commit.amend`), as git would replay that commit with every
  file it has. Handler: **Rebase failed: <error>**; a set-aside file that cannot
  be put back: *The rebase finished, but …*; a `pre-rebase` hook refusal: a note with **Retry without pre-rebase**
  (`hooks.retry-without-hooks`).
- **Settings**: `ctrlgit.git.skipHooksWhenReplaying` (run without the repository's hooks); git's `rebase.updateRefs`
  (`rebase.update-refs`) and `rebase.autoStash`.
- **Uses**: `rebase.update-refs`, `merge.preview-conflicts`, `branch.checkout`, `operation.panel`,
  `hooks.retry-without-hooks`, `sync.force-push`.
- **Tested by**: `crates/ctrlgit-core/tests/state_files.rs::rebase_onto__files_set_aside_come_back_in_the_working_tree_alone`,
  `state_files.rs::rebase_onto__files_set_aside_do_not_come_back_as_git_s_own_or_as_hooks`,
  `crates/ctrlgit-core/tests/commands_ahead.rs::rebase_onto__the_list_has_one_step_for_each_commit`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::rebase_onto__follows_the_commits_git_replays_in_its_order`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::rebase_onto__with_the_merges_made_again_looks_where_each_side_starts`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::rebase_onto__refuses_a_file_where_a_repository_is_on_the_way`,
  `app/e2e_tests/rewrite.rs::e2e_rebase_local_branch_onto_remote_branch_via_dnd`,
  `app/e2e_tests/rewrite.rs::e2e_a_rebase_moves_the_stacked_branches_unless_settings_say_no`,
  `tests/stacked_branches.rs::a_rebase_moves_the_branches_stacked_on_its_commits`,
  `tests/stacked_branches.rs::a_branch_checked_out_in_another_worktree_stays`,
  `app/e2e_tests/autostash_config.rs::e2e_the_graph_menu_merge_rebase_and_fast_forward_with_autostash_ask_first`,
  `tests/ops_workflows_e2e.rs::rebase_abort_continue_and_worktree_lifecycle_are_end_to_end`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::operation_banner__nothing_else_starts_while_an_operation_is_stopped`,
  `crates/ctrlgit-core/tests/rebase_untracked_in_the_way.rs::rebase_onto__is_refused_while_an_empty_cherry_pick_is_stopped`.

Acceptance:

- [ ] With `part1` under `feature`, **Rebase 'feature' onto 'main'** runs `git rebase --update-refs main`, both
      branches end on top of `main`, and the status message says **Rebased onto 'main'. 'part1', stacked on its
      commits, moved with them. The remote branch may need a force push.**
- [ ] With `rebase.updateRefs=false`, the command has no `--update-refs` and `part1` stays where it was.
- [ ] During a merge with its conflicts resolved and `rebase.autoStash` on, the rebase is refused and the merge stays.
- [ ] With Git 2.37, no `--update-refs` is passed.
- [ ] A branch checked out in another worktree is not moved.
- [ ] Dropping `feature` on `origin/main` with `main` checked out checks out `feature`, then rebases it.
- [ ] A conflict leaves the rebase in progress, with the *Rebase in progress* banner.
- [ ] The palette command is dimmed with *Finish or abort the operation in progress first* while a merge is stopped.

### `rebase.interactive` — Interactive rebase

Plans a rewrite of the branch's commits in an editor that replaces the graph (pick, reword, edit, squash, fixup,
fixup -C, drop, a command after a commit, reorder), then runs the plan as one `git rebase -i`.

- **Kind**: Operation
- **Function**: `ctrlgit_core::interactive_rebase::run_interactive_rebase(root, target, steps) ->
  AppResult<RebaseOutcome>`, with `branch_rebase_plan(root, hashes)`, `onto_rebase_plan(root, branch, onto)`,
  `validate_rebase_steps`, `apply_autosquash` (`crates/ctrlgit-core/src/interactive_rebase.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`open_branch_rebase_editor_ext`, `open_onto_rebase_editor`,
  `start_rebase_editor`), the editor `crates/ctrlgit-ui/src/rebase_editor.rs` (`handle_keys`).
- **Entry points**: a commit's right-click menu in the graph **Interactive rebase from here...** (on a commit of the
  checked-out branch), **Edit messages of N commits...** (several commits of the branch selected: set to *Reword*),
  **Autosquash Rebase from Here...** (fixup! and squash! commits arranged); a branch's right-click menu, a drop menu
  and the palette **Interactive Rebase '<current>' onto '<name>'…**; **Review in Rebase Editor...** of the Drop
  question (`rebase.drop-commits`). In the editor: an action per row from its menu or with `P`, `R`, `E`, `S`, `F`,
  `C`, `D` on the selected rows, `Delete` / `Backspace` to drop them, `X` or **+ exec** to add a command,
  `Ctrl+↑` / `Ctrl+↓` (`⌘` on macOS) or a drag to move a row, `↑` / `↓` to move the selection, `Shift+↑` / `Shift+↓`
  and `Shift+Click` to extend it, `Ctrl+Click` to add a row; **Reset**, **Autosquash** (*Automatically arrange and
  mark fixup! and squash! commits*), **Cancel** (or `Esc`), **Start Rebase**.
- **Commands**: `PaletteCommand::InteractiveRebaseCurrentOnto` (*Git: Interactive Rebase Current Branch onto…*,
  then the branch picked in *Interactive rebase '<current>' onto*).
- **Offered when**: the graph entries for a commit of the branch checked out (greyed out with the *checking*
  reason while git is asked, far down a long history); the onto entries whenever `<branch>` has commits `<onto>`
  lacks, not for a branch checked out in another worktree; the palette as for `rebase.onto`.
- **Asks**: the plan, in the editor; then, only when git's autostash would delete something, **Autostash Would
  Delete Files**. **Start Rebase** is disabled, with the reason on hover, while the plan cannot run.
- **Reads**: the commits to list, on a thread: from the commit to `HEAD` (`branch_rebase_plan`), or the ones
  `git rebase -i <onto>` would list (`onto_rebase_plan`: those already in `<onto>` left out, as git does); whether
  some are already on a remote (header warning); before running, whether the branch or `<onto>` moved since.
- **Plan**: `git rebase -i --autostash [--update-refs] <base>` (`--root` from the first commit, `<onto tip>` for an
  onto plan), with `GIT_SEQUENCE_EDITOR=cp '<todo>'` and `GIT_EDITOR=true`; the todo is written in
  `.git/ctrlgit-rebase/` with the lines `pick`, `squash`, `fixup`, `fixup -C`, `edit`, `drop`, `exec <command>`,
  `update-ref refs/heads/<stacked>` after a stacked branch's commit and its fixups; a reword is `pick` then `exec git
  commit --amend --allow-empty --cleanup=whitespace --no-verify -F '<message file>'`. An onto plan whose branch is
  not checked out checks it out first (header *Checks out '<branch>' first.*).
- **Thread**: *background* (the plan read with `read_then`, the run on the repository's serial worker, cancellable).
- **Danger**: Confirm, because commits are rewritten and dropped ones leave the branch: the plan is shown and
  started explicitly, the header counts *N commits will be dropped* and warns *Some of these commits are already on
  a remote: the branch will need a force push.* A
  repository where a commit of the plan has a file refuses it, as `merge.into-current`: those dropped do not count, nor
  the first ones left as they are, which git does not apply again.
- **Undo**: not by `undo.undo` (the last entry is a rebase: *Cannot undo "rebase (finish)" …*); the old tip is in the
  reflog. A plan that stops can be aborted (`operation.abort`).
- **After**: **Interactive rebase completed.<stacked>**; for an *Edit*: **Stopped at <short hash> to edit it: amend
  the commit (or commit more), then Continue**; a conflict or a failing `exec` stops it like any rebase
  (`operation.panel`), and the remaining rewords and commands still run after **Continue Rebase**, without a question: which
  commands were typed is remembered until the rebase ends (`rebase-commands.json`, D33). When putting the
  autostash back clashes, the status says the commits were rewritten and the changes are also kept in the stash.
- **Refuses**: palette: *Open a repository first*, *The repository has no commit yet*, *HEAD is not on a branch*,
  *Finish or abort the operation in progress first*. Before the editor opens: **Cannot rebase: <error>** /
  **Cannot rebase '<branch>' onto '<onto>': <error>**, the error being *Commit <short hash> is where the history of this
  shallow clone stops: …* (`commit.amend`; onto another branch it is said at Start, before anything is checked out, unless
  that commit is set to *Drop*), *Nothing to rebase: '<onto>' already has every
  commit of '<branch>'.*, *Commit <short hash> is a merge bringing commits '<onto>' lacks: an interactive rebase
  would flatten it. Merge '<onto>' instead, or rebase from a commit after the merge.*, *Commit <short hash> is a
  merge; merges cannot be replayed in an interactive rebase.*, *Commit <short hash> is not part of '<branch>', so it
  cannot be rebased from here.*, *'<branch>' is checked out in the worktree at '<folder>': rebase it there.*,
  *'<onto>' does not exist.*, *Check out a branch to rebase it.* Start disabled: *The oldest commit cannot be squashed
  or fixed up: there is no earlier commit to combine it with.*, *A reworded commit needs a message.*, *A command to run
  must fit on one line.* At Start: *Finish or abort the operation in progress first.*, *The branch changed since this
  plan was made: some of its commits are no longer on the branch. Open the editor again.* (or *…: N commit(s) on it
  are not in the plan and would be dropped. Open the editor again.*), *Nothing was rebased: '<branch>' is no longer
  checked out. Check it out and rebase again.*, *'<onto>' moved since this plan was made. Open the editor again.*,
  *'<onto>' no longer exists. Open the editor again.*; a failure: **Interactive rebase failed: <error>**.
- **Settings**: `ctrlgit.git.skipHooksWhenReplaying`; git's `rebase.updateRefs`.
- **Uses**: `rebase.update-refs`, `operation.continue-operation`, `operation.abort`, `commit.reword`,
  `hooks.retry-without-hooks`, `sync.force-push`.
- **Tested by**: `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::rebase_interactive__looks_at_every_commit_from_the_first`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::rebase_interactive__refuses_a_commit_with_a_file_where_a_repository_is`,
  `tests/ops_workflows_e2e.rs::interactive_rebase_fixes_up_stops_to_edit_and_runs_commands`,
  `tests/ops_workflows_e2e.rs::interactive_rebase_stops_on_a_conflict_and_finishes_rewording_after_continue`,
  `tests/interactive_rebase_onto.rs::the_plan_lists_the_commits_git_rebase_i_lists_without_checking_the_branch_out`,
  `tests/interactive_rebase_onto.rs::a_plan_that_no_longer_fits_changes_nothing`,
  `app/e2e_tests/rewrite.rs::e2e_the_palette_rebases_the_current_branch_interactively_onto_a_branch`,
  `app/e2e_tests/rewrite.rs::e2e_a_plan_made_before_the_branch_changed_is_not_applied`.

Acceptance:

- [ ] From **Interactive rebase from here...** on the third commit, setting the newest to *Fixup* (`F`) and the
      middle one to *Edit* (`E`) runs one `git rebase -i --autostash <parent>` that stops with **Stopped at <hash> to
      edit it: amend the commit (or commit more), then Continue**.
- [ ] A *Reword* with a new message ends with that message on the commit and the same files.
- [ ] `X` with `cargo test` adds an `exec cargo test` line after that commit; a failing command stops the rebase.
- [ ] Setting the bottom row to *Squash* disables **Start Rebase** with *The oldest commit cannot be squashed or fixed
      up: there is no earlier commit to combine it with.*
- [ ] A commit added to the branch after the editor opened makes **Start Rebase** change nothing and say *… would be
      dropped. Open the editor again.*
- [ ] **Interactive Rebase 'feature' onto 'main'…** lists only the commits of `feature` that `main` lacks, without
      checking anything out until **Start Rebase**.
- [ ] A range with a merge commit is refused before the editor opens.
- [ ] `Esc` closes the editor and changes nothing.

### `rebase.drop-commits` — Drop commits from the branch

Takes one or several commits out of the branch checked out, from the graph, as `git rebase -i` with `drop` does, after
a question that says what happens.

- **Kind**: Operation
- **Function**: `ctrlgit_core::interactive_rebase::drop_plan(root, hashes) -> AppResult<DropPlan>` and
  `drop_planned(root, plan) -> AppResult<RebaseOutcome>` (`crates/ctrlgit-core/src/interactive_rebase.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`request_drop_commits`), `crates/ctrlgit-ui/src/app/prompt_modal.rs`
  (`PromptModal::DropCommits`), the graph menu in `crates/ctrlgit-ui/src/graph/canvas.rs`.
- **Entry points**: select commits in the graph (`Ctrl+Click` for several) and press `Delete` (`⌫` on macOS) while
  the graph has the keys; a commit's right-click menu **Drop Commit...** / **Drop N Commits...** (shortcut `Delete`,
  hover *Remove from the branch: the commits after get new ids (git rebase -i with drop). Asks first; Undo puts them
  back*); the command palette.
- **Commands**: `PaletteCommand::DropSelectedCommits` (*Git: Drop Selected Commits…*, shortcut Delete).
- **Offered when**: the selected commits are all on the branch checked out and none is a merge; the menu entry is
  greyed out with *The working tree row is selected: select only commits*, *Some selected commits are not on
  '<branch>': select only commits of the branch checked out* or *A merge commit can't be dropped: revert it instead*.
- **Asks**: **Drop Commit** / **Drop Commits**: *Remove this commit from '<branch>'?* (*these N commits*), the
  commits (hash and subject, eight rows in view), then *Nothing comes after it: '<branch>' moves back to <short hash>
  (git reset --keep).* or *The N commit(s) after them are replayed and get new ids; their changes stay. A conflict
  stops the drop, to resolve or abort.*, *Already on a remote branch: '<branch>' will need a force push afterwards.*,
  what happens to uncommitted changes, the hooks that run, and *Undo puts it back on '<branch>'.* Buttons **Cancel**
  (or `Esc`), **Drop Commit** / **Drop N Commits**, **Review in Rebase Editor...** (`rebase.interactive` with them set
  to *Drop*). When the commits are replayed and git's autostash would delete something, **Autostash Would Delete
  Files** follows.
- **Reads**: the plan, on a thread (`read_once_then`): the branch, the commits after the oldest dropped, merges among
  or after them, whether the oldest is on a remote branch (`git branch -r --contains <oldest>`).
- **Plan**: nothing after them: `git reset --keep <base>` with `GIT_REFLOG_ACTION=ctrlgit-drop`, then `git update-ref
  -m ctrlgit-drop <stacked ref> <base> <old>` for each stacked branch; otherwise `git rebase -i --autostash
  [--update-refs] <base>` (or `--root`) with `drop` lines, `GIT_REFLOG_ACTION=ctrlgit-drop`, and a marker in
  `rebase-merge/` so a stop is shown as a drop.
- **Thread**: *background* (plan read on a thread; the run on the repository's serial worker, cancellable).
- **Danger**: Confirm, because the commits leave the branch and the later ones get new ids: always asked, with no
  setting to turn the question off.
- **Undo**: `undo.undo` puts the commits back (`git reset --keep` to the tip before the drop, the stacked branches the
  drop moved put back with `git update-ref`), also after a drop that stopped and was continued or skipped to its end;
  refused, changing nothing, when uncommitted changes touch the files it would change back. `undo.redo` drops them
  again.
- **After**: **Dropped 1 commit from '<branch>'.<stacked>** (*Dropped N commits …*); the selection goes to the commit
  now where the dropped ones were, worked out on the rows shown before the drop, also when a refresh lands in the
  middle of the rebase; a stop on a conflict shows *Drop
  in progress* and the *Drop Conflicts* panel with **Continue Drop** / **Abort Drop**.
- **Refuses**: palette: *The repository has no commit yet*, *HEAD is not on a branch*, *Finish or abort the operation
  in progress first*, *Resolve or undo the conflicts first*, *The working tree row is selected: select only commits*,
  *Select the commits to drop in the graph first*, *A selected commit is not on the branch checked out*. Handler:
  *Select the commits to drop in the graph first*; *Nothing was dropped: answer the dialog open first, then drop
  again*; **Cannot drop: <reason>** with *Commit <short hash> is where the history of this shallow clone stops: …*
  (`commit.amend`: the drop would cut the branch there), *No commit is selected.*, *A <operation> is in progress: finish or abort it
  before dropping commits.*, *Some files are in conflict: resolve or undo the conflicts first, then drop the
  commits.*, *Check out a branch to drop commits from it.*, *Commit <short hash> is not part of '<branch>', so it
  cannot be dropped from here.*, *Commit <short hash> is a merge: dropping a merge is not offered. Revert it instead,
  which undoes what it brought and keeps the history.*, *Commit <short hash> after the commits to drop is a merge:
  dropping them would replay it and could change what it resolved. Revert them instead, which keeps the history.*,
  *Dropping every commit of '<branch>' would leave it with none.*; at the run: *Nothing was dropped: '<branch>'
  changed since the question (now '<branch>' at <short hash>). Ask again.*, *Nothing was dropped: your uncommitted
  changes, or untracked files, are in the way of files these commits change, and the reset would lose them. Commit,
  stash or move them first. (…)*; a failure: **Drop failed: <error>**.
- **Settings**: `ctrlgit.git.skipHooksWhenReplaying`; git's `rebase.updateRefs`.
- **Uses**: `rebase.interactive`, `rebase.update-refs`, `undo.undo`, `operation.panel`, `hooks.retry-without-hooks`.
- **Tested by**: `tests/drop_commits.rs::a_commit_in_the_middle_is_dropped_and_the_ones_after_keep_their_files`,
  `tests/shallow_cut.rs::rebase_drop_commits__the_commit_a_shallow_clone_stops_at_is_refused`,
  `app/e2e_tests/rewrite.rs::rebase_drop_commits__a_refresh_in_the_middle_keeps_the_selection_in_its_place`,
  `tests/drop_commits.rs::the_last_commit_is_dropped_with_a_reset_that_keeps_uncommitted_changes`,
  `tests/drop_commits.rs::a_merge_in_the_range_or_selected_is_refused_never_flattened`,
  `tests/drop_commits.rs::a_drop_answered_after_the_branch_changed_is_refused`,
  `app/e2e_tests/rewrite.rs::e2e_commits_dropped_from_the_commit_menu_ask_first_and_undo_puts_them_back`,
  `app/e2e_tests/rewrite.rs::e2e_delete_drops_commits_only_when_the_graph_has_the_keys`,
  `tests/drop_commits.rs::rebase_drop_commits__a_stacked_branch_a_rebase_moves_in_another_worktree_stays`.

Acceptance:

- [ ] Dropping the middle of three commits asks first, then leaves the branch with two commits whose files lack only
      what the dropped one changed.
- [ ] Dropping the last commit runs `git reset --keep <parent>` and keeps uncommitted changes.
- [ ] A merge selected, or a merge after the oldest selected commit, is refused with its sentence and nothing moves.
- [ ] `Delete` while typing in the commit message, or after a click in the sidebar, drops nothing.
- [ ] A drop answered after the branch moved says *Nothing was dropped: … Ask again.*
- [ ] `Ctrl+Z` after the drop puts the commits back and says *Undid the drop: the branch is back at <short hash>*;
      `Ctrl+Y` drops them again.
- [ ] The palette command is dimmed with *Resolve or undo the conflicts first* while a stash apply left conflicts.
- [ ] A branch stacked on the commits dropped that a rebase with `--update-refs` in another worktree moves at its end
      stays where it is.

### `rebase.squash-commits` — Squash a commit into another by dragging it

Combines a commit into another of the branch by dragging its dot onto the other commit's dot in the graph, keeping
both messages (squash) or only the target's (fixup). The guide does not describe it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::interactive_rebase::instant_squash_or_fixup(root, source, target, is_fixup) ->
  AppResult<RebaseOutcome>` (`crates/ctrlgit-core/src/interactive_rebase.rs`).
- **Implemented in**: the drag in `crates/ctrlgit-ui/src/graph/canvas.rs` (`GraphAction::CommitDropped`),
  `crates/ctrlgit-ui/src/app/graph_tab.rs`, the dialog `PromptModal::CommitDropAction` in
  `crates/ctrlgit-ui/src/app/prompt_modal.rs`.
- **Entry points**: drag a commit's dot onto another commit's dot in the graph (not the WIP row).
- **Asks**: **Combine Commits (Squash / Fixup)**: *Drag & Drop Commit Melding*, *Choose how to combine the dropped
  commit into the target commit:*, the **Source:** and **Target:** commits, buttons **Squash (Combine Messages)**,
  **Fixup (Keep Target Message)**, **Cancel**; then **Autostash Would Delete Files** only when git's autostash would
  delete something.
- **Reads**: the commits from the older of the two to `HEAD` (`branch_rebase_plan`).
- **Plan**: `git rebase -i --autostash [--update-refs] <base>` whose todo moves the dragged commit right after the
  target as `squash` (or `fixup`), every other commit `pick`.
- **Thread**: *background*, on the repository's serial worker.
- **Danger**: Confirm, because the commits from the older one to `HEAD` are rewritten; the dialog does not say that a
  branch already pushed will need a force push.
- **Undo**: not by `undo.undo` (a rebase).
- **After**: **Squashed commit <source> into <target>** / **Fixed up commit <source> into <target>**.
- **Refuses**: **Squash failed: <error>** / **Fixup failed: <error>**, with *Cannot squash a commit into itself.*,
  *Commit <short hash> is not part of '<branch>', so it cannot be rebased from here.*, *Commit <short hash> is a
  merge; merges cannot be replayed in an interactive rebase.*, *Finish or abort the operation in progress first.*
- **Settings**: `ctrlgit.git.skipHooksWhenReplaying`.
- **Uses**: `rebase.interactive`.
- **Tested by**: `app/e2e_tests/rewrite.rs::e2e_a_commit_dropped_on_another_is_squashed_or_fixed_up_only_when_chosen`,
  `app/e2e_tests/rewrite.rs::e2e_instant_squash_and_autosquash`.

Acceptance:

- [ ] Dropping a commit's dot on another opens **Combine Commits (Squash / Fixup)** and runs nothing until a button
      is chosen.
- [ ] **Fixup (Keep Target Message)** leaves one commit with both changes and the target's message.
- [ ] **Squash (Combine Messages)** leaves one commit whose message holds both messages.
- [ ] **Cancel** leaves the branch as it was.

### `rebase.update-refs` — Choose whether a rebase moves the stacked branches

Sets `rebase.updateRefs` for this repository or for every repository, which decides whether a rebase moves the local
branches pointing at the commits it replays, as `git rebase --update-refs` does.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::get_rebase_update_refs(root, global) -> Option<bool>` and
  `ctrlgit_core::ops::set_rebase_update_refs(root, global, value) -> AppResult<()>`
  (`crates/ctrlgit-core/src/ops/replay.rs`); `StackedBranches::read` decides for each rebase.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/git.rs` (`render_update_refs_card`).
- **Entry points**: **Settings → Git & Identity → Stacked Branches on Rebase (rebase.updateRefs)** (*A rebase moves
  the branches stacked on the commits it replays (git rebase --update-refs, Git 2.38 or newer)*): **This
  repository:** and **All repositories (--global):**, each **Not set**, **true**, **false**.
- **Offered when**: always for the global row; the repository row when a repository is open.
- **Reads**: `git config --local --type=bool --get rebase.updateRefs` and `git config --global --type=bool --get
  rebase.updateRefs`; the git version, for the note *This Git is X.Y: stacked branches move from Git 2.38 on; until
  then they stay where they are*.
- **Plan**: `git config --local|--global --type=bool rebase.updateRefs true|false`; **Not set**: `git config
  --local|--global --unset rebase.updateRefs` (only when it is set).
- **Thread**: *background*: the card's reads run with the other git settings of the page and the git version, together
  on a thread, when the card is first drawn for a repository and after each change (*Reading git's configuration…*
  until then); the write is a job of the repository's queue, the choice shown at once.
- **Danger**: None.
- **Undo**: by choosing the previous value again.
- **After**: *rebase.updateRefs in this repository set to true* / *rebase.updateRefs globally removed*; the rows show
  the new value. The rule applied to every rebase (`rebase.onto`, `rebase.interactive`, `rebase.drop-commits`): set
  to `true`, git moves them; `false`, they stay; not set, CtrlGit passes `--update-refs` (or writes `update-ref`
  lines) on Git 2.38 or newer. Never for commits cherry-picked onto `HEAD`, nor for a branch checked out in another
  worktree.
- **Refuses**: *Could not change rebase.updateRefs: <error>*.
- **Uses**: `rebase.onto`, `rebase.interactive`, `rebase.drop-commits`.
- **Tested by**: `tests/stacked_branches.rs::an_old_git_or_the_setting_keeps_them`,
  `tests/stacked_branches.rs::an_interactive_rebase_moves_them_after_their_fixups`,
  `app/e2e_tests/rewrite.rs::e2e_a_rebase_moves_the_stacked_branches_unless_settings_say_no`,
  `app/e2e_tests/window_thread.rs::settings_open__e2e_every_page_and_the_search_run_no_git_on_the_window_thread`.

Acceptance:

- [ ] Choosing **false** for **This repository:** runs `git config --local --type=bool rebase.updateRefs false` and
      says *rebase.updateRefs in this repository set to false*; a rebase then leaves `part1` where it was.
- [ ] Choosing **Not set** removes the key from `.git/config`.
- [ ] With Git 2.37 the card shows *This Git is 2.37: stacked branches move from Git 2.38 on; until then they stay
      where they are*.
- [ ] A cherry-pick of commits onto `HEAD` never moves another branch, whatever the setting.
