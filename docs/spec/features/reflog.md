# Reflog and lost commits

The Reflog Explorer: where `HEAD` or a branch pointed, when and who moved it, and the actions on each entry (check it
out, give it a branch, reset to it, export it, copy it, show it in the graph); and the lost commits, commits nothing
points to any more, such as dropped stashes, with **Restore to Stash List**. The guide describes them in
[§16 Reflog Explorer](../../USER_GUIDE.md#16-reflog-explorer) and
[Lost commits and dropped stashes](../../USER_GUIDE.md#lost-commits-and-dropped-stashes). The entry actions run the
same code as the graph's: their cards are in the branch, reset and patch areas, named here.

### `reflog.show` — Reflog Explorer

A view, in place of the graph, of a ref's reflog: each time `HEAD` or a branch moved, when, by whom, and why, to find a
commit a reset, an amend or a rebase left behind.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::read_reflog(root: &str, target_ref: Option<&str>, max_count: usize) ->
  AppResult<Vec<ReflogEntry>>` (`crates/ctrlgit-core/src/ops/history.rs`), parsed by `parse_reflog`
  (`git/parse.rs`); the view `CtrlGitApp::render_reflog_view` (`crates/ctrlgit-ui/src/app/reflog_view.rs`).
- **Implemented in**: `load_reflog_if_needed`, `show_reflog_entries` (`app/reflog_view.rs`); the palette arm in
  `app/actions.rs`; `Ctrl+H` in `app/shortcuts.rs`.
- **Entry points**: the **Reflog** tab of the top bar (tooltip *Reflog Explorer (Ctrl+H)*); *View → Reflog Explorer*
  (ticked while shown); `Ctrl+H` (`Shortcut::Reflog`, *Reflog Explorer* on the Keyboard Shortcuts page), which goes back to the
  graph when the Reflog is shown; the palette. One name everywhere: *Reflog Explorer* (interface review 0.33, X11). In the view: `↑`/`↓` select an entry, a click shows
  its commit in the inspector, `Enter` or a double-click shows it in the graph (`reflog.view-in-graph`), right-click
  for the entry's actions; *Filter reflog...*; the refresh button (*Reload Reflog*).
- **Commands**: `PaletteCommand::OpenReflog` (*View: Open Reflog Explorer*).
- **Offered when**: a repository is open; `Ctrl+H` does nothing behind a dialog, the palette or a menu.
- **Plan**: `git reflog show --date=unix -n 1000 --format=%gd%x00%h%x00%H%x00%gs%x00%gn%x00 <ref> --`.
- **Thread**: *background* (`read_then`); read again only when the ref picked, `HEAD`, the branch or the branch's tip
  changed, so it follows commits, checkouts and resets as they happen; an answer for another key is dropped. The list
  is virtualized. At most 1 000 entries; the list does not say when it is cut there.
- **After**: columns *SELECTOR* (`HEAD@{2}`), *ACTION* (a coloured badge: commit, checkout, merge, rebase, reset,
  cherry-pick, pull…), *COMMIT* (short hash), *MESSAGE*, *TIME* (the reflog's own time, as an age: *3 days ago*),
  *AUTHOR* (the reflog's identity, who moved the ref); *N entries*. The filter matches the selector, action, message,
  hash and author, ignoring case. The ref picked and the filter are kept per repository tab.
- **Refuses**: the palette: *Open a repository first*. *No reflog entries found for this reference.*; *No reflog entries
  match the current filter.*; *Failed to load reflog: <error>*.
- **Uses**: `reflog.ref-picker`, `reflog.view-in-graph`, `reflog.checkout`, `reflog.create-branch`, `reflog.reset`,
  `reflog.export`, `reflog.copy`, `graph.select-commit`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_reflog_explorer`,
  `e2e_tests/rewrite.rs::e2e_clicks_read_git_on_a_thread`,
  `e2e_tests/graph.rs::e2e_the_reflog_list_follows_an_arrow_key_held_down`,
  `e2e_tests/rewrite.rs::e2e_undo_reflog_and_settings_keys_wait_for_a_dialog`,
  `crates/ctrlgit-core/tests/test_repo.rs::test_read_reflog_parsing_and_execution`,
  `test_repo.rs::the_reflog_shows_when_the_reference_moved_not_when_the_commit_was_made`.

Acceptance:

- [ ] The palette's *View: Open Reflog Explorer* shows the Reflog with *Reflog Explorer*, *Ref:*, *Filter:* and
      `HEAD@{0}`.
- [ ] The reflog is read on a thread: right after opening, no entry and one read pending; then the entries.
- [ ] The filter `initial` hides the entry *feature commit*.
- [ ] A commit made with an old author date shows the time of the move, not of the commit; the latest action of a
      checkout is *checkout*.
- [ ] `Ctrl+H` behind a dialog changes nothing; once it is closed, `Ctrl+H` opens the Reflog, and again goes back to
      the graph.
- [ ] Holding `↓` on more than 80 entries reaches `HEAD@{59}` with the row in view.

### `reflog.ref-picker` — Choose the reflog shown

The **Ref:** picker of the Reflog Explorer: whose reflog the list shows, or the lost commits.

- **Kind**: View
- **Function**: the `reflog_ref_combo` box of `render_reflog_view` (`crates/ctrlgit-ui/src/app/reflog_view.rs`).
- **Implemented in**: `render_reflog_view`, `load_reflog_if_needed` (`app/reflog_view.rs`).
- **Entry points**: **Ref:** in the Reflog's bar: *HEAD (Global)*, *Lost Commits (unreachable)*, then every local
  branch.
- **Thread**: choosing reads the reflog on a thread (`reflog.show`); choosing a ref stops a lost-commits search.
- **After**: the list shows that ref's reflog, or the lost commits (`reflog.lost-commits`); kept per repository tab.
- **Uses**: `reflog.show`, `reflog.lost-commits`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/repos.rs::e2e_each_repository_keeps_its_own_searches_drafts_and_comparison`.

Acceptance:

- [ ] The picker lists *HEAD (Global)*, *Lost Commits (unreachable)* and each local branch.
- [ ] Picking `main` in one repository tab leaves `HEAD` in another, and `main` again on the way back.
- [ ] Picking `main` lists the reflog of `main`.

### `reflog.view-in-graph` — Show a reflog entry in the graph

Leaves the Reflog for the graph with the entry's commit selected and scrolled to.

- **Kind**: View
- **Function**: none in the core.
- **Implemented in**: the `ReflogAction::ViewInGraph` and `ShowGraphFrom` arms
  (`crates/ctrlgit-ui/src/app/reflog_view.rs`); `show_in_graph` (`app/graph_jump.rs`).
- **Entry points**: *View in Commit Graph* in an entry's menu; double-click; `Enter` on the selected entry. *Show Graph
  From Here* in the menu, of a lost commit too.
- **Offered when**: a reflog entry; of a lost commit only *Show Graph From Here*.
- **After**: the **Graph** tab, the commit selected and scrolled to; a commit not loaded yet is loaded up to it, and one
  too far down or that no branch has is shown with what comes before it (`graph.load-more`, `graph.from-commit`).
- **Refuses**: a double-click on a lost commit: *A lost commit is not in the graph: right-click it and Create Branch at
  this Entry… to bring it back*.
- **Uses**: `graph.select-commit`, `graph.load-more`, `graph.from-commit`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/graph_jump.rs::graph_load_more__a_reflog_entry_brings_the_graph_to_its_commit`

Acceptance:

- [ ] A double-click on `HEAD@{1}` shows the graph with its commit selected.
- [ ] `Enter` on the selected entry does the same.
- [ ] A lost commit's menu has no *View in Commit Graph*; its double-click says why.

### `reflog.checkout` — Check out a reflog entry

Checks out the entry's commit, leaving `HEAD` detached, to look at the repository as it was.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::checkout(root, ref_name) -> AppResult<String>` (`crates/ctrlgit-core/src/ops/branch.rs`),
  or its autostash form.
- **Implemented in**: `CtrlGitApp::checkout_branch` (`app.rs`), as `branch.checkout`.
- **Entry points**: *Check Out Commit (Detached HEAD)* in an entry's menu, of the reflog or of a lost commit (hover
  *Check out <short>, with no branch*).
- **Plan**: `git checkout <hash>`, with git's autostash when `ctrlgit.checkout.autostash` is on.
- **Thread**: *background*, queued in the repository (*Checking out '<hash>'*).
- **Danger**: None: uncommitted changes are carried or git refuses.
- **Undo**: `undo.undo` (*Undid branch checkout*).
- **After**: *Checked out '<hash>'*; `HEAD` detached on the commit.
- **Refuses**: *Checkout failed: <git's message>*.
- **Settings**: `ctrlgit.checkout.autostash`.
- **Uses**: `branch.checkout`, `undo.undo`.
- **Tested by**: *none* (from the reflog).

Acceptance:

- [ ] *Check Out Commit (Detached HEAD)* on `HEAD@{1}` runs `git checkout <full hash>` and leaves `HEAD` detached there.
- [ ] `Ctrl+Z` after it goes back to the branch, *Undid branch checkout*.
- [ ] With conflicting uncommitted changes and autostash off, git's refusal is shown and nothing moves.

### `reflog.create-branch` — Create a branch at a reflog entry

Gives an entry's commit, or a lost commit, a branch again, and checks it out.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::create_branch(root, name, at, true)` (`crates/ctrlgit-core/src/ops/branch.rs`).
- **Implemented in**: `PromptModal::CreateBranch` (`app/prompt_modal.rs`), `create_branch_job` (`app.rs`), as
  `branch.create`.
- **Entry points**: *Create Branch at this Entry...* in an entry's menu.
- **Asks**: *Create Branch*: *Create new branch starting at <short>*, *Branch name:* (empty); **Create & Checkout**.
- **Plan**: `git checkout -b <name> <hash>`.
- **Thread**: *background*, queued in the repository (*Creating '<name>'*).
- **Danger**: None.
- **Undo**: `undo.undo` takes back the checkout; the branch stays.
- **After**: *Created and checked out '<name>'*. A lost commit leaves the lost list as soon as the dialog opens, also
  when the dialog is cancelled; **Reload** lists it again.
- **Refuses**: git's refusal of the name, as `branch.create`.
- **Uses**: `branch.create`.
- **Tested by**: *none* (from the reflog).

Acceptance:

- [ ] *Create Branch at this Entry...* on a lost commit with `rescued` runs `git checkout -b rescued <hash>`; the
      branch is checked out at the lost commit.
- [ ] The dialog says *Create new branch starting at <short>*; **Create & Checkout** is the button.
- [ ] A taken name is refused with git's message and nothing changes.

### `reflog.reset` — Reset the current branch to a reflog entry

Moves the current branch back (or forward) to where an entry says it was, soft, mixed or hard.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::reset(root, hash, mode) -> AppResult<()>` (`crates/ctrlgit-core/src/ops/replay.rs`)
  for soft and mixed; `hard_reset_asked` / `hard_reset_unasked` for hard.
- **Implemented in**: the `ReflogAction` reset arms (`app/reflog_view.rs`), the same as the graph's
  `GraphAction::Reset` (`app/graph_tab.rs`) and `request_destructive(DestructiveAction::HardReset { hash })`.
- **Entry points**: *Reset '<branch>' to This Entry* in an entry's menu: *Soft Reset (Keep Changes Staged)*, *Mixed
  Reset (Keep Changes Unstaged)*, *Hard Reset (Discard Changes)…*; greyed with *HEAD is detached: check out a branch to
  reset it* when no branch is checked out and no operation is stopped.
- **Asks**: hard only: what it throws away is read first (*Checking what the reset throws away…*), then *Hard reset the
  current branch to <short>? The branch, the staged changes and the files become that commit's: uncommitted changes are
  thrown away, and the commits after it leave the branch. Undo puts those commits back, not the changes thrown away.*;
  **Hard Reset**.
- **Plan**: `git reset --soft <hash>`, `git reset --mixed <hash>`, `git -c submodule.recurse=false reset --hard <hash>`.
- **Thread**: *background*, queued in the repository (*Resetting*).
- **Danger**: soft and mixed: None (the changes stay). Hard: Destructive, because the uncommitted changes are thrown
  away; confirmed unless `ctrlgit.confirm.hardReset` is off, then refused when it would throw something away.
- **Undo**: `undo.undo` (*Undid the reset*); the changes a hard reset threw away do not come back.
- **After**: *Reset (soft) to <short>*, *Reset (mixed) to <short>*, *Reset (hard) to <short>*.
- **Refuses**: *Reset failed: <error>*.
- **Settings**: `ctrlgit.confirm.hardReset`.
- **Uses**: `reset.to-commit`, `undo.undo`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/rewrite.rs::e2e_hard_reset_from_the_reflog_asks_the_same_question`.

Acceptance:

- [ ] *Hard Reset (Discard Changes)…* on the entry of `HEAD~1` opens the same question as the graph's,
      listing `dir/b.txt` as thrown away.
- [ ] **Hard Reset** moves `HEAD` to that commit and the changed file goes to the bin.
- [ ] *Soft Reset* runs `git reset --soft <hash>` without asking and says *Reset (soft) to <short>*.
- [ ] `Ctrl+Z` after a reset says *Undid the reset* and puts the branch back.

### `reflog.export` — Export a reflog entry as a patch or an archive

Saves the entry's commit as a patch file, or its files as an archive.

- **Kind**: Operation
- **Function**: the export of `patch.export` and `patch.export-archive`.
- **Implemented in**: `open_export_commit_patch_prompt(&hash, "reflog entry")` and `open_export_archive_prompt(&hash)`
  (`app.rs`).
- **Entry points**: *Export Entry as Patch...* and *Export Entry as Archive...* in an entry's menu (lost commits too).
- **Asks**: *Export Patch*, the file `<repo>/<short>-reflog-entry.patch`; *Export Archive*,
  `<repo>/<repo name>-<hash>.zip`.
- **Plan**: as `patch.export` and `patch.export-archive`.
- **Thread**: *background*, as those cards.
- **Danger**: None (it writes a new file; an existing one as those cards say).
- **Undo**: none; delete the file.
- **Uses**: `patch.export`, `patch.export-archive`.
- **Tested by**: *none* (from the reflog).

Acceptance:

- [ ] *Export Entry as Patch...* proposes `<short>-reflog-entry.patch` in the repository's folder.
- [ ] *Export Entry as Archive...* proposes `<repo name>-<hash>.zip`.
- [ ] The *Export Patch* window describes the entry as *Commit <short> (reflog entry)*.

### `reflog.copy` — Copy a reflog entry's hash or selector

Copies the entry's full commit hash, or its selector (`HEAD@{2}`), to the clipboard.

- **Kind**: View
- **Function**: none in the core.
- **Implemented in**: the `ReflogAction` copy arms (`app/reflog_view.rs`).
- **Entry points**: *Copy Commit Hash*, *Copy Reflog Selector* (not on a lost commit) in an entry's menu.
- **After**: *Copied the commit hash: <hash>*; *Copied the reflog selector: HEAD@{2}*.
- **Tested by**: *none*

Acceptance:

- [ ] *Copy Reflog Selector* on the third entry of `HEAD` puts `HEAD@{2}` on the clipboard and says *Copied the
      reflog selector: HEAD@{2}*.
- [ ] *Copy Commit Hash* puts the 40-character hash on the clipboard.
- [ ] A lost commit's menu has no *Copy Reflog Selector*.

### `reflog.lost-commits` — Lost commits and dropped stashes

Lists the commits nothing points to any more (no branch, tag, stash or reflog), such as dropped stashes and the
commits of a branch deleted once its reflog expired, so they can be brought back before `git gc` deletes them.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::lost_commits(root: &str, cancel: &AtomicBool) -> AppResult<LostSearch>`
  (`crates/ctrlgit-core/src/ops/lost.rs`).
- **Implemented in**: `find_lost_commits`, `load_lost_commits_if_needed`, `poll_lost_commits`, `stop_lost_search`,
  `lost_entries` (`crates/ctrlgit-ui/src/app/reflog_view.rs`).
- **Entry points**: *Lost Commits (unreachable)* in the Reflog's picker; **Find dropped stashes** at the bottom of the
  sidebar's STASHES section; the palette. In the list: a click shows the commit in the inspector; **Cancel** beside the
  spinner; the refresh button searches again; the menu: *Restore to Stash List* (`reflog.restore-stash`), *Checkout
  Commit* (`reflog.checkout`), *Create Branch at this Entry...* (`reflog.create-branch`), the resets
  (`reflog.reset`), the exports (`reflog.export`), *Copy Commit Hash*.
- **Commands**: `PaletteCommand::FindLostCommits` (*Git: Find Lost Commits and Dropped Stashes*).
- **Offered when**: a repository is open.
- **Plan**: `git fsck --connectivity-only --no-progress --dangling` (the *dangling commit* lines, and the commits of
  the *dangling tag* ones: an annotated tag deleted, read with two `git cat-file`); one `git log --no-walk=unsorted
  --stdin --format=%H%x00%P%x00%an%x00%at%x00%s%x00` with the hashes on standard input; for those that look like a
  stash (a message *WIP on …:* or *On …:* and two parents or more), the same for their second parents (a stash's is
  *index on …*).
- **Thread**: *background* (`ctrlgit-lost-commits`), only when asked, never again by itself; **Cancel**, and another
  repository shown, stop `git fsck` (not the `git log` after it). No cap; the list is virtualized.
- **After**: newest first; columns *STATE* (*lost*), *KIND* (*stash*, *commit*, or *tag*: the message then ends with
  *(deleted tag '<t>': git tag <t> <id> brings it back)*), commit, message, time (the commit's), author; *N lost*.
  Status *Found 1 lost commit*, *Found 3 lost commits*, or *No lost commits: every commit is on a branch, a tag, a
  stash or a reflog*. A commit only a reflog holds is not lost: it is under `HEAD` or its branch. Where git reports
  damage (a branch's file emptied by a power cut, an `origin/HEAD` whose branch the server renamed) it still lists what
  git named: *Found 1 lost commit, but some may be missing: <git's first line>*, *1 lost, maybe more*, or *None found,
  but some may be missing: …*, never that nothing is lost; for a remote's `HEAD` it gives the command that repairs it
  (`git remote set-head <remote> --auto`). One only the reflog of a remote branch holds, after a force push, is in no
  list: the empty list names `git reflog origin/<branch>`.
- **Refuses**: the palette: *Open a repository first*. *Searching the repository…* meanwhile; *Stopped looking for lost
  commits*, with *stopped* in place of the count and the list saying *The search did not finish, so nothing is
  listed. Reload to search again.*, never that nothing is lost; *Could not look for lost commits: <error>*, with the same
  *stopped* and list.
- **Uses**: `reflog.show`, `reflog.restore-stash`.
- **Tested by**:
  `crates/ctrlgit-core/tests/left_behind.rs::reflog_lost_commits__finds_the_commits_of_a_deleted_annotated_tag`,
  `crates/ctrlgit-core/tests/lost_commits.rs::a_dropped_stash_is_found_as_a_stash_and_put_back_in_the_list`,
  `lost_commits.rs::the_commit_of_a_deleted_branch_whose_reflog_expired_is_found`,
  `lost_commits.rs::a_commit_a_reflog_still_holds_is_not_lost`, `lost_commits.rs::a_cancelled_search_says_so`,
  `lost_commits.rs::reflog_lost_commits__works_when_the_remote_head_dangles`,
  `lost_commits.rs::reflog_lost_commits__a_broken_branch_with_nothing_lost_is_said_unsure`,
  `lost_commits.rs::reflog_lost_commits__a_sound_repository_misses_nothing`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::reflog_lost_commits__e2e_a_dangling_remote_head_does_not_hide_a_dropped_stash`,
  `crates/ctrlgit-core/src/ops/lost.rs::tests::stash_messages_are_told_from_others`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_dropped_stash_is_found_and_put_back_in_the_list`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::reflog_lost_commits__cancel_never_says_no_lost_commits`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::reflog_lost_commits__a_failed_search_never_says_no_lost_commits`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::reflog_lost_commits__switching_repository_stops_the_search`.

Acceptance:

- [ ] A dropped stash is found once, as a *stash*, with its message *On main: work in progress*; its index commit is
      not listed.
- [ ] The commit of a deleted branch whose reflog expired is found as a *commit*, with its parent.
- [ ] After `git reset --hard HEAD~1`, nothing is lost (the reflog holds the commit).
- [ ] **Find dropped stashes** shows the Reflog on *Lost Commits*; the lost stash's menu has neither *View in Commit
      Graph* nor *Copy Reflog Selector*.
- [ ] A search cancelled before it starts ends with a cancelled error.
- [ ] **Cancel** during the search says *Stopped looking for lost commits* and *stopped*, never *No lost commits* nor
      *0 lost*; **Reload Reflog** searches again.
- [ ] A search that fails says *Could not look for lost commits: <error>* and *stopped*, never *No lost commits*.
- [ ] With `refs/remotes/origin/HEAD` naming a branch that is gone, a dropped stash is found, and the status says that some
      may be missing.
- [ ] Showing another repository while it searches stops `git fsck`.
- [ ] With nothing lost, the palette's command says *No lost commits: every commit is on a branch, a tag, a stash or a
      reflog*.

### `reflog.restore-stash` — Restore a dropped stash to the stash list

Puts a dropped or cleared stash back at the top of the stash list, with its message.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stash_store(root: &str, commit: &str, message: &str) -> AppResult<()>`
  (`crates/ctrlgit-core/src/ops/stash.rs`).
- **Implemented in**: the `RESTORE_STASH` arm of the Reflog's menu (`crates/ctrlgit-ui/src/app/reflog_view.rs`).
- **Entry points**: *Restore to Stash List* (*Put this stash back at the top of the stash list (git stash store)*) in
  a lost stash's menu.
- **Offered when**: the lost commits are shown and the row's kind is *stash*.
- **Plan**: `git rev-parse --end-of-options <hash>^1 <hash>: <hash>^1: <hash>^2: --` (the check of git 2.43's `stash
  store`, which an older git lacks), then `git stash store -m <message> <hash>`.
- **Thread**: *background*, queued in the repository (*Restoring stash '<message>'*).
- **Danger**: None.
- **Undo**: none (`undo.undo` follows `HEAD`'s reflog, not `refs/stash`); `stash.drop` drops it again.
- **After**: the row leaves the list at once (it does not come back when git refuses); *Restored stash '<message>' as
  stash@{0}*.
- **Refuses**: *Could not restore the stash: '<hash>' is not a stash-like commit* (with every git, as git 2.43 refuses
  it), or git's own message; a value that
  starts with `-`: *'<value>' is not a valid commit: git would read it as an option.*
- **Uses**: `reflog.lost-commits`, `stash.drop`.
- **Tested by**: `crates/ctrlgit-core/tests/lost_commits.rs::a_dropped_stash_is_found_as_a_stash_and_put_back_in_the_list`,
  `lost_commits.rs::a_commit_that_is_not_a_stash_is_not_stored_as_one`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_dropped_stash_is_found_and_put_back_in_the_list`.

Acceptance:

- [ ] *Restore to Stash List* on a dropped stash makes it `stash@{0}` with its message; the lost list is then empty.
- [ ] Storing a commit that is not a stash fails and the stash list stays empty.
- [ ] `--quiet` as the commit is refused without running git.
