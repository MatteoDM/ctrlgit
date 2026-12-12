# Git LFS

Git Large File Storage in a repository: its state and setup, downloading the LFS files, pruning the local LFS cache by
hand or after a fetch, the patterns `.gitattributes` stores in LFS, file locks on the LFS server, the push a lock
refuses, and the diff of a file stored in LFS. The guide describes them in
[USER_GUIDE §14](../../USER_GUIDE.md#14-git-lfs-management--auto-prune). The page that gathers them is *Settings →
Git LFS* (`settings.open`).

### `lfs.status` — Git LFS state of the repository

Whether `git-lfs` is installed, whether the repository uses LFS and runs its filter, and how many LFS files of the
checked-out commit were never downloaded.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::is_lfs_installed() -> bool` (once per process),
  `ops::get_lfs_local_state(root) -> LfsState` (`.gitattributes` only), `ops::get_lfs_state(root) -> LfsState`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/lfs.rs` (`render_git_lfs_section`, `refresh_lfs_state`).
- **Entry points**: *Settings → Git LFS*, card **Git LFS System Status & Repository Setup**.
- **Reads**: `git-lfs` on `PATH` or next to git (Git for Windows' `ucrt64\bin`, `mingw64\bin`, `clangarm64\bin`), once
  per process; `.gitattributes` for `filter=lfs` when the page shows; on a thread, `git config --get
  filter.lfs.process`, `git lfs ls-files` and `git lfs locks`, each time the page opens.
- **Thread**: background (`ctrlgit-lfs-state`) for what asks git or the server; the `.gitattributes` read when the page
  opens.
- **After**: *git-lfs is installed* or *git-lfs binary was not found on PATH. Install Git LFS (https://git-lfs.com) to
  track files.*; *Git LFS is configured in this repository (.gitattributes)* or *Git LFS is not yet active in this
  repository: track a pattern below to start.*; *Git doesn't run the LFS filter here (git lfs install was never run):
  tracked files would be committed whole and checked out as pointers.*; *<n> LFS file(s) in the checked-out commit ·
  <n> not downloaded (only pointers in the working tree)* with **Download Them** (`lfs.pull`).
- **Refuses**: without `git-lfs`, every button of the page is off.
- **Uses**: `settings.open`, `lfs.install`, `lfs.pull`.
- **Tested by**: `crates/ctrlgit-core/tests/lfs_ops.rs::the_lfs_state_counts_files_and_pull_downloads_the_missing_ones`,
  `crates/ctrlgit-core/src/ops/rerere_and_lfs_tests.rs::lfs_files_not_downloaded_are_counted`,
  `rerere_and_lfs_tests.rs::test_rerere_and_lfs_queries`.

Acceptance:

- [ ] In a repository with two LFS files, one never downloaded, the card says *2 LFS file(s) in the checked-out commit ·
      1 not downloaded (only pointers in the working tree)*.
- [ ] With `git-lfs` not found, the card says *git-lfs binary was not found on PATH* and every button of the page is
      off.
- [ ] The page's state is read on a thread: no `git lfs` process runs on the window's thread.
- [ ] A repository with `filter=lfs` in `.gitattributes` but no `filter.lfs.process` set says *Git doesn't run the LFS
      filter here*.

### `lfs.install` — Initialize Git LFS in the repository

Sets up the LFS filter and hooks for this repository, so that tracked files are stored as LFS objects.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::lfs_install(root) -> AppResult<String>`, run by `LfsAction::Install`
  (`crates/ctrlgit-ui/src/settings/mod.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/settings/lfs.rs`, `CtrlGitApp::queue_lfs_action`
  (`crates/ctrlgit-ui/src/app.rs:4151`).
- **Entry points**: *Settings → Git LFS*, **Initialize Git LFS in Repository**.
- **Offered when**: `git-lfs` is installed and the repository does not run the LFS filter or has no LFS pattern.
- **Plan**: `git lfs install --local`.
- **Thread**: background (the repository's job queue).
- **Danger**: None.
- **Undo**: not by Undo (`git lfs uninstall --local` in a terminal).
- **After**: *Initialized Git LFS in repository*.
- **Refuses**: *LFS init failed: <error>*.
- **Uses**: `lfs.status`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_settings_lfs_actions_run_on_the_job_queue`.

Acceptance:

- [ ] **Initialize Git LFS in Repository** runs `git lfs install --local` on the job queue and says *Initialized Git
      LFS in repository*.
- [ ] Afterwards `filter.lfs.process` is set in the repository's `.git/config`.
- [ ] With `git-lfs` missing the button is off.

### `lfs.pull` — Pull the LFS files of the checked-out commit

Downloads the LFS files of the checked-out commit that are only pointers in the working tree, and writes them there.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::lfs_pull(root) -> AppResult<String>`, run by `LfsAction::Pull`.
- **Implemented in**: `CtrlGitApp::queue_lfs_action` (`crates/ctrlgit-ui/src/app.rs:4151`), the palette arm
  (`crates/ctrlgit-ui/src/app/actions.rs`), `crates/ctrlgit-ui/src/settings/lfs.rs`.
- **Entry points**: *Settings → Git LFS*, **Download Them** and **Pull LFS Files**; the command palette.
- **Commands**: `PaletteCommand::LfsPull`
- **Offered when**: a repository is open (no other palette rule); the page's buttons need `git-lfs`.
- **Plan**: `git lfs pull`.
- **Thread**: background (the repository's job queue; **Cancel** stops it).
- **Danger**: None: git-lfs writes only files that are pointers.
- **Undo**: not by Undo.
- **After**: *LFS pull completed*, with what git-lfs printed.
- **Refuses**: *LFS pull failed: <error>*.
- **Uses**: `lfs.status`.
- **Tested by**: `crates/ctrlgit-core/tests/lfs_ops.rs::the_lfs_state_counts_files_and_pull_downloads_the_missing_ones`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_settings_lfs_actions_run_on_the_job_queue`.
- **Differs**: the four Git LFS palette commands (*View Locked Files…*, *Prune Local LFS Objects*, *Pull LFS Files for
  Current Branch*, *Fetch All LFS Objects*) have no rule in `PaletteCommand::unavailable`, so they are offered without
  `git-lfs` installed and fail with git's own *'lfs' is not a git command*, where the Settings page turns its buttons
  off (`crates/ctrlgit-ui/src/modals/command_palette.rs:923-1245`, `crates/ctrlgit-ui/src/settings/lfs.rs:70`): the
  `feature-completeness` skill wants the prerequisite said before the action fails.

Acceptance:

- [ ] *Git LFS: Pull LFS Files for Current Branch (git lfs pull)* runs `git lfs pull` and says *LFS pull completed*.
- [ ] Afterwards the file that was a pointer holds its content and the count of files not downloaded is 0.
- [ ] A pull that fails says *LFS pull failed:* with git-lfs's error.

### `lfs.fetch-all` — Fetch all LFS objects

Downloads into the local LFS cache the LFS objects of every branch and reference, without changing the working tree.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::lfs_fetch_all(root) -> AppResult<String>`, run by `LfsAction::FetchAll`.
- **Implemented in**: `CtrlGitApp::queue_lfs_action` (`crates/ctrlgit-ui/src/app.rs:4151`),
  `crates/ctrlgit-ui/src/settings/lfs.rs`.
- **Entry points**: *Settings → Git LFS*, **Fetch All LFS Objects**; the command palette.
- **Commands**: `PaletteCommand::LfsFetchAll`
- **Offered when**: a repository is open (no other palette rule; see `lfs.pull`).
- **Plan**: `git lfs fetch --all`.
- **Thread**: background (the repository's job queue; **Cancel** stops it).
- **Danger**: None.
- **Undo**: not by Undo (`lfs.prune` frees the space).
- **After**: *LFS fetch all completed*, with what git-lfs printed.
- **Refuses**: *LFS fetch failed: <error>*.
- **Uses**: `lfs.prune`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_settings_lfs_actions_run_on_the_job_queue`.

Acceptance:

- [ ] *Git LFS: Fetch All LFS Objects (git lfs fetch --all)* runs `git lfs fetch --all` on the job queue.
- [ ] The working tree is unchanged afterwards.
- [ ] The status bar says *LFS fetch all completed* or *LFS fetch failed:* with the error.

### `lfs.prune` — Prune the local LFS cache

Deletes the local LFS objects that the checked-out commit, the commits not pushed yet and recent history no longer
need, keeping those of the retention period.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::lfs_prune(root, keep_days) -> AppResult<String>`, run by `LfsAction::Prune(days)`.
- **Implemented in**: `CtrlGitApp::queue_lfs_action` (`crates/ctrlgit-ui/src/app.rs:4151`), the palette arm
  (`crates/ctrlgit-ui/src/app/actions.rs`), `crates/ctrlgit-ui/src/settings/lfs.rs`.
- **Entry points**: *Settings → Git LFS*, card **LFS Cache Management & Auto-Prune**, **Prune LFS Cache Now**; the
  command palette.
- **Commands**: `PaletteCommand::LfsPrune`
- **Offered when**: a repository is open (no other palette rule; see `lfs.pull`).
- **Plan**: `git -c lfs.fetchrecentrefsdays=<days> -c lfs.fetchrecentcommitsdays=<days> -c lfs.pruneoffsetdays=0 lfs
  prune`, `<days>` from `ctrlgit.lfs.pruneOlderThanDays`.
- **Thread**: background (the repository's job queue).
- **Danger**: None: only local copies go; git-lfs keeps the objects of the checked-out commit, of commits not pushed
  and of the retention period, and the others can be downloaded again.
- **Undo**: not by Undo (`lfs.pull` or `lfs.fetch-all` download them again).
- **After**: *LFS cache pruned (no unreferenced objects)*, or *LFS prune complete: <what git-lfs printed>*.
- **Refuses**: *LFS prune failed: <error>*.
- **Settings**: `ctrlgit.lfs.pruneOlderThanDays` (default 30, 1 to 180).
- **Uses**: `lfs.auto-prune`.
- **Tested by**: `crates/ctrlgit-core/tests/lfs_ops.rs::prune_keeps_the_objects_of_the_retention_period`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_settings_lfs_actions_run_on_the_job_queue`.

Acceptance:

- [ ] *Git LFS: Prune Local LFS Objects* with the retention at 30 runs `git -c lfs.fetchrecentrefsdays=30 -c
      lfs.fetchrecentcommitsdays=30 -c lfs.pruneoffsetdays=0 lfs prune`.
- [ ] An object of a commit older than the retention period on no recent branch is deleted from `.git/lfs/objects`.
- [ ] The object of the checked-out commit is kept.
- [ ] With nothing to delete, the status bar says *LFS cache pruned (no unreferenced objects)*.

### `lfs.auto-prune` — Prune the LFS cache after a fetch

With the setting on, prunes the local LFS cache in the background after a background fetch, a fetch or a pull.

- **Kind**: Operation
- **Function**: `CtrlGitApp::lfs_auto_prune` (`crates/ctrlgit-ui/src/app.rs:2216`), calling `ops::lfs_prune(root,
  days)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs`, called from `crates/ctrlgit-ui/src/app/messages.rs:215` (after a
  successful background fetch) and `messages.rs:1072` (after a git action whose label starts with *Pull* or *Fetch*).
- **Entry points**: none: it follows `sync.background-fetch`, `sync.fetch` and `sync.pull`.
- **Offered when**: `ctrlgit.lfs.autoPrune` is on, `git-lfs` is installed, and `.gitattributes` has a `filter=lfs`
  pattern.
- **Plan**: as `lfs.prune`.
- **Thread**: background (its own thread, `ctrlgit-lfs-auto-prune`, not the job queue).
- **Danger**: None (as `lfs.prune`).
- **Undo**: not by Undo.
- **After**: nothing is said, success or failure.
- **Settings**: `ctrlgit.lfs.autoPrune` (default off), `ctrlgit.lfs.pruneOlderThanDays`.
- **Uses**: `lfs.prune`, `sync.background-fetch`, `sync.fetch`, `sync.pull`.
- **Tested by**: none.

Acceptance:

- [ ] With `ctrlgit.lfs.autoPrune` on, a pull in a repository with an LFS pattern is followed by `git … lfs prune`.
- [ ] With it off (the default), no prune follows a fetch.
- [ ] A repository without `filter=lfs` in `.gitattributes` is never pruned.

### `lfs.track` — Track or untrack a pattern with Git LFS

Adds a glob pattern to `.gitattributes` so that matching files are stored in LFS, or takes one out.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::lfs_track(root, pattern)`, `ops::lfs_untrack(root, pattern)`, run by
  `LfsAction::Track` / `LfsAction::Untrack`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/lfs.rs`, the *Git LFS...* menu of a changed file
  (`crates/ctrlgit-ui/src/inspector/mod.rs`).
- **Entry points**: *Settings → Git LFS*, card **Tracked File Patterns (.gitattributes)**: **Track pattern:** and
  **Track Pattern**, **Untrack** beside each pattern; a changed file's menu **Git LFS...** → **Track '*.<ext>' with Git
  LFS** / **Untrack '*.<ext>' from Git LFS**.
- **Offered when**: `git-lfs` is installed (the page); the file menu shows *Git LFS...* when LFS is installed or used.
- **Plan**: `git lfs track <pattern>`; `git lfs untrack <pattern>`.
- **Thread**: background (the repository's job queue).
- **Danger**: None (`.gitattributes` changes, to commit).
- **Undo**: not by Undo; each is the other's reverse.
- **After**: *Tracking '<pattern>' in Git LFS (.gitattributes)*; *Untracked '<pattern>' from Git LFS*.
- **Refuses**: *Failed to track '<pattern>': <error>*; *Untrack failed: <error>*.
- **Uses**: `changes.stage`, `commit.create`.
- **Tested by**: `crates/ctrlgit-core/src/ops/rerere_and_lfs_tests.rs::test_rerere_and_lfs_queries`.

Acceptance:

- [ ] **Track Pattern** with `*.psd` adds `*.psd filter=lfs diff=lfs merge=lfs -text` to `.gitattributes`.
- [ ] **Untrack** beside `*.psd` takes the line out.
- [ ] The menu of a changed `art.psd` offers **Track '*.psd' with Git LFS** when `*.psd` is not tracked, and
      **Untrack '*.psd' from Git LFS** when it is.

### `lfs.locks` — Locked files on the Git LFS server

The files locked on the LFS server, who holds each lock and since when, with **Unlock** for one's own.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::lfs_locks(root) -> AppResult<Vec<LfsLock>>`; the dialog `PromptModal::LfsLocks`
  (`crates/ctrlgit-ui/src/app/prompt_modal.rs`).
- **Implemented in**: `CtrlGitApp::open_lfs_locks` (`crates/ctrlgit-ui/src/app.rs`), `crates/ctrlgit-ui/src/app/prompt_modal.rs`,
  card **Git LFS File Locks** of `crates/ctrlgit-ui/src/settings/lfs.rs`.
- **Entry points**: the command palette; **Manage LFS Locks...** in a changed file's *Git LFS...* menu; *Settings → Git
  LFS*, card **Git LFS File Locks** (with a button to ask the server again).
- **Commands**: `PaletteCommand::ViewLfsLocks`
- **Offered when**: a repository is open (no other palette rule; see `lfs.pull`).
- **Reads**: `git lfs locks --verify --json` (which says which locks are one's own), or `git lfs locks --json` when the
  server cannot verify; on a thread, once per opening.
- **Thread**: background (`ctrlgit-lfs-locks`): the dialog opens once the server answered.
- **After**: *Reading Git LFS locks…*, then *<n> Git LFS lock(s)* and the dialog **Git LFS Locks**: *Files locked on the
  Git LFS server (<n>)*, each with *locked by <owner> (you), since <YYYY-MM-DD>*, **Unlock** on one's own and **Force
  Unlock…** on the others (`lfs.force-unlock`); *No files currently locked.* when none.
- **Refuses**: *Could not read Git LFS locks: <error>*.
- **Uses**: `lfs.lock`, `lfs.force-unlock`.
- **Tested by**: `crates/ctrlgit-core/src/ops/rerere_and_lfs_tests.rs::lfs_locks_say_whose_they_are_when_the_server_verifies_them`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_lfs_locks_dialog_unlocks_yours_and_asks_before_forcing_theirs`.

Acceptance:

- [ ] *Git LFS: View Locked Files…* says *Reading Git LFS locks…* and opens **Git LFS Locks** once `git lfs locks`
      answered, off the window's thread.
- [ ] A lock of one's own shows *(you)* and **Unlock**; another's shows **Force Unlock…**.
- [ ] With no lock, the dialog says *No files currently locked.*
- [ ] A server that fails says *Could not read Git LFS locks:* with the error and opens no dialog.

### `lfs.lock` — Lock or unlock a file on the Git LFS server

Takes a lock on a file before changing it, so that others are told, or releases one's own lock.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::lfs_lock(root, path)`, `ops::lfs_unlock(root, path, false)`.
- **Implemented in**: `CtrlGitApp::lfs_lock` (`crates/ctrlgit-ui/src/app.rs:2196`), `LfsAction::Unlock { force: false }`
  (`crates/ctrlgit-ui/src/settings/mod.rs`), the **Unlock** of `PromptModal::LfsLocks`.
- **Entry points**: the Files tab's file menu **Lock (Git LFS)** / **Unlock (Git LFS)**; a changed file's **Git LFS...**
  → **Lock LFS File** / **Unlock LFS File**; **Unlock** in the locks dialog and in *Settings → Git LFS*.
- **Offered when**: LFS is installed or used in the repository.
- **Plan**: `git lfs lock <path>`; `git lfs unlock <path>`.
- **Thread**: background (the repository's job queue).
- **Danger**: None.
- **Undo**: not by Undo; each is the other's reverse.
- **After**: *Locked LFS file '<path>'*; *Unlocked LFS file '<path>'* (menu), *Unlocked '<path>'* (dialog, Settings).
- **Refuses**: *Failed to lock '<path>': <error>*; *Failed to unlock '<path>': <error>*; *Unlock failed: <error>*.
- **Uses**: `lfs.locks`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_lfs_locks_dialog_unlocks_yours_and_asks_before_forcing_theirs`.

Acceptance:

- [ ] **Lock (Git LFS)** on `art/hero.psd` runs `git lfs lock art/hero.psd` and says *Locked LFS file 'art/hero.psd'*.
- [ ] **Unlock** on one's own lock in the dialog runs `git lfs unlock <path>` without a question.
- [ ] A lock the server refuses says *Failed to lock '<path>':* with its error.

### `lfs.force-unlock` — Force-unlock another person's lock

Takes away a lock someone else holds on the LFS server, after a question.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::lfs_unlock(root, path, true) -> AppResult<()>`
- **Implemented in**: `DestructiveAction::ForceUnlockLfs` (from `PromptModal::LfsLocks`,
  `crates/ctrlgit-ui/src/app/prompt_modal.rs`); `LfsAction::Unlock { force: true }` in *Settings → Git LFS*.
- **Entry points**: **Force Unlock…** in the locks dialog; **Force Unlock…** in *Settings → Git LFS*, card **Git LFS File
  Locks**.
- **Offered when**: the lock is not one's own.
- **Asks**: from the dialog: *Take <owner>'s Git LFS lock on '<path>' away? Changes <owner> is making to it can then
  conflict with yours.* (or *Force-unlock '<path>' on the Git LFS server? Whoever locked it can then lose their changes
  to it.* when the owner is unknown), **Force unlock**; from Settings: *Take <owner>'s lock away?* with **Force Unlock**
  / **Cancel** in place.
- **Plan**: `git lfs unlock --force <path>`.
- **Thread**: background (the repository's job queue).
- **Danger**: Confirm, because the holder's work on the file can then conflict or be lost.
- **Undo**: not by Undo (the holder locks it again).
- **After**: *Unlocked '<path>' (forced)*.
- **Refuses**: *Force unlock of '<path>' failed: <error>* (dialog); *Unlock failed: <error>* (Settings).
- **Uses**: `lfs.locks`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_lfs_locks_dialog_unlocks_yours_and_asks_before_forcing_theirs`.

Acceptance:

- [ ] **Force Unlock…** on Alice's lock asks *Take Alice's Git LFS lock on '<path>' away?* and runs nothing until
      **Force unlock**.
- [ ] Confirmed, it runs `git lfs unlock --force <path>` on the job queue and says *Unlocked '<path>' (forced)*.
- [ ] Cancelling the question leaves the lock.

### `lfs.push-refused-by-lock` — A push refused by LFS locks

How a push that git-lfs refuses because it changes files others locked is said.

- **Kind**: Derivation
- **Function**: `lfs_locked_push_message(error) -> Option<String>` (`crates/ctrlgit-ui/src/app.rs:6448`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs`, used by the push's failure and by *Integrate and Replace*.
- **Rules**:
  - only an error containing *Cannot update locked files* is read this way;
  - each `* <path> - <owner> (refs: …)` line of git-lfs gives one entry *<path> - <owner>*; none found gives *files
    someone else locked*;
  - the message is *Push stopped by Git LFS locks: <entries>. Ask for them to be unlocked, or force-unlock them in Git
    LFS: View Locked Files*;
  - any other refusal (`[rejected]`, a remote with work of its own) is left to the push's other messages.
- **Uses**: `sync.push`, `lfs.locks`, `lfs.force-unlock`.
- **Tested by**: `crates/ctrlgit-ui/src/app.rs::a_push_stopped_by_lfs_locks_names_the_files_and_their_owners`,
  `crates/ctrlgit-ui/src/app/e2e_tests/hooks.rs::e2e_integrate_and_replace_refused_by_lfs_locks_says_the_locks`.

Acceptance:

- [ ] A push refused with two locked files says *Push stopped by Git LFS locks: art/hero.psd - Alice, a b.bin - Bob.
      Ask for them to be unlocked, or force-unlock them in Git LFS: View Locked Files*.
- [ ] An error without *Cannot update locked files* gets no LFS message.
- [ ] *Integrate and Replace* refused by locks says the same.

### `lfs.diff` — Diff of a file stored in LFS

Compares a file stored in LFS as its content rather than its pointer, read from the local LFS cache.

- **Kind**: View
- **Function**: `with_lfs_content(root, bytes)` and `lfs_pointer_oid(bytes)` (`crates/ctrlgit-core/src/repo.rs:2590`),
  used by `read_diff_images_raw_bytes` and `read_file_image_raw_bytes`; `ctrlgit_core::hex_diff::is_lfs_pointer_diff`.
- **Implemented in**: `crates/ctrlgit-core/src/repo.rs`, `crates/ctrlgit-core/src/hex_diff.rs`.
- **Entry points**: the diff of a file stored in LFS (`diff.show`).
- **Reads**: the object from `.git/lfs/objects`; nothing is downloaded.
- **Thread**: background (the diff's read).
- **After**: an image in the image diff, any other file in the hex view; a version not in the cache shows as its
  pointer.
- **Uses**: `diff.show`.
- **Tested by**: `crates/ctrlgit-core/tests/lfs_ops.rs::the_file_view_reads_an_image_in_lfs_from_its_cache`,
  `lfs_ops.rs::an_lfs_pointer_is_recognised`.

Acceptance:

- [ ] A PNG stored in LFS and in the cache is shown in the image diff.
- [ ] A version whose object is not in `.git/lfs/objects` is shown as its pointer text and nothing is downloaded.
- [ ] A text that only looks like a pointer without a valid `oid sha256:` line is not taken for one.
