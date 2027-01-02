# Undo and Redo

Taking back the last git action that moved `HEAD`, when CtrlGit can put it back exactly (a commit, an amend, a reset,
a branch or commit checkout, a drop of commits), and restoring what the last Undo took back. Undo reads `HEAD`'s
reflog; it never undoes typing (in a text field `Ctrl+Z` is the field's). The guide describes them under the action
bar in [Workbench Overview](../../USER_GUIDE.md#1-workbench-overview) and for a drop in
[Dropping commits from the graph](../../USER_GUIDE.md#dropping-commits-from-the-graph).

### `undo.undo` — Undo the last git action

Moves `HEAD` back to where it was before the last commit, amend, reset, checkout or drop of commits, with the reflog
entry that action left, and refuses anything it cannot put back exactly.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::undo(root) -> AppResult<String>` (`crates/ctrlgit-core/src/ops/undo.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`run_undo`, the action bar's **Undo**),
  `crates/ctrlgit-ui/src/app/top_bar.rs` (the *Repository* menu's **Undo**), `crates/ctrlgit-ui/src/app/shortcuts.rs`
  (the keys), `crates/ctrlgit-ui/src/app/actions.rs` (the palette).
- **Entry points**: **Undo** on the action bar (hover *Undo the last commit, reset or checkout (Ctrl+Z)*); **Undo** in
  the *Repository* menu (shortcut `Ctrl+Z`); `Ctrl+Z` (`⌘Z` on macOS); the command palette.
- **Commands**: `PaletteCommand::Undo` (*Edit: Undo Git Action*, shortcut Ctrl+Z).
- **Offered when**: a repository is open. The key acts only when no text field has the keyboard and no dialog, menu
  or palette is open.
- **Asks**: nothing.
- **Reads**: `git reflog -n 50 --format=%H%x00%gs HEAD --`: the last entry that moved `HEAD`, passing over a `reset:
  moving to HEAD` whose older entry is on the same commit (a stash, **Unstage All**, **Discard All**, which change
  only files). Whether an operation or a bisect is in progress (the Git directory). For a commit, whether it is on a
  remote branch (`git branch -r --contains <commit> --format=%(refname:short)`). For a drop, the branch's reflog
  (`git reflog show -n 2 --date=unix --format=%H%x00%gs%x00%gd <branch>`) and the branches it moved.
- **Plan**, by the last entry:
  - `commit:` or `commit (amend):` → `git reset --soft HEAD@{n+1}`: the changes come back staged, the rest of the
    staging area as it was.
  - `reset:` (CtrlGit's or one run in a terminal: the entry is the same) → by the files the reset changes (`git
    diff --name-only --ignore-submodules=none HEAD@{n+1} HEAD`: a submodule's commit counts whatever
    `diff.ignoreSubmodules` says), since the entry does not say the mode: the index has them as `HEAD@{n+1}`
    has them (a `--soft` reset) → `git reset --soft HEAD@{n+1}`; else the working tree has them so (a `--mixed`
    reset whose files nobody changed since; a file the reset took out of the index is compared on disk with `git
    cat-file --batch-check` and `git hash-object --stdin-paths`, a symbolic link by its target (hashed in memory, by
    `git hash-object --stdin` in a repository of SHA-256), a submodule's folder by
    `git rev-parse --verify -q HEAD` in it: `files_have_their_content_at`) → `git --literal-pathspecs reset -q HEAD@{n+1}
    --pathspec-from-file=- --pathspec-file-nul` with those files as `git diff -z` gives them (one command: a failure
    leaves the index as it was), then `git reset --soft HEAD@{n+1}`; else (the reset wrote the files) → `git reset
    --keep HEAD@{n+1}`, never `--mixed` after it. Before any of them, files in conflict (`git ls-files -u`) refuse it.
  - `checkout: moving from A to B` → `git checkout --no-guess A --`: with the branch deleted since, *There is no branch or
    commit 'A' here any more: nothing was changed.*, never the folder or the file of that name.
  - a drop (`ctrlgit-drop`) → `git reset --keep <tip before the drop>`, then `git update-ref -m <entry> <ref> <old>
    <new>` for each stacked branch the drop moved (moved within 60 seconds of it, not checked out elsewhere, not moved
    since).
  - an entry Redo wrote → the same move back as the Undo it redid.
  Each writes its reflog entry with `GIT_REFLOG_ACTION` (`ctrlgit-undo reset <commit|soft|mixed|hard|keep>`, or the
  checkout's *checkout: moving from B to A [ctrlgit-undo]*, B the whole id when on no branch), which Redo reads; `reset` alone is an entry of a CtrlGit
  before 0.34, redone with `--keep` only.
- **Thread**: *background*, on the repository's serial worker (label *Undoing*); cancellable.
- **Danger**: None: it moves `HEAD` back to a commit the reflog holds; a reset or drop undone with `--keep` refuses
  rather than overwrite uncommitted changes (an untracked file in a sparse checkout too, as `branch.checkout`), and a
  soft or mixed reset is undone without touching the files.
- **Undo**: `undo.redo` restores what it took back.
- **After**: *Undid the last commit; its changes are staged* (with *(<short hash> is already on <remote branch>:
  pushing again needs a force push)* when it was pushed), *Undid the reset*, *Undid branch checkout*, *Undid the drop:
  the branch is back at <short hash>* (*, and 'a' with it*, *; 'x' could not be moved back (<error>)*); **Redo**
  becomes enabled.
- **Refuses**: palette: *Open a repository first*. Core, shown as **Undo failed: <error>**: *A <merge|rebase|
  cherry-pick|revert|am|bisect> is in progress: finish or abort it before undoing.*; *The last action was an undo; use
  Redo to restore it.*; *Cannot undo "<action>": only a commit, an amend, a reset, a checkout or a drop of commits can
  be undone. Use Reset on a commit of the graph to move the branch.* (`<action>` is the entry's text before its colon:
  *merge feature*, *pull*, *rebase (finish)*, *cherry-pick*, *revert*, *commit (initial)*, *commit (merge)*; *the last
  change* for an empty reflog); a drop: *Cannot undo the drop: the branch's history of moves no longer says where it
  was.*, *Some files are in conflict: resolve them (or discard them) first, then Undo.*, *Your uncommitted changes
  touch files the branch would change back: commit or stash them first. (<git's message>)*; a reset whose files were
  changed since (a hard reset, a mixed one CtrlGit cannot tell from it, or a soft one whose files were staged again
  with other content, read as a hard one; a link pointed elsewhere since counts as a file changed since): the same
  sentence, with git's message, which names a file in the way, and
  nothing moves; a commit or reset with files in conflict (a stash applied in conflict, no operation in progress):
  *Some files are in conflict: resolve them (or discard them) first, then Undo.*, before anything moves; a checkout
  whose file git could not replace names it; a checkout or `reset --keep` back to a commit with a file where a
  repository is (a gitlink's folder now): *Undo failed: 'a/' is a Git repository where '<commit>' has a file: …*,
  as `branch.checkout` refuses it, before anything moves.
- **Uses**: `reflog.show`, `sync.force-push`, `rebase.drop-commits`, `reset.to-commit`.
- **Tested by**: `crates/ctrlgit-core/tests/reftable.rs::undo_undo__refuses_during_a_revert_or_a_cherry_pick_in_a_reftable_repository`,
  `crates/ctrlgit-core/tests/state_files.rs::undo_undo__a_checkout_from_a_name_no_branch_can_have_is_refused`,
  `crates/ctrlgit-core/tests/named_like_head.rs::undo_undo__undo_redo__find_the_last_action_with_a_file_named_head`,
  `crates/ctrlgit-core/tests/sparse_keeps_untracked.rs::undo_undo__of_a_reset_in_a_sparse_checkout_keeps_what_was_written_since`,
  `crates/ctrlgit-core/tests/checkout_refusals.rs::undo_undo__a_checkout_from_a_branch_deleted_since_keeps_the_folder_of_its_name`,
  `checkout_refusals.rs::undo_undo__a_checkout_from_a_commit_and_the_redo_of_a_tag_still_work`,
  `tests/ops_workflows_e2e.rs::undo_of_a_commit_keeps_the_staging_area`,
  `tests/ops_workflows_e2e.rs::undo_refuses_a_merge_a_pull_or_a_rebase`,
  `tests/ops_workflows_e2e.rs::undo_passes_over_a_stash_an_unstage_or_a_discard_that_left_head_where_it_was`,
  `tests/ops_workflows_e2e.rs::undo_of_a_hard_reset_restores_the_files`,
  `tests/drop_commits.rs::undo_of_a_drop_refuses_to_lose_uncommitted_changes`,
  `app/e2e_tests/rewrite.rs::e2e_ctrl_z_while_typing_does_not_undo_a_commit`,
  `tests/undo_reset.rs::undo_undo__a_hard_reset_with_a_file_changed_since_is_refused_and_nothing_moves`,
  `tests/undo_reset.rs::undo_undo__a_hard_reset_puts_the_files_back_and_keeps_other_changes`,
  `tests/undo_reset.rs::undo_undo__a_soft_reset_is_undone_keeping_the_index_and_the_files`,
  `tests/undo_reset.rs::undo_undo__a_mixed_reset_is_undone_keeping_what_was_staged_since`,
  `tests/undo_reset.rs::undo_undo__a_mixed_reset_with_a_file_changed_since_is_refused`,
  `tests/undo_reset.rs::undo_undo__a_reset_run_in_a_terminal_is_undone_by_the_same_rule`,
  `tests/undo_reset.rs::undo_undo__files_in_conflict_refuse_it_before_anything_moves`,
  `tests/undo_reset.rs::undo_undo__a_mixed_reset_over_a_moved_submodule_commit_puts_it_back_whatever_the_configuration`,
  `tests/checkout_over_a_gitlink.rs::undo_undo__refuses_to_check_out_back_where_a_repository_is_in_the_way`,
  `crates/ctrlgit-core/tests/undo_reset.rs::undo_undo__a_mixed_reset_over_a_commit_that_added_a_link_is_undone`,
  `crates/ctrlgit-core/tests/undo_reset.rs::undo_undo__a_mixed_reset_over_a_commit_that_added_a_submodule_is_undone`,
  `crates/ctrlgit-core/tests/undo_reset.rs::undo_undo__a_mixed_reset_with_a_link_changed_since_is_refused`.

Acceptance:

- [ ] A checkout from branch `docs`, deleted since, with a changed folder `docs/`: **Undo** says that there is no such
      branch any more, and the files of `docs/` keep their changes.
- [ ] After a commit with another file still staged, **Undo** runs `git reset --soft HEAD@{1}`, says *Undid the last
      commit; its changes are staged*, and both files are staged.
- [ ] After a merge, **Undo** says *Undo failed: Git error: Cannot undo "merge feature": only a commit, an amend, a
      reset, a checkout or a drop of commits can be undone. Use Reset on a commit of the graph to move the branch.*
      and `HEAD` does not move.
- [ ] During a merge stopped on a conflict, **Undo** refuses with *A merge is in progress: finish or abort it before
      undoing.*
- [ ] After a commit followed by a stash, **Undo** takes back the commit.
- [ ] After a hard reset with a clean working tree, **Undo** puts the branch and the files back.
- [ ] After a hard reset and a change to a file it wrote, **Undo** says *Undo failed: Your uncommitted changes touch
      files the branch would change back: commit or stash them first. (…)* naming the file; `HEAD` and the files do
      not change.
- [ ] After `git reset HEAD~1` (mixed) and a part of another file staged, **Undo** puts the branch back, the reset's
      files as they are and clean, and that part still staged.
- [ ] After a mixed reset over a commit that added a symbolic link, or a submodule (its folder still at the commit
      recorded), **Undo** says *Undid the reset*, the branch and the index entries are back and the status is clean;
      after a hard reset over the same commit, the link and the files are put back too.
- [ ] After a mixed reset over a commit that added a link, the link pointed elsewhere: **Undo** is refused, `HEAD`,
      the status and the link do not change.
- [ ] After a pushed commit, the status message ends with *pushing again needs a force push)*.
- [ ] `Ctrl+Z` in the commit message undoes the typing and never runs `git reset`; behind an open dialog it does
      nothing.

### `undo.redo` — Redo what the last Undo took back

Restores the commit, reset, checkout or drop the last Undo took back, while that Undo is still the last thing that
moved `HEAD`.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::redo(root) -> AppResult<String>` (`crates/ctrlgit-core/src/ops/undo.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`run_redo`, the action bar's **Redo**, `redo_available`),
  `crates/ctrlgit-ui/src/app/top_bar.rs` (the *Repository* menu's **Redo**), `crates/ctrlgit-ui/src/app/shortcuts.rs`,
  `crates/ctrlgit-ui/src/app/actions.rs`.
- **Entry points**: **Redo** on the action bar (hover *Redo what the last Undo reverted (Ctrl+Y)*); **Redo** in the
  *Repository* menu; `Ctrl+Y` or `Ctrl+Shift+Z` (`⌘Y`, `⇧⌘Z` on macOS); the command palette.
- **Commands**: `PaletteCommand::Redo` (*Edit: Redo Git Action*, shortcut Ctrl+Y).
- **Offered when**: the button, the menu entry and the palette command only right after a successful Undo, until
  another git action of CtrlGit runs or another repository tab is shown. The keys run Redo whenever no text field,
  dialog, menu or palette has the keyboard; the reflog then decides.
- **Asks**: nothing.
- **Reads**: the same reflog entry as `undo.undo`; it must be one an Undo wrote.
- **Plan**: an undone checkout → `git checkout --no-guess B --` (*checkout: moving from A to B [ctrlgit-redo]*); an
  undone commit or reset → the same move to `HEAD@{n+1}` as the Undo recorded (`commit` and `soft`:
  `git reset --soft`; `mixed`: the index entries of the files it changes, then `git reset --soft`; `hard` and an older
  `reset`: `git reset --keep`, refused when changes are in the way, never `--mixed`); an undone drop →
  `git reset --keep` to the tip after the drop and the stacked branches moved again.
- **Thread**: *background*, on the repository's serial worker (label *Redoing*); cancellable.
- **Danger**: None.
- **Undo**: `undo.undo` takes it back again.
- **After**: *Redid branch checkout*, *Redid the undone commit / reset*, *Redid the drop* (*, and 'a' with it*);
  **Redo** is disabled again.
- **Refuses**: palette: *Nothing to redo*. Core, shown as **Redo failed: <error>**: *A <kind> is in progress: finish
  or abort it before redoing.*; *Nothing to redo: the last action was not an undo.*; a drop or a hard reset redone
  with uncommitted changes in the way: *Your uncommitted changes touch files the branch would change back: commit or stash them first.
  (…)*; a commit or reset with files in conflict: *Some files are in conflict: resolve them (or discard them) first,
  then Redo.*
- **Uses**: `undo.undo`.
- **Tested by**: `crates/ctrlgit-core/tests/named_like_head.rs::undo_undo__undo_redo__find_the_last_action_with_a_file_named_head`,
  `crates/ctrlgit-core/tests/sparse_keeps_untracked.rs::undo_redo__of_a_checkout_in_a_sparse_checkout_keeps_an_untracked_file`,
  `crates/ctrlgit-core/tests/checkout_refusals.rs::undo_redo__a_checkout_to_a_branch_deleted_since_keeps_the_folder_of_its_name`,
  `tests/ops_workflows_e2e.rs::redo_restores_what_undo_reverted`,
  `tests/drop_commits.rs::undo_puts_the_dropped_commits_back_and_redo_drops_them_again`,
  `tests/drop_commits.rs::undo_and_redo_of_a_drop_move_back_only_what_it_moved`,
  `app/e2e_tests/rewrite.rs::e2e_toolbar_undo_then_redo_restores_the_commit`,
  `app/e2e_tests/rewrite.rs::e2e_undo_reflog_and_settings_keys_wait_for_a_dialog`,
  `tests/undo_reset.rs::undo_redo__an_undone_mixed_reset_is_redone_leaving_the_files`,
  `tests/undo_reset.rs::undo_redo__an_undone_soft_reset_is_redone_keeping_the_index`,
  `tests/undo_reset.rs::undo_redo__an_undone_hard_reset_over_a_changed_file_is_refused`.

Acceptance:

- [ ] After **Undo** of a commit, **Redo** is enabled; clicking it puts the commit back and says *Redid the undone
      commit / reset*.
- [ ] After **Undo** of a checkout, **Redo** checks the other branch out again and says *Redid branch checkout*.
- [ ] A git action run after the Undo (a fetch) disables **Redo** and dims the palette command with
      *Nothing to redo*.
- [ ] With no Undo as the last move of `HEAD`, `Ctrl+Y` says *Redo failed: Git error: Nothing to redo: the last action
      was not an undo.* and changes nothing.
- [ ] Undo, Redo, Undo of a drop leaves the branch and its stacked branches where the first Undo put them.
