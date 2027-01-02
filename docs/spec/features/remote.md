# Remotes

Adding, renaming and removing remotes, changing their URLs, copying a URL, fetching one remote and pruning the remote
branches a remote no longer has. The guide barely documents these (the REMOTE section is named in [§1 Workbench
Overview](../../USER_GUIDE.md#1-workbench-overview), the prune in *Auto-Prune*): the cards take the behavior from the
code, `crates/ctrlgit-core/src/ops/remote.rs` and the REMOTE section of `crates/ctrlgit-ui/src/sidebar/mod.rs`.

### `remote.add` — Add a remote

Adds a remote by name and URL, so its branches can be fetched and pushed to.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::add_remote(root, name, url) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::open_add_remote` (`crates/ctrlgit-ui/src/app.rs`), `PromptModal::AddRemote`
  (`app/prompt_modal.rs`).
- **Entry points**: **Add remote...** in the REMOTE title's menu; **Add** beside *No remotes configured.*; the palette.
- **Commands**: `PaletteCommand::AddRemote` (*Git: Add Remote…*).
- **Asks**: **Add Remote**: *Add a remote repository to track and sync branches.*, **Remote name:** (*origin* when the
  repository has no remote, else empty), **Remote URL:**, **Add Remote** (off while a field is empty) or *Cancel*.
- **Plan**: `git remote add <name> <url>`.
- **Thread**: background, queued (*Adding remote '<name>'*).
- **Danger**: None.
- **Undo**: not undone; `remote.remove`.
- **After**: *Added remote '<name>'*; the remote shows in REMOTE, and the palette's remote commands become available.
- **Refuses**: palette: "Open a repository first". Core, said as *Error adding remote: <message>*: *Remote name cannot
  be empty*, *Invalid remote name: '<name>'* (a name starting with `-` or with a space, tab or newline), *Remote URL
  cannot be empty*; git's *remote <name> already exists*.
- **Uses**: `sync.fetch`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_remote_management_in_sidebar_and_modals`,
  `crates/ctrlgit-core/tests/test_repo.rs::test_remote_crud_operations`.

Acceptance:

- [ ] In a repository without remotes the dialog opens with *origin* in **Remote name:**.
- [ ] Name `upstream`, URL `../up.git`, **Add Remote** runs `git remote add upstream ../up.git` and the status says
      *Added remote 'upstream'*.
- [ ] With an empty URL **Add Remote** stays off.
- [ ] A name `-x` is refused with *Error adding remote: Invalid remote name: '-x'*.

### `remote.rename` — Rename a remote

Gives a remote another name; its remote branches and the upstreams that name it follow.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::rename_remote(root, old, new) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::open_rename_remote` (`crates/ctrlgit-ui/src/app.rs`), `PromptModal::RenameRemote`,
  follow-up `JobFollowUp::RenameRemote` (remote branches hidden in the graph stay hidden under the new name).
- **Entry points**: **Rename Remote...** in a remote's menu in REMOTE.
- **Asks**: **Rename Remote**: *Rename remote '<old>' to a new name*, **New name:** (the old one, selected), **Rename
  Remote** (off while empty or unchanged) or *Cancel*.
- **Plan**: `git remote rename <old> <new>` (git renames its remote branches and the upstreams that name it).
- **Thread**: background, queued (*Renaming remote '<old>'*).
- **Danger**: None.
- **Undo**: not undone; rename it back.
- **After**: *Renamed remote '<old>' to '<new>'*; failure *Error renaming remote: <message>*.
- **Tested by**: `crates/ctrlgit-core/tests/test_repo.rs::test_remote_crud_operations`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_a_renamed_remote_keeps_its_hidden_branches_hidden`,
  `remotes.rs::e2e_remote_management_in_sidebar_and_modals`.
- **Differs**: no palette command renames a remote, while the feature-completeness skill wants one for a menu action
  (`crates/ctrlgit-ui/src/modals/command_palette.rs`).

Acceptance:

- [ ] Renaming `origin` to `main-remote` runs `git remote rename origin main-remote` and the status says *Renamed remote
      'origin' to 'main-remote'*.
- [ ] Afterwards the branch's upstream reads `main-remote/<b>`.
- [ ] A remote branch hidden before the rename is still hidden after it.

### `remote.remove` — Remove a remote

Removes a remote and its remote branches from this repository; local branches stay.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::remove_remote(root, name) -> AppResult<()>`; what only its branches have:
  `ctrlgit_core::ops::commits_only_a_remote_has(root, name) -> AppResult<CommitsLeft>`, of those its
  `remote.<name>.fetch` puts under `refs/remotes/`, which are those git deletes (but for one another
  remote writes too, or a negative refspec leaves out: git keeps it, and it is counted)
- **Implemented in**: `CtrlGitApp::open_remove_remote` (`crates/ctrlgit-ui/src/app.rs`),
  `PromptModal::RemoveRemoteConfirm` (`app/prompt_modal.rs`).
- **Entry points**: **Remove Remote...** in a remote's menu in REMOTE.
- **Asks**: *Remove remote '<name>'?*, *This will remove the remote configuration and all remote-tracking branches
  (refs/remotes/<name>/\*) from your local repository.* and *Commits on your local branches will not be affected.*;
  *Cancel* (focused) or **Remove '<name>'**. What only its remote branches have, read on a thread while the question is
  open: *2 commits are in no other branch or tag, the last <hash> <subject>. …*, or *No commit is left without a name.*
  The buttons are on meanwhile, and stay where they are when the answer comes.
- **Plan**: `git remote remove <name>`.
- **Thread**: background, queued (*Removing remote '<name>'*).
- **Danger**: Confirm, because its remote branches go and the branches tracking them lose their upstream.
- **Undo**: not undone; `remote.add` and `sync.fetch` bring it back.
- **After**: *Removed remote '<name>'*; failure *Error removing remote: <message>*.
- **Tested by**:
  `crates/ctrlgit-core/tests/left_behind.rs::remote_remove__the_commits_only_its_branches_have_are_counted`,
  `left_behind.rs::remote_remove__the_branches_counted_are_those_git_deletes`,
  `crates/ctrlgit-ui/src/app/e2e_tests/names_left.rs::remote_remove__e2e_says_the_commits_only_its_branches_have`,
  `crates/ctrlgit-core/tests/test_repo.rs::test_remote_crud_operations`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_remote_management_in_sidebar_and_modals`.
- **Differs**: no palette command removes a remote (`crates/ctrlgit-ui/src/modals/command_palette.rs`).

Acceptance:

- [ ] *Remove Remote...* on `upstream` asks first; **Remove 'upstream'** runs `git remote remove upstream`.
- [ ] Afterwards no `refs/remotes/upstream/*` is left and local branches are where they were.
- [ ] *Cancel* keeps the remote.

### `remote.edit-url` — Change a remote's URLs

Changes the address a remote fetches from and, when it has one of its own, the one it pushes to.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::set_remote_url(root, name, url, push_url) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::open_edit_remote_url` (`crates/ctrlgit-ui/src/app.rs`; the URLs come from the
  repository's last refresh, no git call), `PromptModal::EditRemoteUrl` (`app/prompt_modal.rs`).
- **Entry points**: **Edit Remote URL...** in a remote's menu in REMOTE; the command palette, *Git: Edit Remote
  URL…*, which asks which remote (its fetch URL beside each) and opens the same dialog.
- **Commands**: `PaletteCommand::EditRemoteUrl`
- **Offered when**: the repository has a remote; the palette's command is dimmed with *This repository has no remote*
  otherwise.
- **Asks**: **Edit Remote URL**: *Change repository URL for remote '<name>'*, **Fetch URL:**, *Use separate Push URL*
  (ticked when the remote has a push URL of its own), **Push URL:**, **Save Changes** (off while a shown field is
  empty) or *Cancel*.
- **Plan**: `git remote set-url <name> <url>`, then `git config --local -z --list` to read the repository's
  `remote.<name>.pushurl` entries. Without a push URL of its own (*Use separate Push URL* unticked, or the fetch URL
  typed there), `git config --local --unset-all remote.<name>.pushurl` when there is one: git then pushes to the fetch
  URL. With another push URL: nothing when it is already one of them (several stay several); else `git config --local
  --unset-all remote.<name>.pushurl` when there are any, and `git remote set-url --push <name> <push url>` (the dialog
  shows one push URL; git refuses `set-url --push` over several).
- **Thread**: background, queued (*Updating remote '<name>' URL*).
- **Danger**: None.
- **Undo**: not undone; edit it again.
- **After**: *Updated URL for remote '<name>'*; failure *Error updating URL: <message>*.
- **Refuses**: *Remote URL cannot be empty*.
- **Tested by**: `crates/ctrlgit-core/tests/test_repo.rs::test_remote_crud_operations`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_remote_management_in_sidebar_and_modals`,
  `crates/ctrlgit-core/tests/remote_urls.rs` (`remote_edit_url__without_a_push_url_the_old_ones_are_removed`,
  `remote_edit_url__a_push_url_equal_to_the_fetch_url_removes_the_old_ones`,
  `remote_edit_url__a_separate_push_url_replaces_the_old_one`, `remote_edit_url__a_remote_without_a_push_url_keeps_none`,
  `remote_edit_url__a_push_url_kept_as_it_was_leaves_several_in_place`),
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::remote_edit_url__e2e_the_palette_edits_a_remote_and_unticking_drops_its_push_url`.

Acceptance:

- [ ] A new fetch URL runs `git remote set-url origin <url>` and `git remote get-url origin` returns it.
- [ ] Ticking *Use separate Push URL* with another address also runs `git remote set-url --push origin <push url>`.
- [ ] A remote with a push URL of its own opens with the box ticked and both URLs filled.
- [ ] With an empty **Fetch URL:** **Save Changes** stays off.
- [ ] Unticking *Use separate Push URL* on a remote with two `pushurl` entries removes both: `git remote get-url
      --push origin` gives the fetch URL. The fetch URL typed as the push URL does the same.
- [ ] *Git: Edit Remote URL…* lists the remotes and opens **Edit Remote URL** on the one chosen; with no remote it is
      dimmed with *This repository has no remote*.

### `remote.copy-url` — Copy a remote's URL

Puts a remote's fetch URL on the clipboard.

- **Kind**: Operation
- **Function**: `egui::Context::copy_text` in the remote's menu (`crates/ctrlgit-ui/src/sidebar/mod.rs`).
- **Entry points**: **Copy Remote URL** in a remote's menu in REMOTE, shown when the remote has a fetch URL.
- **Plan**: none: the fetch URL read at the last refresh goes to the clipboard.
- **Thread**: window; no git call.
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: the clipboard holds the fetch URL; no status message.
- **Tested by**: *none*

Acceptance:

- [ ] *Copy Remote URL* on `origin` puts its fetch URL, not its push URL, on the clipboard.
- [ ] A remote without a fetch URL does not offer the entry.
- [ ] No git command runs.

### `remote.fetch` — Fetch one remote

Fetches one remote only.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::fetch_remote_named(root, name, prune) -> AppResult<NotEntered>`
- **Implemented in**: `CtrlGitApp::fetch_remote_named` (`crates/ctrlgit-ui/src/app.rs`).
- **Entry points**: **Fetch '<name>'** in a remote's menu in REMOTE.
- **Plan**: `git fetch [--prune] <name>`, `--prune` while `ctrlgit.fetch.autoPrune` is on; then the submodules, as
  `sync.fetch`.
- **Thread**: background, queued (*Fetching remote '<name>'*); cancellable.
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: *Fetched remote '<name>'*; failure *Error fetching remote '<name>': <message>*.
- **Settings**: `ctrlgit.fetch.autoPrune`.
- **Uses**: `sync.fetch`, `account.credential-prompt`, `ssh.passphrase-prompt`, `ssh.known-host-prompt`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_remote_management_in_sidebar_and_modals`.

Acceptance:

- [ ] *Fetch 'upstream'* runs `git fetch --prune upstream` with auto-prune on, `git fetch upstream` with it off.
- [ ] The status says *Fetched remote 'upstream'*.
- [ ] Only `refs/remotes/upstream/*` change.

### `remote.prune` — Prune stale remote branches

Removes the remote branches whose branch the remote no longer has, for one remote or for all.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::prune_remote(root, name) -> AppResult<String>`,
  `ops::prune_all_remotes(root) -> AppResult<String>`.
- **Implemented in**: `CtrlGitApp::prune_remote_named` and `prune_all_remotes` (`crates/ctrlgit-ui/src/app.rs`).
- **Entry points**: **Prune Stale Branches ('<name>')** in a remote's menu in REMOTE; the palette for all remotes.
- **Commands**: `PaletteCommand::PruneRemotes` (*Git: Prune All Remotes*).
- **Plan**: `git remote prune <name>`; all: one `git remote prune <remote> <remote>…`. For a remote that also fetches tags,
  notes or branches of this repository, which that would delete: `git remote prune --dry-run <name>`, then `git update-ref
  --no-deref --stdin` for those it names where that remote writes under `refs/remotes/`: never a branch of another remote.
- **Thread**: background, queued (*Pruning remote '<name>'*, *Pruning all remotes*); cancellable.
- **Danger**: None, so it does not ask, as `git remote prune` does not: only remote branches the remote no longer has
  go; local branches are kept (they show *GONE*).
- **Undo**: not undone; nothing to bring back that the remote still has.
- **After**: how many went and which (interface review 0.33, B4): *Pruned 1 stale branch of '<name>': <remote>/<b>*,
  *Pruned N stale branches of '<name>': <a>, <b>*, or *Nothing to prune: every remote branch of '<name>' listed here
  is still on it*; all: *No stale remote branches to prune*, *Pruned 1 stale remote branch* or *Pruned N stale remote
  branches*.
- **Refuses**: palette: "This repository has no remote". *No remote is configured*; *Error pruning remote '<name>':
  <message>*, *Error pruning remotes: <message>*.
- **Uses**: `branch.tracking-status`, `branch.clean-up`.
- **Tested by**: `crates/ctrlgit-core/tests/fetch_keeps_what_is_only_here.rs::remote_prune__sync_fetch__a_mirror_takes_no_branch_of_another_remote`,
  `crates/ctrlgit-core/tests/test_repo.rs::test_remote_crud_operations`,
  `crates/ctrlgit-core/tests/test_push_ops.rs::auto_prune_removes_the_remote_branches_deleted_on_the_remote_and_only_when_asked`,
  `crates/ctrlgit-ui/src/app.rs::remote_prune__says_how_many_branches_went_and_which`,
  `crates/ctrlgit-core/tests/fetch_keeps_what_is_only_here.rs::remote_prune__takes_the_stale_branches_of_a_remote_that_fetches_tags`,
  `crates/ctrlgit-core/tests/fetch_keeps_what_is_only_here.rs::remote_prune__moves_no_branch_of_this_repository`.

Acceptance:

- [ ] After a branch is deleted on `origin`, *Prune Stale Branches ('origin')* removes `refs/remotes/origin/<b>` with
      `git remote prune origin`.
- [ ] With nothing stale the status says *Nothing to prune: every remote branch of 'origin' listed here is still on
      it*; with two, *Pruned 2 stale branches of 'origin': origin/a, origin/b*.
- [ ] On a remote with `+refs/tags/*:refs/tags/*` among its fetch settings it takes the stale branches and no tag.
- [ ] *Git: Prune All Remotes* with nothing stale says *No stale remote branches to prune*.
- [ ] Without a remote *Git: Prune All Remotes* is dimmed with "This repository has no remote".
- [ ] On a remote that fetches `+refs/*:refs/*` beside `origin`, it takes no branch of `origin`.
