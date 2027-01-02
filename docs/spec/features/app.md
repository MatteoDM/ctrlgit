# The window and its tools

What the window offers whatever the repository: the command palette and quick file open, the panel toggles, Show Graph
and Show Working Changes, the zoom, the Git Console and terminal drawers, the status message, the startup animation,
the update check, the Material file icons and the window's own state. The guide describes them in
[§1 Workbench Overview](../../USER_GUIDE.md#1-workbench-overview), [§10](../../USER_GUIDE.md#10-git-console-drawer)
(the Git Console), [§11](../../USER_GUIDE.md#11-preferences--settings) (Appearance, the terminal paragraph, the window)
and [§15 Command Palette & Quick File Open](../../USER_GUIDE.md#15-command-palette--quick-file-open); the README has
the table of shortcuts.

### `app.command-palette` — Command palette

Every action of CtrlGit by name, fuzzy-matched, with only what can run now listed until something is typed, the reason
beside what cannot run, and a second step for a command that needs a choice.

- **Kind**: View
- **Function**: `CommandPaletteModal::render(&mut self, ctx) -> Option<PaletteAction>`, with
  `PaletteCommand::unavailable(&self, &PaletteContext) -> Option<&'static str>`, `PaletteCommand::state`,
  `CommandPaletteModal::open_pick(kind, title, items)`.
- **Implemented in**: `crates/ctrlgit-ui/src/modals/command_palette.rs` (the modal, `command_rows`, `choose`);
  `crates/ctrlgit-ui/src/app/actions.rs` (`palette_context`, `execute_palette_command`, `handle_palette_pick`);
  `crates/ctrlgit-ui/src/app.rs` (renders it and dispatches `PaletteAction`); opened in `app/shortcuts.rs` and the View
  menu of `app/top_bar.rs` (**Command Palette…**).
- **Entry points**: `Ctrl+Shift+P` (`⇧⌘P` on macOS, `Shortcut::CommandPalette`; again closes it), *View →
  Command Palette…*. The field starts with `> `; deleting the `>` turns it into `app.quick-open`.
- **Offered when**: always, except under a dialog: `Ctrl+P` and `Ctrl+Shift+P` wait until the dialog is answered.
- **Reads**: `PaletteContext`, filled each frame the palette is open by `CtrlGitApp::palette_context` from the state the
  app already holds (no git, no disk). A change of the context lists the commands again.
- **Thread**: window; fuzzy search runs only when the query or the context changes (`filter_dirty`), never per frame.
- **After**: a command chosen runs `execute_palette_command`, the same method its button, menu entry or key calls; the five
  commands run last (`RECENT_COMMANDS = 5`, in memory for the session) come first with nothing typed, marked
  *recently used*. A toggle shows *On* / *Off*; a command with a key shows it as the menus write it.
- **Refuses**: a command that cannot run is listed dimmed after those that can, with nothing typed too (C5), with its
  reason (for example "Open a repository first", "This repository has no remote", "Only one repository is
  open"), drawn after its title and its key in the room the whole title leaves (none in a narrow window); the footer
  says the reason of the row selected, and choosing it puts the reason there in the warning color and runs nothing.
  With no repository open only `File:`, `View:`, `Tabs:`, `Preferences:` and *Help: Check for Updates* run.
- **Footer**: at the right the count, first measured and never covered: *1 command* / *N commands*, and *, K can't run
  now* when some listed can't run (*items* in a second step, *files* in `app.quick-open`); at the left, in the room
  left, the keys (*↑↓ navigate · ↵ select · Esc close · > commands*) or a reason, cut with "…" and whole on hover,
  at the theme's small size.
- **Keys**: `↑`, `↓`, `Page Up` and `Page Down` are taken before the search box sees them: they move the selection,
  never the caret (`↑` put it before the `> `, and the palette searched files; targeted review of 0.33, minor 25).
- **Uses**: `app.palette-ranking`, `app.quick-open`; the second step lists branches (`branch.checkout`,
  `merge.into-current`, `rebase.onto`, `branch.delete`), recent repositories (`repo.open-recent`,
  `repo.open-in-background-tab`), categories (`repo.move-to-category`) and tabs (`repo.switch-tab`).
- **Tested by**: `command_palette.rs::every_command_says_when_it_can_run`,
  `command_palette.rs::app_command_palette__the_old_words_of_a_renamed_command_find_it`,
  `command_palette.rs::every_command_is_listed_once_with_a_category_and_its_own_title`,
  `command_palette.rs::app_command_palette__lists_what_cannot_run_last_and_says_why`, `command_palette.rs::a_pick_gives_back_the_value_chosen`,
  `e2e_tests/tools.rs::e2e_command_palette_and_quick_file_open`,
  `e2e_tests/palette.rs::e2e_the_palette_offers_only_what_opens_a_repository_without_one`,
  `command_palette.rs::app_command_palette__the_footer_counts_in_the_singular_and_says_what_cant_run`,
  `e2e_tests/palette.rs::app_command_palette__e2e_a_long_reason_leaves_the_title_whole_and_the_count_in_view`,
  `e2e_tests/palette.rs::app_command_palette__the_arrows_move_the_selection_not_the_caret`.

Acceptance:

- [ ] `Ctrl+Shift+P` opens the palette with the query `> ` and the hint *Type a command to run…*; `Ctrl+Shift+P` again
      or `Esc` closes it without running anything.
- [ ] `↑` then typing `fetch` reads `> fetch` and lists *Git: Fetch All Remotes*.
- [ ] In a repository with no remote, nothing typed: *Git: Fetch All Remotes* is listed dimmed after the commands that
      can run; typing `fetch all` lists it dimmed after the commands that can run too, with "This repository has no remote"; `Enter` on it shows that reason in
      the footer and runs no git.
- [ ] With no repository open, the commands that can run come first, *File: Open Repository…*, *File: Create New
      Repository…*, *File: Clone Repository…* and *Help: Check for Updates (Latest CtrlGit Release)* among them; *Git:
      Push to Remote* is dimmed after them with "Open a repository first".
- [ ] After running *View: Toggle Terminal Drawer* from the palette, the next opening lists it first, marked
      *recently used*; at most 5 commands are marked.
- [ ] *Tabs: Switch to Repository Tab…* opens a second step titled *Switch to a repository tab* listing every tab but
      the one shown; typing filters it, `Enter` shows that repository, `Esc` closes it.
- [ ] *Preferences: Toggle Material File and Folder Icons* shows *On* or *Off* beside it.
- [ ] In a window 700 points wide, *Git: Fast-forward Branch to Its Upstream…* that can't run shows its whole title;
      the footer says its reason before the count, both in the window, and a search matching one command says
      *1 command*.
- [ ] A renamed command is found by its old words among the first three: `switch` finds *Git: Check Out Branch…*,
      `mute` and `unmute` *View: Show All Hidden Branches, Tags and Stashes*, `view locked files` *Git LFS: Manage
      Locks…*; `push` alone does not list *Git: Force Push…* first.

### `app.palette-ranking` — Order of the palette's commands

Which commands the palette lists, and in which order, for what is typed.

- **Kind**: Derivation
- **Function**: `CommandPaletteModal::command_rows(&self, pattern: &str) -> Vec<CommandRow>` (private), with
  `ctrlgit_core::fuzzy_search` and `PaletteCommand::title_in(&PaletteContext)`.
- **Implemented in**: `crates/ctrlgit-ui/src/modals/command_palette.rs`.
- **Tested by**: `command_palette.rs::a_renamed_command_ranks_by_what_is_listed`,
  `command_palette.rs::app_command_palette__lists_what_cannot_run_last_and_says_why`,
  `command_palette.rs::the_commands_that_finish_an_operation_name_it`.

Rules of its result:

- Input: the pattern after `>` (trimmed), the context, the commands used lately (last first, at most 5).
- Empty pattern: the recent commands, then `PaletteCommand::ALL` in its order without them; those whose `unavailable`
  is `None` first, the others after them in the same order, each with its reason (interface review 0.33, C5). Each
  row says `recent` when the command is among the recent ones.
- Non-empty pattern: every command is scored by `fuzzy_search` on the title listed in this context (a title that names
  the operation in progress, such as *Continue Drop*), and also on its general title when the two differ; the better
  score counts. Rows are sorted by score, then by title; those that can run come first, those that cannot follow,
  each with its reason.
- Invariant: a command is never missing from a search that matches it; it is only dimmed.

Acceptance:

- [ ] With nothing typed and a merge in progress, *Continue* is listed among what can run; with none, it is listed
      dimmed at the end, as a search for `continue` lists it, with "No merge, rebase, cherry-pick or revert in
      progress".
- [ ] During a drop of commits, typing `continue drop` and typing `rebase` both find the continue command.

### `app.quick-open` — Quick file open

Find a tracked file of the repository by a few letters of its path and open it in the file view.

- **Kind**: View
- **Function**: `CommandPaletteModal::render` in `PaletteMode::Files`, the files from
  `ctrlgit_core::ops::get_repo_files(root) -> AppResult<Vec<String>>`, the matches from `search_files` (private).
- **Implemented in**: `crates/ctrlgit-ui/src/modals/command_palette.rs` (`list_files`, `search_files`);
  `crates/ctrlgit-core/src/ops/history.rs` (`get_repo_files`); `app.rs` opens the choice with `open_editor_file`.
- **Entry points**: `Ctrl+P` (`Shortcut::GoToFile`; again closes it), *View → Go to File…*, or the command palette
  with its `>` deleted.
- **Offered when**: a repository is open (with none the list is empty); not under a dialog.
- **Plan**: `git ls-files --stage -t -z`, once per opening of the palette (and when the `>` is first taken away in that
  opening); files marked skip-worktree (`S`) and submodules (mode `160000`) are left out.
- **Thread**: background (`ctrlgit-palette-files`), not cancellable; the list of the last opening is searched while the
  new one arrives. Typing one more letter searches only the files the shorter pattern matched.
- **After**: `Enter` or a click opens the file in the file view.
- **Settings**: `ctrlgit.ui.materialFileIcons` (the icons of the rows).
- **Uses**: `diff.edit-file` (the file view), `app.material-file-icons`.
- **Tested by**: `e2e_tests/tools.rs::e2e_command_palette_and_quick_file_open`,
  `e2e_tests/tools.rs::e2e_the_file_palette_lists_files_on_a_thread_at_every_opening`,
  `e2e_tests/tools.rs::e2e_the_command_palette_without_its_prompt_lists_the_files`,
  `command_palette.rs::a_longer_pattern_searches_the_last_matches_and_finds_the_same`,
  `command_palette.rs::the_file_list_arriving_during_a_command_search_is_searched_whole`.

Acceptance:

- [ ] `Ctrl+P` opens the palette in file mode with the hint *Type a file name to open... (type > for commands)*;
      typing `c.txt` lists `dir/c.txt`; `Enter` opens it in the file view.
- [ ] The files are listed by `git ls-files --stage -t -z` on a thread; a file added after one opening is found at the
      next opening.
- [ ] At most 150 files are shown, the best scores first, then by path.
- [ ] `Ctrl+Shift+P`, then the `>` deleted and a file name typed, finds the file even if `Ctrl+P` never opened in this
      repository, and never says *No matching results* while the list is still being read.

### `app.menu-bar` — The menus of the title bar

*File*, *Repository*, *View* and *Help* at the left of the title bar, with the repository's name and branch after
them.

- **Kind**: View
- **Function**: `CtrlGitApp::render_top_bar(&mut self, ui, next_open_repo, next_close_tab)`; `menu_titles_width(ui)`
  (the titles as drawn), `view_menu_entries`, `help_menu_entries`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/top_bar.rs`.
- **Entry points**: a click on a title.
- **Offered when**: always.
- **Thread**: window; four short words laid out, kept by egui.
- **After**: the four titles stay on the bar while they fit beside the branch shortened (100 points): the repository's
  name goes, then the branch shortens, and the tabs move right of the centre, first; only then do *View* and *Help* go
  to the end of *File* (interface review 0.33, A1: they went under 1550 px with the bar half empty). *View* starts with
  *Graph*, *Compare* and *Reflog Explorer* (`Ctrl+H`), the one shown ticked (X11); every entry that turns something on
  is a check box ticked while it is on (*Left Sidebar*, *Inspector Panel*, *Git Console*, *Terminal Drawer*, *Word
  Wrap*, *First-Parent History*, *Markdown Preview*; A4). *Keyboard Shortcuts* is in *Help* alone (A2). The keys of
  the menus follow one rule: under a dialog, the palette or a menu they wait for it (`Ctrl+B`, `Ctrl+Shift+B`,
  `Ctrl+J`, ``Ctrl+` ``, `F5`, the zoom, `Alt+Z` and `Ctrl+Shift+V` too, as `Ctrl+H`, `Ctrl+,` and Undo did; C7); in
  the terminal drawer only `Ctrl+Shift+P` and ``Ctrl+` `` pass, which the Keyboard Shortcuts page says. The names of
  the actions in these menus, and in every other menu, button and palette entry, follow rules R10.12 and R10.13 of
  the [code rules](../code-rules.md): one name for one action, from `crates/ctrlgit-ui/src/labels.rs` (the glossary's
  *Action names*), in Title Case, with "…" when the entry asks first; what deletes is red, a force push in the warning
  color; no text of the interface uses a word the glossary avoids (R7.1).
- **Uses**: `app.show-graph`, `reflog.show`, `app.toggle-sidebar`, `app.toggle-inspector`, `app.git-console`,
  `app.terminal-drawer`.
- **Tested by**: `e2e_tests/layout.rs::app_menu_bar__e2e_the_four_menus_stay_while_they_fit_and_view_ticks_what_is_on`,
  `e2e_tests/layout.rs::e2e_the_view_menu_does_what_its_keys_do`,
  `e2e_tests/layout.rs::e2e_file_opens_a_repository_once_and_help_checks_for_updates`,
  `e2e_tests/layout.rs::app_menu_bar__e2e_the_window_keys_wait_under_a_dialog`,
  `crates/ctrlgit-ui/src/labels.rs::app_menu_bar__the_names_of_actions_follow_title_case_and_the_ellipsis_rule`,
  `crates/ctrlgit-ui/tests/action_names.rs::app_menu_bar__one_action_has_one_name_in_menus_buttons_and_the_palette`,
  `action_names.rs::app_menu_bar__what_asks_before_deleting_is_red_and_a_force_push_in_the_warnings_color`,
  `action_names.rs::app_menu_bar__no_text_of_the_interface_uses_a_word_the_glossary_avoids`.

Acceptance:

- [ ] At 1280 and 1024 px, with a repository open, the four titles are on the bar.
- [ ] With *Create Branch* open, `Ctrl+B`, `Ctrl+Shift+B`, `Ctrl+J`, ``Ctrl+` `` and `Ctrl+=` change nothing; after
      `Esc` they work.
- [ ] At 640 px *View* and *Help* are at the end of *File*, and the branch stays readable.
- [ ] *View* ticks *Graph* while the graph is shown, *Reflog Explorer* (with `Ctrl+H`) while the Reflog is, *Git
      Console* while it is open; it has no *Keyboard Shortcuts*, which *Help* has.
- [ ] No string literal of the interface names an action of the glossary's *Action names* another way, or uses a word
      of its Avoid column outside a line marked `glossary: old name`.
- [ ] *Drop Stash…*, *Clear All Stashes…* and *Hard Reset (Discard Changes)…* are drawn red, *Force Push…* and
      *Force Push '<branch>'…* in the warning color.

### `app.toggle-sidebar` — Show or hide the sidebar

Gives the graph more room by hiding the left panel, or brings it back.

- **Kind**: Operation
- **Function**: `CtrlGitApp::toggle_sidebar(&mut self)` (private).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`toggle_sidebar`, `is_sidebar_visible`); the title bar's button
  and the View menu in `app/top_bar.rs`; the key in `app/shortcuts.rs`.
- **Entry points**: the sidebar button at the top right (tooltip *Hide Left Sidebar*), *View → Left Sidebar* (ticked
  while shown),
  `Ctrl+Shift+B` (`Shortcut::ToggleSidebar`), the command palette.
- **Commands**: `PaletteCommand::ToggleSidebar`
- **Offered when**: always (the palette offers it with no repository too); its keys wait while a dialog, the palette or a menu is open. In Settings the button is hidden.
- **Thread**: window; writes `config.json` when the saved choice changes.
- **Danger**: None.
- **Undo**: run it again; not a git action, `undo.undo` does not see it.
- **After**: while the merge tool is open, or a diff or file view that hides the sidebar, only that view's choice
  changes (`conflict_sidebar_override`, `code_sidebar_override`), not the setting.
- **Settings**: `ctrlgit.showSidebar`, `ctrlgit.conflicts.fillWindow`, `ctrlgit.diff.hideSidebar`.
- **Tested by**: `e2e_tests/layout.rs::e2e_the_view_menu_does_what_its_keys_do`,
  `e2e_tests/settings.rs::e2e_status_bar_zoom_controls_adjust_and_persist_zoom`,
  `e2e_tests/layout.rs::app_menu_bar__e2e_the_four_menus_stay_while_they_fit_and_view_ticks_what_is_on`.
- **Differs**: the palette shows no *On* / *Off* beside this toggle, which the `feature-completeness` skill asks of every
  toggle (`PaletteCommand::state`, `command_palette.rs:1248`, has no arm for it).

Acceptance:

- [ ] `Ctrl+Shift+B` hides the sidebar and saves `ctrlgit.showSidebar: false`; again shows it and saves `true`.
- [ ] With the merge tool open, `Ctrl+Shift+B` shows or hides the sidebar for that view only: `ctrlgit.showSidebar` is
      unchanged.
- [ ] *View → Left Sidebar* and *View: Toggle Sidebar Panel* in the palette do what the key does.

### `app.toggle-inspector` — Show or hide the inspector

Hides the right panel to give the graph its width, or brings it back.

- **Kind**: Operation
- **Function**: `CtrlGitApp::toggle_inspector(&mut self)` (private).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`toggle_inspector`); title bar and View menu in
  `app/top_bar.rs`; the key in `app/shortcuts.rs`.
- **Entry points**: the inspector button at the top right (tooltip *Hide Inspector Panel*), *View → Inspector Panel*
  (ticked while shown),
  `Ctrl+B` (`Shortcut::ToggleInspector`), the command palette.
- **Commands**: `PaletteCommand::ToggleInspector`
- **Offered when**: always; its keys wait while a dialog, the palette or a menu is open. In Settings the button is hidden.
- **Thread**: window; writes `config.json` when the saved choice changes.
- **Danger**: None.
- **Undo**: run it again.
- **After**: while the Files tab's file view is open, only that view's choice changes (`files_inspector_override`);
  while the merge tool fills the window, the inspector comes back or goes for that time only
  (`conflict_inspector_override`), not the setting.
- **Settings**: `ctrlgit.showInspector`, `ctrlgit.conflicts.fillWindow`.
- **Tested by**: `e2e_tests/layout.rs::e2e_the_view_menu_does_what_its_keys_do`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_the_panel_buttons_bring_them_back_for_this_time`,
  `e2e_tests/layout.rs::app_menu_bar__e2e_the_four_menus_stay_while_they_fit_and_view_ticks_what_is_on`.
- **Differs**: no *On* / *Off* in the palette for this toggle (`command_palette.rs:1248`), as for `app.toggle-sidebar`.

Acceptance:

- [ ] `Ctrl+B` hides the inspector and saves `ctrlgit.showInspector: false`; again shows it.
- [ ] *View: Toggle Inspector Panel* in the palette does what `Ctrl+B` does.
- [ ] With the merge tool filling the window, `Ctrl+B` shows the inspector for that time: `ctrlgit.showInspector` is
      unchanged, the next conflicted file keeps it, and once the tool is closed and a file opened again the inspector
      steps aside again. With `ctrlgit.conflicts.fillWindow` off, `Ctrl+B` saves the choice as anywhere else.

### `app.show-graph` — Show the graph

Back to the commit graph from Compare, Settings or the bisect view.

- **Kind**: Operation
- **Function**: the arm `PaletteCommand::ShowGraph` of `CtrlGitApp::execute_palette_command`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs`.
- **Entry points**: the command palette; the *Graph* tab of the top bar (tooltip *The commit graph (View → Graph)*) and
  *View → Graph* (ticked while shown) do the same, and close a file shown.
- **Commands**: `PaletteCommand::ShowGraph`
- **Offered when**: a repository is open.
- **Thread**: window; reads nothing.
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: the Graph tab is shown and the bisect view closed; the selection is kept.
- **Refuses**: "Open a repository first".
- **Uses**: `graph.show`.
- **Tested by**: `e2e_tests/rewrite.rs::e2e_a_rebase_moves_the_stacked_branches_unless_settings_say_no`,
  `e2e_tests/layout.rs::app_menu_bar__e2e_the_four_menus_stay_while_they_fit_and_view_ticks_what_is_on`.

Acceptance:

- [ ] From Compare, *View: Show the Graph* shows the Graph tab; with the bisect view open it closes it.
- [ ] With no repository, a search for it says "Open a repository first".

### `app.show-working-changes` — Show the working changes

Selects the WIP row so the inspector lists the Unstaged, Staged and Conflicts lists and the commit box.

- **Kind**: Operation
- **Function**: `CtrlGitApp::show_working_changes(&mut self)` (private).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs`; the palette arm in `app/actions.rs`.
- **Entry points**: the command palette; a click on the WIP row does the same.
- **Commands**: `PaletteCommand::ShowWorkingChanges`
- **Offered when**: a repository is open.
- **Thread**: window; reads nothing.
- **Danger**: None: with picks of the merge tool not saved it leaves the merge tool and its picks, as the back keys.
- **Undo**: nothing to undo.
- **After**: the Graph tab is shown, the bisect view and the file view closed, the WIP row selected alone and scrolled
  into view, any diff and the merge tool closed.
- **Refuses**: "Open a repository first"; with picks of the merge tool not saved, the status bar says *Your picks in
  the merge tool for '<path>' are not saved: save them, or close the merge tool to drop them*: the Graph tab is shown
  and the bisect view closed, the merge tool and the selection stay (the *Changes* tab and the other callers of
  `show_working_changes` alike).
- **Uses**: `changes.show`.
- **Tested by**:
  `app/e2e_tests/conflicts.rs::app_show_working_changes__keeps_the_merge_tool_while_its_picks_are_not_saved`.

Acceptance:

- [ ] With a commit selected, *View: Show Working Changes* selects only the WIP row and the inspector shows the working
      changes.
- [ ] With the merge tool open and picks not saved, the command, from any tab, shows the graph with the merge tool
      still open and says the picks are not saved.

### `app.zoom` — Zoom the interface

Makes everything bigger or smaller by 10% steps, or back to 100%, and keeps the choice.

- **Kind**: Operation
- **Function**: `CtrlGitApp::set_zoom_factor(&mut self, ctx, zoom: f32)` with `normalize_zoom_factor`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/top_bar.rs` (`set_zoom_factor`, View menu),
  `app/status_bar.rs` (`render_zoom_controls`), `app/shortcuts.rs` (keys), `app/actions.rs` (palette).
- **Entry points**: the status bar's `− 100% +` left of *Terminal* (a click on the percentage goes back to 100%),
  `Ctrl++` / `Ctrl+=`, `Ctrl+-`, `Ctrl+0`, *View → Zoom In*, *Zoom Out*, *Actual Size*, the command palette.
- **Commands**: `PaletteCommand::ZoomIn`, `PaletteCommand::ZoomOut`, `PaletteCommand::ActualSize`
- **Offered when**: always, its keys wait while a dialog, the palette or a menu is open; the status bar's control is left out of a very narrow window, and its `+` / `−` are
  disabled at 180% / 70%.
- **Thread**: window; writes `config.json`.
- **Danger**: None.
- **Undo**: the opposite step, or *Actual Size*.
- **After**: the percentage shows the new zoom; egui's zoom is the factor times `UI_ZOOM_BASE` (100% shows the window
  at 110%).
- **Settings**: `ctrlgit.ui.zoomFactor` (0.7 to 1.8, rounded to hundredths; default 1.0).
- **Tested by**: `e2e_tests/settings.rs::e2e_status_bar_zoom_controls_adjust_and_persist_zoom`,
  `e2e_tests/layout.rs::fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size`,
  `e2e_tests/layout.rs::e2e_the_view_menu_does_what_its_keys_do`.

Acceptance:

- [ ] The `+` of the status bar shows *110%* and saves `ctrlgit.ui.zoomFactor: 1.1`; after a restart the window opens at
      110%.
- [ ] Two clicks on `−` from 110% show *90%*; a click on the percentage shows *100%*.
- [ ] `Ctrl++`, `Ctrl+-` and `Ctrl+0` step 10% and reset as the buttons do.
- [ ] The zoom never goes past 70% or 180%.

### `app.git-console` — Git Console

The drawer that logs every git command CtrlGit ran, with its time, duration, exit code and output, and what the status
bar said.

- **Kind**: View
- **Function**: `crate::console::render_console_drawer(ui, &mut ConsoleDrawerState)`; the log from
  `ctrlgit_core::get_git_command_log() -> Vec<GitCommandLogEntry>`, written by `git/exec.rs` for every git it runs.
- **Implemented in**: `crates/ctrlgit-ui/src/console.rs`; `crates/ctrlgit-core/src/git/exec.rs` (the log, its
  `MAX_LOG_ENTRIES`, the secrets hidden); the toggle in `app/status_bar.rs`, `app/shortcuts.rs`, `app/top_bar.rs`.
- **Entry points**: *Git Console* `>_` in the status bar (with the number of commands and `⚠n` for those needing
  attention), `Ctrl+J` (`Shortcut::ToggleConsole`), *View → Git Console*, a click on a failure or
  warning in the status bar (`app.status-message`), the command palette.
- **Commands**: `PaletteCommand::ToggleConsole`
- **Offered when**: always; its keys wait while a dialog, the palette or a menu is open.
- **Thread**: window; the drawer copies the log (at most 120 entries) each frame it is open.
- **After**: opening it closes the terminal drawer (one drawer at a time). Tabs *All (n)*, *Errors & Warnings (n)*
  (failed, or printed a `warning:`; a stop on conflicts is not an error) and *Messages (n)* (the status bar's last 200
  messages, one said twice in a row kept once). *Filter command or output...* filters; *Clear Log* and *Copy Log* act
  on the tab shown; each entry has *Copy Command*, *Copy STDOUT*, *Copy STDERR*. The drawer's top edge drags it between
  140 and 700 points; a double-click there resets it to 250.
- **Uses**: `app.status-message`.
- **Tested by**: `exec.rs::a_password_in_a_url_is_not_shown_in_the_console`,
  `exec.rs::a_token_given_as_the_user_of_a_url_is_not_shown_in_the_console`,
  `exec.rs::only_warnings_of_commands_that_worked_need_attention`, `exec.rs::a_stop_on_conflicts_is_not_an_error`,
  `exec.rs::app_git_console__entries_are_kept_in_the_order_of_their_ids`,
  `exec.rs::app_git_console__a_silent_failure_names_the_command_after_its_options`,
  `console.rs::messages_are_kept_once_when_repeated_and_the_oldest_go_first`,
  `e2e_tests/tools.rs::e2e_console_resize_handle_stays_reachable_at_minimum_height`.

Acceptance:

- [ ] `Ctrl+J` opens and closes the drawer; opening it closes the terminal drawer. `` Ctrl+` `` is the terminal
      drawer's (`app.terminal-drawer`).
- [ ] A fetch from `https://me:secret@host/repo.git` is shown as `https://me:***@host/repo.git`; a user name
      `ghp_…` is shown as `***`.
- [ ] A command that failed is counted in *Errors & Warnings* and in the `⚠` of the status bar; a merge that stopped on
      conflicts is not.
- [ ] A command that fails without a message is named in the error by its command, never by a `-c` before it:
      *git rev-parse exited with status 1*.
- [ ] After 121 commands the oldest is gone: the log keeps 120. Stdout is kept up to 8 000 bytes, stderr up to 4 000.
- [ ] *Messages* lists what the status bar said, with its time; "Repository refreshed" said twice in a row is one row.

### `app.terminal-drawer` — Integrated terminal

Shells in the open repository's folder, in a drawer over the bottom of the graph, one set per repository, kept running
while other repositories are shown.

- **Kind**: View
- **Function**: `crate::terminal::render_terminal_drawer(ui, &mut TerminalDrawerState, cwd: &str)`;
  `TerminalSession::spawn` (a `portable_pty` pseudo-terminal parsed by `vt100`, 5 000 lines of scrollback).
- **Implemented in**: `crates/ctrlgit-ui/src/terminal.rs`; the toggle in `app/status_bar.rs`, `app/top_bar.rs`
  (*View → Terminal Drawer*) and `app/actions.rs` (palette).
- **Entry points**: *Terminal* in the status bar, left of *Git Console* (tooltip *Toggle the integrated terminal at the
  repository root (Ctrl+`)*), *View → Terminal Drawer*, the command palette, `` Ctrl+` `` (`Shortcut::ToggleTerminal`,
  Control on macOS too), which also closes it from the shell. The key is read by its place, `Ctrl` with the key left of
  `1` (`physical_key == Backtick`, `terminal::is_drawer_key`), on any layout; on layouts where that key types another
  character (Italian `\`) `Ctrl` with it no longer reaches the shell (decision D2 of phase 10b, 16/12/2026). With no repository the status bar's button is off and the
  key says *Open a repository first*.
- **Commands**: `PaletteCommand::ToggleTerminal`
- **Offered when**: always; its keys wait while a dialog, the palette or a menu is open (from the terminal they pass, `app.terminal-drawer`'s own keys).
- **Plan**: the default shell (`$SHELL`, `cmd.exe` on Windows) with `TERM=xterm-256color`, `COLORTERM=truecolor`, in the
  root of the repository shown (or of the submodule opened).
- **Thread**: window for the start of a shell (once, when the drawer opens with none); a thread per shell reads its
  output; killing a shell drops it on a thread of its own.
- **After**: opening it closes the Git Console. **+** starts another shell, a tab shows one, its ✕ kills it; the bin
  kills the one in view (with the last one the drawer closes); the arrow hides the drawer with the shells running. Every
  key goes to the shell while it has the keyboard, `Esc` and `Ctrl+Z` included, but `Ctrl+Shift+P` (the palette) and
  `` Ctrl+` `` (`terminal::window_keeps`); `Ctrl+C` copies a selection or interrupts. The shells of every repository end when CtrlGit closes.
- **Uses**: `repo.open-in-terminal` (the system terminal, not this one).
- **Tested by**: `e2e_tests/tools.rs::e2e_the_status_bar_terminal_runs_a_shell_in_the_repository_over_the_graph`,
  `e2e_tests/tools.rs::e2e_terminals_keep_running_across_repositories_until_killed`,
  `e2e_tests/tools.rs::e2e_closing_ctrlgit_ends_the_terminals_of_every_repository`,
  `terminal.rs::keys_send_what_xterm_sends`, `terminal.rs::cursor_position_queries_are_answered`,
  `e2e_tests/tools.rs::app_terminal_drawer__e2e_ctrl_backtick_opens_the_drawer_and_ctrl_j_the_console`,
  `e2e_tests/tools.rs::app_terminal_drawer__the_key_left_of_1_opens_and_closes_it_on_any_layout`.

Acceptance:

- [ ] *Terminal* in the status bar opens the drawer with a shell whose working folder is the repository's root; the
      Git Console closes.
- [ ] Typing `echo hi` and `Enter` in it shows `hi`.
- [ ] Shown another repository, the drawer shows that repository's shells; back, the first shell is there with its
      output; both still run.
- [ ] Closing CtrlGit ends every shell of every repository.
- [ ] *View: Toggle Terminal Drawer* and `` Ctrl+` `` open the drawer with the keyboard in the shell, as the button
      does; `` Ctrl+` `` in the shell closes it.
- [ ] With an Italian layout (`setxkbmap it`), `Ctrl` with the key left of `1` opens the drawer and closes it from the
      shell.

### `app.status-message` — Status message

The line in the middle of the status bar that says what just happened; a failure stays longer and leads to the Git
Console.

- **Kind**: View
- **Function**: `CtrlGitApp::set_status(&mut self, msg)`; its kind from `is_failure_status`, `is_warning_status`,
  `is_success_status` (private, `app.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`set_status`, the classifiers), `app/status_bar.rs`
  (`render_status_bar`).
- **Entry points**: shown by every action; a click on a failure or a warning opens the Git Console.
- **Thread**: window; the classification looks at the first line only.
- **After**: an ordinary message shows 5 seconds; a failure (first line starting `Could not `, `Failed `, `Error `,
  `Error:`, `Cannot `, `Unable `, or containing ` failed:`, ending ` failed`, starting `Push stopped`, …) in red and a
  warning (a `post-checkout` hook that failed after a checkout, the merge tool's picks not saved) in yellow show 15
  seconds, and as long as the pointer is
  on them. Its tooltip is the whole message, plus *Click to open the Git Console* for a failure or warning. Every
  message is also kept in the Git Console's *Messages* tab. Still on screen when another repository is shown, a message
  about the repository left is said again naming it (*Staged 3 files (in alpha)*), never as the next one's; one that
  names its repository already, one about no repository (the settings, the update check) and *Repository refreshed*
  are not named. A message named so is still a failure or a warning as it was. A job of the repository left whose
  *<job>… (in <name>)* is still on screen says how it ended, named the same way (*Staged 1 file (in <name>)*). The
  message has the room between the left of the bar and its tools, the same during a merge, a rebase or `git am`; the
  merge tool's *Your picks for '<file>' are not saved: …* takes up to three quarters of it, so what to do, at its end,
  is read.
- **Uses**: `app.git-console`.
- **Tested by**: `e2e_tests/tools.rs::e2e_a_failure_in_the_status_bar_opens_the_git_console`,
  `e2e_tests/layout.rs::e2e_the_status_bar_shows_whole_what_the_bin_took`,
  `console.rs::messages_are_kept_once_when_repeated_and_the_oldest_go_first`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::app_status_message__the_last_sentence_of_the_repository_left_names_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::app_status_message__a_job_of_the_repository_left_says_how_it_ended`,
  `crates/ctrlgit-ui/src/app/e2e_tests/layout.rs::app_status_message__e2e_a_failure_during_a_merge_has_the_bars_room`,
  `layout.rs::app_status_message__e2e_the_warning_of_picks_not_saved_is_shown_whole`.

Acceptance:

- [ ] "Repository refreshed" disappears after 5 seconds; "Could not open a terminal: …" stays 15 seconds, in red.
- [ ] Hovering a failure keeps it; a click on it opens the Git Console and closes the terminal drawer.
- [ ] A message of several lines is shown on one line, joined with ` · `.
- [ ] *Staged 3 files* in A, then B shown from the cache: B's bar says *Staged 3 files (in alpha)*; C shown next, it
      still says *(in alpha)*, never *(in beta)*.
- [ ] A job of A still running when B is shown, the bar saying *Staging… (in alpha)*: once it ends, the bar says its
      outcome, *… (in alpha)*.
- [ ] With a merge stopped in conflict, at 1100 px wide, *Could not discard 'reports/q4-summary.xlsx': it is in use*
      shows whole on the bar.

### `app.startup-animation` — Startup animation

One of five seals drawn over the window while the repository loads, closing on CtrlGit's logo; any key, click or wheel
turn skips it.

- **Kind**: View
- **Function**: `CtrlGitApp::play_startup_animation(&mut self, pace: Pace)`; `crate::splash::Splash::start(pace,
  variant)`.
- **Implemented in**: `crates/ctrlgit-ui/src/splash/` (`mod.rs`, `variants.rs`, `emblem.rs`, `paint.rs`),
  `crates/ctrlgit-ui/src/app.rs`; *Play* on *Settings → Appearance*; *View → Play Startup Animation*.
- **Entry points**: at startup; *Play* beside the setting; *View → Play Startup Animation*; the command palette.
- **Commands**: `PaletteCommand::PlayStartupAnimation`
- **Offered when**: always, with or without a repository.
- **Thread**: window; paints only, no file written at the start (the next seal is saved with the config on the way out).
- **After**: the seal after it becomes the next (`ctrlgit.ui.startupAnimationNext`). A key, click or wheel turn makes it
  fade and reaches nothing under it; `Esc` then does not also leave Settings. A dialog opened while it plays ends it.
  Asked for with the setting *Off*, it plays at the *Cinematic* pace.
- **Settings**: `ctrlgit.ui.startupAnimation` (`cinematic` 2.4 s, the default; `quick` 1.3 s; `off`),
  `ctrlgit.ui.startupAnimationNext`.
- **Tested by**: `e2e_tests/settings.rs::e2e_the_startup_animation_is_set_in_appearance_and_a_key_only_skips_it`,
  `e2e_tests/settings.rs::e2e_the_palette_plays_the_startup_animation`.

Acceptance:

- [ ] *View: Play Startup Animation* plays seal 0, and the next run plays seal 1.
- [ ] With the setting *Off*, *Play* still plays it and the setting stays `off`.
- [ ] `Esc` during it starts its fade and leaves Settings open.
- [ ] *Git: Create New Branch…* run while it plays ends it, and the dialog with *Branch name* is shown.

### `app.update-check` — Check for a new version

Says in the status bar when a newer CtrlGit is released, with a link to its page; CtrlGit never updates itself.

- **Kind**: Read
- **Function**: `ctrlgit_core::update_check::latest_release() -> Result<Release, String>`,
  `update_check::is_newer(latest, current) -> bool`; `CtrlGitApp::check_for_updates`, `tick_update_check`.
- **Implemented in**: `crates/ctrlgit-core/src/update_check.rs`; `crates/ctrlgit-ui/src/app/update_check.rs`;
  *Help → Check for Updates* in `app/top_bar.rs`; the link in `app/status_bar.rs`.
- **Entry points**: by itself once a day; *Help → Check for Updates*; the command palette; *CtrlGit X.Y.Z* at the right
  of the status bar opens the release's page.
- **Commands**: `PaletteCommand::CheckForUpdates`
- **Offered when**: always, also with the setting off and with no repository.
- **Plan**: `GET https://api.github.com/repos/MatteoDM/ctrlgit/releases/latest` with `User-Agent: CtrlGit/<version>` and
  the github.com token CtrlGit already has (the GitHub account of Settings, `GH_TOKEN`, the GitHub CLI); a 401 with a
  token is asked again without it. No git.
- **Thread**: background (`ctrlgit-update-check`), 20 s timeout, not cancellable; the frame only compares an `Instant`
  and looks at a channel.
- **After**: asked for, the status bar says *Checking for a new version of CtrlGit…*, then "CtrlGit <v> is available
  (you have <current>): its page is linked in the status bar" or "CtrlGit <current> is the latest version". A failure
  asked for says "Could not check for a new version: <error>"; one by itself is only logged.
- **Refuses**: GitHub's answers are said: "GitHub shows no release of MatteoDM/ctrlgit: the repository may be private;
  add your GitHub account in Settings → Cloud & Forge Integrations", "GitHub refused the request for now (rate limit);
  try again later", "GitHub answered HTTP <code>".
- **Settings**: `ctrlgit.updates.check` (on by default: the daily look and the status bar's link),
  `ctrlgit.updates.lastCheck`, `ctrlgit.updates.latest`.
- **Tested by**: `e2e_tests/updates.rs::e2e_a_newer_version_is_said_in_the_status_bar_once_a_day`,
  `e2e_tests/updates.rs::e2e_check_for_updates_says_what_it_found`,
  `e2e_tests/layout.rs::e2e_file_opens_a_repository_once_and_help_checks_for_updates`,
  `update_check.rs::a_newer_version_is_told_from_the_same_or_an_older_one`,
  `update_check.rs::a_private_repository_without_a_token_says_how_to_see_it`.

Acceptance:

- [ ] With a release `99.0.0` newer than this one, the status bar shows *CtrlGit 99.0.0*; its click opens the release's
      page; `ctrlgit.updates.latest` is saved with it and `ctrlgit.updates.lastCheck` is set.
- [ ] Restarted the same day, GitHub is not asked again and *CtrlGit 99.0.0* is still shown.
- [ ] With *Check for new versions* off, nothing is shown and nothing is asked by itself.
- [ ] *Help: Check for Updates* with the setting off asks at once and says "CtrlGit <current> is the latest version"; with
      no network it says "Could not check for a new version: …".

### `app.material-file-icons` — Material file and folder icons

Files and folders show the icon of their type in every list and tree of files, or one simple icon when turned off.

- **Kind**: Derivation
- **Function**: `crate::file_icons::for_file(name) -> Icon`, `for_folder(name, open) -> Icon`, switched with
  `file_icons::set_material(on)`; the palette arm `PaletteCommand::ToggleMaterialFileIcons`.
- **Implemented in**: `crates/ctrlgit-ui/src/file_icons/` (`mod.rs`, `table.rs`); *Settings → Appearance*;
  `app/actions.rs` (palette).
- **Commands**: `PaletteCommand::ToggleMaterialFileIcons`
- **Settings**: `ctrlgit.ui.materialFileIcons` (on by default).
- **Tested by**: `e2e_tests/changes.rs::e2e_files_and_folders_show_the_icon_of_their_type`,
  `file_icons/mod.rs::a_file_gets_its_icon_from_its_name_then_its_longest_extension`,
  `file_icons/mod.rs::an_unknown_or_odd_file_name_gets_the_generic_icon`,
  `file_icons/mod.rs::a_folder_gets_its_icon_by_name_open_and_closed`,
  `file_icons/mod.rs::light_variants_are_used_on_a_light_theme_only_where_they_exist`.

Rules of its result:

- A file: by its exact name first (`Cargo.lock`, `Dockerfile`, `README.md`, `.gitignore`, case-insensitive), then by its
  longest extension (`d.ts` before `ts`), else the generic file icon.
- A folder: by its name (`src`, `tests`, `docs`, `.github`, `node_modules`, `target`), open or closed, else the generic
  folder.
- A light theme takes an icon's light variant where it has one.
- Off: every file has one icon colored by its extension, every folder the same yellow one.
- The palette command flips the setting, saves `config.json` and says "Files and folders show icons by type" or "Files
  and folders show the simple icons".

Acceptance:

- [ ] `index.d.ts` gets the `d.ts` icon, `main.ts` the `ts` icon, `Cargo.lock` its own; an unknown `x.zzz` the generic
      one.
- [ ] *Preferences: Toggle Material File and Folder Icons* shows *Off* after a run and saves
      `ctrlgit.ui.materialFileIcons: false`.

### `app.window-state` — Window size, position and panel widths kept

The window opens as it was closed, and the panel widths dragged are kept.

- **Kind**: Operation
- **Function**: `crate::window_state::WindowState::track(&mut self, ctx)`, `saved(&self) -> Option<Saved>`,
  `save(&self, storage)`.
- **Implemented in**: `crates/ctrlgit-ui/src/window_state.rs`; `app/panel_widths.rs` (widths).
- **Entry points**: closing and reopening the window; dragging a panel's edge.
- **Thread**: window; no system call (egui's `ViewportInfo`); `window.ron` is written only when it changed.
- **Danger**: None.
- **Undo**: not applicable.
- **After**: the first launch opens maximized; later ones with the last size, position, monitor and maximized state,
  restored down to the size it had before it was maximized. The size is saved at 100% zoom. A window closed while
  minimized keeps the geometry it had.
- **Settings**: `ctrlgit.sidebarWidth`, `ctrlgit.inspectorWidth` (saved when the drag ends); `window.ron` beside
  `config.json`.
- **Tested by**: `window_state.rs::an_unchanged_window_is_not_written_again`,
  `window_state.rs::a_maximized_then_minimized_window_keeps_its_normal_geometry`,
  `window_state.rs::the_frame_the_zoom_changes_on_is_not_taken`,
  `window_state.rs::egui_winit_restores_what_is_saved_here`, `e2e_tests/layout.rs::e2e_dragged_sidebar_width_is_saved`.

Acceptance:

- [ ] A window unchanged since the last save writes nothing.
- [ ] Maximized then minimized and closed, it reopens maximized and restores down to its earlier size and place.
- [ ] Dragging the sidebar's edge to 300 points and letting go saves `ctrlgit.sidebarWidth: 300`.

### `app.quit` — Quit CtrlGit

Closes the window, asking first when something would be lost.

- **Kind**: Operation
- **Function**: `ViewportCommand::Close`, then `CtrlGitApp::handle_close_request(&mut self, ctx, requested)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/repo_tabs.rs` (`handle_close_request`, `unsaved_work`);
  `app/message_history.rs` (`keep_every_message`); *File → Quit*
  in `app/top_bar.rs`; `Ctrl+Q` in `app/shortcuts.rs`.
- **Entry points**: the window's close button, *File → Quit* (with its key), `Ctrl+Q` (`Shortcut::Quit`, `⌘Q` on
  macOS); the key not from a text field and not under a dialog.
- **Offered when**: always.
- **Asks**: *Quit CtrlGit?* when work not saved would be lost or a Git command still runs (*Quit when finished*, *Quit
  now*). Not for the commit messages being written: those of every repository, shown or not, and of every stopped
  operation go to the previous messages (`commit.previous-messages`; Matteo, 02/01/2027); it asks only when they can't
  be saved (a disk that refuses, waited for up to 4 seconds; a message over 64 KB).
- **Quit when finished**: once nothing runs any more it asks about what would be lost by then, and quits. If what it
  waited for is refused or stops midway (a commit a hook refuses, a push, a conflict, the next `edit` of a rebase), CtrlGit stays open with the error; also when
  the push of a *Commit and Push* asked in a tab left meanwhile does not start (*Committed in <name>, not pushed: switch to
  it and Push*).
- **Not asked about**: a program running in the integrated terminal, which ends with CtrlGit (`docs/ROADMAP.md`).
- **Thread**: window.
- **Danger**: Confirm, when something would be lost.
- **Undo**: not applicable.
- **Tested by**: `e2e_tests/repos.rs::app_quit__e2e_ctrl_q_closes_the_window_as_file_quit`,
  `e2e_tests/repos.rs::e2e_quitting_asks_while_git_runs_or_work_is_unsaved`,
  `e2e_tests/written_messages.rs::app_quit__the_messages_of_every_tab_are_in_the_history_file`,
  `e2e_tests/written_messages.rs::app_quit__a_message_the_user_did_not_write_is_not_kept`,
  `e2e_tests/written_messages.rs::app_quit__the_draft_put_aside_by_the_arrows_is_kept`,
  `e2e_tests/written_messages.rs::app_quit__a_history_that_cannot_be_written_is_asked_about`,
  `e2e_tests/written_messages.rs::app_quit__another_ctrlgit_keeps_what_it_wrote`,
  `e2e_tests/written_messages.rs::app_quit__a_full_history_keeps_the_message_being_written`,
  `e2e_tests/written_messages.rs::app_quit__when_finished_stays_open_if_the_commit_is_refused`,
  `e2e_tests/written_messages.rs::app_quit__when_finished_stays_open_if_the_push_is_refused`,
  `e2e_tests/written_messages.rs::app_quit__when_finished_stays_open_if_the_push_did_not_start`,
  `e2e_tests/written_messages.rs::app_quit__when_finished_stays_open_if_a_rebase_stops_again`,
  `e2e_tests/written_messages.rs::app_quit__when_finished_asks_about_work_begun_meanwhile`,
  `e2e_tests/written_messages.rs::app_quit__now_asks_about_the_message_of_a_commit_that_runs`,
  `e2e_tests/written_messages.rs::app_quit__two_messages_too_long_together_are_asked_about`,
  `e2e_tests/written_messages.rs::app_quit__a_running_commit_with_a_long_message_is_named`,
  `e2e_tests/written_messages.rs::app_quit__ctrl_q_while_typing_or_under_a_dialog_closes_nothing`.

Acceptance:

- [ ] *File* lists *Quit* with `Ctrl+Q`; `Ctrl+Q` asks the window to close; typed in the commit message or under a dialog
      it does nothing.
- [ ] With a commit message half written in each of two tabs, CtrlGit closes with no question; started again, `↑` in each
      box gives its message.
- [ ] *Quit when finished* during a commit its hook refuses leaves the window open, with the error above the button.

### `app.context-menus` — Right-click menus that name what they act on

A menu whose entries name a branch, a tag, a stash or a path keeps a fixed width and stays inside the window, whatever
the length of the name: a longer entry is cut and read whole on hover.

- **Kind**: View
- **Function**: `crate::popup::window_sized_context_menu(response, key, add_contents)`, `menu_width(ctx)`
  (`crates/ctrlgit-ui/src/popup.rs`).
- **Implemented in**: `popup.rs` (`within_window`, `cut_texts`, `whole_on_hover`); used by the menus of a commit and
  of its labels (branch, remote branch, tag, remote tag; `graph/canvas.rs`), of the sidebar's branches, remote branches, remotes, submodules, tags, remote-only tags, worktrees and stashes,
  and the menus of the submodules' and worktrees' "…" buttons (`sidebar/mod.rs`), of every file and folder (`inspector/file_tree.rs`, `inspector/mod.rs`,
  `inspector/operation_panel.rs`, `app/compare_view.rs`) and of the *Pop* button (`app.rs`).
- **Entry points**: right-click on any of those; the "…" button of a submodule or a worktree.
- **Thread**: window; the body's texts cut with "…" are found among the shapes the menu drew this frame, only while
  it is open.
- **After**: the menu is as wide as its longest entry, up to `MENU_MAX_WIDTH` (420) points at the default interface
  font size, in proportion with *Interface Font Size*, and at most the window's width less 40 points; an entry or a
  label longer than that is cut with "…", and the pointer on it shows its whole text in a tooltip, after the entry's
  own tooltip if it has one (the pointer elsewhere in the menu, on a separator or its margin, shows none). A
  menu taller than the window scrolls inside it, from its top each time it opens. Every menu of a file has the same two
  copies, **Copy Relative Path** and **Copy Full Path** (`buttons::copy_path_items`), and every copy of a path, a
  name, a hash, a link, a message or a log says what it copied in the status bar (`buttons::copy_with_status`; not the
  text selected in a diff, a blame, a file or the terminal, copied as in any editor): *Copied the relative path:
  <path>*, *Copied the full path: <full path>*, and, for the others, *Copied the <what>: <value>* (the commit hash,
  the commit range, the branch name, the tag name, the commit link, the pull request's URL; without the value for a
  text: *Copied the log*, *Copied the command*, *Copied the commit message*; 0.34 plan, phase 8), as *Copied the
  remote's URL: <url>* for a remote's *Copy Remote URL* (interface review 0.33, X13: these copied in silence, and
  *Copy File Path* copied the relative one). Every entry that reveals a file or a folder (the menus, the action bar's
  Folder, the palette) says *Opened in the file manager: '<path>'* (*… the repository's folder* for the root), and
  every one that opens a system terminal says *Could not open the terminal: <error>* when it cannot
  (`reveal_path_in_folder`, `open_system_terminal` in `app.rs`; X14).
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/menus.rs::app_context_menus__a_remote_branch_and_a_long_path_keep_to_420_points_whole_on_hover`,
  `e2e_tests/branches.rs::e2e_the_menu_of_a_long_named_branch_fits_the_narrowest_window`,
  `e2e_tests/changes.rs::app_context_menus__a_files_menu_copies_both_paths_and_says_so`,
  `e2e_tests/tools.rs::app_context_menus__e2e_the_console_and_a_file_s_history_say_what_they_copied`,
  `e2e_tests/tools.rs::app_context_menus__e2e_the_range_of_two_commits_says_it_is_one`.

Acceptance:

- [ ] At 1600×1000 and the default font, the menu of `origin/feature`'s label and a file's menu in Compare with a
      path of 150 characters are at most 420 points wide (they were as wide as the window); a tag's menu of short
      entries stays narrower.
- [ ] *Filter Graph by '<that path>'* is cut with "…", and the pointer resting on it shows it whole; resting on the
      menu's margin beside it, it shows no tooltip.
- [ ] At 800×600 and the largest font, a branch's menu with a long name stays inside the window and scrolls to
      *Delete Branch*.
- [ ] On `dir/b.txt` in the Changes list, *Copy Relative Path* copies `dir/b.txt` and says *Copied the relative path:
      dir/b.txt*; *Copy Full Path* copies the path under the repository's folder and says *Copied the full path: …*.
