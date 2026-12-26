# Cherry-pick and revert

Applying commits of another branch onto the one checked out (cherry-pick), and making new commits that undo selected
commits (revert), including the choice of parent a merge commit needs. The guide describes them in
[Interactive Cherry-Pick, Rebase & Reword](../../USER_GUIDE.md#6-interactive-cherry-pick-rebase--reword) (*Reverting
or cherry-picking a merge commit*) and
[Messages while a rebase, cherry-pick or revert is stopped](../../USER_GUIDE.md#messages-while-a-rebase-cherry-pick-or-revert-is-stopped).
A cherry-pick or revert that stops on a conflict is an operation (`operation.`). Both act on commits pointed at in the
graph: no palette command starts them, and no drag cherry-picks (dragging a commit onto another commit squashes it,
`rebase.squash-commits`).

### `pick.cherry-pick` — Cherry-pick commits onto the current branch

Applies one or several selected commits on top of `HEAD`, after reviewing them in the interactive editor where they
can be reordered, reworded, squashed or dropped.

- **Kind**: Operation
- **Function**: `ctrlgit_core::interactive_rebase::cherry_pick_plan(root, hashes) -> AppResult<Vec<PlanCommit>>`
  and `run_interactive_rebase(root, &RebaseTarget::OntoHead, steps)`; for a selection with a merge commit,
  `ctrlgit_core::ops::cherry_pick_with_mainline(root, hashes, Some(parent))`
  (`crates/ctrlgit-core/src/interactive_rebase.rs`, `crates/ctrlgit-core/src/ops/replay.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`replay_commits`, `open_cherry_pick_editor`,
  `show_cherry_pick_editor`, `start_rebase_editor`, `ask_merge_parent`), the editor
  `crates/ctrlgit-ui/src/rebase_editor.rs`, the dialog `PromptModal::ReplayMerge` in
  `crates/ctrlgit-ui/src/app/prompt_modal.rs`.
- **Entry points**: a commit's right-click menu in the graph **Cherry-Pick N commit(s)...**, on the commits selected
  (`Ctrl+Click` for several) or the commit clicked. In the editor: the actions and keys of `rebase.interactive`, then
  **Start Cherry-Pick**.
- **Offered when**: on any commit row of the graph (not the WIP row).
- **Asks**: when a selected commit is a merge, **Cherry-Pick Merge Commit**: *Commit <short hash> is a merge.* (or *N
  of the selected commits are merges; the parent number chosen applies to each.*), *Apply what the merge brought to
  the parent below (git cherry-pick -m).*, radios *Parent 1: <short hash> <subject> (<branches>) — the branch it was
  merged into* (default) and *Parent 2: … — the branch that was merged*, buttons **Cancel** (or `Esc`) and
  **Cherry-pick (parent N)**. Otherwise the editor **Interactive Cherry-Pick** (*Applying N commits onto <branch>*),
  unless `ctrlgit.cherryPick.promptConfirmation` is off; then **Autostash Would Delete Files** only when git's
  autostash would delete something.
- **Reads**: on a thread, the merges among the selection (`git rev-list --no-walk=unsorted --min-parents=2 --parents
  --stdin`) and the subjects of the first merge's parents; then the plan: `git cat-file
  --batch-check=%(objectname) %(objecttype)`, `git rev-list --topo-order --reverse --stdin` (with `^HEAD`), `git
  rev-list --no-walk=sorted --reverse --stdin`, `git log --no-walk=unsorted --stdin`: four commands whatever the
  number of commits, oldest first.
- **Plan**: without merges, `git rebase -i --autostash HEAD` whose todo lists the commits as `pick` lines (with the
  editor's changes), `GIT_SEQUENCE_EDITOR=cp '<todo>'`, `GIT_EDITOR=true`; stacked branches are never moved. With a
  merge, `git cherry-pick -m <parent> <commits, oldest first>` (`--stdin` when the hashes exceed the command-line
  budget), in the graph's order: `git rev-list --topo-order --reverse --stdin` from the commits to the parents of their
  common ancestor, excluded as `^<base>^@`, which every git reads on its standard input.
- **Thread**: *background* (reads with `read_then`; the run on the repository's serial worker, cancellable).
- **Danger**: None: new commits are added on top of `HEAD`; uncommitted changes are stashed and put back
  (`--autostash`). Several with something staged, a merge among them, are refused before git runs, as `pick.revert`. A
  repository where a commit puts a file refuses it, as `merge.into-current`.
- **Undo**: not by `undo.undo`: the last entry is a rebase (*Cannot undo "rebase (finish)" …*) or a cherry-pick
  (*Cannot undo "cherry-pick" …*); `reset.to-commit` on the commit before moves the branch back.
- **After**: **Cherry-picked N commits onto <branch>.** (the commits HEAD has that it had not before, one `git rev-list`
  on the job's thread), and the graph selects the commits made in place of those picked, if those are still what is
  selected (a commit clicked while it ran stays selected), and the panel compares the commits made, once the refresh
  that brings them is read (`redo_selection_details`, `app.rs`); ended while another repository is shown, they are
  selected on the return, on the same terms, never later. One that stopped counts and selects its commits in the same way when
  it ends by **Continue Cherry-pick** or *Skip*, from where it started (`interactive_rebase::cherry_pick_started_at`, the
  tip `CHERRY_PICK_MARKER` holds), also in a CtrlGit started since: **Cherry-picked 2 commits onto main.**, or **Skipped commit
  <hash>. Cherry-picked 1 commit onto main.** With a merge **Cherry-picked
  N commit(s), keeping parent N**, the selection left as it was. A
  conflict stops it (`operation.panel`), called a cherry-pick either way (D27): *Cherry-pick in progress*, *Cherry-pick
  Conflicts*, *Picking commit <short hash> onto <branch>*, **Continue Cherry-pick**, **Abort** asking *Abort
  Cherry-pick*, the palette's *Git: Continue Cherry-pick* and *Git: Abort Cherry-pick…*. The editor's plan is a rebase
  for git: CtrlGit knows it by `rebase-merge/ctrlgit-cherry-pick` (`interactive_rebase::CHERRY_PICK_MARKER`, written
  when it stops, gone with git's folder), continues, skips and aborts it as a rebase, with a rebase's hooks, and a
  terminal goes on with `git rebase --continue` or `--abort`, not `git cherry-pick`.
- **Refuses**: while an operation is stopped (the menus say *A merge is in progress: Continue or Abort it first, then
  cherry-pick*; decision D32); the commit where a shallow clone's history stops, which git would apply with every file it has
  (`commit.amend`'s sentence: *Nothing was changed: …* from the editor, *Nothing was cherry-picked: …* without it); *Could not read the selected commits: <error>*; **Cannot cherry-pick: <error>** (*'<hash>' is not a
  commit of this repository.*); at Start: *Cannot cherry-pick: the plan was made for '<onto>', and '<now>' is checked
  out now. Open the editor again.*, *Finish or abort the operation in progress first.*; Start disabled while *Every
  commit is dropped: there is nothing to cherry-pick.* or another validation sentence of `rebase.interactive`; a
  failure: **Interactive cherry-pick failed: <error>** / **Cherry-pick failed: <error>**; core: *Commit <short hash>
  is a merge: choose which parent's side to keep to cherry-pick it.*, *Merge <short hash> has N parents, not M.*
- **Settings**: `ctrlgit.cherryPick.promptConfirmation` (default on: review in the editor first; off: the plan runs
  as listed), `ctrlgit.git.skipHooksWhenReplaying`.
- **Uses**: `rebase.interactive`, `operation.panel`, `operation.continue-operation`, `operation.abort`.
- **Tested by**: `crates/ctrlgit-core/tests/replay_with_staged_changes.rs::pick_cherry_pick__a_merge_among_several_with_something_staged_keeps_it`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::pick_cherry_pick__counts_a_file_over_a_folder_left_ignored`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::pick_cherry_pick__refuses_a_commit_that_puts_a_file_where_a_repository_is`,
  `tests/ops_workflows_e2e.rs::interactive_cherry_pick_reorders_rewords_squashes_and_drops_onto_head`,
  `tests/ops_workflows_e2e.rs::a_merge_commit_is_reverted_or_cherry_picked_against_the_chosen_parent`,
  `tests/interactive_rebase_onto.rs::an_interactive_cherry_pick_of_900_commits_is_planned_in_four_short_commands`,
  `app/e2e_tests/diffs.rs::e2e_rebase_editor_cherry_picks_selected_commits_dropping_one`,
  `app/e2e_tests/diffs.rs::pick_cherry_pick__e2e_the_commits_made_are_selected_and_counted`,
  `app/e2e_tests/rewrite.rs::e2e_cherry_pick_without_prompt_applies_right_away`,
  `tests/replay_git_versions.rs::pick_cherry_pick__keeps_the_graph_order_with_each_git`,
  `app/e2e_tests/diffs.rs::pick_cherry_pick__e2e_one_continued_after_a_conflict_selects_and_counts_the_commits_made`,
  `app/e2e_tests/diffs.rs::pick_cherry_pick__e2e_one_that_skips_a_commit_selects_and_counts_the_others`,
  `app/e2e_tests/diffs.rs::pick_cherry_pick__e2e_a_stop_on_a_conflict_is_called_a_cherry_pick`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::pick_cherry_pick__the_commits_made_while_another_repository_is_shown_never_replace_a_later_selection`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::pick_cherry_pick__e2e_the_panel_compares_the_commits_made`.

Acceptance:

- [ ] **Cherry-Pick 2 commit(s)...** on two commits of `feature` opens **Interactive Cherry-Pick** with *Applying 2
      commits onto main*, oldest at the bottom, and changes nothing until **Start Cherry-Pick**.
- [ ] Dropping one of them in the editor applies only the other on top of `main`.
- [ ] With `ctrlgit.cherryPick.promptConfirmation` off, the commits are applied at once without the editor.
- [ ] Selecting a merge commit asks **Cherry-Pick Merge Commit** with *Parent 1* chosen, and **Cherry-pick (parent
      1)** runs `git cherry-pick -m 1 <merge>`.
- [ ] 900 selected commits are planned with four git commands, each reading the hashes on its standard input.
- [ ] Commits made in the same second, chosen in another order, are applied oldest first with git 2.39, 2.42, 2.45
      and 2.56.
- [ ] Checking out another branch while the editor is open makes **Start Cherry-Pick** refuse with *Cannot
      cherry-pick: the plan was made for 'main', and 'other' is checked out now. Open the editor again.*
- [ ] A commit of `topic` picked onto `main` that conflicts shows *Cherry-pick in progress*, *Cherry-pick Conflicts*,
      *Picking commit <short hash> onto main* and **Continue Cherry-pick**, never *Rebase*; **Abort** asks *Abort
      Cherry-pick* and puts `main` back where it was.
- [ ] A cherry-pick of A that ends while B is shown: back in A, its commits are selected; a commit clicked then stays
      selected after the next job of A ends.
- [ ] After a cherry-pick of three commits, straight or continued after a conflict, the panel compares the three
      commits made, not those picked nor the first one made alone.

### `pick.revert` — Revert commits

Adds commits that undo what the selected commits did, keeping the history; for a merge commit, after choosing whose
side to keep.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::revert_multiple(root, hashes) -> AppResult<()>` and
  `ctrlgit_core::ops::revert_with_mainline(root, hashes, Some(parent))` (`crates/ctrlgit-core/src/ops/replay.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`replay_commits`, `replay_without_merges`,
  `ask_merge_parent`), `PromptModal::ReplayMerge` in `crates/ctrlgit-ui/src/app/prompt_modal.rs`.
- **Entry points**: a commit's right-click menu in the graph **Revert N commit(s)** (with `...` when the selection
  has a merge commit, since a dialog comes first).
- **Offered when**: on any commit row of the graph.
- **Asks**: nothing for ordinary commits: it runs at once. With a merge: **Revert Merge Commit**, *Commit <short
  hash> is a merge.*, *Keep the side of the parent below and undo what the merge brought from the others (git revert
  -m).*, the parents as for `pick.cherry-pick` (*Parent 1* by default), **Cancel** and **Revert (parent N)**.
- **Reads**: on a thread, the merges among the selection (`git rev-list --no-walk=unsorted --min-parents=2 --parents
  --stdin`) and the subjects of the first merge's parents.
- **Plan**: `git revert --no-edit <commits, newest first in the graph's order>`; with a merge `git revert --no-edit
  -m <parent> <commits>`; `--stdin` with the hashes on standard input when they exceed the command-line budget.
- **Thread**: *background*, on the repository's serial worker; cancellable.
- **Danger**: None: new commits are added; git refuses when uncommitted changes are in the way. A repository where the
  revert brings a file back refuses it, as `merge.into-current`. Several commits with something staged are refused
  before git runs: git would refuse the first one and stay in the middle of the revert, whose **Abort** throws the
  staged work away.
- **Undo**: not by `undo.undo` (*Cannot undo "revert": only a commit, an amend, a reset, a checkout or a drop of
  commits can be undone. Use Reset on a commit of the graph to move the branch.*); `reset.to-commit` removes the
  revert commits.
- **After**: **Reverted N commit(s)**; with a merge **Reverted N commit(s), keeping parent N**. A conflict stops it
  (`operation.panel`, *Revert in progress*, **Continue Revert**).
- **Refuses**: while an operation is stopped, in the menus and in the core: *A merge is in progress: Continue or Abort it
  first, then revert. Nothing was changed.* (decision D32); several commits with something staged: *Nothing was reverted: '<path>' is staged, and git reverts
  several commits only with nothing staged. Commit, stash or unstage it first.*; *Could not read the selected commits:
  <error>*; the commit where a shallow clone's history stops, whose revert would delete every file that came before it
  (*Nothing was reverted: …*, `commit.amend`'s sentence); **Revert failed: <error>**, with *Commit <short hash> is a merge: choose which parent's side to keep to
  revert it.* or *Merge <short hash> has N parents, not M.*
- **Settings**: `ctrlgit.git.skipHooksWhenReplaying`.
- **Uses**: `operation.panel`, `operation.continue-operation`, `operation.skip`, `operation.abort`.
- **Tested by**: `tests/shallow_cut.rs::pick_revert__the_commit_a_shallow_clone_stops_at_is_refused`,
  `crates/ctrlgit-core/tests/replay_with_staged_changes.rs::pick_revert__several_with_something_staged_are_refused_and_nothing_starts`,
  `replay_with_staged_changes.rs::pick_revert__is_not_refused_with_changes_not_staged_nor_for_a_single_commit`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::pick_revert__refuses_to_bring_back_a_file_where_a_repository_is`,
  `tests/ops_workflows_e2e.rs::commits_with_the_same_date_are_reverted_in_the_graph_order_whatever_the_selection`,
  `tests/ops_workflows_e2e.rs::a_merge_commit_is_reverted_or_cherry_picked_against_the_chosen_parent`,
  `tests/ops_workflows_e2e.rs::history_operations_cover_cherry_pick_revert_rebase_merge_reset_and_undo`,
  `tests/interactive_rebase_onto.rs::a_revert_of_900_commits_runs_with_short_command_lines`,
  `app/e2e_tests/rewrite.rs::e2e_reverting_a_merge_asks_which_parent_to_keep`.

Acceptance:

- [ ] **Revert 1 commit(s)** on an ordinary commit runs `git revert --no-edit <hash>` with no question and says
      **Reverted 1 commit(s)**.
- [ ] Two commits with the same date are reverted newest first in the graph's order, whatever order they were
      selected in.
- [ ] **Revert 1 commit(s)...** on a merge asks **Revert Merge Commit**; **Revert (parent 1)** runs `git revert
      --no-edit -m 1 <merge>` and says **Reverted 1 commit(s), keeping parent 1**.
- [ ] Reverting 900 commits never builds a command line over the budget.
- [ ] A revert that conflicts leaves *Revert in progress* with **Continue Revert** and **Abort**.
