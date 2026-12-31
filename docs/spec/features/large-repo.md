# Very large repositories

What git offers to download, check out and read less of a very large repository, set up from the window: the clone's
partial, sparse and shallow options, the folders of a sparse checkout, fetching the full history of a shallow clone,
the speed-ups git has for a large repository (commit-graph, background maintenance, untracked cache, file system
monitor) and the note that proposes them, the *Large Repositories* section of Settings, and the Performance Report
that measures CtrlGit on the repository open. The guide describes them in
[USER_GUIDE §23](../../USER_GUIDE.md#23-very-large-repositories): [Cloning part of a
repository](../../USER_GUIDE.md#cloning-part-of-a-repository), [Choosing the folders of a sparse
checkout](../../USER_GUIDE.md#choosing-the-folders-of-a-sparse-checkout), [Making git faster on a large
repository](../../USER_GUIDE.md#making-git-faster-on-a-large-repository) and [Measuring CtrlGit on your machine: the
Performance Report](../../USER_GUIDE.md#measuring-ctrlgit-on-your-machine-the-performance-report). Its part on git's
view of the working tree is `changes.`.

### `large-repo.clone-options` — Clone part of a repository

Clones only what is asked: without file contents or folders until needed (a partial clone), only the files at the top
(a sparse checkout), or only the last commits (a shallow clone).

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::CloneOptions::args()`, run by `ctrlgit_core::ops::clone_repository_with_progress`
  (`crates/ctrlgit-core/src/ops/clone.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/modals/clone_repo.rs` (`CloneRepoModal::clone_options`); after a sparse
  clone, `keep_repo_health_checked` opens the Sparse Checkout window (`crates/ctrlgit-ui/src/app/large_repo.rs`).
- **Entry points**: the Repositories window's *Clone* tab: **Download** (*Everything* / *Without file contents* /
  *Commits only*), **Sparse checkout: only the files at the top, then choose the folders (--sparse)**, **Shallow: only
  the last** N **commits**, **One branch (--single-branch)**.
- **Offered when**: always in the *Clone* tab.
- **Asks**: the options above; N from 1 to 100000 (default 1); *One branch* ticked by default.
- **Plan**: `git clone --progress [--recurse-submodules] [--filter=blob:none | --filter=tree:0] [--sparse]
  [--depth=<N> [--no-single-branch]] [--single-branch] -- <url> <folder>` (`--single-branch` without a depth only
  when ticked); a local path becomes a `file://` URL when a depth or a filter is set.
- **Thread**: background (the clone, cancellable).
- **Danger**: None.
- **Undo**: not by Undo (a new folder); `large-repo.fetch-full-history` and `large-repo.disable-sparse` bring the rest.
- **After**: the clone opens; with *Sparse checkout*, the Sparse Checkout window opens on it
  (`large-repo.sparse-folders`).
- **Refuses**: git's own (a server without `uploadpack.allowFilter` clones everything, as git says).
- **Uses**: `repo.clone`, `large-repo.sparse-folders`.
- **Tested by**: `crates/ctrlgit-core/tests/large_repos.rs::the_clone_options_are_the_flags_git_documents`,
  `large_repos.rs::a_partial_sparse_clone_leaves_the_contents_and_the_folders_out`,
  `large_repos.rs::a_shallow_clone_has_its_last_commits_until_the_full_history_is_fetched`,
  `large_repos.rs::a_shallow_clone_from_a_plain_path_is_shallow`,
  `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_a_partial_sparse_clone_opens_the_folders_to_choose`.

Acceptance:

- [ ] *Without file contents* with *Sparse checkout* runs `git clone --progress --filter=blob:none --sparse … -- <url>
      <folder>`.
- [ ] *Shallow: only the last 1 commits* with *One branch* runs `--depth=1`; unticking *One branch* adds
      `--no-single-branch`.
- [ ] A shallow clone of a plain local path is shallow (the path is sent as `file://`).
- [ ] A sparse clone opens the Sparse Checkout window once the repository is open.

### `large-repo.sparse-folders` — Choose the folders of a sparse checkout

Chooses, from the folders of `HEAD`, which ones are in the working tree, turning the sparse checkout on in cone mode.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::sparse_checkout(root)` and `ops::tree_folders(root, "HEAD")` to read, then
  `ctrlgit_core::ops::sparse_checkout_set(root, folders) -> AppResult<Option<…>>` (the paths git kept).
- **Implemented in**: `CtrlGitApp::open_sparse_checkout`, `render_sparse_window` (`crates/ctrlgit-ui/src/app/large_repo.rs`),
  the window `crates/ctrlgit-ui/src/modals/sparse_checkout.rs`.
- **Entry points**: *Repository → Sparse Checkout…*; **Choose Folders…** in the sidebar's Files tab when the checkout is
  sparse; *Settings → General → Large Repositories*, **Choose Folders…**; the command palette; by itself after a
  sparse clone.
- **Commands**: `PaletteCommand::ChooseSparseFolders`
- **Offered when**: the repository has a commit (palette: *The repository has no commit yet*).
- **Asks**: the **Sparse Checkout** window: *Reading the folders of HEAD…*, then *Sparse checkout is off: every file
  is in the working tree. Choosing folders turns it on and removes the others from the working tree (not from the
  history).* or *Sparse checkout is on: <n> folder(s) checked out.*, both followed by *What Git ignores in the folders
  left out (a .env, local settings, a build) is deleted with them, and does not go to the <bin>.*; the folder tree
  with **Filter**, *<n> folders chosen*; **Turn On with These Folders** / **Apply** / **Switch to Cone Mode and
  Apply** (patterns, not cone mode); **Turn Off Sparse Checkout…**; **Cancel (Esc)**.
- **Reads**: `git config` of the sparse checkout and `git -c core.quotePath=false sparse-checkout list`; `git ls-tree -d
  -r -z --name-only HEAD`; once, on a thread, when the window opens.
- **Plan**: the look of **Refuses** (one `git ls-tree`, one `git diff --cached`, a listing of each folder left out
  that is on disk; three git commands more only when a repository is found), then
  `git sparse-checkout set --cone --stdin`, the folders on its standard input.
- **Thread**: background: the read with `read_then`, the change on the repository's job queue.
- **Danger**: Destructive for what git ignores in the folders left out: it is deleted with them, in no bin and named
  nowhere, as the window says before. The files git tracks leave the working tree, not the history; a folder with
  changes or untracked files stays.
- **Undo**: not by Undo; choosing the folders again or `large-repo.disable-sparse` brings the tracked files back, not
  the ignored ones.
- **After**: *Sparse checkout: only the files at the top*, *Sparse checkout: 1 folder checked out*, *Sparse checkout:
  <n> folders checked out*, followed by *; kept because they have changes: <paths> (commit, stash or discard them, then
  apply again)*; the Files tab and the health are read again.
- **Refuses**: another git at work (its `index.lock`), before git writes the settings; turning it on, a file marked *Skip
  Worktree* with changes in a folder left out, which git would delete, taking the mark for its own: *Nothing was changed:
  'gone/a' is marked Skip Worktree and has local changes, and git would delete it with the folders left out. …* (one in a
  folder kept stays, and git takes its mark off); a repository or a linked worktree in a folder left out that git would delete with it (one git ignores,
  at any depth, a folder already left out included): *Could not change the sparse checkout: Nothing was changed: git
  deletes the folders left out with all it ignores in them, and with them would go the repository '<path>', their
  history and unsaved work included. Keep those folders ticked, or move what they hold out of them, then apply
  again.*; a folder whose reading fails: *CtrlGit could not read the folder '<path>', which git may delete with a
  repository in it. …*. Not where git leaves the folder: a submodule, a repository git does not ignore, a folder
  closed to the user (git can't empty it either). Else *Could not change the sparse checkout: <error>*.
- **Uses**: `changes.show`, `large-repo.disable-sparse`.
- **Tested by**: `crates/ctrlgit-core/tests/halfway.rs::large_repo_sparse_folders__a_lock_changes_nothing`,
  `crates/ctrlgit-core/tests/large_repos.rs::large_repo_sparse_folders__refused_exactly_when_git_deletes_a_repository`,
  `large_repos.rs::large_repo_sparse_folders__adding_one_is_refused_too_and_a_closed_folder_is_not`,
  `crates/ctrlgit-core/tests/large_repos.rs::the_folders_of_a_sparse_checkout_are_read_set_added_and_disabled`,
  `large_repos.rs::a_folder_with_changes_git_would_remove_is_refused_and_kept`,
  `large_repos.rs::folders_with_any_name_round_trip_and_kept_files_are_named`,
  `large_repos.rs::a_sparse_checkout_without_the_cone_key_is_not_cone_mode`,
  `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_sparse_checkout_folders_are_chosen_from_the_tree`,
  `crates/ctrlgit-ui/src/modals/sparse_checkout.rs::the_folders_checked_out_are_ticked_and_their_parents_open`,
  `crates/ctrlgit-core/tests/sparse_writes_over_nothing.rs::large_repo_sparse_folders__turning_it_on_keeps_the_changes_marked_skip_worktree`,
  `sparse_writes_over_nothing.rs::large_repo_sparse_folders__patterns_written_by_hand_are_not_folders`.

Acceptance:

- [ ] The window says that what git ignores in the folders left out is deleted, with the sparse checkout off and on.
- [ ] With an ignored clone in `tools/vendor/`, applying without `tools` is refused naming it, and nothing changes;
      with `tools` ticked it runs.
- [ ] *Git: Choose Sparse-Checkout Folders…* opens **Sparse Checkout** and lists the folders of `HEAD` read on a
      thread.
- [ ] Ticking `src` and `docs` and **Turn On with These Folders** runs `git sparse-checkout set --cone --stdin` with
      both on its input and says *Sparse checkout: 2 folders checked out*.
- [ ] A changed file in a folder left out is kept and named after *kept because they have changes:*.
- [ ] A folder named with spaces, accents or quotes round-trips unchanged.
- [ ] A sparse checkout set with patterns shows **Switch to Cone Mode and Apply**; so does one whose
      `info/sparse-checkout` was written by hand (a comment, a pattern that is no folder) with `core.sparseCheckoutCone` on.
- [ ] In an empty repository, the command is dimmed with *The repository has no commit yet*.

### `large-repo.disable-sparse` — Turn off the sparse checkout

Brings every file back into the working tree.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::sparse_checkout_disable(root) -> AppResult<()>`
- **Implemented in**: `CtrlGitApp::disable_sparse_checkout` (`crates/ctrlgit-ui/src/app/large_repo.rs`).
- **Entry points**: **Turn Off Sparse Checkout…** in the Sparse Checkout window, which asks a second click (**Turn Off:
  Write Every File Back**); the command palette (no second click).
- **Commands**: `PaletteCommand::DisableSparseCheckout`
- **Offered when**: the sparse checkout is on (palette: *The sparse checkout is off*).
- **Plan**: `git sparse-checkout disable`.
- **Thread**: background (the repository's job queue).
- **Danger**: None: it writes files, removes none; on a large repository it writes many, which is why the window asks a
  second click.
- **Undo**: not by Undo; `large-repo.sparse-folders` turns it on again.
- **After**: *Sparse checkout turned off: every file is back*.
- **Refuses**: *Could not turn off the sparse checkout: <error>*.
- **Uses**: `large-repo.sparse-folders`.
- **Tested by**: `crates/ctrlgit-core/tests/large_repos.rs::the_folders_of_a_sparse_checkout_are_read_set_added_and_disabled`,
  `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_sparse_checkout_folders_are_chosen_from_the_tree`.

Acceptance:

- [ ] In the window, **Turn Off Sparse Checkout…** runs nothing until **Turn Off: Write Every File Back** is clicked.
- [ ] *Git: Turn Off Sparse Checkout (git sparse-checkout disable)* runs `git sparse-checkout disable` and says *Sparse
      checkout turned off: every file is back*.
- [ ] With the sparse checkout off, the command is dimmed with *The sparse checkout is off*.

### `large-repo.fetch-full-history` — Fetch the full history of a shallow clone

Downloads the commits a shallow clone left out, so the history is whole.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::fetch_full_history(root) -> AppResult<NotEntered>`
- **Implemented in**: `CtrlGitApp::fetch_full_history` (`crates/ctrlgit-ui/src/app/large_repo.rs`).
- **Entry points**: *Repository → Fetch Full History* (only in a shallow clone); *Settings → General → Large
  Repositories*, **Fetch Full History**; the command palette.
- **Commands**: `PaletteCommand::FetchFullHistory`
- **Offered when**: the repository is a shallow clone with a remote (palette: *This repository has its whole
  history*, *This repository has no remote*).
- **Plan**: `git fetch --unshallow`; then the submodules, as `sync.fetch`.
- **Thread**: background (a network action, cancellable, as `sync.fetch`).
- **Danger**: None.
- **Undo**: not by Undo.
- **After**: the graph shows the whole history; a clone of one branch stays one branch.
- **Refuses**: *This repository already has its whole history*; git's error.
- **Uses**: `sync.fetch`, `sync.cancel`.
- **Tested by**: `crates/ctrlgit-core/tests/large_repos.rs::a_shallow_clone_has_its_last_commits_until_the_full_history_is_fetched`,
  `crates/ctrlgit-ui/src/app/e2e_tests/palette.rs::e2e_the_newer_commands_run_from_the_palette_or_say_why_not`.

Acceptance:

- [ ] In a clone with `--depth=1`, *Git: Fetch Full History (git fetch --unshallow)* runs `git fetch --unshallow` and
      the repository is no longer shallow.
- [ ] In a repository with its whole history, the command is dimmed with *This repository has its whole history*.
- [ ] The fetch can be cancelled as any fetch.

### `large-repo.health` — What a large repository has

Reads once how large the repository is and what it has (commit-graph, maintenance, sparse checkout, shallow and
partial clone, untracked cache, file system monitor), for the note, the palette and Settings.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::repo_health(root, git_version) -> AppResult<RepoHealth>`
  (`crates/ctrlgit-core/src/ops/speedups.rs`).
- **Implemented in**: `CtrlGitApp::keep_repo_health_checked`, `recheck_repo_health` (`crates/ctrlgit-ui/src/app/large_repo.rs`).
- **Entry points**: none: read when a repository opens and after an action changes its layout (`JobFollowUp::RepoLayout`).
- **Reads**: one `git config`, the index's header, one listing of the packs, two looks for a commit-graph
  (`objects/info/commit-graph`, `commit-graphs`); git's version from the git check (no second `git --version`).
- **Thread**: background (`ctrlgit-repo-health`); a frame only compares the repository asked for with the one open.
- **After**: large means 10 000 index entries or 100 MiB of packs; the palette says *Reading the repository's
  speed-ups…* for *Start Background Maintenance* until it is read.
- **Uses**: `large-repo.speedup-note`, `large-repo.settings`, `app.command-palette`.
- **Tested by**: `crates/ctrlgit-core/tests/speedups.rs::the_health_of_a_repository_says_what_it_has`,
  `speedups.rs::the_shape_of_a_repository_is_read_with_its_health`.

Acceptance:

- [ ] A repository with 10 000 tracked files is large; one with 9 999 and 1 MiB of packs is not.
- [ ] A commit-graph written by `git commit-graph write` is seen as *Written*.
- [ ] A shallow clone and a sparse checkout are said as such.
- [ ] No git process starts on the window's thread for the read.

### `large-repo.speedup-note` — Speed up a large repository

A note above the graph of a large repository that lacks a commit-graph or background maintenance, with one button to
turn them on.

- **Kind**: Operation
- **Function**: `RepoHealth::suggestions()`; **Speed Up** runs `SpeedupAction::All(suggestions).run(root) ->
  AppResult<String>`.
- **Implemented in**: `CtrlGitApp::render_speedup_note`, `run_speedup` (`crates/ctrlgit-ui/src/app/large_repo.rs`).
- **Entry points**: the note above the graph: **This repository is large: Git can be faster here**, *It lacks <…>. They
  make git log and a file's history faster on large repositories, as Scalar sets them up.*; **Speed Up**, **Settings…**
  (`large-repo.settings`), **Dismiss**.
- **Offered when**: the repository is large and lacks a speed-up nobody configured (a key set to any value is never
  proposed; a commit-graph is not proposed in a shallow clone, maintenance not before Git 2.30 or when registered),
  and the note was not dismissed for it.
- **Plan**: what it lacks, each even when another fails: `git commit-graph write --reachable --changed-paths`; `git
  maintenance start`.
- **Thread**: background (the repository's job queue).
- **Danger**: None.
- **Undo**: not by Undo; *Stop for This Repository* in Settings (`large-repo.maintenance`).
- **After**: *Turned on <…>*; the note goes once the health is read again.
- **Refuses**: *Could not turn on <what>: <error>* followed by *(turned on <…>)* for the ones that worked.
- **Settings**: `ctrlgit.repo.speedupNoteDismissed` (the repositories whose note was dismissed; **Dismiss** adds this
  one for good).
- **Uses**: `large-repo.health`, `large-repo.write-commit-graph`, `large-repo.maintenance`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_a_large_repository_gets_one_note_that_speeds_it_up`,
  `crates/ctrlgit-core/tests/speedups.rs::what_the_user_configured_is_never_proposed`,
  `speedups.rs::neither_the_file_system_monitor_nor_the_untracked_cache_is_proposed`.

Acceptance:

- [ ] A large repository without a commit-graph shows the note once, naming *a commit-graph*.
- [ ] **Speed Up** writes the commit-graph and starts maintenance on the job queue and the note goes.
- [ ] **Dismiss** hides the note for that repository for good, saved in `ctrlgit.repo.speedupNoteDismissed`.
- [ ] A repository with `core.commitGraph=false` set is never proposed a commit-graph.
- [ ] The file system monitor and the untracked cache are never proposed.

### `large-repo.write-commit-graph` — Write the commit-graph

Writes git's commit-graph with changed-path filters, so that `git log`, a file's history and `git merge-base` walk it
instead of opening every commit. The graph's own walk (`graph.show`) reads the commits themselves and does not open it.

- **Kind**: Operation
- **Function**: `SpeedupAction::WriteCommitGraph.run(root) -> AppResult<String>` (`crates/ctrlgit-core/src/ops/speedups.rs`).
- **Implemented in**: `CtrlGitApp::run_speedup` (`crates/ctrlgit-ui/src/app/large_repo.rs`).
- **Entry points**: *Settings → General → Large Repositories*, card **Commit-Graph**, **Write Commit-Graph Now**;
  the note's **Speed Up**; the command palette.
- **Commands**: `PaletteCommand::WriteCommitGraph`
- **Offered when**: the repository has a commit (palette: *The repository has no commit yet*).
- **Plan**: `git commit-graph write --reachable --changed-paths`.
- **Thread**: background (the repository's job queue).
- **Danger**: None.
- **Undo**: not by Undo (git rewrites it at the next `gc` or maintenance).
- **After**: *Wrote the commit-graph*; the card says *Written*.
- **Refuses**: in a shallow clone: *A shallow clone has no commit-graph: git writes one once the whole history is here
  (Fetch Full History)*; git's error.
- **Uses**: `large-repo.fetch-full-history`.
- **Tested by**: `crates/ctrlgit-core/tests/speedups.rs::speed_ups_say_what_git_actually_does`,
  `crates/ctrlgit-ui/src/app/e2e_tests/palette.rs::e2e_the_newer_commands_run_from_the_palette_or_say_why_not`,
  `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_large_repository_settings_name_the_keys_and_apply_them`.
- **Differs**: the palette offers *Git: Write Commit-Graph* in a shallow clone, though its context knows the clone is
  shallow, and the command then fails on the job queue (`crates/ctrlgit-ui/src/modals/command_palette.rs:1229`,
  refusal in `crates/ctrlgit-core/src/ops/speedups.rs:362`): the `feature-completeness` skill wants the prerequisite said
  before the action fails.

Acceptance:

- [ ] *Git: Write Commit-Graph (git commit-graph write --reachable)* runs `git commit-graph write --reachable
      --changed-paths` and says *Wrote the commit-graph*.
- [ ] Afterwards `objects/info/commit-graph` exists.
- [ ] In a shallow clone the command says *A shallow clone has no commit-graph: git writes one once the whole history is
      here (Fetch Full History)* and writes nothing.
- [ ] In an empty repository it is dimmed with *The repository has no commit yet*.

### `large-repo.maintenance` — Start or stop background maintenance

Registers the repository for git's scheduled maintenance (commit-graph, prefetch, loose objects, packs), or takes it
out.

- **Kind**: Operation
- **Function**: `SpeedupAction::StartMaintenance.run(root)`, `SpeedupAction::StopMaintenance.run(root)`
  (`crates/ctrlgit-core/src/ops/speedups.rs`).
- **Implemented in**: `CtrlGitApp::run_speedup` (`crates/ctrlgit-ui/src/app/large_repo.rs`),
  `crates/ctrlgit-ui/src/settings/large_repos.rs`.
- **Entry points**: *Settings → General → Large Repositories*, card **Background Maintenance**: **Start for This
  Repository** / **Stop for This Repository**; the note's **Speed Up**; the command palette (start only).
- **Commands**: `PaletteCommand::StartMaintenance`
- **Offered when**: git is 2.30 or later and maintenance does not run on the repository (palette: *Reading the
  repository's speed-ups…* until the health is read, *Background maintenance needs Git 2.30 or later*, *Background
  maintenance already runs on this repository*).
- **Plan**: start: `git maintenance start`; stop: `git maintenance unregister`, then `maintenance.auto` and
  `maintenance.strategy` unset where start wrote them.
- **Thread**: background (the repository's job queue).
- **Danger**: None: it writes the global `maintenance.repo` and schedules git's tasks with the system (Task Scheduler,
  launchd, systemd or cron).
- **Undo**: not by Undo; each is the other's reverse.
- **After**: *Background maintenance runs on this repository (git maintenance)*; *Background maintenance stopped for
  this repository; git's automatic gc is back*.
- **Refuses**: git's refusal (a machine that forbids scheduled tasks) is shown.
- **Uses**: `large-repo.health`.
- **Tested by**: `crates/ctrlgit-core/tests/speedups.rs::speed_ups_say_what_git_actually_does`,
  `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_large_repository_settings_name_the_keys_and_apply_them`.

Acceptance:

- [ ] *Git: Start Background Maintenance (git maintenance start)* runs `git maintenance start` and says *Background
      maintenance runs on this repository (git maintenance)*.
- [ ] Then the command is dimmed with *Background maintenance already runs on this repository*.
- [ ] **Stop for This Repository** runs `git maintenance unregister` and removes the `maintenance.auto=false` start
      wrote.
- [ ] With git 2.29 the command is dimmed with *Background maintenance needs Git 2.30 or later*.

### `large-repo.fsmonitor` — Turn the file system monitor on or off

Shows where `core.fsmonitor` is set and changes it by hand, for the git run outside CtrlGit (CtrlGit runs every git
command with it off).

- **Kind**: Operation
- **Function**: `SpeedupAction::FsMonitor { scope, on }.run(root)` (`write_fsmonitor`, `crates/ctrlgit-core/src/ops/speedups.rs`);
  where it is set from `config_origins(root, "core.fsmonitor")`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/large_repos.rs` (card **File System Monitor**).
- **Entry points**: *Settings → General → Large Repositories*, card **File System Monitor** (search *fsmonitor*):
  **Turn Off for This Repository**, **Turn Off Globally**, **Turn On for This Repository…**, **Turn On Globally…**.
- **Offered when**: a repository is open; turning on says first when this git has no builtin monitor (*Turning it on:
  the Git CtrlGit runs has no builtin file system monitor (git version --build-options does not list
  fsmonitor--daemon)*).
- **Asks**: turning on only: *Turn it on anyway?* with **Turn On**.
- **Reads**: `git config --show-origin --show-scope` of the key, on a thread, each time the health is read.
- **Plan**: `git config --local|--global core.fsmonitor true|false`.
- **Thread**: background (the repository's job queue; the read on a thread).
- **Danger**: None for CtrlGit; turning it on changes what `git status` outside CtrlGit sees, hence the question.
- **Undo**: not by Undo; each is the other's reverse.
- **After**: *core.fsmonitor = <value> (<scope>)*, with a value set elsewhere that wins named (*; <scope> (<file>) sets
  it to <value>, which wins here*); the system configuration's value is never changed.
- **Uses**: `large-repo.health`.
- **Tested by**: `crates/ctrlgit-core/tests/speedups.rs::where_the_file_system_monitor_is_set_is_read_for_each_scope`,
  `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_the_file_system_monitor_card_shows_where_it_is_set_and_turns_it_off_without_asking`,
  `large_repos.rs::e2e_turning_the_file_system_monitor_on_asks_first`,
  `large_repos.rs::e2e_the_file_system_monitor_card_follows_what_this_git_can_do`,
  `crates/ctrlgit-core/tests/fsmonitor_missed_change.rs::a_change_the_monitor_missed_is_staged_and_committed`.

Acceptance:

- [ ] With `core.fsmonitor=true` in the repository, the card says *Set in this repository's configuration* with the
      file.
- [ ] **Turn Off for This Repository** runs `git config --local core.fsmonitor false` without a question.
- [ ] **Turn On for This Repository…** asks *Turn it on anyway?* and runs nothing until **Turn On**.
- [ ] Every git command CtrlGit runs has `-c core.fsmonitor=false`, whatever the setting.

### `large-repo.untracked-cache` — Turn the untracked cache on or off

Shows whether git's untracked cache is on and changes it by hand; CtrlGit never proposes it.

- **Kind**: Operation
- **Function**: `SpeedupAction::UntrackedCache { scope, on }.run(root)` (`write_setting(root, "core.untrackedCache",
  scope, on)`).
- **Implemented in**: `crates/ctrlgit-ui/src/settings/large_repos.rs` (card **Untracked Cache**).
- **Entry points**: *Settings → General → Large Repositories*, card **Untracked Cache**: **Turn On for This
  Repository**, **Turn On Globally (--global)**, **Turn Off for This Repository**.
- **Offered when**: a repository is open.
- **Plan**: `git config --local|--global core.untrackedCache true|false`.
- **Thread**: background (the repository's job queue).
- **Danger**: None.
- **Undo**: not by Undo; each is the other's reverse.
- **After**: the card's status: *On* or *Off* with the value, or *On: feature.manyFiles turns it on (core.untrackedCache
  is not set)*, *Off: core.untrackedCache is not set*.
- **Uses**: `large-repo.health`.
- **Tested by**: `crates/ctrlgit-core/tests/speedups.rs::neither_the_file_system_monitor_nor_the_untracked_cache_is_proposed`,
  `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_large_repository_settings_name_the_keys_and_apply_them`.

Acceptance:

- [ ] **Turn On for This Repository** runs `git config --local core.untrackedCache true`.
- [ ] With `feature.manyFiles=true` and the key unset, the card says *On: feature.manyFiles turns it on
      (core.untrackedCache is not set)*.
- [ ] The note above the graph never proposes it.

### `large-repo.settings` — The Large Repositories section of Settings

How large the repository open is, what it has, and every speed-up with the git key it writes.

- **Kind**: View
- **Function**: `crates/ctrlgit-ui/src/settings/large_repos.rs`; opened by `CtrlGitApp::open_large_repo_settings`
  (`crates/ctrlgit-ui/src/app/large_repo.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/settings/large_repos.rs`.
- **Entry points**: *Repository → Large Repository Settings…*; the note's **Settings…**; *Preferences: Large
  Repositories* in the palette; *Settings → General*, section **Large Repositories** (on Git & Identity before 0.33).
- **Reads**: the health already read (`large-repo.health`); where `core.fsmonitor` is set, on a thread.
- **Thread**: window (drawing what was read).
- **After**: cards **Large Repositories** (*Turn Them All On*; *Nothing to propose: it has what makes git fast, or you
  chose otherwise*; *Not large: the speed-ups below are optional here*), **Commit-Graph**, **Background Maintenance**,
  **Sparse Checkout and History** (**Choose Folders…**, **Fetch Full History**, whether it is a partial clone),
  **Untracked Cache**, **File System Monitor**; *Reading the repository…* until the health is read.
- **Uses**: `large-repo.write-commit-graph`, `large-repo.maintenance`, `large-repo.sparse-folders`,
  `large-repo.fetch-full-history`, `large-repo.untracked-cache`, `large-repo.fsmonitor`, `settings.open`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/large_repos.rs::e2e_large_repository_settings_name_the_keys_and_apply_them`.

Acceptance:

- [ ] *Repository → Large Repository Settings…* opens *Settings → General* scrolled to **Large Repositories**.
- [ ] Each action names the git key it writes.
- [ ] A shallow clone shows *A shallow clone: the history stops at some commits* and **Fetch Full History**.
- [ ] With no repository open, the section says *Open a repository to see what it has*.

### `large-repo.performance-report` — Performance Report

Measures CtrlGit on the repository open, on this machine with its antivirus, against the thresholds of CtrlGit 1.0,
and copies a short report to the clipboard, changing nothing in the repository.

- **Kind**: Operation
- **Function**: `CtrlGitApp::start_perf_report`, `perf_report_blocked` (`crates/ctrlgit-ui/src/app/perf_report.rs`);
  the text and verdicts by `crates/ctrlgit-core/src/perf_report.rs`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/perf_report.rs`, `crates/ctrlgit-core/src/perf_report.rs`.
- **Entry points**: *Help → Performance Report*; the command palette.
- **Commands**: `PaletteCommand::PerformanceReport`
- **Offered when**: a repository with a commit is open and nothing else is going on (palette and menu: *The repository
  has no commit yet*, *A Performance Report is already running*, *A Git operation is running: wait for it to end*, *A
  background fetch is running: wait for it to end* (in any repository), *Close the interactive rebase first*, *Close
  the merge tool first*, *Close the open file first*, *Answer the open dialog first*).
- **Reads**: the open, three times (median), every commit from the repository and none from the graph on screen; CtrlGit's status read and `git status` (with `core.fsmonitor=false`, no
  index lock), nine times each after one untimed read; frames while the graph, the sidebar and the inspector's list
  scroll by themselves; three clicks each: a diff opened, a stage and a discard timed up to the job queue, and a
  refresh; the system, git version, antivirus, tracked files and the git settings that change `git status`.
- **Plan**: none: the stage and the discard stop at the queue and never run; no file, index, branch, stash or setting
  is written. The background fetch (`sync.background-fetch`) waits for it to end.
- **Thread**: window for the timed frames and clicks (that is what it measures); the reads on threads; a step that waits
  over 60 s is left out and said.
- **Danger**: None.
- **Undo**: not needed (nothing changes).
- **After**: *Performance Report: measuring…* in a small window with **Cancel**; then the report in a window, already
  on the clipboard, with **Copy** and **Close**: a table in the order of the measures, one line each with its value,
  its limit (open 3 s, status 1.2 × `git status`, no frame over 50 ms, a click at most 100 ms, for 100 000 tracked
  files) and its result, *pass*, *near* (90 % of the limit or more) or *FAIL* in the theme's `success`, `warning`
  and `danger` colours; then the context (CtrlGit, git, system, processor, antivirus, repository, settings, status
  reader), how it was measured and the notes. The table takes the height the screen leaves and no more than the report
  needs, with a solid scroll bar whenever it is cut off, so the window stays on the screen with its buttons at any
  size and zoom. A value is written with the decimals that keep it on its side of the limit and of 90 % of it. The
  clipboard gets the same as plain text with the columns aligned (`Shown::text`); no file, folder or repository named
  (a path in Rust's debug form, each backslash doubled, too).
- **Refuses**: *Open a repository first: the Performance Report measures it*; *Performance Report: <reason>*; a
  cancel: *Performance Report cancelled*; a switch of repository, or its tab closed, stops it: *Performance Report
  stopped: its repository is no longer shown*.
- **Uses**: `diff.show`, `changes.stage`, `changes.discard`, `repo.refresh`, `app.status-message`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::large_repo_performance_report__e2e_an_open_reads_the_first_rows_only`,
  `crates/ctrlgit-ui/src/app/e2e_tests/perf_report.rs::large_repo_performance_report__e2e_the_opening_timed_reads_the_history`,
  `crates/ctrlgit-ui/src/app/e2e_tests/perf_report.rs::e2e_the_performance_report_measures_and_changes_nothing_in_the_repository`,
  `perf_report.rs::e2e_the_performance_report_can_be_cancelled_and_says_when_it_cannot_start`,
  `perf_report.rs::e2e_a_switch_stops_the_performance_report_and_gives_the_view_back`,
  `perf_report.rs::e2e_the_performance_report_times_a_diff_too_large_to_show_without_waiting`,
  `perf_report.rs::e2e_the_performance_report_holds_the_background_fetch_until_it_ends`,
  `perf_report.rs::large_repo_performance_report__the_window_shows_each_measure_as_a_table_row`,
  `perf_report.rs::large_repo_performance_report__the_window_fits_the_screen_and_shows_what_fits`,
  `crates/ctrlgit-core/src/perf_report.rs::large_repo_performance_report__each_measure_is_a_row_with_its_limit_and_verdict`,
  `perf_report.rs::large_repo_performance_report__the_copied_text_has_its_columns_aligned`,
  `perf_report.rs::large_repo_performance_report__a_measure_close_to_its_limit_is_near`,
  `perf_report.rs::large_repo_performance_report__no_value_over_its_limit_is_written_as_the_limit`,
  `perf_report.rs::large_repo_performance_report__no_value_under_the_near_edge_is_written_as_the_edge`,
  `perf_report.rs::large_repo_performance_report__a_measure_that_is_not_a_number_fails`,
  `perf_report.rs::large_repo_performance_report__a_windows_path_quoted_by_gix_is_scrubbed`,
  `perf_report.rs::large_repo_performance_report__with_a_sparse_index_the_status_verdict_says_what_it_compares`,
  `crates/ctrlgit-core/src/perf_report.rs::a_root_is_scrubbed_whichever_slashes_git_prints`,
  `crates/ctrlgit-core/tests/large_repos.rs::large_repo_performance_report__a_linked_worktrees_git_folder_is_not_named`.

Acceptance:

- [ ] *Help: Performance Report (Measure CtrlGit on This Repository)* runs to the end and the repository's index,
      branches, stashes, files and settings are unchanged.
- [ ] The report is on the clipboard and the status bar says *Copied the Performance Report*.
- [ ] With the merge tool open, the command is dimmed with *Close the merge tool first*.
- [ ] **Cancel** stops it and says *Performance Report cancelled*.
- [ ] A background fetch that falls due while it measures waits: the remote branches are unchanged when the report
      ends, and the fetch runs after it.
- [ ] A status read of 1.3 × `git status` gets *FAIL*; 1.1 × gets *near*; 1.0 × gets *pass*.
- [ ] The window shows a table (Measure, Value, Limit, Result) with one line per measure, and the context in a block
      of its own; nothing is cut at the edge of its column, in the smallest window too.
- [ ] The copied text has the same table with its columns aligned in a fixed-width font.
- [ ] A click that stops the window 100.4 ms is written *100.4 ms* with *FAIL*, never *100 ms*; one of 89.96 ms is
      written *89.96 ms* with *pass*, never *90 ms*; a measure that is not a number gets *FAIL*.
- [ ] On a 1920×1080 screen a small repository's report is read whole, its notes included, without scrolling; in a
      window of 404×252 points (the smallest at a 180 % zoom) the report's window stays on the screen with **Copy** and
      **Close**.
- [ ] The report names no path of the repository: an error's paths become `<repository>`, `<repository's git folder>`
      (a linked worktree's, in the main working tree), `<main working tree>` and `~`, also when an error quotes one
      with its backslashes doubled (`"C:\\Users\\x\\repo"`).
