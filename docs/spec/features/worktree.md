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
  Option<(&str, &str)>, shown: Option<&WorktreeLoss>) -> AppResult<String>`; what goes, for its question:
  `ctrlgit_core::ops::worktree_loss(root, path) -> WorktreeLoss`
- **Implemented in**: `CtrlGitApp::open_remove_worktree`, `CtrlGitApp::open_worktree_pick`, `render_remove_worktree`
  (`crates/ctrlgit-ui/src/app/worktree_dialogs.rs`); `crates/ctrlgit-core/src/ops/worktree.rs`,
  `crates/ctrlgit-core/src/ops/worktree_loss.rs`.
- **Entry points**: a worktree row's menu **Remove This Worktree…**, **Remove Worktree and Delete '<branch>'…**,
  **Remove Worktree and Delete '<branch>' (Local & Remote)…** (only when the branch has an upstream of its own name:
  one made from `origin/develop` follows everyone's branch); the command palette (asks which worktree).
- **Commands**: `PaletteCommand::RemoveWorktree`
- **Offered when**: a linked worktree exists that is not the one open and whose folder is there (palette: *Can't read
  the worktree list: see the WORKTREES section of the sidebar*, *No linked worktree other than the one open*).
- **Asks**: *Remove Worktree*: *Remove the worktree at <folder>? Its folder is deleted.*; when locked, *It is locked:
  git refuses to remove it until it is unlocked (its menu, Unlock This Worktree).*; when files set aside for a rebase
  there wait, where. Then what goes with it, once read (*Reading what goes with it…*), and nothing more when nothing
  does: the operation stopped in it (a bisect too), with the commits made at a rebase's stops; *The uncommitted changes
  it set aside go too, 2 file(s). To keep them in the stashes: git stash store <hash>* (`--autostash`), with the files;
  *2 commits are on no branch:*, their subjects, *To keep them, in a terminal of this repository:* and a `git branch
  kept-<hash> <hash>` for each line of work, so that all of them stay; *Submodule '<name>' has 2 commits on none of its
  remotes (<hash>, …) and 1 stash, in <folder>. To keep them, in a terminal there:* and the `git push <remote>
  <hash>:refs/heads/kept-<hash> …` that sends each branch's commits, each stash and what an operation set aside (a
  second command past fifty); the worktrees linked to its clone, which would lose their repository; *3 more commits are
  only in its reflog, which goes too: an earlier version, one undone or left out there, or somebody else's that was looked at.*, no
  reason to stop, and only where no branch's reflog has them; *What no commit holds is deleted with its folder,
  and nothing goes to the Trash:* the changed, untracked and ignored files, those marked *Assume Unchanged* or *Skip
  Worktree* with changes, what the folder of a submodule not checked out holds (of a gitlink `.gitmodules` does not
  declare too), the untracked folders that can't be looked into, and the Git repositories in it, the first six by name (a folder
  named goes whole, with what is put in it since); what could not be
  read, and why. **Force (--force): delete uncommitted and untracked files and submodules too**, **Also delete branch
  '<b>' (only if merged, as git branch -d)**, **Also delete '<upstream>' on the remote, for everyone who fetches it**
  (never ticked when it has another name than the branch); **Cancel** / **Remove Worktree** (**Remove Worktree and
  Branch**, **Remove Worktree and Branches**). *Force* and the button are off until what goes is read, and the button
  stays off without *Force* where git asks for it or something could not be read.
- **Reads**: whether files set aside for a rebase wait in that worktree (once, when the dialog opens); on a thread,
  stopped with the dialog, and again by the job: the worktree's status, its ignored and marked files, the folders of
  the ignored ones for repositories (the first 100 000 entries: past them the dialog says there may be more), the
  reflog of its `HEAD`, one `git log` for the commits of it no reference has (a few more after a rebase of no branch),
  and one or two git commands for each submodule checked out there; before the remote deletion, whether the branch's commits or the remote branch's are on another
  branch or tag. A commit is work left on no branch when `HEAD` is on it, a stopped rebase began from it, or the last
  move off it was a checkout (`git checkout --orphan` too), a rebase of another branch or commit, aborted or not, or one
  the reflog does not explain: not one its author then amended or reset away, nor one a branch's own reflog has, nor one
  a rebase made again (told by author and date), melded in such a one, or found where it put them. Where nothing
  tells it from work one replaced is warned of too, in a rebase of no branch: dropped on purpose, made again by hand with
  `git commit` at a conflict, melded by a fixup that stopped on one. One case the reflog hides is only counted: work made
  after `git switch --detach <branch>`, once that branch is rebased from there with a fixup of its own, and deleted. Somebody else's commits
  (by their committer) count only under one of the user's.
- **Plan**: `git -c status.showUntrackedFiles=normal -c core.untrackedCache=false worktree remove [--force] <folder>`
  (neither a setting nor git's cache hides an untracked file from its look); then `git branch -d <branch>`; then `git
  push --force-with-lease=refs/heads/<remote branch>:<last fetched tip> <remote> :refs/heads/<remote branch>`.
- **Thread**: background (the repository's job queue).
- **Danger**: Destructive, because the folder is deleted, with its ignored files, and with its uncommitted and
  untracked ones when *Force* is ticked; the clones of its submodules go with it, and the name of the commits made on
  no branch; and the remote branch goes for everyone: the dialog names them and asks. What the job finds that the
  dialog did not show stops it.
- **Undo**: not by Undo; the branch goes only when merged (`git branch -d`), and the remote branch only when its
  commits are on another branch. Commits that were on no branch are in `reflog.lost-commits` until git cleans up; those
  of the submodules' clones are gone.
- **After**: *Removed worktree '<folder>'*, *Removed worktree '<folder>' and deleted branch '<b>'*, *Removed worktree
  '<folder>' and deleted branch '<b>' and '<remote>/<b>'*. When git deleted the files but for some: *Removed the
  worktree at '<folder>', but its folder still holds '<file>', …: another program may have a file there open, or be in
  that folder. Close it, then delete the folder by hand. (<git's error>) Branch '<b>' was not deleted.*: git has
  forgotten the worktree by then.
- **Refuses**: something there that the dialog did not name: *Could not remove the worktree. Nothing was removed: it
  has changed since the question, which did not name '<file>', commit <hash> <subject>, …. Look at what goes, then
  remove again. (<folder>)*; without *Force* where git asks for it: *Nothing was removed: git refuses to remove a
  worktree with uncommitted or untracked files, or with submodules, without --force. Remove it again and tick Force.*;
  called with nothing shown, a submodule with commits on none of its remotes or with stashes. Of a submodule, one with
  its `.git` in its folder too, count the commits made there, those a checkout, an update or a rebase left on no branch
  too, the changes a stopped rebase set aside, not one rewritten by an amend (and not told), nor one fetched, on a remote's branch, or on a
  branch of the main worktree's clone; those of a branch squashed into the main one on the server and deleted there do,
  and go once seen. *The main worktree can't be removed*; *This worktree is the one open: open another one to remove
  it*; git's refusal of a locked one, as *Could not remove worktree '<folder>': <error>*; *Could not delete branch
  '<b>' (worktree '<folder>' was removed): <error>*; *Could not delete '<remote>/<b>' on the remote: its commits are on
  no other branch, and deleting it would lose them (worktree '<folder>' and branch '<b>' were removed)*; a lease
  refused: *… it changed on the server since it was last fetched here (commits pushed since it was last fetched, or the
  branch deleted there): fetch, and look at it first*.
- **Uses**: `branch.delete`, `worktree.lock`.
- **Tested by**: `crates/ctrlgit-core/tests/worktree_loss.rs::worktree_remove__asks_nothing_more_when_nothing_goes`,
  `worktree_loss.rs::worktree_remove__names_the_commits_on_no_branch`,
  `worktree_loss.rs::worktree_remove__names_the_rebase_in_progress_and_what_was_made_at_its_stop`,
  `worktree_loss.rs::worktree_remove__names_ignored_and_marked_files_and_the_repositories_in_them`,
  `worktree_loss.rs::worktree_remove__a_setting_that_hides_new_files_never_deletes_one_without_force`,
  `worktree_loss.rs::worktree_remove__a_stale_untracked_cache_never_deletes_a_file_without_force`,
  `worktree_loss.rs::worktree_remove__says_it_is_gone_when_a_file_could_not_be_deleted`,
  `worktree_loss.rs::worktree_remove__what_could_not_be_read_is_never_nothing`,
  `worktree_loss.rs::worktree_remove__names_the_changes_a_stopped_rebase_or_merge_set_aside`,
  `worktree_loss.rs::worktree_remove__says_nothing_of_a_version_its_branch_replaced`,
  `worktree_loss.rs::worktree_remove__names_the_commits_on_no_branch_of_a_reftable_repository`,
  `worktree_loss.rs::worktree_remove__names_what_a_stopped_rebase_of_no_branch_began_from`,
  `worktree_loss.rs::worktree_remove__names_the_commits_a_rebase_of_a_branch_left`,
  `worktree_loss.rs::worktree_remove__names_the_commits_an_orphan_branch_left`,
  `worktree_loss.rs::worktree_remove__its_commands_keep_every_commit_it_names`,
  `worktree_loss.rs::worktree_remove__counts_apart_what_only_its_reflog_has`,
  `worktree_loss.rs::worktree_remove__commits_of_others_looked_at_are_no_work_lost`,
  `worktree_loss.rs::worktree_remove__names_the_files_in_a_gitlink_not_declared`,
  `worktree_loss.rs::worktree_remove__an_untracked_folder_that_cannot_be_read_is_named`,
  `worktree_loss.rs::worktree_remove__folders_no_longer_looked_at_whole_are_asked_about_again`,
  `crates/ctrlgit-core/tests/worktree_loss_generated.rs::worktree_remove__names_all_that_git_finds_unreachable_after_it`,
  `crates/ctrlgit-core/tests/worktree_loss_stories.rs::worktree_remove__warns_of_work_however_it_was_left`,
  `worktree_loss_stories.rs::worktree_remove__says_nothing_of_what_was_replaced_or_only_looked_at`,
  `worktree_loss_stories.rs::worktree_remove__a_rebase_sent_from_a_submodule_does_not_refuse_it`,
  `worktree_loss_stories.rs::worktree_remove__a_commit_of_a_submodule_is_known_whatever_its_subject`,
  `worktree_loss_stories.rs::worktree_remove__what_a_stop_holds_since_the_question_is_asked_about_again`,
  `worktree_submodules.rs::worktree_remove__names_what_a_rebase_stopped_in_a_submodule_began_from`,
  `worktree_submodules.rs::worktree_remove__its_commands_send_everything_a_submodule_has`,
  `worktree_submodules.rs::worktree_remove__a_commit_the_main_clone_has_on_no_branch_is_named`,
  `worktree_submodules.rs::worktree_remove__names_the_work_of_a_submodule_with_its_git_folder_inside`,
  `crates/ctrlgit-ui/src/app/e2e_tests/names_left.rs::worktree_remove__e2e_names_what_goes_with_it`,
  `names_left.rs::worktree_remove__e2e_says_nothing_more_when_nothing_goes`,
  `names_left.rs::worktree_remove__e2e_force_is_off_until_what_goes_is_read`,
  `names_left.rs::worktree_remove__e2e_never_ticks_a_remote_branch_of_another_name`,
  `crates/ctrlgit-core/tests/worktree_submodules.rs::worktree_remove__names_the_unpushed_commits_of_its_submodules`,
  `worktree_submodules.rs::worktree_remove__a_commit_a_submodule_left_on_no_branch_is_named`,
  `crates/ctrlgit-core/tests/worktree_submodules.rs::worktree_remove__commits_of_its_submodules_never_sent_refuse_it_and_are_named`,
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

- [ ] A worktree whose submodule has a commit on no remote: the dialog names it, and with *Force* the worktree goes;
      a commit made there since the dialog read it stops the removal.
- [ ] A worktree with everything on its branch: the dialog says nothing beyond the folder, and *Force* is not needed.
- [ ] A worktree at a tag with a commit made there and a `.env` git ignores: both are named before the click.
- [ ] Two lines of work on no branch: the dialog gives two `git branch` commands, and with both typed it names no
      commit any more.
- [ ] A rebase of a worktree on no branch, stopped at a conflict: the commits it began from are named.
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
- **Function**: `ctrlgit_core::ops::worktree_prune_asked(root, shown: &[ForgottenWorktree], prune: &[PathBuf]) ->
  AppResult<usize>`, by the Git directory of each; for its question `ctrlgit_core::ops::forgotten_worktrees(root) -> Vec<ForgottenWorktree>`
- **Implemented in**: `CtrlGitApp::open_prune_worktrees`, `render_prune_worktrees`
  (`crates/ctrlgit-ui/src/app/worktree_dialogs.rs`); `crates/ctrlgit-core/src/ops/worktree.rs`,
  `crates/ctrlgit-core/src/ops/worktree_loss.rs`.
- **Entry points**: the command palette; **Prune Worktrees…** in the right-click menu of the **WORKTREES** section's
  header, greyed with *No worktree has lost its folder: there is nothing to prune* when none has (it acts on every
  worktree, so it is on the header: interface review 0.33, B6); and still in the menu of a worktree whose folder is
  gone.
- **Commands**: `PaletteCommand::PruneWorktrees`
- **Offered when**: a repository is open (no other rule).
- **Asks**: *Prune Worktrees*: *Looking for the worktrees whose folder is gone…*, then *Forget the worktrees whose
  folder is gone? If a folder was only moved or renamed, or is on a disk not connected, its files stay, but it is no
  repository any more.*, *To keep one that was moved, in a terminal of this repository: git worktree repair <its new
  folder>*; each worktree with a box (ticked when nothing goes with it), *Branch '<b>' stays.* and what goes, as
  `worktree.remove` names it; **Cancel** / **Prune 2 Worktrees**. With none: *No worktree has lost its folder: there is
  nothing to prune.*
- **Reads**: when the dialog opens, on a thread, and again by the job: the Git directories of the worktrees whose
  folder is gone, as `worktree.remove` reads them, and `git diff --cached --name-only` of each.
- **Plan**: `git worktree prune --dry-run --verbose`, for what git would forget: also one of two records that name one
  folder, which `git worktree repair` makes of a worktree moved where a deleted one was. Each not ticked is locked, as
  `git worktree lock` does, and git asked again, until only those ticked are left; then `git worktree prune`.
- **Thread**: background (the repository's job queue).
- **Danger**: Destructive, because git's record of the worktree goes: its `HEAD` (the commits made there on no branch
  lose their name), its index (the versions staged), an operation stopped in it, and the clones of its submodules with
  their commits. A folder that was only moved, or is on a disk not connected, keeps its files and is no repository any
  more. The dialog names them, and ticks only the worktrees that lose nothing; a locked one is not listed.
- **Undo**: not by Undo.
- **After**: *Pruned 1 worktree whose folder is gone*, *Pruned 3 worktrees whose folder is gone*.
- **Refuses**: a worktree the question did not show, or something in one that it did not name: *Nothing was pruned: it
  has changed since the question, which did not name …*; files set aside for a rebase in one of those ticked (named in the list, where it is not ticked
  by itself); git's own refusal: *Prune failed: <error>*. Called with nothing shown, a worktree whose submodules have commits or stashes sent
  nowhere, or can't be read, is kept and named, with the command that sends them from their clone.
- **Uses**: `worktree.list`.
- **Tested by**: `crates/ctrlgit-core/tests/worktree_loss.rs::worktree_prune__asks_and_lists_what_it_forgets`,
  `crates/ctrlgit-ui/src/app/e2e_tests/names_left.rs::worktree_prune__e2e_asks_and_keeps_what_loses_something`,
  `crates/ctrlgit-core/tests/worktree_submodules.rs::worktree_prune__names_the_commits_of_submodules_and_forgets_them_once_seen`,
  `crates/ctrlgit-core/tests/worktree_submodules.rs::worktree_prune__commits_of_submodules_never_sent_refuse_it_and_are_named`,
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
- [ ] A worktree whose folder was renamed, with a commit made on no branch: it is listed with the commit, not ticked,
      and *Cancel* leaves it for `git worktree repair`.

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
