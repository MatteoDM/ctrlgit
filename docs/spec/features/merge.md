# Merge

Merging a branch or a commit into the branch checked out, from a branch's menu, the graph, a drag or the command
palette, and previewing what a merge or a rebase with a branch would leave in conflict before running it. The guide
describes them in [Local Branch Actions](../../USER_GUIDE.md#local-branch-actions),
[Pull, Merge, Rebase and Drop with git's Autostash](../../USER_GUIDE.md#pull-merge-rebase-and-drop-with-gits-autostash),
[Previewing Conflicts Before a Merge or a Rebase](../../USER_GUIDE.md#previewing-conflicts-before-a-merge-or-a-rebase)
and [Cross-Branch Drag and Drop Operations](../../USER_GUIDE.md#19-cross-branch-drag-and-drop-operations). A merge
that stops on conflicts becomes an operation (`operation.`), resolved with `conflict.`; a fast-forward alone is
`branch.fast-forward`.

### `merge.into-current` — Merge a branch into the current one

Brings the commits of another branch (local or remote) or of a commit of the graph into the branch checked out, as
`git merge` does: a fast-forward when it can, a merge commit otherwise.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::merge(root, ref_name) -> AppResult<()>` (`crates/ctrlgit-core/src/ops/replay.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs` (`merge_into_current`, the branch menu's
  `BranchAction`s and `DropAction::Merge`), `crates/ctrlgit-ui/src/app/graph_tab.rs` (`GraphAction::Merge`),
  `crates/ctrlgit-ui/src/app/git_autostash.rs` (`queue_asking_git_autostash`, `Autostashes::Merge`), the menus of
  `crates/ctrlgit-ui/src/branch_menu.rs`.
- **Entry points**: a local or remote branch's right-click menu (sidebar or chip) **Merge '<name>' into
  '<current>'**; a commit's right-click menu in the graph **Merge into '<current>'**; dragging a branch onto another
  branch, then **Merge '<source>' into '<into>'** in the drop menu; **Merge '<branch>'** in the Conflict Preview
  dialog (`merge.preview-conflicts`); the command palette, then the branch picked in *Merge into '<current>'*.
- **Commands**: `PaletteCommand::MergeIntoCurrent` (*Git: Merge Branch into Current…*).
- **Offered when**: a branch is checked out and the repository has a commit. The branch menu offers the entry only
  when the current branch does not already contain the other one; otherwise it shows **'<current>' already contains
  '<name>'** instead. The drop menu offers it only when it would do something; for a target checked out in another
  worktree it is left out and the menu says *'a' is checked out in the worktree at '…': merge into it or rebase it
  there.*
- **Asks**: nothing, unless git's autostash would run (`merge.autoStash`, or `--autostash` in
  `branch.<name>.mergeOptions`) and would delete something: then **Autostash Would Delete Files** names it, with
  **Stash Anyway** and **Cancel** (or **Autostash Can't Run** when a repository is in the way).
- **Reads**: whether git's autostash runs for this merge (`ops::merge_autostashes`), on a thread and only when the
  configuration turns it on, read as git reads it (in a linked worktree an `includeIf "gitdir:…"` is matched against
  the worktree's own Git directory); the list of changes the window already has.
- **Plan**: `git merge <branch>`; a branch that shares its name with a tag is named `refs/heads/<branch>` (local) or
  `refs/remotes/<remote>/<branch>` so the branch, not the tag, is merged. A drop onto a branch not checked out runs
  the checkout of `<into>` first (`branch.checkout`), then the merge.
- **Thread**: *background*, on the repository's serial worker (`queue_local_job`); it can be cancelled from the
  action bar's **Cancel**.
- **Danger**: None: nothing is thrown away. Nor in a submodule: with `submodule.recurse` on git would reset them too when
  it refuses, and on *Abort* and *Skip*, so every merge, rebase, cherry-pick, revert and `git am` gets `-c
  submodule.recurse=false` (`git::exec`; not shown in the Git Console), which moves no submodule either way. git refuses when uncommitted changes would be overwritten. A merge commit
  git refuses (something staged, a file changed or untracked where the merge writes) resets the working tree from Git
  2.38 on, and what git does not save goes: the changes of a file marked *Assume Unchanged*, what stands where the
  last commit has a file or a folder, the changes out of a sparse checkout's folders, or every change with
  `apply.whitespace=error`. Where there is one of these, CtrlGit asks git first whether it would refuse
  (`ops::refused_merge`: `git merge-tree`, `git read-tree -n` on a copy of the index) and refuses the merge itself.
  Elsewhere no git process is added, and nothing is asked: the index and the listing of the tracked folders tell, in
  process. Where `HEAD` has a gitlink whose folder holds a repository (a submodule checked out, or one embedded there)
  and the merge puts a file at that path or at a folder above it, git deletes the repository with its uncommitted work
  and says nothing: CtrlGit refuses before git runs, as `branch.checkout` does, and so the files in the folder of a
  submodule that is not checked out. The same look
  (`over_repositories::before`, called for every git CtrlGit starts) covers a rebase, a cherry-pick, a revert, a stash
  put back, a patch applied as a commit, a bisect, and *Continue*, *Skip* and *Abort* of one that stopped. It follows
  what git would do to those folders, commit by commit, an autostash included, which takes a submodule whose new
  commit is staged back to the one of `HEAD` first, so only what git would delete, or stop at, is refused: a file the
  other side always had, a conflict there, a submodule that moves, comes or goes are not. A submodule taken out of the
  index (`git rm --cached`) is not looked at. In a repository with no repository at a gitlink it reads the index, in
  process, and runs no git; with one, what the commits have at those paths, in process too, and git only once one of
  them has a file there. Two sides that merged each other are asked of `git merge-tree` (Git 2.38); with an older git
  such a merge may be refused where git would keep the repository.
  In a sparse checkout git writes over a file it does not track, without refusing: every merge, fast-forward, rebase,
  cherry-pick, revert, `git am --3way`, bisect step and stash put back, and *Continue*, *Skip* and *Abort* of one that
  stopped, is looked at first (`ops::sparse_untracked::before`, called for every git CtrlGit starts) and refused in git's
  words: *The following untracked working tree files would be overwritten by merge: …*. What git would write is `git
  merge-tree`'s answer, step by step to the first conflict, for up to 50 commits (Git 2.38; 2.45 for a series), and
  past that every path the commits touch: a folder one of them renames is not seen there. A stash is merged into the
  index, as git does, and *Continue* starts from the resolution staged. Not refused: a file with the content git writes, one
  git ignores, one out of the folders chosen but where the merge leaves a conflict. Elsewhere nothing is read but the
  setting, in process; there, a pull runs in steps (`sync.pull`).
- **Undo**: not by `undo.undo`: Undo refuses a merge with *Cannot undo "merge <name>": only a commit, an amend, a
  reset, a checkout or a drop of commits can be undone. Use Reset on a commit of the graph to move the branch.*
  `reset.to-commit` moves the branch back.
- **After**: **Merged '<name>'** (from the graph **Merged commit <short hash>**, from a drop **Merged '<source>' into
  '<into>'**). On conflicts the merge is left in progress, the first conflicted file opens in the merge tool and the
  status message says *Stopped on 1 conflicted file: resolve them (Resolve Conflicts), then continue, or abort*; the
  operation banner and panel take over (`operation.panel`).
- **Refuses**: the branch checked out can't be read (its file damaged or held): *Nothing was merged: branch 'main' can't be
  read, …* with the way out, before git, which would write the files and then fail to move the branch; while an operation
  is stopped, in the menus, the palette and the core (decision D32); as git would, before it starts, where its refusal would lose files: *Merge failed: Nothing was merged:
  '<path>' is staged, and git makes a merge commit only with nothing staged. Commit, stash or unstage it first.*, *…
  '<path>' is changed here, and the merge changes it too. Commit or stash the changes first.* (one marked *Assume
  Unchanged*: *… is changed here, which Assume Unchanged hides, and the merge changes it too. Turn Assume Unchanged off
  for it (Locally Ignored Files), then commit or stash the changes.*), *… '<path>' is not
  tracked, and the merge writes a file there. Move it away, or commit it, first.*; a branch's menu and the palette,
  when the branch on screen at the click is no longer checked out: *Nothing was merged: '<b>' is no longer checked out. Check it out and
  merge again.*; palette: *Open a repository first*,
  *The repository has no commit yet*, *HEAD is not on a branch*, *Finish or abort the operation in progress first*.
  Handler: **Merge failed: <error>** (drop: **Merge into '<into>' failed: <error>**; a repository in the way: *'lib/'
  is a Git repository where '<branch>' has a file: git would delete it with its uncommitted work …* (the words of
  `branch.checkout`); a failed checkout first: **Could not check out '<into>': <error>**); when git refuses because
  files are still in conflict, the status message says *Files are still in conflict: resolve them and continue, or
  abort, before starting another merge, rebase or pull*.
- **Settings**: none of CtrlGit's; git's `merge.autoStash` and `branch.<name>.mergeOptions`.
- **Uses**: `branch.checkout`, `merge.preview-conflicts`, `operation.panel`, `conflict.resolve`,
  `hooks.retry-without-hooks`, `app.status-message`.
- **Tested by**: `crates/ctrlgit-core/tests/unread_parts.rs::merge_into_current__a_damaged_branch_is_refused_before_git_writes`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::merge_into_current__with_an_autostash_looks_at_a_submodule_whose_commit_is_staged`,
  `crates/ctrlgit-core/tests/refused_merges.rs::merge_into_current__is_refused_only_where_git_refuses_it`,
  `refused_merges.rs::merge_into_current__starts_no_other_git_where_nothing_is_at_risk`,
  `refused_merges.rs::merge_into_current__a_refused_one_keeps_the_changes_of_an_assume_unchanged_file`,
  `refused_merges.rs::merge_into_current__a_refused_one_keeps_what_stands_where_a_tracked_file_or_folder_was`,
  `refused_merges.rs::merge_into_current__a_refused_one_keeps_the_changes_out_of_the_sparse_checkout`,
  `refused_merges.rs::merge_into_current__a_refused_one_keeps_every_change_with_apply_whitespace_error`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::merge_into_current__a_conflict_over_the_submodule_is_gits_to_say`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::merge_into_current__runs_where_git_keeps_our_side_of_a_criss_cross`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::operations__look_in_a_sha256_repository_too`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::operations__are_refused_where_git_deletes_a_repository_and_only_there`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::merge_into_current__refuses_a_branch_with_a_file_where_a_repository_is`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::merge_into_current__runs_where_the_other_branch_only_kept_the_file`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::operations__run_no_git_more_than_before`,
  `app/e2e_tests/branches.rs::e2e_sidebar_merges_a_branch_into_the_current_one`,
  `app/e2e_tests/remotes.rs::merge_into_current__e2e_a_merge_clicked_during_a_checkout_never_goes_into_the_other_branch`,
  `app/e2e_tests/branches.rs::e2e_dragging_a_sidebar_branch_onto_a_graph_label_merges_diverged_branches`,
  `app/e2e_tests/branches.rs::e2e_dropping_a_branch_merges_it_into_a_branch_not_checked_out`,
  `app/e2e_tests/palette.rs::e2e_the_palette_switches_and_merges_branches_in_two_steps`,
  `app/e2e_tests/autostash_config.rs::e2e_merge_into_current_with_merge_autostash_asks_first`,
  `crates/ctrlgit-core/tests/git_autostash.rs::merge_into_current__autostash_in_a_linked_worktree_reads_gitdir_as_git_reads_it`,
  `app/e2e_tests/conflicts.rs::e2e_a_merge_that_stops_on_conflicts_is_no_error_in_the_git_console`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::merge_into_current__refused_by_git_leaves_the_work_in_the_submodules`,
  `crates/ctrlgit-core/tests/sparse_writes_over_nothing.rs::merge_into_current__in_a_sparse_checkout_loses_and_refuses_what_git_does_elsewhere`.

Acceptance:

- [ ] `conf.toml` marked *Assume Unchanged* and changed, `b.txt` staged, a merge of a diverged branch: refused naming
      `b.txt`, `git merge` not started, and `conf.toml` keeps its changes. With nothing staged the merge runs, and
      `conf.toml` keeps them too.
- [ ] **Merge 'feature' into 'main'** from the sidebar runs `git merge feature` and the status message says
      **Merged 'feature'**.
- [ ] With a tag `feature` beside the branch `feature`, the merge runs `git merge refs/heads/feature`.
- [ ] Dropping `feature` on `main` while `other` is checked out checks out `main`, then merges, and says **Merged
      'feature' into 'main'**.
- [ ] A merge that conflicts on one file leaves `MERGE_HEAD`, opens that file, and says *Stopped on 1 conflicted
      file: resolve them (Resolve Conflicts), then continue, or abort*, with no error in the Git Console.
- [ ] Without `merge.autoStash`, starting a merge starts no git process before `git merge`; with it, and a file
      that the autostash would delete, **Autostash Would Delete Files** is asked first and **Cancel** runs nothing.
- [ ] The palette command is dimmed with *HEAD is not on a branch* on a detached HEAD and *Finish or abort the
      operation in progress first* during a rebase.
- [ ] `Ctrl+Z` after the merge says the merge cannot be undone and leaves the branch where it is.

### `merge.preview-conflicts` — Preview the conflicts of a merge or a rebase

Shows, before anything runs, which files a merge of a branch into the current one, and a rebase of the current one
onto it, would leave in conflict, and at which commit the rebase would stop.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::preview_merge(root, ours, theirs)` and
  `ctrlgit_core::ops::preview_rebase(root, onto, branch)` (`crates/ctrlgit-core/src/ops/preview.rs`);
  `conflict_preview_unavailable` for the git version.
- **Implemented in**: `crates/ctrlgit-ui/src/app/conflict_preview.rs` (`open_conflict_preview`, the **Conflict
  Preview** dialog), `crates/ctrlgit-ui/src/branch_menu.rs` (`preview_conflicts_item`).
- **Entry points**: a local or remote branch's right-click menu **Preview Merge and Rebase Conflicts...** (hover:
  *What a merge or a rebase would leave in conflict (git merge-tree), without touching your files*); the command
  palette, then the branch picked in *Conflicts of a merge or a rebase of '<current>' with*.
- **Commands**: `PaletteCommand::PreviewConflicts` (*Git: Preview Merge and Rebase Conflicts with Branch…*).
- **Offered when**: a branch is checked out, the repository has a commit, another branch exists and git is 2.38 or
  newer; the menu entry is greyed out with the version reason otherwise.
- **Reads**: the merge: `git merge-tree --write-tree --name-only --no-messages -z <current> <branch>`. The rebase:
  `git rev-list --reverse --cherry-pick --right-only --no-merges --format=%H%x00%s <branch>...<current>`, then for
  each commit to replay, at most 20 (`REBASE_PREVIEW_COMMITS`), `git merge-tree --write-tree --name-only
  --no-messages -z --merge-base=<commit>^ <tree so far> <commit>` (Git 2.45 or newer), until the first that conflicts.
  The git version comes from the window's git check: no process.
- **Thread**: *background* (`read_then`); the dialog opens with its result. Nothing is written to the repository,
  the index or the working tree.
- **After**: the dialog **Conflict Preview** shows **Merge '<branch>' into '<current>'** and **Rebase '<current>' onto
  '<branch>'**, each with *No conflicts* or *N file(s) in conflict:* and the files; for the rebase *Stops at commit i
  of n, <short hash> "<subject>", on N files:*, *N commits replay without conflicts* (*1 commit replays without
  conflicts*), *The first 20 of N commits replay without conflicts (later ones are not checked)*, *'<current>' has no
  commit to replay*, or with Git older than 2.45 *N commit(s) to replay. This Git is older than 2.45 and can't replay
  them one by one here: the merge above is a guide*. A footnote says *Computed from the commits with git merge-tree:
  uncommitted changes are not counted, and nothing was changed.* Buttons: **Close (Esc)**, **Merge '<branch>'**
  (`merge.into-current`) and **Rebase onto '<branch>'** (`rebase.onto`), shortened to **Merge** / **Rebase** when
  narrow, disabled with *Finish or abort the <operation> in progress first* during an operation.
- **Refuses**: palette: *Open a repository first*, *The repository has no commit yet*, *HEAD is not on a branch*,
  *Previewing conflicts needs Git 2.38 or newer (git merge-tree --write-tree); this is <major>.<minor>*, *No other
  branch*. Handler: *Check out a branch to preview a merge or a rebase into it*; a failed read shows *Could not
  preview the merge: <error>* in the dialog.
- **Uses**: `repo.git-check`, `merge.into-current`, `rebase.onto`.
- **Tested by**: `tests/conflict_preview.rs::a_merge_preview_lists_the_conflicts_and_touches_nothing`,
  `tests/conflict_preview.rs::a_merge_preview_reads_the_branch_not_a_tag_of_its_name`,
  `tests/conflict_preview.rs::a_rebase_preview_says_which_commit_stops_on_which_files`,
  `tests/conflict_preview.rs::an_old_git_is_said_before_the_preview_runs`,
  `app/e2e_tests/branches.rs::e2e_conflicts_are_previewed_before_a_merge_and_the_merge_runs_from_there`,
  `app/e2e_tests/palette.rs::e2e_the_newer_commands_run_from_the_palette_or_say_why_not`.

Acceptance:

- [ ] Previewing `feature` (which changes `a.txt` as `main` does) from `main` shows *1 file in conflict:* `a.txt`
      under the merge, and *Stops at commit 1 of 1* under the rebase; with Git 2.39 to 2.44, *1 commit(s) to replay.
      This Git is older than 2.45…* under the rebase.
- [ ] After the preview, `git status` is unchanged, `HEAD` and every ref are where they were, and no file changed.
- [ ] With a tag named like the branch, the preview merges the branch, not the tag.
- [ ] With Git 2.37, the menu entry is greyed out and the palette command dimmed with *Previewing conflicts needs Git
      2.38 or newer (git merge-tree --write-tree); this is 2.37*, and no git process runs.
- [ ] With 25 commits to replay and none conflicting, the dialog says *The first 20 of 25 commits replay without
      conflicts (later ones are not checked)*.
- [ ] **Merge 'feature'** in the dialog runs `git merge feature`, as the branch menu does.
