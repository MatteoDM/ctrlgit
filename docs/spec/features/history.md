# A file through time

A file and its past: the commits that changed it (file history), the commits that changed some of its lines
(`git log -L`), who last changed each line (blame, with its age colours), the file as a commit has it, the **Files** tab
of the sidebar, and searching the text of every file at a commit (`git grep`). The guide describes them in
[§4 The File and Its History](../../USER_GUIDE.md#the-file-and-its-history),
[§2 Search Code at a Commit](../../USER_GUIDE.md#search-code-at-a-commit) and the blame settings of
[§11 Preferences & Settings](../../USER_GUIDE.md#11-preferences--settings). Restoring or saving a version of a file is
`changes.restore-file`; editing a file is `diff.edit-file`.

### `history.file-history` — File history

Lists the commits that changed a file, newest first and followed across renames, with the selected commit's diff of
the file beside the list.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::file_history_start(root: &str, at: Option<&str>) -> AppResult<FileHistoryStart>`
  and `ctrlgit_core::ops::read_file_history(root: &str, rev: &str, path: &str, cancel: &AtomicBool, on_entries: &mut
  dyn FnMut(Vec<FileHistoryEntry>)) -> AppResult<()>` (`crates/ctrlgit-core/src/ops/history.rs`); the view
  `render_file_history(ui, state, mode, options, image_diff) -> Option<HistoryAction>`
  (`crates/ctrlgit-ui/src/inspector/history_view.rs`).
- **Implemented in**: `open_file_history`, `read_file_history`, `keep_file_history_on`, `request_history_diff`,
  `receive_history`, `render_history_body` (`crates/ctrlgit-ui/src/app/diffs.rs`).
- **Entry points**: **File History** in the diff header (next to *Toggle Git Blame*) and in the file view's bar; in the
  list, `↑`/`↓`, double-click (show in the graph), the branch menu next to the count, and a row's right-click menu:
  *Show in Graph*, *Restore This Version* (`changes.restore-file`), *Save This Version As…*, *Copy Commit Hash*.
- **Offered when**: a diff is open (not of a nested repository), or the file view.
- **Reads**: where to read from: `HEAD` when it holds the commit; else the newest local branch that holds it, then the
  newest remote branch, else the commit itself.
- **Plan**: `git merge-base --is-ancestor <commit> HEAD`; when not, `git for-each-ref --contains <commit>
  --sort=-committerdate --format=… refs/heads refs/remotes` (and `git rev-list --topo-order -n1 …` when the newest
  dates tie); then `git -c core.quotePath=false log --follow -M --no-color --format=… --name-status <rev> -- <path>`
  with `GIT_LITERAL_PATHSPECS=1`; for the selected commit, its diff of the file against its first parent (an image:
  its image diff).
- **Thread**: *background* (`ctrlgit-file-history`): the list fills in as git walks (no limit, no pages); closed, the
  read is cancelled and git stopped. The list is virtualized. The first diff waits at most 250 ms for the commit the
  history was opened from.
- **After**: header *N commits*, with *on <branch>* when read from a branch that is not `HEAD` (a menu when several hold
  the commit), *up to <short>* when none does; a spinner while git still walks (*Reading the rest of the history*).
  Each row: subject, short hash, author, relative date, *renamed from <old>*. Opened from a commit's diff, that commit
  is selected, and the history follows the diff to another file or commit. *Show in Graph* (or a double-click) closes
  the diff and selects the commit in the graph.
- **Refuses**: *No commit has this file yet.*; *Git could not read the history of '<path>'.*; *The file's history
  stopped short: <error>*; *Could not start reading the file's history*.
- **Settings**: `ctrlgit.diff.wordWrap`, `ctrlgit.diff.ignoreTrimWhitespace` (the diff beside it).
- **Uses**: `diff.show`, `history.line-history`, `graph.select-commit`, `changes.restore-file`.
- **Tested by**: `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::file_history_follows_the_file_across_a_rename`,
  `ops_workflows_e2e.rs::file_history_of_a_commit_on_another_branch_is_the_history_of_that_branch`,
  `ops_workflows_e2e.rs::file_history_has_no_limit_and_starts_before_git_is_done`,
  `ops_workflows_e2e.rs::file_history_ends_when_it_is_cancelled`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_the_history_of_a_file_lists_its_commits_and_their_diffs`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_a_closed_history_stops_reading_and_lets_go_of_its_commits`.
- **Differs**: no palette command opens the history of the file shown (`feature-completeness` skill; none in
  `modals/command_palette.rs`). `Esc` closing a diff leaves `diff_history_active` set (`app/shortcuts.rs:583-589`), so
  the history is not dropped (`app/messages.rs:598-601`) and git keeps walking after the diff is closed, while the
  close button stops it.

Acceptance:

- [ ] The history of a file renamed from `old name.txt` lists its commits before the rename; the oldest is the commit
      that created it.
- [ ] Opened from a commit only `topic` holds, the history is that of `topic` (*on topic*), with that commit selected.
- [ ] Opening a history and its first diff starts at most 3 git commands.
- [ ] Closing the history sets its cancel flag and drops its commits.
- [ ] `↓` selects the next commit and shows its diff; a double-click selects the commit in the graph.
- [ ] A file no commit has shows *No commit has this file yet.*

### `history.line-history` — History of selected lines

Lists only the commits that changed the selected lines (`git log -L`), each with its diff of just those lines,
followed across moves and renames.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::read_line_history(root: &str, rev: &str, path: &str, start: u32, end: u32, cancel:
  &AtomicBool, on_entries: &mut dyn FnMut(Vec<LineHistoryEntry>)) -> AppResult<()>`
  (`crates/ctrlgit-core/src/ops/line_history.rs`).
- **Implemented in**: `line_history_target() -> Result<LineHistoryTarget, &'static str>`, `open_line_history`,
  `show_selected_lines_history` (`crates/ctrlgit-ui/src/app/line_history.rs`); shown by the file history's view.
- **Entry points**: *Show History of Selected Lines* in a diff's right-click menu (also the diff of a file's history)
  and in the file shown as committed: the diff panel's (`history.file-as-committed`) and the file view of a commit's
  file (a Markdown link, *Previous/Next File* there over a commit's files, *Open Markdown Preview* of a commit's
  file); *Show History of Line N* on a line of the blame,
  of a commit's diff or of a commit's file view; the palette.
- **Commands**: `PaletteCommand::ShowLineHistory` (*File: Show History of Selected Lines (git log -L)*).
- **Offered when**: lines are selected. The lines are numbered as the commit of the diff has them (a deleted file: as
  its parent had them); in a diff of the working tree, as the last commit has them (the left side); in a commit's file
  view, as that commit has them. The working tree's file view and its blame offer none (*These lines are not committed
  yet: they have no history*, *This is the blame of the working tree: …*).
- **Plan**: `git -c core.quotePath=false log -L<start>,<end>:<path> --no-color --no-ext-diff --src-prefix=a/
  --dst-prefix=b/ --format=… <rev>`; each commit's diff comes from the same output.
- **Thread**: *background* (`ctrlgit-line-history`), streamed, no limit, cancelled when the view closes.
- **After**: the history view lists the commits newest first, its header *2 commits of line 2* or *of lines 2–3*; no
  branch menu. Asked from a commit's file view, it takes the file view's place, as its own *File History* does.
- **Refuses**: the palette and the status bar: *Select lines in a file's diff or in the file first*; *These lines are
  not committed yet: they have no history*; *Part of this file is staged: open its staged diff, whose left side is the
  last commit*; *This file is not committed yet: it has no history*. The blame: *This is the blame of the working
  tree: a line's history is read in a commit*. Git: *Lines <start> to <end> are not a range of the file*. Nothing
  found: *No commit changed these lines.*
- **Uses**: `history.file-history`, `history.blame`, `diff.show`.
- **Tested by**: `crates/ctrlgit-core/tests/line_history.rs::the_commits_that_changed_the_lines_are_the_ones_git_log_l_gives`,
  `line_history.rs::a_name_with_a_space_or_a_quote_is_read_as_it_is`,
  `crates/ctrlgit-core/src/ops/line_history.rs::tests::commits_are_read_across_the_pieces_git_writes_them_in`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_the_history_of_selected_lines_from_the_diff_the_file_and_the_blame`,
  `e2e_tests/diffs.rs::e2e_the_history_of_lines_selected_in_a_file_history_s_diff`,
  `e2e_tests/diffs.rs::history_line_history__lines_selected_in_a_commit_s_file_view_list_their_commits`,
  `e2e_tests/diffs.rs::history_line_history__a_commit_s_file_reached_with_the_blame_on_is_blamed_at_that_commit`.

Acceptance:

- [ ] With nothing selected, the palette's command says *Select lines in a file's diff or in the file first*.
- [ ] Line 2 of `a.txt` selected in a commit's diff runs `-L2,2:a.txt` and lists *change two* and *second*, headed
      *2 commits of line 2*.
- [ ] Lines selected across a rename list the commits on both names (`M new.rs`, `M old.rs`, `A old.rs`).
- [ ] *Show History of Line 1* in a commit's blame lists the commit that wrote it.
- [ ] Lines 3 to 2 are refused with *Lines 3 to 2 are not a range of the file*; a revision `--output=x` is refused.
- [ ] Lines added in the working tree and not committed say *These lines are not committed yet: they have no history*.
- [ ] In the file view of a commit's file, lines 2 to 3 selected list the commits of `-L2,3:a.txt` at that commit,
      and *Show History of Line 1* in its blame lists *base*; in the working tree's file view the palette says *These
      lines are not committed yet: they have no history*.
- [ ] A commit's file reached with the blame on (a link, *Previous/Next File*) is blamed at that commit, and again at
      it when the blame's settings change: *Show History of Line N* reads the commit's line N.

### `history.blame` — Blame

Shows the whole file with, on each line, the commit that last changed it, its age and its author; a click on the
commit shows it in the graph.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::blame_to_show(root, rev: Option<&str>, file_path, ignore_whitespace_and_moves,
  max_bytes: Option<u64>) -> Result<FileBlameResult, BlameFailure>` (`crates/ctrlgit-core/src/ops/history.rs`), over
  `get_file_blame_with` (the working tree) and `get_file_blame_at` (a commit), parsed by `parse_blame`
  (`git/parse.rs`); the view `render_blame` and `render_interactive_blame`
  (`crates/ctrlgit-ui/src/inspector/blame_view.rs`).
- **Implemented in**: `CtrlGitApp::toggle_blame`, `blame_on_screen`, `keep_blame_on`, `follow_files_changed_on_disk`,
  `apply_blame_settings` (`crates/ctrlgit-ui/src/app/file_reads.rs`); the buttons in `app/graph_tab.rs`.
- **Entry points**: **Toggle Git Blame** in the diff header and in the file view's bar, and the palette, which turns it
  on and off in the view on screen; on a line, the commit (shows it in the graph) and *Show History of Line N*
  (`history.line-history`).
- **Commands**: `PaletteCommand::ToggleBlame` (*View: Toggle Git Blame*, marked *On* or *Off*).
- **Offered when**: `ctrlgit.blame.enabled` is on; not for a hex diff, a nested repository, a submodule or an image.
  The palette lists it dimmed with the reason: *Open a file or its diff first*, *An image has no lines to blame*,
  *Blame is turned off in Settings → Diff, Blame & Merge*, *A repository of its own: open it to see its files' blame*,
  *A submodule has no lines to blame: open it to see its files' blame*, *The file is shown in hex: it has no lines to
  blame*.
- **Plan**: the working tree: `git blame --line-porcelain [-w -M] -- <path>`; a file deleted from it, as `HEAD` has it. A
  commit: `git blame --line-porcelain [-w -M] <commit> -- <path>`. The lines shown are those git answers with, never a
  second read of the file. With in-process reads on, a blame is kept until `HEAD` or the file changes (a commit's, for
  each set of options).
- **Thread**: *background*, one per request (`CtrlGitApp::read_then`); an answer for another file or repository is
  dropped; it cannot be cancelled. After 150 ms with nothing to show, *Reading the blame…* with a spinner in the middle
  of the view. The blame stays on when another file or another repository is shown, and the file opened there gets its
  own, even with the same path. Only the rows on screen are laid out.
- **After**: each line: number, short hash, age (*Not committed*, *3d ago*, *2mo ago*), author, an age colour
  (`history.blame-age`); its tooltip has the commit, author, date and message. Turning blame on turns the file history
  and the file mode off. After a refresh, the blame of the working tree or of `HEAD` is read again when the file (one
  probe of its time and size, on a thread) or `HEAD` changed, the one on screen staying until the new one is here;
  nothing changed, or a blame off the screen, no git runs. A
  file not committed is also asked for again when the index changes, and turning the blame off and on reads it again. An
  image, a file shown in hex, a submodule and a nested repository have none: the blame left on goes off at them.
- **Refuses**: in the place of the blame, which stays on: *This file is not committed yet: it has no blame*, *Blame
  failed: <error>*, and for a file over 50 MB (`ops::DIFF_SIZE_LIMIT`) *This file is too large to show (N MB).* with
  **Show Anyway**, which holds for that file until CtrlGit closes, as in its diff.
- **Settings**: `ctrlgit.blame.enabled` (*Show the blame button*, on; off, open blames close and the button goes);
  `ctrlgit.blame.ignoreWhitespaceAndMoves` (off; on adds `-w -M` and reads the blame again, of the version shown); the
  age colours of `history.blame-age`.
- **Uses**: `history.blame-age`, `history.line-history`, `graph.select-commit`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/file_views.rs::history_blame__e2e_a_long_file_draws_only_the_rows_on_screen`,
  `e2e_tests/file_views.rs::history_blame__e2e_a_file_not_committed_says_so_and_the_next_has_its_blame`,
  `e2e_tests/file_views.rs::history_blame__e2e_the_blame_follows_the_file_and_head`,
  `e2e_tests/file_views.rs::history_blame__e2e_a_blame_that_failed_is_tried_again`,
  `e2e_tests/file_views.rs::history_blame__e2e_an_image_and_a_hex_file_have_none`,
  `e2e_tests/file_views.rs::history_blame__e2e_a_blame_off_the_screen_is_not_read_again`,
  `e2e_tests/file_views.rs::history_blame__e2e_the_whitespace_setting_keeps_the_commit_s_file`,
  `e2e_tests/file_views.rs::history_blame__e2e_the_palette_toggles_the_blame_or_says_why_not`,
  `e2e_tests/file_views.rs::history_blame__e2e_settings_promises_the_button_only`,
  `e2e_tests/diffs.rs::e2e_blame_loads_in_the_background`,
  `e2e_tests/diffs.rs::e2e_blame_settings_hide_and_reread_blame`,
  `e2e_tests/diffs.rs::e2e_blame_from_a_commit_is_of_the_file_that_commit_has`,
  `e2e_tests/diffs.rs::e2e_blame_of_a_deleted_file_is_of_the_version_that_went`,
  `crates/ctrlgit-core/tests/file_to_show.rs::history_blame__a_file_no_commit_has_is_told_from_gits_failures`,
  `crates/ctrlgit-core/tests/file_to_show.rs::history_blame__text_that_is_not_utf8_is_shown_line_for_line`,
  `crates/ctrlgit-core/tests/inproc_vs_cli.rs::blame_is_cached_until_head_or_the_file_changes`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::blame_of_a_commit_keeps_a_line_that_looks_like_git_output`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::history_blame__the_file_of_the_same_path_in_the_repository_shown_gets_its_own_blame`.

Acceptance:

- [ ] **Toggle Git Blame** on a 2-line file shows 2 blamed lines, read on a thread.
- [ ] The blame of a file of thousands of lines draws only the rows on screen, still and scrolled, and asks git and the
      disk nothing on the window's thread.
- [ ] Turning `ctrlgit.blame.ignoreWhitespaceAndMoves` on reads the blame again with `-w -M`; over a commit's file, the
      blame of that commit.
- [ ] Turning `ctrlgit.blame.enabled` off closes the blame and removes **Toggle Git Blame**; the palette's command says
      *Blame is turned off in Settings → Diff, Blame & Merge*.
- [ ] The blame from a commit's diff is of the file as that commit has it; a deleted file's, of the version that went.
- [ ] A line not committed yet reads *Not committed*; a file not committed yet, *This file is not committed yet: it has
      no blame*, and the next file opened has its blame.
- [ ] With the blame on, a file changed on disk or a new commit shows the new blame after the refresh; a refresh that
      changes neither runs no git.
- [ ] With in-process reads on, a second blame of an unchanged file runs no git.
- [ ] With the blame on in the diff of `dir/b.txt` in A, the diff of `dir/b.txt` in B shows B's blame.

### `history.blame-age` — Blame age colours

Colours each line of the blame from recent to old, so that the parts of a file that changed lately stand out.

- **Kind**: Derivation
- **Function**: `BlameHeat::from_config` and `BlameHeat::color` (`crates/ctrlgit-ui/src/inspector/blame_view.rs`).
- **Implemented in**: `render_interactive_blame` (`inspector/blame_view.rs`).
- **Settings**: `ctrlgit.fileBlame.age.enabled` (on; *Blame age heat-map color scale*),
  `ctrlgit.fileBlame.age.recentColor` (`#e5534b`), `ctrlgit.fileBlame.age.oldColor` (`#316dca`),
  `ctrlgit.fileBlame.age.oldAfterDays` (730; clamped to 1 to 36 500; the Settings slider *Blame old age threshold*
  goes 30 to 3 650 days).
- **Uses**: `history.blame`.
- **Tested by**: `crates/ctrlgit-ui/src/inspector/blame_view.rs::tests::heat_map_follows_the_age_settings`,
  `crates/ctrlgit-core/src/config.rs::corrupt_single_theme_slot_or_non_finite_numbers_recover_without_losing_other_slots`.

Rules of its result:

- **Input**: a line's commit time (none for a line not committed), now, and the four settings.
- **Output**: a colour, or none when the heat map is off.
- **Rule**: the colour goes linearly from the recent colour (age 0) to the old colour (age at least *old after* days);
  a line not committed counts as new. Colours are `#rrggbb`, `#` optional; a colour that does not parse is its default.
- **Example**: recent `#ff0000`, old `#0000ff`, old after 10 days: a 5-day-old line is (128, 0, 128); a 10-day-old line
  is `#0000ff`; recent `zz` gives `#e5534b`.

Acceptance:

- [ ] With the settings above, a line 5 days old is coloured (128, 0, 128).
- [ ] A recent colour that is not a colour falls back to `#e5534b`.
- [ ] With `ctrlgit.fileBlame.age.enabled` off, no line is coloured.
- [ ] `ctrlgit.fileBlame.age.oldAfterDays` at 0 in `config.json` is read as 1.

### `history.file-as-committed` — The file as a commit has it

Shows the whole file as the selected commit has it, read-only, instead of its changes.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::file_at_revision(root, rev, path) -> AppResult<Vec<u8>>`
  (`crates/ctrlgit-core/src/ops/history.rs`); drawn by `render_clean_code` (`inspector/blame_view.rs`).
- **Implemented in**: `render_diff_file` and `committed_version` (`crates/ctrlgit-ui/src/app/diffs.rs`); the toggle in
  `app/graph_tab.rs`.
- **Entry points**: **Show the File as Committed** in a commit's diff header (for a working change the same place is
  *Edit File*, `diff.edit-file`); *Open This Version* in the menu of a file of a commit, a stash or a range (whose
  *Edit Working-Tree File* and *Open Working-Tree File in <editor>* name the working tree's file they open); its
  right-click menu: *Show History of Selected Lines*, *Copy*, *Select All*.
- **Offered when**: a commit's diff is open, not a hex diff nor a submodule.
- **Plan**: `git show <rev>:<path>` once per commit and path (`rev` is the commit, or its parent for a file it deleted;
  with several commits selected, the newer side).
- **Thread**: *background* (`read_then`).
- **After**: the file with line numbers and syntax colours; blame and history turn off.
- **Refuses**: *Reading the file…* meanwhile; *This file is not UTF-8 text.*; *No commit is selected.*
- **Uses**: `history.line-history`, `diff.show`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_the_file_of_a_commit_is_shown_as_committed`,
  `changes.rs::history_file_as_committed__e2e_open_this_version_from_the_file_menu_edits_nothing`.
- **Differs**: no palette command shows the file as committed (`feature-completeness` skill; none in
  `modals/command_palette.rs`).

Acceptance:

- [ ] **Show the File as Committed** on a commit that wrote `two` into a file shows `two`, and opens no editor.
- [ ] *Open This Version* in a commit's file menu shows the file as the commit has it, not the working tree's.
- [ ] A file the commit deleted is shown as its parent had it.
- [ ] A file that is not UTF-8 says *This file is not UTF-8 text.*

### `history.files-tab` — The Files tab

The sidebar's **Files** tab: the tree of the files git tracks, to open one, filter the graph by it or act on it.

- **Kind**: View
- **Function**: `ctrlgit_core::get_repo_files(root) -> AppResult<Vec<String>>` (`crates/ctrlgit-core/src/ops/history.rs`);
  the tree in `crates/ctrlgit-ui/src/sidebar/mod.rs` (`SidebarTab::Explorer`) and its menus in
  `crates/ctrlgit-ui/src/inspector/file_tree.rs`.
- **Implemented in**: the `SidebarAction::OpenFile` and `FilterGraphByPath` arms (`app/actions.rs`), `open_editor_file`
  (`app.rs`).
- **Entry points**: the **Files** tab of the sidebar; a click on a file; the filter *Filter files...*; *Collapse All
  Folders* / *Expand All Folders*; **Reload Files**; a file's menu: *Open in CtrlGit*, *Edit in CtrlGit*
  (`diff.edit-file`), *Open in <editor>* (`diff.open-in-editor`), *Open Markdown Preview*, *Reveal in File Manager*,
  *Take File from Branch…* (`changes.restore-file`), *Filter Graph by '<path>'* (`graph.path-filter`), *Lock LFS File* /
  *Unlock LFS File* (`lfs.lock`, only for a file a `.gitattributes` LFS pattern tracks), *Copy Relative Path*, *Copy
  Full Path* (`app.context-menus`); a click on a folder, or its menu's *Expand Folder* / *Collapse Folder*; a folder's
  menu: *Reveal in File Manager*, *Filter Graph by Folder '<path>'*, *Copy Relative Path*, *Copy Full Path*; `Ctrl+P`
  opens a file by name (`app.quick-open`).
- **Plan**: `git ls-files --stage -t -z`, leaving out skip-worktree entries and submodules (the files of the index, not
  untracked files).
- **Thread**: the list is read on a thread (`ctrlgit-list-files`), and again on a repository switch, **Reload Files**,
  a sparse-checkout change, and when a refresh sees the index changed (`WorkingState::index_stamp`, its size and time,
  which the refresh reads anyway: a commit, checkout, pull or `git rm` that adds or removes files), while the tab is
  shown or as soon as it is shown again. A read again keeps the tree on screen, compares the list's hash on the
  thread, and hands the list over only when it differs (a stage, which writes the index, changes nothing on screen);
  one that fails keeps the list. The tree is rebuilt when the list, the filter or the count changes; rows out of view
  are skipped. Opening a file reads it on a thread (`diff.file-view`). Measured on the Linux kernel (97 371
  files, the Linux node, 18/12/2026): a read again is one `git ls-files --stage -t -z` of 31 ms (median of 7) on the
  thread; on the Windows node, 100,001 files (`files100k`), 168–174 ms (7 runs). Never two at once: one starts only
  when the last is done. Nothing more per frame than comparing two stamps, and no more reads of the index per refresh
  (`repo.rs::a_moved_submodules_history_is_read_once_a_tick` counts them).
- **After**: the file opens in the file view, read-only, the working tree's copy (a file deleted on disk: as `HEAD` has
  it); the tree stays and the inspector steps aside. With a sparse checkout: *Sparse checkout: some folders only* and
  *Choose Folders…* (`large-repo.sparse-folders`). Every folder starts closed; the folders opened are kept for
  each repository while CtrlGit runs (`RepoView`), across the Refs tab, the other tabs and other repositories,
  and start closed again after a restart. While the filter has text every folder with a match shows open, from a
  set of its own (`filter_folders`) that leaves the folders the user opened unchanged; emptied, the tree is as it was. A list read again (**Reload
  Files**, a sparse-checkout change, the return to the repository, the index changed) keeps the open folders that are
  still there.
- **Refuses**: *Loading files…*, *No files found*.
- **Uses**: `diff.edit-file`, `graph.path-filter`, `history.file-history`, `history.blame`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_a_file_from_the_files_tree_keeps_the_tree_and_hides_the_inspector`,
  `e2e_tests/changes.rs::e2e_files_folder_menu_expands_and_collapses_it`,
  `e2e_tests/changes.rs::e2e_the_files_filter_row_keeps_its_buttons_in_place`,
  `e2e_tests/branches.rs::e2e_the_refs_and_files_filters_keep_their_own_text`,
  `e2e_tests/large_repos.rs::e2e_sparse_checkout_folders_are_chosen_from_the_tree`,
  `e2e_tests/open_state.rs::history_files_tab__folders_start_closed_and_stay_on_return_from_git_refs`,
  `open_state.rs::history_files_tab__the_filter_leaves_the_open_folders_as_they_were`,
  `open_state.rs::history_files_tab__reload_keeps_the_open_folders_that_remain`,
  `open_state.rs::history_files_tab__a_commit_or_checkout_that_adds_or_removes_files_is_listed`,
  `open_state.rs::history_files_tab__a_refresh_with_the_index_unchanged_reads_no_files`.

Acceptance:

- [ ] A click on a file in **Files** opens it in the file view, keeps the tree and hides the inspector.
- [ ] The filter of **Files** keeps its own text apart from the filter of **Refs**.
- [ ] A folder's menu collapses and expands it.
- [ ] Every folder starts closed; `dir` opened, then Refs and Files again, `dir` is still open.
- [ ] With `dir` open, filtering by `o.txt` shows `other/o.txt` and not `dir`'s files; the filter cleared, `dir` is
      open and `other` closed.
- [ ] With `dir` and `gone` open, `gone` removed and **Reload Files**, only `dir` stays open (`kept`, never opened,
      stays closed).
- [ ] A skip-worktree file and a submodule are not listed.
- [ ] A file committed from a terminal is listed after the next refresh, and a checkout that removes it takes it out,
      with no *Reload Files* and the tree on screen all along.
- [ ] A refresh that sees a file edited, the index unchanged, starts no `git ls-files`.

### `history.search-code` — Search code at a commit

Searches the text of every file as one commit has it (`git grep`) and shows the line found in its file at that commit.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::grep_at_revision(root: &str, commit: &str, query: &str, options: GrepOptions,
  limit: usize, cancel: &AtomicBool, on_hits: &mut dyn FnMut(Vec<GrepHit>)) -> AppResult<GrepEnd>`
  (`crates/ctrlgit-core/src/ops/grep.rs`); the window `CodeSearchModal` (`crates/ctrlgit-ui/src/modals/code_search.rs`).
- **Implemented in**: `code_search_target`, `open_code_search`, `render_code_search`, `start_code_search`,
  `read_code_search_file`, `close_code_search` (`crates/ctrlgit-ui/src/app/code_search.rs`).
- **Entry points**: *Search Code at This Commit…* in a commit's right-click menu (stash rows too); the palette (the
  commit selected in the graph, else `HEAD`). In the window: *Search code*, `Enter` or **Search**, *Match Case* (`Aa`),
  *Match Whole Word* (`ab`), *Use Regular Expression* (`.*`), **Stop**, `↑`/`↓` through the lines, the commit's name
  (shows it in the graph), `Esc` closes.
- **Commands**: `PaletteCommand::SearchCode` (*Git: Search Code at a Commit… (git grep)*).
- **Offered when**: the repository has a commit.
- **Plan**: `git -c grep.patternType=default -c grep.extendedRegexp=false -c grep.fullName=true grep -I -n --column -z
  --no-color [-i] [-w] (-E | -F) -e <query> <commit> --` (`-i` unless *Match Case*, `-E` with a regular expression);
  a picked line's file: `git show <commit>:<path>`. An empty query runs nothing.
- **Thread**: *background* (`ctrlgit-grep`); **Stop**, a new search, closing or switching repository stops git. At most
  20 000 lines; the list is virtualized.
- **After**: *N lines in M files*; the first line found is opened, its file shown at the commit with the match
  selected. The last query and options are offered again in the same repository, for the session.
- **Refuses**: the palette: *The repository has no commit yet*. *No line matches*; *The first 20000 lines in 12
  files: refine the search to see the others* (the counts as found); *Stopped before a line was found*;
  *git grep: <error>*; *Could not start the search: <error>*; *This file is not UTF-8 text.*
- **Uses**: `graph.select-commit`.
- **Tested by**: `crates/ctrlgit-core/tests/grep_at_revision.rs::a_search_reads_the_files_as_the_commit_has_them`,
  `grep_at_revision.rs::the_user_s_grep_settings_change_nothing`,
  `grep_at_revision.rs::a_search_stops_at_its_limit_and_says_so`,
  `crates/ctrlgit-ui/src/modals/code_search.rs::tests::the_window_draws_only_the_lines_in_view_however_many_were_found`,
  `modals/code_search.rs::tests::the_file_of_a_hit_opens_with_the_match_selected`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_search_code_finds_the_lines_of_a_commit_from_the_palette_and_the_commit_menu`.
- **Differs**: from the palette, with a commit selected that is not among the loaded rows (from the reflog, a file's
  history), `code_search_target` (`app/code_search.rs`) searches `HEAD` instead; only the window's title names the
  commit searched.

Acceptance:

- [ ] From the palette on `HEAD`, `TWO` finds `a.txt:2` and says *1 line in 1 file*; `Esc` closes the window.
- [ ] *Search Code at This Commit…* on `HEAD~1` with the same query says *No line matches*.
- [ ] A binary file and the working tree's changes are not searched.
- [ ] With a limit of 10 and more lines found, the search stops and is marked cut; exactly 50 lines with a limit of
      50 is not cut.
- [ ] **Stop** after one line says *Stopped: 1 line in 1 file so far*.
- [ ] A query `--force` is searched as text; a revision `--output=x` is refused.
- [ ] 20 000 lines found draw only the lines in view.
