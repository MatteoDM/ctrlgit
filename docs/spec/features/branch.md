# Branches

Checking out, creating, renaming and deleting branches, their upstream and ahead/behind status, fast-forwards, the
clean-up of merged and gone branches, checkouts with uncommitted changes, and the drop menu of a branch dragged onto
another. The guide describes them in [§3 Branching, Tracking &
Fast-Forward](../../USER_GUIDE.md#3-branching-tracking--fast-forward) (except *Previewing Conflicts*, in `merge.`, and
*Tags*, in `tag.`) and [§19 Cross-Branch Drag and Drop](../../USER_GUIDE.md#19-cross-branch-drag-and-drop-operations).
A branch dragged to create a pull request is `pr.create`.

### `branch.checkout` — Check out a local branch

Switches the working tree to another local branch from the graph, the sidebar or the palette.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::checkout(root, ref_name) -> AppResult<String>`
- **Implemented in**: `CtrlGitApp::checkout_branch` / `checkout_branch_in` (`crates/ctrlgit-ui/src/app.rs`), reached
  from `BranchAction::Checkout`, `SidebarAction::CheckoutBranch`, `GraphAction::CheckoutBranch` and
  `handle_palette_pick` (`PickKind::SwitchBranch`, `app/actions.rs`); chips in `graph/canvas.rs`, rows in
  `sidebar/mod.rs`, menu in `branch_menu.rs`.
- **Entry points**: double-click a branch chip in the graph (a single click selects the commit); double-click a row
  of LOCAL, or `Enter` on it after a click; **Check Out Branch** in a branch's right-click menu; **Check Out
  '<name>'** in a commit's right-click menu; the palette.
- **Commands**: `PaletteCommand::SwitchBranch` (*Git: Check Out Branch…*, second step *Check Out Branch*: the local
  branches but the current one, marked *local*, then the remote branches, marked *remote*). Typing "switch", the
  command's old word, still finds it (interface review 0.33, B1).
- **Offered when**: the branch is not the one checked out (a double-click on the current branch's chip does nothing),
  and no merge, rebase, cherry-pick, revert or `git am` is stopped: the menus' entries are then off with the reason of
  **Refuses**. A bisect, and conflicts with no operation (a stash applied), do not turn it off.
- **Plan**: `git checkout --no-guess <branch> --` (`ops::checkout`; a name that is no branch, tag or commit any more
  is never taken for a file or a folder); a remote branch goes through `branch.track-remote`, a tag through
  `tag.checkout`. With `ctrlgit.submodules.updateAfterCheckout`, the submodule update of `submodule.update` follows.
  With a repository in a folder that runs commands of its own, and that a commit has as a submodule, the checkout is
  refused before anything moves (*Nothing was changed: the submodule '<path>' has settings or hooks of its own that
  run commands (trust this repository first)*), and *Trust This Repository?* follows (`repo.trust`).
- **Thread**: background, on the repository's queue of local jobs (`queue_local_job_in`), after the writes queued
  before it; cancellable (`sync.cancel`).
- **Danger**: None. Uncommitted changes git would overwrite make it refuse, or go through
  `branch.checkout-with-changes`. In a sparse checkout git writes over an untracked file where the branch has one,
  without refusing: CtrlGit refuses it first, in git's words (`sparse::refuse_to_write_over_untracked`, called by
  `checkout_step`), for a checkout, *Undo*, *Redo*, *Reset Local to Here* and a drop; for a merge and the like:
  `merge.into-current`. A file with the branch's own content, one git ignores
  (written over in every repository) and one out of the folders chosen are not refused. Elsewhere it costs one read of
  the setting, in process. Where the branch has a file and `HEAD` a gitlink (at that path or a folder above it) whose
  folder holds a repository, git deletes the repository with its `.git` and its uncommitted work and says only
  *Switched to*: CtrlGit refuses before git runs (`working_tree_guard::refuse_repositories_a_move_deletes`, one
  `git diff-tree HEAD <branch>`), as `reset.hard` does. So too when the folder is a submodule's that is not checked out
  and holds files, which no list shows: *'lib/' is the folder of a submodule that is not checked out, and '<branch>' has
  a file there: git would delete it with the files of yours it holds ('lib/mine.txt'), which no list shows. Move them
  elsewhere first, then try again.*; and when `HEAD` has a folder of files there that is a repository of its own. The same check guards every checkout of a branch or commit,
  `git reset --keep` (a drop, Undo and Redo), the fast-forward of `branch.track-remote`, `git stash branch`
  (`stash.branch`, against the stash's parent), *Check Out Pull Request* (`pr.checkout`) and, inside the submodules,
  every update of them (`submodule.update`). With `submodule.recurse` on git moves the submodules too, also one the
  commit brings back over a folder left there with its repository (by a *Hard Reset*, a merge), and what is in them goes the same way: the check looks inside those that move (`submodule::refuse_what_a_recursive_move_deletes`;
  with the setting off, one read of it, in process). git also writes over the changes to tracked files in a submodule it
  moves, and in one inside a submodule it takes away, without a word (but one only deleted, which it puts back): refused, with one `git status`, one `git ls-files
  -v` and one `git diff-tree` in each of those (a bisect too, for the commit git would pick): *Nothing was changed: 'lib/k'
  is changed, or not tracked, in a submodule that git moves too (submodule.recurse is on), and git would write over it. Commit, stash or discard it in the
  submodule first, then try again.* No autostash then: a stash does not hold them. An untracked file there refuses only where
  the submodule's new commit has another one; an ignored one is written over as in every checkout. A gitlink staged here
  that the branch has as `HEAD` does moves nothing. A merge, a rebase and the like look too, commit by commit:
  `merge.into-current`.
- **Undo**: `undo.undo` checks the previous branch out again (the reflog's `checkout: moving from A to B`).
- **After**: the status message *Checked out '<branch>'*; the label shows *Checking out '<branch>'…* while it runs.
  Leaving commits made on a detached `HEAD` that nothing names, as git warns (not of commits that are all somebody else's, by their
  committer: none of the addresses this `HEAD`'s reflog has, nor `user.email`): *… 2
  commits are on no branch now, the last is <hash> <subject>: the Reflog has them, to create a branch there.* (a
  warning in the status bar; no git command more, and nothing said where a branch, a tag or a stash has them). Without
  a reflog it gives `git branch <new name> <hash>` instead.
- **Refuses**: palette: "Open a repository first", "The repository has no commit yet", "Finish or abort the operation
  in progress first". While an operation is stopped, before git runs, from every way to check something out (a branch,
  a commit, a tag, a new branch, a branch from a stash, a pull request, the start of a bisect): *A rebase is in
  progress: Continue or Abort it first, then check out. Nothing was changed.* (*A merge*, *A cherry-pick*, one of the
  graph too, which git runs as a rebase, *A revert*, *A git am*); `git checkout` would forget the merge, or let the
  rebase go on on the other branch. A name that is gone: *There is no branch or commit '<name>' here any more: nothing
  was changed.* A git refusal is said as *Checkout failed: <git's message>*. A file git could not replace is
  `branch.file-in-use`. A repository in the way: *Checkout failed: 'a/' is a Git repository where '<branch>' has a
  file: git would delete it with its uncommitted work (and the history a .git folder holds), and CtrlGit does not
  delete repositories. Deinitialize it first if it is a submodule (the history of a submodule stays), or move it out
  of this repository's folder, then try again.*, nothing changed. Where the branch has a folder or nothing at that
  path git leaves the repository, and the checkout runs.
- **Settings**: `ctrlgit.checkout.autostash`, `ctrlgit.submodules.updateAfterCheckout`.
- **Uses**: `branch.checkout-with-changes`, `branch.file-in-use`, `undo.undo`, `app.command-palette`.
- **Tested by**: `crates/ctrlgit-core/tests/left_behind.rs::branch_checkout__says_the_commits_left_on_no_branch`,
  `left_behind.rs::branch_checkout__says_nothing_of_commits_a_name_keeps`,
  `crates/ctrlgit-ui/src/app/e2e_tests/names_left.rs::branch_checkout__e2e_says_the_commits_left_on_no_branch`,
  `crates/ctrlgit-core/tests/reftable.rs::branch_checkout__a_remote_branch_of_a_reftable_repository_makes_its_local_branch`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::branch_checkout__recurse_refuses_over_a_file_where_a_folder_not_utf8_was`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::branch_checkout__recurse_refuses_over_a_file_where_a_folder_of_the_submodule_was`,
  `app/e2e_tests/double_clicks.rs::branch_checkout__a_double_click_that_moves_the_rows_checks_out_nothing`,
  `app/e2e_tests/double_clicks.rs::branch_checkout__a_double_click_on_one_branch_checks_it_out`,
  `app/e2e_tests/double_clicks.rs::branch_checkout__a_double_click_on_a_menu_entry_is_not_one_on_the_row_under_it`,
  `app/e2e_tests/double_clicks.rs::branch_checkout__a_double_click_right_after_a_change_of_tab_checks_the_branch_out`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::branch_checkout__recurse_refuses_over_changes_left_where_the_submodule_was`,
  `submodules_keep_their_work.rs::branch_checkout__recurse_takes_back_a_clean_folder_and_leaves_a_clone_of_the_users`,
  `submodules_keep_their_work.rs::branch_checkout__recurse_refuses_over_changes_left_in_a_nested_submodule`,
  `crates/ctrlgit-core/tests/sparse_keeps_untracked.rs::branch_checkout__in_a_sparse_checkout_refuses_to_write_over_an_untracked_file`,
  `sparse_keeps_untracked.rs::branch_checkout__in_a_sparse_checkout_runs_over_a_file_with_the_same_content`,
  `sparse_keeps_untracked.rs::branch_checkout__in_a_sparse_checkout_goes_back_to_a_submodule_still_on_disk`,
  `sparse_keeps_untracked.rs::branch_checkout__in_a_sparse_checkout_refuses_to_write_into_a_nested_repository`,
  `sparse_keeps_untracked.rs::branch_checkout__asks_nothing_more_where_nothing_is_sparse`,
  `crates/ctrlgit-core/tests/checkout_refusals.rs::branch_checkout__is_refused_while_an_operation_is_stopped_and_nothing_changes`,
  `checkout_refusals.rs::branch_checkout__is_not_refused_during_a_bisect_nor_with_conflicts_of_a_stash`,
  `checkout_refusals.rs::branch_checkout__a_rebase_stopped_at_an_edit_ends_on_its_own_branch`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::branch_checkout__e2e_off_with_the_reason_while_a_rebase_is_stopped`,
  `branches.rs::branch_checkout__e2e_on_again_when_the_operation_ended_and_during_a_bisect`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_graph_branch_label_checks_out_on_double_click_only`,
  `branches.rs::e2e_sidebar_checks_out_a_branch_from_its_context_menu`,
  `branches.rs::e2e_the_sidebar_rows_are_reached_with_the_arrows_and_enter_checks_out`,
  `e2e_tests/palette.rs::e2e_the_palette_switches_and_merges_branches_in_two_steps`,
  `crates/ctrlgit-core/src/ops/tests.rs::test_live_checkout_and_fast_forward`,
  `crates/ctrlgit-core/tests/checkout_over_a_gitlink.rs::branch_checkout__refuses_a_branch_with_a_file_where_a_repository_is`,
  `checkout_over_a_gitlink.rs::branch_checkout__refuses_a_file_above_a_repository_deeper_in`,
  `checkout_over_a_gitlink.rs::branch_checkout__refuses_a_submodule_whose_history_is_in_the_git_directory`,
  `submodule_over_a_gitlink.rs::branch_checkout__refuses_where_submodule_recurse_would_delete_a_repository_in_a_submodule`,
  `submodule_over_a_gitlink.rs::branch_checkout__looks_at_what_a_partial_clone_downloads_with_submodule_recurse`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::branch_checkout__recurse_refuses_over_submodule_changes`,
  `submodules_keep_their_work.rs::branch_checkout__recurse_refuses_nothing_git_leaves_alone`,
  `submodules_keep_their_work.rs::branch_checkout__keeps_the_files_in_a_submodule_not_checked_out`,
  `submodules_keep_their_work.rs::branch_checkout__keeps_a_repository_made_in_a_tracked_folder`,
  `submodules_keep_their_work.rs::branch_checkout__keeps_a_submodule_whose_name_is_not_utf8`,
  `checkout_over_a_gitlink.rs::branch_checkout__runs_where_the_branch_has_a_folder_or_nothing`,
  `checkout_over_a_gitlink.rs::branch_checkout__reads_the_branch_not_a_tag_of_its_name`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::branch_checkout__recurse_refuses_over_an_untracked_file_in_the_submodule`,
  `submodules_keep_their_work.rs::branch_checkout__recurse_leaves_a_submodule_staged_where_it_is`.

Acceptance:

- [ ] In a sparse checkout with `app` chosen, `app/new.rs` not added and in `other` too: checking `other` out puts the
      file in a stash, named, as in any repository; with the autostash off it is refused naming it.
- [ ] A rebase stopped at a conflict: *Check Out '<name>'* in the menus is off with *A rebase is in progress: Continue
      or Abort it first, then check out*, a double-click on a chip says the same, and the branch does not change. Once
      the rebase is aborted, and during a bisect, the checkout runs.
- [ ] A double-click on the chip of branch `feature` runs `git checkout --no-guess feature --` and the status says
      *Checked out 'feature'*; a single click only selects its commit.
- [ ] On `main`, where `a` is a repository (a gitlink, with a change inside), checking out `old`, where `a` is a file,
      is refused naming `'a/'`: `git checkout` does not run, and `a/.git` and the change are still there.
- [ ] *Git: Check Out Branch…* lists every local branch but the current one, then the remote
      branches; picking `feature` checks it out.
- [ ] With a merge in progress the palette shows *Git: Check Out Branch…* dimmed with "Finish or abort the operation in
      progress first".
- [ ] After the checkout, Undo (`Ctrl+Z`) brings back the branch checked out before.
- [ ] A double-click on the chip of the branch checked out starts no git command.
- [ ] With `submodule.recurse` on, a checkout that brings a submodule back over changes left in its folder is refused
      and names the files.
- [ ] Two clicks of which the first opens a repository, closes the menu or the view it was on, or moves the rows, check out
      nothing: a double click is two clicks on the same branch (`double_click::on`).

### `branch.checkout-with-changes` — Check out or create a branch with uncommitted changes

When git refuses to switch because uncommitted changes would be overwritten, CtrlGit stashes them, switches and puts
them back on the new branch, as other git clients do.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::checkout_with_autostash(root, target, checkout) -> AppResult<(T, Option<String>)>`,
  with the guard `ops::working_tree_guard::autostash_refusal` and `autostash_push`.
- **Implemented in**: the jobs of `checkout_branch_in`, `create_branch_job` and `reset_local_to_remote_job`
  (`crates/ctrlgit-ui/src/app.rs`).
- **Entry points**: every checkout of `branch.checkout`, `branch.track-remote`, `tag.checkout`, `branch.create` and
  `branch.reset-local-to-remote`.
- **Offered when**: `ctrlgit.checkout.autostash` is on and git refused with *would be overwritten by checkout* or *not
  uptodate. Cannot merge*.
- **Reads**: the stash tip before and after (`git for-each-ref --format=%(objectname) refs/stash`), so that the stash
  applied is the one just made, by its commit id, never an older one with the same message.
- **Plan**: the checkout; on the refusal, a stash of the working changes, untracked files included, with the message
  *CtrlGit autostash before checking out '<target>'*; the checkout again; the stash applied back by its id, the staged
  changes staged. On Linux and macOS the files come back with the permissions they had (`ops/permissions.rs`: one `git
  status --untracked-files=all` before the stash), of which a stash keeps only the executable bit. The line endings are
  the stash's: with `core.autocrlf=true` a file of `\n` comes back with `\r\n`.
- **Thread**: background, in the checkout's job; cancellable (`branch.cancelled-checkout`).
- **Danger**: None: nothing is thrown away. When applying the changes conflicts with the new branch, the files keep
  conflict markers and the stash is kept.
- **Undo**: `undo.undo` takes back the checkout; the stash, when kept, is in STASHES.
- **After**: the checkout's message, then *; your uncommitted changes were stashed and applied again*; or *your
  uncommitted changes conflict with it: resolve the conflicts (they are also kept in the stash <name>)*; or *your
  uncommitted changes to tracked files were applied again, but not your untracked files, which are kept in the stash
  <name>: …*.
- **Refuses**: the stash is not made and git's refusal stands, followed by why, when it would destroy what it never
  saves: a broken or bare repository in an untracked folder, a file whose name git keeps in no stash (`stash.save`), a file marked *Assume Unchanged* with local changes; and
  when a file marked *Skip Worktree* has local changes the target changes, named by git's refusal or not (git names
  one kind of refusal only: a checkout the untracked files in the way first, `git reset --keep` of
  `branch.reset-local-to-remote` the first file it stops at). Read on the refusal only
  (`marked_changes_the_target_changes`): `git ls-files -v`, one `git diff --name-only -z --no-renames --no-ext-diff
  HEAD <target>` met in memory with the marked files (a sparse checkout marks every file outside its cone: one diff,
  whatever their number), then `git ls-files -s` and `git hash-object` of the marked files it changes that are on
  disk. The
  stash does not take such a change, so git would refuse again after it: *'<file>' is marked Skip Worktree and has local changes that '<target>' changes: … Turn Skip
  Worktree off for it (Locally Ignored Files), then check out again; or commit or stash your changes yourself.* A
  stash saved but not cleaned is said with *'<target>' was not checked out.* A checkout that fails after the stash
  and cannot put the changes back is done in part (`AppError::PartlyDone`), git's error followed by where the changes
  are.
- **Settings**: `ctrlgit.checkout.autostash` (on by default; off, the checkout is refused as with git).
- **Uses**: `branch.checkout`, `stash.save`, `conflict.resolve`.
- **Tested by**: `ctrlgit-core/tests/permissions_kept.rs::branch_checkout__the_changes_set_aside_come_back_with_their_permissions`,
  `crates/ctrlgit-core/tests/sparse_keeps_untracked.rs::branch_checkout_with_changes__in_a_sparse_checkout_keeps_the_untracked_file_in_the_stash`,
  `e2e_tests/branches.rs::e2e_a_branch_created_at_a_commit_takes_the_changes_git_would_refuse_along`,
  `crates/ctrlgit-core/tests/discard_protections.rs::the_autostash_keeps_a_broken_repository_in_an_untracked_folder`,
  `discard_protections.rs::the_autostash_keeps_a_bare_repository_in_an_untracked_folder`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::reset_local_to_remote_refuses_to_overwrite_changes_unless_autostashed`,
  `crates/ctrlgit-core/tests/file_in_use.rs::an_autostashed_checkout_with_a_file_in_use_brings_the_changes_back_and_says_so`,
  `discard_protections.rs::branch_checkout_with_changes__a_skip_worktree_change_the_branch_changes_is_refused_before_the_stash`,
  `discard_protections.rs::branch_reset_local_to_remote__a_skip_worktree_change_is_refused_before_the_stash`,
  `discard_protections.rs::branch_reset_local_to_remote__a_skip_worktree_change_git_does_not_name_is_refused_too`,
  `crates/ctrlgit-core/tests/discard_invariants_generated.rs::the_seeds_of_the_classes_fixed_stay_fixed` (class 5),
  `discard_protections.rs::branch_checkout_with_changes__a_large_sparse_checkout_reads_the_branch_in_one_diff`.

Acceptance:

- [ ] An untracked private key with permissions `0600` still has them after a checkout that stashed it and put it back.
- [ ] A change to `a.txt`, which `other` changes too, is carried to `other` and the status ends with *your uncommitted
      changes were stashed and applied again*; the stash list is as before.
- [ ] A change that conflicts with `other` leaves `a.txt` with conflict markers and the stash *CtrlGit autostash
      before checking out 'other'* in the list.
- [ ] With a bare repository in an untracked folder nothing is stashed and the checkout's refusal says why.
- [ ] With `ctrlgit.checkout.autostash` off the checkout fails with git's *would be overwritten by checkout*.
- [ ] In a sparse checkout with thousands of files outside its cone, a checkout refused for a change reads the
      branch's changed files with a single `git diff --name-only`.

### `branch.track-remote` — Check out a remote branch as its local branch

A remote branch (`origin/feature-auth`) is checked out as the local branch of its name: created tracking it, or checked
out and brought up to date when it already tracks it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::checkout(root, "origin/feat") -> AppResult<String>`, with
  `ops::checkout_autostashes` deciding the autostash question.
- **Implemented in**: `CtrlGitApp::checkout_branch_in` and `reset_local_prompt` (`crates/ctrlgit-ui/src/app.rs`);
  `DropAction::CheckoutRemote` in `run_drop_action` (`app/actions.rs`).
- **Entry points**: double-click a remote branch chip or its row in REMOTE (`Enter` too); **Check Out '<origin/b>' as
  '<b>'** / **Check Out '<b>'** in its menu; a remote branch dropped on the LOCAL header (*Check Out '<origin/b>' as
  '<b>'*); the palette's *Git: Check Out Branch…* on a remote branch (its command is on
  `branch.checkout`).
- **Asks**: **Branch Has Diverged** when the local branch tracks it and both have commits of their own: **Reset Local
  to Here** (`branch.reset-local-to-remote`) or **Checkout Local**, *Cancel (Esc)*. The autostash question
  (*Autostash Would Delete Files*) when `merge.autoStash` would make the fast-forward stash and delete files.
- **Reads**: for the autostash question, the configuration of `<b>` first (in process; with "Git only" two `git
  config`), and only when it turns the autostash on the references, the upstream and the history; then
  `git rev-list --left-right --count refs/heads/<b>...<remote>`; when behind,
  `git rev-parse --symbolic-full-name <b>@{upstream}`.
- **Plan**: no local branch: `git checkout -b <b> --track <origin/b>` (else, remote not configured,
  `git checkout -b <b> <origin/b>`). A local branch: `git checkout <b>`, then, when it tracks that remote branch and is
  only behind, `git merge --ff-only <origin/b>`. A remote branch named like a local branch is named
  `refs/remotes/origin/b`.
- **Thread**: background; cancellable.
- **Danger**: None.
- **Undo**: `undo.undo` takes back the checkout.
- **After**: *Checked out '<b>' tracking '<origin/b>'*, *Checked out '<b>' and fast-forwarded it to '<origin/b>'*,
  *Checked out '<b>', <n> commit(s) behind '<origin/b>': it tracks '<other>', so it was not moved*, *Checked out
  '<b>', which has diverged from '<origin/b>' (<a> ahead, <n> behind): pull to integrate, or reset it to '<origin/b>'*.
- **Refuses**: *Checkout failed: <git's message>*; a checkout done in part adds *'<b>' was not brought up to date with
  '<origin/b>'.* A repository where the branch has a file is refused as in `branch.checkout`; one where only the
  fast-forward would delete it leaves the branch checked out and says *Checked out '<b>', but could not fast-forward
  it to '<origin/b>': '<a>/' is a Git repository where …*. So does an untracked file the fast-forward would write
  over, in a sparse checkout too, where git would not refuse it (`sparse::refuse_a_fast_forward_over_untracked`): *…
  The following untracked working tree files would be overwritten by merge: …*.
- **Settings**: `ctrlgit.checkout.autostash`.
- **Uses**: `branch.reset-local-to-remote`, `branch.checkout-with-changes`, `branch.file-in-use`.
- **Tested by**: `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::checkout_of_a_remote_branch_says_when_the_local_one_has_diverged`,
  `ops_workflows_e2e.rs::checkout_of_a_remote_branch_fast_forwards_only_the_branch_tracking_it`,
  `crates/ctrlgit-core/tests/branch_ops.rs::checking_out_a_remote_branch_named_in_full_takes_it_not_a_local_branch_of_its_name`,
  `branch_ops.rs::checking_out_a_remote_branch_reads_the_local_branch_not_a_tag_of_its_name`,
  `e2e_tests/remotes.rs::e2e_checking_out_a_rewritten_remote_branch_offers_reset_local_to_here`,
  `remotes.rs::e2e_a_remote_branch_beside_a_local_branch_of_its_name_is_the_one_acted_on`,
  `crates/ctrlgit-core/tests/git_autostash.rs::branch_track_remote__git_only_reads_the_configuration_before_the_references`,
  `git_autostash.rs::merge_autostash_in_an_included_file_or_an_onbranch_include_is_read_as_git_reads_it`,
  `crates/ctrlgit-core/tests/sparse_keeps_untracked.rs::branch_track_remote__in_a_sparse_checkout_does_not_fast_forward_over_an_untracked_file`,
  `sparse_keeps_untracked.rs::branch_track_remote__in_a_sparse_checkout_fast_forwards_where_nothing_is_lost`.

Acceptance:

- [ ] In a sparse checkout, a double-click on `origin/feat` with `feat` behind it and an untracked `app/new.rs` that
      `origin/feat` has: `feat` is checked out where it was, the file stays, and the status names it.
- [ ] Double-clicking `origin/feature-auth` with no local `feature-auth` runs `git checkout -b feature-auth --track
      origin/feature-auth`.
- [ ] A local `feature-auth` tracking it and 2 commits behind is checked out and fast-forwarded with `git merge
      --ff-only`; the status says *fast-forwarded it to 'origin/feature-auth'*.
- [ ] A local `main` tracking `origin/main` is never moved by a double-click on `upstream/main`, and the status says
      it tracks `origin/main`.
- [ ] A local branch that has diverged opens **Branch Has Diverged** before any git command runs.
- [ ] With "Git only" and no autostash setting, deciding the autostash question of `origin/feature` runs at most two
      `git config` and no `git show-ref`; with `merge.autoStash` on, no `show-ref` of a name already full.
- [ ] `merge.autoStash` in a file the global configuration includes with `includeIf "hasconfig:remote.*.url:…"`, beside
      an `includeIf "onbranch:…"`, makes the checkout of a remote branch whose local branch is behind ask.

### `branch.reset-local-to-remote` — Reset the local branch to its remote branch

After someone rebased or force-pushed a branch, moves the local branch that tracks it to the remote one, dropping the
commits only the local branch has.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::reset_branch_to_remote(root, remote_branch) -> AppResult<String>`
- **Implemented in**: `reset_local_to_remote_job` and `CtrlGitApp::reset_local_prompt` (`crates/ctrlgit-ui/src/app.rs`),
  `BranchAction::ResetLocalToRemote` (`app/actions.rs`); dialog `PromptModal::ResetLocalToRemote`
  (`app/prompt_modal.rs`).
- **Entry points**: **Reset Local '<b>' to Here…** in the menu of a remote branch (its chip, its sidebar row), and
  **Reset Local '<b>' to '<origin/b>'…** in its commit's (submenu **Branches on This Commit**), in the warning's color,
  when the local branch tracking it points elsewhere; **Reset Local to Here** in **Branch Has Diverged**.
- **Asks**: **Branch Has Diverged** (both sides have commits) or **Reset Local Branch**: the situation, *Reset Local to
  Here moves '<b>' to '<origin/b>' and drops the <n> commit(s) only '<b>' has (Undo brings them back). Uncommitted
  changes are kept.*; buttons **Reset Local to Here**, **Checkout Local**, *Cancel (Esc)*.
- **Plan**: `git checkout <b>` when it is not checked out, `git rev-list --count <origin/b>..HEAD`,
  `git reset --keep <origin/b>`. No local branch: as `branch.track-remote`.
- **Thread**: background; cancellable.
- **Danger**: Confirm, because the local branch's own commits leave it (the dialog says how many); `--keep`, never
  `--hard`, so uncommitted changes stay.
- **Undo**: `undo.undo` puts the dropped commits back (the reset is a `reset:` entry of the reflog).
- **After**: *Reset '<b>' to '<origin/b>'*, or *Reset '<b>' to '<origin/b>', dropping <n> commit(s) only '<b>' had
  (Undo brings them back)*.
- **Refuses**: *No local branch tracking '<origin/b>' points elsewhere: nothing to reset*; *'<x>' is not a remote
  branch.*; during a merge, rebase, cherry-pick or revert (`undo::refuse_during_operation`); *Reset failed: <git's
  message>* when changes would be overwritten and autostash is off. A repository `git reset --keep` would delete (a
  gitlink's folder where the remote branch has a file) is refused before it, as in `branch.checkout` (*Reset failed:
  'a/' is a Git repository where 'origin/b' has a file: …*); after a checkout of the branch it says *Checked out
  '<b>', but it was not reset to '<origin/b>': …*.
- **Settings**: `ctrlgit.checkout.autostash`.
- **Uses**: `branch.checkout-with-changes`, `undo.undo`, `reset.to-commit`.
- **Tested by**: `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::reset_local_to_a_rewritten_remote_branch_keeps_changes_and_can_be_undone`,
  `ops_workflows_e2e.rs::reset_local_to_remote_refuses_to_overwrite_changes_unless_autostashed`,
  `crates/ctrlgit-core/tests/branch_ops.rs::resetting_a_branch_to_its_remote_branch_takes_it_not_a_local_branch_of_its_name`,
  `crates/ctrlgit-core/tests/file_in_use.rs::reset_local_to_remote_stops_after_a_checkout_with_a_file_in_use`,
  `e2e_tests/remotes.rs::e2e_checking_out_a_rewritten_remote_branch_offers_reset_local_to_here`,
  `crates/ctrlgit-core/tests/checkout_over_a_gitlink.rs::branch_reset_local_to_remote__refuses_a_remote_branch_with_a_file_where_a_repository_is`.

Acceptance:

- [ ] Reset Local to Here on `origin/feat`, rewritten on the remote, runs `git reset --keep origin/feat` and the status
      names the number of commits dropped.
- [ ] An uncommitted change survives the reset.
- [ ] Undo afterwards puts `feat` back on its old commit.
- [ ] With no local branch pointing elsewhere the status says *nothing to reset* and no git command runs.

### `branch.file-in-use` — A file in use during a checkout

On Windows a file another program holds open cannot be replaced: git asks whether to retry, and CtrlGit shows the
question; a checkout that went on without the file says so as an error that names it.

- **Kind**: View
- **Function**: the question of git's retry prompt in `crates/ctrlgit-ui/src/askpass_dialog.rs` (`PromptKind::Retry`);
  the message of `ctrlgit_core::ops::partial::checkout_step` (`files_git_could_not_update`).
- **Implemented in**: `askpass_dialog.rs`; the partly-done result handled in `app/messages.rs`
  (`AppError::PartlyDone`, `note_post_checkout_failure`).
- **Entry points**: any command started by the user that replaces or deletes files: a checkout, a stash, a reset, a
  submodule update.
- **Asks**: **File in Use** with the file's name: **Retry** (`Enter`), **Skip** (`Escape`), **Skip All**. Commands
  CtrlGit runs in the background never ask.
- **Thread**: the command waits on its thread; the window keeps drawing; *Cancel* closes the dialog with the command.
- **After**: a skipped file gives, in place of *Checked out*, *Switched to '<other>', but '<path>' could not be
  updated: another program may have it open. Close it, then use Discard on that file to bring the branch's version.*
  The submodules still follow the commit checked out.
- **Uses**: `changes.discard`, `submodule.update`, `sync.cancel`.
- **Tested by**: `e2e_tests/remotes.rs::e2e_a_file_in_use_asks_to_retry_and_skip_all_answers_the_rest_of_its_command`,
  `e2e_tests/branches.rs::e2e_a_checkout_with_a_file_in_use_says_so_and_does_not_report_success`,
  `branches.rs::e2e_the_submodules_follow_a_checkout_with_a_file_in_use_and_its_message_stays`,
  `crates/ctrlgit-core/tests/file_in_use.rs::a_checkout_that_cannot_update_a_file_is_an_error_that_names_it`,
  `file_in_use.rs::a_checkout_names_every_file_it_could_not_create_replace_or_delete`,
  `file_in_use.rs::a_remote_branch_checked_out_with_a_file_in_use_is_an_error`.

Acceptance:

- [ ] A checkout git cannot finish because `dir/b.txt` is in use shows **File in Use** naming `dir/b.txt`.
- [ ] **Skip All** answers the other files of that command without asking again.
- [ ] A checkout that skipped `dir/b.txt` is reported as an error naming it, never as *Checked out*.
- [ ] A background fetch never opens the dialog.

### `branch.cancelled-checkout` — A checkout stopped halfway

A checkout cancelled, or failed, while git was writing files leaves HEAD where it was and the files git had written as
changes; a dialog offers the way back or forward.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::put_back_half_done(root, target, paths) -> AppResult<PutBack>`
  (`ops/index.rs`), `ops::written_by_a_failed_checkout`, `ops::autostash_id`, `ops::pop_autostash_id`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/half_done.rs` (`CheckingOut`, `render_cancelled_checkout`), dialog
  `PromptModal::CheckoutCancelled`; `HalfDone` in `app/action_check.rs`.
- **Entry points**: opens by itself after **Cancel** stopped, or git failed, an action that checks out and had changed
  files: `branch.checkout`, `branch.create`, `branch.reset-local-to-remote`, `stash.branch`.
- **Reads**: after a failure, on a thread, which of the files that changed are git's (`git hash-object`, `git
  cat-file`): none, and no dialog opens.
- **Asks**: **Checkout Cancelled**, or **Checkout Not Finished** with git's error: **Put Back '<branch>'**; **Finish
  Checking Out '<other>'**, **Finish Creating '<new>'** or **Finish Resetting '<branch>'**; **Leave As Is** (`Esc`).
- **Plan**: *Put Back*: `git restore --worktree` and `git clean -fd` on the files git wrote that are still the target's
  version, then the autostash applied again by its id; *Finish*: the same, then the action again (with autostash as
  set). The target is the commit whose files git was writing: a new branch's start, the remote branch of a reset, the local
  branch of a remote one that has it. After a *Reset Local to Here* that had switched branch, *Put Back* checks out the
  branch of before, then applies the autostash. Where git had written the index too (it makes a new branch last), git
  itself goes back, `git read-tree -m -u <target> HEAD`, refused with nothing changed over a file saved since, or one in the
  way, ignored or not; *Finish* then goes on with the files as they are.
- **Thread**: background.
- **Danger**: None: only files that are the version of the branch being checked out are put back; one saved meanwhile
  is left and named.
- **Undo**: not undone; the autostash, when not applied, stays in STASHES under its id.
- **After**: the status says *Checkout cancelled: git had already changed <n> files, which now show as changes on
  '<branch>'. Discard them to go back to where you were (your changes listed before are not among them).* Cancelled once
  git had switched, no dialog: *Checkout cancelled, but git had already switched to '<other>'. Your own changes are kept
  in the stash <name>: apply it to have them back.* (*…, and had not reset it.* for a reset). A failure keeps git's error in the status bar.
- **Refuses**: an autostash dropped by hand: *Put Back* and *Finish* say it is gone and apply nothing. *Could not put the
  files back: Nothing was put back: git had written '<commit>' in the staging area too, and going back is refused: …*.
- **Uses**: `sync.cancel`, `branch.checkout-with-changes`, `stash.apply`.
- **Tested by**: `e2e_tests/jobs.rs::e2e_a_checkout_cancelled_halfway_says_what_git_had_already_changed`,
  `jobs.rs::e2e_put_back_after_a_cancelled_checkout_leaves_only_the_users_change`,
  `jobs.rs::e2e_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes`,
  `jobs.rs::e2e_put_back_never_applies_an_older_stash_with_the_autostashs_message`,
  `crates/ctrlgit-core/tests/cancelled_checkout.rs::put_back_half_done_touches_only_the_files_git_wrote`,
  `cancelled_checkout.rs::put_back_half_done_keeps_a_change_the_list_did_not_show_before`,
  `e2e_tests/half_done.rs::branch_create__e2e_one_cancelled_part_way_is_put_back_or_finished`,
  `half_done.rs::branch_reset_to_remote__e2e_one_cancelled_part_way_is_put_back_or_finished`,
  `half_done.rs::branch_checkout__e2e_cancelled_after_the_switch_names_the_stash`,
  `half_done.rs::branch_checkout__e2e_one_that_fails_part_way_offers_to_put_back`,
  `half_done.rs::branch_checkout__e2e_one_refused_says_nothing_of_a_file_the_user_deleted`,
  `half_done.rs::branch_reset_to_remote__e2e_put_back_returns_to_the_branch_of_before`,
  `half_done.rs::branch_track_remote__e2e_one_that_fails_part_way_leaves_only_the_users_changes`,
  `half_done.rs::branch_track_remote__e2e_put_back_with_the_local_branch_behind_leaves_no_file`,
  `half_done.rs::branch_reset_to_remote__e2e_put_back_goes_on_after_a_failed_hook`,
  `crates/ctrlgit-core/tests/halfway.rs::branch_track_remote__put_back_takes_the_index_back_too`,
  `halfway.rs::stash_pop__is_kept_while_one_of_its_changes_is_not_in_the_files`.

Acceptance:

- [ ] A checkout cancelled after git wrote files opens **Checkout Cancelled** and HEAD is still on the old branch.
- [ ] **Put Back** leaves only the user's own change as a change.
- [ ] After an autostash checkout, **Finish Checking Out** ends on the other branch with the user's changes back.
- [ ] An older stash with the same message is never applied.
- [ ] A new branch cancelled halfway: **Put Back** leaves no file of git's, **Finish Creating** ends on the branch.
- [ ] A checkout that fails halfway opens **Checkout Not Finished**; one git refused before writing opens nothing.

### `branch.create` — Create a branch

Creates a branch at HEAD, at a commit, a tag or a branch, and checks it out.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::create_branch(root, name, at, checkout_after) -> AppResult<()>`
- **Implemented in**: `create_branch_job` (`crates/ctrlgit-ui/src/app.rs`), `DialogRun::CreateBranch`
  (`app/dialog_runs.rs`); dialog `PromptModal::CreateBranch` (`app/prompt_modal.rs`).
- **Entry points**: the action bar's **Branch** (at HEAD); **Create Branch Here…** in the menu of a commit, a branch,
  a remote branch or a tag; the palette.
- **Commands**: `PaletteCommand::CreateBranch` (*Git: Create New Branch…*, at HEAD).
- **Asks**: **Create Branch**: *Create new branch starting at <rev>*, **Branch name:** (empty), **Create &
  Checkout** or *Cancel*. The name's problem is said under the field while it is typed, and the button stays off.
- **Plan**: `git checkout -b <name> <at>` (while an operation is stopped, `git branch <name> <at>`).
- **Thread**: background; cancellable.
- **Danger**: None.
- **Undo**: `undo.undo` checks out the branch of before; the new branch stays.
- **After**: *Created and checked out '<name>'*; then the submodule update when set.
- **Refuses**: palette: "The repository has no commit yet". While an operation is stopped the branch is created and
  not checked out (`git branch <name> <at>`): the button reads **Create Branch** and the line under the field says *A
  rebase is in progress: the branch is created, and not checked out.* Under the field: *A branch named '<name>'
  already exists*, *A branch named '<other>' exists: git can't also have '<name>' below it. Rename or delete '<other>'
  first*, *'<name>' is a folder of branches ('<other>'): git can't also have a branch named '<name>'*, and the rules
  of `ops::ref_name_problem` (*A name can't contain spaces: use "-" or "_"*, *A name can't start with "-"*, *No part
  of a name can end with ".lock"*, …). Where the disk ignores case (looked at, not read from `core.ignoreCase`; not with a `reftable`), a name
  that differs only by case from a branch there: *A branch named 'feat' exists, and this disk does not tell 'Feat' from
  it: git would take one for the other. Give it another name, or rename that
  one*; the core refuses it too, for every new branch (a
  checkout of a remote branch, a worktree, a branch from a stash), reading the names in process, and only on such a disk. git's refusal: *Error: <message>*. A repository the checkout of `<at>` would
  delete is refused as in `branch.checkout`, before the branch is made.
- **Settings**: `ctrlgit.checkout.autostash`, `ctrlgit.submodules.updateAfterCheckout`.
- **Uses**: `branch.checkout-with-changes`.
- **Tested by**: `e2e_tests/branches.rs::e2e_toolbar_branch_prompt_creates_and_checks_out_a_branch`,
  `branches.rs::e2e_graph_context_menu_creates_a_branch_at_a_commit`,
  `branches.rs::e2e_a_branch_created_at_a_commit_takes_the_changes_git_would_refuse_along`,
  `crates/ctrlgit-core/tests/ref_names.rs::a_branch_beside_a_folder_of_the_same_name_is_refused_as_git_refuses_it`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::branch_tag_remote_and_pull_workflows_use_local_remotes`,
  `crates/ctrlgit-core/tests/checkout_over_a_gitlink.rs::branch_create__refuses_to_check_out_a_new_branch_where_a_repository_is_in_the_way`,
  `crates/ctrlgit-core/tests/branch_ops.rs::branch_create__a_branch_beside_a_tag_or_the_stash_of_its_name_starts_at_the_branch`,
  `crates/ctrlgit-core/tests/branch_ops.rs::branch_create__a_revision_with_a_reflog_or_upstream_suffix_is_passed_as_it_is`,
  `crates/ctrlgit-core/tests/names_alike.rs::branch_create__a_name_of_another_case_is_refused_where_the_disk_ignores_it`,
  `app/prompt_modal.rs::branch_create__a_name_of_another_case_is_said_as_it_is_typed`.

Acceptance:

- [ ] **Branch**, name `topic`, **Create & Checkout** runs `git checkout -b topic HEAD` and the status says *Created and
      checked out 'topic'*.
- [ ] *Create Branch Here…* on commit `abc1234` creates the branch at that commit.
- [ ] Typing `my branch` shows *A name can't contain spaces: use "-" or "_"* and the button stays off.
- [ ] With a branch `feature`, typing `feature/x` shows the folder sentence and nothing runs.
- [ ] Without any commit, *Git: Create New Branch…* is dimmed with "The repository has no commit yet".
- [ ] *Create Branch Here* on branch `b`, beside a tag `b` or with a branch named `stash`, starts at the branch.

### `branch.rename` — Rename a branch

Gives a local branch another name; its upstream and its place in the graph follow.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::rename_branch(root, old_name, new_name) -> AppResult<()>`
- **Implemented in**: `PromptModal::RenameBranch` (`app/prompt_modal.rs`), `JobFollowUp::RenameBranch` (a hidden
  branch stays hidden under its new name); `BranchAction::RenamePrompt` (`app/actions.rs`).
- **Entry points**: **Rename Branch...** in a local branch's menu; **Rename Branch '<b>'…** in a commit's menu
  (submenu **Branches on This Commit**); the palette for the branch checked out.
- **Commands**: `PaletteCommand::RenameCurrentBranch` (*Git: Rename Current Branch…*).
- **Asks**: **Rename Branch**: *Rename branch '<old>'*, **New name:** (the old name, selected), **Rename Branch** or
  *Cancel*; off while the name is unchanged or has a problem (as `branch.create`).
- **Plan**: `git branch -m <old> <new>` (`-M` where only the case changes and the disk ignores it: git takes the branch
  itself for another one in the way).
- **Thread**: background, queued.
- **Danger**: None.
- **Undo**: not undone; rename it back.
- **After**: *Renamed '<old>' to '<new>'*.
- **Refuses**: palette: "HEAD is not on a branch"; a name taken in another case, as `branch.create` (*feat* to *Feat* is
  fine); git: *Error: <message>*.
- **Tested by**: `e2e_tests/branches.rs::e2e_graph_branch_label_menu_renames_the_branch`,
  `branches.rs::e2e_a_hidden_branch_renamed_stays_hidden`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::branch_tag_remote_and_pull_workflows_use_local_remotes`.

Acceptance:

- [ ] Renaming `rename-me` to `renamed` runs `git branch -m rename-me renamed` and the status says *Renamed 'rename-me'
      to 'renamed'*.
- [ ] A branch hidden in the graph is still hidden after its rename.
- [ ] On a detached HEAD *Git: Rename Current Branch…* is dimmed with "HEAD is not on a branch".

### `branch.delete` — Delete a local branch

Deletes a branch; a branch with commits found nowhere else is deleted only after a confirmation.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::delete_branch(root, name, force) -> AppResult<String>` (the sentence of what it
  did); what the forced question says, `ops::commits_of_a_branch(root, name) -> AppResult<BranchCommits>` (its tip, how
  many commits it alone names, else a branch or a tag that has them).
- **Implemented in**: `CtrlGitApp::delete_local_branch` and `delete_branch_job` (`crates/ctrlgit-ui/src/app.rs`), the
  follow-up `JobFollowUp::DeleteBranch` (`app/messages.rs`), dialog `PromptModal::DeleteBranchConfirm`.
- **Entry points**: **Delete Branch...** and **Force Delete (-D)...** in a local branch's menu (not the current one);
  **Delete Branch '<b>'…** in a commit's menu (submenu **Branches on This Commit**, `graph.commit-menu`) and **Delete
  local branch '<b>'...** in a ref label's; the palette. Each
  is red, as every entry that deletes or discards.
- **Settings**: `ctrlgit.confirm.deleteBranch` (on: asks first).
- **Commands**: `PaletteCommand::DeleteBranch` (*Git: Delete Branch…*, second step *Delete branch (asks first when it
  is not merged)*, the local branches but the current one).
- **Asks**: **Delete Branch**, *Delete branch '<b>'? Git deletes it only when its commits are merged; if they are not,
  you are asked again before Force Delete.*, **Delete branch** or **Cancel** (`request_destructive`, unless
  `ctrlgit.confirm.deleteBranch` is off). When git says *not fully merged*, or from **Force Delete (-D)...**: **Confirm
  Force Delete Branch**, which reads what goes first (*Looking for the commits of '<b>' in the other branches and
  tags…*, the button off meanwhile): *The commits of '<b>' are also in '<other>': the branch's name goes, with its
  upstream, its description and its reflog.*, or, when no branch or remote branch has them all (a tag alone, or several
  together), *The commits of '<b>' are also in other branches or tags: the branch's name goes, with its upstream, its
  description and its reflog.*, or *'<b>' has N commit(s) in no other branch or tag.* and *Deleting it leaves them with
  no name. Until git cleans them up, this brings the branch back, without its upstream, its description and its reflog:
  git branch <b> <id>* (the name quoted when a shell needs it); **Force Delete (-D)** or *Cancel (Esc)*. A read that
  fails says so and leaves the button on. The button is where it stays from the frame it turns on (as in every dialog
  of fixed width that changes height: it is laid out again before it is shown).
- **Reads**: for the forced question, on a thread stopped when the dialog closes: `git rev-list --count` of the branch
  without every other branch, remote branch and tag (a detached `HEAD` holds them only until the next checkout), and,
  when there are none, `git for-each-ref --contains=<tip> --format=%(refname) refs/heads/ refs/remotes/` to name a
  branch that has them (never the tags, which on a large history without a commit-graph took minutes). A branch that
  is only another name of this one (`git symbolic-ref refs/heads/main refs/heads/master`) does not count.
- **Plan**: `git branch -d <name>`; after the confirmation `git branch -D <name>`.
- **Thread**: background, queued.
- **Danger**: Confirm (the setting turns off only the first question): for an unmerged branch the second question is
  always asked, because its commits then stay only in the reflog (`-d` keeps any branch whose commits are found nowhere
  else). With no branch checked out git takes `HEAD` for a name of the commits: a branch nothing else has them of is
  refused as not merged, so the second question follows.
- **Undo**: not undone; the forced question and its status give the commit to make the branch from again, and the
  commits of a deleted branch are found with `reflog.show` or `reflog.lost-commits`.
- **After**: *Deleted branch '<b>' (it was at <id>)*, with *: 'origin/<b>' has its commits, the branch checked out does
  not* when git warns of it, or *Force-deleted branch '<b>' (it was at <id>)*; a soloed branch deleted ends solo.
- **Refuses**: palette: "The repository has no commit yet", "No branch to delete but the current one". Handler:
  *Cannot delete current checked-out branch '<b>'. Switch to another branch first.* git: *Failed to delete branch:
  <message>*, *Failed to force-delete branch: <message>*.
- **Uses**: `branch.delete-several`, `reflog.lost-commits`.
- **Tested by**:
  `crates/ctrlgit-core/tests/left_behind.rs::branch_delete__says_where_it_was_and_what_alone_has_its_commits`,
  `crates/ctrlgit-ui/src/app/e2e_tests/names_left.rs::branch_delete__e2e_asks_again_when_only_a_detached_head_has_its_commits`,
  `e2e_tests/branches.rs::e2e_sidebar_deletes_a_merged_branch_from_its_context_menu`,
  `branches.rs::branch_delete__e2e_one_branch_is_asked_first_from_the_sidebar_and_the_graph`,
  `crates/ctrlgit-core/src/config.rs::older_config_files_ask_before_deleting_a_branch`,
  `branches.rs::e2e_solo_mode_ends_when_the_branch_is_deleted`,
  `e2e_tests/layout.rs::branch_delete__e2e_the_forced_question_says_which_commits_nothing_else_names`,
  `e2e_tests/layout.rs::branch_delete__e2e_the_button_of_the_forced_question_does_not_move_once_it_is_on`,
  `crates/ctrlgit-ui/src/app/prompt_modal.rs::branch_delete__the_command_that_brings_it_back_is_quoted_for_a_shell`,
  `crates/ctrlgit-core/tests/branch_ops.rs::branch_delete__the_commits_nothing_else_names_are_counted`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::branch_tag_remote_and_pull_workflows_use_local_remotes`.

Acceptance:

- [ ] Deleting a merged branch asks **Delete Branch** first, from the sidebar and from the graph alike, then runs
      `git branch -d <b>` and says *Deleted branch '<b>'*; with `ctrlgit.confirm.deleteBranch` off it runs at once.
- [ ] Deleting a branch with commits found nowhere else opens **Confirm Force Delete Branch**; **Force Delete (-D)**
      runs `git branch -D <b>`.
- [ ] That dialog says *the branch's name goes, with its upstream, its description and its reflog* for a branch whose commits another one has, and how many commits
      it alone names, with the `git branch` command that brings it back, otherwise.
- [ ] *Cancel (Esc)* there leaves the branch.
- [ ] A branch whose commits only a tag has: the dialog says *The commits of '<b>' are also in other branches or tags:
      the branch's name goes, …*, and no tag is looked through.
- [ ] On a detached `HEAD` at the tip of `feat`, which nothing else has: *Delete Branch* asks the second question, and
      *Clean Up Branches* does not offer `feat`.
- [ ] With only one local branch the palette shows "No branch to delete but the current one".

### `branch.delete-several` — Delete several local branches together

Deletes the local branches picked in the sidebar, or every branch on a commit, after one confirmation.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::delete_branch(root, name, force)` for each branch (`run_each`).
- **Implemented in**: `DestructiveAction::DeleteBranches` (`app/prompt_modal.rs`, through `request_destructive` in
  `crates/ctrlgit-ui/src/app.rs`), `PromptModal::DeleteAllBranchesConfirm`.
- **Entry points**: branches picked in LOCAL (`Ctrl`/`Shift`+click), then **Delete <n> branches** in their menu (the
  current one is left out, its tooltip says so); **Delete All <n> Local Branches…** in a commit's menu (submenu
  **Branches on This Commit**, with two or more branches to delete).
- **Asks**: sidebar: *Delete <n> local branches (<names>)? Branches not merged yet are kept: delete those one by one
  with Force Delete.* Graph: **Delete All Branches on Commit**, the list, *Force delete (-D) unmerged branches*
  (off), what only they have as for a tag (`tag.delete`), **Delete All (<n> branches)** or *Cancel (Esc)*.
- **Plan**: `git branch -d <name>` per branch; `-D` when ticked in the graph's dialog.
- **Thread**: background.
- **Danger**: Confirm, always (no setting), because several refs go at once.
- **Undo**: not undone.
- **After**: *Deleted branches: …* and the ones git kept, with its reason.
- **Tested by**: `e2e_tests/branches.rs::e2e_deleting_all_branches_on_a_commit_keeps_unmerged_ones_unless_forced`,
  `branches.rs::e2e_sidebar_picked_branches_and_tags_are_deleted_after_confirmation`.

Acceptance:

- [ ] Two picked branches are deleted only after the confirmation, which names both.
- [ ] Deleting all branches on a commit keeps an unmerged one unless *Force delete (-D) unmerged branches* is ticked.
- [ ] The branch checked out is never among those deleted.

### `branch.delete-remote` — Delete a branch on its remote

Deletes a branch on the remote it belongs to; the local branch of the same name stays.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::delete_remote_branch(root, remote_branch) -> AppResult<()>`
- **Implemented in**: `DestructiveAction::DeleteRemoteBranches` (sidebar, `app/actions.rs`),
  `PromptModal::DeleteRemoteBranchConfirm` (graph, `app/graph_tab.rs`, `app/prompt_modal.rs`).
- **Entry points**: the menu of a remote branch's row (one, or several picked: **Delete <n> … on the remote**) and of
  its chip in the graph; **Delete Remote Branch '<origin/b>'…** in its commit's menu (submenu **Branches on This
  Commit**, `graph.commit-menu`).
- **Asks**: from the sidebar and the graph the same question (interface review 0.33, X1): **Delete Remote Branch**,
  *Delete branch '<b>' on remote '<remote>'? Everyone who fetches from '<remote>' will lose it; local branches are
  kept.*, **Delete remote branch** or *Cancel (Esc)*; for several, *Delete N branches on their remotes (…)?*.
- **Plan**: `git push <remote> --delete refs/heads/<b>` (in full, never a tag of the same name).
- **Thread**: background.
- **Danger**: Destructive, because the branch goes for everyone who fetches; always asked.
- **Undo**: not undone; push the branch again.
- **After**: *Deleted remote branch '<origin/b>'*; failure *Failed to delete remote branch '<origin/b>': <message>*.
- **Uses**: `account.credential-prompt`, `ssh.passphrase-prompt`.
- **Tested by**: `e2e_tests/remotes.rs::e2e_remote_branches_and_tags_are_deleted_on_the_remote_after_confirmation`,
  `crates/ctrlgit-core/tests/branch_ops.rs::deleting_a_remote_branch_or_tag_never_deletes_the_other_of_its_name`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::branch_tag_remote_and_pull_workflows_use_local_remotes`,
  `e2e_tests/remotes.rs::branch_delete_remote__e2e_the_graph_asks_as_the_sidebar_and_names_the_remote`,
  `crates/ctrlgit-ui/src/app/prompt_modal.rs::branch_delete_remote__the_question_splits_the_name_as_the_delete_does`.

Acceptance:

- [ ] Deleting `origin/remote-delete` runs `git push origin --delete refs/heads/remote-delete` after the confirmation.
- [ ] A tag `b` on the remote survives the deletion of the branch `b`.
- [ ] The local branch of the same name is kept.

### `branch.set-upstream` — Set the upstream of a branch without pushing

Makes a local branch track a remote branch, as `git branch --set-upstream-to` does, without pushing anything.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::set_upstream(root, branch, upstream) -> AppResult<()>`
- **Implemented in**: `set_upstream_prompt`, `upstream_pick_items`, `set_upstream_to`
  (`crates/ctrlgit-ui/src/app/branch_tools.rs`); `branch_menu::upstream_items`.
- **Entry points**: **Set Upstream...** in a local branch's menu (when the repository has a remote); the palette for
  the branch checked out.
- **Commands**: `PaletteCommand::SetUpstream` (*Git: Set Upstream of Current Branch (no push)…*).
- **Asks**: the palette's second step *Upstream of '<b>' (nothing is pushed)*: the remote branches, the one with the
  branch's name first, the current upstream marked *upstream now*, the others *remote*.
- **Plan**: `git branch --set-upstream-to=<origin/x> <b>` (`refs/remotes/origin/x` when a local branch has that name).
- **Thread**: background, queued.
- **Danger**: None.
- **Undo**: not undone; set it again or `branch.unset-upstream`.
- **After**: *'<b>' now tracks '<origin/x>'*; the ahead/behind counts follow it.
- **Refuses**: palette: "This repository has no remote", "HEAD is not on a branch", "No remote branch to track yet:
  push the branch, or fetch". Handler: *This repository has no remote: add one first (Remotes → Add Remote…)*, *No
  remote branch to track yet: push '<b>' and set its upstream, or fetch*. git: *Could not set the upstream of '<b>':
  <message>*.
- **Uses**: `branch.tracking-status`, `remote.add`.
- **Tested by**: `crates/ctrlgit-core/tests/branch_ops.rs::the_upstream_is_set_and_unset_without_pushing_anything`,
  `branch_ops.rs::an_upstream_git_refuses_changes_nothing`,
  `e2e_tests/branches.rs::e2e_the_upstream_of_a_branch_is_set_and_unset_without_a_push`.

Acceptance:

- [ ] Picking `origin/main` for `feature` runs `git branch --set-upstream-to=origin/main feature` and nothing is
      pushed.
- [ ] The list puts `origin/feature` first and marks the current upstream *upstream now*.
- [ ] Without remote branches the palette says "No remote branch to track yet: push the branch, or fetch".

### `branch.unset-upstream` — Stop a branch tracking its upstream

Makes a local branch track no remote branch any more; nothing moves.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::unset_upstream(root, branch) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::unset_upstream_of` (`app/branch_tools.rs`).
- **Entry points**: **Unset Upstream** in the menu of a local branch that tracks one; the palette.
- **Commands**: `PaletteCommand::UnsetUpstream` (*Git: Unset Upstream of Current Branch*).
- **Plan**: `git branch --unset-upstream <b>`.
- **Thread**: background, queued.
- **Danger**: None: both branches stay where they are.
- **Undo**: not undone; `branch.set-upstream`.
- **After**: *'<b>' no longer tracks '<origin/b>'*; the row shows `LOCAL`.
- **Refuses**: palette: "HEAD is not on a branch", "The current branch has no upstream". git: *Could not unset the
  upstream of '<b>': <message>*.
- **Tested by**: `crates/ctrlgit-core/tests/branch_ops.rs::the_upstream_is_set_and_unset_without_pushing_anything`,
  `e2e_tests/branches.rs::e2e_the_upstream_of_a_branch_is_set_and_unset_without_a_push`.

Acceptance:

- [ ] *Git: Unset Upstream of Current Branch* runs `git branch --unset-upstream main` and the status names the old
      upstream.
- [ ] Without an upstream the command is dimmed with "The current branch has no upstream".

### `branch.fast-forward` — Fast-forward a branch

Moves a branch forward to a commit or another branch it is behind, without a merge commit.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::fast_forward(root, target)` for the branch checked out,
  `ops::fast_forward_branch(root, branch, to)` for any other.
- **Implemented in**: `fast_forward_run` and `run_drop_action` (`DropAction::FastForward`) in `app/actions.rs`,
  `GraphAction::FastForward` (`app/graph_tab.rs`); `BranchAction::FastForwardToUpstream` with
  `branch_menu::behind_their_upstream` for a branch's upstream.
- **Entry points**: **Fast-forward '<current>' to this commit** and **Fast-forward '<current>' to '<origin/b>'** in a
  commit's menu; **Fast-forward '<current>' to '<b>'** in a branch's menu; **Fast-forward '<b>' to '<origin/b>'** in
  the menu of a branch not checked out that is behind its upstream; *Fast-forward '<b>' to '<to>'* in the drop menu;
  the palette (a branch behind its upstream, checked out or not).
- **Commands**: `PaletteCommand::FastForwardToUpstream` (*Git: Fast-forward Branch to Its Upstream…*, second step
  *Fast-forward branch to its upstream (no checkout)*: the local branches behind their upstream, each with *<n> behind
  '<origin/b>'*).
- **Offered when**: the branch is behind the target (an ancestor of it). In a commit's menu, where the loaded commits do not
  tell (one found by a search, one far down), git is asked once, on a thread, and the entry comes when it answers yes: on a
  commit the branch already has it would do nothing. In the other menus an answer the loaded commits do not give leaves it
  offered: git then refuses what cannot be fast-forwarded. Hidden when the loaded commits tell that it is not behind. To its upstream: behind it
  with no commit of its own, as the last refresh counted (no git), the upstream not gone, the branch not checked out
  in another worktree, and during an operation neither the branch checked out nor the branch being rebased; else the
  command is dimmed with *No branch is behind its upstream without commits of its own: Fetch first*; in a repository
  with no remote, with *This repository has no remote* (targeted review of 0.33, minor 7).
- **Asks**: the autostash question when `merge.autoStash` would make git stash and delete files (branch checked out
  only).
- **Reads**: `git merge-base --is-ancestor` for the menu of a commit the rows loaded can't tell of: twice at most a menu, never
  per frame.
- **Plan**: checked out: `git merge --ff-only <target>`. Another branch: `git rev-parse --verify <to>^{commit}`,
  `git rev-parse --verify refs/heads/<b>`, `git merge-base --is-ancestor <old> <new>`,
  `git fetch --no-write-fetch-head --no-recurse-submodules . <new>:refs/heads/<b>` (into no submodule, whatever
  `submodule.recurse` or `fetch.recurseSubmodules` say: no network for a local move).
- **Thread**: background.
- **Danger**: None.
- **Undo**: not undone (it moved the branch like a merge); `reset.to-commit` moves it back.
- **After**: *Fast-forwarded to '<target>'*, *Fast-forwarded '<b>' to '<to>'*.
- **Refuses**: *Cannot fast-forward '<b>' to '<to>': '<b>' has commits that '<to>' does not contain.*; *Fast-forward
  failed: <message>* (a branch checked out in another worktree is refused by git).
- **Uses**: `branch.drag-and-drop`.
- **Tested by**: `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::fast_forward_branch_moves_a_branch_that_is_not_checked_out`,
  `crates/ctrlgit-core/tests/branch_ops.rs::merge_and_fast_forward_take_the_branch_not_a_tag_of_its_name`,
  `crates/ctrlgit-core/tests/branch_ops.rs::branch_fast_forward__does_not_fetch_submodules`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::branch_fast_forward__e2e_is_offered_on_a_commit_found_only_where_the_branch_is_behind_it`,
  `e2e_tests/branches.rs::e2e_branch_menu_fast_forwards_and_rebases_the_current_branch`,
  `branches.rs::e2e_dragging_a_graph_label_onto_a_sidebar_branch_offers_fast_forward`,
  `e2e_tests/branch_drag_and_drop.rs::branch_fast_forward__a_branch_behind_its_upstream_from_the_palette_and_its_menu`,
  `crates/ctrlgit-ui/src/branch_menu.rs::branch_fast_forward__behind_their_upstream_leaves_out_what_git_would_refuse`,
  `crates/ctrlgit-ui/src/modals/command_palette.rs::app_command_palette__lists_what_cannot_run_last_and_says_why`.

Acceptance:

- [ ] The menu of a commit ahead of `main` (checked out) offers *Fast-forward 'main' to this commit*, which runs
      `git merge --ff-only <sha>`.
- [ ] A commit not ahead of the branch does not offer it, one found by a search and not loaded either.
- [ ] A branch not checked out is moved with `git fetch --no-write-fetch-head .` and its files are not touched.
- [ ] With `submodule.recurse=true` and a submodule whose remote is gone, a branch not checked out is moved and
      *Fast-forwarded '<b>' to '<to>'* is said: no submodule is fetched.
- [ ] A diverged target is refused with *'<b>' has commits that '<to>' does not contain.*
- [ ] With `one` and `two` behind their upstream and `own` with a commit of its own, *Git: Fast-forward Branch to Its
      Upstream…* lists `one` and `two`; picking `one` moves it to `origin/one` and `main` stays checked out. The menu
      of `two` offers *Fast-forward 'two' to 'origin/two'*, that of `own` does not.

### `branch.clean-up` — Clean up merged and gone branches

Lists the local branches merged into the one checked out, or whose remote branch is gone, to tick and delete together.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::branch_cleanup(root) -> AppResult<BranchCleanup>` (read),
  `ops::delete_branches(root, names, force) -> AppResult<DeletedBranches>`.
- **Implemented in**: `open_branch_cleanup`, `render_branch_cleanup`, `run_branch_cleanup`
  (`crates/ctrlgit-ui/src/app/branch_tools.rs`).
- **Entry points**: *Repository → Clean Up Branches…*; **Clean Up Branches...** in the LOCAL title's menu; the
  palette.
- **Commands**: `PaletteCommand::CleanUpBranches` (*Git: Clean Up Merged and Gone Branches…*).
- **Asks**: **Clean Up Branches**: each branch with why (*merged into '<head>'*, *remote branch gone, not merged: only
  -D deletes it*, *; main line, kept unless ticked*); merged ones ticked, `main`, `master`, `develop`, `trunk` and the
  branch a remote's HEAD names unticked; *Tick all*, *Tick none*; *Also delete the <n> not merged (git branch -D): their
  commits stay only in the reflog*; *Kept, checked out in another worktree: …*; **Delete <n> Branches (<f> with -D)**
  or *Cancel (Esc)*.
- **Reads**: `git for-each-ref --format=%(refname)%00%(HEAD)%00%(upstream:track)%00%(worktreepath)%00%(symref)
  refs/heads refs/remotes` and `git for-each-ref --merged=HEAD --format=%(refname) refs/heads`, on a thread. With no
  branch checked out, one `git log` and one `git for-each-ref` more.
- **Plan**: `git branch -d <names…>` and `git branch -D <names…>`, as few commands as fit on a command line.
- **Thread**: background (read and delete).
- **Danger**: Confirm, because branches go; `-D` only after its own tick. A branch ahead of its upstream is not offered
  as merged. With no branch checked out, one whose commits only `HEAD` has beside it is not offered as merged.
- **Undo**: not undone; `reflog.lost-commits` finds the commits of a `-D`.
- **After**: *Deleted <n> branches; kept '<b>': <git's reason>* (three named, then *and <n> more kept*). Those deleted
  with `-D` say where they were: *Deleted branch '<b>' (not merged: '<b>' was at <id>)*.
- **Refuses**: palette: "The repository has no commit yet", "No branch to delete but the current one". Handler: *No
  branch to clean up: none is merged into '<head>' or lost its remote branch*; *Could not read the branches to clean
  up: <message>*; *No branch was deleted* when git kept them all.
- **Tested by**:
  `crates/ctrlgit-core/tests/left_behind.rs::branch_clean_up__a_branch_only_a_detached_head_has_is_not_merged`,
  `crates/ctrlgit-core/tests/branch_ops.rs::the_clean_up_lists_merged_and_gone_branches_and_keeps_the_rest`,
  `branch_ops.rs::the_main_line_is_the_one_the_remote_head_names`,
  `branch_ops.rs::a_branch_ahead_of_its_remote_branch_is_not_offered_as_merged`,
  `e2e_tests/branches.rs::e2e_merged_and_gone_branches_are_cleaned_up_after_a_confirmation`,
  `crates/ctrlgit-core/tests/test_repo.rs::worktree_branch_held__a_rebase_with_update_refs_and_a_prunable_worktree_hold_their_branches`.

Acceptance:

- [ ] A merged branch is listed ticked; `develop`, merged too, is listed unticked.
- [ ] A gone branch with commits of its own can be ticked only after the `-D` checkbox, which ticks it.
- [ ] The branch checked out is never listed; one checked out in another worktree is named apart.
- [ ] With nothing to clean up, the status says *No branch to clean up: none is merged into 'main' or lost its remote
      branch* and no dialog opens.
- [ ] A gone branch that a rebase in another worktree moves at its end is not listed, and is named *<b> (being moved
      by a rebase)* among those in other worktrees.

### `branch.tracking-status` — Ahead and behind of each branch

Shows, for each local branch, whether it tracks a remote branch and how many commits each side has.

- **Kind**: View
- **Function**: the LOCAL rows of `crates/ctrlgit-ui/src/sidebar/mod.rs`; the Fetch/Pull and Push buttons of the
  action bar (`crates/ctrlgit-ui/src/app.rs`).
- **Reads**: `Branch::upstream` (`ahead`, `behind`, `gone`) from the repository's refresh; nothing is read per frame. Counted in
  process, but where a file cuts the history (`shallow`, `info/grafts`): git counts it, in the refresh's one `git for-each-ref`.
- **Entry points**: the LOCAL section; the action bar.
- **After**: badges *SYNC*, *↑N*, *↓N*, *↑N ↓N* (diverged, in the warning colour), *GONE* (*Upstream <name> no longer
  exists. Push to recreate it.*), *LOCAL* (*No upstream is configured. Push will set one using the default remote.*);
  the tooltip names the upstream and both counts. The action bar says *Push ↑N*, *Publish* for a branch without
  upstream, and *Pull ↓N* when the Fetch button is set to a pull.
- **Uses**: `sync.fetch`, `sync.background-fetch`, `ci.status`.
- **Tested by**: `crates/ctrlgit-core/tests/history_pages.rs::branch_tracking_status__a_history_cut_by_a_file_is_counted_as_git_counts_it`,
  `e2e_tests/remotes.rs::e2e_the_toolbar_counts_the_commits_to_pull_and_to_push`,
  `crates/ctrlgit-core/tests/test_push_ops.rs::first_push_sets_upstream_and_later_shows_ahead_count`,
  `e2e_tests/branches.rs::e2e_long_active_branch_keeps_sidebar_badges_inside_a_narrow_sidebar`.

Acceptance:

- [ ] A branch 2 ahead and 0 behind its upstream shows *↑2*; aligned, *SYNC*.
- [ ] A branch whose remote branch was deleted and pruned shows *GONE*.
- [ ] A branch never pushed shows *LOCAL* and the Push button reads *Publish*.

### `branch.drag-and-drop` — Drag a branch onto another

Dropping a branch (chip or sidebar row) on another opens a menu of the actions that make sense for the two. Each entry
names the branch it changes; the branch behind is fast-forwarded whichever of the two was dragged.

- **Kind**: View
- **Function**: `crate::branch_menu::drop_menu_for(repo, ancestry, source, target, pos) -> BranchDropMenu` and
  `render_drop_menu` (`crates/ctrlgit-ui/src/branch_menu.rs`).
- **Implemented in**: `BranchAction::Dropped` and `CtrlGitApp::run_drop_action` (`app/actions.rs`).
- **Entry points**: a drag from a chip or a row of LOCAL or REMOTE onto a chip, a row, a remote's row or the LOCAL
  header. The target says whether it is a section or a branch, so a local branch named `LOCAL` or like a remote is a
  branch.
- **Offered when**: as the two branches stand in the loaded history (`branch_menu::rows_tell`, kept by the graph's
  `Ancestry`: no git); what would do nothing (a merge or a rebase that is the same fast-forward, a push with nothing
  to send, an empty pull request) and what git refuses (a plain push of diverged branches) is not offered. Two
  branches diverged within the loaded rows are diverged even when the history goes on past them: one is not in the
  other's history when the walk from the other does not meet it and every commit past the rows that walk reaches,
  its own walk reaches too (a commit is never in the history of one of its ancestors). Not over a history filtered
  by path, whose rows have the parents git rewrites (`--parents`, and the side of a merge that took nothing for the
  path dropped): there only the walk answers (`rows_hold_the_parents`). *Create Pull Request…* is never offered
  between a local branch and the remote branch it is published as (`branch_menu::published_as`, as `pr.create` reads
  it): it would be a pull request of the branch towards itself:
  - local onto local: the one behind gets *Fast-forward '<behind>' to '<ahead>'*, whichever was dragged, and the
    other's own commits *Interactive Rebase…*; diverged ones get *Merge '<s>' into '<t>'*, *Rebase* and *Interactive
    Rebase…* both ways;
  - local `b` onto remote `origin/x`: `b` behind gets *Fast-forward 'b' to 'origin/x'* and *Compare* (no force push:
    its lease would refuse the commits `b` never had); `b` ahead gets *Push 'b' to 'origin/x'*, *Push … and set upstream to …* (unless `b` tracks it
    already), *Interactive Rebase…*, *Compare*, *Create Pull Request…*; diverged ones get *Merge 'origin/x' into 'b'*,
    *Rebase*, *Interactive Rebase…*, *Force Push 'b' to 'origin/x'…*, *Compare*, *Create Pull Request…* and the note *'b' and
    'origin/x' have diverged: merge or rebase first, or force push.*;
  - remote `origin/x` onto local `b`: `b` behind gets *Fast-forward 'b' to 'origin/x'* and *Compare*; `b` ahead gets
    *Push 'b' to 'origin/x'* (and *… and set upstream* unless `b` tracks it, as on the same commit), *Interactive Rebase…*, *Compare*,
    *Create Pull Request…*; diverged ones get *Merge*, *Rebase*, *Interactive Rebase…*, *Compare*, *Create Pull
    Request…*;
  - remote onto remote: *Compare* and *Create Pull Request…* (no pull request when the target contains the source,
    which the note says);
  - two branches on one commit: the note *'<s>' and '<t>' point at the same commit.*, and *Push … and set upstream*
    for a local branch that does not track that remote branch;
  - local `b` onto a remote's row: as onto the remote branch `b` tracks there, whatever its name (Matteo's decision
    D7, 14/12/2026); with no upstream there, as onto `origin/b` when the remote has it, else *Push* and *Push … and
    set upstream* to publish it; with its upstream there gone, *Push* to it only (it already tracks it);
  - remote onto the LOCAL header: *Check out '<b>' (tracking '<origin/b>')*;
  - history the loaded rows can't tell (a tip past them, a base past them, one of the two having merged since
    their base a history that the other's rows do not reach, forked past them, or a history filtered by path
    whose walks reach commits past the rows): git is asked on a thread (`branch_menu::tips_to_ask`,
    `ops::histories_of`: `git merge-base --is-ancestor`, once each way); meanwhile the menu offers nothing but
    *Cancel* and says *Reading how '<s>' and '<t>' stand in the history…*, then shows the actions of git's answer;
    closed before it, it stops git's process.
    Should git fail, every action of the pair, both fast-forwards included; git refuses what cannot run.

  A fast-forward of a branch whose merge always commits (`merge.ff=false`, or `--no-ff` last in
  `branch.<b>.mergeOptions`, read on the same thread, `ops::merge_always_commits`) is followed by *Merge '<to>' into
  '<b>'*, which makes the merge commit `git merge` makes there. During a merge, rebase, cherry-pick or revert the
  entries that merge, rebase or check out are left out, as is the fast-forward of the branch checked out or of the
  branch being rebased, and the note says *A <kind> is in progress: finish or abort it first to merge, rebase or
  check out.* Actions on a branch checked out in another worktree are left out and the menu says why. *Create Pull
  Request…* is left out with `ctrlgit.forge.pullRequests` off.
- **Plan**: per action: `branch.fast-forward`; a merge or a rebase of a branch not checked out says *Checks out
  '<b>' first* in its tooltip: a merge checks it out first (`check_out_first`), then `merge.into-current`; a rebase
  of the branch checked out is `rebase.onto`, of another one `git rebase [--update-refs] <onto> <b>` (`ops::rebase`
  with the branch), which switches to `<b>` itself and refuses before it does what it can't run (a change in the
  working tree, the `pre-rebase` hook). It is refused first, as a checkout of `<b>` refuses, when a path `<b>` adds
  has in the way an untracked file that is not ignored: what is at it, or a file or a link at a folder above it,
  when `git ls-files --others --exclude-standard` lists it or a file under it (`git diff --no-renames
  --diff-filter=A HEAD refs/heads/<b>`, a look at each path, then that `git ls-files` of what is found; whatever
  the window lists, `status.showUntrackedFiles=no` included; a tracked file or folder `<b>` replaces, an empty
  folder or ignored files are not in the way): git would replay the commit that adds it and stop with HEAD detached, where neither *Abort* nor
  *Skip* gets out;
  `git push [--set-upstream] <remote> refs/heads/<b>:refs/heads/<x>` (`ops::push_branch_to`, through `start_push` with
  the submodule check); *Force Push '<b>' to '<origin/x>'…* opens **Force Push**, whose *Force Push with Lease* runs the
  same push with `--force-with-lease=<ref>:<sha>` (refused for commits the branch never had: *Nothing pushed:
  '<origin/x>' has N commit(s) '<b>' never had, which a force push would delete. Merge or rebase
  them first.*); a plain push the remote refuses because it moved since it was last fetched says *Nothing pushed:
  '<origin/x>' has commits '<b>' lacks. Fetch, then merge or rebase '<b>' and push again.* (git's words are in the Git
  Console); when git sent a tag in that push (`push.followTags`), what it sent comes first instead of *Nothing pushed*
  (*Pushed tag 'v1'; not done: …*, `ops::refusal_after_what_was_sent`) and the tag is recorded as the remote's;
  `compare.show`; `pr.create`.
- **Thread**: every action runs in the background.
- **Danger**: the force push asks first (decision D25) and is leased on a tip the branch contained
  (`lease_on_integrated_tip`): commits the branch never had are refused. The dialog has no plain `--force` for it.
- **Undo**: as each action's card.
- **After**: `Esc`, a click elsewhere or *Cancel* closes the menu without running anything; it acts only on the
  repository it was opened in. The menu is a popup of the window's panels: no tooltip of theirs (the row dropped on,
  under the pointer) is drawn over it. A merge into a branch not checked out that git refuses after the checkout says
  so first: *Merge into '<b>' failed: '<b>' is checked out now, no longer '<was>'. <git's message>*. The menu keeps the
  rule of the menus that name what they act on (`popup::within_window`): as wide as its longest entry up to 420
  points, less in a narrow window, the names cut with "…" and whole on hover.
- **Uses**: `branch.fast-forward`, `merge.into-current`, `rebase.onto`, `rebase.interactive`, `sync.push`,
  `sync.force-push`, `compare.show`, `pr.create`, `branch.track-remote`, `submodule.push-first`.
- **Tested by**: `e2e_tests/branch_drag_and_drop.rs::branch_drag_and_drop__main_behind_dropped_on_origin_main_is_fast_forwarded`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__origin_main_dropped_on_main_behind_offers_only_the_fast_forward`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__origin_main_dropped_on_main_ahead_pushes_main_there`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__the_local_branch_dragged_behind_is_fast_forwarded`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_force_push_from_the_menu_asks_first`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_refused_force_push_says_to_merge_or_rebase_first`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_refused_push_that_sent_a_tag_says_so_and_marks_it_published`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_branch_dropped_on_a_remote_row_acts_as_on_its_remote_branch`,
  `crates/ctrlgit-ui/src/branch_menu.rs::branch_drag_and_drop__two_branches_on_one_commit_offer_only_the_note`,
  `branch_menu.rs::branch_drag_and_drop__a_branch_ahead_of_its_upstream_is_pushed_without_set_upstream`,
  `branch_menu.rs::branch_drag_and_drop__a_branch_named_like_a_section_is_a_branch`,
  `branch_menu.rs::branch_drag_and_drop__a_remote_branch_contained_in_the_target_offers_no_pull_request`,
  `branch_menu.rs::branch_drag_and_drop__an_unknown_history_offers_both_fast_forwards_and_the_merge`,
  `branch_menu.rs::branch_drag_and_drop__branches_diverged_atop_a_page_of_the_history_are_said_diverged`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__branches_diverged_atop_a_history_longer_than_the_page_are_said_diverged`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_refused_rebase_of_another_branch_leaves_the_branch_checked_out`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_history_filtered_by_path_never_proves_two_branches_diverged`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_rebase_of_another_branch_that_would_overwrite_an_untracked_file_is_refused`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_rebase_of_another_branch_adding_under_an_untracked_file_is_refused`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_rebase_of_another_branch_looks_for_untracked_files_git_does_not_list`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_rebase_of_another_branch_replacing_tracked_files_by_folders_runs`,
  `crates/ctrlgit-core/tests/git_autostash.rs::branch_drag_and_drop__a_rebase_of_another_branch_reads_onbranch_of_the_branch_checked_out`,
  `crates/ctrlgit-ui/src/branch_menu.rs::branch_drag_and_drop__a_branch_and_the_one_it_is_published_as_offer_no_pull_request`,
  `e2e_tests/branches.rs::e2e_dragging_a_graph_label_onto_a_sidebar_branch_offers_fast_forward`,
  `branches.rs::e2e_dragging_a_sidebar_branch_onto_a_graph_label_merges_diverged_branches`,
  `branches.rs::e2e_dropping_a_branch_merges_it_into_a_branch_not_checked_out`,
  `branches.rs::e2e_the_drop_menu_says_a_branch_is_in_another_worktree_in_plain_rows`,
  `e2e_tests/remotes.rs::e2e_dragging_local_branch_onto_remote_branch_pushes_changes`,
  `crates/ctrlgit-core/tests/test_push_ops.rs::a_branch_dragged_onto_a_remote_branch_is_force_pushed_only_over_what_it_contained`,
  `branch_menu.rs::branch_drag_and_drop__a_remote_row_acts_on_the_branch_tracked_there_whatever_its_name`,
  `branch_menu.rs::branch_drag_and_drop__a_branch_whose_upstream_is_gone_is_pushed_there_without_set_upstream`,
  `branch_menu.rs::branch_drag_and_drop__an_operation_in_progress_leaves_out_merge_rebase_and_checkout`,
  `branch_menu.rs::branch_drag_and_drop__tips_the_rows_cannot_place_are_asked_and_answered`,
  `branch_menu.rs::branch_drag_and_drop__a_merge_that_always_commits_is_offered_beside_the_fast_forward`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__tips_past_the_page_are_placed_by_git_on_a_thread`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__with_merge_ff_false_the_merge_commit_is_offered_too`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_push_the_remote_refuses_says_to_fetch_and_integrate_first`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__a_refused_merge_into_another_branch_says_it_is_checked_out_now`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__the_row_dropped_on_shows_no_tooltip_over_the_menu`,
  `branch_drag_and_drop.rs::branch_drag_and_drop__the_menu_keeps_to_the_menu_width_inside_a_narrow_window`.

Acceptance:

- [ ] Dropping `feature` (ahead) on `main` offers *Fast-forward 'main' to 'feature'*, which moves `main` without
      checking it out, and no *Merge* that would be the same fast-forward.
- [ ] Dropping `main`, behind `origin/main`, on `origin/main` offers *Fast-forward 'main' to 'origin/main'* first,
      and neither *Rebase* nor *Merge*.
- [ ] Dropping `origin/main` on `main` ahead of it offers *Push 'main' to 'origin/main'*.
- [ ] Dropping a branch on a diverged branch not checked out offers *Merge*, whose tooltip says *Checks out '<b>'
      first*.
- [ ] Dropping a local branch on `origin/x` it is ahead of offers *Push '<b>' to 'origin/x'*, which runs
      `git push origin refs/heads/<b>:refs/heads/x`; on a diverged `origin/x` it offers no plain push.
- [ ] *Force Push '<b>' to '<origin/x>'…* opens **Force Push** and pushes nothing until *Force Push with Lease* is
      clicked.
- [ ] Two branches on the same commit show *'<s>' and '<t>' point at the same commit.* and no merge.
- [ ] A branch with a 100-character name dropped in a 900x700 window: no entry is wider than the menu's 420 points or
      past the window's edge.
- [ ] With a page of 100 commits of a longer history, `b` and `origin/b` diverged in the first rows offer no
      *Fast-forward* and no plain *Push*, and show the note *'b' and 'origin/b' have diverged…*.
- [ ] With the graph filtered by a path and a page of 100 commits, a branch merged into `main` with `-s ours`
      dropped on `main` still offers *Fast-forward '<b>' to 'main'*: the rewritten parents prove nothing diverged.
- [ ] *Rebase '<b>' onto '<o>'*, `<b>` not checked out and a tracked file changed, is refused as
      `git rebase <o> <b>` refuses it: the branch checked out stays the same, with its change; with
      `rebase.autoStash` `<b>` is rebased and checked out, with the change.
- [ ] *Rebase '<b>' onto '<o>'*, `<b>` not checked out and adding a file that is untracked here, is refused with
      *the untracked file '<f>' would be overwritten by '<b>'*, `rebase.autoStash` or not: the branch checked out
      stays the same, no rebase is in progress, the file and any change are untouched. The same for an untracked
      file `d` where `<b>` adds `d/x`, and with `status.showUntrackedFiles=no`; an empty folder where `<b>` adds a
      file is not in the way, nor a tracked file or folder `<b>` replaces with a folder or a file.
- [ ] `Esc` closes the menu and nothing runs.
- [ ] With a page of 100 commits of 300, `behind` at `main~250` dropped on `main` says *Reading how 'behind' and
      'main' stand in the history…*, then offers *Fast-forward 'behind' to 'main'* first and no fast-forward of
      `main`; a branch diverged from `main~250` gets *Merge* and *Rebase*, no fast-forward.
- [ ] With `merge.ff=false`, `topic` ahead of `main` dropped on `main` offers *Fast-forward 'main' to 'topic'* and
      *Merge 'topic' into 'main'*, which makes a merge commit.
- [ ] With a rebase stopped, the menu offers no merge, rebase or checkout and says why; a push stays.
- [ ] A branch tracking `origin/other` dropped on the row of `origin` acts on `origin/other`; one whose upstream is
      gone is offered *Push* there without *… and set upstream*.
- [ ] A plain *Push* the remote refuses says *Nothing pushed: … Fetch, then merge or rebase …*, red.
- [ ] A *Merge* into a branch not checked out, refused by git after the checkout, says which branch is checked out
      now.
- [ ] A second and a half after a drop without moving the pointer, the row's tooltip is not drawn over the menu.
