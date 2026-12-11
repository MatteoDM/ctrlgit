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
- **Reads**: `git reflog -n 50 --format=%H%x00%gs HEAD`: the last entry that moved `HEAD`, passing over a `reset:
  moving to HEAD` whose older entry is on the same commit (a stash, **Unstage All**, **Discard All**, which change
  only files). Whether an operation or a bisect is in progress (the Git directory). For a commit, whether it is on a
  remote branch (`git branch -r --contains <commit> --format=%(refname:short)`). For a drop, the branch's reflog
  (`git reflog show -n 2 --date=unix --format=%H%x00%gs%x00%gd <branch>`) and the branches it moved.
- **Plan**, by the last entry:
  - `commit:` or `commit (amend):` → `git reset --soft HEAD@{n+1}`: the changes come back staged, the rest of the
    staging area as it was.
  - `reset:` → `git reset --keep HEAD@{n+1}`, and when that fails `git reset --mixed HEAD@{n+1}`.
  - `checkout: moving from A to B` → `git checkout A`.
  - a drop (`ctrlgit-drop`) → `git reset --keep <tip before the drop>`, then `git update-ref -m <entry> <ref> <old>
    <new>` for each stacked branch the drop moved (moved within 60 seconds of it, not checked out elsewhere, not moved
    since).
  - an entry Redo wrote → the same move back as the Undo it redid.
  Each writes its reflog entry with `GIT_REFLOG_ACTION` (`ctrlgit-undo reset <commit|reset|keep>`, or the checkout's
  *checkout: moving from B to A [ctrlgit-undo]*), which Redo reads.
- **Thread**: *background*, on the repository's serial worker (label *Undoing*); cancellable.
- **Danger**: None: it moves `HEAD` back to a commit the reflog holds; a reset or drop undone with `--keep` refuses
  rather than overwrite uncommitted changes.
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
  touch files the branch would change back: commit or stash them first. (<git's message>)*; a checkout whose file
  git could not replace names it.
- **Uses**: `reflog.show`, `sync.force-push`, `rebase.drop-commits`, `reset.to-commit`.
- **Tested by**: `tests/ops_workflows_e2e.rs::undo_of_a_commit_keeps_the_staging_area`,
  `tests/ops_workflows_e2e.rs::undo_refuses_a_merge_a_pull_or_a_rebase`,
  `tests/ops_workflows_e2e.rs::undo_passes_over_a_stash_an_unstage_or_a_discard_that_left_head_where_it_was`,
  `tests/ops_workflows_e2e.rs::undo_of_a_hard_reset_restores_the_files`,
  `tests/drop_commits.rs::undo_of_a_drop_refuses_to_lose_uncommitted_changes`,
  `app/e2e_tests/rewrite.rs::e2e_ctrl_z_while_typing_does_not_undo_a_commit`.
- **Differs**: the guide says Undo takes back *the last reset (a hard reset's files come back)*; when `git reset
  --keep` refuses (uncommitted changes in files the reset changed), Undo falls back to `git reset --mixed`, which moves
  the branch and the index but leaves the files, and still says *Undid the reset* without saying the files did not
  come back (`crates/ctrlgit-core/src/ops/undo.rs:376-377`). The git-semantics skill lists *reset by hand* among what
  Undo refuses; Undo takes back any `reset:` entry, one run in a terminal included
  (`crates/ctrlgit-core/src/ops/undo.rs:491`).

Acceptance:

- [ ] After a commit with another file still staged, **Undo** runs `git reset --soft HEAD@{1}`, says *Undid the last
      commit; its changes are staged*, and both files are staged.
- [ ] After a merge, **Undo** says *Undo failed: Git error: Cannot undo "merge feature": only a commit, an amend, a
      reset, a checkout or a drop of commits can be undone. Use Reset on a commit of the graph to move the branch.*
      and `HEAD` does not move.
- [ ] During a merge stopped on a conflict, **Undo** refuses with *A merge is in progress: finish or abort it before
      undoing.*
- [ ] After a commit followed by a stash, **Undo** takes back the commit.
- [ ] After a hard reset with a clean working tree, **Undo** puts the branch and the files back.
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
- **Plan**: an undone checkout → `git checkout B` (*checkout: moving from A to B [ctrlgit-redo]*); an undone commit
  or reset → `git reset --soft` / `git reset --keep` (then `--mixed`) to `HEAD@{n+1}`, as recorded; an undone drop →
  `git reset --keep` to the tip after the drop and the stacked branches moved again.
- **Thread**: *background*, on the repository's serial worker (label *Redoing*); cancellable.
- **Danger**: None.
- **Undo**: `undo.undo` takes it back again.
- **After**: *Redid branch checkout*, *Redid the undone commit / reset*, *Redid the drop* (*, and 'a' with it*);
  **Redo** is disabled again.
- **Refuses**: palette: *Nothing to redo*. Core, shown as **Redo failed: <error>**: *A <kind> is in progress: finish
  or abort it before redoing.*; *Nothing to redo: the last action was not an undo.*; a drop redone with uncommitted
  changes in the way: *Your uncommitted changes touch files the branch would change back: commit or stash them first.
  (…)*.
- **Uses**: `undo.undo`.
- **Tested by**: `tests/ops_workflows_e2e.rs::redo_restores_what_undo_reverted`,
  `tests/drop_commits.rs::undo_puts_the_dropped_commits_back_and_redo_drops_them_again`,
  `tests/drop_commits.rs::undo_and_redo_of_a_drop_move_back_only_what_it_moved`,
  `app/e2e_tests/rewrite.rs::e2e_toolbar_undo_then_redo_restores_the_commit`,
  `app/e2e_tests/rewrite.rs::e2e_undo_reflog_and_settings_keys_wait_for_a_dialog`.

Acceptance:

- [ ] After **Undo** of a commit, **Redo** is enabled; clicking it puts the commit back and says *Redid the undone
      commit / reset*.
- [ ] After **Undo** of a checkout, **Redo** checks the other branch out again and says *Redid branch checkout*.
- [ ] A git action run after the Undo (a fetch) disables **Redo** and dims the palette command with
      *Nothing to redo*.
- [ ] With no Undo as the last move of `HEAD`, `Ctrl+Y` says *Redo failed: Git error: Nothing to redo: the last action
      was not an undo.* and changes nothing.
- [ ] Undo, Redo, Undo of a drop leaves the branch and its stacked branches where the first Undo put them.
