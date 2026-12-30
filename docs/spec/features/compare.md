# Compare

Two revisions compared: the **Compare** tab, every changed file's diff in one scrolling stream between two branches,
tags, commits, stashes or the working tree; *Compare these two commits* from the graph; editing a file from Compare;
and range-diff, two versions of the same series of commits compared commit by commit. The guide describes them in
[§1 Workbench Overview](../../USER_GUIDE.md#1-workbench-overview) (the Tabs), the Compare bullet of
[§21](../../USER_GUIDE.md#21-keyboard-arrow-navigation-in-diffs--lists) and
[§2 Range-Diff: Two Versions of a Branch](../../USER_GUIDE.md#range-diff-two-versions-of-a-branch). How one diff is
drawn is `diff.show`; opening the comparison in a diff tool is `diff.open-in-diff-tool`.

### `compare.show` — The Compare tab

Shows every file changed between two revisions, as one scrolling stream of diffs with the list of changed files on the
right, to review a branch or a range at once.

- **Kind**: View
- **Function**: `CtrlGitApp::render_compare_view` with `render_compare_actions`, `render_compare_stream`,
  `render_compare_file`, `render_compare_file_list`, `file_header`, `file_row_menu`
  (`crates/ctrlgit-ui/src/app/compare_view.rs`).
- **Implemented in**: `start_compare`, `receive_compare`, `compare_jump_to`, `compare_step_file`, `compare_step_change`
  (`app/compare_view.rs`); the palette arm in `app/actions.rs`.
- **Entry points**: the **Compare** tab of the top bar; the palette; *Compare with '<upstream>'* and *Compare
  '<branch>' with '<current>'* in a branch's menu; *Compare '<head>' with '<base>'* when a branch is dropped on another;
  the graph's commit menu (`compare.two-commits`). In the view: the list (*Filter files...*, *Path View* / *Tree View*,
  a click brings the file to the top), the file steps (*Previous File* / *Next File*, `Alt+↑`/`Alt+↓`, `↑`/`↓` when not
  typing), the change steps (*Previous Change (Shift+F7)* / *Next Change (F7)*), *Collapse All Files*, *Unified Diff* /
  *Side-by-Side Diff*, *Word Wrap* (`Alt+Z`), *Show Full File* / *Show Changes Only*, *Show Leading/Trailing Whitespace
  Differences*, *Edit File (Ctrl+S saves)* (`compare.edit-file`), *Filter Graph by this File* (`graph.path-filter`),
  *Reveal in File Manager*; a file's menu: *Go to Diff*, *Edit in CtrlGit*, *Open in <editor>*, *Open in Diff Tool*,
  *Reveal in File Manager*, *Filter Graph by '<path>'*, *Restore as in '<label>'* (`changes.restore-file`), *Copy
  Relative Path*, *Copy Full Path*; a folder's: *Collapse Folder*, *Reveal in File Manager*, *Restore Folder as in
  '<label>' (N files)*, *Filter Graph by Folder '<path>'*, *Copy Relative Path*, *Copy Full Path*; a file header's:
  *Collapse File*, and the file's entries. Each copy says what it copied in the status bar (*Copied the relative
  path: <path>*, *Copied the full path: <path>*; `app.context-menus`).
- **Commands**: `PaletteCommand::OpenCompare` (*View: Compare Branches, Tags or Commits*).
- **Offered when**: a repository is open.
- **Reads**: the two revisions resolved to commits, then the changed files (`compare.pick-revisions`), then the diffs in
  view (`compare.read-diffs`).
- **Thread**: *background* for every read; drawing lays out only the files in view; no git and no file read per frame.
- **After**: *N changed files*; *Changed Files (N)* (*(N matched)* when filtered), folders first, in natural order;
  the first file selected. A diff longer than the view keeps its file's header pinned at the top until the next file
  pushes it out; the overview ruler marks the removed and added rows of the files laid out, and a click or a drag on
  it scrolls there; images show a preview that opens the image diff. The pair, the filter and the folded files are
  kept per repository tab.
- **Refuses**: the palette: *Open a repository first*. No change: *No differences between '<base>' and '<target>'*,
  *Both revisions are identical or have no file changes.*, **Run Comparison**.
- **Settings**: `ctrlgit.diff.style`, `ctrlgit.diff.wordWrap`, `ctrlgit.flowDiff.collapseUnchanged`,
  `ctrlgit.diff.ignoreTrimWhitespace`, `ctrlgit.files.treeView`, `ctrlgit.inspectorWidth` (the list's width).
- **Uses**: `compare.pick-revisions`, `compare.read-diffs`, `compare.edit-file`, `diff.show`,
  `diff.open-in-diff-tool`, `graph.path-filter`, `changes.restore-file`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/compare.rs::e2e_compare_lists_changed_files_and_filters_them`,
  `e2e_tests/compare.rs::e2e_compare_swap_selects_files_and_collapses_diffs`,
  `e2e_tests/compare.rs::e2e_compare_steps_files_and_toggles_whole_file_and_whitespace`,
  `e2e_tests/compare.rs::e2e_compare_pins_the_header_of_the_file_scrolled_through`,
  `e2e_tests/compare.rs::e2e_compare_has_the_overview_ruler_and_word_wrap_of_the_diff_view`,
  `e2e_tests/compare.rs::e2e_an_arrow_key_in_compare_steps_one_file`.

Acceptance:

- [ ] Comparing two commits that change 2 files shows *Changed Files (2)*; the filter `a` shows *(1 matched)*.
- [ ] *Next File* brings the next file's header to the top of the stream; `↓` (not typing) steps one file.
- [ ] *Show Full File* shows the whole file with its first change in the middle; *Show Changes Only* goes back.
- [ ] Scrolling through a long diff keeps its header pinned until the next file's header reaches it.
- [ ] `Alt+Z` wraps the long lines of the stream.
- [ ] Two identical revisions say *No differences between 'HEAD' and 'HEAD'*.

### `compare.pick-revisions` — Choose the two revisions

The **From:** and **To:** pickers of Compare: any branch, tag, stash, commit, typed revision or the working tree, and
**Swap**.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::resolve_commit(root: &str, rev: &str) -> AppResult<String>` and
  `ctrlgit_core::ops::get_compare_files(root: &str, base: &str, target: &str) -> AppResult<Vec<FileChange>>`
  (`crates/ctrlgit-core/src/ops/diff.rs`); the picker in `crates/ctrlgit-ui/src/app/ref_picker.rs`.
- **Implemented in**: `start_compare`, `receive_compare` (`app/compare_view.rs`).
- **Entry points**: *From:* and *To:* (*Branch, tag, stash or SHA...*), with the groups *Working Tree (the files on
  disk, uncommitted changes included)*, *Use: "<typed>"*, *Tags*, *Local Branches*, *Remote Branches*, *Stashes*,
  *Commits* (the 25 newest, or 60 matches); **⇄ Swap** (*Swap From and To*); **Compare**.
- **Offered when**: always in the Compare tab; it opens on `HEAD~1` → `HEAD`.
- **Plan**: each side resolved to a commit (in-process, or `git rev-parse --verify <rev>^{commit}`); then
  `git diff --name-status -z <base> <target>` (kept by commit ids), or with the working tree
  `git diff --name-status -z [-R] <rev> --` (`-R` when the working tree is *From*; untracked files are not listed).
- **Thread**: *background* (`ctrlgit-compare`). Typing only filters the list: the comparison runs on `Enter`, a pick,
  leaving the field, or a pair set from elsewhere.
- **After**: the stream and the list of the new pair; the first file selected.
- **Refuses**: *Compare failed: <error>*, and in the view *Could not compare '<base>' with '<target>'*, the error,
  *Pick a branch, tag or commit in From and To, or type a revision such as HEAD~2.*, **Try Again**. A revision starting
  with `-`: *'<value>' is not a valid revision: git would read it as an option.*
- **Uses**: `compare.show`, `compare.read-diffs`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/compare.rs::e2e_compare_runs_a_typed_revision_once_entered_and_shows_why_it_failed`,
  `e2e_tests/compare.rs::e2e_compare_swap_selects_files_and_collapses_diffs`,
  `e2e_tests/compare.rs::e2e_compare_with_the_working_tree`,
  `crates/ctrlgit-core/tests/compare_working_tree.rs::a_revision_compares_with_the_files_on_disk`,
  `e2e_tests/repos.rs::e2e_each_repository_keeps_its_own_searches_drafts_and_comparison`.

Acceptance:

- [ ] Typing `nopex` in *From* compares nothing; `Enter` runs exactly one comparison and shows *Could not compare
      'nopex' with 'HEAD'*.
- [ ] **Swap** on `HEAD~1` → `HEAD` compares `HEAD` → `HEAD~1`, and a file added becomes `D`.
- [ ] `HEAD` → *Working Tree* lists `a.txt` `M`, `gone.txt` `D`, `new.txt` `A`; reversed, `gone.txt` is `A`.
- [ ] *Working Tree* → *Working Tree* lists nothing.
- [ ] `--output=x` as a revision is refused without running git.

### `compare.read-diffs` — Read the diffs of the stream as they scroll

Reads each file's diff only when it comes near the view and frees what is far away, so that a comparison of thousands
of files opens at once and stays within memory.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::get_compare_change_diff(root, base, target, file: &FileChange) ->
  AppResult<String>` and `get_compare_file_diff(root, base, target, path) -> AppResult<String>`
  (`crates/ctrlgit-core/src/ops/diff.rs`).
- **Implemented in**: `request_compare_diffs`, `request_compare_previews`, `release_compare_memory`,
  `clear_compare_diffs` (`app/compare_view.rs`).
- **Plan**: between commits, in-process when `ctrlgit.git.inProcessReads` is on, else
  `git diff -U5 --no-color --no-ext-diff --submodule=short <base> <target> -- <path>` (`-U1000000` for the full file);
  a renamed file `git diff -U5 -M … <base> <target> -- <old> <new>`; with the working tree
  `git diff -U5 --no-color --no-ext-diff --submodule=short [-R] [-M] <rev> -- [<old>] <path>`. Whitespace at the start
  and end of lines is hidden after the diff is read, not by git.
- **Thread**: *background*: 2 diff workers and 2 image workers; the files in view first, then 6 below and 2 above;
  reads no longer wanted are dropped. At most 48 MB of diff text and 32 MB of previews: past that, the files farthest
  from the view are freed down to three quarters. Leaving the tab frees the diffs (the list and the position stay).
- **Uses**: `compare.show`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/compare.rs::e2e_compare_of_many_files_reads_what_is_in_view`,
  `e2e_tests/compare.rs::e2e_compare_reads_a_rename_scrolled_to_against_its_old_name`,
  `crates/ctrlgit-core/tests/compare_working_tree.rs::a_files_two_versions_are_read_from_the_side_on_disk_too`.

Acceptance:

- [ ] Comparing 301 changed files reads fewer than 40 diffs before scrolling.
- [ ] Leaving the Compare tab empties the cache of its diffs and keeps the 301 files listed.
- [ ] A renamed file scrolled to is read against its old name.
- [ ] *Show Full File* reads the diff with `-U1000000`.

### `compare.two-commits` — Compare two commits from the graph

Opens Compare on two commits picked in the graph, always from the older to the newer, or on one commit and `HEAD` or
the working tree.

- **Kind**: View
- **Function**: `oldest_first(rows, hashes)` (`crates/ctrlgit-ui/src/graph/canvas.rs`).
- **Implemented in**: the `GraphAction::CompareCommits { from, to }` arm (`app/graph_tab.rs`); with two commits
  selected the inspector compares them too (`update_commit_selection_details`, `app.rs`).
- **Entry points**: the commit menu of the graph: *Compare these two commits* (two commits selected), *Compare with
  HEAD* (*The files changed from this commit to the one checked out*), *Compare with Working Tree* (*The files changed
  from this commit to the ones on disk, uncommitted changes included*).
- **Offered when**: *Compare these two commits*: exactly two commits selected, whichever row is right-clicked; *Compare
  with HEAD*: the commit is not `HEAD`.
- **Thread**: *window* to set the pair; the reads are `compare.pick-revisions`'s.
- **After**: the Compare tab, *From* the commit drawn lower in the graph, *To* the upper (`git diff older newer`).
  Picking the same pair again does not read it again.
- **Uses**: `compare.show`, `graph.select-commit`, `graph.commit-menu`.
- **Tested by**: `crates/ctrlgit-ui/src/graph/canvas.rs::two_compared_commits_go_from_the_older_to_the_newer`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_shift_click_selects_the_history_and_ctrl_click_compares_any_two_commits`,
  `e2e_tests/changes.rs::e2e_multi_commit_selection_reads_files_in_the_background`.

Acceptance:

- [ ] With rows `new, mid, old`, the commits `new` and `old` selected in either order compare `old` → `new`.
- [ ] *Compare these two commits* opens the Compare tab with *From* the older full hash and *To* the newer.
- [ ] *Compare with Working Tree* on a commit sets *To* to *Working Tree*.
- [ ] Two commits selected with `Ctrl+Click` show *Comparing 2 Commits* in the inspector, from the older.

### `compare.edit-file` — Edit a file from Compare

Edits the working tree's copy of a compared file in place of the stream, with CtrlGit's editor.

- **Kind**: Operation
- **Function**: `CodeEditor::open(repo_root, path)` (`crates/ctrlgit-ui/src/inspector/code_editor.rs`); saved by
  `save_editor_file` (`app/diffs.rs`); left by `compare_leave_editor` (`app/compare_view.rs`).
- **Implemented in**: `compare_edit`, `render_compare_editor`, `compare_leave_editor`
  (`crates/ctrlgit-ui/src/app/compare_view.rs`); `Esc` in `handle_shortcuts` (`app/shortcuts.rs`).
- **Entry points**: the pencil of the bar (*Edit File (Ctrl+S saves)*) or of a file's header (*Edit '<path>' Here (its
  working-tree copy)*); *Edit in CtrlGit* in a file's menu; `Ctrl+S` saves; *Back to the Comparison (Esc)*, the
  *Comparison (Esc)* tab or `Esc` goes back (typing in the file, the first `Esc` leaves the text); `Alt+↑`/`Alt+↓` edit
  the previous or next file.
- **Offered when**: the file is in the working tree, whatever the two sides are; a raster image opens the image diff
  instead.
- **Asks**: when the file changed on disk since it was opened: *File Changed on Disk* (`diff.edit-file`).
- **Plan**: no git; the file is written to disk.
- **Thread**: *window* (reads and writes one file).
- **Danger**: Confirm, because saving over a file changed on disk replaces that change.
- **Undo**: `Ctrl+Z` undoes the typing while editing; a save is not taken back by `undo.undo`.
- **After**: *Saved '<path>'*; when a side is the working tree, that file's diff is read again. The editor opens at
  the stream's line at the top of the view, else at the first changed line; going back (button, tab or `Esc`), the
  stream shows the line the editor had at its top.
- **Refuses**: *'<path>' can't be edited here.* with *It is not in the working tree: the edit mode edits the files on
  disk, and '<head>' is checked out. Check out '<target>' to edit its files.*, or *'<path>' is too large to edit here
  (N KB).*, *'<path>' is not UTF-8 text: edit it in another editor.*, *'<path>' is a binary file.*
- **Uses**: `diff.edit-file`, `compare.read-diffs`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/compare.rs::e2e_compare_edit_mode_edits_the_file_in_place_of_the_stream`,
  `e2e_tests/compare.rs::e2e_compare_edit_mode_reads_a_file_it_cannot_edit_once`,
  `e2e_tests/compare.rs::e2e_compare_edit_mode_keeps_the_line_at_the_top`,
  `e2e_tests/compare.rs::compare_edit_file__esc_goes_back_to_the_line_the_editor_had_at_its_top`,
  `e2e_tests/compare.rs::e2e_compare_with_the_working_tree`,
  `e2e_tests/compare.rs::e2e_file_view_and_compare_view_built_in_editor_and_context_menus`.

Acceptance:

- [ ] Editing `a.txt` from Compare and `Ctrl+S` writes `one\ntwo\nthree\n` to disk and says *Saved 'a.txt'*.
- [ ] *Next File* while editing edits `dir/c.txt`.
- [ ] Comparing with the working tree, a save shows `+bee saved` in that file's diff.
- [ ] A file not in the working tree says *'<path>' can't be edited here.* and is checked only once.
- [ ] *Back to the Comparison (Esc)* shows the stream at the line the editor had at its top.
- [ ] `Esc` (a second one when the text has the keyboard) does the same: the stream at the line the editor had at its
      top, not where the stream was before the edit.

### `compare.range-diff` — Range-diff: two versions of a branch

Compares two versions of the same series of commits (`git range-diff`), commit by commit, to see what a rebase, an
amend or a force push changed.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::range_diff(root: &str, base: Option<&str>, old: &str, new: &str) ->
  AppResult<Vec<RangeDiffPair>>` and `parse_range_diff` (`crates/ctrlgit-core/src/ops/range_diff.rs`); the window
  in `crates/ctrlgit-ui/src/modals/range_diff.rs`.
- **Implemented in**: `range_diff_base`, `open_range_diff`, `open_range_diff_of_previous_version`, `render_range_diff`,
  `compare_range_diff` (`crates/ctrlgit-ui/src/app/range_diff.rs`); the palette arms in `app/actions.rs`.
- **Entry points**: *Range-Diff with Previous Version…* in a local branch's menu; *Range-Diff with '<upstream>'…* (the
  upstream not gone); **Compare…** in the refused-push dialog (`sync.push`); the palette, for the branch checked out.
- **Commands**: `PaletteCommand::RangeDiffPrevious` (*Git: Range-Diff Current Branch with Its Previous Version…*),
  `PaletteCommand::RangeDiffUpstream` (*Git: Range-Diff Current Branch with Its Upstream… (after a force push)*).
- **Offered when**: the repository has a commit and `HEAD` is on a branch; with an upstream for the second, not gone
  from its remote.
- **Asks**: the window *Range-Diff*: *Old version* (`<branch>@{1}`, or the upstream), *New version* (the branch),
  *Since* (the main line: a local `main`, `master`, `trunk` or `develop`, its remote branch when the local one is
  behind, else the same on a remote; empty, where they part); **Compare** or `Enter`.
- **Plan**: `git -c core.abbrev=no range-diff --no-color <since> <old> <new>`; *Since* empty:
  `git -c core.abbrev=no range-diff --no-color <old>...<new>` (`core.abbrev`: Git 2.39's rows ignore `--abbrev`).
- **Thread**: *background* (`read_then_in`, *Comparing…*); an older answer is dropped; it cannot be cancelled. The pairs
  and the difference are virtualized.
- **After**: *N the same, N changed, N only in the old version, N only in the new one*; each pair `=` the same, `!`
  changed, `<` only in the old version, `>` only in the new one; the first changed pair selected, its difference on the
  right (`+` and `-` lines: what the new version has and lacks), message and author included; **Show in Graph**
  closes the window and goes to the commit (the new side's, else the old) in the graph (`graph.load-more`). `↑`/`↓` move through the pairs; `Esc`
  closes. The window closes when the repository shown changes.
- **Refuses**: the palette: *The repository has no commit yet*, *HEAD is not on a branch*, *The current branch has no
  upstream*, *The current branch's upstream is gone from the remote: nothing to compare with*. No previous version: *'<branch>' has no earlier version in its reflog here (<error>)*. Nothing on either
  side: *No commits on either side*. Git's error: its first `fatal:` or `error:` line. A revision starting with `-` is
  refused.
- **Uses**: `compare.show`, `graph.select-commit`, `sync.push`.
- **Tested by**: `crates/ctrlgit-core/tests/range_diff.rs::a_rebased_branch_is_compared_with_its_version_before_the_rebase`,
  `crates/ctrlgit-core/src/ops/range_diff.rs::tests::rows_and_interdiffs_are_read`,
  `crates/ctrlgit-ui/src/modals/range_diff.rs::tests::the_first_changed_pair_is_shown_and_the_summary_counts_each_kind`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_range_diff_compares_a_rewritten_branch_with_its_previous_version`,
  `crates/ctrlgit-ui/src/modals/command_palette.rs::app_command_palette__groups_follow_the_menus_and_reasons_name_what_is_listed`,
  `crates/ctrlgit-core/tests/branch_ops.rs::compare_range_diff__a_branch_beside_a_tag_of_its_name_is_the_branch`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::compare_range_diff__the_branch_and_its_base_are_the_ones_meant_beside_names_of_the_other_kind`.

Acceptance:

- [ ] *Range-Diff with Previous Version…* on `topic` after a rebase fills *Old version* `topic@{1}`, *New version*
      `topic`, *Since* `main`, and reads *0 the same, 1 changed, 0 only in the old version, 0 only in the new one*.
- [ ] A rebased series pairs *add b* and *add x* as `=`, *add y* as `!` (its difference has `+    add y (reworded)`),
      *dropped later* as `<` and *added after* as `>`.
- [ ] The palette's *Previous Version* on `main` fills `main@{1}` and an empty *Since*.
- [ ] `Esc` closes the window.
- [ ] With `HEAD` detached, both commands say *HEAD is not on a branch*; without an upstream, the second says *The
      current branch has no upstream*.
- [ ] A revision `nowhere` or `--output=x` gives an error and no pairs.
- [ ] With a tag of the branch's name and a local branch `origin/main`, the range-diff compares the branch and
      `refs/remotes/origin/main`.
