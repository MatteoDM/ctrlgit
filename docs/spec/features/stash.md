# Stashes

Saving the working changes aside and bringing them back: the stash rows of the graph and the STASHES section of the
sidebar, the stash shown in the inspector, saving (everything, the staged changes only, chosen files), applying and
popping, applying one file, dropping one or several, clearing, creating a branch from a stash, exporting one as a
patch, and taking back an apply that git left in conflict. The guide describes them in
[Stash Operations & Management](../../USER_GUIDE.md#5-stash-operations--management), with the conflicts of an apply in
[Merge and Stash Conflict Resolution](../../USER_GUIDE.md#merge-and-stash-conflict-resolution) and dropped stashes found
again in [Lost commits and dropped stashes](../../USER_GUIDE.md#lost-commits-and-dropped-stashes) (`reflog.lost-commits`).

CtrlGit has no command to rename a stash (a `git stash store` of the same commit with a new message), and its Stash
Changes dialog has no *keep index* option (`git stash push --keep-index`): neither is built, and the guide promises
neither. The autostash of a checkout, pull, merge, rebase or drop is the glossary's *autostash*, described with those
actions; the stashes it leaves in the list are ordinary stashes here.

### `stash.autostash-left` — Changes a stopped pull or merge left aside

Uncommitted changes that git had set aside before a pull or a merge (its own autostash, `MERGE_AUTOSTASH`) and never put
back, as it was stopped before it began: no list shows them. CtrlGit says so and puts them in the list of stashes.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::list_the_autostash(root) -> AppResult<()>`
  (`crates/ctrlgit-core/src/ops/hidden_autostash.rs`).
- **Implemented in**: `CtrlGitApp::render_hidden_autostash_note` (`crates/ctrlgit-ui/src/app/hidden_autostash.rs`), from
  `RepoState::changes_set_aside`.
- **Entry points**: the note above the graph, *A pull or a merge was stopped here, and your uncommitted changes are set
  aside, in no list*, with **Put Them in the Stash List**. A pull or a merge of CtrlGit's that fails brings them back by
  itself (`sync.pull`): the note is for one of a terminal's, or for a CtrlGit closed or killed meanwhile.
- **Offered when**: `MERGE_AUTOSTASH` is there with no operation in progress, and nothing of CtrlGit's runs in the
  repository. After a squash merge too, whose commit puts them back by itself, as the note says. Not seen with the
  *reftable* format, where it is no file.
- **Reads**: one look at a file of the Git directory at each refresh: no git process.
- **Plan**: `git merge --quit`, git's own way (the same from 2.35 to 2.56).
- **Thread**: background, as a queued job.
- **Danger**: None: no file is touched. A pull running in a terminal looks the same, so nothing is done without the click.
- **Undo**: not by Undo; `stash.apply` brings the changes back.
- **After**: *Your uncommitted changes are in the stash list (its 'autostash' entry): apply it to have them back*.
- **Refuses**: *Nothing was put in the stash list: no changes are set aside any more, or a merge is in progress and puts
  them back when it ends.*
- **Uses**: `sync.pull`, `merge.into-current`, `stash.apply`.
- **Tested by**: `crates/ctrlgit-core/tests/hidden_autostash.rs::sync_pull__is_refused_over_changes_still_set_aside`,
  `crates/ctrlgit-ui/src/app/e2e_tests/hidden_autostash.rs::stash_autostash_left__e2e_is_said_on_opening_and_put_in_the_list`,
  `hidden_autostash.rs::stash_autostash_left__e2e_is_not_said_while_a_merge_waits`.

Acceptance:

- [ ] Opening a repository with `MERGE_AUTOSTASH` and no merge shows the note; its button puts that very commit at
      `stash@{0}` and the note goes.
- [ ] With a merge in progress and its autostash, there is no note.

### `stash.list` — Stash rows and the STASHES section

Shows every stash: as a dashed purple branch off the commit it was saved on in the graph, and as a row of the STASHES
section of the sidebar, each with the menu of what can be done to it.

- **Kind**: View
- **Function**: `crates/ctrlgit-ui/src/sidebar/mod.rs` (the STASHES section of the Refs tab),
  `crates/ctrlgit-ui/src/graph/canvas.rs` (the stash rows and their right-click menu), `graph/lanes.rs`
  (`GraphRowLayout::is_stash`: a stash's lane is dashed and leaves its base commit only, its first parent).
- **Implemented in**: `CtrlGitApp::handle_sidebar_action` (`app/actions.rs`, `SidebarAction::ApplyStash`, `PopStash`,
  `DropStash`, `DropStashes`, `BranchFromStashPrompt`, `ExportStashPatch`, `StashPrompt`, `ClearStashes`,
  `UndoStashApply`, `FindLostCommits`) and the `GraphAction` arms of `app/graph_tab.rs`.
- **Entry points**: the sidebar's **STASHES** section (its count, its **+** *Stash changes...*, its eye *Hide all
  stashes in graph*); each row's eye; each row's right-click menu, under *Stash: stash@{N}* and its message: *Apply
  Stash*, *Pop Stash*, *Undo Stash Apply…* (only on the stash applied in conflict), *Branch from Stash…*, *Export Stash
  as Patch…*, then *Hide Stash 'stash@{N}' in Graph* and last, in red, *Drop Stash…*; under the list **Clear All
  Stashes…** and **Find dropped stashes**. A stash row of the graph: its right-click menu starts with *Stash:
  stash@{N}*, *Apply Stash*, *Pop Stash*, *Branch from Stash…*, *Export Stash as Patch…*, offers *Open First Changed
  File of the Stash*, and ends with *Hide Stash 'stash@{N}' in Graph* and *Drop Stash…* (interface review 0.33, X3). `Ctrl+Click` and `Shift+Click` pick several rows
  of the sidebar (`stash.drop`); `Esc` drops the picks.
- **Reads**: the stash list with the repository's state, on the refresh's thread: in-process from the reflog of
  `refs/stash` (`git::inproc_state::stash_output`), else `git stash list -z --format=<STASH_FORMAT>`, parsed by
  `git::parse::parse_stashes`. Nothing is read per frame. With the file of `refs/stash` damaged, or its log
  (`logs/refs/stash`, the list itself) missing, empty, not to be opened or damaged, its last line alone too, git lists
  fewer stashes or none and says nothing: when the first listed is not the commit of `refs/stash` the stashes are unread
  (`head::stash_list_lost`): *Can't read the stashes* (`repo.unread-part`), with the commit of the last one and the way
  out (`git stash clear`, then *Find dropped stashes*), and the ones last read stay. A new stash is refused where the list
  ends in the middle of a line, as git would list it nowhere (`head::refuse_a_stash_list_cut`). Not in the mirror of another repository (`remote.<name>.mirror`), which has its last
  stash and never had its list.
- **After**: opened with a checkout's autostash first in the list (CtrlGit was closed before it applied it again), the
  status bar names it once: *A stash CtrlGit made for a checkout is still in the list, …: if your changes of then are not
  in the files, apply it*.
- **Thread**: window, drawing what the refresh read; rows are hand-painted, one per stash.
- **Settings**: the hidden stashes are the graph's hidden refs (`graph.hide-ref`).
- **Uses**: `graph.show`, `graph.hide-ref`, `stash.show`, `stash.apply`, `stash.pop`, `stash.drop`, `stash.clear`,
  `stash.branch`, `stash.export-patch`, `stash.undo-apply`, `reflog.lost-commits`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_individual_tag_and_stash_muting`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_single_tags_and_stashes_show_again_after_hide_all`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_stash_and_its_files_are_named_where_they_are_shown`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::flowb_an_autostash_with_the_message_of_another_stash_is_told_apart`,
  `ctrlgit-core/tests/test_stash_ops.rs::solo_mode_shows_the_stashes_made_on_its_history`,
  `ctrlgit-core/tests/test_stash_ops.rs::an_autostash_kept_is_named_by_its_id_beside_one_with_the_same_message`,
  `ctrlgit-ui/src/app/e2e_tests/half_done.rs::stash_list__e2e_an_autostash_left_by_a_closed_ctrlgit_is_said_on_opening`,
  `crates/ctrlgit-ui/src/app/e2e_tests/unread.rs::stash_list__e2e_a_damaged_list_is_said_and_forgets_no_stash`,
  `crates/ctrlgit-core/tests/unread_parts.rs::stash_list__the_mirror_of_a_repository_has_no_list_to_miss`,
  `unread_parts.rs::stash_list__the_way_out_of_a_damaged_list_finds_every_stash`,
  `unread_parts.rs::stash_pop__a_stash_saved_after_the_damage_is_not_taken_for_the_one_picked`,
  `unread_parts.rs::branch_checkout__a_list_of_stashes_cut_short_keeps_the_changes_in_the_files`.

Acceptance:

- [ ] A stash saved with the message `wip` on `main` shows in the sidebar as `wip`, followed in a dimmer grey by
      `On main` (`types::split_stash_message`), and its graph row is drawn dashed from the commit it was saved on.
- [ ] Two stashes whose titles are the same each show the first 7 characters of their commit's id at the right end of
      their sidebar row; a stash with a title of its own shows none.
- [ ] The tooltip of a sidebar row reads `stash@{N} (<7-char id>): <message>` followed by *Ctrl+click or Shift+click to
      pick several, then Delete to drop them*.
- [ ] With no stash, the section says *No stashes* and **Clear All Stashes…** is disabled.
- [ ] Clicking a row's eye hides that stash from the graph only; the sidebar row stays, dimmed, with *Stash
      'stash@{N}' is hidden in graph. Click to unhide.* on its eye.
- [ ] *Undo Stash Apply…* is in a row's menu only for the stash CtrlGit applied in conflict, while `HEAD` is the commit
      it was applied on.

### `stash.show` — The stash in the inspector

Shows what a stash holds when its row is clicked: its header with the actions, the commit it was saved on, its changed
files and, apart, the files that were untracked when it was saved.

- **Kind**: View
- **Function**: `crates/ctrlgit-ui/src/inspector/commit_info.rs` (the header, *Saved on*, *Changes*),
  `inspector/mod.rs` (*Untracked Files (N)*), `inspector/file_tree.rs` (a file's menu, *Apply This File from Stash*).
- **Implemented in**: the `InspectorAction::ApplyStash`, `PopStash`, `DropStash`, `BranchFromStash` and
  `ApplyStashFile` arms of `app/graph_tab.rs`.
- **Entry points**: a click on a stash's row in the sidebar or the graph; *Open First Changed File of the Stash* in a stash row's
  menu; *Open First Changed File* in the WIP row's *Stashes (N)* submenu.
- **Reads**: the stash's commit as any commit (`graph.select-commit`): its files against its first parent, and the
  untracked files of its third parent (`git stash -u`), on a thread.
- **Thread**: background read; the window draws what came back.
- **Uses**: `graph.select-commit`, `diff.show`, `stash.apply`, `stash.pop`, `stash.drop`, `stash.branch`,
  `stash.apply-file`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_stash_of_only_untracked_files_lists_shows_and_applies_them`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_stash_and_its_files_are_named_where_they_are_shown`,
  `ctrlgit-core/src/types.rs::a_stash_untracked_file_is_told_apart_from_a_change_to_the_same_path`.

Acceptance:

- [ ] Clicking a stash shows its header named `stash@{N}` (the message on hover) with **Apply**, **Pop**, *Branch from
      stash* and *Drop*, and *Saved on* followed by the 7-character id of its first parent only.
- [ ] A stash saved with `git stash -u` that holds a new file `n.txt` lists it under *Untracked Files (1)*, not among
      its changed files.
- [ ] The stash's row in the sidebar stays highlighted while it is shown in the inspector.

### `stash.save` — Stash the working changes

Sets the uncommitted changes aside in a new stash and puts the working tree back to `HEAD`: in one click (quick stash),
or from the Stash Changes dialog with a message and the choice of including the untracked files.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stash_push(root, None, false, Some(message)) -> AppResult<()>` and
  `ctrlgit_core::ops::stash_push_with_options(root, None, false, include_untracked, message) -> AppResult<()>`; before
  them `ops::stash_preview(root, include_untracked, nothing_done) -> AppResult<WorkingTreePreview>` and, for a list
  that may be older than the disk, `ops::stash_saves_something(root, include_untracked) -> AppResult<bool>`; after
  *Stash Anyway*, `ops::stash_asked(root, include_untracked, shown, nothing_done) -> AppResult<Vec<String>>`.
- **Implemented in**: `CtrlGitApp::quick_stash` and `ask_git_autostash_then` (`app/git_autostash.rs`, with
  `GitAutostashRun::stash`), `stash_save_run` and `stash_save_job` (`app.rs`); the dialog `PromptModal::StashSave`
  (`app/prompt_modal.rs`); the question `PromptModal::GitAutostashConfirm`.
- **Entry points**: the action bar's **Stash** (a click is a quick stash; right-click: *Quick Stash (Include
  Untracked)*, *Stash Changes…*); the WIP row's menu: *Quick Stash (Include Untracked)*, *Stash Changes…*; the **+** of
  the sidebar's STASHES (*Stash changes...*); the command palette.
- **Commands**: `PaletteCommand::StashSave`
- **Offered when**: the working tree has changes of its own (`RepoState::own_changes`, a submodule's inner work does
  not count); otherwise the toolbar button is disabled with *Working tree is clean: nothing to stash*. Off while a
  merge, rebase, cherry-pick, revert or patch is stopped (never for a bisect, nor between two commits of a series of
  cherry-picks or reverts, `ops::between_two_picks`, nor at a stop of a rebase whose commit is in the branch, as an `edit`,
  `ops::step_applied`), with *A merge is in progress: Continue or
  Abort it first, then stash* (decision D32).
- **Asks**: the dialog **Stash Changes**: *Stash Message (optional):* (empty), *Staged changes only (--staged)* (off,
  see `stash.save-staged`), *Include untracked files (--include-untracked)* (on); **Save Stash** or `Enter`. Then, only
  when the reset that ends the stash would delete files it does not save, **Stash Would Delete Files** naming them:
  **Stash Anyway** or **Cancel**.
- **Reads**: the files in conflict, in-process (`get_unresolved_conflict_paths`); the latest stash before and after
  (in-process `refs/stash`, else `git stash list -1 --format=%H`); what the reset would delete (`stash_preview`, the
  working tree's guard: two git commands on a thread, and one more per folder standing where the index has a file,
  whose ignored files are listed one by one: `--directory` lists none when the `.gitignore` names the folder itself,
  as `gen/`).
- **Plan**:
  - quick stash: `git stash push --include-untracked -m "CtrlGit quick stash"`;
  - the dialog: `git stash push [--include-untracked] [-m <message>]`;
  - with a list that may be stale, first `git status --porcelain -z --ignore-submodules=all
    --untracked-files=normal` (`--untracked-files=no` without untracked files).
- **Thread**: background: the read of what would be deleted on a thread (`read_then_in`), the quick stash in
  `run_git_action_async` (cancellable), the dialog's stash as a queued job of the repository.
- **Danger**: Confirm, because the reset after the stash deletes ignored files where the last commit has a file, the
  untracked ones too without *Include untracked*, the changes of a file marked *Assume Unchanged*, and with *Include
  untracked* a file whose name git keeps in no stash (`ops::git_refuses_the_name`: `aux.h`, `com1.log` on Windows,
  `git~1` everywhere), lost with the bin on too, which the question says: asked only then.
  *Stash Anyway* puts those files in the bin first when `ctrlgit.discard.moveToTrash` is on; with *Include untracked*,
  of such a folder only its ignored files (`git ls-files --others --ignored --directory`, a folder all ignored as one;
  file by file when git lists nothing there, a `.gitignore` naming the folder itself): its untracked files go into the
  stash, as `git stash -u` saves them (applying that stash while the file is back puts back its changes to tracked
  files, then fails on the folder's files and keeps the stash).
- **Undo**: not by `undo.undo`: a stash writes `reset: moving to HEAD`, which Undo passes over. `stash.pop` brings the
  changes back.
- **After**: the status bar says *Stash completed* (quick stash) or *Saved changes to stash* (dialog); `HEAD` is
  selected.
- **Refuses**: palette: "The working tree is clean", *Finish or abort the operation in progress first*. Before git, any
  stash (all, staged only, chosen files) while an operation is stopped, but where **Offered when** lets it run: *A merge is in progress: Continue or Abort it
  first, then stash. Nothing was changed.* With files in conflict and no operation: "Cannot stash while N file(s) have unresolved
  conflicts. Resolve or abort the current operation first."; a Git repository the reset would delete: the dialog
  **Stash Can't Run**, starting with "Nothing was stashed". After git: "Git reported success but did not create a
  stash; there may be no stashable changes."; a stash saved but files not cleaned (a file in use, *Cancel*):
  the partly-done message of `ops::stash_saved_but_not_cleaned`, so a retry does not stash twice, which says that
  what was saved is whole only in the stash (`ops::IN_THE_STASH`), and only for a stash of everything, untracked files too,
  that what is left in the files may be discarded before applying it. A second action while one runs: "A
  Git operation is already running".
- **Settings**: `ctrlgit.scm.stashButtons` (*Show Stash and Pop*: the **Stash** and **Pop** buttons),
  `ctrlgit.discard.moveToTrash`.
- **Uses**: `changes.show`, `stash.save-staged`, `stash.save-files`, `stash.pop`.
- **Tested by**: `crates/ctrlgit-core/tests/reftable.rs::stash_save__in_a_reftable_repository_is_done_and_listed`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::stash_save__is_refused_at_a_reword_in_conflict_at_the_root`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::stash_save__runs_at_an_edit_stop_and_the_rebase_goes_on`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::stash_save__puts_the_rest_of_a_split_commit_aside_and_back`,
  `app/e2e_tests/stopped_operation.rs::stash_save__e2e_runs_at_an_edit_stop_and_continue_ends_the_rebase`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_toolbar_stash_then_pop_restores_the_change`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_sidebar_stash_with_message_saves_a_named_stash`,
  `ctrlgit-core/tests/git_autostash.rs::stash_save__an_ignored_folder_its_gitignore_names_where_the_commit_has_a_file_is_asked_about`,
  `ctrlgit-core/tests/git_autostash.rs::stash_save__stash_anyway_bins_only_the_ignored_files_of_a_folder_where_the_commit_has_a_file`,
  `ctrlgit-ui/src/app/e2e_tests/autostash.rs::e2e_a_stash_that_would_lose_an_assume_unchanged_change_asks_first`,
  `ctrlgit-ui/src/app/e2e_tests/autostash.rs::e2e_a_stash_clicked_twice_asks_once`,
  `ctrlgit-core/tests/test_stash_ops.rs::stash_push_reports_success_without_creating_a_stash`,
  `ctrlgit-core/tests/file_in_use.rs::a_stash_that_cannot_clean_the_files_says_it_was_saved`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::stash_save__is_refused_while_an_operation_is_stopped`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::stash_save__asks_nothing_with_no_operation_nor_during_a_bisect`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::stash_save__of_chosen_files_never_says_that_the_rest_may_be_discarded`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::changes_discard_all__refused_leaves_the_series_where_it_was`,
  `crates/ctrlgit-core/tests/names_alike.rs::stash_save__a_file_git_keeps_in_no_stash_is_named_first`,
  `crates/ctrlgit-core/src/ops/letter_case.rs::stash_save__the_names_git_keeps_in_no_stash`,
  `app/git_autostash.rs::stash_save__the_question_says_the_bin_takes_no_file_git_refuses_by_name`.
- **Differs**: the palette offers *Git: Stash Changes…* (and *Git: Stash Staged Changes Only*) while files are in
  conflict with no operation in progress (a stash applied in conflict), which `stash_push_with_options` refuses only once run: the prerequisite is not said before the action
  (`feature-completeness` rule 4), `crates/ctrlgit-ui/src/modals/command_palette.rs:998-1002` has no `has_conflicts`
  arm for them.

Acceptance:

- [ ] A click on **Stash** with a changed tracked file and an untracked file runs `git stash push
      --include-untracked -m "CtrlGit quick stash"`; both files are gone from the working tree and `git stash list`
      has one entry.
- [ ] The dialog with the message `e2e named stash` and *Include untracked files* off runs `git stash push -m "e2e
      named stash"`; an untracked file stays on disk.
- [ ] A file marked *Assume Unchanged* with a local change makes the toolbar's Stash open **Stash Would Delete
      Files** naming it; **Cancel** leaves `git stash list` empty; **Stash Anyway** puts the file in the bin, then
      stashes.
- [ ] During a merge with its conflicts resolved, **Stash** is off with the reason; the core refuses it, and
      `MERGE_HEAD`, the staged files and `git stash list` are as they were. During a bisect it runs.
- [ ] With a file in conflict and no operation in progress, the stash is refused with "Cannot stash while 1 file(s) have unresolved conflicts.
      Resolve or abort the current operation first." and `git stash list` is unchanged.
- [ ] With a clean working tree, *Git: Stash Changes…* is listed dimmed with "The working tree is clean".
- [ ] With `ctrlgit.scm.stashButtons` off, the action bar has no **Stash** and no **Pop** button.
- [ ] At a rebase's `edit` stop **Stash** (everything, the staged changes, chosen files) runs, the rebase waits where
      it was, and **Continue Rebase** ends it with every commit; at a conflict it is off.

### `stash.save-staged` — Stash the staged changes only

Sets aside only what is staged, leaving the unstaged changes and the untracked files where they are.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stash_push(root, None, true, Some("CtrlGit staged stash")) -> AppResult<()>`, or
  `stash_push_with_options(root, None, true, _, message)` from the dialog.
- **Implemented in**: the `GraphAction::StashStaged` arm (`app/graph_tab.rs`), `PaletteCommand::StashStaged`
  (`app/actions.rs`), `stash_save_job` (`app.rs`) for the dialog's *Staged changes only*.
- **Entry points**: the WIP row's menu *Stash staged changes only*; the Stash Changes dialog's *Staged changes only
  (--staged)*; the command palette.
- **Commands**: `PaletteCommand::StashStaged`
- **Offered when**: something is staged (the WIP menu entry shows only then).
- **Asks**: nothing from the menu and the palette; the dialog asks its message.
- **Reads**: `git status --porcelain=v1 -z --untracked-files=no --ignore-submodules=all --no-renames`: the files with
  changes both staged and not. Git takes the staged change back from such a file with `git apply -R`, in the first block
  that looks like it: CtrlGit looks for a change whose block is there more than once, or was touched since
  (`ops/twin_blocks.rs`). For the other files with something in them that is not staged (a new, renamed or binary one, one
  deleted since, or there again) `git diff-index --cached -p HEAD` and `git apply --reverse --check`: two processes, only with
  such a file.
- **Plan**: `git stash push --staged -m "CtrlGit staged stash"` (the dialog: `git stash push --staged [-m <message>]`).
  With such a block, the same stash step by step: the staged change is taken away from the file line by line, in memory
  (two changes side by side both stay what they are); `git write-tree` and two `git commit-tree` make the stash; `git
  apply` changes the files, at the exact place; `git stash store`, then `git reset -q`.
- **Thread**: background (`run_git_action_async`, cancellable; the dialog's as a queued job).
- **Danger**: None: the staged changes are saved, nothing else is touched; the would-delete question is never asked.
- **Undo**: not by `undo.undo`; `stash.pop` brings the changes back.
- **After**: *Stash staged changes completed* (menu and palette), *Saved changes to stash* (dialog).
- **Refuses**: palette: "Nothing is staged", *Finish or abort the operation in progress first*; the core as
  `stash.save` while an operation is stopped, and runs where it does. "Cannot stash while N file(s) have unresolved conflicts. Resolve or abort
  the current operation first."; with Git older than 2.35: "Stashing only the staged changes needs Git 2.35 or newer;
  this is git version …". Before anything is done, when such a file's staged and other changes touch the same lines, or git
  can't take the staged version of it back:
  *Nothing was stashed: in '<path>' the staged changes and the others touch the same lines, and git could take the wrong
  ones away. Stage the rest of the file too, or stash all the changes.*, or *Nothing was stashed: git can't take the staged
  version of '<path>' back from the files as they are now. Stage the rest too, unstage it, or stash all the changes.*
- **Uses**: `stash.save`.
- **Tested by**: `crates/ctrlgit-core/tests/twin_blocks.rs::stash_save_staged__a_folder_moved_behind_a_link_is_gits_own_stash`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_save_staged__a_file_git_cannot_take_back_is_refused_before_anything`,
  `crates/ctrlgit-core/tests/named_like_head.rs::stash_save_staged__compare_show__bisect_view__read_head_as_the_commit`,
  `ctrlgit-core/tests/ops_workflows_e2e.rs::stash_operations_restore_drop_branch_and_clear` (the core
  call only: no test runs the menu entry or the palette command),
  `ctrlgit-core/tests/twin_blocks.rs::stash_save_staged__the_same_line_elsewhere_stays`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_save_staged__changes_that_clash_are_refused_before_anything`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_save_staged__a_change_with_one_place_is_gits_own_stash`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_save_staged__a_merge_attribute_does_not_put_the_lines_back`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_save_staged__a_change_beside_the_staged_one_stays`.
- **Differs**: as `stash.save`, offered by the palette while files are in conflict
  (`crates/ctrlgit-ui/src/modals/command_palette.rs:998`).

Acceptance:

- [ ] With `a.txt` staged and `b.txt` changed but not staged, *Git: Stash Staged Changes Only* runs `git stash push
      --staged -m "CtrlGit staged stash"`; `b.txt` keeps its change and `a.txt` is back as in `HEAD`.
- [ ] With nothing staged the command is listed dimmed with "Nothing is staged", and the WIP menu has no *Stash staged
      changes only*.
- [ ] An untracked file stays on disk after a staged-only stash.
- [ ] The line `log` added in two functions and staged in the first: after the stash it is still in the second, and
      *Pop* brings the first back.
- [ ] With a new file staged and then changed, it is refused naming the file: no stash is saved, and every file and
      the index are as they were.

### `stash.save-files` — Stash chosen files

Stashes only the files picked in the working changes, in one stash whatever their number.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stash_push_with_options(root, Some(paths), false, include_untracked, message) ->
  AppResult<()>`.
- **Implemented in**: the `InspectorAction::StashFilesPrompt` and `InspectorAction::QuickStashFiles` arms
  (`app/graph_tab.rs`); the menus in `inspector/mod.rs` and `inspector/file_tree.rs`.
- **Entry points**: the right-click menu of a file, or of several selected, in the Unstaged and Staged lists (flat or
  tree): *Stash File...* / *Stash N Selected Files...* (the Stash Changes dialog for those paths) and *Quick Stash
  File* / *Quick Stash N Selected Files* (at once).
- **Offered when**: the row is not a submodule (the entries are disabled for a gitlink).
- **Asks**: *Stash File...*: the dialog **Stash Changes** saying *Save changes in N selected file(s) into Git stash*,
  with *Stash Message (optional):* and *Include untracked files (--include-untracked)* (on). The quick entries ask
  nothing.
- **Plan**: `git stash push --include-untracked [-m <message>] -- ':(literal)<path>' …`; past the command-line budget
  the paths go on standard input: `git stash push --include-untracked --pathspec-from-file=- --pathspec-file-nul`.
  First `git diff --cached --name-status -z --find-renames --diff-filter=R`: a file renamed in the index is one row, by its
  new name; after the stash, `git restore --source=HEAD --staged --worktree -- <old names>` puts the old ones back; where
  something else is there now, or where their folder goes, that stays and the deletion is only unstaged (`git reset`). git given the old name too makes the stash, then stops.
- **Thread**: background, a queued job of the repository.
- **Danger**: None: a stash of chosen files never deletes files it does not save, and nothing is asked; one with a file
  git keeps in no stash is refused (*Nothing was stashed: git keeps no file with a name such as 'aux.h' in a stash, and
  would delete it without saving it. Leave it out, or rename it.*).
- **Undo**: not by `undo.undo`; `stash.pop` brings them back.
- **After**: *Stashed N selected file(s)*; the old file of a rename that can't be put back: *The files are in the stash,
  but 'a.txt' could not be put back: <error>*.
- **Refuses**: past what the command lines of git's own commands hold (each path as `:(literal,prefix:0)<path>`): on
  Windows 32,767 characters, about 260 files whose paths have 100 characters; with `ARG_MAX`, about 12,000 on Linux
  and 6,000 on macOS: "Nothing was stashed: N files are more than git can stash by name, as the commands git runs for them could not
  start with so many names. Stash all the changes, or fewer files at a time."; files in conflict as `stash.save`.
- **Uses**: `changes.show`, `stash.save`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_selective_stash_stashes_only_selected_files_in_flat_and_tree_modes`,
  `ctrlgit-core/tests/test_stash_ops.rs::a_stash_of_1500_selected_files_is_one_stash_with_a_short_command_line`,
  `ctrlgit-core/src/ops/stash.rs::stash_save_files__fits_each_systems_command_line`,
  `ctrlgit-core/tests/test_stash_ops.rs::stash_save_files__refuses_26000_files_before_anything_is_done`,
  `ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_export_import_patch_and_archive`,
  `crates/ctrlgit-core/tests/small_losses.rs::stash_save_files__a_renamed_file_leaves_the_old_one_as_committed`,
  `small_losses.rs::stash_save_files__what_is_at_the_old_name_now_stays`,
  `small_losses.rs::stash_save_files__what_is_where_the_old_name_goes_stays`.

Acceptance:

- [ ] Selecting three of five changed files and choosing *Quick Stash 3 Selected Files* makes one stash with those
      three; the other two keep their changes.
- [ ] 1,500 selected files make one stash, `git stash list` grows by one, on Linux and macOS.
- [ ] On Windows, 1,500 files of a deep folder are refused with the sentence starting "Nothing was stashed: 1500 files
      are more than git can stash by name" and nothing is stashed; 288 paths of 89 characters are stashed, 301 are
      refused.
- [ ] On Linux, 26,000 files of a deep folder are refused the same way: no stash, every file as it was.
- [ ] *Stash File...* opens **Stash Changes** with *Save changes in 1 selected file(s) into Git stash* and no *Staged
      changes only* checkbox.

### `stash.apply` — Apply a stash and keep it

Brings a stash's changes back into the working tree and keeps it in the list.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::apply_picked_stash(root, stash: &PickedStash, pop: false) -> AppResult<()>` for a
  stash picked on screen (`PickedStash::now` finds its place in the list now by its commit), then
  `ctrlgit_core::ops::stash_apply(root, ref_name) -> AppResult<()>`, through `applying_stash`, which remembers an
  apply left in conflict for `stash.undo-apply`; the palette's latest stash goes to `stash_apply` directly.
- **Implemented in**: `CtrlGitApp::apply_stash_shown` and `picked_stash` (`app/actions.rs`), from the
  `SidebarAction::ApplyStash`, `GraphAction::ApplyStash` and `InspectorAction::ApplyStash` arms;
  `PaletteCommand::StashApplyLatest` (`app/actions.rs`).
- **Entry points**: the sidebar row's *Apply Stash*; the graph stash row's *Apply Stash*; the inspector's **Apply
  Stash**; the WIP row's *Apply Latest Stash* and *Stashes (N)* → the stash → *Apply Stash*; the command palette (the
  latest stash).
- **Commands**: `PaletteCommand::StashApplyLatest`
- **Offered when**: there is a stash.
- **Reads**: before git runs, to remember an apply for its undo: `git rev-parse --verify -q HEAD`, `git log -1
  --format=%H%x00%P%x00%s <stash> --`, the stash's files, and `git status --porcelain=v1 -z --untracked-files=all
  --ignored=matching --ignore-submodules=all -- <its files>` (in batches); nothing is remembered for a stash of more
  than 2,000 files, or when one of its files already differs from `HEAD`.
- **Plan**: for a stash picked on screen, `git stash list --format=%H` to find it by its commit, then `git stash apply
  stash@{N}` at its place now (a stash pushed or dropped in a terminal meanwhile moves the places, not the pick); for
  the latest stash, `git stash apply stash@{0}`.
- **Thread**: background (`run_git_action_async`, cancellable).
- **Danger**: None: git refuses to overwrite local changes of the stash's files. A repository where the stash has a file
  refuses it, as `merge.into-current` (*… where 'the stash' has a file*).
- **Undo**: when git left conflicts, `stash.undo-apply`; otherwise not by `undo.undo` (no `HEAD` move): discard the
  changes (`changes.discard`), the stash is still in the list.
- **After**: *Apply stash completed*; the working changes it brought are selected. Left in conflict, the files are
  under **Conflicts** in the working changes and the merge tool opens on the first one, and the status says *Applied
  the stash with N conflicted file(s): resolve it (them) (Resolve Conflicts); the stash stays in the list*: nothing is
  in progress to continue or abort. Applied in conflict in a repository not shown: *'<repo>': the stash was applied
  with N conflicted file(s): switch to it to resolve it (them)*.
- **Refuses**: palette: "No stashes"; a stash picked that is no longer listed: "Apply stash failed: The stash
  '<message>' is no longer in the list: nothing was applied."; git's refusal of local changes in the way, as "Apply
  stash failed: …"; "A Git operation is already running".
- **Uses**: `conflict.list`, `conflict.resolve`, `stash.undo-apply`.
- **Tested by**: `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::stash_apply__refuses_a_stash_with_a_file_where_a_repository_is`,
  `ctrlgit-core/src/ops/tests.rs::test_live_stash_operations`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_stash_applied_onto_conflicts_shows_the_working_changes`,
  `ctrlgit-core/tests/test_stash_ops.rs::a_stash_applied_in_conflict_is_undone_and_kept`,
  `ctrlgit-core/tests/test_stash_ops.rs::a_stash_apply_is_not_remembered_over_the_users_own_files`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::stash_apply__a_conflict_says_the_stash_stays_and_nothing_to_continue_or_abort`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::stash_apply__a_conflict_in_another_repository_names_it_without_continue_or_abort`,
  `crates/ctrlgit-core/tests/test_stash_ops.rs::stash_apply__the_stash_picked_is_applied_or_popped_where_it_is_now`,
  `crates/ctrlgit-core/tests/sparse_writes_over_nothing.rs::stash_apply__in_a_sparse_checkout_refuses_over_a_file_taken_out_of_the_index`.

Acceptance:

- [ ] *Git: Apply Latest Stash* runs `git stash apply stash@{0}`; the changes are back and `git stash list`
      still has the stash.
- [ ] An apply that conflicts on `a.txt` leaves it unmerged, listed under **Conflicts**, the stash still in the list,
      and opens the merge tool on `a.txt`.
- [ ] That apply says *Applied the stash with 1 conflicted file: resolve it (Resolve Conflicts); the stash stays in
      the list*, never *continue, or abort*; in a repository not shown, *'<repo>': the stash was applied with 1
      conflicted file: switch to it to resolve it*.
- [ ] An apply over a file of the stash the user had changed before is not remembered: *Undo Stash Apply…* is not
      offered afterwards.
- [ ] *Apply Stash* on B at `stash@{1}`, after a stash pushed in a terminal moved B to `stash@{2}`: B is applied, not
      the stash now at `stash@{1}`; B dropped in a terminal instead, nothing is applied and the status bar says *The
      stash '<message>' is no longer in the list: nothing was applied.*
- [ ] With no stash, the command is listed dimmed with "No stashes".

### `stash.pop` — Pop a stash

Brings a stash's changes back and removes it from the list, as `git stash pop` does (git keeps it when the apply
conflicts).

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::apply_picked_stash(root, stash: &PickedStash, pop: true) -> AppResult<()>` for a
  stash picked on screen, then `ctrlgit_core::ops::stash_pop(root, ref_name) -> AppResult<()>`, through
  `applying_stash` as `stash.apply`.
- **Implemented in**: the action bar's **Pop** (`app.rs`), `CtrlGitApp::apply_stash_shown` (`app/actions.rs`) from its
  *Pop specific stash:* menu and the `SidebarAction::PopStash`, `GraphAction::PopStash` and `InspectorAction::PopStash`
  arms, and `PaletteCommand::StashPop` (`app/actions.rs`).
- **Entry points**: the action bar's **Pop** (the latest stash; right-click: *Pop specific stash:* with *Pop
  'stash@{N}' (message)* for each); the sidebar row's *Pop Stash*; the graph stash row's *Pop Stash*; the
  inspector's **Pop Stash**; the WIP row's *Pop Latest Stash* and *Stashes (N)* → the stash → *Pop Stash*; the command
  palette.
- **Commands**: `PaletteCommand::StashPop`
- **Offered when**: there is a stash; the **Pop** button is disabled with *No stashes saved* otherwise.
- **Reads**: as `stash.apply`.
- **Plan**: `git stash list --format=%H` to find the stash by its commit, the first one shown for **Pop** and the palette,
  then `git stash pop stash@{N}` at its place now.
- **Thread**: background (`run_git_action_async`, cancellable).
- **Danger**: None: the stash is removed only once applied without conflict. A repository where it has a file refuses it,
  as `stash.apply`, and the stash stays.
- **Undo**: not by `undo.undo`; a popped stash is found again with *Find dropped stashes* (`reflog.lost-commits`,
  *Restore to Stash List*). In conflict, `stash.undo-apply`.
- **After**: *Pop stash completed*; the working changes it brought are selected. Left in conflict, git keeps the
  stash, and the status says *Applied the stash with N conflicted file(s) and kept it, as git does: resolve it (them)
  (Resolve Conflicts), then drop the stash*; the rest as `stash.apply`.
- **Refuses**: palette: "No stashes"; a stash picked that is no longer listed: "Pop stash failed: The stash '<message>'
  is no longer in the list: nothing was popped."; of a list git can't read, where a pop would take every other stash off
  it, or pop another: "Nothing was popped. The list of stashes, 'logs/refs/stash' in the Git folder, can't be opened (…). The
  last stash is commit <id>."; git's refusals as "Pop stash failed: …"; "A Git operation is already
  running".
- **Uses**: `stash.apply`, `stash.undo-apply`, `reflog.lost-commits`.
- **Tested by**: `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::stash_apply__refuses_a_stash_with_a_file_where_a_repository_is`,
  `crates/ctrlgit-ui/src/app/e2e_tests/unread.rs::stash_pop__e2e_with_a_list_that_cannot_be_opened_every_stash_stays`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_toolbar_stash_then_pop_restores_the_change`,
  `ctrlgit-core/tests/test_stash_ops.rs::an_autostash_never_pops_a_stash_of_the_user`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::stash_pop__a_conflict_says_the_stash_is_kept_and_to_drop_it_once_resolved`,
  `crates/ctrlgit-core/tests/test_stash_ops.rs::stash_apply__the_stash_picked_is_applied_or_popped_where_it_is_now`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::stash_pop__e2e_the_stash_clicked_is_popped_after_a_drop_elsewhere`.

Acceptance:

- [ ] A click on **Pop** after a quick stash runs `git stash pop stash@{0}`; the change is back and `git stash list` is
      empty.
- [ ] With three stashes shown and `.git/logs/refs/stash` made unreadable since, **Pop** says *Nothing was popped*, and
      `git stash list` has the three once it can be read.
- [ ] The **Pop** button's right-click menu lists one *Pop 'stash@{N}' (message)* per stash; choosing `stash@{1}`
      runs `git stash pop stash@{1}`.
- [ ] A pop that conflicts leaves the stash in `git stash list` and says *Applied the stash with 2 conflicted files and
      kept it, as git does: resolve them (Resolve Conflicts), then drop the stash*.
- [ ] With no stash, **Pop** is disabled and *Git: Pop Latest Stash* is dimmed with "No stashes".
- [ ] B's menu open at `stash@{1}`, `stash@{0}` dropped in a terminal, then *Pop Stash*: B is popped, now at
      `stash@{0}`, and the stash after it stays.

### `stash.apply-file` — Apply one file from a stash

Brings back the stashed changes of one file only, and leaves the stash as it is, so its files can be taken one at a
time.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stash_apply_file(root, stash, file, untracked) -> AppResult<bool>` (true: left in
  conflict).
- **Implemented in**: `CtrlGitApp::apply_stash_file` (`app.rs`), from `InspectorAction::ApplyStashFile`.
- **Entry points**: the right-click menu of a file of a stash shown in the inspector (its changed or untracked files):
  *Apply This File from Stash*.
- **Offered when**: the inspector shows a stash.
- **Plan**: the file's patch: `git diff-tree -p --binary --full-index --no-commit-id --no-renames <stash>^1 <stash> --
  ':(literal)<path>'` (an untracked file: `--root <stash>^3`); then `git apply --whitespace=nowarn
  --no-ignore-whitespace -` (a file the stash added: with `--index`). When a block it changes is not exactly once in the
  file and in the version it was made from, untouched between the two, or `git apply` refuses it, `git merge-tree
  --write-tree` merges it, as `git stash apply` does (Git 2.38 or newer), and the patch is of what the merge gives; where
  the two clash, the file is left in conflict, its three versions with their permissions, and `git rerere` runs. With an
  older Git, or a file gone from the disk, when it does not apply, `git apply --3way -`, which stages what it merges, then, only when it applied (cleanly or with conflicts)
  and with no operation in progress and nothing unmerged before it, `git update-index --clear-resolve-undo`: a 3-way
  merge that refuses keeps the record of a resolution not committed yet, for `conflict.restart`.
- **Thread**: background, a queued job of the repository.
- **Danger**: None: a change that does not fit the file's uncommitted changes changes nothing.
- **Undo**: not by `undo.undo`; in conflict, `conflict.restart` restarts this apply's conflict alone.
- **After**: *Applied '<path>' from stash*, or *Applied '<path>' from stash with conflicts to resolve*.
- **Refuses**: "Apply file from stash failed: '<path>' has no changes in this stash"; *Nothing was applied: '<path>'
  already has the stashed changes.*; "Apply file from stash failed:
  The stashed changes of '<path>' do not apply to the file as it is now. …"; when git could not write the file (a full
  disk, a filter that fails): *Nothing was applied, and every file is as it was. …* (`ops::held_files`); git's refusal for an untracked file of
  that name already there.
- **Uses**: `stash.show`, `conflict.resolve`.
- **Tested by**: `ctrlgit-core/tests/held_files.rs::stash_apply_file__a_file_git_cannot_write_is_as_it_was`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_apply_file__the_change_goes_where_git_stash_apply_puts_it`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_apply_file__generated_files_of_twin_blocks_match_git_stash_apply`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_apply_file__a_block_that_is_there_once_may_be_another`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_apply_file__a_file_with_crlf_in_git_is_not_another_file`,
  `ctrlgit-core/tests/twin_blocks.rs::stash_apply_file__a_conflict_has_the_three_versions_with_their_permissions`,
  `ctrlgit-core/tests/lines_keep_their_bytes.rs::stash_apply_file__the_settings_of_git_apply_change_no_line`,
  `ctrlgit-core/tests/test_stash_ops.rs::stash_apply_file_brings_back_one_file_and_keeps_the_stash`,
  `ctrlgit-core/tests/test_stash_ops.rs::stash_apply_file_refuses_local_changes_in_the_way`,
  `ctrlgit-core/tests/test_stash_ops.rs::stash_apply_file_leaves_a_conflict_against_a_newer_commit`,
  `ctrlgit-core/tests/test_stash_ops.rs::stash_apply_file_restores_added_and_untracked_files`,
  `ctrlgit-core/tests/conflict_sides.rs::stash_apply_file__a_refused_three_way_apply_keeps_the_resolve_undo_records`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_stash_file_menu_applies_one_file_and_keeps_the_stash`.

Acceptance:

- [ ] *Apply This File from Stash* on `a.txt` of a stash holding `a.txt` and `b.txt` brings back `a.txt`'s change
      unstaged; `b.txt` is unchanged and `git stash list` still has the stash.
- [ ] A file the stash added comes back staged; an untracked file of the stash comes back untracked.
- [ ] A file changed by a newer commit is merged in three ways; a clash leaves it under **Conflicts** and the status
      says *with conflicts to resolve*.
- [ ] A file with uncommitted changes the stashed ones do not fit is left as it was, and the status says why.
- [ ] In a file of equal blocks, with one more above since the stash, the change goes in its own block; applied again, it
      goes in no other.

### `stash.drop` — Drop one or several stashes

Removes a stash from the list, or several picked together, after asking.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::drop_picked_stash(root, stash: &PickedStash) -> AppResult<String>` (the place it
  had), which finds the stash by its commit (`PickedStash::now`) and runs `stash_drop(root, ref_name)`; once per stash
  for several.
- **Implemented in**: `CtrlGitApp::drop_stash_shown` and `picked_stash` (`app/actions.rs`),
  `CtrlGitApp::request_destructive` with `DestructiveAction::DropStash` and `DestructiveAction::DropStashes` (`app.rs`;
  several stashes are picked by their commits, `SidebarAction::DropStashes`), run by `run_destructive`
  (`app/prompt_modal.rs`).
- **Entry points**: the sidebar row's *Drop Stash…*; the graph stash row's *Drop Stash…*; the inspector's *Drop
  Stash…*; the WIP row's *Stashes (N)* → the stash → *Drop Stash…*; several stashes picked in the sidebar (`Ctrl+Click`,
  `Shift+Click`): right-click one for *Drop N Stashes…*, or press `Delete`; the command palette (*Git: Drop Stash…*,
  then the stash, by its message and ref).
- **Commands**: `PaletteCommand::DropStash`
- **Asks**: **Drop Stash**: "Drop stash@{N} (<message>)? Its changes will be permanently removed from the stash
  list." with **Drop stash**; **Drop Stashes**: "Drop N stashes (stash@{1} (<message>), stash@{2} (<message>))? Their
  changes will be permanently removed from the stash list." with **Drop stashes**.
- **Plan**: `git stash list --format=%H` to find the stash asked about by its commit, then `git stash drop stash@{N}`
  at its place now; for several, the same for each in turn, each found again just before its drop (the drops before
  it renumber the others). A stash pushed or dropped in a terminal while the question is open moves the places, not
  the stashes dropped.
- **Thread**: background, a queued job.
- **Danger**: Destructive, because the stash's changes leave the list: confirmed unless `ctrlgit.confirm.dropStash` is
  off (*Drop Stash* in Settings → Confirmations).
- **Undo**: not by `undo.undo`; the dropped stash is found again with *Find dropped stashes*
  (`reflog.lost-commits`) and *Restore to Stash List* (`git stash store`).
- **After**: *Dropped stash@{N} (<message>)*; for several *Dropped stashes: N* (or *Dropped stashes: K of N; not done:
  …*); the picks are cleared and the row now in the dropped one's place is selected. Stashes picked together stay
  picked when a stash pushed or dropped in a terminal moves them in the list.
- **Refuses**: a stash no longer listed: "Drop stash failed: The stash '<message>' is no longer in the list: nothing
  was dropped."; git's own refusal, as "Drop stash failed: …".
- **Settings**: `ctrlgit.confirm.dropStash`.
- **Uses**: `stash.list`, `reflog.lost-commits`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_sidebar_drop_stash_is_confirmed_before_it_runs`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_sidebar_picked_stashes_are_dropped_together`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_dropped_stash_is_found_and_put_back_in_the_list`,
  `ctrlgit-ui/src/app/e2e_tests/palette.rs::stash_drop__e2e_the_palette_drops_a_stash_and_deletes_a_tag_asking_first`,
  `crates/ctrlgit-core/tests/test_stash_ops.rs::stash_drop__the_stash_picked_is_dropped_where_it_is_now`,
  `crates/ctrlgit-core/tests/test_stash_ops.rs::stash_drop__a_stash_no_longer_listed_is_refused`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::stash_drop__e2e_the_stash_asked_about_is_dropped_after_a_push_from_a_terminal`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::stash_drop__e2e_stashes_picked_together_stay_picked_after_a_push_from_a_terminal`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::stash_drop__e2e_the_palettes_pick_follows_the_stash_after_a_push_from_a_terminal`.

Acceptance:

- [ ] *Drop Stash* on `stash@{0}` opens **Drop Stash** with "Drop stash@{0} (<message>)? Its changes will be
      permanently removed from the stash list."; **Drop stash** runs `git stash drop stash@{0}` and the list is empty.
- [ ] Picking `stash@{1}` and `stash@{2}` and pressing `Delete` asks once, then drops those two stashes and no other.
- [ ] *Drop Stash…* on B at `stash@{1}`, then a stash pushed in a terminal while the question is open: **Drop stash**
      drops B, now at `stash@{2}`; the stash now at `stash@{1}` stays.
- [ ] Two stashes picked together, then a stash pushed in a terminal: the same two stay picked, and *Drop Stashes*
      drops them.
- [ ] A stash dropped in a terminal while its question is open: **Drop stash** drops nothing and says *Drop stash
      failed: The stash '<message>' is no longer in the list: nothing was dropped.*
- [ ] With `ctrlgit.confirm.dropStash` off, *Drop Stash* drops at once.
- [ ] *Git: Drop Stash…* lists the stashes; picking one asks **Drop Stash** first. With no stash it says *No
      stashes*. A stash pushed in a terminal while the list is open: the stash picked is the one asked about.
- [ ] A dropped stash is listed by *Find dropped stashes* and *Restore to Stash List* puts it back at `stash@{0}` with
      its message.

### `stash.clear` — Clear all stashes

Removes every stash at once, after asking.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stash_clear(root) -> AppResult<()>`.
- **Implemented in**: `CtrlGitApp::request_destructive(DestructiveAction::ClearStashes)` (`app.rs`), run by
  `run_destructive` (`app/prompt_modal.rs`).
- **Entry points**: **Clear All Stashes…** (red) under the sidebar's STASHES list; the command palette.
- **Commands**: `PaletteCommand::ClearStashes`
- **Offered when**: there is a stash.
- **Asks**: **Clear All Stashes**: "Remove every stash entry? All stashed changes will be permanently lost." with
  **Clear stashes**.
- **Plan**: `git stash clear`.
- **Thread**: background, a queued job.
- **Danger**: Destructive, because every stash leaves the list: confirmed unless `ctrlgit.confirm.clearStashes` is
  off (*Clear All Stashes* in Settings → Confirmations).
- **Undo**: not by `undo.undo`; each stash is found again with *Find dropped stashes* (`reflog.lost-commits`).
- **After**: *Cleared all stashes*.
- **Refuses**: palette: "No stashes"; git's refusal as "Clear stashes failed: …".
- **Settings**: `ctrlgit.confirm.clearStashes`.
- **Uses**: `reflog.lost-commits`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_clear_all_stashes_asks_before_removing_everything`,
  `ctrlgit-core/src/ops/tests.rs::test_live_stash_operations`.

Acceptance:

- [ ] **Clear All Stashes…** opens **Clear All Stashes** with "Remove every stash entry? All stashed changes will be
      permanently lost."; nothing is removed until **Clear stashes** is clicked, then `git stash list` is empty.
- [ ] *Git: Clear All Stashes…* with no stash is dimmed with "No stashes".
- [ ] With `ctrlgit.confirm.clearStashes` off, the stashes are cleared without a question.

### `stash.branch` — Create a branch from a stash

Creates a branch at the commit a stash was saved on, checks it out and applies the stash there, as `git stash branch`
does (the stash is dropped when it applies).

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::branch_from_picked_stash(root, branch_name, stash: &PickedStash) -> AppResult<()>`,
  which finds the stash by its commit (`PickedStash::now`) and runs `stash_branch(root, branch_name, ref_name)`.
- **Implemented in**: `CtrlGitApp::branch_from_stash_shown` and `picked_stash` (`app/actions.rs`);
  `PromptModal::BranchFromStash` (`app/prompt_modal.rs`), a queued job with `JobFollowUp::Checkout`.
- **Entry points**: the sidebar row's *Branch from Stash...*; the graph stash row's *Branch from 'stash@{N}'...*; the
  inspector's *Branch from stash*; the WIP row's *Stashes (N)* → *Branch from stash...*.
- **Asks**: **Branch from Stash**: "Create and checkout a new branch starting from stash@{N} (<message>)", *New Branch
  Name:* (empty, checked as a branch name as it is typed); **Create Branch**, enabled once the name is valid, or
  `Enter`.
- **Plan**: `git stash list --format=%H` to find the stash by its commit; the check that the checkout deletes no
  repository (`working_tree_guard::refuse_repositories_a_move_deletes`, one `git diff-tree HEAD stash@{N}^1`, as
  `branch.checkout`); then `git stash branch <name> stash@{N}` at the stash's place now.
- **Thread**: background, a queued job.
- **Danger**: None. A repository where the stash itself has a file refuses it too, before the branch is made, as
  `stash.apply`.
- **Undo**: not as one action: the checkout is a checkout, and the stash dropped is found again with *Find dropped
  stashes* (`reflog.lost-commits`).
- **After**: *Created and checked out '<name>' from stash@{N} (<message>)*.
- **Refuses**: while an operation is stopped, before git runs, as `branch.checkout`; an invalid or taken name keeps
  **Create Branch** disabled with the reason under the field; a stash no longer listed: "Could not create a branch
  from the stash: The stash '<message>' is no longer in the list: no branch was created."; a repository where the
  stash's commit has a file, and `HEAD` a gitlink whose folder holds a repository: "Could not create a branch from the
  stash: '<path>/' is a Git repository where 'stash@{N}^1' has a file: git would delete it with its uncommitted work
  …", before git runs, no branch made and the stash kept; git's refusal as "Could not create a branch from the stash:
  …".
- **Uses**: `branch.create`, `branch.checkout`.
- **Tested by**: `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::stash_branch__looks_at_the_stash_too`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_branch_from_a_stash_takes_its_changes_and_drops_it`,
  `ctrlgit-core/src/ops/tests.rs::test_live_stash_operations`,
  `crates/ctrlgit-core/tests/test_stash_ops.rs::stash_branch__a_branch_whose_checkout_deletes_a_repository_is_refused`.
- **Differs**: no palette command for the latest stash (`feature-completeness` rule 1),
  `crates/ctrlgit-ui/src/modals/command_palette.rs:472-477`.

Acceptance:

- [ ] *Branch from Stash...* opens **Branch from Stash**; **Cancel** creates nothing and keeps the stash.
- [ ] The name `from-stash` and **Create Branch** run `git stash branch from-stash stash@{0}`: `from-stash` is checked
      out with the stash's changes and `git stash list` is empty.
- [ ] A name already taken by a branch keeps **Create Branch** disabled.
- [ ] `HEAD` with a repository at `lib/` and the stash's commit with a file `lib`: *Branch from Stash* is refused before
      git runs; no branch is made, the repository and the stash stay.

### `stash.export-patch` — Export a stash as a patch

Saves a stash's changes, untracked files included, as a patch file to apply to a working tree.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::export_commit_patch(root, rev, output_path) -> AppResult<PathBuf>` on the stash's
  commit (`CommitPatchKind::Stash`).
- **Implemented in**: `CtrlGitApp::open_export_commit_patch_prompt` (`app.rs`), `PromptModal::ExportPatch` and
  `export_patch_job` (`app/prompt_modal.rs`).
- **Entry points**: the sidebar row's *Export Stash as Patch…*; the graph stash row's *Export Stash as Patch…* (hover:
  *Save its changes, untracked files included, as a patch file to apply to a working tree*); the command palette (the
  latest stash).
- **Commands**: `PaletteCommand::ExportLatestStashPatch`
- **Offered when**: there is a stash.
- **Asks**: **Export Patch** with *Target: Stash stash@{N} (<message>)*, the note "A stash is saved as a plain diff of
  its changes against the commit it was made on, untracked files included. Apply it to a working tree (Apply Patch,
  git apply), not as a commit.", and *Patch destination file path:* (the repository's top folder, a name starting
  `stash-<7-char id>`); **Export Patch**.
- **Plan**: as `patch.export` for a stash: `git stash show --patch --include-untracked <PATCH_OPTIONS> <stash id>`.
- **Thread**: background, a queued job.
- **Danger**: None (a file of that name is overwritten).
- **Undo**: nothing to undo in the repository.
- **After**: *Exported patch to <path>*.
- **Refuses**: palette: "No stashes"; "Failed to export patch: The stash <8-char id> changes nothing: there is no
  patch to write"; with Git older than 2.32: "… Exporting a stash with its untracked files needs Git 2.32 or newer;
  this is …".
- **Uses**: `patch.export`, `patch.apply`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_stash_exported_from_its_menu_is_its_changes_and_applies_beside_unstaged_ones`,
  `ctrlgit-core/tests/patch_files.rs::a_stash_is_exported_as_its_own_changes_untracked_files_included_not_its_base_commit`,
  `ctrlgit-core/tests/patch_files.rs::a_stash_named_by_its_ref_and_one_without_untracked_files_are_exported_too`,
  `ctrlgit-core/tests/patch_files.rs::a_stash_patch_applies_beside_unstaged_changes_with_the_3_way_fallback_on`.

Acceptance:

- [ ] *Git: Export Latest Stash as Patch…* opens **Export Patch** on `stash@{0}` with the stash note.
- [ ] The patch of a stash holding a change to `a.txt` and an untracked `n.txt` has both, and none of the commit it was
      saved on.
- [ ] That patch applies with `git apply` beside unstaged changes of other files.

### `stash.undo-apply` — Undo a stash apply left in conflict

Takes back a stash that CtrlGit applied (Apply, Pop, the changes put back after a checkout) and that git left in
conflict: its files go back as in `HEAD`, the files changed since are kept, and the stash stays in the list.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stash_apply_undo_plan(root) -> AppResult<StashApplyUndoPlan>` (read first), then
  `ctrlgit_core::ops::undo_stash_apply_asked(root, asked) -> AppResult<StashApplyUndone>`; the record is
  `ops::stash_applied_with(root, conflicted) -> Option<StashApplied>` (the file `.git/ctrlgit-stash-applied`).
- **Implemented in**: `CtrlGitApp::request_undo_stash_apply` and `undoable_stash_apply` (`app/conflicts.rs`),
  `PromptModal::UndoStashApplyConfirm` (`app/prompt_modal.rs`).
- **Entry points**: **Undo Stash Apply…** in the bar under the action bar (with no operation in progress); *Undo Stash
  Apply…* in the stash's sidebar menu; the command palette.
- **Commands**: `PaletteCommand::UndoStashApply`
- **Offered when**: a stash applied by CtrlGit has its files in conflict, no operation is in progress, and `HEAD` is
  the commit it was applied on. Not offered when one of its files already had changes before the apply, when git
  followed a rename the stash does not know, or for a stash of more than 2,000 files.
- **Asks**: **Undo Stash Apply**: "Its N files below go back as in HEAD." with "What you resolved of its conflicts
  there is lost." when so, the files leaving the index, the files kept, and the bin; lists *Back as in HEAD (N):*,
  *Removed (added by the stash) (N):*, *Left as untracked files (not in HEAD) (N):*, *Kept as they are (changed or
  staged since the apply) (N):*; **Keep changes** (the default) or **Undo Apply**.
- **Reads**: the plan on a thread: the unmerged files, the record, `git rev-parse --verify -q HEAD`, `git stash list
  --format=%H`, `git ls-tree -r -z HEAD -- <files>`, the files' states (one `git hash-object` for all).
- **Plan**: `git restore --no-recurse-submodules --source=HEAD --staged --worktree -- <files>` (through the working
  tree's guard, the bin first), `git reset -q HEAD -- <files HEAD does not have>`, the files the stash added removed
  (`git clean`, files only), then the empty folders the apply created.
- **Thread**: background: the plan through `read_once_then`, the undo as a queued job.
- **Danger**: Confirm, because what was resolved of its conflicts is lost; with `ctrlgit.discard.moveToTrash` on, the
  files taken back go to the bin first.
- **Undo**: `stash.apply` again: the stash is still in the list.
- **After**: *Undid the apply of stash '<subject>', which is still in the stash list*, with the files kept and left
  untracked named; the record is forgotten.
- **Refuses**: palette: "No stash applied by CtrlGit has its files in conflict". From the plan, as *Cannot undo the
  stash apply: …*: "Nothing to undo: no stash applied here by CtrlGit has its files in conflict."; "HEAD moved since
  the stash was applied: undoing it now would take back other changes. Resolve the conflicts instead."; "These
  conflicts are no longer those the stash '<subject>' left: …"; "The stash '<subject>' is no longer in the stash list:
  undoing its apply would lose its changes. Resolve the conflicts instead."; a file it would put back is a folder now.
  At the undo, on Windows, a file another program holds open, before anything changes, bin on or off; "The stash's files changed since you were asked: nothing was undone. Undo the stash apply again to see
  what it does now.". With a dialog open: "Nothing was undone: answer the dialog open first, then undo the stash apply
  again". With the bin on, where it may refuse (Windows), the plan is read with what the bin would take
  (`ops::undo_stash_apply_bin`): a bin that would not keep the files, or a read that fails, is said in the question
  and turns **Undo Apply** off; on Windows, 500 files or more add how
  long the bin may take; a file the bin would take that another program holds open is refused before the bin takes
  anything (*"Nothing was undone: '<file>' is open in another program, …"*).
- **Settings**: `ctrlgit.discard.moveToTrash`.
- **Uses**: `stash.apply`, `stash.pop`, `conflict.list`.
- **Tested by**: `crates/ctrlgit-core/tests/halfway.rs::stash_undo_apply__a_file_held_open_refuses_with_the_bin_off_too` (Windows),
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_stash_applied_in_conflict_is_undone_from_the_bar`,
  `ctrlgit-core/tests/bin_read.rs::stash_undo_apply__the_bin_read_of_its_plan_says_its_refusal_before_the_undo`,
  `ctrlgit-ui/src/app/e2e_tests/bin_refusals.rs::stash_undo_apply__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click`,
  `ctrlgit-ui/src/app/prompt_modal.rs::stash_undo_apply__the_bins_note_says_its_refusal_or_on_windows_its_time`,
  `ctrlgit-core/tests/discard_to_trash.rs::stash_undo_apply__a_file_held_open_refuses_before_the_bin_takes_anything`
  (Windows),
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_undo_stash_apply_names_and_keeps_the_files_changed_since`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_stash_apply_resolved_is_no_longer_undone`,
  `ctrlgit-core/tests/test_stash_ops.rs::undoing_a_stash_apply_is_refused_when_head_moved_or_the_stash_is_gone`,
  `ctrlgit-core/tests/test_stash_ops.rs::undo_stash_apply_asked_is_refused_when_more_would_go_than_was_said`,
  `ctrlgit-core/tests/test_stash_ops.rs::undo_stash_apply_keeps_the_work_inside_a_submodule_with_submodule_recurse`.

Acceptance:

- [ ] After a stash applied in conflict on `a.txt`, **Undo Stash Apply…** asks, and **Undo Apply** puts `a.txt` back
      as in `HEAD`, leaves nothing unmerged, and `git stash list` still has the stash.
- [ ] A file of the stash changed after the apply is listed under *Kept as they are (changed or staged since the
      apply)* and is unchanged after the undo.
- [ ] After a commit moved `HEAD`, the undo is not offered and the plan refuses with "HEAD moved since the stash was
      applied: …".
- [ ] A stash dropped after its apply makes the undo refuse with "The stash '<subject>' is no longer in the stash
      list: …".
- [ ] Once the conflicts are resolved, *Git: Undo Stash Apply…* is dimmed with "No stash applied by CtrlGit has its
      files in conflict".
- [ ] With `submodule.recurse=true`, a submodule the stash moved goes back to its recorded commit in the index only:
      the work inside it stays.
