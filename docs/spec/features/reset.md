# Reset

Moving the branch checked out to another commit (soft and mixed, which keep the files, and hard, which makes the
staging area and the files the commit's), and checking out a commit without a branch (detached `HEAD`). The guide
describes them in [Resetting the branch to a commit](../../USER_GUIDE.md#resetting-the-branch-to-a-commit) and
[Reflog Explorer](../../USER_GUIDE.md#16-reflog-explorer). The `keep` mode exists in the core
function and is what Undo, a drop of the last commits and *Reset Local to Here* (`branch.`) run; no reset entry of the
graph offers it. Checking out a branch is `branch.checkout`.

### `reset.to-commit` — Reset the branch to a commit (soft or mixed)

Moves the branch checked out to a commit of the graph or of the reflog, keeping the files as they are: the changes
between the two stay staged (soft) or unstaged (mixed).

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::reset(root, hash, mode) -> AppResult<()>` with `mode` `soft`, `mixed` or `keep`
  (`crates/ctrlgit-core/src/ops/replay.rs`); `hard` is refused there and goes through `reset.hard`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/graph_tab.rs` (`GraphAction::Reset`),
  `crates/ctrlgit-ui/src/app/reflog_view.rs` (`ReflogAction::Reset`), the menus of
  `crates/ctrlgit-ui/src/graph/canvas.rs`.
- **Entry points**: a commit's right-click menu in the graph **Reset '<branch>' to Here** → **Soft Reset (Keep Changes
  Staged)** or **Mixed Reset (Keep Changes Unstaged)**; a reflog entry's **Reset '<branch>' to This Entry** → the same
  two (`reflog.reset`).
- **Offered when**: on every commit row of the graph and every reflog entry while a branch is checked out; with `HEAD`
  detached the submenu is greyed with *HEAD is detached: check out a branch to reset it* (interface review 0.33, B6),
  but not at a stop of a rebase whose commit is already in the branch (an `edit`, a `break`, an `exec` that failed:
  `git reset HEAD^` there splits a commit). At any other stop of an operation it is off with *A merge is in progress:
  Continue or Abort it first, then reset*: git would forget the merge, cherry-pick or revert (decision D32).
- **Asks**: nothing: it runs at once.
- **Plan**: `git reset --soft <commit>` or `git reset --mixed <commit>`.
- **Thread**: *background*, on the repository's serial worker; cancellable.
- **Danger**: None: no file changes; the commits after the target leave the branch but stay in the reflog. A mixed
  reset unstages what was staged.
- **Undo**: `undo.undo` (*Undid the reset*): `git reset --keep HEAD@{1}`.
- **After**: **Reset (soft) to <short hash>** / **Reset (mixed) to <short hash>**; the graph and the working changes
  refresh.
- **Refuses**: **Reset failed: <error>**; in the core, while an operation is stopped, as above, with *Nothing was
  changed.*; a hash starting with `-`: *'<hash>' is not a valid revision:
  git would read it as an option.*, and a mode other than soft, mixed or keep: *'<mode>' is not a mode of git reset
  CtrlGit runs.*
- **Uses**: `undo.undo`, `reflog.show`, `sync.force-push` (a reset branch already pushed).
- **Tested by**: `app/e2e_tests/rewrite.rs::e2e_graph_soft_reset_moves_the_branch_and_keeps_changes_staged`,
  `tests/ops_workflows_e2e.rs::history_operations_cover_cherry_pick_revert_rebase_merge_reset_and_undo`,
  `tests/ops_workflows_e2e.rs::redo_restores_what_undo_reverted`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::reset_to_commit__is_refused_while_an_operation_is_stopped`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::reset_to_commit__splits_the_commit_at_an_edit_stop`.

Acceptance:

- [ ] **Soft Reset (Keep Changes Staged)** on the parent of `HEAD` runs `git reset --soft <parent>`, says **Reset (soft) to
      <short hash>**, and the last commit's changes are staged.
- [ ] **Mixed Reset (Keep Changes Unstaged)** runs `git reset --mixed <commit>` and leaves the changes unstaged, files
      untouched.
- [ ] Neither asks a question.
- [ ] During a merge, a cherry-pick, a revert, a patch or a conflict of a rebase both are refused and nothing changes; at
      an `edit` stop **Mixed Reset** to the commit before runs, and the rebase is still there.
- [ ] `Ctrl+Z` afterwards puts the branch back on its old tip and says *Undid the reset*.

### `reset.hard` — Hard reset the branch to a commit

Makes the branch, the staging area and the files those of a commit, after a question that names what is thrown away;
what no commit holds goes to the system's bin first.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::hard_reset_asked(root, hash, shown) -> AppResult<Discarded>` and, with the
  question turned off, `ctrlgit_core::ops::hard_reset_unasked(root, hash)`; the read
  `working_tree_guard::plan_hard_reset` (`crates/ctrlgit-core/src/ops/replay.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`request_destructive`, `confirm_destructive`,
  `ask_destructive`), `crates/ctrlgit-ui/src/app/prompt_modal.rs` (`DestructiveAction::HardReset`, the
  `DestructiveConfirm` dialog and its run).
- **Entry points**: a commit's right-click menu in the graph **Reset '<branch>' to Here** → **Hard Reset (Discard
  Changes)…** (red); a reflog entry's **Reset '<branch>' to This Entry** → the same.
- **Offered when**: on every commit row of the graph and every reflog entry while a branch is checked out; with `HEAD`
  detached the submenu is greyed with *HEAD is detached: check out a branch to reset it*, but not at a stop
  of a rebase whose commit is in the branch. At any other stop of an operation it is off, as `reset.to-commit`.
- **Asks**: **Hard Reset**: *Hard reset the current branch to <short hash>? The branch, the staged changes and the
  files become that commit's: uncommitted changes are thrown away, and the commits after it leave the branch. Undo
  puts those commits back, not the changes thrown away.* followed by *The files as they are now go to the
  <Recycle Bin|Trash>, where you can restore them.* (or *Move discarded files to the <bin> is off: what is thrown away
  is lost for good.*). It opens at once with *Checking what the reset throws away…*; once the read is here it names
  the files thrown away (the first eight, then how many more), staged versions no file holds, what stays and why, and
  any refusal. **Hard Reset** turns on only then (hover when refused: *The reset can't run as it is: the note above
  says why*); **Cancel** runs nothing.
- **Reads**: on a thread, what the reset would throw away, bin or keep (`plan_hard_reset`); read again before the
  first command.
- **Plan**: with files for the bin, git's own check, which changes nothing (`git read-tree -n --reset -u <commit>`); the
  files named move to the bin (with `ctrlgit.discard.moveToTrash`), then `git -c submodule.recurse=false reset --hard -q
  <commit>`. In between, with the bin on, one `git diff --name-only` and a `stat` of what it does not list (the
  files the commit has and the index does not, those marked Assume Unchanged) find what was saved meanwhile, which goes
  to the bin too, before git writes over it (five times at most: a log written all along is named at the end, *Reset (hard) to
  <short hash>, but 'app.log' is saved again and again by another program: what it held is in the <bin>, but for what was
  written in the last moments.*); a folder that came where the commit has a file, or a
  file where it has a folder, stops the reset there: *Nothing was reset: 'b.txt/' came where the commit writes while the
  reset was being prepared. Move it away, or reset again to see what would go.*, and where the files the bin took are.
- **Thread**: *background*: the read and the reset each on a thread; the window keeps drawing.
- **Danger**: Destructive, because uncommitted changes are thrown away: asked with `ctrlgit.confirm.hardReset`
  (default on). With the question off, a reset that would throw away anything no commit holds is refused, and one that
  loses nothing runs at once.
- **Undo**: `undo.undo` puts back the commits the reset took off the branch (`git reset --keep HEAD@{1}`, *Undid the
  reset*), not the changes thrown away: those are in the bin when it was on.
- **After**: **Reset (hard) to <short hash>**, ending with *(in the Trash)* / *(in the Recycle Bin)* when files went
  there.
- **Refuses**: while an operation is stopped, in the question too: *Nothing was reset: a merge is in progress: Continue
  or Abort it first, then reset.* With the question off: *Nothing was reset: it would throw away <names>, which no commit holds, and the
  Hard Reset confirmation is off, so nothing was asked. Commit it, or stash it with the untracked files included,
  first; or turn the confirmation on (Settings → Confirmations → Hard Reset, the palette's Preferences: Confirmations)
  to see what goes and be asked.* (*them* for several). In the question (and in the status message with it off): a
  Git repository in a folder the reset would delete or write into, a file marked Skip Worktree or Assume Unchanged
  with local changes the commit changes; a repository whose `.git` is gone, where git would reset the one above it
  (`repo.refresh`); a file whose name is not valid UTF-8 (Linux) that the reset would throw away, delete or write over, or
  a folder of that name in its way: *Nothing was reset: 'citt�.txt' has a name that is not valid UTF-8, so CtrlGit can't
  tell what the reset would throw away there, nor move it to the Trash. Rename it or move it away, or commit or stash it, then
  reset again.* (one as the last commit has it stops nothing); the branch checked out can't be read (`changes.discard-all`: *Nothing was reset:
  branch 'main' can't be read, …*), as what no commit holds can't be told; a commit git refuses to write here (a file name this system can't have), before
  the bin; a change since the question that it did not name: the reset stops with
  nothing touched, saying *the working tree changed since the question*. On Windows, a file the reset would move to
  the bin, write or delete that another program holds open without sharing its deletion, looked at just before the
  bin: *Nothing was reset: '<file>' is open in another program, which keeps Windows from moving, deleting or replacing
  it, and the reset would stop at it halfway. Close it (or the program), then try again.*, bin on or off; a program
  that opens the file after that look, or a running program of the repository (its `.exe`), can still stop git
  halfway, which the message then says: *git stopped part way: the branch has not moved, and 'a.txt' is already as that
  commit has it. Reset again once this is solved, or discard it* (the files that are the commit's version, never a change of
  the user's). Failures: **Reset failed: <error>**.
- **Settings**: `ctrlgit.confirm.hardReset`, `ctrlgit.discard.moveToTrash`.
- **Uses**: `changes.discard` (the same guard and bin), `undo.undo`, `reflog.show`, `sync.force-push`.
- **Tested by**: `crates/ctrlgit-core/tests/saved_meanwhile.rs::reset_hard__a_file_saved_without_end_is_named_and_the_others_are_reset`,
  `crates/ctrlgit-core/tests/named_like_head.rs::reset_hard__goes_to_the_end_with_a_file_named_head`,
  `app/e2e_tests/rewrite.rs::e2e_hard_reset_is_cancelled_and_then_confirmed`,
  `repository_gone.rs::reset_hard__a_repository_without_its_git_folder_is_refused`,
  `odd_names.rs::reset_hard__a_changed_file_with_a_name_not_utf8_is_refused`,
  `odd_names.rs::reset_hard__beside_a_file_with_a_name_not_utf8_nothing_goes_of_still_works`,
  `repository_gone.rs::reset_hard__in_a_submodule_deinitialized_meanwhile_is_refused`,
  `app/e2e_tests/submodules.rs::reset_hard__e2e_the_tab_of_a_submodule_gone_never_resets_the_repository_above`,
  `app/e2e_tests/rewrite.rs::e2e_hard_reset_confirmation_waits_for_the_guard_and_names_what_goes_to_the_bin`,
  `app/e2e_tests/rewrite.rs::e2e_hard_reset_from_the_reflog_asks_the_same_question`,
  `app/e2e_tests/rewrite.rs::e2e_hard_reset_without_its_confirmation_refuses_to_throw_work_away`,
  `app/e2e_tests/rewrite.rs::e2e_hard_reset_refuses_what_changed_since_its_question`,
  `tests/hard_reset.rs::a_hard_reset_bins_the_work_of_the_tracked_files_and_nothing_a_commit_holds`,
  `tests/hard_reset.rs::a_hard_reset_bins_a_file_in_conflict_but_never_ends_a_merge`,
  `tests/hard_reset.rs::reset_hard__a_file_held_open_refuses_before_anything_is_touched` (Windows),
  `tests/halfway.rs::reset_hard__one_that_stops_part_way_says_the_branch_has_not_moved`,
  `tests/hard_reset.rs::reset_hard__a_commit_git_refuses_is_refused_before_the_bin`,
  `tests/halfway.rs::reset_hard__one_that_never_began_names_no_change_of_the_users`,
  `crates/ctrlgit-core/tests/saved_meanwhile.rs::reset_hard__a_file_saved_meanwhile_goes_to_the_bin_too`,
  `saved_meanwhile.rs::reset_hard__a_file_saved_while_the_plan_reads_is_kept`,
  `saved_meanwhile.rs::reset_hard__a_file_that_becomes_a_folder_is_no_save`,
  `saved_meanwhile.rs::reset_hard__a_folder_that_came_meanwhile_stops_it`,
  `saved_meanwhile.rs::reset_hard__a_file_in_place_of_a_folder_goes_to_the_bin`,
  `saved_meanwhile.rs::reset_hard__a_staged_change_put_back_by_hand_is_no_save`.

Acceptance:

- [ ] **Hard Reset (Discard Changes)…** opens **Hard Reset** at once with *Checking what the reset throws away…* and
      **Hard Reset** disabled until the read arrives.
- [ ] **Cancel** leaves the branch, the index and the files as they were.
- [ ] With a modified `a.txt`, the question names `a.txt`; confirming moves it to the bin, runs `git -c
      submodule.recurse=false reset --hard -q <commit>`, and says **Reset (hard) to <short hash>** ending with the bin.
- [ ] A file saved after the question that it did not name stops the reset with nothing touched.
- [ ] With `ctrlgit.confirm.hardReset` off and a modified file, nothing is reset and the status message starts with
      *Nothing was reset: it would throw away*; with a clean working tree the reset runs at once.
- [ ] A nested Git repository in a folder the reset would delete refuses the reset in the question.
- [ ] During a merge it is refused, and `MERGE_HEAD` stays.
- [ ] With a committed file `citt\xe0.txt` (Latin-1) changed, the question refuses it and names `citt�.txt`, bin on or off;
      with that file as committed, the reset runs.
- [ ] `Ctrl+Z` after the reset puts the branch back on its old tip with that commit's files.

### `reset.checkout-commit` — Check out a commit (detached HEAD)

Checks out a commit of the graph without a branch, to look at or build that version.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::checkout(root, ref_name) -> AppResult<String>`
  (`crates/ctrlgit-core/src/ops/branch.rs`), through `checkout_with_autostash` when `ctrlgit.checkout.autostash` is on.
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`checkout_branch`, `checkout_branch_in`),
  `crates/ctrlgit-ui/src/app/graph_tab.rs` (`GraphAction::Checkout`).
- **Entry points**: a commit's right-click menu in the graph **Check Out Commit (Detached HEAD)** (hover *Check out
  this commit, with no branch*); a reflog entry's **Check Out Commit (Detached HEAD)** (`reflog.checkout`).
- **Offered when**: on every commit row.
- **Asks**: nothing; when git's `merge.autoStash` would make the checkout stash and something would be deleted,
  **Autostash Would Delete Files**.
- **Plan**: `git checkout <full hash>`; when git refuses because uncommitted changes would be overwritten and
  `ctrlgit.checkout.autostash` is on, a stash of the changes with the message *CtrlGit autostash before checking out
  '<hash>'*, `git checkout <hash>` again, then that stash popped by its id.
- **Thread**: *background*, on the repository's serial worker; cancellable (a checkout cancelled halfway is
  `branch.cancelled-checkout`).
- **Danger**: None: git refuses to overwrite uncommitted changes.
- **Undo**: `undo.undo` (*Undid branch checkout*): `git checkout <branch before>`; `undo.redo` checks the commit out
  again.
- **After**: **Checked out '<hash>'** (with the autostash: *…; your uncommitted changes were stashed and applied
  again*); the top bar shows the detached `HEAD`; actions that need a branch say *HEAD is
  not on a branch*.
- **Refuses**: **Checkout failed: <error>**; a file git could not replace is named (*another program may have it
  open*).
- **Settings**: `ctrlgit.checkout.autostash`.
- **Uses**: `branch.checkout`, `undo.undo`, `branch.cancelled-checkout`.
- **Tested by**: `tests/ops_workflows_e2e.rs::bisect_optional_arguments_and_checkout_undo_are_supported`,
  `tests/file_in_use.rs::an_undone_checkout_with_a_file_in_use_is_an_error`.

Acceptance:

- [ ] **Check Out Commit (Detached HEAD)** on a commit runs `git checkout <hash>` and `git symbolic-ref HEAD` then
      fails (detached).
- [ ] With a local change git would overwrite and `ctrlgit.checkout.autostash` on, the change is stashed, the commit
      checked out and the change applied again.
- [ ] `Ctrl+Z` afterwards checks out the branch of before and says *Undid branch checkout*.
- [ ] With `ctrlgit.checkout.autostash` off and a change in the way, nothing moves and the status message starts with
      **Checkout failed:**.
