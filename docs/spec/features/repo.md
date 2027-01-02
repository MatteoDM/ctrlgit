# Repositories

Where repositories come from and how the window holds them: opening one (the folder dialog, the recent ones, a folder
dropped on the window), cloning and creating one in the Repositories window, the repository tabs and the tabs reopened at
startup, the Repositories view and its categories, refreshing and the watcher, revealing the folder and opening it in a
system terminal or an external editor, the first screen, the git check and the trust question for repositories that run
commands of their own. The guide describes them in [§1](../../USER_GUIDE.md#1-workbench-overview) (*First screen*,
*Git check*), [§12 Multi-Repository Tabs](../../USER_GUIDE.md#12-multi-repository-tabs) and its subsection
[Repositories that run commands of their own](../../USER_GUIDE.md#repositories-that-run-commands-of-their-own), and
[§20 The Repositories window: Open, Clone, Init](../../USER_GUIDE.md#the-repositories-window-open-clone-init). The partial,
sparse and shallow options of a clone are in `large-repo.`.

### `repo.open` — Open a repository

Opens the repository a folder belongs to, in a tab of its own, after the questions that leaving the current one or
trusting the new one need.

- **Kind**: Operation
- **Function**: `CtrlGitApp::open_repository_dialog(&mut self)`, then `open_picked_folder(path)` →
  `repository_of_folder(path) -> Result<String, FolderRefused>` → `CtrlGitApp::open_repository(path)` →
  `open_repository_now(path)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs` (`open_repository_dialog`, `open_picked_folder`,
  `open_repository_as`, `unsaved_work`, `open_repository_after_its_check`, `open_repository_now`,
  `repository_of_folder`); `crates/ctrlgit-ui/src/dialog.rs`
  (`spawn_safe_folder_dialog`, title *Open Git Repository*); `crates/ctrlgit-core/src/git/discover.rs`
  (`find_repo_root`, `is_bare_repository`).
- **Entry points**: *File → Open Repository…*, `Ctrl+O` (`Shortcut::OpenRepository`), **Open a Repository…** on the
  first screen (and in a new tab, `repo.new-tab`), **Browse for a Repository…** on the
  *Open* tab of the Repositories window, *Add Repo* in the Repositories view, the command palette.
- **Commands**: `PaletteCommand::OpenRepo`
- **Offered when**: always (with or without a repository).
- **Asks**: the system's folder dialog, starting in the folder that holds the open repository (else the clone folder);
  then *Leave This Repository?* when leaving loses work not saved (picks in the merge tool, an interactive rebase plan
  being edited, files edited in CtrlGit), with **Stay (Esc)** and **Leave anyway**; then `repo.trust` when the
  repository runs commands of its own. Work not saved begun while the repository was looked at before it opens (the
  check of `repo.trust`), with none before the click, is asked about the same way once the check ends, also after
  **Trust and Open**.
- **Reads**: on the pick, a few probes of the folder (no git): the working tree it is in, whether it is bare, whether it
  has a `.git`.
- **Plan**: none to open; the trust check (`repo.trust`) and the first read (`repo.refresh`) follow.
- **Thread**: the folder dialog on a thread of its own; the repository's state read on a background thread
  (`ctrlgit-bg-refresh`). A repository shown before (up to 16 kept) is shown at once from what was read and read again.
  Nothing of git is read on the window's thread at an opening or a switch: the commit box's *Sign* follows
  `commit.gpgSign` as the refresh read it (`identity.sign_commits`), until ticked by hand.
- **Danger**: None.
- **Undo**: open the other repository again; nothing changes on disk.
- **After**: the repository gets a tab at the end (or the one it already has: a repository is never in two tabs), is
  added to the recent repositories (at most 15) and to the category *Repositories* when it is in none, and becomes
  `ctrlgit.lastOpenedRepo`; so is one CtrlGit is started with (`ctrlgit <folder>`, or in its folder with nothing to
  reopen), and the settings are saved then, while the one it reopens by itself moves nothing. With *Auto-open in
  editor* on, it opens in the external editor too. What the repository left was asking (its dialogs, its windows, a
  palette pick) closes and the status bar names it.
- **Refuses**: the repository shown, asked for again (its row in the Repositories view, its folder dropped or picked)
  while it has work not saved: "Already open: <name>; nothing was reloaded, to keep your unsaved work", and the work
  stays (with none, it is read again); a folder in no repository: "Not opened: <name> is not a Git repository
  (<folder>)"; a bare repository:
  "Not opened: a bare repository, with no working tree to show (<folder>). To work on it, clone it (File > Clone
  Repository) and open the clone."; a repository deleted or moved since it was listed: "<path> is no longer a Git
  repository; removed from the list".
- **Settings**: `ctrlgit.clone.defaultFolder` (where the dialog starts with no repository), `ctrlgit.editor.autoOpen`,
  `ctrlgit.editor.command`, `ctrlgit.recentRepos`, `ctrlgit.repoGroups`, `ctrlgit.lastOpenedRepo`,
  `ctrlgit.openRepoTabs`.
- **Uses**: `repo.trust`, `repo.refresh`, `repo.tab-bar`, `repo.open-in-editor`.
- **Tested by**: `e2e_tests/repos.rs::e2e_open_repository_uses_the_system_folder_dialog`,
  `e2e_tests/repos.rs::e2e_a_picked_folder_outside_any_repository_is_reported`,
  `e2e_tests/repos.rs::e2e_a_repository_that_no_longer_exists_is_forgotten`,
  `e2e_tests/repos.rs::e2e_a_dropped_or_picked_folder_follows_one_rule_and_runs_no_failing_git`,
  `e2e_tests/repos.rs::e2e_a_folder_with_no_git_of_its_own_never_opens_unasked`,
  `e2e_tests/layout.rs::e2e_file_opens_a_repository_once_and_help_checks_for_updates`,
  `e2e_tests/repos.rs::repo_open__e2e_a_repository_given_at_start_enters_the_recent_ones`,
  `e2e_tests/window_thread.rs::repo_open__e2e_switching_tabs_reads_no_git_setting_on_the_window_thread`,
  `e2e_tests/budgets.rs::repo_open__e2e_the_git_processes_do_not_grow_with_the_submodules`,
  `crates/ctrlgit-core/tests/many_submodules.rs::repo_open__the_git_processes_of_the_first_read_do_not_grow_with_the_submodules`,
  `crates/ctrlgit-ui/src/app/e2e_tests/repos.rs::repo_open__e2e_the_repository_shown_asked_again_keeps_unsaved_work`,
  `crates/ctrlgit-ui/src/app/e2e_tests/repos.rs::repo_open__e2e_work_begun_during_the_trust_check_is_asked_about`.

Acceptance:

- [ ] `Ctrl+O` opens the system's folder dialog once; picking a subfolder of a repository opens that repository in a
      new tab.
- [ ] Picking a folder in no repository says "Not opened: <name> is not a Git repository (<folder>)" and runs no git.
- [ ] Picking a bare repository says "Not opened: a bare repository, with no working tree to show (<folder>)…" and opens
      nothing.
- [ ] With picks not saved in the merge tool, opening another repository asks *Leave This Repository?*; **Stay (Esc)**
      keeps the merge tool as it was.
- [ ] With picks not saved in the merge tool, an editor's text or a rebase plan not saved, a click on the row of the
      repository shown, or its folder dropped on the window, says "Already open: <name>; nothing was reloaded, to keep
      your unsaved work" and the work stays.
- [ ] Text typed in an editor while the repository clicked is looked at asks *Leave This Repository?* before it opens;
      **Stay (Esc)** keeps the text; the same after **Trust and Open** of a repository that asks to be trusted.
- [ ] A recent repository deleted since is removed from the list with "<path> is no longer a Git repository; removed
      from the list".
- [ ] After opening, `ctrlgit.recentRepos` has it, first when it was not there, and holds at most 15 entries,
      also when it was given on the command line.
- [ ] A repository with 600 submodules opens with as many git processes as one with two, the trust check included.
- [ ] With *Read backend: Git only*, switching to a tab starts no git on the window's thread; *Sign* is ticked once
      the read of a repository with `commit.gpgSign=true` lands.

### `repo.open-recent` — Open a recent repository

Opens one of the repositories opened before, in its own tab or in place of the one shown.

- **Kind**: Operation
- **Function**: `CtrlGitApp::open_repository(path)` (a tab of its own) and `CtrlGitApp::open_repository_here(path)` (in
  the current tab), both `open_repository_as(path, here)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs`; the palette's pick in `app/actions.rs`
  (`PickKind::OpenRecent`, `PickKind::OpenRecentHere`); *File → Open Recent* in `app/top_bar.rs`; the first screen in
  `app/graph_tab.rs`; the Repositories view in `sidebar/mod.rs`.
- **Entry points**: *File → Open Recent* (the last 10, the one shown left out), the first screen's *Recent* list (8),
  the *Open* tab of the Repositories window, a click on a row of the Repositories view (a tab of its own) or *Open* in the
  row's menu (in this tab), the command palette (a second step lists the recent repositories but the one shown, with
  their folders).
- **Commands**: `PaletteCommand::OpenRecent`, `PaletteCommand::OpenRecentHere`
- **Offered when**: a recent repository other than the one shown exists; *File → Open Recent* is greyed otherwise.
- **Asks**: as `repo.open` (*Leave This Repository?*, `repo.trust`).
- **Thread**: as `repo.open`.
- **Danger**: None.
- **Undo**: open the other one again.
- **After**: *in this tab*: the tab of the repository shown takes the new repository, in its place in the bar; one that
  already has a tab is shown there instead.
- **Refuses**: palette: "No recent repositories"; then as `repo.open`.
- **Settings**: `ctrlgit.recentRepos`.
- **Uses**: `repo.open`, `app.command-palette`.
- **Tested by**: `e2e_tests/palette.rs::e2e_the_palette_opens_a_repository_here_or_behind_and_moves_it_to_a_category`,
  `e2e_tests/repos.rs::e2e_a_repository_opens_in_a_new_tab_here_or_behind_from_its_row`,
  `e2e_tests/palette.rs::e2e_the_first_screen_lists_the_recent_repositories_and_says_when_git_is_missing`.

Acceptance:

- [ ] *File: Open Recent Repository in This Tab…*, `third` chosen: the tab of the repository shown becomes `third`, the
      other tabs stay in their order.
- [ ] *File: Open Recent Repository…* lists every recent repository but the one shown, with its folder as detail.
- [ ] With only the repository shown in the recent list, the palette says "No recent repositories".

### `repo.open-in-background-tab` — Open a recent repository in a background tab

Adds a repository as a tab behind the one shown, to open several without leaving the current one.

- **Kind**: Operation
- **Function**: `CtrlGitApp::open_repository_in_background(&mut self, path: String)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs`; `PickKind::OpenRecentInBackground` in `app/actions.rs`;
  the Repositories view's row in `sidebar/mod.rs`.
- **Entry points**: a middle click on a row of the Repositories view (the view stays open), *Open in Background Tab* in
  the row's menu, the command palette (a second step lists the recent repositories with no tab).
- **Commands**: `PaletteCommand::OpenRecentInBackground`
- **Offered when**: a recent repository has no tab.
- **Reads**: one probe of its `.git`, on the click.
- **Thread**: window for the probe; nothing is read until its tab is clicked.
- **Danger**: None.
- **Undo**: close the tab (`repo.close-tab`).
- **After**: the tab is added at the end and saved in `ctrlgit.openRepoTabs`; the repository shown stays; the status
  bar says "Opened <name> in a background tab".
- **Refuses**: palette: "Every recent repository is open in a tab"; "<name> is already open in a tab"; a folder without
  `.git` goes through `repo.open`, which removes it from the list.
- **Settings**: `ctrlgit.openRepoTabs`.
- **Tested by**: `e2e_tests/palette.rs::e2e_the_palette_opens_a_repository_here_or_behind_and_moves_it_to_a_category`,
  `e2e_tests/repos.rs::e2e_a_repository_opens_in_a_new_tab_here_or_behind_from_its_row`.

Acceptance:

- [ ] With tabs `[root]` and recent `root, other, third`, the palette's second step lists `other` and `third`; choosing
      `other` gives tabs `[root, other]` with `root` still shown.
- [ ] A middle click on a row of the Repositories view adds its tab and leaves the view open.
- [ ] With every recent repository in a tab, a search for the command says "Every recent repository is open in a tab".

### `repo.drop-folders` — Open folders dropped on the window

Folders dragged from the file manager onto the window open the repositories they are in.

- **Kind**: Operation
- **Function**: `CtrlGitApp::open_dropped_folders(&mut self, ctx)`, with `repository_of_folder`;
  `paint_drop_hint` while files hover.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs`.
- **Entry points**: a drag onto the window (*Drop a folder to open it as a repository* while over it). On Linux only
  under X11.
- **Offered when**: no dialog or window is open over the main one.
- **Reads**: the probes of `repo.open` for each folder, on the frame of the drop only.
- **Thread**: window for the probes; each repository as `repo.open`.
- **Danger**: None.
- **Undo**: close the tabs.
- **After**: each repository becomes a tab, the first one shown; the others are read when their tab is clicked.
- **Refuses**: "Close the dialog first, then drop the folder again"; "Not opened: <paths> (drop the folder of a Git
  repository)"; a bare repository as `repo.open` says it; a `.git` that leads nowhere asks `repo.trust`; the folder of
  the repository shown, with work not saved, as `repo.open` says it ("Already open: <name>; …").
- **Uses**: `repo.open`, `repo.trust`.
- **Tested by**: `e2e_tests/repos.rs::e2e_a_folder_dropped_on_the_window_opens_its_repository`,
  `e2e_tests/repos.rs::e2e_a_dropped_or_picked_folder_follows_one_rule_and_runs_no_failing_git`.

Acceptance:

- [ ] Dropping two repositories' folders adds two tabs and shows the first.
- [ ] Dropping a file says "Not opened: <path> (drop the folder of a Git repository)".
- [ ] With a dialog open, a drop opens nothing and says "Close the dialog first, then drop the folder again".

### `repo.clone` — Clone a repository

Downloads a repository from a URL or from a hosting account into a new folder, with git's progress and a way to stop,
then opens it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::clone_repository_with_options(url, target_dir, &CloneOptions, cancel: &AtomicBool,
  on_progress) -> AppResult<String>`.
- **Implemented in**: `crates/ctrlgit-core/src/ops/clone.rs`; `crates/ctrlgit-ui/src/modals/clone_repo.rs`
  (`CloneRepoModal`, the window *Repositories*); `crates/ctrlgit-ui/src/modals/hosting_browser.rs` (the
  accounts' repositories); `app.rs` (the thread) and `app/messages.rs` (its answer); `app/repo_tabs.rs`
  (`open_clone_dialog`).
- **Entry points**: *File → Clone Repository…*, `Ctrl+Shift+O` (`Shortcut::CloneRepository`), **Clone a Repository…** on
  the first screen, *Clone Repo* in the Repositories view, the command palette.
- **Commands**: `PaletteCommand::CloneRepo`
- **Offered when**: always.
- **Asks**: on the *Clone* tab: *Clone with URL* (any HTTPS or SSH address) or a hosting service's repository (see
  `account.connect`); *Clone with* HTTPS or SSH; **Clone into** (default: `ctrlgit.clone.defaultFolder`, else the
  folder holding the open repository, else the start folder when inside the home folder, else the home folder);
  **Folder name** (follows the repository picked until edited); *Clone submodules too (--recurse-submodules)*
  (`ctrlgit.clone.recurseSubmodules`); *Download*, *Sparse checkout*, *Shallow* (`large-repo.`).
- **Reads**: the destination, only when the folder or the name changes, never per frame; the line under the fields
  says *Will be cloned to <folder>* or why it can't.
- **Plan**: `git clone --progress [--recurse-submodules] [--filter=…] [--sparse] [--depth=<n>]
  [--single-branch|--no-single-branch] -- <url> <folder>`, run in the parent folder with `GIT_TERMINAL_PROMPT=0`, git's
  questions going to CtrlGit's dialogs (`account.credential-prompt`, `ssh.passphrase-prompt`, `ssh.known-host-prompt`).
- **Thread**: background (`ctrlgit-bg-clone`); **Cancel clone** stops git and what it started and removes what it
  wrote: the Git directory and the files it was checking out, by their names (`git ls-tree` of `HEAD`, and in a submodule
  of the commit recorded), never through a link, then the folder when it is empty and the clone made it. git is killed,
  not asked to end: asked, it empties the folder itself. Files put there meanwhile stay, but one with the name of a file
  of the commit. The window can't be closed while it
  runs.
- **Danger**: None (it writes only into a folder that does not exist or is empty).
- **Undo**: none (`undo.undo` does not see it); delete the folder.
- **After**: "Cloned into <folder>", and the repository opens (`repo.open`); after a sparse clone the folders are chosen
  next (`large-repo.sparse-folders`). The remote's tag list is read on the clone's thread (`git ls-remote --tags
  origin`, `tag.remote-tags`): a tag deleted here later stays listed as the remote's until a fetch brings it back.
- **Refuses**: **Clone** is disabled until a URL, a folder name and a usable destination are there: "The folder <parent>
  does not exist", "<folder> is a file", "<folder> already exists and is not empty: choose another folder name". The core
  refuses "Repository URL cannot be empty", "Destination directory cannot be empty", "Destination directory '<folder>'
  already exists and is not empty.". A failure says "Clone failed: <git's message>"; a cancel says "Clone cancelled", with what
  is left: "Clone cancelled. '<folder>' still holds '.env', put there meanwhile".
- **Settings**: `ctrlgit.clone.defaultFolder`, `ctrlgit.clone.recurseSubmodules`.
- **Uses**: `account.connect`, `large-repo.sparse-folders`, `repo.open`.
- **Tested by**: `clone_cancel.rs::a_cancelled_clone_returns_at_once_even_when_the_transport_hangs`,
  `clone_repo.rs::a_non_empty_destination_is_refused_before_cloning`,
  `clone_repo.rs::the_destination_is_looked_at_when_it_changes_not_every_frame`,
  `clone_repo.rs::a_clone_in_progress_survives_reopening_and_closing`,
  `e2e_tests/repo_management.rs::e2e_repository_management_clones_from_an_account`,
  `crates/ctrlgit-core/tests/refresh_ops.rs::tag_remote_tags__a_clone_lists_the_remotes_tags`,
  `crates/ctrlgit-core/src/ops/clone.rs::repo_clone__a_cancel_takes_only_what_git_wrote`,
  `crates/ctrlgit-core/tests/clone_cancel_leaves.rs::repo_clone__cancelled_while_it_runs_leaves_only_what_git_did_not_write`,
  `crates/ctrlgit-core/src/ops/clone.rs::repo_clone__a_sparse_one_cancelled_leaves_the_files_below_the_top`.

Acceptance:

- [ ] Cloning `https://example.test/owner/project.git` into an empty parent runs `git clone --progress --
      https://example.test/owner/project.git <parent>/project`, then opens `<parent>/project` and says "Cloned into …".
- [ ] With *Clone submodules too* ticked the command line has `--recurse-submodules`.
- [ ] A destination that exists and is not empty disables **Clone** and says "<folder> already exists and is not
      empty: choose another folder name".
- [ ] **Cancel clone** during a clone that hangs returns at once, says "Clone cancelled" and leaves no folder behind.
- [ ] `Esc` closes the window, except while a clone runs.

### `repo.init` — Create a new repository

Makes a new repository in a new or existing folder, with the files chosen, a first commit and a remote, created on a
hosting service if asked, then opens it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::init::initialize_repository(&NewRepository, progress) -> Result<String,
  InitFailure>`, checked first with `check_new_repository(&NewRepository) -> Result<(), String>` and
  `new_repository_problem(folder, files) -> Option<String>`.
- **Implemented in**: `crates/ctrlgit-core/src/ops/init.rs`, `crates/ctrlgit-core/src/ops/gitignore.rs`;
  `crates/ctrlgit-ui/src/modals/init_repo.rs` (the *Init* tab); `app.rs` (`RepoManagementAction::Initialized`);
  `app/repo_tabs.rs` (`open_init_dialog`).
- **Entry points**: *File → Create New Repository…*, **Create a New Repository…** on the first screen, the *Init* tab of
  the Repositories window, the command palette.
- **Commands**: `PaletteCommand::InitRepo`
- **Offered when**: always; a clone running keeps the window on its *Clone* tab.
- **Asks**: **Create in** (shared with Clone), **Name**, **Description**, **First branch** (`init.defaultBranch`, else
  `main`), **.gitignore templates**, **License** with **Copyright holder** (git's `user.name`), **README.md**, **First
  commit** (on, *Initial commit*), **Remote**: *Local only*, *URL*, or **Create on a service** (account, **Where**,
  **Private** / **Public**, **Push with**), **Remote name** (`origin`), **Push the first commit**.
- **Reads**: the user's `init.defaultBranch`, `user.name`, `user.email` (`git config --includes --get-regexp` in the
  temporary folder) on a thread; the folder, when it or the files change.
- **Plan**: `git check-ref-format --branch <branch>`; `git init -q -b <branch>` (before Git 2.28 `git init -q` then
  `git symbolic-ref HEAD refs/heads/<branch>`); the files written, never over one already there; `git add -- <files>`;
  `git commit -q --cleanup=whitespace -m <message>` (`--allow-empty` with no file); `git remote add <name> <url>`;
  `git push --set-upstream <name> refs/heads/<branch>`. With *Create on a service*, the repository is created empty on
  the service first.
- **Thread**: background; the window can't be closed while it runs.
- **Danger**: None (nothing is ever written over; what the folder had stays untracked).
- **Undo**: none; delete the folder.
- **After**: the repository opens and the status bar says what was done ("Created a repository in <folder>, on <branch>
  with a first commit, pushed to origin"); a step failing after `git init` opens it anyway with "Error: <message>" kept
  after the first read.
- **Refuses**: **Create Repository** is disabled with "Enter the repository's name", "The folder <parent> does not
  exist", "<folder> is a file", "<folder> is already a Git repository: open it from the Open tab", "<folder> already
  has a <file>: CtrlGit does not write over it. Untick it, or choose another folder.", "Enter the name of the first
  branch", "Enter the first commit's message", "Enter the remote's name", "Enter the remote's URL", "Choose the account
  to create the repository on", "Choose where to create the repository"; git's refusal of the branch: "'<branch>' is
  not a valid branch name"; a name taken on the service is said and nothing is made here.
- **Uses**: `account.connect`, `sync.push`, `remote.add`, `repo.open`.
- **Tested by**: `test_init_ops.rs::a_new_repository_gets_its_files_a_first_commit_and_is_pushed`,
  `test_init_ops.rs::what_the_folder_already_has_stays_untracked_and_is_never_written_over`,
  `test_init_ops.rs::a_bad_branch_name_or_a_missing_parent_makes_nothing`,
  `test_init_ops.rs::a_push_that_fails_keeps_the_repository_and_says_so`,
  `e2e_tests/repo_management.rs::e2e_init_creates_a_repository_with_its_files_and_pushes_it`,
  `e2e_tests/repo_management.rs::e2e_init_creates_the_repository_on_an_account_and_pushes_to_it`.

Acceptance:

- [ ] *File: Create New Repository…* opens the Repositories window on its *Init* tab.
- [ ] Name `demo`, README ticked, first commit on, remote URL of a bare repository, push on: runs `git init -q -b main`,
      `git add -- README.md`, `git commit -q --cleanup=whitespace -m "Initial commit"`, `git remote add origin <url>`,
      `git push --set-upstream origin refs/heads/main`, and opens `demo`.
- [ ] A folder that already has a `README.md` with README ticked is refused before anything is made, and the file is
      unchanged.
- [ ] First branch `-b` or `a..b` makes nothing and says it is not a valid branch name.
- [ ] First commit off: no commit and no push; with no file ticked and first commit on, the commit is empty.
- [ ] A push the remote refuses keeps the new repository, opens it, and the status bar keeps the error.

### `repo.tab-bar` — Repository tabs

One tab per open repository under the title bar, with its name, `*` when it has changes, its branch, and a menu for the
tabs that do not fit.

- **Kind**: View
- **Function**: `CtrlGitApp::repo_tab_faces(&self) -> Vec<RepoTabFace>` and the bar's drawing in `repo_tab_bar.rs`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tab_bar.rs`; `app/repo_tabs.rs`; `app/repo_view.rs` (what each
  tab keeps).
- **Entry points**: a click on a tab shows it; its `×` or a middle click closes it (`repo.close-tab`); `+` opens a new
  tab (`repo.new-tab`, tooltip *New tab: open, clone or create a repository in it (Ctrl+T)*); the arrow `⌄` (*More
  Repository Tabs*) lists the tabs left out. A new tab is named *New Tab*, with a `+` for icon.
- **Offered when**: a repository is open.
- **Reads**: nothing: names and widths are measured again only when a tab, a name, the font or the scale changes.
- **Thread**: window.
- **After**: each repository keeps, for the session, its graph search and filters, the refs and files filters, the
  commit message, Compare and the Reflog, the encodings, its terminals, the sidebar tab, the scroll and the selection;
  shown again, all of it comes back.
- **Uses**: `repo.switch-tab`, `repo.close-tab`, `repo.new-tab`.
- **Tested by**: `e2e_tests/repos.rs::e2e_tabs_that_do_not_fit_go_to_a_menu_and_none_is_cut`,
  `e2e_tests/repos.rs::fd_many_tabs_in_a_small_window_menu_switch_close_narrow`,
  `e2e_tests/repos.rs::e2e_each_repository_keeps_its_own_searches_drafts_and_comparison`,
  `e2e_tests/repos.rs::e2e_what_a_repository_hides_comes_back_with_it_in_another_tab_and_after_a_restart`.

Acceptance:

- [ ] A repository with uncommitted changes has `*` after its name in its tab.
- [ ] With more tabs than fit, only whole tabs are drawn, `⌄` appears left of `+` and lists the others with their
      branch; the tab shown is always on the bar.
- [ ] A commit message typed in one tab is there again after showing another tab and coming back.

### `repo.switch-tab` — Show another repository tab

Shows the next, previous or a chosen open repository.

- **Kind**: Operation
- **Function**: `CtrlGitApp::next_repo_tab(&mut self)`, `prev_repo_tab(&mut self)`; the pick
  `PickKind::SwitchRepoTab` → `open_repository(path)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs`; keys in `app/shortcuts.rs`; palette in
  `app/actions.rs`.
- **Entry points**: `Ctrl+Tab` (`Shortcut::NextTab`), `Ctrl+Shift+Tab` (`Shortcut::PreviousTab`), a click on a tab or on
  a row of `⌄`, the command palette (*Tabs: Switch to Repository Tab…* lists every tab but the one shown).
- **Commands**: `PaletteCommand::NextRepoTab`, `PaletteCommand::PrevRepoTab`, `PaletteCommand::SwitchRepoTab`
- **Offered when**: two tabs or more; the keys not from a text field, not under a dialog or a dropped branch's menu.
- **Asks**: *Leave This Repository?* when leaving loses work not saved, as `repo.open`.
- **Thread**: as `repo.open`; the tab shown again is drawn from what it kept, then read again in the background.
- **Danger**: None.
- **Undo**: switch back.
- **After**: the order wraps around (after the last comes the first). The tab shown again has the folders and sections
  open and closed as it was left: the Files tree, the folders of branches, the changes panel's lists and their
  folders, *Compare*'s; a repository not shown before starts from their defaults (Files closed, the rest open). The
  sidebar's sections (LOCAL, REMOTE, TAGS…) are one choice for every repository (`ctrlgit.sidebar.openSections`).
  While the refs filter is on, every branch folder with a match shows open, and a click on one closes or opens it
  for that filter only: cleared, the folders are as they were before it. Each section it filters says how many it leaves on
  its header, closed too: *TAGS (90/958)*. Nothing chosen in the repository left acts in
  the one shown (`close_what_is_about_the_repository_left`): the sidebar's keyboard cursor is reset, the bisect panel
  waits for this repository's read, a *Save* waiting for a conflict's side is dropped, a double-click opens the first
  file of its own commit only; an action's word waiting for the repository left's read, and a Settings line of an
  action that ended there, are said at once naming it: *Push completed (in alpha)*; so is the status bar's last sentence
  about it still on screen (`app.status-message`). What runs in the repository left stays its own: its background fetch
  keeps it busy, not the one shown (`sync.background-fetch`), its jobs do not hold this one's merge tool open
  (`conflict.resolve`), a blame on in a diff reads this repository's file (`history.blame`), and a cherry-pick that ends
  there selects its commits on the return only (`pick.cherry-pick`).
- **Refuses**: "Only one tab is open".
- **Uses**: `repo.open`, `repo.tab-bar`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_switch_tab__e2e_a_graph_brought_to_the_top_off_screen_is_found_there`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_switch_tab__e2e_a_repository_left_deep_down_keeps_no_commit_in_memory`,
  `e2e_tests/repos.rs::e2e_multi_repo_tabs_switching_and_management`,
  `e2e_tests/repos.rs::e2e_tabs_that_do_not_fit_go_to_a_menu_and_none_is_cut`,
  `e2e_tests/dialogs.rs::e2e_the_branch_drop_menu_holds_back_ctrl_tab`,
  `e2e_tests/dialogs.rs::e2e_the_palettes_pick_closes_when_another_repository_is_shown`,
  `e2e_tests/open_state.rs::repo_switch_tab__each_repository_keeps_its_open_folders_and_sections`,
  `e2e_tests/open_state.rs::repo_switch_tab__the_files_tree_is_back_after_a_round_trip_with_the_sidebar_hidden`,
  `e2e_tests/open_state.rs::repo_switch_tab__the_files_tree_is_back_after_a_repository_whose_merge_tool_fills_the_window`,
  `e2e_tests/open_state.rs::repo_switch_tab__a_branch_folder_clicked_while_filtering_closes_for_the_filter_only`,
  `e2e_tests/open_state.rs::repo_switch_tab__e2e_the_refs_filter_counts_what_it_leaves_in_a_closed_section`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::repo_switch_tab__the_sidebar_cursor_of_the_repository_left_acts_on_nothing`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::repo_switch_tab__the_bisect_view_of_the_repository_left_is_not_shown`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::repo_switch_tab__a_message_waiting_for_the_repository_left_names_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::repo_switch_tab__a_double_click_opens_the_first_file_of_its_own_commit_only`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::repo_switch_tab__the_settings_page_names_the_repository_its_action_ended_in`.

Acceptance:

- [ ] With tabs `[repo1, repo2]` and `repo2` shown, `Ctrl+Tab` shows `repo1`, `Ctrl+Shift+Tab` shows `repo2` again;
      *Tabs: Next Repository Tab* and *Tabs: Previous Repository Tab* do the same.
- [ ] With one tab, the three commands say "Only one tab is open".
- [ ] `Ctrl+Tab` typed in the commit message does not switch.
- [ ] With the branch folder `feature`, the Unstaged list closed and `dir` opened in Files in one repository, another
      shows them open, open and closed; back to the first, they are as they were left.
- [ ] Back to a repository whose Files tab was shown, after the other was shown with the sidebar hidden
      (`Ctrl+Shift+B`) or with its merge tool filling the window, the Files tab lists its files, never *No files
      found*.
- [ ] With the refs filter `fix`, a click on the folder `fix` closes it; the filter cleared, `fix` is open as before;
      the filter typed again, it is open.
- [ ] With TAGS closed and the tags `v1.0`, `v1.1` and `other`, the refs filter `v1` shows *(2/3)* on its header.
- [ ] A click on `feature` in A, `Ctrl+Tab` to B and `Enter` checks out nothing in B.
- [ ] With A and B both in a bisect, B's panel never shows A's candidates, and *Good* there marks only B's commits.
- [ ] *Push completed* of A, with B shown before A's read, is said at once as *Push completed (in A)*, never by B's
      read.

### `repo.close-tab` — Close a repository tab

Closes the tab of a repository; the repository stays in the recent list.

- **Kind**: Operation
- **Function**: `CtrlGitApp::close_repo_tab(&mut self, index)`, then `close_repo_tab_confirmed(index)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs`; the tab's `×` in `app/repo_tab_bar.rs`; `Ctrl+W` in
  `app/shortcuts.rs` (`close_view_or_tab`); *File → Close Tab* in `app/top_bar.rs`.
- **Entry points**: `Ctrl+W` (`Shortcut::CloseTab`; with a file open in the file view it closes that first, and *File*
  names it *Close File*), the `×` of a tab or a middle click on it, *File → Close Tab*, the command palette (*Tabs:
  Close Tab*).
- **Commands**: `PaletteCommand::CloseRepoTab`
- **Offered when**: two tabs or more, or a new tab (`repo.new-tab`) alone; *File → Close Tab* is shown off otherwise,
  with the reason.
- **Asks**: *Close Repository Tab?* when closing the tab shown loses work not saved, with **Stay (Esc)** and **Leave
  anyway**; for any tab, when a commit message being written there is over 64 KB, too long for the previous messages.
- **Thread**: window; the next tab is opened as `repo.open`.
- **Danger**: Confirm, because picks in the merge tool, a rebase plan being edited or files edited in CtrlGit are lost.
- **Undo**: reopen it (`repo.open-recent`); the work not saved is not back.
- **After**: the next tab (or the one before, for the last) is shown; the tabs are saved in `ctrlgit.openRepoTabs`; what
  was asking about the closed repository closes and the status bar names it. What the session kept of its view is
  forgotten, whether the tab was shown or not (Matteo's decision D5, 14/12/2026): opened again, it starts as a
  repository not shown before (`repo.switch-tab`), its branch folders, the changes panel's sections and the Files
  tree included (`crate::view_state`). The commit message being written there, or the one of its stopped operation, goes
  to its previous messages with no question (`commit.previous-messages`; Matteo, 02/01/2027), and the status bar says so. A new tab closed alone leaves the first screen with no tab.
- **Refuses**: a repository's only tab is not closed (`Ctrl+W`, `×`, menu, palette): "Only one tab is open, and it
  stays: Close closes the file shown, or a tab when there are more" (interface review 0.33, X7: it opened the folder
  dialog). The palette's *Tabs: Close Tab* does what `Ctrl+W` does, whose key it shows: with a file open it reads
  *Tabs: Close File* and closes the file first.
- **Settings**: `ctrlgit.openRepoTabs`.
- **Tested by**: `e2e_tests/repos.rs::e2e_multi_repo_tabs_switching_and_management`,
  `e2e_tests/dialogs.rs::e2e_closing_a_tab_names_the_questions_it_drops`,
  `e2e_tests/repos.rs::fd_many_tabs_in_a_small_window_menu_switch_close_narrow`,
  `e2e_tests/open_state.rs::repo_close_tab__a_repository_opened_again_starts_from_the_defaults`,
  `e2e_tests/repos.rs::repo_close_tab__e2e_ctrl_w_with_one_tab_closes_the_file_and_says_why_the_tab_stays`,
  `e2e_tests/written_messages.rs::repo_close_tab__the_message_being_written_goes_to_the_history`,
  `e2e_tests/written_messages.rs::repo_close_tab__a_message_too_long_to_keep_is_asked_about`,
  `e2e_tests/written_messages.rs::repo_close_tab__a_long_message_refused_afterwards_is_not_lost`,
  `e2e_tests/written_messages.rs::repo_close_tab__where_the_message_went_outlasts_the_next_tabs_check`.

Acceptance:

- [ ] With tabs `[repo1, repo2]` and `repo2` shown, *Tabs: Close Tab* leaves `[repo1]`, shown, and
      `ctrlgit.openRepoTabs` is `[repo1]`.
- [ ] With picks not saved in the merge tool, `Ctrl+W` asks *Close Repository Tab?*; **Stay (Esc)** keeps the tab.
- [ ] A dialog open about the closed repository is closed and named in the status bar.
- [ ] With *Half a message* in the commit box, the tab closes with no question; opened again the box is empty and `↑`
      gives *Half a message*.
- [ ] With one tab and a file open, `Ctrl+W` closes the file; again, the tab stays, no folder dialog opens and the
      status bar says why; *File → Close Tab* is off. *Tabs: Close Tab* does the same: *Tabs: Close File* with the
      file open, then dimmed with the reason.
- [ ] A repository with a branch folder and the Unstaged list closed and `dir` open in Files, its tab closed (shown
      or not) and opened again, shows them open, open and closed.

### `repo.new-tab` — New tab

A tab with the first screen, from which a repository is opened, cloned or created in its place, as a page opened from a
browser's new tab.

- **Kind**: Operation
- **Function**: `CtrlGitApp::open_new_tab(&mut self)` → `open_repository(NEW_TAB)` → `open_repository_now`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs` (`NEW_TAB`, `open_new_tab`, the new tab in
  `open_repository_now`); the `+` in `app/repo_tab_bar.rs`; `Ctrl+T` in `app/shortcuts.rs`; *File → New Tab* in
  `app/top_bar.rs`.
- **Entry points**: `Ctrl+T` (`Shortcut::NewTab`), the `+` of the tab bar, *File → New Tab*, the command palette (*Tabs:
  New Tab*).
- **Commands**: `PaletteCommand::NewTab`
- **Offered when**: a repository is shown; the keys not from a text field, not under a dialog.
- **Asks**: *Leave This Repository?* when leaving loses work not saved, as `repo.open`.
- **Reads**: nothing: no git runs for the new tab (`repo.first-screen`).
- **Thread**: window.
- **Danger**: None.
- **Undo**: close it (`Ctrl+W`, its `×`).
- **After**: the repository left keeps its tab, as a switch leaves it; the new tab is last, named *New Tab*, and shows
  the first screen. A repository opened from it (*Open a Repository…*, a recent one, a clone, a new one) takes its
  place; one already in a tab is shown there, and the new tab stays where it is, as a browser's: so it does when
  another tab is switched to (`Ctrl+Tab`, a click on the bar, the palette). The new tab is not saved in `ctrlgit.openRepoTabs`.
- **Refuses**: on a new tab already: "This tab is a new one already: open, clone or create a repository from it"; on
  the first screen before any tab: "The first screen is shown: open, clone or create a repository from it".
- **Uses**: `repo.first-screen`, `repo.tab-bar`, `repo.open`.
- **Tested by**: `e2e_tests/repos.rs::repo_new_tab__e2e_ctrl_t_shows_the_first_screen_and_a_repository_takes_its_place`,
  `e2e_tests/layout.rs::e2e_file_opens_a_repository_once_and_help_checks_for_updates`,
  `e2e_tests/repos.rs::repo_first_screen__e2e_compare_reflog_and_terminal_start_no_git_without_a_repository`.

Acceptance:

- [ ] With `repo1` shown, `Ctrl+T` shows the first screen in a tab *New Tab* after `repo1`'s, and opens no folder
      dialog; `Ctrl+T` again says why it opens nothing.
- [ ] `repo2` opened from the new tab takes its place: the tabs are `[repo1, repo2]`.
- [ ] `repo1` opened from a new tab is shown in its tab, and the new tab stays: the tabs are `[repo1, repo2, New Tab]`.
- [ ] `Ctrl+Tab` from the new tab, then `Ctrl+Shift+Tab`, a click on another tab: the new tab stays among the tabs.
- [ ] `Ctrl+W` on the new tab closes it and shows the tab before it.

### `repo.reopen-tabs` — Tabs reopened at startup

Which repositories open, and which one is shown, when CtrlGit starts.

- **Kind**: Derivation
- **Function**: `startup_tabs(given: Option<String>, &CtrlGitConfig, is_repository) -> StartupTabs` (private to
  `app/repo_tabs.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs`; `app.rs` (`from_context`, the message).
- **Settings**: `ctrlgit.startup.reopenTabs` (on by default), `ctrlgit.openRepoTabs`, `ctrlgit.lastOpenedRepo`.
- **Tested by**: `repo_tabs.rs::the_tabs_come_back_in_order_with_the_last_one_shown`,
  `repo_tabs.rs::a_repository_that_is_gone_is_skipped_and_named`,
  `repo_tabs.rs::a_repository_given_on_the_command_line_joins_the_tabs_and_is_shown`,
  `repo_tabs.rs::turned_off_only_the_last_repository_opens`,
  `e2e_tests/repos.rs::e2e_startup_reopens_the_tabs_and_says_which_are_gone`,
  `e2e_tests/repos.rs::e2e_a_folder_given_at_startup_that_is_not_there_is_said`.

Rules of its result:

- Input: the folder given on the command line (if any), the saved tabs, the last repository, the setting.
- With the setting on: the saved tabs that are still repositories, in their order, without duplicates; the others are
  *skipped*. Off: no saved tab.
- Shown: the folder given, else the last repository if it is still one, else the first tab. A shown repository that is
  not among the tabs is added at the end.
- Skipped tabs are said: "Not reopened, no longer a Git repository: <paths>"; a folder given that is not there: "Not
  opened, not found: <folder>".
- Examples: tabs `[/a, /b, /c]`, last `/b`, `/b` gone → tabs `[/a, /c]`, shown `/a`, skipped `[/b]`. Given `/d` →
  tabs `[/a, /c, /d]`, shown `/d`.

Acceptance:

- [ ] Closed with tabs `a, b` and `b` shown, the next start shows `b` with `a` before it.
- [ ] With *Reopen tabs at startup* off, only the last repository opens.
- [ ] A saved tab deleted since is not reopened and the status bar says "Not reopened, no longer a Git repository: …".

### `repo.repositories-view` — Repositories view

The list of the repositories CtrlGit knows, by category, in place of the sidebar's tabs.

- **Kind**: View
- **Function**: the Repositories view of `crate::sidebar` (`show_repo_manager`), returning `SidebarAction::OpenRepo`,
  `OpenRepoHere`, `OpenRepoInBackground`, `RemoveRepo`, `MoveRepoToCategory`, `AddRepoPrompt`, `CloneRepoPrompt`,
  `RevealPath`, `TerminalPath`, `EditorPath`.
- **Implemented in**: `crates/ctrlgit-ui/src/sidebar/mod.rs`; `app/actions.rs` (`dispatch_sidebar_action`, the palette
  arm).
- **Entry points**: a click on the repository's name in the title bar (tooltip *Show the Repositories view*, or *Hide
  …* when it is shown), which shows the sidebar too when it is hidden, as the palette does
  (`toggle_repositories_view`); the arrow left of *Repositories* (or the title) goes back; the command palette.
- **Commands**: `PaletteCommand::ToggleRepositoriesView`
- **Offered when**: a repository is open (the sidebar shows it); turned on, it shows the sidebar if hidden.
- **Thread**: window; draws from the configuration.
- **After**: *Add Repo*, *Clone Repo* and *New Category* under the title; per row: a click opens it in a new tab, a middle
  click in a background tab, `…` or a right click opens *Open*, *Open in New Tab*, *Open in Background Tab*, *Move to
  Category*, *Reveal in File Manager*, *Open in Terminal*, *Open in <editor>* (greyed with the reason when the editor
  isn't found), *Copy Path*, *Remove from CtrlGit*; ✕ removes it (`repo.remove-from-list`).
- **Refuses**: "Open a repository first".
- **Settings**: `ctrlgit.repoGroups`, `ctrlgit.recentRepos`.
- **Uses**: `repo.open-recent`, `repo.open-in-background-tab`, `repo.move-to-category`, `repo.categories`,
  `repo.remove-from-list`, `repo.reveal-in-file-manager`, `repo.open-in-terminal`, `repo.open-in-editor`, `repo.clone`.
- **Tested by**: `app/e2e_tests/double_clicks.rs::repo_repositories_view__a_double_click_on_the_repository_shown_checks_out_nothing`,
  `app/e2e_tests/double_clicks.rs::repo_repositories_view__a_double_click_checks_out_nothing_in_the_repository_left`,
  `app/e2e_tests/double_clicks.rs::repo_repositories_view__a_double_click_checks_out_nothing_in_the_repository`,
  `e2e_tests/repos.rs::e2e_a_repository_row_has_a_menu_and_its_buttons_on_hover`,
  `e2e_tests/repos.rs::e2e_a_repository_opens_in_a_new_tab_here_or_behind_from_its_row`,
  `e2e_tests/repos.rs::e2e_the_repositories_header_has_back_on_the_left_and_no_plus`,
  `e2e_tests/repos.rs::e2e_a_tall_console_leaves_the_repositories_view_in_order`,
  `e2e_tests/palette.rs::e2e_the_palette_opens_a_repository_here_or_behind_and_moves_it_to_a_category`,
  `e2e_tests/repos.rs::repo_repositories_view__e2e_the_name_in_the_title_bar_shows_it_with_the_sidebar`.

Acceptance:

- [ ] *View: Toggle Repositories View* shows the view (state *On*) and again hides it.
- [ ] With the sidebar hidden, a click on the repository's name in the title bar shows the sidebar with the view; a
      second click hides the view.
- [ ] A row's menu lists *Reveal in File Manager*, *Open in Terminal* and an *Open in <editor>* entry, disabled with its
      reason when the editor is not found.
- [ ] A click on a row opens that repository in a new tab at once.

### `repo.move-to-category` — Move a repository to a category

Files a repository of the Repositories view under another category.

- **Kind**: Operation
- **Function**: `CtrlGitConfig::move_repo_to_group(&mut self, repo_path, target_group)`.
- **Implemented in**: `crates/ctrlgit-core/src/config.rs`; `SidebarAction::MoveRepoToCategory` in `app/actions.rs`;
  `PickKind::MoveToCategory`; the drag in `sidebar/mod.rs`.
- **Entry points**: *Move to Category* in a row's menu (the other categories and *New Category…*), a drag of a row onto
  another category's header or rows, the command palette (moves the repository shown; a second step lists the other
  categories with their counts).
- **Commands**: `PaletteCommand::MoveRepoToCategory`
- **Offered when**: a category other than the repository's exists.
- **Thread**: window; writes `config.json`.
- **Danger**: None.
- **Undo**: move it back.
- **After**: "Moved <name> to <category>"; a closed category stays closed and counts it.
- **Refuses**: "There is no other category: add one with New Category in the Repositories view"; with no repository
  "Open a repository first".
- **Settings**: `ctrlgit.repoGroups`.
- **Tested by**: `e2e_tests/repos.rs::e2e_a_repository_row_has_a_menu_and_its_buttons_on_hover`,
  `e2e_tests/repos.rs::e2e_a_repository_dragged_onto_another_category_moves_there`,
  `e2e_tests/palette.rs::e2e_the_palette_opens_a_repository_here_or_behind_and_moves_it_to_a_category`.

Acceptance:

- [ ] *Move to Category → Work* on `other` puts it in `Work` only and says "Moved other to Work".
- [ ] *New Category…* in that menu names a new category and moves the repository into it.
- [ ] The palette's second step lists only the categories the repository shown is not in.

### `repo.categories` — Add, rename and delete categories

Names the groups of the Repositories view.

- **Kind**: Operation
- **Function**: `CtrlGitConfig::add_group(name)`, `rename_group(old, new) -> bool`, `remove_group(name)`,
  `group_name_taken(name, except) -> bool`.
- **Implemented in**: `crates/ctrlgit-core/src/config.rs`; `crates/ctrlgit-ui/src/sidebar/mod.rs` (*New Category*, the
  category's `…` menu with *Rename Category*, *Delete Category* (*Delete Category…* when it holds repositories).
- **Entry points**: *New Category* under the title; a category's `…` (either mouse button) or a right click on its row.
- **Offered when**: the Repositories view is shown.
- **Thread**: window; writes `config.json`.
- **Asks**: *Delete Category…* of a category with repositories asks under its row: *Delete the category '<name>'? Its
  N repositories move to '<first category left>'; nothing is removed from disk.*, **Cancel** / **Delete Category**
  (interface review 0.33, B4: it went at once). An empty category goes at once.
- **Danger**: Confirm: deleting a category moves its repositories into the first category (or a new *Repositories*).
- **Undo**: rename or create it again.
- **Refuses**: a name another category has, whatever its case and the spaces at its ends: the row stays open and says
  "A category named '<name>' exists"; an empty name is not taken.
- **Settings**: `ctrlgit.repoGroups`.
- **Tested by**: `e2e_tests/repos.rs::flowb_renaming_a_category_to_a_name_in_use_does_not_make_two`,
  `e2e_tests/repos.rs::e2e_a_category_menu_opens_with_a_left_click`,
  `e2e_tests/repos.rs::e2e_the_new_category_row_keeps_its_buttons_in_the_sidebar`,
  `e2e_tests/repos.rs::flowb_category_headers_scrolled_away_stay_inside_the_list`,
  `e2e_tests/repos.rs::repo_categories__e2e_deleting_a_category_with_repositories_asks_where_they_go`.

Acceptance:

- [ ] Renaming `Later` to ` work ` while `Work` exists leaves one `Work`, says "A category named 'work' exists" and keeps
      the row open.
- [ ] Deleting a category with two repositories asks first, naming where they go; confirmed, both are in the first
      category left; **Cancel** keeps it. An empty category is deleted without a question.

### `repo.remove-from-list` — Remove a repository from CtrlGit

Takes a repository off CtrlGit's lists; the folder stays on disk.

- **Kind**: Operation
- **Function**: `CtrlGitApp::remove_repository_from_list(&mut self, path)`, then `remove_repository_confirmed(path)`
  and `CtrlGitConfig::remove_repo(path)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs`; `crates/ctrlgit-core/src/config.rs`.
- **Entry points**: the ✕ of a row of the Repositories view (under the pointer), *Remove from CtrlGit* in its menu.
- **Offered when**: the Repositories view is shown.
- **Asks**: *Remove Repository from CtrlGit?* when it is the repository shown and leaving loses work not saved, with
  **Stay (Esc)** and **Leave anyway**.
- **Thread**: window; writes `config.json`.
- **Danger**: Confirm only for work not saved; nothing on disk is touched.
- **Undo**: open it again (`repo.open`).
- **After**: it leaves the recent list, its category, the tabs (its tab closes, as `repo.close-tab`: a commit message being
  written there goes to its previous messages) and `ctrlgit.lastOpenedRepo`; the last
  tab goes back to the first screen; "Removed <name> from CtrlGit (the folder stays on disk)".
- **Settings**: `ctrlgit.recentRepos`, `ctrlgit.repoGroups`, `ctrlgit.openRepoTabs`.
- **Tested by**: `e2e_tests/repos.rs::flowb_remove_the_open_repository_with_its_x`,
  `e2e_tests/dialogs.rs::e2e_removing_the_only_tab_names_its_questions_now_not_later`.

Acceptance:

- [ ] ✕ on the repository shown, its only tab, shows the first screen and says "Removed <name> from CtrlGit (the folder
      stays on disk)"; the folder is still there.
- [ ] ✕ on a repository with a tab in the background closes that tab only.

### `repo.refresh` — Refresh the repository

Reads the repository again: history, refs, working changes, stashes, submodules.

- **Kind**: Read
- **Function**: `CtrlGitApp::refresh_state(&mut self)` → `start_refresh(announce, full)` →
  `ctrlgit_core::refresh_what_is_shown(root, limit, filter, scope, &config, cursor, &shown)`
  (`crates/ctrlgit-core/src/repo.rs`), `shown` being the graph's commits (`rows::Shown`); `refresh_asked` for `F5`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/refresh.rs`; the answer in `app/messages.rs`; what the rows of two reads
  share in `crates/ctrlgit-core/src/rows.rs`.
- **Entry points**: `F5` (`Shortcut::Refresh`; it waits while a dialog, the palette or a menu is open), *Repository → Refresh*,
  the command palette.
- **Commands**: `PaletteCommand::Refresh`
- **Offered when**: a repository is open.
- **Plan**: none in an ordinary repository with the built-in reader (gitoxide); git where it cannot answer as git would,
  and for everything with *Read backend: Git only*. In a repository whose references are in a *reftable* (`git init
  --ref-format=reftable`) git reads them (8 commands for a full refresh, one for a tick), and what its files do not say,
  the branch checked out and a stopped cherry-pick or revert, once for each change of its tables (`git::reftable`). In a
  linked worktree where an `includeIf "gitdir:…"` gives git other settings than the main one's, git reads everything.
- **Thread**: background (`ctrlgit-bg-refresh`); a refresh asked while one runs is kept and runs after it; one whose
  repository was left meanwhile is dropped. What was read is shown once no button of the mouse is down over the window, in the
  frame after the one it is let go in, so that a click is on the row or the menu entry that was pressed
  (`messages::Press`), and the repository is read once more for what changed meanwhile; at once when the pointer or the focus
  has left the window since the press. Pull requests are read again too when the remote is on a hosting service.
  The built-in reader looks for untracked files on several threads (`git::untracked_walk`), beside its comparison of
  the tracked files, when the index has a folder of 64 tracked files or more to share out (else, as in a small
  submodule, on one thread it starts no other for); with a sparse index `git::status_choice` may use `git status`
  instead. A walk that fails sends the status to git, and the log names what failed. A folder that cannot be read
  among the untracked files is passed over, as git passes over it (with a warning on its error output) and lists the
  rest: the walk (gix-dir 0.33) counts it, and the log says how many. A folder holding tracked files that cannot be
  looked into still sends the status to git. A tracked file where a repository now stands (a clone made where a file
  was, ignored or not) reads as git's ` T` when that repository's `HEAD` resolves, else ` D`, and its folder is never
  listed untracked while the index has its name (git's `index_name_is_other`); each file deleted from the working tree
  is looked at once for it, a folder already missing once for all the files it held. Each gitlink is compared with
  the HEAD of its repository from a few of its files, and a submodule that moved counted ahead and behind in process,
  on at most 8 threads; the list of changes is gone over a fixed number of times whatever the submodules. A file with
  a `working-tree-encoding` is converted as git converts it (gitoxide 0.91): `UTF-16` with a BOM and `ISO-8859-1`
  everywhere; on Linux also `windows-1252`, `ISO-8859-15`, `Shift_JIS`, `GBK`, … (its `encoding-western`,
  `encoding-legacy` and `encoding-asian` tables, glibc's, as git's there). What gitoxide cannot convert as git does
  fails the read, and the status goes to git: those tables on Windows and macOS, whose git converts with another
  iconv (Git for Windows' refuses GBK's 0x80, which glibc reads as €), a name it does not know, and `UTF-16` without
  a BOM, which git compares unconverted (`BOM is required`). A submodule
  with such a file is not read by the periodic tick, which reads submodules in process only: it shows what the last
  full refresh found.
- **What is not read again**: the refresh that ends every action (a stage, a commit, a fetch) reads from their objects only
  the commits the graph has not. Where the history did not move (the same files, commits at the references, stashes, cuts of
  the history and view) the rows, their lines and the pages loaded stay as they are, and nothing is walked (the WIP row that
  comes or goes is followed by the graph: `graph.lanes`); where it did, it is
  walked over the commits at hand and laid out again. A commit git gave (a path filter, a shallow clone, grafts, replaced
  objects, a *reftable*, in-process reads off) is never given again to the walk in process: git can write other parents for
  it. `F5`, and the opening the *Performance Report* times, take nothing from the graph nor from what was read of the disk
  before; with a search on, the graph's commits are read once it is closed. Rows that end where the history could not be read
  (a commit missing, a disk that did not answer) are not taken for the whole of it. The commits are kept by the tab that
  shows them alone: left past its first page, they go. How far a branch is from its upstream is counted once for the two
  commits. The repository is opened again when the objects replaced (`git replace`) are others than when it was opened: until
  then what goes by a commit's parents is git's to read.
- **The view**: commits that come above the ones in view leave those where they are; a view at the top stays there, and shows
  them. Where more came than there are rows loaded under the view, as many more are read, 50 000 at most: past them the view
  stays at its height, over others. Of the commits in view, the first still in the graph is the one held, when the one on top was rewritten. Scrolled, while it was read, to where its rows
  do not reach, the graph is read once more for them, and then shown wherever the view is by then.
- **When the repository can't be read** (its folder gone with a network or a disk) no more commits are asked for until a
  refresh can read it, and then the pages go on by themselves.
- **After**: "Repository refreshed" (unless something else waits to be said); a part that could not be read is named
  instead (`repo.unread-part`). The index is read again when its size or time is another one, an older one included, or,
  while it was written in the last 3 seconds, when its checksum is.
- **Refuses**: "Open a repository first"; the repository's `.git` is gone (a submodule deinitialized in a terminal, a
  folder moved): *This is no longer a Git repository, its .git is gone: '<path>'. CtrlGit does nothing there: git would act
  on the repository above it, if there is one.* (in the colour and with the room of a warning), what was read last staying on screen. No action runs there either, with
  the same sentence: every git CtrlGit starts looks at its folder first (`git::exec::git_command`), as git goes up to the
  repository above; the service's CLI (`gh`, `glab`) does not start there either, nor where the `.git` is empty.
  On Linux and macOS, a file git reads first (`HEAD`, the index, the settings, `info/exclude`, a reference, its log, a table of them) that is a FIFO or a
  device, but the null one: *This repository can't be read: '<file>' is not a regular file.*, and no git starts there; as the
  repository opens, those of its linked worktrees, of the submodules kept in its Git folder and the ones `core.excludesFile` and `core.attributesFile` name too. Of a stopped
  operation, a file that is not a regular one, or is over 16 MB, is as one not there.
- **Settings**: `ctrlgit.git.inProcessReads`, `ctrlgit.graph.initialLoadCommits`.
- **Uses**: `repo.auto-refresh`, `repo.unread-part`, `graph.show`, `changes.show`, `pr.list`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_refresh__e2e_f5_while_scrolling_says_when_it_is_done`,
  `crates/ctrlgit-core/src/git/inproc_cache.rs::repo_refresh__a_read_begun_before_a_commit_was_replaced_is_not_kept`,
  `crates/ctrlgit-core/tests/history_pages.rs::repo_refresh__replaced_objects_that_are_not_used_have_nothing_read_again`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_refresh__e2e_f5_with_a_search_on_reads_from_the_disk_once`,
  `crates/ctrlgit-core/tests/history_pages.rs::repo_refresh__the_details_of_a_commit_replaced_are_read_again`,
  `crates/ctrlgit-core/tests/history_pages.rs::repo_refresh__a_commit_replaced_as_it_reads_is_left_to_git`,
  `crates/ctrlgit-core/tests/history_pages.rs::repo_refresh__a_commit_replaced_or_put_back_while_open_is_read_as_git_reads_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_refresh__e2e_f5_holds_the_view_and_reads_no_further_than_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_refresh__e2e_pages_asked_while_it_reads_on_for_the_view_are_right`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_refresh__e2e_the_commits_in_view_are_not_looked_for_without_end`,
  `crates/ctrlgit-core/tests/history_pages.rs::repo_refresh__a_still_history_is_not_walked_and_a_moved_one_reads_what_came`,
  `history_pages.rs::repo_refresh__rows_git_gave_are_never_given_again`,
  `crates/ctrlgit-core/src/rows.rs::repo_refresh__a_row_of_git_is_not_at_hand`,
  `crates/ctrlgit-core/src/rows.rs::repo_refresh__a_list_changed_is_of_no_read`,
  `history_pages.rs::repo_refresh__a_history_cut_with_no_reference_moved_is_read_again`,
  `history_pages.rs::repo_refresh__a_commit_lost_is_said_when_all_is_read_again`,
  `history_pages.rs::repo_refresh__a_branch_that_did_not_move_is_not_counted_against_its_upstream_again`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_refresh__e2e_a_stage_keeps_the_rows_the_lines_and_the_page_on_its_way`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_refresh__e2e_a_click_is_on_what_was_pressed_though_a_refresh_comes`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::repo_refresh__e2e_a_button_let_go_outside_the_window_holds_nothing`,
  `crates/ctrlgit-core/src/git/gitdir.rs::repo_refresh__a_head_that_went_and_came_back_is_another`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_f5_reads_all_again_though_nothing_moved`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_the_commits_shown_are_not_kept_twice`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_commits_show_by_themselves_in_a_reftable_repository`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_f5_with_a_search_on_reads_the_graph_once_it_is_closed`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_f5_says_a_commit_is_lost_each_time`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_a_history_unreadable_for_a_moment_does_not_end_there`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_a_commit_missing_past_the_first_page_is_looked_for_again`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_the_last_page_that_comes_before_the_refresh_ends_the_history`,
  `e2e_tests/kept_rows.rs::repo_refresh__e2e_pages_that_cross_refreshes_give_the_history_of_git`,
  `history_pages.rs::repo_refresh__a_branch_moved_within_one_tick_of_the_clock_is_seen`,
  `e2e_tests/graph.rs::repo_refresh__e2e_a_still_history_keeps_its_lines_and_f5_lays_them_out_again`,
  `unread_parts.rs::repo_refresh__an_index_with_the_same_or_an_older_time_is_read_again`,
  `unread_parts.rs::repo_refresh__a_linked_worktree_takes_only_the_settings_meant_for_it`,
  `crates/ctrlgit-core/tests/reftable.rs::repo_refresh__a_reftable_repository_shows_what_git_has`,
  `reftable.rs::repo_refresh__a_commit_from_a_terminal_shows_in_a_reftable_repository`,
  `crates/ctrlgit-core/tests/state_files.rs::repo_refresh__a_state_file_with_a_value_that_is_not_an_object_id_is_ignored`,
  `crates/ctrlgit-core/tests/git_files_not_waited_on.rs::repo_refresh__no_file_of_a_stopped_operation_is_waited_on`,
  `git_files_not_waited_on.rs::repo_refresh__no_file_of_a_worktree_or_a_submodule_is_waited_on`,
  `git_files_not_waited_on.rs::repo_refresh__no_log_of_a_reference_is_waited_on`,
  `git_files_not_waited_on.rs::repo_refresh__no_file_of_a_reftable_is_waited_on`,
  `git_files_not_waited_on.rs::repo_refresh__an_exclude_file_that_is_the_null_device_is_read`,
  `refresh_ops.rs::full_refresh_runs_no_git_in_an_ordinary_repository`,
  `inproc_vs_cli.rs::repo_refresh__untracked_files_walked_on_several_threads_are_the_ones_git_lists`,
  `inproc_vs_cli.rs::working_tree_status_matches_git`, `inproc_vs_cli.rs::status_follows_show_untracked_files_in_process_and_with_git`,
  `git/untracked_walk.rs::repo_refresh__a_small_index_starts_no_thread_to_walk_for_untracked_files`,
  `git/untracked_walk.rs::repo_refresh__an_unreadable_folder_is_passed_over_as_git_passes_it`,
  `inproc_vs_cli.rs::repo_refresh__an_unreadable_folder_lists_what_git_lists`,
  `git/untracked_walk.rs::repo_refresh__the_walk_says_the_failure_it_stopped_for`,
  `refresh_ops.rs::idle_refresh_runs_no_git_and_stashes_need_no_rev_list`,
  `many_submodules.rs::repo_refresh__the_changes_are_gone_over_a_few_times_whatever_the_submodules`,
  `many_submodules.rs::repo_refresh__a_tick_with_submodules_in_deep_folders_runs_no_git`,
  `e2e_tests/diffs.rs::e2e_diffs_and_refreshes_start_no_git_process`,
  `e2e_tests/jobs.rs::e2e_a_refresh_started_before_a_local_job_finished_is_not_shown`,
  `inproc_vs_cli.rs::repo_refresh__a_file_in_utf16_written_big_endian_reads_as_git_reads_it`,
  `inproc_vs_cli.rs::repo_refresh__a_file_in_latin1_with_bytes_0x80_to_0x9f_reads_as_git_reads_it`,
  `inproc_vs_cli.rs::repo_refresh__a_file_in_another_encoding_reads_as_git_reads_it`,
  `inproc_vs_cli.rs::repo_refresh__a_file_in_utf16_without_a_bom_is_read_by_git`,
  `inproc_vs_cli.rs::repo_refresh__a_file_in_an_encoding_not_known_here_is_read_by_git`,
  `inproc_vs_cli.rs::repo_refresh__a_gitattributes_on_disk_with_an_encoding_reads_as_git_reads_it`,
  `inproc_vs_cli.rs::repo_refresh__a_submodule_replaced_by_a_file_reads_as_git_reads_it`,
  `inproc_vs_cli.rs::repo_refresh__an_executable_replaced_by_a_symbolic_link_reads_as_git_reads_it`,
  `repository_gone.rs::repo_refresh__a_repository_without_its_git_folder_is_said_not_the_one_above`,
  `repository_gone.rs::repo_gone__no_action_reaches_the_repository_above`,
  `repository_gone.rs::pr_checkout__a_repository_without_its_git_folder_never_reaches_the_one_above`.

Acceptance:

- [ ] `F5` in an ordinary repository starts no git process and says "Repository refreshed".
- [ ] A commit made in a terminal shows in the graph after `F5`.
- [ ] With no repository, *View: Refresh Repository* says "Open a repository first".
- [ ] With 250 commits loaded, a stage reads and lays out none of them again, and a commit made in a terminal reads one; `F5`
      then reads all of them.
- [ ] A commit replaced (`git replace --graft`) and put back in a terminal, the repository open: at the next refresh the graph has
      the commits of `git log`, and the branch is as far from its upstream as `git status` says.
- [ ] Out of a path filter, and in a shallow clone completed with no reference moved, the graph has every commit, with the
      parents its object records.
- [ ] With a commit lost from the repository, `F5` shows the ones above it and says which is missing.
- [ ] With 20 branches behind or ahead of their upstream, a refresh after which none moved counts none again.
- [ ] With the tab of a submodule shown, `git submodule deinit -f` in a terminal: within a few seconds the status bar says
      *This is no longer a Git repository, its .git is gone: …*, and the parent's branch and changes never show in that tab.
- [ ] In a repository with untracked files at every depth, ignored folders inside tracked ones and a repository
      inside, the built-in reader lists what `git status --porcelain --untracked-files=all` lists, read after read.
- [ ] A repository cloned where a committed file `f` was lists ` T f` and no `f/`, as `git status --porcelain` does.
      After `git rm --cached f` it lists `D  f` and `?? f/`, as git does.
- [ ] A refresh with submodules in folders so deep that their `.git` file's relative path is over 260 characters starts
      no git on Windows.
- [ ] A committed file with `working-tree-encoding=UTF-16` (big-endian, with a BOM) or `ISO-8859-1` (bytes 0x80–0x9F)
      is not listed while unchanged, its content read again; once edited, its status and its diff are git's, read by
      the built-in reader. The same on Linux for `windows-1252`, `ISO-8859-15`, `Shift_JIS` and `GBK`; on Windows and
      macOS those are read by git.
- [ ] A submodule whose folder became a file is listed ` T sub` alone, and an executable replaced by a symbolic link
      ` T`, as `git status --porcelain` lists them.
- [ ] With folders the user cannot read among untracked files, the built-in reader lists what `git status
      --porcelain --untracked-files=all` lists, and starts no git; a folder of tracked files it cannot look into sends
      the status to git.
- [ ] On 100 000 files (`bench_repos.py files`), the *Performance Report* gives the status read again within
      1.2 × `git status`, on Linux and on Windows.

### `repo.unread-part` — What could not be read

Says which part of the repository could not be read and why, and goes on showing it as it was, so that a failed read is
never taken for *no changes*, *no branches* or *no stashes*.

- **Kind**: View
- **Function**: `CtrlGitApp::render_unread_note(&mut self, ui)`; what it says is `RepoState::unread`, filled by the
  refresh (`crates/ctrlgit-core/src/unread.rs`: `UnreadPart { part, why, only, kept }`), with
  `RepoState::keep_what_was_read(&mut self, before)` and `RepoState::not_read(parts) -> Option<String>`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/unread.rs` (the note, and the parts each action goes by),
  `app/messages.rs` (what was shown is put back before anything is decided on the new state), `sidebar/mod.rs`
  (`unread_row`), `inspector/mod.rs`, `graph/canvas.rs`.
- **Entry points**: a note above the graph, *Can't read the changes*, with git's words (six lines at most; the Git
  Console has them all), **Try Again** and **Dismiss** (until something else can't be read); the same words in place of the
  part: at the top of its sidebar section, of the lists of changes, in the middle of a graph with no rows.
- **Offered when**: a part could not be read: the commit checked out, the branches and tags, the history, the changes,
  the operation in progress, the stashes, the worktrees, the submodules, the remotes, git's settings. One reason that
  takes several is said once.
- **Reads**: nothing of its own; the refresh's (`repo.refresh`). With the commit checked out unread, the changes and the
  history count as unread too: git answers, with every file staged.
- **Plan**: none; when git's list of branches fails, three commands more look for the ones whose commit is missing.
- **Thread**: *window*, drawing only.
- **After**: the part stays as last read, *Shown as last read, until it can be read again.*; opened with it unread, its
  list has no count and nothing is said to be clean. A branch or a tag git leaves out because its file is damaged, or its
  commit missing, is named and the others are listed, with their history. Hidden branches, the solo, the selection and
  the sides picked in the merge tool stay, also what was hidden when the repository is opened with it unread. The submodules
  stay with the changes and are read again with them; a worktree that comes, goes or moves is shown meanwhile. The changes
  are read again at every tick; the rest after 10 seconds, then each time twice as late up to five minutes, on `F5`,
  which shows a dismissed note again, and when the repository's files change.
- **Refuses**: what goes by the part is off, or says *Not now: the changes can't be read (…)*: Stage, Discard, Stash and
  Commit with the changes; Pop, Apply and Drop with the stashes; Merge, Rebase, Reset, Pull and Undo with the commit
  checked out or the operation; Push, and what renames or deletes branches, with the branches; the submodules', the
  worktrees' and the remotes' own actions with theirs; the solo with the history, whose rows are another view's. What acts on a commit by its id goes on with the history unread;
  *Abort* and *Skip* with the changes unread.
- **Uses**: `repo.refresh`, `graph.show`, `changes.show`, `stash.list`, `worktree.list`.
- **Tested by**: `crates/ctrlgit-core/tests/unread_parts.rs::repo_refresh__a_part_git_cannot_read_is_named_not_empty`,
  `unread_parts.rs::graph_show__a_new_repository_is_still_empty_with_no_error`,
  `unread_parts.rs::repo_refresh__a_damaged_branch_is_named_and_the_others_are_listed`,
  `unread_parts.rs::repo_refresh__a_failed_status_keeps_the_changes_and_comes_back`,
  `unread_parts.rs::repo_refresh__what_was_shown_stays_while_a_part_is_unread`,
  `unread_parts.rs::repo_refresh__the_submodules_kept_with_the_changes_are_read_again_with_them`,
  `unread_parts.rs::worktree_list__one_that_comes_is_listed_though_the_changes_cannot_be_read`,
  `unread_parts.rs::graph_show__a_repository_opened_with_its_branch_damaged_shows_the_others`,
  `unread_parts.rs::repo_refresh__the_history_stays_whatever_is_hidden_meanwhile`,
  `unread_parts.rs::graph_solo__a_damaged_branch_does_not_show_the_history_of_another`,
  `unread_parts.rs::repo_refresh__a_damaged_head_keeps_the_worktrees_and_names_no_branch`,
  `unread_parts.rs::repo_refresh__a_tag_whose_commit_is_missing_is_named_and_the_others_are_listed`,
  `unread_parts.rs::repo_refresh__a_damaged_index_is_named_with_the_way_out`,
  `unread_parts.rs::repo_refresh__a_damaged_index_of_a_sparse_checkout_is_named_with_the_way_out`,
  `reftable.rs::repo_refresh__a_cut_index_of_a_reftable_repository_lists_no_false_deletion`,
  `unread_parts.rs::repo_refresh__an_index_that_cannot_be_opened_is_not_called_damaged`,
  `unread_parts.rs::bisect_show__stays_while_the_references_cannot_be_read`,
  `crates/ctrlgit-core/src/repo.rs::repo_refresh__an_unread_part_is_tried_again_later_and_later`,
  `crates/ctrlgit-core/tests/unread_reads.rs::a_read_that_fails_is_not_an_empty_answer`,
  `e2e_tests/unread.rs::graph_hide_ref__e2e_what_is_hidden_stays_when_it_cannot_be_read_at_the_opening`,
  `e2e_tests/unread.rs::graph_solo__e2e_another_branch_can_be_shown_alone_when_the_one_shown_is_damaged`,
  `e2e_tests/unread.rs::operation_banner__e2e_unread_changes_are_never_all_conflicts_resolved`,
  `e2e_tests/unread.rs::repo_refresh__e2e_the_selection_stays_and_refresh_shows_a_note_dismissed`,
  `e2e_tests/unread.rs::repo_refresh__e2e_a_failed_status_keeps_the_picks_of_the_merge_tool`,
  `e2e_tests/unread.rs::repo_refresh__e2e_changes_that_cannot_be_read_are_never_a_clean_tree`,
  `e2e_tests/unread.rs::graph_show__e2e_a_damaged_branch_is_said_above_the_graph_not_shown_detached`,
  `e2e_tests/unread.rs::stash_list__e2e_an_unread_list_stays_and_pops_nothing`,
  `e2e_tests/unread.rs::graph_show__e2e_a_new_repository_says_nothing_of_unread_parts`.

Acceptance:

- [ ] With sides picked in the merge tool and not saved, a required filter whose program is gone (Git LFS removed) and a
      file of it changed: the merge tool stays with its picks, and the note says *Can't read the changes* with git's words.
- [ ] There the list of changes stays as it was, **Stage all**, **Unstage all**, the signs of each row and **Commit** are off, and never *Working tree clean*.
- [ ] With `.git/refs/heads/<branch>` of the branch checked out emptied, the graph, the branch and the changes stay, no
      *detached* and no file staged, and the note gives the commit whose id to write in the file.
- [ ] With the file of another branch emptied, the note names it, and the graph shows every other branch.
- [ ] With `.git/index` cut in half, the note says the index is damaged and to run `git reset`; during a merge, `git
      read-tree HEAD` instead.
- [ ] A new repository, one with no remote, stash or tag, an orphan branch and a detached `HEAD` show no note.

### `repo.auto-refresh` — Refresh by itself and the watcher

Keeps what the window shows current: a cheap read every few seconds, at once when refs move, and when the window gets
the focus back.

- **Kind**: Read
- **Function**: `CtrlGitApp::refresh_incremental(&mut self)`; the watcher
  `ctrlgit_core::watcher::start_watcher(root, changed_tx) -> AppResult<WatcherHandle>`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/messages.rs` (the timer, the focus, the watcher's channel);
  `crates/ctrlgit-core/src/watcher.rs`; `app/repo_tabs.rs` (one watcher per repository shown).
- **Entry points**: none: by itself.
- **Reads**: with the history unchanged, only the working tree; history again when refs moved.
- **Plan**: none in an ordinary repository with the built-in reader.
- **Thread**: background; the watcher on its own thread (`ctrlgit-watcher`), asleep until a change; nothing per frame
  but an `Instant` compared and a channel looked at.
- **After**: the timer runs every `ctrlgit.repository.refreshIntervalSeconds` (1 to 60, default 5), at least 30 seconds
  while the window is in the background; getting the focus back refreshes at once and reads the submodules. The watcher
  looks at the Git folder (not its subfolders), the common Git folder and `refs/` (recursive), counts only `HEAD`,
  `packed-refs`, `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD` and files under `refs`, never `*.lock`, `FETCH_HEAD`,
  `ORIG_HEAD` or `index`; it says a change 500 ms after the last one, at most every 1.5 s. When the system lost
  notifications (its queue was full) that counts as a change too. Nothing runs while the Performance Report measures.
- **Settings**: `ctrlgit.repository.refreshIntervalSeconds`.
- **Uses**: `repo.refresh`.
- **Tested by**: `watcher.rs::a_change_is_said_once_and_the_thread_ends_with_its_handle`,
  `watcher.rs::only_history_files_trigger_a_refresh`,
  `watcher.rs::repo_auto_refresh__lost_notifications_count_as_a_change`,
  `watcher.rs::repo_auto_refresh__follows_folders_of_refs_made_removed_and_made_again`,
  `watcher.rs::repo_auto_refresh__sees_the_changes_of_a_linked_worktree`,
  `watcher.rs::repo_auto_refresh__sees_a_merge_that_waits_for_its_commit`,
  `watcher.rs::repo_auto_refresh__a_git_folder_that_goes_stops_nothing`,
  `refresh_ops.rs::idle_refresh_runs_no_git_and_stashes_need_no_rev_list`,
  `e2e_tests/graph.rs::e2e_incremental_refresh_picks_up_external_edits_and_commits`.
- **Differs**: the watcher's message is read only when a frame is drawn (`crates/ctrlgit-ui/src/app/messages.rs:133`)
  and does not ask for one: in a window that is still, a commit made in a terminal shows at the next timed refresh,
  not within about 2 seconds.

Acceptance:

- [ ] A file edited outside CtrlGit shows in the working changes within the refresh interval, with no click.
- [ ] A commit made in a terminal moves the graph within about 2 seconds, through the watcher.
- [ ] A change of `index` or `FETCH_HEAD` alone does not wake the watcher; a change under `refs/heads` does.
- [ ] The idle refresh of an ordinary repository starts no git.

### `repo.reveal-in-file-manager` — Reveal the repository in the file manager

Opens the repository's folder in the system's file manager.

- **Kind**: Operation
- **Function**: `crate::external::open(ctx, path, failure)` (the system's opener, detached).
- **Implemented in**: the palette arm in `app/actions.rs`; *Repository → Reveal in File Manager* in `app/top_bar.rs`; the
  action bar's **Folder** in `app.rs`; a row of the Repositories view (`SidebarAction::RevealPath` →
  `CtrlGitApp::reveal_path_in_folder`).
- **Entry points**: **Folder** in the action bar (*Open the repository folder in the file manager*), *Repository →
  Reveal in File Manager*, *Reveal in File Manager* in a Repositories view row's menu, the command palette.
- **Commands**: `PaletteCommand::RevealInFileManager`
- **Offered when**: a repository is open.
- **Thread**: the opener on a thread of its own.
- **Danger**: None.
- **Undo**: not applicable.
- **After**: "Opened '<folder>' in file manager"; if the system cannot open it, "Could not reveal '<folder>' in file
  manager: <error>".
- **Refuses**: "Open a repository first".
- **Tested by**: `e2e_tests/repos.rs::e2e_a_repository_row_has_a_menu_and_its_buttons_on_hover` (the entry is listed).
- **Differs**: the palette runs the Repository menu's code, not the action bar's: **Folder** says "Opened repository in
  file manager" and "Could not open file manager: <error>" (`app.rs:3282`), the palette and the menu "Opened '<folder>'
  in file manager" (`app/actions.rs:1463`), where the `feature-completeness` skill wants the button's method called.

Acceptance:

- [ ] *Repository: Reveal in File Manager* opens the repository's root folder and says "Opened '<root>' in file
      manager".
- [ ] **Folder** and the palette say the same thing (wanted).

### `repo.open-in-terminal` — Open the repository in a system terminal

Starts the system's terminal in the repository's root, outside CtrlGit (not `app.terminal-drawer`).

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::open_terminal(path: &str) -> Result<(), String>`.
- **Implemented in**: `crates/ctrlgit-core/src/ops/tools.rs`; the palette arm in `app/actions.rs`; *Repository → Open in
  Terminal* in `app/top_bar.rs`; **Open in Terminal** of the action bar in `app.rs`; a Repositories view row
  (`SidebarAction::TerminalPath`).
- **Entry points**: **Open in Terminal** in the action bar (*Open a system terminal in the repository root*; named as the
  menu's entry, apart from the status bar's *Terminal* drawer), *Repository →
  Open in Terminal*, *Open in Terminal* in a Repositories view row's menu, the command palette.
- **Commands**: `PaletteCommand::OpenInTerminal`
- **Offered when**: a repository is open.
- **Plan**: Windows: `wt.exe -d <root>`, else `cmd.exe /c start cmd.exe` in the root. macOS: `open -a Terminal <root>`.
  Linux: `$TERMINAL`, then `xdg-terminal-exec --dir=<root>`, then the first of `foot`, `x-terminal-emulator`,
  `gnome-terminal`, `ptyxis`, `alacritty`, `kitty`, `konsole`, `wezterm`, `xfce4-terminal`, `xterm` found on `PATH`
  (with its working-folder option), then the system's opener on the folder.
- **Thread**: window: the `PATH` lookups and the start happen on the click.
- **Danger**: None.
- **Undo**: not applicable.
- **Refuses**: "Open a repository first"; Linux with none found: "No terminal emulator found. Set $TERMINAL or install
  foot/xterm." said as "Could not open a terminal: <error>" (palette, menu), "Failed to open terminal: <error>"
  (action bar), "Error opening terminal: <error>" (Repositories view).
- **Tested by**: `e2e_tests/repos.rs::e2e_a_repository_row_has_a_menu_and_its_buttons_on_hover` (the entry is listed).
- **Differs**: the palette runs the Repository menu's code, not the action bar's, with another message
  (`app/actions.rs:1472` against `app.rs:3268`).

Acceptance:

- [ ] On Linux with `TERMINAL` set, *Repository: Open in System Terminal* starts it with the repository's root as
      its working folder.
- [ ] On Linux with no terminal found, the status bar says "Could not open a terminal: No terminal emulator found. Set
      $TERMINAL or install foot/xterm.".

### `repo.open-in-editor` — Open the repository in the external editor

Opens the repository's folder in the editor of *Settings → External Tools*.

- **Kind**: Operation
- **Function**: `ctrlgit_core::open_in_editor(path: &str, command: &str) -> Result<(), String>`;
  `CtrlGitApp::open_repository_in_external_editor(&mut self)`.
- **Implemented in**: `crates/ctrlgit-core/src/ops/tools.rs` (`open_in_editor`, `build_editor_args`,
  `is_editor_available`, `editor_display_name`); `crates/ctrlgit-ui/src/app.rs`; `external_editor.rs` (the menu
  entry); a Repositories view row (`SidebarAction::EditorPath`).
- **Entry points**: **Editor** in the action bar (shown only when the editor is found; tooltip *Open the repository in
  <editor>*), *Repository → Open Repository in <editor>*, *Open in <editor>* in a Repositories view row's menu, the
  command palette.
- **Commands**: `PaletteCommand::OpenInEditor`
- **Offered when**: a repository is open and the editor is found (`is_editor_available`, answered from a cache refreshed
  on a background thread every 30 s).
- **Plan**: the editor's program with its arguments and the root; VS Code, Cursor and VSCodium get `-n` (a window of its
  own) unless the command already says `-n`, `--new-window`, `-r` or `--reuse-window`.
- **Thread**: window for the start of the program.
- **Danger**: None.
- **Undo**: not applicable.
- **After**: "Opened in <editor>"; a failure: "Failed to open editor: <error>".
- **Refuses**: "No external editor found: choose one in Settings → External Tools"; the menu entry is greyed with the
  reason; "Repository path does not exist".
- **Settings**: `ctrlgit.editor.command` (default `code`), `ctrlgit.editor.autoOpen`.
- **Uses**: `diff.open-in-editor`.
- **Tested by**: `editor_name_tests.rs::an_editor_is_named_by_its_program`,
  `editor_name_tests.rs::an_editor_name_is_looked_up_once_per_command`,
  `e2e_tests/changes.rs::e2e_file_menus_name_the_built_in_and_the_external_editor`,
  `e2e_tests/repos.rs::e2e_a_repository_row_has_a_menu_and_its_buttons_on_hover`.

Acceptance:

- [ ] With `ctrlgit.editor.command = code`, *Repository: Open in External Editor* runs `code -n <root>` and says
      "Opened in VS Code".
- [ ] With an editor that is not installed, the palette says "No external editor found: choose one in Settings →
      External Tools" and the Repository menu's entry is greyed with that reason.

### `repo.first-screen` — First screen

What the window shows with no repository open: the three ways in and the repositories opened last.

- **Kind**: View
- **Function**: the "nothing open" branch of the graph tab's drawing in `crates/ctrlgit-ui/src/app/graph_tab.rs`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/graph_tab.rs` (`WELCOME_RECENT_REPOS = 8`).
- **Entry points**: a start with no repository (a first start among them), the last tab closed by
  `repo.remove-from-list`, a new tab (`repo.new-tab`).
- **Offered when**: no repository is open.
- **Plan**: none: the Git Console stays empty until a repository is opened, cloned or created.
- **Thread**: window; draws from the configuration.
- **After**: *No repository open*, *Open a folder that holds one, or clone or create one.*, **Open a Repository…**
  (`repo.open`), **Clone a Repository…** (`repo.clone`), **Create a New Repository…** (`repo.init`), and *Recent*: up
  to 8 repositories with their folders, a click opens one. The sidebar and the inspector are not drawn; in a short
  window the buttons come first and the list scrolls. The git check's banner is drawn above it.
- **Uses**: `repo.open`, `repo.clone`, `repo.init`, `repo.open-recent`, `repo.git-check`.
- **Tested by**: `e2e_tests/repos.rs::e2e_a_first_start_outside_a_repository_shows_the_first_screen_and_runs_no_git`,
  `e2e_tests/repos.rs::e2e_the_window_without_a_repository_offers_to_open_one`,
  `e2e_tests/repos.rs::e2e_the_first_screen_shows_its_ways_in_at_the_windows_smallest_size`,
  `e2e_tests/palette.rs::e2e_the_first_screen_lists_the_recent_repositories_and_says_when_git_is_missing`,
  `e2e_tests/repos.rs::repo_first_screen__e2e_compare_reflog_and_terminal_start_no_git_without_a_repository`.

Acceptance:

- [ ] A first start outside any repository shows the three buttons, no sidebar and no inspector, and the Git Console has
      no entry.
- [ ] With no repository, *Compare* and *Reflog* show the first screen and run no git; the status bar's *Terminal* is
      off and says *Open a repository first*.
- [ ] With one recent repository, *Recent* lists its name and folder; a click opens it.
- [ ] At the window's smallest size the three buttons are whole and the list scrolls.

### `repo.git-check` — Git check

Looks for git when the window opens and whenever its executable changes, and says above the graph when it is missing or
too old, with the way to fix it.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::check_git_installation() -> GitInstallation` (`Ready`, `Old`, `Missing`);
  `CtrlGitApp::keep_git_checked`, `render_git_check_banner`.
- **Implemented in**: `crates/ctrlgit-core/src/ops/tools.rs` (`RECOMMENDED_GIT = (2, 39)`, `parse_git_version`);
  `crates/ctrlgit-ui/src/app/git_check.rs`.
- **Entry points**: by itself; **Check Again** on the banner.
- **Offered when**: always, with or without a repository (the banner is above the graph and above the first screen).
- **Plan**: `git --version` with the git of Settings or the one on `PATH`, run in the temporary folder, not logged in the
  Git Console.
- **Thread**: background (`ctrlgit-git-check`); each frame only compares the executable wanted with the one checked.
- **After**: missing: *Git was not found* (red) with "CtrlGit runs git for everything. Install Git, or choose its
  executable in Settings → General. (<reason>)"; older than 2.39: "<git version …> is older than Git 2.39" (yellow)
  with "CtrlGit is tested with Git 2.39 and later. …". Buttons: **Choose Git Executable…** (*Settings → General*),
  **Download Git** (opens `https://git-scm.com/downloads`), **Check Again**, and **Dismiss** for an old git only (until
  the executable changes). The menus grey out what this git cannot do (the conflict preview).
- **Settings**: `ctrlgit.git.useCustomExecutable`, `ctrlgit.git.executablePath`.
- **Uses**: `settings.open`, `merge.preview-conflicts`.
- **Tested by**: `e2e_tests/palette.rs::e2e_the_first_screen_lists_the_recent_repositories_and_says_when_git_is_missing`,
  `e2e_tests/settings.rs::e2e_settings_choose_a_custom_git_executable`,
  `e2e_tests/settings.rs::e2e_settings_a_custom_git_path_is_used_once_confirmed`,
  `e2e_tests/file_views.rs::settings_git_executable__e2e_the_git_on_path_is_looked_up_off_the_window_thread`,
  `git_check.rs::an_old_git_is_said_with_the_guard_tested_from_the_recommended_version`.

Acceptance:

- [ ] With a custom executable `no-such-git.exe`, *Git was not found* and **Choose Git Executable…** appear above the
      graph; the custom executable turned off, the banner goes once git is found.
- [ ] `git version 2.38.5` gives the old git's banner with **Dismiss**; `git version 2.39.0` gives none.
- [ ] `git version 2.47.1.windows.1` is read as 2.47.1.
- [ ] The check adds no entry to the Git Console.

### `repo.trust` — Trust a repository that runs commands of its own

Before CtrlGit reads a repository whose own settings or hooks would make git run programs while it only reads, it lists
them and asks.

- **Kind**: Operation
- **Function**: `ctrlgit_core::trust::commands_run_by(root) -> Vec<RepoCommand>`, `trust_key(root) -> Option<String>`,
  `is_trusted(trusted, key) -> bool`; `trust_nested::commands_in_the_index(root) -> AppResult<Vec<RepoCommand>>`;
  `CtrlGitApp::start_trust_check`, `take_trust_check`, `ask_about_a_submodule_that_came`, `dont_open`.
- **Implemented in**: `crates/ctrlgit-core/src/trust.rs`, `trust_nested.rs`; `crates/ctrlgit-ui/src/app/repo_tabs.rs`;
  `app/prompt_modal.rs` (`PromptModal::TrustRepository`, `trust_question`, `trust_lines`); `app/dialog_runs.rs`
  (`DialogRun::TrustRepository`, `DialogRun::DontOpen`); the list in *Settings → Git & Identity → Trusted
  Repositories*.
- **Entry points**: any opening of a repository not trusted and not yet found to run nothing this session (`repo.open`,
  `repo.open-recent`, a switch of tab restored at startup, a drop, the start); a submodule that comes to a repository
  already open, or that a commit would bring to it, and whose folder is already a repository.
- **Offered when**: the repository's `.git/config` (or what it includes, or a worktree's `config.worktree`), its hooks,
  its submodules' at any depth, or the cases the guide lists, would run a command; ordinary repositories open directly.
  Of a merge strategy the settings name, the user's too, count the repository's aliases git goes through and a name that is no
  program's; so do a branch's merge options that do more than say how to merge, and a comment text that has a blank or starts with a letter
  or a digit (decision D34).
- **Asks**: **Trust This Repository?**: "The settings or hooks of '<name>' itself run these commands, and Git runs them
  while CtrlGit only reads the repository (when it opens, on every refresh):", the commands one per line (control and
  invisible characters escaped; a remote's address, `remote.<name>.url`, `pushurl` or an `insteadOf`, ends with why it
  is there: *(a path or an unknown scheme can make git run a program)*, or *(read as an option, it makes git run a
  program)* for one that starts with `-`; `url_runs_why`, interface review 0.33, E3), the folder, and "Open it only if
  you know where it comes from: …"; **Don't Open** (focused, also `Esc`) and **Trust and Open**. For a repository
  already open: "'<name>' gets a submodule whose folder was already a repository. Its own settings or hooks run these
  commands, … Nothing of it was read yet; Don't Open closes '<name>' and leaves its files and its branch as they are:".
- **Plan**: `git --git-dir=<git dir> config --list --show-scope --includes -z` for the repository,
  the gitlinks of the index, in process (`git -c sparse.expectFilesOutsideOfPatterns=true --git-dir=<git dir> ls-files
  --stage -z --sparse` for an index CtrlGit cannot read), `git config --file .gitmodules -z --get-regexp
  ^submodule\..*\.path$`; then, for all the submodules of a level together, one `git --git-dir=<git dir> config --file -
  --list --includes --show-origin -z` that includes the settings and `.gitmodules` of each (`trust_batch.rs`); and a
  look at the hooks folders. The submodules are those git takes for one: every gitlink by its type, paths byte for
  byte, those in a folder outside a sparse checkout's cone too when it is on disk. The check never downloads: a tree a
  partial clone lacks is not asked for, the folders on disk are looked at instead. A submodule whose files include others or whose `.git` is a link, or whose settings git may read in another way on its
  own (a format or an extension that changes the read, settings per worktree, a file git cannot parse), is asked with a
  git of its own, and nothing is taken from a git that failed. A read that fails, in whole or in part, counts as
  running something, and so does, on Linux, a `.git` that leads through `/proc` (the file or link itself, or the
  `commondir`, `config`,
  `config.worktree`, `hooks`, `modules`, `branches` or `remotes` in it, one hook, one file of `branches/` or
  `remotes/`, a `core.worktree`, a submodule's `.git` or Git folder: `gitdir::leads_through_proc`): `/proc/self/cwd`
  is another folder for each program, so what CtrlGit reads there is not what git runs, and an answer is never kept
  for it (`trust::check_key`). It is said *(could not be read: its .git goes through /proc, which is another folder
  for each program)* and nothing of it is read. So does, on every system, what a checkout
  in one of the repository's working trees can change (`gitdir::CheckedOut`), as another branch may have a program
  there: one of those names, a hook or `.git` itself that is a link to a working tree, to nothing or into the Git
  folder (*<name> (could not be read: a link to the working tree, to nothing or to a file git writes: what it leads to
  can change)*, a hook as *<hook> -> <target>*), also a hook with Git LFS's text; a link of a working tree on the way
  a `.git` file names; a Git folder kept in its own working tree under another name than `.git` (not a bare one with
  its worktrees beside it). Any `include.path` of its own counts. A link to a place no checkout writes is followed and
  read.
  **A nested repository that becomes a submodule** (`trust_nested.rs`): once a repository opened without the question,
  a thread lists every folder of its working tree, the ignored ones too, and reads what each nested repository that is
  not a submodule would run, as the check reads a submodule. On Windows junctions are followed, as git does (at most
  20 000 folders outside the working tree). With all of it known and none that runs anything git is left alone. Else,
  until the repository is trusted: a git command that may enter a submodule is refused before it starts when the index,
  or a commit that `HEAD`, a reference, their reflogs or the command itself lead to, has a submodule at that folder (one
  `git log --raw` of the folder, then only of the commits not looked at before): *Nothing was changed: the submodule
  '<path>' has settings or hooks of its own that run commands (trust this repository first)*, and the question follows;
  a refresh whose index has one reads nothing and asks; a pull runs in steps (`sync.pull`), a pull request is checked
  out with git and not with its CLI (`pr.checkout`), the submodules are updated level by level (`submodule.update`), and
  every git gets `submodule.recurse=false`, `merge.directoryRenames=false` and `diff.submodule=short`. What the search
  cannot look at whole is not taken for empty: when the index or a commit has a submodule there, what that one runs is
  read before git enters it, and nothing is asked otherwise; of the settings, `submodule.recurse` stays the user's, and
  `merge.directoryRenames=false` is given. A folder the user may not even go through (on Linux and macOS another user's, the
  data of a container) is none of these: git does not enter it either. In a partial clone without the trees of its history (`--filter=tree:0`) the
  commits cannot tell, so there the command is refused and the question asked: *'<folder>' cannot be looked into, and
  this partial clone does not have what tells whether a submodule is in it*. A repository the user embeds, or adds as a
  submodule, in CtrlGit is not asked about: it was looked at then. The search is made each time the repository opens,
  its tab closed and opened again included. The commands of a rebase stopped in the repository are asked about when it
  goes on, not here (`operation.continue-operation`). No git of CtrlGit fetches inside the submodules by itself (`-c
  fetch.recurseSubmodules=false`): `sync.fetch` says how they are fetched. In a repository the user trusts nothing of
  this runs.
- **Thread**: background (`ctrlgit-trust-check`, then `ctrlgit-trust-nested` for the nested repositories, waited for only
  by a git command that may enter one); the repository shown stays meanwhile; the question waits for any
  dialog on screen.
- **Danger**: Confirm, because the repository's programs then run at every read.
- **Undo**: **Forget** in *Settings → Git & Identity → Trusted Repositories* asks again next time.
- **After**: **Trust and Open** adds the repository's shared Git folder to `ctrlgit.security.trustedRepositories` (one
  answer for all its worktrees, unless a worktree has settings of its own) and opens it, after *Leave This Repository?*
  when work not saved was begun while it was checked (`repo.open`). **Don't Open** says "Not opened:
  <name> (<folder>)"; refused at startup, the repository also leaves the tabs and stops being the last repository. For
  a repository already open, **Trust and Open** reads it again, and **Don't Open** closes its tab (*Leave This
  Repository?* first for work not saved), says "Closed, not trusted: <name> (<folder>)" and stops it being the last
  repository; until the answer it is not read.
- **Settings**: `ctrlgit.security.trustedRepositories`.
- **Uses**: `repo.open`, `settings.open`.
- **Tested by**: `e2e_tests/repos.rs::e2e_a_repository_that_runs_commands_opens_only_once_trusted`,
  `e2e_tests/repo_management.rs::repo_trust__e2e_a_repository_opened_again_is_looked_at_again`,
  `e2e_tests/repos.rs::e2e_at_startup_a_repository_that_runs_commands_waits_to_be_trusted`,
  `e2e_tests/repos.rs::e2e_dont_open_at_startup_forgets_the_refused_repository`,
  `repo_trust.rs::an_ordinary_repository_runs_nothing`,
  `repo_trust.rs::settings_hooks_and_included_files_that_run_commands_are_listed`,
  `repo_trust.rs::worktrees_share_the_trust_of_their_repository`,
  `crates/ctrlgit-core/tests/repo_trust_what_git_takes.rs::repo_trust__what_a_merge_strategy_calls_is_listed`,
  `crates/ctrlgit-ui/src/app/prompt_modal.rs::repo_trust__a_remote_address_on_the_list_says_why_it_is_there`,
  `crates/ctrlgit-core/src/trust.rs::repo_trust__a_core_worktree_longer_than_the_systems_limit_is_followed_as_git_does`,
  `many_submodules.rs::repo_trust__the_git_processes_do_not_grow_with_the_submodules`,
  `many_submodules.rs::repo_trust__the_git_processes_do_not_grow_with_the_submodules_of_submodules`,
  `many_submodules.rs::repo_trust__submodules_asked_together_give_what_each_gives_alone`,
  `many_submodules.rs::repo_trust__the_users_settings_count_for_submodules_asked_together`,
  `many_submodules.rs::repo_trust__a_submodule_folder_a_checkout_deleted_leaves_its_settings_readable`,
  `many_submodules.rs::repo_trust__a_submodule_cannot_take_back_what_git_lists_of_it`,
  `many_submodules.rs::repo_trust__a_git_folder_behind_a_link_is_read_where_git_reads_it`,
  `repo_trust_what_git_takes.rs::repo_trust__a_dot_git_that_goes_through_proc_is_asked_about`,
  `repo_trust_what_git_takes.rs::repo_trust__a_link_a_checkout_can_change_is_asked_about`,
  `repo_trust_what_git_takes.rs::repo_trust__a_link_is_asked_about_only_by_the_trees_a_checkout_writes`,
  `repo_trust_what_git_takes.rs::repo_trust__a_dot_git_a_checkout_can_lead_elsewhere_is_asked_about`,
  `repo_trust_what_git_takes.rs::repo_trust__a_bare_git_folder_of_a_submodule_in_the_tree_is_asked_about`,
  `many_submodules.rs::repo_trust__a_git_folder_left_whose_working_tree_is_elsewhere_is_said_not_read`,
  `ordinary_submodules.rs::repo_trust__a_folder_of_another_user_asks_nothing`,
  `ordinary_submodules.rs::repo_trust__a_merge_beside_another_users_folder_is_as_gits`,
  `ordinary_submodules.rs::repo_trust__a_merge_beside_a_folder_not_listed_follows_no_renamed_folder`,
  `commands_ahead.rs::repo_trust__a_trusted_repository_is_not_asked_about_the_commands_of_a_rebase`,
  `crates/ctrlgit-core/src/trust_nested.rs::repo_trust__a_search_that_stops_leaves_every_submodule_to_be_read`,
  `crates/ctrlgit-core/src/trust_nested.rs::repo_trust__many_folders_fit_a_command_line`,
  `ordinary_submodules.rs::repo_trust__an_ordinary_sparse_checkout_with_submodules_asks_nothing`,
  `ordinary_submodules.rs::repo_trust__ordinary_submodules_come_and_go_with_a_checkout`.

Acceptance:

- [ ] A repository with `filter.x.clean = evil` in `.git/config` asks *Trust This Repository?* listing that command
      before any git runs in it; the repository shown before stays shown.
- [ ] **Don't Open** (or `Esc`) opens nothing and says "Not opened: <name> (<folder>)".
- [ ] **Trust and Open** opens it and saves its Git folder in `ctrlgit.security.trustedRepositories`; the next opening
      asks nothing.
- [ ] A checkout of a branch with the submodule `vendor`, where `vendor/` is already a repository with a filter of its
      own, moves nothing and asks *Trust This Repository?*; **Don't Open** closes the repository on the branch it was on.
- [ ] The same with a `vendor/` that runs nothing asks nothing.
- [ ] An ordinary repository, and one with only the hooks `git lfs install` writes, opens with no question.
- [ ] A linked worktree of a trusted repository opens with no question.
- [ ] The check starts as many git processes for 600 ordinary submodules as for two, and lists what asking each alone
      lists.
- [ ] A branch without a submodule checked out, its folder gone and its Git folder still in `.git/modules`, brings no
      question by itself; one whose `core.worktree` leads to a missing folder outside the repository is said not read.
- [ ] On Linux, a `.git` file that says `gitdir: /proc/self/cwd/g` asks, and the question says it could not be read.
- [ ] `remote.origin.url = ../remote.git` is listed with *(a path or an unknown scheme can make git run a program)*;
      `remote.origin.pushurl = --receive-pack=evil` with *(read as an option, it makes git run a program)*.
