# Worktrees

Linked worktrees: the WORKTREES section of the sidebar, adding a worktree from a branch, a tag or a commit, opening,
locking, removing and pruning one, the badge of the graph on a commit checked out in another worktree, and what the
branch actions leave out for a branch held by another worktree. The guide describes them in
[USER_GUIDE §8](../../USER_GUIDE.md#8-worktrees--multi-directory-development).

### `worktree.list` — Worktrees in the sidebar

Each worktree of the repository, with the branch or commit it has checked out, its folder, and whether it is the main
one, the one open, locked, in the middle of an operation or gone.

- **Kind**: View
- **Function**: `ctrlgit_core::git::parse` parses `git worktree list --porcelain` (read by the refresh,
  `crates/ctrlgit-core/src/repo.rs:1800`); drawn by the WORKTREES section of `crates/ctrlgit-ui/src/sidebar/mod.rs`
  and its menu `worktree_menu`.
- **Implemented in**: `crates/ctrlgit-ui/src/sidebar/mod.rs` (WORKTREES section, `worktree_menu`),
  `crates/ctrlgit-core/src/repo.rs`.
- **Entry points**: the sidebar's **Refs** tab, section **WORKTREES** with its count and its **+** (*Add
  worktree...*, `worktree.add`); a click, or `Space`, on a row selects its commit in the graph; a double click or
  `Enter` opens it (`worktree.open`); its `⋮` button or right click opens its menu: **Prune Worktrees** (a worktree
  whose folder is gone), **Open This Worktree**, **Open Worktree in New Tab**, **Open in Background Tab**, **Remove This
  Worktree…**, **Remove Worktree and Delete '<branch>'…**, **Remove Worktree and Delete '<branch>' (Local & Remote)…**,
  **Lock This Worktree…** / **Unlock This Worktree**, **Select Commit in Graph**, and the folder's actions.
- **Reads**: `git worktree list --porcelain -z` once per refresh, without `-z` before Git 2.36 (tried twice before
  it is said unreadable; with no linked worktree, read in process); a folder named with spaces at its ends, or a line
  break with `-z`, is read as it is. The uncommitted changes of other worktrees are never read.
- **Thread**: background (the refresh).
- **After**: a house marks the main worktree and a tree a linked one, green for the one open; the branch (or *detached
  at* its commit) and, dimmed, the folder; badges for an operation in progress there, `missing` (folder gone),
  `locked` and `current`.
- **Refuses**: when `git worktree list` fails, the section shows *Can't read the worktrees* above the rows last read
  (none, and no count, when it never could), and hovering it gives git's error; with no linked worktree, *(No worktrees)*.
- **Uses**: `repo.unread-part`, `graph.select-commit`, `repo.refresh`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_a_worktree_list_git_cannot_read_says_so_in_the_sidebar`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::rebase_abort_continue_and_worktree_lifecycle_are_end_to_end`,
  `crates/ctrlgit-core/tests/worktree_list.rs::worktree_list__a_folder_with_spaces_at_its_ends_is_read_as_it_is_with_each_git`,
  `…/worktree_list.rs::worktree_list__the_format_of_a_git_before_2_36_keeps_the_spaces_of_a_path`,
  `…/test_worktree_ops.rs::worktree_list__a_lock_and_an_operation_that_end_are_seen_to_end`,
  `…/test_worktree_ops.rs::worktree_list__what_another_worktree_does_is_seen_at_each_step`,
  `…/test_worktree_ops.rs::worktree_list__what_it_holds_and_why_it_is_locked_are_followed`.

Acceptance:

- [ ] A repository with one linked worktree lists two rows: the main one with a house, the linked one with a tree.
- [ ] A click on the linked worktree's row selects its commit in the graph and opens nothing.
- [ ] A linked worktree whose folder was deleted shows `missing` and its menu offers only **Prune Worktrees** and the
      folder's actions.
- [ ] With an unreadable `.git/worktrees/<name>/locked`, the section says *Can't read the worktrees* and its
      tooltip gives git's words.
- [ ] The main worktree and the one open have no **Remove** entry in their menu.
- [ ] A linked worktree in a folder named ` both ends ` is listed with that folder, the spaces kept, with Git 2.56 and
      with Git 2.35.

### `worktree.add` — Add a worktree

Checks a branch, a remote branch, a tag or a commit out in a new folder, as a linked worktree, optionally on a new
branch, with the files git leaves out brought over and the submodules cloned.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::worktree_add(root, path, reference, new_branch: Option<&str>) -> AppResult<()>`,
  then `ops::worktree_bring_files(main_root, path, copy_files, link_folders) -> Result<String, String>` and, when
  ticked, `ops::worktree_update_submodules(path) -> AppResult<bool>`; the folder from
  `ops::default_worktree_path(main_root, template, name)`.
- **Implemented in**: `CtrlGitApp::open_add_worktree` (`crates/ctrlgit-ui/src/app.rs:4858`), the dialog
  `crates/ctrlgit-ui/src/modals/add_worktree.rs`, its job in `PromptModal::AddWorktree`
  (`crates/ctrlgit-ui/src/app/prompt_modal.rs`).
- **Entry points**: the **+** of the WORKTREES section (*Add worktree...*); **Create Worktree...** in the menu of a local
  or remote branch; the command palette.
- **Commands**: `PaletteCommand::AddWorktree`
- **Offered when**: the repository has a commit (palette: *The repository has no commit yet*).
- **Asks**: *Add Worktree*: **Check out** (with **Pick…**: *Local branches*, *Remote branches*, *Tags*), **New branch**
  (a remote branch proposes a local branch of its name, which tracks it), **Folder** (empty: from
  `ctrlgit.worktrees.folder`, following the branch) with **Browse…**, **Initialize and update submodules (recursive)**
  (ticked when the repository has submodules), what is brought *From the main worktree, also …*; **Cancel (Esc)** /
  **Create Worktree**.
- **Reads**: the branches and worktrees the refresh already read (which branch is checked out or held where; a branch
  only a rebase's `update-refs` holds is not refused: git checks it out).
- **Plan**: `git worktree add [-b <new branch>] <folder> <reference>`; the paths of `ctrlgit.worktrees.copyFiles`
  copied and those of `ctrlgit.worktrees.linkFolders` linked from the main worktree; then, when ticked, `git submodule
  update --init --recursive` in the new worktree.
- **Thread**: background (the repository's job queue).
- **Danger**: None.
- **Undo**: not by Undo; `worktree.remove` takes it away.
- **After**: *Created worktree at '<folder>'*, *Created worktree at '<folder>' with its submodules*, followed by *;
  copied …* or *; linked …*; the new worktree is listed but not opened.
- **Refuses**: in the dialog, with **Create Worktree** off: *Choose the branch, tag or commit to check out*; *A branch
  named '<b>' already exists: choose it as the reference, or another name*; one taken in another case, as `branch.create`; *'<reference>' is already checked out in
  '<folder>': name a new branch to create from it*; *'<reference>' is being rebased in '<folder>': name a new branch to
  create from it* (or bisected); *The tag <t> is on no commit: it names a folder of files* (or *a file*). From the job: *Could not create the worktree: <error>*; *Created the worktree at
  '<folder>', but could not bring <entry>: <error>*; *Submodules failed in the new worktree at '<folder>': <error>*.
- **Settings**: `ctrlgit.worktrees.folder` (default `${repo}.worktrees`, next to the repository),
  `ctrlgit.worktrees.copyFiles`, `ctrlgit.worktrees.linkFolders`.
- **Uses**: `worktree.branch-held`, `submodule.update`.
- **Tested by**: `crates/ctrlgit-core/tests/test_worktree_ops.rs::a_worktree_checks_out_a_branch_a_new_branch_or_a_detached_tag`,
  `test_worktree_ops.rs::a_new_branch_from_a_remote_branch_tracks_it`,
  `test_worktree_ops.rs::a_new_worktree_gets_the_files_and_folders_named_in_settings`,
  `crates/ctrlgit-core/tests/worktree_submodules.rs::the_submodules_of_a_new_worktree_are_cloned`,
  `crates/ctrlgit-ui/src/modals/add_worktree.rs::a_branch_checked_out_elsewhere_or_a_taken_name_is_said_before_git_refuses`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_a_worktree_is_added_next_to_the_repository_from_a_branch`,
  `crates/ctrlgit-core/tests/branch_ops.rs::worktree_add__a_tag_or_a_new_branch_beside_a_name_of_the_other_kind_starts_where_meant`,
  `crates/ctrlgit-ui/src/modals/add_worktree.rs::worktree_add__a_tag_beside_a_local_branch_of_its_name_is_named_in_full`,
  `crates/ctrlgit-ui/src/modals/add_worktree.rs::worktree_add__a_new_branch_of_another_case_is_refused_where_the_disk_ignores_it`,
  `crates/ctrlgit-ui/src/modals/add_worktree.rs::worktree_add__a_tag_on_no_commit_is_refused_with_the_reason`.

Acceptance:

- [ ] *Git: Add Worktree…* opens *Add Worktree*; choosing branch `feature` with the folder empty fills a folder in
      `<repo>.worktrees` named after the branch.
- [ ] **Create Worktree** runs `git worktree add <folder> feature` and the status bar says *Created worktree at
      '<folder>'*.
- [ ] Choosing the branch checked out here shows *'main' is already checked out in '<folder>': name a new branch to
      create from it* and **Create Worktree** stays off.
- [ ] Picking remote branch `origin/topic` fills **New branch** with `topic`, and the new branch tracks `origin/topic`.
- [ ] With `.env` in `ctrlgit.worktrees.copyFiles`, the new worktree has a copy of `.env`.
- [ ] A folder name with `:` or `?` gets `-` in their place.
- [ ] A tag `b` beside a branch `b` checks out the tag (detached); a new branch from branch `b` beside a tag `b`
      starts at the branch.

### `worktree.open` — Open a worktree

Opens another worktree of the repository in CtrlGit, in this tab, in a new tab, or in a tab behind.

- **Kind**: Operation
- **Function**: `CtrlGitApp::open_repository_here`, the next repository to open (`SidebarAction::OpenWorktree`), and
  `CtrlGitApp::open_repository_in_background`, as `repo.open`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs` (`SidebarAction::OpenWorktree`, `OpenWorktreeHere`,
  `OpenWorktreeInBackground`).
- **Entry points**: a worktree row's double click or `Enter` (new tab); its menu **Open This Worktree**, **Open
  Worktree in New Tab**, **Open in Background Tab**.
- **Offered when**: the worktree is not the one open and its folder exists.
- **Plan**: none (as `repo.open`).
- **Thread**: as `repo.open`.
- **Danger**: None.
- **Undo**: not needed.
- **Uses**: `repo.open`, `repo.trust`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_a_nested_worktree_with_settings_of_its_own_asks_before_it_opens`.
- **Differs**: no `PaletteCommand` opens a worktree, though the palette has a second step for the worktree list
  (`open_worktree_pick`, used only by *Remove Worktree…*; `crates/ctrlgit-ui/src/app/submodules.rs:629`): the
  `feature-completeness` skill wants one.

Acceptance:

- [ ] A double click on a linked worktree's row opens it in a new tab.
- [ ] **Open This Worktree** replaces the repository of the current tab.
- [ ] **Open in Background Tab** adds a tab and keeps the current one in front.
- [ ] The row of the worktree open has no open entry in its menu.

### `worktree.remove` — Remove a worktree

Deletes a linked worktree's folder and forgets it, optionally with its branch and the branch's upstream on the remote.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::remove_worktree_and_branch(root, path, force, branch: Option<&str>, upstream:
  Option<(&str, &str)>) -> AppResult<String>`
- **Implemented in**: `CtrlGitApp::open_remove_worktree`, `CtrlGitApp::open_worktree_pick`, `render_remove_worktree`
  (`crates/ctrlgit-ui/src/app/submodules.rs`).
- **Entry points**: a worktree row's menu **Remove This Worktree…**, **Remove Worktree and Delete '<branch>'…**,
  **Remove Worktree and Delete '<branch>' (Local & Remote)…** (only when the branch has an upstream); the command
  palette (asks which worktree).
- **Commands**: `PaletteCommand::RemoveWorktree`
- **Offered when**: a linked worktree exists that is not the one open and whose folder is there (palette: *Can't read
  the worktree list: see the WORKTREES section of the sidebar*, *No linked worktree other than the one open*).
- **Asks**: *Remove Worktree*: *Remove the worktree at <folder>? Its folder is deleted.*; when locked, *It is locked:
  git refuses to remove it until it is unlocked (its menu, Unlock This Worktree).*; when files set aside for a rebase
  there wait, where; **Remove it even with uncommitted or untracked files (--force): they are lost**, **Also delete
  branch '<b>' (only if merged, as git branch -d)**, **Also delete '<upstream>' on the remote, for everyone who fetches
  it**; **Cancel** / **Remove Worktree** (**Remove Worktree and Branch**, **Remove Worktree and Branches**).
- **Reads**: whether files set aside for a rebase wait in that worktree (once, when the dialog opens); before the
  remote deletion, whether the branch's commits or the remote branch's are on another branch or tag.
- **Plan**: `git worktree remove [--force] <folder>`; then `git branch -d <branch>`; then `git push
  --force-with-lease=refs/heads/<remote branch>:<last fetched tip> <remote> :refs/heads/<remote branch>`.
- **Thread**: background (the repository's job queue).
- **Danger**: Destructive, because the folder is deleted, with its uncommitted and untracked files when *--force* is
  ticked, and the remote branch goes for everyone: the dialog says so and asks.
- **Undo**: not by Undo; the branch goes only when merged (`git branch -d`), and the remote branch only when its
  commits are on another branch. The clones of the worktree's submodules go with it, and their commits and stashes
  sent nowhere are looked for first (**Refuses**).
- **After**: *Removed worktree '<folder>'*, *Removed worktree '<folder>' and deleted branch '<b>'*, *Removed worktree
  '<folder>' and deleted branch '<b>' and '<remote>/<b>'*.
- **Refuses**: with *--force*, or with the folder gone, a submodule checked out in the worktree with commits made
  there on none of its remotes, or with stashes: *Nothing was removed: submodule '<name>' has 2 commits on none of its
  remotes (<hash>, …) and 1 stash, in <folder>. The worktree's clones of its submodules would be deleted with it, and
  those with them. Push them from there (or delete the branches and stashes you don't need). Then remove the worktree
  again.*, with the folder gone the clone's own folder and the command to push from there (`worktree.prune`); a clone
  that can't be read: refused too, naming it. A commit made on no branch that the submodule has since left (another
  one checked out there) is only in its reflog, and is not found. Commits fetched, on a remote's branch, or on a
  branch of the main worktree's clone of the submodule never refuse it; those of a branch squashed into the main one
  on the server and deleted there do, as no ref has them; without *--force* git itself refuses a worktree with
  submodules. *The main worktree can't be removed*; *This worktree is the one open: open another one to remove it*;
  git's refusal of a worktree with changes without *--force*, or of a locked one, as *Could not remove worktree
  '<folder>': <error>*; *Could not delete branch '<b>' (worktree '<folder>' was removed): <error>*; *Could not delete
  '<remote>/<b>' on the remote: its commits are on no other branch, and deleting it would lose them (worktree
  '<folder>' and branch '<b>' were removed)*; a lease refused: *… it changed on the server since it was last fetched
  here (commits pushed since it was last fetched, or the branch deleted there): fetch, and look at it first*.
- **Uses**: `branch.delete`, `worktree.lock`.
- **Tested by**: `crates/ctrlgit-core/tests/worktree_submodules.rs::worktree_remove__commits_of_its_submodules_never_sent_refuse_it_and_are_named`,
  `worktree_submodules.rs::worktree_remove__what_came_from_the_remote_of_a_submodule_does_not_refuse_it`,
  `worktree_submodules.rs::worktree_remove__what_the_main_worktrees_submodule_has_does_not_refuse_it`,
  `worktree_submodules.rs::worktree_remove__a_commit_the_reflog_forgot_refuses_it`,
  `worktree_submodules.rs::worktree_remove__a_worktree_whose_folder_is_gone_keeps_the_commits_of_its_submodules`,
  `crates/ctrlgit-core/tests/submodule_management.rs::a_worktree_goes_with_its_branch_and_its_remote_branch_only_when_merged`,
  `submodule_management.rs::a_remote_branch_with_commits_of_its_own_is_never_deleted_with_the_worktree`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_force_removing_a_worktree_asks_first`,
  `branches.rs::e2e_removing_a_worktree_with_changes_needs_force_and_a_lock_stops_it`,
  `branches.rs::e2e_removing_a_worktree_says_first_that_files_set_aside_there_wait`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_a_worktree_is_removed_with_its_branch_from_its_menu_button`,
  `crates/ctrlgit-core/tests/fsmonitor_missed_change.rs::a_worktree_with_a_change_the_monitor_missed_is_not_removed`.

Acceptance:

- [ ] A worktree whose submodule has a commit on no remote is not removed with *--force*: the commit is named and the
      clone is there; pushed, the worktree goes.
- [ ] **Remove This Worktree…** asks *Remove the worktree at <folder>? Its folder is deleted.* and **Cancel** changes
      nothing.
- [ ] A worktree with a changed file is not removed without *--force*; with it ticked, `git worktree remove --force
      <folder>` runs.
- [ ] A locked worktree is refused by git and stays listed.
- [ ] **Remove Worktree and Delete 'topic'…** with `topic` merged nowhere removes the worktree and keeps `topic`, and
      the status bar says why.
- [ ] A remote branch with commits on no other branch is never deleted, and the status bar says *Could not delete
      'origin/topic' on the remote: its commits are on no other branch*.
- [ ] *Git: Remove Worktree…* lists neither the main worktree nor the one open.

### `worktree.lock` — Lock or unlock a worktree

Marks a linked worktree as locked, with an optional reason, so that `git worktree prune` and `git worktree remove`
leave it, as on a removable drive; or unlocks it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::worktree_lock(root, path, reason: Option<&str>) -> AppResult<()>`,
  `ctrlgit_core::ops::worktree_unlock(root, path) -> AppResult<()>`
- **Implemented in**: `PromptModal::LockWorktree` (`crates/ctrlgit-ui/src/app/prompt_modal.rs`),
  `SidebarAction::UnlockWorktree` (`crates/ctrlgit-ui/src/app/actions.rs:485`).
- **Entry points**: a linked worktree row's menu **Lock This Worktree…** / **Unlock This Worktree**.
- **Offered when**: the worktree is linked and its folder is there.
- **Asks**: lock only: *Lock Worktree*, *Lock worktree '<folder>'*, **Reason (optional):**; **Cancel** / **Lock
  Worktree**.
- **Plan**: `git worktree lock [--reason <reason>] <folder>`; `git worktree unlock <folder>`.
- **Thread**: background (the repository's job queue).
- **Danger**: None.
- **Undo**: not by Undo; each is the other's reverse.
- **After**: *Locked worktree '<folder>'*, *Unlocked worktree '<folder>'*; the row gets or loses `locked`.
- **Refuses**: *Error: <error>*, *Error unlocking worktree: <error>*.
- **Uses**: `worktree.list`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_removing_a_worktree_with_changes_needs_force_and_a_lock_stops_it`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::rebase_abort_continue_and_worktree_lifecycle_are_end_to_end`.
- **Differs**: no `PaletteCommand` locks or unlocks a worktree (`crates/ctrlgit-ui/src/modals/command_palette.rs:340-342`
  has only Add, Remove and Prune): the `feature-completeness` skill wants one.

Acceptance:

- [ ] **Lock This Worktree…** with reason `usb` runs `git worktree lock --reason usb <folder>` and the row shows
      `locked`.
- [ ] An empty reason runs `git worktree lock <folder>`.
- [ ] **Unlock This Worktree** runs `git worktree unlock <folder>` and says *Unlocked worktree '<folder>'*.
- [ ] The main worktree's menu has neither entry.

### `worktree.prune` — Prune worktrees

Forgets the linked worktrees whose folder was deleted outside git.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::worktree_prune(root) -> AppResult<()>`
- **Implemented in**: the palette arm (`crates/ctrlgit-ui/src/app/actions.rs:1776`) and `SidebarAction::PruneWorktrees`
  (`actions.rs:468`).
- **Entry points**: the command palette; **Prune Worktrees** in the right-click menu of the **WORKTREES** section's
  header, greyed with *No worktree has lost its folder: there is nothing to prune* when none has (it acts on every
  worktree, so it is on the header: interface review 0.33, B6); and still in the menu of a worktree whose folder is
  gone.
- **Commands**: `PaletteCommand::PruneWorktrees`
- **Offered when**: a repository is open (no other rule).
- **Plan**: `git worktree prune`.
- **Thread**: background (the repository's job queue).
- **Danger**: None: only git's records of worktrees whose folder is gone go; a locked one is kept. The clones of their
  submodules are in those records: a worktree with commits or stashes sent nowhere is kept, and named; the others are
  pruned (it is locked, as `git worktree lock` does, while git prunes).
- **Undo**: not by Undo.
- **After**: from the palette *Pruned stale worktrees*; from the menu *Pruned the worktrees whose folder is gone*.
- **Refuses**: a worktree whose submodules have commits or stashes sent nowhere, or can't be read, as
  `worktree.remove`: *Nothing was pruned: the worktree <folder> is kept: submodule '<name>' has 1 commit on none of its
  remotes (…), in <the clone>. … The submodule's folder is gone: send them with a terminal opened in that of
  '<name>', as in "git --git-dir=. --work-tree=. push origin <id>:refs/heads/<a new name>". If you don't need them, "git
  worktree remove --force <the worktree>" in a terminal of this repository deletes them. Then prune again.*, or, when others were pruned, *Pruned the other worktrees whose folder
  is gone, but the worktree <folder> is kept: …*. Files set aside for a rebase in one of them refuse the whole prune.
  *Error pruning worktrees: <error>* (palette), *Prune failed: <error>* (menu).
- **Uses**: `worktree.list`.
- **Tested by**: `crates/ctrlgit-core/tests/worktree_submodules.rs::worktree_prune__commits_of_submodules_never_sent_refuse_it_and_are_named`,
  `worktree_submodules.rs::worktree_prune__a_submodule_that_cannot_be_read_refuses_it`,
  `worktree_submodules.rs::worktree_prune__a_worktree_with_commits_to_send_does_not_keep_the_others`,
  `worktree_submodules.rs::worktree_prune__an_older_stash_refuses_it_once_the_newest_is_sent`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_the_palette_prunes_a_worktree_whose_folder_was_deleted`.
- **Differs**: the palette and the menu run two copies of the job, with different messages (*Pruned stale worktrees*
  against *Pruned the worktrees whose folder is gone*), where the guide promises that every command runs what its
  button runs (`crates/ctrlgit-ui/src/app/actions.rs:468-474`, `actions.rs:1776-1781`).

Acceptance:

- [ ] After the folder of a linked worktree is deleted, *Git: Prune Worktrees* runs `git worktree prune` and the row
      leaves the list.
- [ ] A locked worktree whose folder is gone stays listed after the prune.
- [ ] With nothing to prune, the command runs and changes nothing.
- [ ] Two worktrees whose folder is gone, one with a submodule commit on no remote: the other goes, the first stays
      listed and unlocked, and the message has the command that sends the commit.
- [ ] Right-clicking the **WORKTREES** header offers *Prune Worktrees*, greyed while every worktree has its folder.

### `worktree.graph-badge` — Worktree badge on a commit

Marks in the graph the commit each other worktree has checked out (the main one too, seen from a linked one).

- **Kind**: View
- **Function**: the ref labels of `crates/ctrlgit-ui/src/graph/canvas.rs` (`RefLabel::Worktree`).
- **Implemented in**: `crates/ctrlgit-ui/src/graph/canvas.rs`.
- **Entry points**: the commit's row in the graph.
- **Reads**: the worktree list the refresh read; nothing per frame.
- **Thread**: window (drawing only).
- **After**: a badge `wt: <branch>` in the info colour; its click selects the commit.
- **When a worktree moves** with no branch moving (a detached one, a rebase over there), or one comes or goes: the periodic
  refresh looks at the Git directory of each (its `HEAD`, its `gitdir`, and the names of a lock and of an operation in
  progress: one listing and two `stat` a worktree, the list of tables with a reftable, and up to six more `stat` for one locked or in a rebase) and reads their list alone, never the history.
- **Uses**: `graph.show`, `graph.select-commit`, `worktree.list`.
- **Tested by**: `crates/ctrlgit-core/tests/test_worktree_ops.rs::worktree_graph_badge__a_worktree_that_moves_is_seen_without_reading_the_history`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph_shown.rs` (the names in the graph after random moves).

Acceptance:

- [ ] A commit checked out in a linked worktree on branch `topic` shows `wt: topic` in its row.
- [ ] A click on the badge selects that commit.
- [ ] The commit of the worktree open in the window has no `wt:` badge.
- [ ] A detached worktree that goes to another commit in a terminal takes its badge along at the next refresh, which walks no commit.

### `worktree.branch-held` — A branch held by another worktree

Which branch actions are left out, or refused before git runs, for a branch another worktree has checked out or is
rebasing or bisecting.

- **Kind**: Derivation
- **Function**: `crate::branch_menu::checked_out_elsewhere(repo, branch)` (`crates/ctrlgit-ui/src/branch_menu.rs:1190`),
  from the worktree list and each worktree's `held_branches` (`HeldBranch`, `crates/ctrlgit-core/src/types.rs:237`),
  read by `ctrlgit_core::git::gitdir::held_branches_in` (`crates/ctrlgit-core/src/git/gitdir.rs:346`).
- **Implemented in**: `crates/ctrlgit-ui/src/branch_menu.rs`, `crates/ctrlgit-ui/src/modals/add_worktree.rs`, the
  branch cleanup.
- **Rules**:
  - a branch is held when a worktree other than the one open has it checked out, or has a rebase or a bisect in
    progress on it, or a rebase there moves it at its end (`rebase-merge/update-refs`, written by `--update-refs`);
    git's `worktree list` says none of the last three: they are read from each worktree's git folder, a set per
    worktree, also for a worktree whose folder is gone (prunable);
  - a branch a rebase moves at its end (*being moved by a rebase*) is refused by git to `branch -f`, a fetch into it and
    `branch -D`, not to a checkout, a rename or a rebase: only the fast-forward is left out of the drop menu (*… :
    finish the rebase there to fast-forward it.*); the cleanup keeps it; a drop of commits here and its Undo leave it
    where it is (`update-ref`, which git does not refuse); the interactive todo writes no `update-ref` for it;
  - the worktree's row in the sidebar names the branch its rebase or bisect holds (*topic (being rebased)*) instead of
    *detached at*, and its tooltip the branches its rebase moves;
  - the drop menu of a branch dragged onto another leaves out the actions that would move a held branch (merge into
    it, rebase it, fast-forward it) and says why in a plain row: *'<branch>' is checked out in the worktree at
    '<folder>': <said> there.*, for instance *… : merge into it or rebase it there.*; the interactive rebase refuses
    a held branch the same way (*… : rebase it there.*);
  - *Add Worktree* refuses a held branch as the reference without a new branch name;
  - the branch cleanup keeps it: *Kept, checked out in another worktree: …*.
- **Uses**: `merge.into-current`, `rebase.onto`, `rebase.interactive`, `branch.fast-forward`, `worktree.add`.
- **Tested by**: `crates/ctrlgit-ui/src/branch_menu.rs::a_branch_checked_out_in_another_worktree_is_not_offered_to_rebase_and_the_menu_says_why`,
  `branch_menu.rs::a_branch_being_rebased_or_bisected_in_another_worktree_is_left_out_as_checked_out_there`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_the_drop_menu_says_a_branch_is_in_another_worktree_in_plain_rows`,
  `crates/ctrlgit-ui/src/modals/add_worktree.rs::a_branch_checked_out_elsewhere_or_a_taken_name_is_said_before_git_refuses`,
  `crates/ctrlgit-ui/src/branch_menu.rs::worktree_branch_held__a_branch_a_rebase_moves_elsewhere_is_only_not_fast_forwarded`,
  `crates/ctrlgit-ui/src/sidebar/mod.rs::worktree_branch_held__the_worktree_row_names_the_branch_it_holds`,
  `crates/ctrlgit-core/tests/test_repo.rs::worktree_branch_held__a_rebase_with_update_refs_and_a_prunable_worktree_hold_their_branches`,
  `crates/ctrlgit-core/tests/test_repo.rs::worktree_branch_held__a_prunable_worktree_with_relative_paths_holds_its_branch`.

Acceptance:

- [ ] Dropping a branch onto `other`, checked out in another worktree, shows *'other' is checked out in the worktree
      at '<folder>': merge into it or rebase it there.* and no entry that moves `other`.
- [ ] A branch being rebased in another worktree is left out as checked out there.
- [ ] *Add Worktree* with that branch as the reference and no new branch keeps **Create Worktree** off.
- [ ] The branch cleanup keeps a held branch and says *Kept, checked out in another worktree:*.
- [ ] With `git rebase -i --update-refs` stopped in another worktree on `top`, stacked `low` is listed as held *being
      moved by a rebase*: no *Fast-Forward* of it in the drop menu, kept by the cleanup, and still offered to rebase.
- [ ] That worktree's row reads *top (being rebased)*; a worktree whose folder is gone, bisecting `b`, still holds
      `b`.
