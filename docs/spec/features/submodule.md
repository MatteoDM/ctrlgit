# Submodules

Submodules and nested repositories: the SUBMODULES section of the sidebar and the status of each submodule, adding,
updating, syncing, editing, opening, discarding, deinitializing and deleting a submodule, going back to the parent
repository, pushing the submodule commits a push records, cloning with the submodules, and the folders of the working
tree that are repositories of their own but not submodules. The guide describes them in
[USER_GUIDE §9](../../USER_GUIDE.md#9-submodule-intelligence); the submodule rows of the list of changes are
`changes.show`.

### `submodule.status` — Submodule status in the sidebar

Each submodule of the repository, with whether it is at the commit this repository records, has work inside, is not
checked out, or is in the middle of something.

- **Kind**: View
- **Function**: `ctrlgit_core::git::parse::read_submodules_and_unlisted(root, working, look_inside, statuses)` (read
  by the refresh, `crates/ctrlgit-core/src/repo.rs`); drawn by the SUBMODULES section of
  `crates/ctrlgit-ui/src/sidebar/mod.rs` with `submodule_status_icon`, `submodule_badges` and `submodule_tooltip`.
- **Implemented in**: `crates/ctrlgit-ui/src/sidebar/mod.rs` (SUBMODULES section), `crates/ctrlgit-core/src/repo.rs`
  (`submodule_read_interval`, `submodule_looks`), `crates/ctrlgit-ui/src/app/refresh.rs` (`read_submodules_next_time`).
- **Entry points**: the sidebar's **Refs** tab, section **SUBMODULES** with its count and its **+** (*Add
  submodule...*, `submodule.add`); a row's `⋮` button or right click opens its menu: *Open*, *Update*, *Edit*, *Sync URL*,
  the paths (*Copy Relative Path* copies the path and says *Copied the relative path: <path>*, *Copy Full Path* the
  one on the disk, *Copied the full path: …*), then, red, *Deinitialize Submodule…*, *Discard Submodule Changes…* and
  *Delete This Submodule…*; a click, a double click or `Enter` on a row opens the submodule (`submodule.open`). Below
  the rows, **Sync all** and **Update all**.
- **Reads**: the gitlinks of the index (a `.gitmodules` section without a gitlink is no submodule), `.gitmodules`,
  each submodule's HEAD and branch; with *Show submodule status* on, each checked-out submodule's working tree in
  process, following `submodule.<name>.ignore` then `diff.ignoreSubmodules` (`dirty`, `all`: not read; `untracked`:
  tracked files only), nested submodules at any depth counted as their parent's work. The commits ahead and behind are
  counted in process; with git (`rev-parse --verify HEAD`, `rev-list --left-right --count`) for a submodule that is
  shallow, partial and lacking a commit, with grafts or replace refs, or in a format gitoxide does not read.
- **Thread**: background (the refresh), at most 8 submodules at a time. The working trees are read after every git
  action and `F5`, when the window
  comes back to the front, and otherwise every `ctrlgit.submodules.statusIntervalSeconds` (clamped to 5..3600); the
  tooltip is built only while hovered.
- **After**: before the name, a green check (at the recorded commit, nothing inside), orange circling arrows
  (uncommitted changes inside), a warning (not checked out, recorded commit not fetched, URL to sync) or a red warning
  (conflict, operation in progress); at the right `1↑`, `2↓`, `1↑ 2↓`, `? not fetched`, the operation or `conflict`,
  and `URL ≠` (`submodule.url-drift`). A submodule not checked out has its name dimmed.
- **Settings**: `ctrlgit.submodules.showStatusBadges` (default on: off, nothing is read inside and only the stack icon
  and `URL ≠` are drawn), `ctrlgit.submodules.statusIntervalSeconds` (default 5).
- **Uses**: `submodule.url-drift`, `changes.show` (a submodule with work inside listed among the unstaged changes),
  `repo.refresh`.
- **Tested by**: `crates/ctrlgit-core/tests/submodule_management.rs::uncommitted_work_inside_a_submodule_is_counted_without_moving_it`,
  `submodule_management.rs::commits_ahead_behind_and_both_are_counted_against_the_recorded_commit`,
  `submodule_management.rs::the_ignore_setting_of_a_submodule_is_followed_as_git_status_does`,
  `submodule_management.rs::the_interval_of_the_submodules_status_is_followed`,
  `crates/ctrlgit-core/tests/submodule_orphan_entry.rs::a_gitmodules_entry_with_no_gitlink_is_no_submodule`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_a_submodule_row_shows_its_changes_and_its_commits_ahead_and_behind`,
  `submodules.rs::submodule_status__e2e_copy_relative_path_copies_the_path_and_says_so`,
  `submodules.rs::submodule_status__e2e_the_menu_starts_with_open_and_ends_with_delete`,
  `inproc_vs_cli.rs::submodule_status__the_position_of_a_submodule_matches_git`,
  `inproc_vs_cli.rs::submodule_status__each_gitlink_is_listed_as_git_status_lists_it`,
  `inproc_setting.rs::submodule_status__the_position_of_a_submodule_follows_the_setting`.

Acceptance:

- [ ] A submodule one commit ahead and two behind its recorded commit shows `1↑ 2↓` at the right of its row.
- [ ] 20 submodules each at another commit than the recorded one start as many git processes as two.
- [ ] A changed file inside a checked-out submodule turns its icon into the orange circling arrows, with no git process
      started for the read.
- [ ] With `submodule.<name>.ignore = dirty`, a changed file inside is not read and the tooltip says *Uncommitted
      changes not checked (submodule.<name>.ignore = dirty)*.
- [ ] With `ctrlgit.submodules.showStatusBadges` off, the submodule's working tree is never read.
- [ ] A `.gitmodules` section whose gitlink was taken out with `git rm --cached` is not listed; staged again, it is.
- [ ] With no submodule the section shows *(No submodules)*.

### `submodule.url-drift` — A submodule URL that differs from .gitmodules

Says when git still uses another URL than `.gitmodules` gives for a submodule (a pull brought a new one), since git
keeps the old one until `git submodule sync` and says nothing.

- **Kind**: View
- **Function**: `ctrlgit_core::git::submodule_url::url_drift(…) -> Option<SubmoduleUrlDrift>`; drawn by
  `sidebar::submodule_url_badge` and `sidebar::submodule_url_drift_lines`; the status message by
  `app::submodules::url_change_note(before, after)`.
- **Implemented in**: `crates/ctrlgit-core/src/git/submodule_url.rs`, `crates/ctrlgit-ui/src/sidebar/mod.rs`,
  `crates/ctrlgit-ui/src/app/submodules.rs` (`url_change_note`, `url_drift_note` in *Edit Submodule*).
- **Entry points**: the row's warning icon and **`URL ≠`** badge (shown with *Show submodule status* off too), its
  tooltip, the highlighted **Sync URL** of its menu, *Edit Submodule*, and the status message after the pull or
  checkout that brought the URL.
- **Reads**: `.gitmodules`, this repository's `submodule.<name>.url`, the submodule's remotes; a relative URL resolved
  against the remote of the branch checked out (`branch.<name>.remote`), else the only remote, else `origin`, else
  this repository's folder. A submodule not initialized or inactive is not compared. With *Read backend* set to *Git
  only*, only `submodule.<name>.url` is compared.
- **Thread**: background (the refresh); the status message is a comparison of two states in memory.
- **After**: when only the submodule's own remote differs (a fork), no badge: the tooltip says *Its remote fetches
  from another URL than .gitmodules gives (…): fine if on purpose, as a fork to push to*.
- **Uses**: `submodule.sync`, `sync.pull`, `branch.checkout`.
- **Tested by**: `crates/ctrlgit-core/tests/submodule_management.rs::a_url_a_pull_changes_in_gitmodules_is_said_until_sync_copies_it`,
  `submodule_management.rs::only_the_side_that_differs_is_said_and_a_submodule_not_initialized_never_is`,
  `submodule_management.rs::a_relative_url_is_resolved_as_git_submodule_sync_resolves_it`,
  `crates/ctrlgit-ui/src/app/submodules.rs::the_status_bar_names_only_submodules_whose_gitmodules_url_just_changed`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_a_pulled_submodule_url_is_said_and_synced_in_one_click`.

Acceptance:

- [ ] After a pull that changes the URL of `lib` in `.gitmodules`, the status bar says *Submodule 'lib': .gitmodules
      gives a new URL, but git still uses the old one. Sync URL, in its menu or Edit Submodule, makes it follow*.
- [ ] The row then shows `URL ≠`, also with `ctrlgit.submodules.showStatusBadges` off.
- [ ] Its tooltip names *This repository's submodule.lib.url (what an update clones from)* with the old URL.
- [ ] A submodule not initialized yet is never compared.
- [ ] CtrlGit never runs `git submodule sync` by itself.

### `submodule.add` — Add a submodule

Records another repository, by URL or local path, as a submodule at a folder of this one.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::add_submodule(root, url, path, branch, trust: &NestedTrust) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::add_submodule` (`crates/ctrlgit-ui/src/app/nested_repos.rs`), the dialog
  `PromptModal::AddSubmodule` (`crates/ctrlgit-ui/src/app/prompt_modal.rs`), run by `DialogRun::AddSubmodule`
  (`app/dialog_runs.rs`).
- **Entry points**: the **+** of the SUBMODULES section (*Add submodule...*), the command palette.
- **Commands**: `PaletteCommand::AddSubmodule`
- **Offered when**: a repository is open.
- **Asks**: *Add Submodule*: **Repository URL / Local Path** (empty), **Submodule Path (directory in worktree)**
  (filled with the URL's last segment without `.git` while empty), **Branch to Track (optional)**. **Add Submodule**
  is off until the URL and the path are given.
- **Reads**: when the path is already a repository (a `.git` there), its own settings, at most one `git config
  --list` there (`NestedTrust::commands_of`).
- **Plan**: `git submodule add [-b <branch>] -- <url> <path>`; for a local URL (`file://`, `/`, `./`, `../`, `~`, a
  drive) `git -c protocol.file.allow=always submodule add …`.
- **Thread**: background (the repository's job queue).
- **Danger**: None.
- **Undo**: not by Undo: the new submodule and `.gitmodules` are staged, to commit or to take out with
  `submodule.delete`.
- **After**: *Submodule '<path>' added successfully*.
- **Refuses**: a folder that is a repository whose own settings run commands and is not trusted: *Not added as a
  submodule: '<path>' has settings of its own that run commands when git reads it (<sources>), and it is not trusted
  (open it and trust it first)*; git's own refusal as *Failed to add submodule: <error>*.
- **Uses**: `submodule.add-nested`, `repo.trust`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_submodule_add_deinit_and_sync`,
  `crates/ctrlgit-core/tests/nested_repositories.rs::a_submodule_added_on_an_untrusted_nested_repository_is_refused_until_trusted`,
  `nested_repositories.rs::a_submodule_added_through_dot_dot_on_an_untrusted_nested_repository_is_refused`,
  `crates/ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_add_submodule_typed_on_an_untrusted_nested_repository_is_refused`.

Acceptance:

- [ ] *Git: Add Submodule…* opens the *Add Submodule* dialog; **Cancel** closes it and runs nothing.
- [ ] Typing `https://host/owner/mylib.git` with the path empty fills the path with `mylib`.
- [ ] Adding a local folder runs `git -c protocol.file.allow=always submodule add -b main -- <path> deps/child` and
      lists `deps/child` under SUBMODULES.
- [ ] A path typed by hand onto an untrusted repository whose settings run a command is refused with *Not added as a
      submodule:* and `.gitmodules` is unchanged.

### `submodule.update` — Update or initialize submodules

Checks a submodule out at the commit this repository records, cloning it first when it is not checked out, for one
submodule, for all of them, or after a checkout.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::update_submodules(root, paths: Option<&[String]>, recursive) ->
  AppResult<Option<String>>` (what it left on no branch, to say); after a checkout
  `ctrlgit_core::ops::update_submodules_after_checkout(root, recursive)`; both through
  `working_tree_guard::update_submodules`, which first calls `submodule::before_an_update`.
- **Implemented in**: `CtrlGitApp::update_submodule` and `said_files_in_submodule_folder`
  (`crates/ctrlgit-ui/src/app/actions.rs`), `SidebarAction::UpdateAllSubmodules` and the palette arm (`actions.rs`),
  `CtrlGitApp::update_submodules_after_checkout` (`crates/ctrlgit-ui/src/app.rs`).
- **Entry points**: a row's menu **Update <path>** (**Initialize <path>** when not checked out); **Initialize** and
  **Update** in *Edit Submodule*; **Update all** under the SUBMODULES section; the command palette; by itself after a
  checkout when the setting is on.
- **Commands**: `PaletteCommand::UpdateAllSubmodules`
- **Offered when**: the repository has submodules (palette: *No submodules*).
- **Reads**: the folder of each submodule not checked out (a file of the user's there refuses it), the gitlinks of
  the index, the `HEAD` of each submodule and, with `--recursive`, the gitlinks of the commit each one moves to; of one
  that moves and has a repository at a gitlink of its own, what its new commit has there. All in process; git runs in it
  only for a `git fetch` when the commit is not here, and never in one that runs commands of its own the user does not
  trust.
- **Plan**: one submodule: `git submodule update --init [--recursive] -- :(literal)<path>`; **Update all**:
  `git submodule update --init --recursive`; after a checkout: `git submodule update [--recursive]` (no `--init`, only
  the submodules git takes for active). With a nested repository that runs commands of its own (`repo.trust`), or a
  submodule that moves to a commit not fetched yet or is updated by a command of the user's (`submodule.<name>.update`
  `!…`), `--recursive` is one command for each repository that has submodules, each looked at first.
- **Thread**: background (the repository's job queue; **Cancel** stops it).
- **Danger**: None, and said: a commit made in the submodule on no branch, as git checks it out, is left to its reflog
  (**After**). git's checkout inside a checked-out submodule refuses to write over its changed or untracked files, and
  a folder of a submodule not checked out that holds anything is refused before git runs. Where the commit a submodule
  moves to has a file and the submodule a repository (its own submodule, or one embedded in it), git deletes the
  repository with its uncommitted work and says only *checked out*: refused before anything moves, at any depth, as
  `branch.checkout` refuses it, for every update: this card's, `submodule.update-from-remote`, the one a pull does with
  `submodule.recurse` (`sync.pull`), a submodule's side of a conflict. Not where git leaves the submodule
  (`submodule.<name>.update` `none`, or `rebase` and `merge` with nothing to bring). With `rebase` or `merge` the
  commits of its own are followed too (`over_repositories::before`): one may have a file where the repository is. What
  a `!…` command of the user's own does is not looked at, only the submodules git goes into after it.
- **Undo**: not by Undo; `submodule.discard` puts a submodule back at its recorded commit.
- **After**: *Submodule '<path>' is at its recorded commit*; all: *Updated all submodules (recursive)*; the files git
  could not update are named. A commit made in a submodule and left on no branch: *… In submodule '<path>', 1 commit is
  on no branch now, <hash> <subject>: open it, and its Reflog has it, to create a branch there.* The same after *Update
  submodules after checkout*, a pull that updates them, and a side of a submodule's conflict. Nothing of a commit
  somebody else made.
- **Refuses**: off in the row's menu while an operation is stopped in the submodule: *A rebase is in progress in it:
  open it and Continue or Abort it first*; from the job, when git would move it: *Nothing was updated: a rebase is in
  progress in submodule 'lib'. Open it and Continue or Abort it first, then update.* (its merge would be forgotten, and
  its rebase go on from another commit; decision D32), at any depth, and for a checkout with `submodule.recurse`.
  Before git runs, from the row or *Edit Submodule*: *Not initialized: submodule '<path>' is not checked
  out, and its folder holds files of yours (<names>), which git would write over where the submodule has a file of the
  same name. Move them elsewhere first (Delete This Submodule… names them too)*; from the job: *Nothing was updated:
  submodule '<path>' is not checked out, and its folder holds files of yours (…), which git would write over where the
  submodule has a file of the same name. Move it elsewhere first, then try again (Delete This Submodule… names them
  too).*; a repository in the way: *Nothing was updated: 'lib/inner/' is a Git repository where 'lib' at 1234567 has a
  file: git would delete it with its uncommitted work (and the history a .git folder holds), and CtrlGit does not delete
  repositories. Deinitialize it first if it is a submodule (open 'lib' for that; the history of a submodule stays), or
  move it out of this repository's folder, then try again.*; *Nothing was updated: submodule 'lib' has Git repositories in
  it, which its new commit may delete, and that commit could not be fetched to look at first: …*; found only once the
  submodule that has it moved to a commit not here before, *Submodule 'p' was updated, not those in it. In 'p': …*; a nested repository that runs commands of its own and is a submodule: *The submodules were not updated: the submodule '<path>'
  has settings or hooks of its own that run commands (trust this repository first)*; git's failure as *Update of submodule '<path>' failed: <error>* or *Submodule update failed: <error>*.
- **Settings**: `ctrlgit.submodules.recurse` (default on: `--recursive` for one submodule and after a checkout; **Update
  all** is always recursive), `ctrlgit.submodules.updateAfterCheckout` (default off).
- **Uses**: `branch.checkout`, `submodule.open`.
- **Tested by**: `crates/ctrlgit-core/tests/left_behind.rs::submodule_update__says_the_commits_left_on_no_branch`,
  `left_behind.rs::submodule_update__says_nothing_of_commits_made_by_others`,
  `crates/ctrlgit-ui/src/app/e2e_tests/names_left.rs::submodule_update__e2e_says_the_commit_it_leaves_and_the_deletion_names_it`,
  `crates/ctrlgit-core/tests/submodule_management.rs::a_submodule_not_checked_out_is_said_so_and_initialized_on_request`,
  `submodule_management.rs::an_update_never_checks_a_submodule_out_over_files_in_its_folder`,
  `submodule_management.rs::a_recursive_update_looks_at_the_submodules_of_the_commit_it_checks_out_first`,
  `submodule_over_a_gitlink.rs::submodule_update__refuses_a_commit_with_a_file_where_the_submodule_has_a_repository`,
  `submodule_over_a_gitlink.rs::submodule_update__refuses_to_delete_a_repository_embedded_in_the_submodule`,
  `submodule_over_a_gitlink.rs::submodule_update__looks_at_a_commit_not_fetched_yet`,
  `submodule_over_a_gitlink.rs::submodule_update__looks_inside_the_submodules_at_every_level`,
  `submodule_over_a_gitlink.rs::submodule_update__looks_again_inside_a_submodule_moved_to_a_commit_that_was_not_here`,
  `submodule_over_a_gitlink.rs::submodule_update__runs_where_git_does_not_move_the_submodule`,
  `submodule_over_a_gitlink.rs::submodule_update__looks_where_submodule_recurse_takes_git_inside_the_submodule`,
  `submodule_over_a_gitlink.rs::submodule_update__looks_inside_a_submodule_a_command_of_the_users_updates`,
  `submodule_over_a_gitlink.rs::submodule_update__fetches_the_commit_by_its_id_when_the_branch_is_gone`,
  `submodule_over_a_gitlink.rs::submodule_update__an_ordinary_update_runs_one_git_command`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_a_submodule_not_checked_out_is_initialized_from_the_palette_and_edit`,
  `submodules.rs::e2e_initialize_never_writes_over_a_users_file_named_like_a_tracked_one`,
  `submodules.rs::e2e_a_submodule_update_cancelled_halfway_names_what_it_left`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::submodule_update__is_refused_while_an_operation_is_stopped_in_it`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::submodule_update__a_rebase_keeps_a_repository_its_own_commits_replace`.

Acceptance:

- [ ] *Git: Update All Submodules* runs `git submodule update --init --recursive` and says *Updated all submodules
      (recursive)*.
- [ ] **Initialize lib** on a submodule not checked out runs `git submodule update --init --recursive --
      :(literal)lib` with `ctrlgit.submodules.recurse` on.
- [ ] A file `README.md` of the user's in the empty folder of a submodule not checked out: **Initialize** runs no git
      and the status bar names `README.md`; the file is unchanged.
- [ ] With work in the submodule `inner` of `lib`, and a recorded commit of `lib` that has a file `inner`: **Update lib**
      moves nothing, the work stays, and the status bar names `lib/inner/`.
- [ ] A rebase stopped in `lib`, and another commit recorded for it: **Update lib** moves nothing, and the rebase
      continues as if nothing had been asked. With `lib` at the commit recorded the update runs.
- [ ] Without submodules, the palette shows *Git: Update All Submodules* dimmed with *No submodules*.
- [ ] With `ctrlgit.submodules.updateAfterCheckout` off (the default), a checkout runs no `git submodule update`.

### `submodule.update-from-remote` — Update a submodule from its remote branch

Moves a submodule to the tip of the branch it follows on its remote, which this repository then shows as changed, to
commit.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::update_submodule_from_remote(root, path, recursive) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::update_submodule_from_remote` (`crates/ctrlgit-ui/src/app/actions.rs`).
- **Entry points**: a row's menu **Update <path> from Its Remote Branch**; **Update from Remote** in *Edit Submodule*.
- **Offered when**: always in the menu.
- **Plan**: `git submodule update --init --remote [--recursive] -- :(literal)<path>`.
- **Thread**: background (the repository's job queue; **Cancel** stops it).
- **Danger**: None (the new commit is not recorded until committed here).
- **Undo**: not by Undo; `submodule.discard` puts it back at the recorded commit.
- **After**: *Submodule '<path>' is at the tip of its remote branch: commit it here to record it*.
- **Refuses**: while an operation is stopped in it, as `submodule.update`; files of the user's in the folder of a submodule not checked out: *Not updated: submodule '<path>' is
  not checked out, and its folder holds files of yours (…)…*; a repository in it where the tip has a file, as
  `submodule.update`, after a `git fetch` in the submodule; git's failure as *Submodule update from its remote failed:
  <error>*.
- **Settings**: `ctrlgit.submodules.recurse`.
- **Uses**: `submodule.update`.
- **Tested by**: `crates/ctrlgit-core/tests/submodule_over_a_gitlink.rs::submodule_update_from_remote__refuses_a_tip_with_a_file_where_the_submodule_has_a_repository`.
- **Differs**: no palette command updates a submodule from its remote branch, though the palette picks a submodule
  for the other submodule actions (`crates/ctrlgit-ui/src/modals/command_palette.rs:329-339`): the
  `feature-completeness` skill wants one.

Acceptance:

- [ ] **Update lib from Its Remote Branch** runs `git submodule update --init --remote --recursive -- :(literal)lib`.
- [ ] Afterwards `lib` is listed as changed in this repository and the status bar says *Submodule 'lib' is at the tip
      of its remote branch: commit it here to record it*.
- [ ] A submodule not checked out whose folder holds a file runs no git and says *Not updated:*.

### `submodule.sync` — Sync submodule URLs with .gitmodules

Copies the URL `.gitmodules` gives into this repository's `submodule.<name>.url` and the submodule's own remote, for
one submodule or all of them.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::sync_submodules(root, paths: Option<&[String]>, recursive) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::sync_submodule` and `SidebarAction::SyncAllSubmodules`
  (`crates/ctrlgit-ui/src/app/actions.rs`); the palette's pick (`open_submodule_pick`, `app/submodules.rs`).
- **Entry points**: a row's menu **Sync URL (git submodule sync)** (in the warning colour when the URL differs);
  **Sync URL** in *Edit Submodule*; **Sync all** under the SUBMODULES section; the command palette.
- **Commands**: `PaletteCommand::SyncAllSubmodules`, `PaletteCommand::SyncSubmoduleUrl`
- **Offered when**: the repository has submodules (*No submodules*); *Git: Sync Submodule URL with .gitmodules…*
  lists only the submodules whose URL differs (*Git uses the URL .gitmodules gives for every submodule*).
- **Asks**: *Sync Submodule URL*: which submodule, each with what differs as its detail.
- **Plan**: one: `git submodule sync -- :(literal)<path>`; all: `git submodule sync --recursive`.
- **Thread**: background (the repository's job queue).
- **Danger**: None: it rewrites the URLs git uses; the tooltip and *Edit Submodule* name the ones it replaces.
- **Undo**: not by Undo; *Edit Submodule* sets another URL.
- **After**: one: *Submodule '<path>' now uses the URL .gitmodules gives*; all: *Synchronized all submodules*.
- **Refuses**: *Failed to sync submodule: <error>*, *Failed to sync submodules: <error>*.
- **Uses**: `submodule.url-drift`.
- **Tested by**: `crates/ctrlgit-core/tests/submodule_management.rs::sync_url_takes_the_path_literally`,
  `submodule_management.rs::sync_url_with_file_urls_lets_the_update_fetch_from_the_new_place`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_a_pulled_submodule_url_is_said_and_synced_in_one_click`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_submodule_add_deinit_and_sync`.

Acceptance:

- [ ] **Sync URL** of `lib[1]` runs `git submodule sync -- :(literal)lib[1]` and leaves the URL of `lib1` as it was.
- [ ] *Git: Sync Submodule URL with .gitmodules…* lists only the submodules with `URL ≠`.
- [ ] **Sync all** runs `git submodule sync --recursive` and says *Synchronized all submodules*.
- [ ] After a sync, `URL ≠` leaves the row at the next refresh.

### `submodule.edit` — Edit a submodule

Changes a submodule's URL, the branch it follows and its path, and gathers the actions on it in one dialog.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::move_submodule(root, from, to)`, `ops::set_submodule_url(root, path, name,
  url)`, `ops::set_submodule_branch(root, name, branch: Option<&str>)`, each `-> AppResult<()>`; the dialog's
  `SubmoduleEditor::save_job`.
- **Implemented in**: `CtrlGitApp::open_edit_submodule`, `render_edit_submodule`, `SubmoduleEditor`
  (`crates/ctrlgit-ui/src/app/submodules.rs`).
- **Entry points**: a row's menu **Edit <path>…**; the command palette (asks which submodule).
- **Commands**: `PaletteCommand::EditSubmodule`
- **Offered when**: the repository has submodules (*No submodules*).
- **Asks**: *Edit Submodule*: its state (with the URLs git uses and **Sync URL** when they differ), **Remote URL**,
  **Branch to follow (blank: the remote's default)**, **Path**; **Save Changes**, **Revert**, **Close**. Below:
  **Initialize** or **Update**, **Update from Remote**, **Discard Changes…**, **Open This Submodule** (**Initialize and
  Open This Submodule**) and **Delete This Submodule…**.
- **Reads**: whether something is at the path typed (once per text typed, never per frame), whether `.gitmodules` has
  unstaged changes (once per refresh).
- **Plan**: in order, only what changed: `git mv -- <from> <to>` (the missing folders above `<to>` made first, removed
  again if git refuses), `git config --file .gitmodules submodule.<name>.url <url>` then `git submodule sync --
  :(literal)<path>` (what `git submodule set-url` does), `git config --file .gitmodules submodule.<name>.branch
  <branch>` or `git config --file .gitmodules --unset submodule.<name>.branch` (nothing to unset is no error). By the
  submodule's name, which `git mv` keeps: `set-url` and `set-branch` before Git 2.43 take the path for the name, and
  wrote a new section without a path for a submodule moved or added with `--name`.
- **Thread**: background (the repository's job queue); the dialog only gathers the answer.
- **Danger**: None.
- **Undo**: not by Undo: the changes are in `.gitmodules` (and the move staged), to commit or discard.
- **After**: *Submodule '<from>' moved to '<to>', URL set. Commit .gitmodules to share it*, or *Submodule '<path>':
  URL set, following '<branch>'. Commit .gitmodules to share it*.
- **Refuses**: under the fields, with **Save Changes** off: *The URL can't be empty*, *The path can't be empty*, *The
  path must be inside the repository*, *Another submodule is at '<path>'*, *'<path>' already exists*, *Branch:
  <problem>*; a move while `.gitmodules` has unstaged changes, with **Stage .gitmodules** beside it; a step that fails
  after another: *Could not set the URL of submodule '<path>' (already moved to '<to>'): <error>*.
- **Uses**: `submodule.update`, `submodule.update-from-remote`, `submodule.sync`, `submodule.discard`,
  `submodule.open`, `submodule.delete`.
- **Tested by**: `crates/ctrlgit-core/tests/submodule_management.rs::a_new_url_and_branch_are_written_and_followed`,
  `submodule_management.rs::submodule_edit__writes_the_section_of_a_moved_submodule`,
  `submodule_management.rs::a_submodule_moves_to_a_new_folder_and_keeps_working`,
  `submodule_management.rs::a_move_git_refuses_leaves_no_folder_it_made`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_edit_submodule_saves_its_url_branch_and_path`,
  `submodules.rs::e2e_edit_submodule_path_checks`,
  `submodules.rs::e2e_a_gitmodules_with_changes_not_staged_is_said_before_delete_and_move`.

Acceptance:

- [ ] Changing the path from `deps/lib` to `third/lib` runs `git mv -- deps/lib third/lib` and creates `third` first.
- [ ] A path `../outside` shows *The path must be inside the repository* and **Save Changes** stays off.
- [ ] A path where a file already is shows *'<path>' already exists*.
- [ ] A blank branch runs `git config --file .gitmodules --unset submodule.<name>.branch`.
- [ ] A submodule moved from `deps/lib` to `third_party` with `git mv`, given a new URL and branch, keeps one section
      `[submodule "deps/lib"]` in `.gitmodules` with both, and the parent's configuration and the submodule's remote
      follow the URL, with every Git from 2.39.
- [ ] A move git refuses leaves no folder made for it.

### `submodule.open` — Open a submodule

Opens a submodule in CtrlGit, in a tab of its own, cloning it first when it is not checked out.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::update_submodules(root, Some(&[path]), true)` when not checked out; then the
  repository is opened (`repo.open`).
- **Implemented in**: `CtrlGitApp::open_submodule` (`crates/ctrlgit-ui/src/app/actions.rs`),
  `SidebarAction::OpenSubmodule`, `PickKind::OpenSubmodule` (`actions.rs`).
- **Entry points**: a click, double click or `Enter` on a submodule's row; its menu **Open This Submodule**
  (**Initialize and Open This Submodule**); *Edit Submodule*; **Open Submodule** in the panel of a submodule with work
  inside (`changes.show`); the command palette.
- **Commands**: `PaletteCommand::OpenSubmodule`
- **Offered when**: the repository has submodules (*No submodules*); the palette lists every submodule (one not
  checked out is initialized first).
- **Reads**: whether `<path>/.git` exists; for one not checked out, what its folder holds.
- **Plan**: checked out: none; not checked out: `git submodule update --init --recursive -- :(literal)<path>`, then
  the open.
- **Thread**: background for the clone (the repository's job queue), then the open (`repo.open`).
- **Danger**: None.
- **Undo**: not needed (nothing changes when it is checked out); `submodule.deinit` takes an initialization back.
- **After**: the submodule's tab, with the parent first in the top bar (`submodule.return-to-parent`); after a clone,
  *Initialized submodule '<path>'*.
- **Refuses**: files of the user's in the folder of one not checked out: *Not opened: submodule '<path>' is not
  checked out, and its folder holds files of yours (…)…*; a failed clone: *Could not initialize submodule '<path>':
  <error>*.
- **Uses**: `submodule.update`, `repo.open`, `submodule.return-to-parent`.
- **Tested by**: `app/e2e_tests/double_clicks.rs::submodule_open__a_double_click_checks_out_nothing_in_the_submodule`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_a_submodule_is_opened_and_deinitialized_from_the_palette`,
  `submodules.rs::e2e_a_commit_in_an_opened_submodule_is_made_there`,
  `submodules.rs::e2e_opening_a_submodule_not_checked_out_with_files_in_its_folder_says_what_to_do`.

Acceptance:

- [ ] A click on a checked-out submodule's row opens it with no git command run for the open itself.
- [ ] *Git: Open Submodule…* on a submodule not checked out runs `git submodule update --init --recursive --
      :(literal)<path>`, then opens it.
- [ ] A submodule not checked out whose folder holds a file is not opened and the status bar starts with *Not
      opened:*.

### `submodule.return-to-parent` — Return to the parent repository

From a submodule opened in CtrlGit, goes back to the repository that holds it.

- **Kind**: View
- **Function**: `CtrlGitApp` top bar (`crates/ctrlgit-ui/src/app/top_bar.rs`) and the back keys
  (`crates/ctrlgit-ui/src/app/shortcuts.rs`), from `RepoState::parent_repo`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/top_bar.rs` (the `↖ <parent>` button and *Repository → ↖ Return to
  <parent>*), `crates/ctrlgit-ui/src/app/shortcuts.rs` (`Alt+Left`, the mouse's back button).
- **Entry points**: the top bar's first item, `↖ main-repo` (only `↖` when the bar has less than 240 points);
  *Repository → ↖ Return to <repo name>*; `Alt+Left` (`Shortcut::ReturnToParent`); the mouse's back button.
- **Offered when**: the repository open is a submodule (`parent_repo` known).
- **Thread**: window (opens the parent as `repo.open` does; the last known graph shows at once).
- **After**: the keys first close a diff, a file or the merge tool open (the merge tool only when its picks are
  saved), and leave Settings first; a second press opens the parent.
- **Refuses**: nothing while a dialog, the palette or a menu is open (the keys do nothing).
- **Uses**: `repo.open`, `submodule.open`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_a_submodule_returns_to_its_main_repository_from_the_top_bar`,
  `crates/ctrlgit-ui/src/app/e2e_tests/markdown.rs::e2e_back_in_a_submodule_closes_the_diff_before_going_to_the_parent`,
  `markdown.rs::e2e_the_back_keys_stay_in_a_submodule_while_a_dialog_is_open`,
  `markdown.rs::e2e_alt_left_in_a_submodules_settings_leaves_settings_first`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_the_back_keys_close_a_submodules_merge_tool_before_going_to_the_parent`.
- **Differs**: no `PaletteCommand` returns to the parent repository, though the action has a key and a menu entry
  (`crates/ctrlgit-ui/src/keys.rs:116`, `app/top_bar.rs:191-210`): the `feature-completeness` skill wants one, with
  its shortcut.

Acceptance:

- [ ] In a submodule `lib` of `app`, the top bar starts with `↖ app` and its click opens `app`.
- [ ] `Alt+Left` with a diff open closes the diff and stays in the submodule; a second `Alt+Left` opens the parent.
- [ ] `Alt+Left` with a dialog open does nothing.
- [ ] In Settings, `Alt+Left` leaves Settings first, in the submodule.
- [ ] *Repository → ↖ Return to app* shows `Alt+Left` as its shortcut text.

### `submodule.discard` — Discard submodule changes

Puts a submodule back as this repository records it: its changed files back, its untracked files deleted when
ticked, its HEAD at the recorded commit, after saying what goes.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::submodule_discard_preview(root, path) -> AppResult<SubmoduleDiscardPreview>` (with
  `ops::submodule_discard_bin(root, path, &preview, remove_untracked) -> BinRead` from it), then
  `ctrlgit_core::ops::discard_submodule_changes(root, path, shown, remove_untracked) -> AppResult<Discarded>`
- **Implemented in**: `CtrlGitApp::open_discard_submodule_in`, `render_discard_submodule`
  (`crates/ctrlgit-ui/src/app/submodules.rs`).
- **Entry points**: a row's menu **Discard Submodule Changes…**; **Discard Changes…** in *Edit Submodule*; the panel of
  a submodule with work inside and **Discard** on its row in the list of changes (`changes.discard`); the command
  palette.
- **Commands**: `PaletteCommand::DiscardSubmoduleChanges`
- **Offered when**: the submodule is checked out and has work inside or is at another commit (menu: *Nothing to
  discard: it is at the recorded commit with no uncommitted changes*, *Not checked out*; palette: *No submodules*,
  *Every submodule is at its recorded commit with no uncommitted changes*, and lists only those).
- **Asks**: *Discard Submodule Changes*, opened at once and filled once read: the changed files, **Also delete its <n>
  untracked file(s) and folder(s)** (never ticked by itself), the commits on no branch, the nested submodules and
  repositories left as they are, the ignored files the checkout writes over; **Cancel** / **Discard Submodule
  Changes**.
- **Reads**: the submodule's files (never git's caches), its untracked files (also those `status.showUntrackedFiles=no`
  hides), nested submodules, the recorded commit's files where an untracked or ignored file stands; again before it
  runs.
- **Plan**: inside the submodule (and each nested one shown), the tracked files back to `HEAD` (`git reset`, `git
  checkout`) and, when ticked, the listed untracked files only (`git clean -fd -- <pathspecs>`); the ignored files
  written over to the bin first; then `git -c submodule.recurse=false submodule update --checkout --
  :(literal)<path>`.
- **Thread**: background: the preview with `read_then`, the discard on the repository's job queue.
- **Danger**: Destructive, because changed and untracked files and the position of HEAD go: the dialog names them;
  they go to the Recycle Bin first with `ctrlgit.discard.moveToTrash` on (said *deleted* when off).
- **Undo**: not by Undo; the discarded files are in the Recycle Bin; a branch the submodule was on keeps its commits,
  and commits on no branch are named (only the submodule's reflog reaches them).
- **After**: *Submodule '<path>' is back at its recorded commit*, with what went to the bin; the HEAD is detached.
- **Refuses**: **Discard Submodule Changes** off while an untracked file stands where the recorded commit has a file
  (until *Also delete…* is ticked); in conflict here or with an operation in progress inside; when the submodule
  changed since the dialog read it: *Nothing was discarded: submodule '<path>' has changed since its confirmation was
  read. Open Discard Submodule Changes again to see what it would discard now.*; a repository of the user's where the
  recorded commit has a file, or a recorded commit not fetched yet; a failure after files went: *Discarded the changes
  of <…>, but then: <error>*. With the bin on, where it may refuse (Windows' Recycle Bin; the Trash of macOS and Linux never does), the question first reads what the bin would take (`ops::submodule_discard_bin`, from the dialog's own read; a read that fails keeps the button off too) and, when the bin would not keep it (a drive without a bin, *Remove files immediately*, *NoRecycleFiles*, or the bin's size), says why and turns **Discard Submodule Changes** off (read with and without *Also delete…*).
- **Settings**: `ctrlgit.discard.moveToTrash`.
- **Uses**: `changes.discard`, `submodule.status`.
- **Tested by**: `crates/ctrlgit-core/tests/reftable.rs::changes_discard_all__keeps_a_reftable_submodule_with_a_commit_on_no_branch`,
  `crates/ctrlgit-core/tests/discard_keeps_ignored.rs::submodule_discard__keeps_what_a_new_folder_in_it_ignores_by_itself`,
  `crates/ctrlgit-core/tests/submodule_management.rs::discard_puts_the_submodule_back_and_says_first_what_it_throws_away`,
  `crates/ctrlgit-core/tests/bin_read.rs::submodule_discard__the_bin_read_says_its_refusal_before_the_discard`,
  `crates/ctrlgit-ui/src/app/e2e_tests/bin_refusals.rs::submodule_discard__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click`,
  `submodule_management.rs::a_discard_refuses_what_its_confirmation_did_not_show`,
  `submodule_management.rs::discarding_untracked_files_deletes_only_the_ones_listed`,
  `submodule_management.rs::discard_is_refused_while_an_operation_runs_inside_the_submodule`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_discard_submodule_does_only_what_its_dialog_said`,
  `submodules.rs::e2e_discard_submodule_changes_stopped_by_an_untracked_file_in_the_way`.

Acceptance:

- [ ] The dialog names each changed file before **Discard Submodule Changes** is clicked, and nothing changes on
      **Cancel**.
- [ ] Untracked files stay unless **Also delete its 2 untracked file(s) and folder(s)** is ticked; ticked, only the
      listed ones go.
- [ ] A commit made inside the submodule after the dialog opened makes the discard refuse with *Nothing was
      discarded:* and change nothing.
- [ ] Afterwards the submodule's HEAD is the commit the index records, detached.
- [ ] With a rebase stopped in progress inside the submodule, the discard is refused and nothing changes.

### `submodule.deinit` — Deinitialize a submodule

Empties a submodule's folder and removes its settings from `.git/config`, keeping `.gitmodules` and its clone, so
that *Initialize* brings it back.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::deinit_submodule(root, path, force) -> AppResult<()>`; read first
  `ops::submodule_uncommitted(root, path)` and `ops::deinit_needs_force(root, path)`.
- **Implemented in**: `CtrlGitApp::open_deinit_submodule`, `render_deinit_submodule`
  (`crates/ctrlgit-ui/src/app/submodules.rs`).
- **Entry points**: a row's menu **Deinitialize Submodule…**, red (it empties the submodule's folder); the command
  palette.
- **Commands**: `PaletteCommand::DeinitSubmodule`
- **Offered when**: the submodule is checked out (menu: *Not checked out*; palette: *No submodules*, *No submodule is
  checked out*, and lists only those).
- **Asks**: *Deinitialize Submodule*: what no commit holds and goes with the folder (changed and untracked files by
  name, the first six and how many more; ignored files and folders; *Assume Unchanged* or *Skip Worktree* files with
  changes; a folder whose `.git` git cannot open; a repository in a folder the submodule tracks, sound or broken, and
  an embedded one (a gitlink with no `.gitmodules` entry), named as their folders: git deletes them with their history
  and no status lists them; nested submodules too), where it goes (the bin or deleted), and **Force (--force: delete
  its uncommitted work too)**, unticked. Its ignored files and folders are named, and apart a Git repository in an
  ignored folder, with its history.
- **Reads**: the submodule's work (on a thread when the dialog opens) and `git rm -q -n -- :(literal)<path>` for
  whether git refuses without `--force`.
- **Plan**: `git submodule absorbgitdirs -- :(literal)<path>` (a `.git` folder inside), the work to the bin when on
  (of a repository in a tracked folder only its `.git`, whose files the submodule's commits hold; an embedded one
  whole), then `git submodule deinit [-f] -- :(literal)<path>`. The repositories in tracked folders are found with one
  `git ls-files --stage` per repository checked out and a `stat` or two per tracked folder
  (`working_tree_guard::repositories_in_tracked_folders`).
- **Thread**: background: the read with `read_then`, the deinit on the repository's job queue.
- **Danger**: Destructive, because the folder's files go, the ignored ones even without *Force*: named in the dialog,
  in the Recycle Bin first with `ctrlgit.discard.moveToTrash` on.
- **Undo**: not by Undo; **Initialize** checks it out again from its clone; the work is in the Recycle Bin.
- **After**: *Deinitialized submodule '<path>'*, with *; what its folder held is in the <bin>* when something went
  there.
- **Refuses**: **Deinitialize Submodule** off while git would refuse without `--force` (*Tick Force: git refuses to
  delete uncommitted work without --force*); a failure after the bin took files: *Submodule '<path>' was not
  deinitialized. <what went to the bin>*; else *Could not deinitialize submodule '<path>': <error>*. With the bin on, where it may refuse (Windows' Recycle Bin; the Trash of macOS and Linux never does), the question first reads what the bin would take (`ops::bin_read`; a read that fails keeps the button off too) and, when the bin would not keep it (a drive without a bin, *Remove files immediately*, *NoRecycleFiles*, or the bin's size), says why and turns **Deinitialize Submodule** off.
- **Settings**: `ctrlgit.discard.moveToTrash`.
- **Uses**: `submodule.update`.
- **Tested by**:
  `crates/ctrlgit-core/tests/submodule_management.rs::submodule_deinit__names_a_repository_in_an_ignored_folder`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_deinitialize_names_the_work_and_bins_it_with_the_bin_on`,
  `crates/ctrlgit-core/tests/bin_read.rs::submodule_deinit__the_bin_read_says_its_refusal_before_the_deinitialization`,
  `crates/ctrlgit-core/tests/bin_read.rs::submodule_deinit__a_bin_read_that_fails_says_so_and_promises_nothing`,
  `crates/ctrlgit-ui/src/app/e2e_tests/bin_refusals.rs::submodule_deinit__e2e_a_bin_that_would_not_keep_the_work_is_said_before_the_click`,
  `submodules.rs::e2e_deinitialize_names_the_work_and_deletes_it_with_the_bin_off`,
  `submodules.rs::submodule_deinit__e2e_its_menu_entry_is_red`,
  `submodules.rs::e2e_a_submodule_is_opened_and_deinitialized_from_the_palette`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_submodule_add_deinit_and_sync`,
  `crates/ctrlgit-core/tests/fsmonitor_missed_change.rs::a_submodule_deinit_refuses_a_change_the_monitor_missed`,
  `crates/ctrlgit-core/tests/discard_to_trash.rs::submodule_deinit__names_and_bins_a_repository_in_a_folder_the_submodule_tracks`.

Acceptance:

- [ ] A submodule with a changed file shows the file's name and **Deinitialize Submodule** off until **Force** is
      ticked.
- [ ] A folder the submodule tracks holding a `.git` (a half-copied clone added with `git add -A`, or a `git init` with
      its own commit) is named in the dialog, and with the bin on its `.git` is in the bin after the deinit.
- [ ] With **Force** and the bin on, the changed file is in the Recycle Bin and the status bar ends with *what its
      folder held is in the* bin's name.
- [ ] A clean submodule is deinitialized with `git submodule deinit -- :(literal)<path>` and its folder is empty;
      `.gitmodules` is unchanged.
- [ ] *Git: Deinitialize Submodule…* lists only submodules that are checked out.

### `submodule.delete` — Delete a submodule

Removes a submodule from the repository: its folder, its `.gitmodules` section and its settings, staged to commit;
its clone only when asked.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::delete_submodule(root, path, name, remove_clone) -> AppResult<()>`; read first
  `ops::submodule_uncommitted(root, path)` and `ops::submodule_clone_to_delete(root, path, name)`.
- **Implemented in**: `CtrlGitApp::open_delete_submodule_in`, `render_delete_submodule`
  (`crates/ctrlgit-ui/src/app/submodules.rs`).
- **Entry points**: a row's menu **Delete This Submodule…**; **Delete This Submodule…** in *Edit Submodule*; the
  command palette.
- **Commands**: `PaletteCommand::DeleteSubmodule`
- **Offered when**: the repository has submodules (*No submodules*).
- **Asks**: *Delete Submodule*: the work no commit holds (changed and untracked files by name, the first six and how
  many more; ignored, *Assume Unchanged* and *Skip Worktree* files counted; files in the folder of one not checked out, nested and
  not declared too; untracked folders that can't be looked into;
  the repositories in it no status lists, as `submodule.deinit` names them; read from the files, whatever
  `submodule.<name>.ignore` says), where it goes, **Also delete its clone (commits found only there are lost)** or
  **Also delete its history (commits found only there are lost)** for a `.git` folder inside, unticked; **Cancel** /
  **Delete Submodule**. With a clone: *Only it has 2 commits on none of its remotes (<hash>, …) and 1 stash, which go
  with it. To keep them, in a terminal in <its clone>:* and the `git push` that sends all of them, checked out or not;
  with a worktree linked to it, the box is off: *It can't be deleted: the
  worktree at <folder> is linked to it, and would lose its repository. Remove that worktree first.*; a clone of that
  name that is another submodule's is not offered. Ignored files are named, and apart a Git repository in an ignored
  folder.
- **Reads**: the submodule's work and its clone (`.git/modules/<name>`, the worktree's own in a linked worktree, or
  `submodule.<name>.gitdir`), on a thread when the dialog opens.
- **Plan**: checked out: `git submodule absorbgitdirs -- :(literal)<path>`, the work to the bin when on, `git
  submodule deinit -f -- :(literal)<path>`; then `git rm -f -q -- :(literal)<path>`; its leftover sections removed
  from `.gitmodules` (then `git add -- .gitmodules`) and `.git/config`; the clone to the bin (or deleted) when ticked.
- **Thread**: background: the read with `read_then`, the deletion on the repository's job queue.
- **Danger**: Destructive, because the folder and its uncommitted work go, and the clone with commits only it has when
  ticked: named in the dialog, in the Recycle Bin first with `ctrlgit.discard.moveToTrash` on.
- **Undo**: not by Undo: the deletion is staged, not committed; the work is in the Recycle Bin; the clone stays unless
  ticked, so checking out an older commit brings the submodule back.
- **After**: *Deleted submodule '<path>': commit the change to share it*, with *; what its folder held is in the
  <bin>*.
- **Refuses**: **Delete Submodule** off while `.gitmodules` has unstaged changes (*Stage .gitmodules first: git rm
  refuses to delete a submodule while it has changes that are not staged*), with **Stage .gitmodules**; from the core:
  *Submodule '<path>' was not deleted: .gitmodules has changes that are not staged, which git rm would refuse after
  its folder is emptied. Stage or discard them first.*, and the same over another git's `index.lock`; a clone that cannot be deleted safely is named and kept. With the bin on, where it may refuse (Windows' Recycle Bin; the Trash of macOS and Linux never does), the question first reads what the bin would take (`ops::bin_read`; a read that fails keeps the button off too) and, when the bin would not keep it (a drive without a bin, *Remove files immediately*, *NoRecycleFiles*, or the bin's size), says why and turns **Delete Submodule** off (its work, and its clone when deleted with it).
- **Settings**: `ctrlgit.discard.moveToTrash`.
- **Uses**: `submodule.deinit`.
- **Tested by**:
  `crates/ctrlgit-core/tests/submodule_management.rs::submodule_delete__refuses_the_clone_of_a_linked_worktree_and_names_what_only_it_has`,
  `submodule_management.rs::submodule_delete__never_offers_the_clone_another_submodule_left`,
  `crates/ctrlgit-core/tests/submodule_management.rs::delete_removes_the_submodule_and_its_clone_only_when_asked`,
  `crates/ctrlgit-core/tests/bin_read.rs::submodule_delete__the_bin_read_checks_its_clone_with_its_work`,
  `crates/ctrlgit-ui/src/app/submodules.rs::submodule_delete__a_bin_read_that_failed_is_said_as_not_checked`,
  `crates/ctrlgit-ui/src/app/e2e_tests/bin_refusals.rs::submodule_delete__e2e_a_bin_that_would_not_keep_the_work_is_said_before_the_click`,
  `submodule_management.rs::deleting_a_submodule_with_gitmodules_changes_not_staged_is_refused_first`,
  `submodule_management.rs::deleting_a_submodules_clone_never_deletes_outside_its_modules_folder`,
  `submodule_management.rs::a_submodule_never_checked_out_is_deleted_too`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_delete_submodule_takes_it_out_and_stages_the_change`,
  `submodules.rs::e2e_deleting_a_submodule_set_to_ignore_its_changes_still_says_what_is_lost`,
  `crates/ctrlgit-core/tests/discard_to_trash.rs::submodule_delete__names_and_bins_an_embedded_repository_and_one_in_a_tracked_folder`,
  `crates/ctrlgit-core/tests/halfway.rs::submodule_delete__a_lock_stops_it_before_the_folder_is_emptied`.

Acceptance:

- [ ] **Delete Submodule** on a clean submodule removes its folder and its `.gitmodules` section, both staged, and
      keeps `.git/modules/<name>`.
- [ ] With **Also delete its clone** ticked, `.git/modules/<name>` goes too (to the bin when it is on).
- [ ] A submodule set to `ignore = dirty` with a changed file has the file named in the dialog.
- [ ] With `.gitmodules` changed and not staged, **Delete Submodule** is off and **Stage .gitmodules** runs `git add`
      of it.
- [ ] Deleting `lib[1]` leaves `lib1` and its work.
- [ ] A repository in a folder the submodule tracks, or embedded in it, is named in the dialog as its folder, and
      with the bin on goes there (its `.git`, or the embedded folder whole) before the folder is deleted.

### `submodule.push-first` — Push the submodule commits a push records

Before a push of this repository, checks that the submodule commits it records are on a remote of each submodule,
and asks before publishing commits nobody else can check out.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::unpushed_submodules(root, branch, remote) -> AppResult<Vec<UnpushedSubmodule>>`,
  then on *Push Submodules First* `ctrlgit_core::ops::push_submodules(root, submodules) -> AppResult<String>`.
- **Implemented in**: `CtrlGitApp::start_push` / `start_push_on`, `before_push`, `render_question`
  (`crates/ctrlgit-ui/src/app/submodule_push.rs`); `PromptModal::SubmodulesNotPushed`.
- **Entry points**: every push of this repository (`sync.push`, *Push To…*, *Force Push…*, a branch dropped on a
  remote one, *Commit and Push*, the head of a new pull request).
- **Offered when**: the commits pushed change a gitlink, HEAD is on a branch, and neither `push.recurseSubmodules` nor
  `submodule.recurse` is set (then git decides).
- **Asks**: **Submodule Commits Not Pushed**: each submodule with its commit (*<path>: commit <short> and <n> more*),
  the branch that holds it and where it pushes, those below it first; **Cancel (Esc)**, **Push Anyway**, **Push
  Submodules First** (off when a submodule has no single branch with its commit or no remote); a link to *Settings →
  Submodules & Worktrees → Submodules on Push*.
- **Reads**: every gitlink the commits the remote lacks change, a merge's only where it differs from every parent, as
  git: also one removed again within them, moved, or declared by no `.gitmodules` (a repository added with `git add`).
  Each is named by the `.gitmodules` of the commit that changes it and checked in the folder the working tree's
  `.gitmodules` (the index's, then `HEAD`'s, where the file is missing) gives that name, else at its path, else in the
  folder of its name. CtrlGit asks in two cases git passes: a removed submodule's folder left under another path than
  its name, and a gitlink of the history's root commit. One not checked out passes, and so does a path not in UTF-8
  or with a `:`. A partial clone with no trace of submodules that lacks the trees is not checked: reading them would
  download the history a commit at a time. Its commits are checked
  against its remote-tracking branches, in process with a git fallback; down every level whose own configuration
  leaves it to CtrlGit. Past 20 000 commits (a first push) only the paths a `.gitmodules` of those commits declares.
- **Plan**: per submodule, deepest first: the branch checked out pushed as *Push* does, or `git push` of another
  branch to its upstream or under its own name; then the push of this repository.
- **Thread**: background (the push's own thread, only when a push is asked).
- **Danger**: Confirm, because *Push Anyway* publishes commits that record submodule commits on no remote.
- **Undo**: not by Undo (a push).
- **After**: *Pushed submodule '<path>' (<branch>)*, then the push's own message; when the push of the branch then
  fails or is refused, *Pushed submodule …; not done: <the refusal>* (never *Nothing pushed*), red.
- **Refuses**: nothing is pushed while the question is open: *Nothing was pushed: commit <short> of submodule '<path>'
  is on no remote of the submodule*; a check that could not run: *Nothing was pushed: the submodules could not be
  checked before the push (<why>)*; a submodule's refused push is said as the submodule's (*Pushing a submodule
  failed*), never as this repository's.
- **Settings**: `push.recurseSubmodules` of the repository or `--global` (git's, set on *Settings → Submodules &
  Worktrees → Submodules on Push (push.recurseSubmodules)*).
- **Uses**: `sync.push`, `sync.force-push`.
- **Tested by**: `crates/ctrlgit-core/tests/reftable.rs::submodule_push_first__a_reftable_repository_is_checked_too`,
  `crates/ctrlgit-core/tests/submodule_push.rs::a_submodule_commit_no_remote_has_is_named_and_pushed_first_on_request`,
  `crates/ctrlgit-ui/src/app/submodule_push.rs::sync_push__a_refusal_after_the_submodules_were_pushed_says_what_was`,
  `submodule_push.rs::the_users_git_configuration_decides_instead`,
  `submodule_push.rs::a_commit_on_no_branch_is_named_and_nothing_is_pushed`,
  `submodule_push.rs::push_submodules_first_pushes_the_level_below_even_when_not_listed`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_a_push_whose_submodule_commit_is_on_no_remote_asks_first`,
  `submodules.rs::e2e_a_refused_submodule_push_is_never_taken_for_this_repositorys`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__a_branch_not_checked_out_that_records_a_submodule_is_checked`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__a_submodule_moved_since_the_pushed_commit_is_checked_in_its_folder`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__a_submodule_added_and_removed_in_the_pushed_commits_is_checked`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__the_only_submodule_added_and_removed_is_checked_too`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__a_submodule_moved_within_the_pushed_commits_is_one_check`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__a_repository_added_without_a_gitmodules_is_checked`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__each_commit_is_read_with_its_own_gitmodules`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__a_first_push_of_a_long_history_still_checks_its_submodules`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__a_gitmodules_missing_on_disk_is_read_from_the_index`,
  `crates/ctrlgit-core/tests/submodule_push.rs::submodule_push_first__a_treeless_clone_downloads_nothing_for_the_check`,
  `crates/ctrlgit-core/tests/submodule_push.rs::without_submodules_the_check_starts_no_git`.

Acceptance:

- [ ] A push whose commit records a submodule commit on no remote of the submodule pushes nothing and opens
      **Submodule Commits Not Pushed** naming the submodule and its short commit.
- [ ] **Push Submodules First** pushes the submodule's branch, then this repository's.
- [ ] **Push Anyway** pushes only this repository.
- [ ] With `push.recurseSubmodules=check` set, no question is asked and git decides.
- [ ] A commit on no branch of the submodule leaves **Push Submodules First** off.
- [ ] *Push To…* of `main`, which records a submodule commit no remote has, from a branch with no `.gitmodules` asks
      the question.
- [ ] A submodule moved with `git mv` and not committed yet is named at its new folder and pushed from there.
- [ ] A submodule added by a pushed commit and removed by a later one, its folder left there, asks the question when its
      commit is on no remote, as `git push --recurse-submodules=check` refuses it.
- [ ] A clone made with *Treeless*, pushed to a remote never fetched, starts no `git fetch` for the check.

### `submodule.recurse-on-clone` — Clone the submodules with the repository

Clones and checks out the submodules of a repository, and theirs, as part of its clone.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::CloneOptions { recurse_submodules, .. }.args()`, run by
  `ctrlgit_core::ops::clone_repository_with_progress`.
- **Implemented in**: `crates/ctrlgit-ui/src/modals/clone_repo.rs` (`CloneRepoModal::clone_options`).
- **Entry points**: the Repositories window's *Clone* tab, **Clone submodules too (--recurse-submodules)**.
- **Offered when**: always in the *Clone* tab, ticked by the setting when the window opens.
- **Plan**: `git clone --progress --recurse-submodules … -- <url> <folder>`.
- **Thread**: background (the clone, cancellable).
- **Danger**: None.
- **Undo**: not by Undo (a new folder).
- **Settings**: `ctrlgit.clone.recurseSubmodules` (default on).
- **Uses**: `repo.clone`.
- **Tested by**: `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::clone_and_selected_submodule_updates_use_local_repositories`,
  `crates/ctrlgit-core/tests/large_repos.rs::the_clone_options_are_the_flags_git_documents`.

Acceptance:

- [ ] With the box ticked, the clone runs `git clone --progress --recurse-submodules -- <url> <folder>` and the
      submodules are checked out.
- [ ] With `ctrlgit.clone.recurseSubmodules` off, the box opens unticked and the clone has no `--recurse-submodules`.

### `submodule.nested-repository` — A repository inside the repository

Shows a folder of the working tree that is a git repository of its own but not a submodule for what it is, with its
state and the ways on.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::read_nested_repository(root, path, trust) -> AppResult<NestedRepository>`; drawn
  by `app::nested_repos::render_nested_repository`.
- **Implemented in**: `CtrlGitApp::nested_panel_read`, `render_nested_repository`, `blocked_reason`
  (`crates/ctrlgit-ui/src/app/nested_repos.rs`); the list of changes marks it (`RepoState::working.nested_repositories`).
- **Entry points**: its row among the unstaged changes (repository icon, *Git repository*); selecting it opens its
  panel; its right-click menu.
- **Offered when**: an untracked folder of the list has a `.git` of its own.
- **Reads**: its branch, commit, number of uncommitted changes and remote, when selected and every 10 seconds while it
  stays selected and the window has the focus (never for the list); first its own settings, to see whether that read
  would run a command (a filter, `core.fsmonitor`, a `post-index-change` hook, a `hook.<name>.command`).
- **Thread**: background (`read_then`), one read at a time.
- **After**: the panel offers **Open Repository**, **Add as Submodule…**, **Add to .gitignore** and **Stage as
  Embedded Repository…** (`changes.stage`).
- **Refuses**: an untrusted one whose settings run commands is not read: its panel names the commands and *Add as
  Submodule…* and *Stage as Embedded Repository* are off with *Its own settings run commands: open it and trust it
  first, or reading this repository would run them*; one with no commit has them off with *It has no commit yet: open
  it and commit there first*.
- **Uses**: `submodule.open-nested`, `submodule.add-nested`, `changes.stage`, `changes.discard`, `repo.trust`.
- **Tested by**: `crates/ctrlgit-core/tests/nested_repositories.rs::the_refresh_marks_the_untracked_folders_that_are_repositories`,
  `nested_repositories.rs::the_panel_reads_what_git_says_inside_the_repository`,
  `nested_repositories.rs::a_nested_repository_runs_none_of_its_commands_until_trusted`,
  `crates/ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_selecting_a_nested_repository_runs_none_of_its_commands`,
  `changes.rs::e2e_a_nested_repository_with_no_commit_is_offered_nothing_git_refuses`,
  `crates/ctrlgit-ui/src/app/e2e_tests/submodules.rs::e2e_a_nested_repository_with_no_commit_has_its_menu_off_before_its_panel_is_read`.

Acceptance:

- [ ] A folder `nested/` with its own `.git` is listed once among the unstaged changes, with *Git repository*.
- [ ] Selecting it shows its branch, commit and number of uncommitted changes, read on a thread.
- [ ] An untrusted nested repository with `core.fsmonitor` set has none of its commands run, and its panel names
      them.
- [ ] One with no commit shows *Add as Submodule…* off with *It has no commit yet: open it and commit there first*.

### `submodule.open-nested` — Open a nested repository

Opens a nested repository in CtrlGit, in a tab of its own, to see and commit its changes.

- **Kind**: Operation
- **Function**: `CtrlGitApp::open_nested_repository(path)` (`crates/ctrlgit-ui/src/app/nested_repos.rs`), then
  `repo.open`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/nested_repos.rs` (`open_nested_repository`, `open_nested_pick`).
- **Entry points**: **Open Repository** in its panel and its right-click menu; the command palette (asks which).
- **Commands**: `PaletteCommand::OpenNestedRepository`
- **Offered when**: the list of changes has a nested repository (palette: *No folder of the changes is a Git
  repository of its own*).
- **Plan**: none (the open is `repo.open`, which asks about trust when its settings run commands).
- **Thread**: as `repo.open`.
- **Danger**: None.
- **Undo**: not needed.
- **Uses**: `repo.open`, `repo.trust`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_a_nested_repository_is_listed_as_one_and_opened_staged_or_added_as_a_submodule`,
  `changes.rs::e2e_a_nested_worktree_with_settings_of_its_own_asks_before_it_opens`.

Acceptance:

- [ ] *Git: Open Nested Repository…* lists `nested` with the detail *Git repository* and opens it in a tab.
- [ ] Without a nested repository, the command is dimmed with *No folder of the changes is a Git repository of its
      own*.

### `submodule.add-nested` — Add a nested repository as a submodule

Turns a repository already inside the working tree into a submodule, without cloning it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::read_nested_repository(root, path, trust)`, then `ops::add_submodule` (as
  `submodule.add`) with the URL from `NestedRepository::submodule_url(root)`.
- **Implemented in**: `CtrlGitApp::add_nested_as_submodule_in` (`crates/ctrlgit-ui/src/app/nested_repos.rs`); the
  dialog `PromptModal::AddSubmodule` with `existing`.
- **Entry points**: **Add as Submodule…** in its panel and its right-click menu; the command palette (asks which).
- **Commands**: `PaletteCommand::AddNestedAsSubmodule`
- **Offered when**: a nested repository is listed (palette: *No folder of the changes is a Git repository of its
  own*); off when it has no commit or runs commands untrusted (`submodule.nested-repository`).
- **Asks**: *Add Submodule*, filled: the URL of its remote (a relative path made absolute), the path fixed to its
  folder, the branch empty; it says *Add the repository already in '<path>' as a submodule: git adds it as it is (no
  clone), …*; with no remote: *It has no remote: type the URL clones of this repository will fetch it from, and push
  it there.*
- **Reads**: the nested repository, on a thread.
- **Plan**: `git submodule add [-b <branch>] -- <url> <path>` (with `-c protocol.file.allow=always` for a local URL).
- **Thread**: background (the read with `read_then`, the add on the job queue).
- **Danger**: None.
- **Undo**: not by Undo: staged, to commit or to delete with `submodule.delete`.
- **After**: *Submodule '<path>' added successfully*.
- **Refuses**: untrusted with commands: *Not added as a submodule: <which commands> (open it and trust it first)*; no
  commit: *It has no commit yet: git adds a submodule only at a commit. Open it and commit there first.* with **Add
  Submodule** off; a failed read: *Could not add it as a submodule: <error>*.
- **Uses**: `submodule.add`, `submodule.nested-repository`.
- **Tested by**: `crates/ctrlgit-core/tests/nested_repositories.rs::adding_a_nested_repository_as_a_submodule_keeps_it_where_it_is`,
  `nested_repositories.rs::a_relative_remote_is_made_absolute_for_the_submodule`,
  `crates/ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_a_nested_repository_is_listed_as_one_and_opened_staged_or_added_as_a_submodule`.

Acceptance:

- [ ] **Add as Submodule…** on `nested` with remote `../lib.git` opens *Add Submodule* with the URL made absolute and
      the path `nested`, not editable.
- [ ] Adding it keeps the folder's files and history where they are and adds a `.gitmodules` section.
- [ ] A nested repository with no commit has **Add Submodule** off.
