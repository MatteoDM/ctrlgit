# Diff

Showing a change or a file: the diff viewer of the inspector and its two modes, the whole file or the changes only,
whitespace, changed words, the overview ruler, word wrap, encodings and syntax colours, find, selection and copy,
stepping through changes and files; the file view and the Markdown preview with its links and Mermaid diagrams; the
image and hex diffs and the Git LFS cache they read; editing a file in CtrlGit; saving a committed version elsewhere;
the external diff tool and the external editor. Staging and discarding selected lines are in `changes.`; blame and
history in `history.`; the Compare stream in `compare.`.

The guide describes them in [§4 Diff Viewer](../../USER_GUIDE.md#4-diff-viewer--line-level-partial-staging)
([Split & Unified Diff Modes](../../USER_GUIDE.md#split--unified-diff-modes),
[The File and Its History](../../USER_GUIDE.md#the-file-and-its-history),
[Markdown Preview](../../USER_GUIDE.md#markdown-preview),
[Changed Words, Overview Ruler, Word Wrap and Encoding](../../USER_GUIDE.md#changed-words-overview-ruler-word-wrap-and-encoding),
[Comparing in an External Diff Tool](../../USER_GUIDE.md#comparing-in-an-external-diff-tool)),
[§17 Visual Image & Hex Diffs](../../USER_GUIDE.md#17-visual-image--hex-diffs),
[§21 Keyboard Arrow Navigation](../../USER_GUIDE.md#21-keyboard-arrow-navigation-in-diffs--lists) and
[§11 Preferences & Settings](../../USER_GUIDE.md#11-preferences--settings) (Editor & Line Endings, Diff, Blame &
Merge, External Tools).

### `diff.show` — Show the diff of a changed file

The diff of one file in the centre: the working tree against the index, the index against `HEAD`, a commit or a
stash against its first parent, or a range of commits, in unified or side-by-side mode, with the changes only or the
whole file, with or without whitespace changes at the ends of lines.

- **Kind**: View
- **Function**: `crate::inspector::diff_view::render_diff_viewer(ui, diff_text, file_path, mode, selection_state,
  is_working_tree, is_staged, options) -> Option<DiffAction>`
- **Implemented in**: `crates/ctrlgit-ui/src/app/graph_tab.rs` (the diff bar and panel), `app/diffs.rs`
  (`request_file_diff`, `set_diff_mode`, `toggle_collapse_unchanged`, `toggle_trim_whitespace`, `show_large_diff`),
  `app/messages.rs` (the diff received), `toolbar.rs` (`diff_style`, `full_file_toggle`, `whitespace_toggle`,
  `hex_toggle`), `inspector/diff_view.rs`.
- **Entry points**: a click (or `↑`/`↓`) on a file of the Unstaged or Staged list, of a commit's, a stash's or several
  commits' files; in the diff bar the mode buttons **Unified Diff** and **Side-by-Side Diff**, **Show Full File** /
  **Show Changes Only**, **Show Leading/Trailing Whitespace Differences**; **Close diff (Esc)**;
  *Settings → Diff, Blame & Merge* (*Default diff style*, *Collapse unchanged regions*, *Show leading/trailing whitespace differences*).
- **Offered when**: a repository is open and a file row is chosen. A control that does not apply to what is shown
  (the text controls over a hex diff, blame or the file) is dimmed, never hidden.
- **Reads**: the file's diff (`diff.read-file-diff`) on the diff reader thread; whitespace changes hidden by
  `diff.text-diff`; side by side, blocks lined up by `diff.changed-words`.
- **Thread**: background for the read (a newer click replaces one not started yet); the window lays out the diff once
  per text (`ParsedDiff`, `DiffLayout`) and draws only the rows in view. Blocks of more than 12,000 characters to line
  up are lined up on a worker (`AlignWorker`), at most 400,000 characters per diff.
- **After**: the diff opens scrolled to its first change; switching mode, wrap, whole file or whitespace keeps the line
  read at the top (the whole file and whitespace bring the change in view to the middle). While a file fills the
  centre the left sidebar steps aside (`Ctrl+Shift+B` brings it back).
- **Refuses**: an empty diff says *Binary file or no differences.*; one whose changes are only hidden whitespace says
  *Only whitespace changes at the start or end of lines (hidden).* with **Show Whitespace Changes**; a diff with
  headers only says what changed (*Renamed from 'a' to 'b'; the content is unchanged.*, *Mode changed from 100644 to
  100755; the content is unchanged.*); a diff over 50 MB says *This diff is too large to show (50.00 MB).* with **Show Anyway**; a diff git
  cannot give says *Git could not show the changes of this file.* and the status message *Could not load the diff of
  <path>: <error>*.
- **Settings**: `ctrlgit.diff.style` (`unified`, the default, or `side-by-side`), `ctrlgit.flowDiff.collapseUnchanged`
  (on: 5 lines of context; off: the whole file), `ctrlgit.diff.ignoreTrimWhitespace` (off), `ctrlgit.diff.hideSidebar`
  (on), `ctrlgit.editor.fontSize` (14), `ctrlgit.editor.tabSize` (4).
- **Uses**: `diff.read-file-diff`, `diff.text-diff`, `diff.changed-words`, `diff.syntax-highlighting`,
  `diff.overview-ruler`, `diff.word-wrap`, `diff.encoding`, `diff.find`, `diff.select-text`, `diff.step-change`,
  `diff.step-file`, `diff.image-diff`, `diff.hex-diff`, `diff.edit-file`, `changes.stage-lines`,
  `changes.discard-lines`, `history.blame`, `history.file-history`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_diff_style_setting_applies_now_and_after_a_restart`,
  `…/diffs.rs::e2e_collapse_unchanged_off_shows_the_whole_file`,
  `…/diffs.rs::e2e_whitespace_toggle_hides_changes_at_line_ends`,
  `…/diffs.rs::e2e_a_diff_too_large_is_read_only_when_asked`,
  `…/diffs.rs::e2e_a_diff_git_cannot_give_is_shown_as_an_error`,
  `ctrlgit-ui/src/inspector/diff_view.rs::unified_view_draws_only_the_rows_in_view`.
- **Differs**: the palette has no command to switch between Unified and Side-by-Side, between the whole file and the
  changes only, or to show or hide whitespace changes: the View group of `PaletteCommand::ALL`
  (`modals/command_palette.rs:503-512`) has word wrap, Markdown preview and hex only, while the bar's buttons
  (`toolbar.rs:131`, `toolbar.rs:172`, `toolbar.rs:181`) are reachable only with the mouse (`feature-completeness`
  skill, rule 1).

Acceptance:

- [ ] Choosing *Side-by-Side (Split)* in *Settings → Diff, Blame & Merge* writes `ctrlgit.diff.style` = `side-by-side`, the
      open diff switches at once, and a restart opens diffs side by side.
- [ ] With *Collapse unchanged regions* off, a file of 400 lines with one change shows all 400 lines; **Show Changes
      Only** writes `ctrlgit.flowDiff.collapseUnchanged` = true and the diff is read again with `-U5`.
- [ ] With whitespace changes hidden, a file whose only change is `  b` → `\tb` shows *Only whitespace changes at the
      start or end of lines (hidden).*, never *Binary file or no differences.*, and **Show Whitespace Changes** shows
      `+\tb`.
- [ ] An untracked file of 50 MB + 1 byte shows *This diff is too large to show (50.00 MB).* without running git;
      **Show Anyway** reads it and keeps reading that file whatever its size until CtrlGit closes.
- [ ] A diff git refuses shows *Git could not show the changes of this file.*, not "no differences".
- [ ] Clicking changed files and refreshing starts no git process when in-process reads are on.

### `diff.read-file-diff` — Read the diff of a file

The unified diff of one file for the diff viewer, read in process by gitoxide where it can, by `git diff` where it
cannot.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::get_change_diff(root, source: &DiffSource, file: &FileChange) -> AppResult<String>`
  (with `change_diff_size(root, source, file) -> Option<u64>` before it and `cached_change_diff` for diffs already
  read).
- **Implemented in**: `crates/ctrlgit-core/src/ops/diff.rs`, `crates/ctrlgit-core/src/git/inproc*.rs`; called by
  `CtrlGitApp::request_file_diff` (`crates/ctrlgit-ui/src/app/diffs.rs`).
- **Reads**: the source: `Unstaged` (index → working tree; an untracked file against nothing), `Staged` (`HEAD` →
  index), `Worktree` (`HEAD` → working tree), `Commit` (first parent, or the empty tree for a root commit → commit),
  `Compare` (from → to), `Conflict` (git's combined diff).
- **Plan**: in process first (no git process) for every source but a conflict; else, as the Git Console shows it:
  - `git diff -U5 --no-color --no-ext-diff --submodule=short <revisions> -- <path>`, where `<revisions>` is nothing
    (unstaged, conflict), `--cached` (staged), `HEAD` (working tree), `<parent> <commit>` or `<from> <to>`;
  - an untracked file: `git diff -U5 --no-color --no-ext-diff --no-index -- /dev/null <path>`;
  - a renamed file: `git diff -U5 -M --no-color --no-ext-diff --submodule=short <revisions> -- <old path> <new path>`;
  - against `HEAD` on a branch with no commit: `git rev-parse --verify --quiet HEAD`, then `git hash-object -t tree
    --stdin` and the same diff against that empty tree;
  - with *Collapse unchanged regions* off, `-U1000000` instead of `-U5`.
- **Thread**: background (the diff reader of `CtrlGitApp`); never on the window's thread.
- **Refuses**: a diff larger than `DIFF_SIZE_LIMIT` (50 MB, `50 * 1024 * 1024`) is not read until asked; a folder that
  is a repository of its own is not diffed (its panel says what it is); a git failure is an error, not an empty diff.
- **Settings**: `ctrlgit.flowDiff.collapseUnchanged`, `ctrlgit.git.inProcessReads`.
- **Uses**: `diff.encoding` (a file read in another encoding always goes through `git diff`). The working-tree side of
  a file whose `.gitattributes` give it a `working-tree-encoding` is converted as git converts it; an encoding the
  built-in reader does not know, `UTF-16` without a BOM, and on Windows and macOS any encoding past `UTF-16` and
  `ISO-8859-1`, send the diff to git.
- **Tested by**: `crates/ctrlgit-core/tests/option_like_names.rs::diff_read_file_diff__an_untracked_name_that_starts_with_a_dash_shows_its_content`,
  `ctrlgit-core/tests/inproc_vs_cli.rs::worktree_diffs_match_git_test`,
  `…/inproc_vs_cli.rs::compare_files_and_diffs_between_fixed_commits_match_git`,
  `…/inproc_vs_cli.rs::diffs_and_details_between_fixed_commits_are_cached_until_the_config_changes`,
  `ctrlgit-core/tests/inproc_setting.rs::expanded_diffs_show_the_whole_file_in_process_and_with_git`,
  `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_clicking_a_changed_file_loads_its_diff_in_the_background`,
  `…/diffs.rs::e2e_diffs_and_refreshes_start_no_git_process`,
  `ctrlgit-core/tests/inproc_vs_cli.rs::repo_refresh__a_file_in_utf16_written_big_endian_reads_as_git_reads_it`,
  `…/inproc_vs_cli.rs::repo_refresh__a_file_in_latin1_with_bytes_0x80_to_0x9f_reads_as_git_reads_it`,
  `…/inproc_vs_cli.rs::repo_refresh__a_file_in_another_encoding_reads_as_git_reads_it`,
  `…/inproc_vs_cli.rs::repo_refresh__a_file_in_utf16_without_a_bom_is_read_by_git`,
  `…/inproc_vs_cli.rs::repo_refresh__a_file_in_an_encoding_not_known_here_is_read_by_git`.

Acceptance:

- [ ] The in-process diff of a working-tree change, a staged change and a commit's file is byte for byte what
      `git diff -U5 --no-color --no-ext-diff` prints.
- [ ] With in-process reads off, a staged file's diff runs `git diff -U5 --no-color --no-ext-diff --submodule=short
      --cached -- <path>`.
- [ ] A file renamed in a commit is shown as one change, read with `-M` and both names, not as an added file.
- [ ] A diff between two fixed commits opened a second time starts no process and reads nothing.

### `diff.text-diff` — Line diffs and whitespace-only changes

The line diff of two texts held in memory, and a diff with its whitespace-only changes at the ends of lines turned
into context, with a map back to the lines of the original diff.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::text_diff::line_hunks(before, after) -> Vec<LineHunk>`,
  `ctrlgit_core::text_diff::hide_trim_whitespace_changes_mapped(diff) -> (String, HiddenWhitespaceMap)` (and
  `hide_trim_whitespace_changes(diff) -> String`).
- **Implemented in**: `crates/ctrlgit-core/src/text_diff.rs`; used by `app/messages.rs` (the diff received),
  `app/compare_view.rs`, `app/diffs.rs` (`picked_lines`) and the merge tool.
- **Rules of the result**:
  - `line_hunks` cuts both texts after each `\n` and compares lines with their line endings (histogram diff, then
    git's post-processing); each `LineHunk` is `before` → `after`, as 0-based ranges of lines, in order. Equal texts
    give no hunk; a missing final newline is a change.
  - `hide_trim_whitespace_changes`: inside each run of removed and added lines, a removed and an added line equal once
    trimmed at both ends become one context line with the new text; a hunk left without changes is dropped; a diff
    left with no hunk is the empty string. Line numbers in `@@` headers stay those of the original diff. The result is
    for reading, not for applying.
  - The map gives, for each shown line of each shown hunk, `(hunk, line)` of the original diff, or `None` for a
    whitespace-only change shown as context; `\ No newline at end of file` is not a line; `--- x` and `+++ y` inside
    a hunk are lines of it. Selected lines are staged or discarded through this map, from the diff git gave.
- **Uses**: `diff.show`, `changes.stage-lines`, `conflict.resolve`.
- **Tested by**: `ctrlgit-core/src/text_diff.rs::reports_each_changed_region_separately`,
  `…/text_diff.rs::a_missing_final_newline_is_a_change`,
  `…/text_diff.rs::whitespace_only_changes_at_line_ends_become_context`,
  `…/text_diff.rs::shown_lines_map_back_to_the_lines_of_the_original_diff`,
  `…/text_diff.rs::lines_that_look_like_file_headers_are_lines_of_the_hunk`.

Acceptance:

- [ ] `line_hunks("a\nb\nc\nd\ne\n", "a\nB\nc\nd\nx\ne\n")` is `[1..2 → 1..2, 4..4 → 4..5]`.
- [ ] `line_hunks("a\nb\n", "a\nb")` is `[1..2 → 1..2]`.
- [ ] In `@@ -1,4 +1,4 @@` with `-    indented`, `-old value`, `+\tindented  `, `+new value`, the indentation change
      becomes the context line ` \tindented  ` and `-old value` / `+new value` stay.
- [ ] `--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a \n+ a\n` gives the empty string.
- [ ] A diff with real changes only (`-one`, `+two`) comes out unchanged.

### `diff.changed-words` — Changed words inside replaced lines

Which characters changed inside a block of replaced lines, widened to whole words, and how the two sides line up side
by side, as VS Code's diff editor finds them.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::inline_diff::inline_block_diff(old: &[&str], new: &[&str], ignore_trim_whitespace) ->
  BlockDiff` (and `inline_block_changes(old, new, ignore_trim_whitespace) -> (LineChanges, LineChanges)`).
- **Implemented in**: `crates/ctrlgit-core/src/inline_diff.rs` (ported from VS Code's
  `defaultLinesDiffComputer`); drawn by `crates/ctrlgit-ui/src/inspector/diff_view.rs` (darker tint,
  `diff_add_word_bg`, `diff_del_word_bg`).
- **Rules of the result**:
  - Input: the removed lines of a block and the added lines after it. Output: for each line, the byte ranges that
    changed; an end of `TO_LINE_END` fills the rest of the row (the change runs on through the line break); and
    `alignment`, the groups of lines that start on the same row side by side, the last ending at the end of both sides.
  - Lines are first matched by their text without whitespace at their ends; each run of unmatched lines is compared
    character by character, then cleaned up so a change reads as whole words (a number is a whole word, changes one
    character apart are joined) and lines with little in common come out changed almost entirely.
  - A block with only removed or only added lines is changed as a whole (`0..TO_LINE_END` per line); equal lines have
    no ranges; ranges are bytes, so multi-byte characters are never cut.
  - A block of more than `MAX_BLOCK_CHARS` (20,000 characters) is not compared: changed as a whole, its lines side by
    side in order.
  - With `ignore_trim_whitespace`, whitespace at the start and end of each line is left out of the comparison.
- **Uses**: `diff.show` (both modes), `compare.show`.
- **Tested by**: `ctrlgit-core/src/inline_diff.rs::marks_the_words_that_changed`,
  `…/inline_diff.rs::a_number_is_marked_as_a_whole_word`,
  `…/inline_diff.rs::whitespace_at_the_ends_can_be_left_out`,
  `…/inline_diff.rs::a_line_inserted_inside_a_modified_block_takes_its_own_row`,
  `…/inline_diff.rs::lines_with_little_in_common_are_changed_to_their_end`,
  `ctrlgit-ui/src/inspector/diff_view.rs::the_words_that_changed_get_a_darker_tint_in_both_modes`.

Acceptance:

- [ ] `let total = price * quantity;` → `let total = price * amount + tax;` marks `quantity` and `amount + tax`.
- [ ] `pub const RULER_W: f32 = 14.0;` → `… = 16.0;` marks `14` and `16`.
- [ ] `    let a = 1;` → `\tlet a = 2;  ` marks `    `, `1;` and `\t`, `2;  `; with whitespace at the ends ignored, only
      `1` and `2`.
- [ ] `fn foo(a: i32) {` / `    let x = a + 1;` → `fn foo(a: i32, b: i32) {` / `    // add b` / `    let x = a + b;`
      puts the comment on a row of its own with an empty row on the left.
- [ ] `alpha beta gamma` → `one two three` marks `0..16` and `0..13`; removed lines with no counterpart are
      `0..TO_LINE_END`.
- [ ] A block of 20,000 characters is lined up as one group `(1, 1)` without being compared.

### `diff.syntax-highlighting` — Syntax colours of diffs and files

The colours of code by language in diffs, the file view and the editor, one set for a dark theme and one for a light
theme.

- **Kind**: Derivation
- **Function**: `crate::syntax::highlights(…) -> Highlights` (Sublime Text grammars through `syntect`, with `bat`'s
  extra grammars from `two-face`).
- **Implemented in**: `crates/ctrlgit-ui/src/syntax.rs`; used by `inspector/diff_view.rs`, `inspector/code_view.rs`,
  `inspector/code_editor.rs`.
- **Rules of the result**:
  - The grammar is chosen by the file's name (`Makefile`, `Dockerfile`), its extension or a `#!` line; about 200
    languages.
  - A diff's removed and added lines are coloured as their own side, and each hunk starts the grammar over.
  - Lines longer than 4,000 bytes (`MAX_LINE_BYTES`) stay plain; a document over 16 MB is not coloured.
  - Colours arrive from one worker thread, the most recently requested document first, helped by the other cores on
    a long one: the first lines after about 40 ms, the rest every 150 ms; until then the text is drawn plain.
    Colouring a document no longer shown stops soon; at most 12 documents are kept.
- **Uses**: `diff.show`, `diff.file-view`, `diff.edit-file`, `compare.show`.
- **Tested by**: `ctrlgit-ui/src/syntax.rs::common_languages_are_recognised_and_coloured`,
  `…/syntax.rs::a_new_hunk_starts_the_grammar_over_and_streams_are_separate`,
  `…/syntax.rs::highlighting_in_parts_on_several_threads_gives_the_colours_of_one_reading`,
  `…/syntax.rs::the_first_lines_shown_early_are_those_of_the_whole`,
  `…/syntax.rs::highlighting_no_longer_wanted_stops_soon`,
  `…/syntax.rs::diff_syntax_highlighting__a_comment_after_an_expression_does_not_stop_the_colours`,
  `ctrlgit-ui/src/inspector/diff_view.rs::the_code_of_a_diff_takes_its_syntax_colours_once_highlighted`.

Acceptance:

- [ ] A `.ts` file's `const x: number = 1;` colours `const` as a keyword and `1` as a number.
- [ ] A comment opened in the hunk above does not colour the next hunk.
- [ ] Colouring a long file in parts on several threads gives the same colours as one reading.
- [ ] A line of 4,001 bytes is drawn plain.
- [ ] A `.js` file with the line `a /* x */` is coloured, and so is the next file shown.

### `diff.overview-ruler` — Overview ruler

The strip at the right of a diff or a file that replaces the scrollbar: where the removed and added lines, the caret,
the other occurrences of the selection and the find matches are, and the part in view.

- **Kind**: View
- **Function**: the ruler of `crate::inspector::code_view` (`RulerView`, `RulerContent`, `RULER_W` = 21 points),
  drawn by `inspector/diff_view.rs` and `inspector/code_view.rs`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/code_view.rs`, `inspector/diff_view.rs`,
  `inspector/code_editor.rs`.
- **Entry points**: a click anywhere on the ruler jumps there; dragging the light box scrolls.
- **Offered when**: a text diff, a file opened from **Files** or a file being edited is shown.
- **Thread**: window; the marks are laid out once per layout, and drawn as a few rectangles per lane whatever the
  length of the diff.
- **Uses**: `diff.show`, `diff.find`, `diff.select-text`, `diff.word-wrap`.
- **Tested by**: `ctrlgit-ui/src/inspector/diff_view.rs::the_ruler_draws_a_few_rectangles_per_lane_however_long_the_diff`,
  `…/diff_view.rs::a_click_on_the_overview_ruler_scrolls_there`,
  `…/diff_view.rs::wrapped_lines_take_more_rows_and_the_ruler_follows_them`.

Acceptance:

- [ ] The right lanes show removed lines in red and added lines in green over the whole file, with the part in view
      as a light box across both.
- [ ] The left lane shows the caret's line in green, the other occurrences of the selected text in grey and the
      `Ctrl+F` matches in orange.
- [ ] A click on the ruler scrolls the view to that place; with word wrap on, the marks follow the wrapped rows.
- [ ] A 100,000-line diff with alternating removed and added lines draws a few rectangles per lane, not one per line.

### `diff.word-wrap` — Word wrap

Wraps long lines in the diff, the file view, the editor and Compare instead of scrolling sideways; the choice is kept.

- **Kind**: Operation
- **Function**: `CtrlGitApp::toggle_word_wrap()` (writes `ctrlgit.diff.wordWrap`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/diffs.rs` (`toggle_word_wrap`), `app/shortcuts.rs` (`Alt+Z`),
  `toolbar.rs` (`wrap_toggle`), `app/top_bar.rs` (*View → Word Wrap*), `app/actions.rs`.
- **Entry points**: the wrap button of the diff bar, the file view's bar and Compare's bar (*Word Wrap (Alt+Z)*);
  `Alt+Z`; *View → Word Wrap*; *View: Toggle Word Wrap* in the palette; *Settings → Diff, Blame & Merge → Word wrap*.
- **Commands**: `PaletteCommand::ToggleWordWrap`
- **Offered when**: always in the palette (with or without a repository; it shows *On* / *Off*); `Alt+Z` while a diff,
  a file or Compare's diffs are on screen, no text field has the keyboard and no dialog, palette or menu is open.
- **Thread**: window; a new layout keeps the line at the top of the view.
- **Danger**: None.
- **Undo**: turned back with the same button, key or command; not an entry of `undo.undo`.
- **Settings**: `ctrlgit.diff.wordWrap` (off by default).
- **Uses**: `diff.show`, `diff.file-view`, `diff.edit-file`, `compare.show`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_diff_view_rereads_another_encoding_wraps_and_highlights_a_word`,
  `…/diffs.rs::e2e_the_diff_keeps_its_line_through_resizes_wrap_and_the_whole_file`.

Acceptance:

- [ ] `Alt+Z` over a diff sets `ctrlgit.diff.wordWrap` to true; `Alt+Z` again sets it to false.
- [ ] *View: Toggle Word Wrap* shows *Off*, then *On* after it is run, also with no repository open.
- [ ] Turning wrap on or off keeps the line that was at the top of the view at the top.

### `diff.encoding` — Read a diff or file in another encoding

The encoding button of the diff and file bars: shows the encoding the text was read in and reads it again in another
common encoding, or guesses it.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::get_change_diff_in_encoding(root, source, file, encoding) -> AppResult<(String,
  &'static str)>`; for the file view `ctrlgit_core::encoding::decode(bytes, choice) -> (String, &'static str)`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/code_view.rs` (`encoding_picker`), `app/diffs.rs`
  (`set_file_encoding`, `reload_open_diff`, `load_editor_file`), `crates/ctrlgit-core/src/encoding.rs`.
- **Entry points**: the encoding button (`UTF-8` unless another was picked; amber when some bytes are not valid
  UTF-8), its list *Reopen with Encoding*: **Guess encoding**, then the 27 encodings of `COMMON_ENCODINGS` as
  `<label>    <name>` (`Western (Windows 1252, ISO 8859-1)    windows-1252`).
- **Offered when**: a text diff or the file view is shown; UTF-16 is not offered for a diff (git treats such files as
  binary).
- **Plan**: `git diff -U5 --no-color --no-ext-diff --submodule=short <revisions> -- <path>` (always git: it hands
  over the file's bytes), decoded in the encoding chosen.
- **Thread**: background: the diff reader for a diff, the file's read for the file view (`diff.file-view`).
- **After**: the choice is kept per path until CtrlGit closes; picking UTF-8 forgets it. The tooltip says
  *Encoding: <label>*, *(guessed)* when guessed, *Some bytes aren't valid UTF-8: pick the file's encoding or Guess
  encoding* when they are not. The lines of a working-tree diff are staged in the file's own bytes whatever the encoding
  (`changes.stage-lines`).
- **Uses**: `diff.guess-encoding`, `diff.read-file-diff`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_diff_view_rereads_another_encoding_wraps_and_highlights_a_word`,
  `…/diffs.rs::e2e_file_view_reads_a_file_in_the_guessed_encoding`.

Acceptance:

- [ ] A Latin-1 change `caf\xe9 cr\xe8me au lait` read as UTF-8 marks the button amber; choosing
      `Western (Windows 1252, ISO 8859-1)    windows-1252` shows `+café crème au lait`.
- [ ] Choosing `Unicode (UTF-8)    UTF-8` again forgets the file's choice and reads the diff as UTF-8.
- [ ] **Guess encoding** on that file reads it as `windows-1252` and remembers the choice `guess` for it.
- [ ] The list of a diff has no `UTF-16LE` or `UTF-16BE`; the file view's has them.

### `diff.guess-encoding` — Guess the encoding of a text

Which encoding a file or a diff was most likely written in, and the text read in a chosen encoding.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::encoding::guess(bytes) -> &'static str`, `decode(bytes, choice) -> (String,
  &'static str)`, `decode_diff(bytes, choice) -> (String, &'static str)`.
- **Implemented in**: `crates/ctrlgit-core/src/encoding.rs` (`encoding_rs`, `chardetng`).
- **Rules of the result**:
  - `guess`: the encoding its byte order mark names; else UTF-16LE or UTF-16BE when, in the first 4 KB, at least 70 %
    of the odd (or even) bytes are zero and at most 10 % of the others; else UTF-8 when the bytes are valid UTF-8;
    else what `chardetng` (Firefox's detector) concludes.
  - `decode`: the bytes in the encoding named (`guess` for `GUESS`), a byte order mark removed, any byte it cannot
    read as U+FFFD; a name `encoding_rs` does not know reads as UTF-8. Returns the name used.
  - `decode_diff` with `GUESS` guesses from the text of the changed and context lines only, not the headers; the
    diff's own lines are ASCII and read the same in any of them.
- **Uses**: `diff.encoding`.
- **Tested by**: `ctrlgit-core/src/encoding.rs::reads_bytes_in_the_chosen_encoding`,
  `…/encoding.rs::guesses_utf8_byte_order_marks_utf16_and_legacy_encodings`,
  `…/encoding.rs::guesses_a_diff_from_its_lines_not_its_headers`,
  `…/encoding.rs::every_listed_encoding_is_known_by_its_name`.

Acceptance:

- [ ] `decode(b"caf\xe9 \xe0 la cr\xe8me", "windows-1252")` is `("café à la crème", "windows-1252")`; as UTF-8 each
      such byte is U+FFFD.
- [ ] `guess("perché così")` is `UTF-8`; `guess(b"\xff\xfeh\0i\0")` is `UTF-16LE`; UTF-16 BE text without a mark is
      `UTF-16BE`.
- [ ] Cyrillic in Windows 1251 guesses `windows-1251`; Japanese in Shift JIS guesses `Shift_JIS`.
- [ ] `decode(b"\xef\xbb\xbfhi", "UTF-8")` is `hi`; `decode("già", "nonsense")` is `già`.
- [ ] A diff whose lines are Windows 1252 French guesses `windows-1252` and keeps `diff --git a/f.txt b/f.txt` as
      its first line.

### `diff.find` — Find in the file shown

The find bar of the diff, the file view, the editor and the merge tool: every match highlighted and marked in the
ruler, the caret moved from match to match.

- **Kind**: View
- **Function**: `crate::inspector::code_view::find_all(doc, key: &MatchKey, span, kind) -> MatchList` and the bar of
  `code_view.rs`; `CtrlGitApp::open_find_in_view() -> bool`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/shortcuts.rs` (`find_in_view_target`, `open_find_in_view`),
  `inspector/code_view.rs`, `inspector/editor_find.rs`, `toolbar.rs` (`find_button`), `app/actions.rs`.
- **Entry points**: `Ctrl+F` over a view; the bar's *Find (Ctrl+F)* button; *Edit: Find in the File Shown* in the
  palette. In the bar: *Match Case* (`Aa`), *Match Whole Word*, *Use Regular Expression* (`.*`), *Previous Match
  (Shift+Enter)*, *Next Match (Enter)*, *Find in Selection*, close (`Esc`).
- **Commands**: `PaletteCommand::FindInFile`
- **Offered when**: the merge tool, a file being edited, a diff (not its blame) or the file view (not its blame) is on
  screen, in that order.
- **Reads**: the text shown (the diff's lines, or the editor's text as it is written: a space never finds a tab, `\t`
  with *Use Regular Expression* does).
- **Thread**: window, once per key typed (about 9 ms a key on a 100,000-line diff); at most 19,999 matches
  (`MAX_MATCHES`) are listed.
- **After**: the bar opens filled with the selected text; the caret goes to the first match from the caret on; the
  text starts below the bar so no match is under it.
- **Refuses**: *No file is shown: open a diff, a file or a conflict first* (the palette); the count says *No results*
  (in red) for nothing found and *Invalid* for a regular expression that does not compile.
- **Uses**: `diff.overview-ruler`, `diff.select-text`, `conflict.resolve`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/palette.rs::e2e_the_palette_finds_in_the_file_shown_or_says_there_is_none`,
  `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_diff_view_selects_text_searches_it_and_stages_the_selected_lines`,
  `…/diffs.rs::e2e_a_match_on_the_first_line_of_a_diff_or_a_file_is_not_under_the_find_bar`,
  `…/diffs.rs::e2e_ctrl_f_finds_in_the_file_being_edited`,
  `…/diffs.rs::e2e_inspector_find_count_follows_an_edit_made_while_the_bar_is_open`,
  `…/diffs.rs::e2e_file_view_selects_and_searches_text`,
  `ctrlgit-ui/src/theme.rs::diff_find__the_code_is_readable_on_a_match_in_every_preset`.

Acceptance:

- [ ] With the caret on `beta 2` and three `alpha` in the diff, typing `alpha` shows *2 of 3*; `Enter` shows *3 of
      3*, then *1 of 3*.
- [ ] The first `Esc` closes the bar and keeps the selection; the second drops the selection; the diff stays open.
- [ ] *Edit: Find in the File Shown* with no diff or file says *No file is shown: open a diff, a file or a conflict
      first*; with a diff it opens the diff's bar, not the graph's search.
- [ ] More than 19,999 matches show the count as `19999+`.

### `diff.step-change` — Previous and next change

Steps from one block of changed lines to the next, wrapping around at the ends.

- **Kind**: View
- **Function**: `DiffSelectionState::step_change(forward)` (`crate::inspector::diff_view`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/shortcuts.rs` (`F7`, `Shift+F7`), `toolbar.rs` (`change_steps`),
  `app/graph_tab.rs`, `inspector/diff_view.rs`.
- **Entry points**: the diff bar's arrows *Previous Change (Shift+F7)* and *Next Change (F7)*; `Shift+F7` and `F7`.
- **Offered when**: a text diff is shown (not hex, blame, history or the file); dimmed otherwise.
- **Thread**: window.
- **After**: the change stepped to is in view; it is the one brought to the middle when the whole file or whitespace
  is switched.
- **Uses**: `diff.show`, `compare.show`, `conflict.resolve`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_collapse_unchanged_off_shows_the_whole_file`,
  `…/diffs.rs::e2e_diff_stays_where_it_is_scrolled_after_esc_and_staging`,
  `…/diffs.rs::e2e_the_diff_controls_stay_in_place_and_rest_while_the_file_is_shown`,
  `ctrlgit-ui/src/app/e2e_tests/compare.rs::e2e_previous_comes_before_next_in_the_diff_and_compare_headers`.

Acceptance:

- [ ] A diff opens with its first change active (`active_change` = 0).
- [ ] With two changes, *Next Change (F7)* goes to the second, again to the first; *Previous Change (Shift+F7)* from
      the first goes to the last.
- [ ] With the file shown instead of the diff, `F7` leaves the hidden diff alone and the arrows are dimmed.

### `diff.select-text` — Select and copy text

Selecting text in a diff or a file as in an editor, copying it, and the highlights of the other occurrences of the
selection.

- **Kind**: View
- **Function**: `CodeViewState::selected(doc) -> Option<String>`, `CodeViewState::handle_keys(ui, doc) ->
  Option<String>` (`crate::inspector::code_view`); the diff's menu `selection_menu` (`inspector/diff_view.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/code_view.rs`, `inspector/diff_view.rs`.
- **Entry points**: click (caret), drag, `Shift` + arrows, `Home`, `End`, double-click (a word), triple-click or a
  click on a line number (the line); `Ctrl+C`, `Ctrl+A`; the right-click menu: *Stage Selected Lines (N)*, *Discard
  Selected Lines (N)...* or *Unstage Selected Lines (N)* in a diff of local changes, *Show History of Selected Lines*,
  *Copy* (`Ctrl+C`), *Select All* (`Ctrl+A`), *Deselect (Esc)*.
- **Offered when**: a text diff or a file view is shown. Side by side, a selection on one side marks the rows beside
  it on the other.
- **Thread**: window; the selection is turned into lines once per change of the selection or the layout.
- **After**: `Esc` drops the selection; a second `Esc` closes the diff.
- **Uses**: `changes.stage-lines`, `changes.discard-lines`, `changes.unstage`, `history.line-history`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_diff_view_selects_text_searches_it_and_stages_the_selected_lines`,
  `…/diffs.rs::e2e_file_view_selects_and_searches_text`,
  `ctrlgit-ui/src/inspector/diff_view.rs::occurrences_of_the_chosen_word_are_highlighted`,
  `…/diff_view.rs::side_by_side_a_selection_on_one_side_takes_the_whole_rows`,
  `…/diff_view.rs::side_by_side_the_rows_selected_on_one_side_are_marked_on_the_other`.

Acceptance:

- [ ] A double click on `crème` in `café crème au lait` selects bytes 6 to 12 of the line.
- [ ] Dragging from `beta 2` to past the end of `alpha five` selects both added lines and the bar shows *Stage (2)*.
- [ ] `Ctrl`+click on two lines that are not next to each other selects both; a second `Ctrl`+click deselects one.
- [ ] The right-click menu of a selection shows *Copy*; in a diff of local changes it shows *Stage Selected Lines (1)*.

### `diff.step-file` — Previous and next file

Goes to the previous or next file of the list the diff was opened from, keeping the view (diff, file, preview).

- **Kind**: View
- **Function**: `CtrlGitApp::step_inspector_file(forward)` (`crates/ctrlgit-ui/src/app.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs`, `app/shortcuts.rs`, `toolbar.rs` (`file_steps`).
- **Entry points**: the chevrons *Previous File (Alt+Up)* and *Next File (Alt+Down)* beside the file's name; `Alt+↑`,
  `Alt+↓` (also while the file of a diff is being edited); `↑`/`↓` when the list has the keys.
- **Offered when**: a diff or file of the working changes, a commit, a stash or several commits is open.
- **Reads**: the next file's diff (`diff.read-file-diff`), or its version at the commit for the file view.
- **Thread**: window to choose the file; the diff is read in the background.
- **After**: the files go in the order the lists show them (natural order, folders first); for the working changes the
  Unstaged list then the Staged one; while a merge or rebase has conflicts, the conflicted files; the last file wraps
  to the first.
- **Uses**: `diff.show`, `diff.markdown-preview`, `conflict.resolve`.
- **Tested by**: `crates/ctrlgit-core/src/rows.rs::diff_step_file__a_copy_of_the_state_copies_no_commit`,
  `ctrlgit-ui/src/app/e2e_tests/markdown.rs::e2e_next_file_from_a_commits_preview_shows_the_commits_version`,
  `…/markdown.rs::e2e_next_file_to_a_file_the_commit_deletes_shows_the_version_deleted`,
  `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_the_edit_mode_starts_at_the_caret_of_the_view`,
  `ctrlgit-ui/src/app/e2e_tests/compare.rs::e2e_previous_comes_before_next_in_the_diff_and_compare_headers`.

Acceptance:

- [ ] With `a.txt` and `b.txt` unstaged and `c.txt` staged, `Alt+↓` from `b.txt` shows the staged diff of `c.txt`, and
      `Alt+↓` again the unstaged diff of `a.txt`.
- [ ] `Alt+↑` on the first file of a commit shows its last file.
- [ ] From a commit's Markdown preview, *Next File* shows the next file as that commit has it.

### `diff.file-view` — Show a file

A whole file in the centre instead of a diff: the working-tree file opened from **Files** or quick open, or the file
of a diff as a commit has it, with line numbers, syntax colours, the ruler, find and selection; an image shows as an
image.

- **Kind**: View
- **Function**: `CtrlGitApp::open_editor_file(path)` and `load_editor_file(path)`; `ctrlgit_core::ops::file_to_show(
  root, rev: Option<&str>, path, max_bytes: Option<u64>) -> AppResult<FileToShow>` (`Bytes` or `TooLarge(size)`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`open_editor_file`, `show_editor_file`), `app/file_reads.rs`
  (`load_editor_file`, `follow_files_changed_on_disk`), `app/diffs.rs` (`render_file_image`), `app/markdown_view.rs`
  (`open_file_at`), `inspector/reading.rs`, `inspector/code_view.rs`.
- **Entry points**: a file of the sidebar's **Files** tab, `Ctrl+P`; *Show the File as Committed* in a commit's diff
  bar (read-only: the pencil says *This is the file as committed: open it from the working tree to edit it*).
- **Offered when**: a repository is open.
- **Reads**: the working-tree file, only as a regular file inside the repository (a symbolic link is followed while it
  stays inside); a file missing from disk as `HEAD` has it; a commit's file in process, else `git show <rev>:<path>`.
- **Plan**: a file missing from the working tree: `git show HEAD:<path>`.
- **Thread**: background: the file is read and decoded on a thread, the working tree's, `HEAD`'s and a commit's; the
  view is ready at once, and after 150 ms with nothing to show says *Reading the file…* with a spinner in its middle. A
  commit's file reached by a link or *Previous / Next File* takes the place of the one on screen once it is read.
  After a refresh, one probe of the file's time and size, on a thread; read again only when it changed and nothing is
  being edited, the text on screen staying until the new one is here. The lines are measured on the window's thread,
  once per text.
- **Refuses**: a file linked out of the repository, to a device or to a network share is not read, and the view says
  why. A file over 50 MB (`ops::DIFF_SIZE_LIMIT`) is not read: *This file is too large to show (N MB).* with **Show
  Anyway**, which reads it and keeps reading that file whatever its size until CtrlGit closes, as in its diff and its
  blame.
- **Settings**: `ctrlgit.diff.wordWrap`, `ctrlgit.editor.fontSize`, `ctrlgit.editor.tabSize`.
- **Uses**: `app.quick-open`, `diff.encoding`, `diff.find`, `diff.select-text`, `diff.overview-ruler`,
  `diff.markdown-preview`, `diff.edit-file`, `diff.image-diff`, `history.blame`, `history.file-history`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/file_views.rs::diff_file_view__e2e_a_file_is_read_off_the_window_thread`,
  `…/file_views.rs::diff_file_view__e2e_a_file_too_large_is_read_only_when_asked`,
  `…/file_views.rs::diff_file_view__e2e_a_file_closed_frees_its_text`,
  `…/file_views.rs::diff_file_view__e2e_a_save_from_a_diff_leaves_the_file_view_s_read_alone`,
  `…/file_views.rs::diff_file_view__e2e_a_large_file_left_while_it_is_read_comes_when_shown_again`,
  `…/file_views.rs::diff_file_view__e2e_a_save_from_a_diff_drops_the_pictures_kept`,
  `ctrlgit-core/tests/file_to_show.rs::diff_file_view__a_file_over_the_limit_says_its_size_unread`,
  `ctrlgit-core/tests/file_to_show.rs::diff_file_view__a_revision_that_is_an_option_is_refused`,
  `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_file_view_selects_and_searches_text`,
  `…/diffs.rs::e2e_file_view_reads_a_file_in_the_guessed_encoding`,
  `…/diffs.rs::e2e_a_diffs_file_view_refuses_a_file_linked_to_a_device`,
  `…/diffs.rs::e2e_files_linked_out_of_the_repository_are_not_shown_by_a_diff_or_the_file_view`,
  `ctrlgit-ui/src/app/e2e_tests/markdown.rs::e2e_the_file_view_follows_the_file_changed_on_disk_after_a_refresh`.

Acceptance:

- [ ] A file of **Files** opens with its text; a symbolic link to `/dev/zero` or to a file outside the repository is
      not read and the view says why.
- [ ] Opening a file, also one missing from the disk, starts no git process and reads nothing on the window's thread.
- [ ] A file of 50 MB + 1 byte says *This file is too large to show (50.00 MB).* and is not read; **Show Anyway** shows
      it, and again when it is opened again.
- [ ] A file changed by another program shows its new text after the next refresh, when it is not being edited.
- [ ] *Show the File as Committed* says *Reading the file…* until the worker answers, and the pencil is disabled with *This is the
      file as committed: open it from the working tree to edit it*.

### `diff.markdown-preview` — Markdown preview

A Markdown file (`.md`, `.markdown`) read as a page: headings, lists, tables, alerts, code blocks in colour, the
repository's images at the same revision, links and Mermaid diagrams, set as GitHub sets Markdown. An image
file over 20 MB is not read, nor one whose pixels need more than 256 MB (`markdown::images::MAX_IMAGE_BYTES`,
`MAX_DECODE_BYTES`).

- **Kind**: View
- **Function**: `CtrlGitApp::toggle_markdown_preview()`, `open_markdown_preview(path, rev)`,
  `preview_file_change(file, working_tree, staged)`; drawing `crate::markdown::render::show`, parsing
  `crate::markdown::parse::parse` on a worker.
- **Implemented in**: `crates/ctrlgit-ui/src/app/markdown_view.rs`, `crates/ctrlgit-ui/src/markdown/`
  (`parse.rs`, `render.rs`, `html.rs`, `images.rs`), `toolbar.rs` (`markdown_toggle`), `app/top_bar.rs`.
- **Entry points**: the eye beside the close button of a Markdown file's bar and of its diff's bar (*Markdown Preview
  (Ctrl+Shift+V)*); `Ctrl+Shift+V`; *View → Markdown Preview* (ticked while shown); *View: Toggle Markdown Preview*;
  *Open Markdown Preview* in the right-click menu of a Markdown file in **Files**, the working changes, a commit's or a
  stash's files.
- **Commands**: `PaletteCommand::ToggleMarkdownPreview`
- **Offered when**: the file view shows a Markdown file, or the diff shown is of one; its keys wait while a dialog, the palette or a menu is open.
- **Reads**: the file at the revision of the diff (the working tree's, a commit's, the version deleted for a file
  deleted in the working tree), and its images at the same revision; nothing remote.
- **Thread**: the text is parsed on a worker (*Reading the Markdown…*), images and diagrams are read and drawn on
  workers; only what is on screen is laid out. The working-tree file itself is read as `diff.file-view` reads it.
- **After**: turning it off over a diff's preview, `Esc` or `Alt+←` goes back to that diff as it is now; the next
  Markdown file opens as the last one was shown (for the session).
- **Refuses**: the palette's *Open a Markdown file (.md) first*; *<path> is not a Markdown file*; a file over 32 MB
  (`MAX_PREVIEW_BYTES`) shows *This file is too large to preview (N MB): turn the preview off (the eye) for its
  source*.
- **Settings**: `ctrlgit.markdown.mermaidDiagrams` (the default of `diff.mermaid-diagrams`).
- **Uses**: `diff.file-view`, `diff.markdown-link`, `diff.mermaid-diagrams`, `diff.syntax-highlighting`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/markdown.rs::e2e_markdown_preview_from_the_palette_and_a_commits_file_menu`,
  `…/markdown.rs::e2e_the_eye_turns_the_preview_on_and_off_in_the_same_place`,
  `…/markdown.rs::e2e_markdown_preview_shows_repository_images_and_never_fetches_remote_ones`,
  `…/markdown.rs::e2e_the_view_menu_ticks_the_markdown_preview_and_its_row_stays_marked`,
  `…/markdown.rs::e2e_the_eye_of_a_deleted_markdown_files_diff_shows_the_version_deleted`,
  `…/markdown.rs::e2e_the_preview_scrolls_with_page_keys_arrows_home_and_end`,
  `ctrlgit-ui/src/markdown/render.rs::diff_markdown_preview__running_text_takes_the_whole_column`.

Acceptance:

- [ ] With `a.txt` shown, *View: Toggle Markdown Preview* is unavailable with *Open a Markdown file (.md) first*;
      with `README.md` open it is available, *Off*, and running it twice turns the preview on then off.
- [ ] The eye over the diff of a `.md` file in a commit shows the file as that commit has it; the eye again shows
      the diff.
- [ ] An image `![logo](assets/logo.png)` is read at the document's revision; an `https://` image shows its alt text
      and nothing is fetched.
- [ ] The eye of a file deleted in the working tree shows the version deleted.
- [ ] In a window 2400 points wide, a long paragraph wraps at the column's width, 54 to 58 times the body text's
      size (GitHub's 890 px at 16 px), and sits in its center, as code blocks and tables do.

### `diff.markdown-link` — Follow a link of the Markdown preview

Where a link of the preview leads, decided before anything opens: a heading of the page, a file of the repository at
the same revision, or a web or mail address in the browser.

- **Kind**: View
- **Function**: `crate::markdown::links::classify(url, doc_path) -> LinkTarget`; `CtrlGitApp::preview_go_back() ->
  bool`.
- **Implemented in**: `crates/ctrlgit-ui/src/markdown/links.rs`, `app/markdown_view.rs`.
- **Entry points**: a click on a link (its tooltip says where it goes); `Alt+←` or the mouse's back button to go back.
- **Offered when**: the Markdown preview is shown.
- **Reads**: a working-tree target is probed once on the click (a regular file inside the repository); a commit's
  target is read on a worker.
- **Thread**: window for the decision and the probe; the file is read as `diff.file-view` reads it.
- **After**: `#usage` scrolls to the heading; `docs/GUIDE.md`, `../README.md#installation` or `/src/main.rs` (`/` is
  the repository's root) open at the same revision, a Markdown file in its preview, another as text; `Alt+←` goes back
  along the links, then to the diff the preview came from.
- **Refuses**: `<scheme>: links are not opened: only http, https and mailto links open, in the browser`; *Links to
  another host without a scheme (//host/…) are not opened*; *<url> points outside the repository*; *<path> is a
  folder: only files open here*; *<path> does not exist in the working tree*; *The link leads to the repository's root
  folder: only files open here*; *The link has no address*.
- **Uses**: `diff.markdown-preview`, `diff.file-view`.
- **Tested by**: `ctrlgit-ui/src/markdown/links.rs::relative_links_resolve_against_the_documents_folder`,
  `…/links.rs::only_web_and_mail_addresses_go_to_the_browser`,
  `…/links.rs::a_drive_or_a_stream_is_never_a_file_of_the_repository`,
  `ctrlgit-ui/src/app/e2e_tests/markdown.rs::e2e_markdown_preview_switches_and_follows_links_at_the_same_revision`,
  `…/markdown.rs::e2e_alt_left_goes_back_to_the_diff_after_the_links_followed`,
  `…/markdown.rs::e2e_a_link_to_a_markdown_file_symlinked_out_of_the_repository_is_not_opened`.

Acceptance:

- [ ] A link `docs/GUIDE.md` in a commit's `README.md` opens `docs/GUIDE.md` as that commit has it, in its preview.
- [ ] `file:///etc/passwd`, `javascript:x` and `C:\Windows\system32\calc.exe` open nothing and the status message
      says only http, https and mailto links open.
- [ ] `../../x.md` from the repository's root says it points outside the repository.
- [ ] `Alt+←` after two links followed goes back one link at a time, then to the diff.

### `diff.mermaid-diagrams` — Mermaid diagrams in the Markdown preview

A ```` ```mermaid ```` block drawn as a diagram in the theme's colours and the interface's font by `merman`, a Rust
port of Mermaid (no browser, Node or `mmdc`), or shown as code.

- **Kind**: View
- **Function**: `CtrlGitApp::toggle_mermaid_diagrams()`; drawing `crate::markdown::mermaid` (`request`, `svg_of`).
- **Implemented in**: `crates/ctrlgit-ui/src/markdown/mermaid.rs`, `app/markdown_view.rs`, `toolbar.rs`
  (`diagrams_toggle`), `inspector/blame_view.rs` (the preview's bar).
- **Entry points**: the diagrams button of the preview's bar (*Show Mermaid Diagrams as Code* / *Draw Mermaid
  Diagrams*); *View: Toggle Mermaid Diagrams in the Markdown Preview*; *Copy* over a diagram copies its source.
- **Commands**: `PaletteCommand::ToggleMermaidDiagrams`
- **Offered when**: a repository is open (the palette shows *On* / *Off*).
- **Reads**: the source as Mermaid 12 does. A diagram that asks for the `elk` layout (`layout: elk`, `flowchart-elk`)
  or `tidy-tree` is laid out as the others are, and one with `look: handDrawn` is drawn in that style.
- **Thread**: drawn on workers, at most 2 at a time, each laid out within 4 seconds (`TIME_LIMIT`); up to 32 diagrams
  (128 MB) kept.
- **After**: the status message says *Mermaid diagrams drawn in the Markdown preview* or *Mermaid diagrams shown as
  code in the Markdown preview*; the switch holds for the session, the setting stays the default.
- **Refuses**: while a diagram is drawn, and when it cannot be (a syntax error, a kind not supported, a source over
  64 KB, too large, too slow), the block shows its code with the reason under it (*The diagram is too large to
  draw*).
- **Settings**: `ctrlgit.markdown.mermaidDiagrams` (on by default).
- **Uses**: `diff.markdown-preview`.
- **Differs**: turning the laid out diagram into pixels has no time limit (35 s for a `gitGraph` of 64 KB); a kind not
  supported, a flowchart of more than 500 edges and a formula (`$$…$$`) are refused with the library's words (*enable
  the `diagram-c4` … Cargo feature*, *Flowchart edge limit exceeded: …*); Chinese, Japanese, Korean, Arabic
  and emoji labels are empty boxes, as the interface's font has none of them.
- **Tested by**: `ctrlgit-ui/src/markdown/mermaid.rs::common_diagrams_are_drawn_and_a_broken_one_says_why`,
  `…/mermaid.rs::diff_mermaid_diagrams__a_layout_not_built_in_and_a_hand_drawn_look_are_drawn`,
  `…/mermaid.rs::labels_are_measured_with_the_interface_font`,
  `ctrlgit-ui/src/app/e2e_tests/markdown.rs::e2e_markdown_preview_shows_repository_images_and_never_fetches_remote_ones`,
  `…/markdown.rs::e2e_the_copy_button_of_a_code_block_and_a_diagram_holds_its_label`.

Acceptance:

- [ ] A README with a `flowchart TD` block shows a drawn diagram, not the text `flowchart TD`.
- [ ] *Show Mermaid Diagrams as Code* shows `flowchart TD` as code and leaves `ctrlgit.markdown.mermaidDiagrams` true.
- [ ] Turning the setting off then on draws diagrams again.
- [ ] A block with a syntax error shows its code and the reason.
- [ ] A flowchart with `layout: elk` in its front matter is drawn, and so is one with `look: handDrawn`.

### `diff.image-diff` — Image diff

The two versions of a changed image compared: side by side, with a swipe divider, or overlaid; fitted or at their own
size. An image past
64 megapixels or 64 MB is not previewed (`PREVIEW_MAX_PIXELS`, `PREVIEW_MAX_BYTES`).

- **Kind**: View
- **Function**: `crate::inspector::image_diff::ImageDiffState::load(ctx, key, is_svg, read)` and `render(ui, path)`;
  `ctrlgit_core::repo::read_diff_images_raw_bytes(root, source, file) -> (Option<Vec<u8>>, Option<Vec<u8>>)`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/image_diff.rs`, `app/diffs.rs` (`render_image_diff`,
  `render_file_image`).
- **Entry points**: a changed file whose extension is `png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`, `bmp`, `ico`, `tif`
  or `tiff`; the modes **2-Up**, **Swipe**, **Onion Skin** (opacity slider); **Fit** / **1:1**; a drag with the left
  or middle button moves an image larger than the view.
- **Offered when**: the diff of an image is shown (the bar says *Image Diff*); an image of **Files** shows alone.
- **Reads**: both versions, in process or by `git show <rev>:<path>` (`git show :<path>` for the index), a file in Git
  LFS from its cache (`diff.lfs-from-cache`).
- **Plan**: only when the in-process reader cannot: `git show <rev>:<path>`.
- **Thread**: background: read and decoded on a worker, a panic there caught and said on both sides; a newer file
  wins. PNG, JPEG, GIF, WebP, BMP, ICO and TIFF are decoded by the `image` crate on every system (decision D-A of the
  0.34 plan), SVG by resvg.
- **After**: each side shows its dimensions and byte size; **Fit** or another file puts the images back in the centre.
- **Uses**: `diff.lfs-from-cache`, `diff.show`, `history.file-history`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_visual_image_diffing_modes_and_interactions`,
  `…/diffs.rs::e2e_an_image_larger_than_the_view_moves_with_a_drag_at_one_to_one`,
  `…/diffs.rs::e2e_an_image_opened_as_a_file_shows_as_one_and_its_history_as_image_diffs`,
  `ctrlgit-ui/src/inspector/image_diff.rs::images_are_read_and_decoded_on_a_thread_and_a_newer_file_wins`,
  `…/image_diff.rs::overlaid_images_of_different_sizes_move_as_one`,
  `…/image_diff.rs::the_left_and_middle_buttons_move_an_image_and_the_right_does_not`,
  `…/image_diff.rs::diff_image_diff__a_bmp_an_ico_and_a_tiff_are_decoded`,
  `…/image_diff.rs::diff_image_diff__a_panic_decoding_ends_the_loading_and_says_so`.

Acceptance:

- [ ] A changed PNG opens in **2-Up** with both sides' dimensions and sizes; **Swipe** and **Onion Skin** switch the
      mode.
- [ ] At **1:1** an image larger than the view moves with a left or middle drag, not a right one; **Fit** centres it.
- [ ] In Swipe and Onion Skin, images of different sizes move as one.
- [ ] Nothing moves while the images load.
- [ ] A BMP, an ICO and a TIFF of 2×1 pixels show their two pixels, on Linux, Windows and macOS.
- [ ] A decoder that panics ends the loading with *CtrlGit hit an internal error* on both sides.

### `diff.hex-diff` — Hex diff

A binary file compared as 16-byte rows of hexadecimal and ASCII, with the bytes modified, added and removed marked;
**Hex** switches any non-image file to it, and back.

- **Kind**: View
- **Function**: `crate::inspector::hex_diff::HexDiffState::load(ctx, key, read)` and `render(ui, path, is_split)`;
  `CtrlGitApp::is_hex_diff_active(diff, path) -> bool`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/hex_diff.rs`, `app/diffs.rs` (`render_hex_diff`,
  `is_hex_diff_active`, `diff_text_is_binary`), `toolbar.rs` (`hex_toggle`), `app/actions.rs`.
- **Entry points**: opens by itself for a binary file; the diff bar's *Switch to Hex Diff* / *Switch to Text Diff*;
  *View: Toggle Hex Diff Viewer (Binary / Hex)* in the palette.
- **Commands**: `PaletteCommand::ToggleHexDiff`
- **Offered when**: the diff of a file that is not an image is shown. A file opens in hex when git says it is binary
  (a line `Binary files … differ` or `GIT binary patch` of git's own), when its extension is one of binary data
  (`bin`, `dat`, `db`, `sqlite`, `wasm`, `exe`, `zip`, `pdf`, `mp4`, `woff2`, `parquet`, … `is_binary_path`), or when
  its diff only changes a Git LFS pointer.
- **Reads**: both versions as bytes (as `diff.image-diff`), LFS files from the cache; whether the text is binary is
  decided once per diff text.
- **Thread**: background: both versions read and compared on a worker.
- **After**: the bar shows the sizes (*old → new (+delta)*), *~N Modified B*, *+N Added B*, *-N Removed B*, or *Binary
  files identical (0 differences)*, and *Showing the first 4.00 MB* when truncated; the mode buttons pick side by side
  or unified rows. The choice of **Hex** is for that file only and holds when the file is shown again.
- **Refuses**: the palette's *Open a file's diff first*, and *An image has no hex view* over an image's.
- **Uses**: `diff.hex-compare`, `diff.lfs-from-cache`, `diff.show`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_hex_and_binary_diff_viewer`,
  `…/diffs.rs::e2e_a_text_file_opens_as_text_and_hex_stays_with_the_file_it_was_chosen_for`,
  `…/diffs.rs::diff_hex_diff__e2e_over_an_image_the_palette_says_there_is_no_hex_view`,
  `ctrlgit-ui/src/inspector/hex_diff.rs::both_versions_are_read_and_compared_on_a_thread`,
  `ctrlgit-core/src/hex_diff.rs::test_is_binary_helpers`,
  `…/hex_diff.rs::a_diff_of_lfs_pointers_is_told_apart`.

Acceptance:

- [ ] A committed `test.bin` changed in one byte opens in the hex view with *~1 Modified B*.
- [ ] A text file whose own words say "names only differ" opens as text with *Switch to Hex Diff*; after it, that file
      is hex, the next file is text, and the first is hex again when shown again.
- [ ] A diff that only changes an LFS pointer (`oid sha256:…`, `size …`) opens in the hex view.
- [ ] *View: Toggle Hex Diff Viewer (Binary / Hex)* with no diff says *Open a file's diff first*, and over an image's
      *An image has no hex view*; choosing it there changes nothing.

### `diff.hex-compare` — Compare two binaries byte by byte

The rows of the hex view: 16-byte rows of both versions with each byte's change, and the counts.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::hex_diff::compute_hex_diff(old: Option<&[u8]>, new: Option<&[u8]>) -> HexDiffResult`.
- **Implemented in**: `crates/ctrlgit-core/src/hex_diff.rs`.
- **Rules of the result**:
  - Each side is compared on its first `HEX_DIFF_MAX_BYTES` (4 MB, `4 * 1024 * 1024`) only, `truncated` then set;
    `old_len` and `new_len` are the real sizes.
  - No old side: every byte added; no new side: every byte removed.
  - Same length: row by row of 16 bytes, byte by byte (`Modified` where they differ); a unified row with a change is a
    removed row then an added row, one without is one unchanged row.
  - Different lengths: the 16-byte blocks of both sides are diffed (Myers); blocks paired inside a hunk are compared
    byte by byte, the extra bytes of the longer block `Added` or `Removed`; unpaired blocks are added or removed whole.
  - Offsets are formatted `00000010:`, bytes as two lowercase hex digits, ASCII as the character or `·`.
- **Uses**: `diff.hex-diff`.
- **Tested by**: `ctrlgit-core/src/hex_diff.rs::test_same_length_hex_diff`,
  `…/hex_diff.rs::test_added_and_deleted_hex_diff`, `…/hex_diff.rs::test_different_length_hex_diff`,
  `…/hex_diff.rs::a_huge_binary_is_compared_on_its_first_bytes_only`, `…/hex_diff.rs::test_format_ascii`.

Acceptance:

- [ ] `Hello World!\x00\x01\x02\x03` → `Hello World?\x00\x09\x02\x03` gives 2 modified bytes, 1 side-by-side row and 2
      unified rows.
- [ ] `compute_hex_diff(None, Some(data))` counts `data.len()` added bytes and no removed or modified one.
- [ ] Two sides of 4 MB + 1000 bytes differing at byte 10 give `truncated`, the real lengths, 262,144 rows and 1
      modified byte.
- [ ] `format_ascii_char(0)` and `format_ascii_char(255)` are `·`; `b'A'` is `A`.

### `diff.lfs-from-cache` — Read a Git LFS file from the local cache

The content of a file stored in Git LFS, for the image and hex diffs and the image of the file view, read from the
repository's LFS cache instead of the pointer git stores; nothing is downloaded.

- **Kind**: Read
- **Function**: `ctrlgit_core::repo::read_diff_images_raw_bytes(root, source, file)` and
  `read_file_image_raw_bytes(root, path) -> Option<Vec<u8>>`, through `with_lfs_content` and
  `lfs_pointer_oid(bytes) -> Option<&str>`.
- **Implemented in**: `crates/ctrlgit-core/src/repo.rs`.
- **Reads**: a version of at most 1,024 bytes starting `version https://git-lfs.github.com/spec/` with a 64-digit
  `oid sha256:` line is a pointer; its object is `<git common dir>/lfs/objects/<oid[0..2]>/<oid[2..4]>/<oid>`.
- **Plan**: `git rev-parse --git-common-dir` for each pointer read.
- **Thread**: background (the image and hex workers).
- **Refuses**: an object not in the cache leaves the pointer's bytes as they are; anything that is not a pointer is
  returned unchanged.
- **Uses**: `diff.image-diff`, `diff.hex-diff`, `lfs.prune`.
- **Tested by**: `ctrlgit-core/tests/lfs_ops.rs::the_file_view_reads_an_image_in_lfs_from_its_cache`,
  `…/lfs_ops.rs::an_lfs_pointer_is_recognised`, `…/lfs_ops.rs::prune_keeps_the_objects_of_the_retention_period`.

Acceptance:

- [ ] A commit changing an LFS file from `version 1\n` to `version 2\n` reads `version 1\n` and `version 2\n`, not
      the pointers.
- [ ] A pointer whose object is not in `.git/lfs/objects` reads as the pointer; once the object is there, as its
      content, also when the file is deleted from disk (the committed pointer).
- [ ] `oid sha256:short` is not a pointer.

### `diff.edit-file` — Edit a file in CtrlGit

The working-tree copy of a file edited in place, as in a code editor, and saved with `Ctrl+S` with the file's own line
endings and byte order mark.

- **Kind**: Operation
- **Function**: `crate::inspector::code_editor::CodeEditor::open(root, path) -> Result<CodeEditor, String>`,
  `CodeEditor::save(&mut self, root) -> Result<(), String>`; `CtrlGitApp::open_file_in_editor(path)`,
  `save_editor_file(path)`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/code_editor.rs`, `inspector/word_completion.rs`,
  `inspector/editor_find.rs`, `app/diffs.rs` (`render_editor_file_body`, `save_editor_file`,
  `write_editor_file_in`), `app/graph_tab.rs` (the pencil), `app.rs` (`open_file_in_editor`), `app/dialog_runs.rs`.
- **Entry points**: the diff bar's pencil *Edit File (Ctrl+S saves)* for a working-tree change; *Edit in CtrlGit* in
  the menu of a file (working changes, a commit's files, **Files**, conflicts, Compare); *File: Edit File Shown in
  CtrlGit*; in the editor `Ctrl+S` or **Save (Ctrl+S)** beside *Editing ●*. Back on a file being edited (a click on
  it, `Alt+Down` / `Alt+Up`), the editor takes the keyboard as the pencil gives it (`CodeEditor::take_keyboard`):
  `Ctrl+S` saves it, also when a click in a list took the keyboard (`app/shortcuts.rs`), and `Space` never stages a
  file while its editor is on screen. An image clicked after the pencil of another file shows as an image, with the
  pencil off.
- **Commands**: `PaletteCommand::EditFileShown`
- **Offered when**: a file of the working tree is shown (its own view, or the diff of a change still on disk); not for
  a hex diff, a submodule or a repository of its own.
- **Asks**: when the file changed on disk since it was read, Save opens *File Changed on Disk*: *'<path>' was changed
  by another program since you opened it. …* with **Overwrite**, **Reload from Disk** and **Keep editing** (the
  default, also `Esc`).
- **Reads**: the file, at most 1 MB (`MAX_EDITABLE_BYTES`), only as a regular file inside the repository; before a
  save, the file again to compare it with what was read.
- **Plan**: no git command; the file is written through the handle it was opened with (a link put in its place since
  is never followed), whole or as it was (rule R9.9, `whole_files::overwrite`): a copy of the new text first, in the Git
  directory (`ctrlgit-saving/`, read by its user alone), which finds a full disk before the file is touched; then the file,
  never emptied, its old bytes back when that fails. Its permissions, its other names and the link to it stay.
- **Thread**: window; open and save read or write at most 1 MB once per click.
- **Danger**: None. A save over a change another program made asks first (*File Changed on Disk*); leaving the
  repository or quitting with edits not saved asks first.
- **Undo**: `Ctrl+Z` / `Ctrl+Y` undo the typing of this opening of the file; a save is not an entry of `undo.undo`.
- **After**: *Saved '<path>'*; the file view is read again, the repository refreshed and the diff read again.
- **Refuses**: the palette's *Open a file of the working tree first*; *'<path>' is too large to edit here (N KB).*;
  *'<path>' is not UTF-8 text: edit it in another editor.*; *'<path>' is a binary file.*; *Could not save '<path>':
  <error>. The file is as it was.* (or *… The file is not whole any more: your text is in '<copy>'*, when not even its old
  bytes go back); the copy a CtrlGit killed as it saved left is named when the repository opens; *'<path>' is a symbolic link to a file that is not there: not saved.*; a link leading out of the repository
  *…: not saved.*
- **Settings**: `ctrlgit.diff.wordWrap`, `ctrlgit.editor.fontSize`, `ctrlgit.editor.tabSize`. Not
  `ctrlgit.editor.lineEnding`: a file keeps its own line endings, as other editors keep an existing file's and apply
  theirs to new files only; that setting is the merge tool's Output's (`conflict.save`), and its Settings text says so
  (decision of 18/12/2026, 0.34 plan, phase 5).
- **Uses**: `diff.file-view`, `diff.find`, `diff.syntax-highlighting`, `diff.overview-ruler`, `diff.step-file`,
  `repo.refresh`.
- **Tested by**: `crates/ctrlgit-core/tests/whole_files.rs::editor_save__on_a_full_disk_keeps_the_file`,
  `whole_files.rs::editor_save__keeps_mode_and_links`,
  `whole_files.rs::editor_save__writes_a_file_another_program_reads` (Windows),
  `ctrlgit-ui/src/app/e2e_tests/file_views.rs::diff_edit_file__e2e_a_save_with_no_room_keeps_the_file_and_the_text`,
  `file_views.rs::diff_edit_file__e2e_the_copy_of_a_save_cut_by_a_crash_is_said_on_opening`,
  `ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_the_file_of_a_diff_is_edited_completed_and_saved`,
  `ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_save_asks_before_writing_over_a_change_made_outside`,
  `…/changes.rs::e2e_file_menus_name_the_built_in_and_the_external_editor`,
  `ctrlgit-ui/src/inspector/code_editor.rs::a_save_keeps_mixed_line_endings_and_the_byte_order_mark`,
  `…/code_editor.rs::a_file_too_large_to_edit_is_not_read`,
  `…/code_editor.rs::save_writes_through_the_file_it_opened`,
  `ctrlgit-ui/src/app/e2e_tests/diffs.rs::diff_edit_file__a_save_keeps_the_file_s_line_endings_whatever_the_setting`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::diff_edit_file__e2e_a_file_come_back_to_takes_the_keyboard_and_ctrl_s_saves`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::diff_edit_file__e2e_typing_on_a_file_come_back_to_never_stages_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::diff_edit_file__e2e_an_image_clicked_after_the_pencil_shows_as_one`.

Acceptance:

- [ ] A file whose lines end some with `\r\n` and some with `\n`, with a byte order mark, saved after editing one line,
      keeps every other line's ending and the mark.
- [ ] A file of more than 1 MB says *'<path>' is too large to edit here (N KB).* and reads nothing more.
- [ ] Another program writing the file after it was opened makes `Ctrl+S` open *File Changed on Disk*; **Keep
      editing** writes nothing, **Reload from Disk** drops the edits and says *Read '<path>' again from disk*.
- [ ] *File: Edit File Shown in CtrlGit* with a commit's file shown says *Open a file of the working tree first*.
- [ ] With *Line Endings of Saved Files* on CRLF, an LF file saved stays LF; on LF, a CRLF file stays CRLF.
- [ ] A file edited, another file shown, then the first clicked again (or reached with `Alt+Down` / `Alt+Up`):
      `Ctrl+S` saves the edits, also after a click outside the text; `Space` typed there goes into the text, and
      with the keyboard out of the text it stages nothing either.
- [ ] An image clicked after the pencil of a text file shows as an image with the pencil off, not *This file is not
      UTF-8 text.*

### `diff.save-version-as` — Save the version shown as a file

Writes a file as a commit has it to a place the user picks, through the same filters as a checkout; nothing in the
repository changes.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::save_file_at_revision(root, rev, path, destination: &Path) -> AppResult<()>`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/restore_file.rs` (`save_file_version_as`, `poll_save_version_pick`,
  `save_file_version_to`, `shown_file_version`), `crates/ctrlgit-core/src/ops/restore.rs`, `app/actions.rs`.
- **Entry points**: *Save This Version As…* in the menu of a commit's file and of a commit of a file's History; *File:
  Save Version Shown As…* in the palette.
- **Commands**: `PaletteCommand::SaveShownVersionAs`
- **Offered when**: a file of a commit (not a stash's, nor one the commit deleted) or the commit selected in a file's
  History is shown.
- **Asks**: the system's save dialog *Save This Version As*, in the file's folder, named with the commit
  (`notes.1a2b3c4.txt`; `Makefile.1a2b3c4`; a branch name with `/` as `-`).
- **Plan**: `git ls-tree -z <rev> -- <path>`, then `git cat-file --filters <rev>:<path>` written to the place chosen.
- **Thread**: background (the local job queue: *Saving '<path>' as <rev> has it*).
- **Danger**: None for the repository; writing over an existing file is asked by the system's dialog.
- **Undo**: nothing in the repository to undo; a file written over outside it is not given back.
- **After**: *Saved '<path>' as <rev> has it to <destination>*.
- **Refuses**: the palette's *Open a file of a commit, or a commit of a file's history, first*; *'<rev>' has no file
  '<path>'.*; *'<path>' is not a file in '<rev>'.*; *Could not save '<path>': <error>*; a file of Git LFS whose content Git
  LFS does not give, tracked by it now or in that version (Git 2.40 or newer): *Nothing was saved: Git gave the Git LFS pointer of '<path>', not its content. Git LFS is not
  installed for this repository, or is set not to download files (--skip-smudge).*; a place chosen after another
  repository was shown: *'<path>' was not saved: it was asked in <repository>, which is no longer shown*.
- **Uses**: `changes.restore-file`, `history.file-history`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/restore.rs::e2e_the_palette_saves_and_restores_the_version_shown`,
  `ctrlgit-core/tests/patch_files.rs::changes_save_version_as__a_pointer_is_never_saved_for_its_file`,
  `ctrlgit-core/tests/restore_file.rs::a_saved_version_goes_through_the_filters_and_changes_nothing_here`,
  `…/restore_file.rs::a_saved_version_of_a_path_with_spaces_and_accents`,
  `ctrlgit-ui/src/app/restore_file.rs::a_saved_version_is_offered_under_a_name_that_says_the_revision`.

Acceptance:

- [ ] With nothing shown, *File: Save Version Shown As…* is unavailable; with `a.txt` of commit `base` shown it opens
      the save dialog.
- [ ] Saving `a.txt` of `base` writes `one\n` to the place chosen and `git status` shows nothing staged.
- [ ] `src/notes.txt` at `1a2b3c4d…` is offered as `notes.1a2b3c4.txt`; `a.tar.gz` at `feature/x` as
      `a.tar.feature-x.gz`.
- [ ] An LFS file is saved with its content, not its pointer.

### `diff.open-in-diff-tool` — Open a file in the external diff tool

Compares one file's two versions in the diff tool of Settings or git's, through `git difftool`, as on the command line.

- **Kind**: Operation
- **Function**: `ctrlgit_core::difftool::run_diff_tool(root, configured, range: &DiffToolRange, paths, folders: false)
  -> AppResult<String>` (with `resolve_diff_tool(root, configured) -> Result<DiffTool, String>` and
  `diff_tool_arguments`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/external_tools.rs` (`inspector_file_in_diff_tool`,
  `compare_in_diff_tool`, `open_in_diff_tool`, `finish_diff_tool`), `external_editor.rs` (`diff_tool_entry`,
  `diff_tool_state`), `crates/ctrlgit-core/src/difftool.rs`.
- **Entry points**: *Open in Diff Tool* in the right-click menu of a changed file, of a commit's, a stash's or several
  commits' files, of Compare's files and diff headers; *Git: Open File in Diff Tool* for the diff shown.
- **Commands**: `PaletteCommand::OpenFileInDiffTool`
- **Offered when**: the diff of a changed file or of a commit's file is shown, and a diff tool is found. An untracked
  file is not offered (*An untracked file has no other version to compare: stage it first*).
- **Reads**: which tool would run (on a thread, kept): Settings' command if set; else git's `diff.guitool`, else
  `merge.guitool`, else `diff.tool`, else `merge.tool`, with `difftool.<name>.cmd` / `.path`; else the first preset
  installed (VS Code, VSCodium, Meld, KDiff3, Beyond Compare, WinMerge, P4Merge, Sublime Merge, IntelliJ IDEA).
- **Plan**: with a tool of Settings, `git -c difftool.ctrlgit.cmd=<command with "$LOCAL" "$REMOTE" quoted> difftool
  --tool=ctrlgit --no-prompt <range> -- :(literal)<path> [:(literal)<old path>]`; with git's tool, `git difftool
  [--gui] --no-prompt <range> -- :(literal)<path>`; `<range>` is nothing (unstaged), `--cached` (staged),
  `<first parent | 4b825dc642cb6eb9a060e54bf8d69288fbee4904> <commit>`, `<from> <to>`, or `[-R] <rev>` against the
  working tree in Compare.
- **Thread**: background (*ctrlgit-diff-tool*); git waits until the tool is closed and the window goes on; it cannot be
  cancelled from CtrlGit. The tool gets none of CtrlGit's passwords (no askpass, session credentials or kept SSH
  passphrase).
- **Danger**: None: nothing in the repository is written.
- **Undo**: nothing to undo.
- **After**: *Opening '<path>' in <tool>…*; a failure says *Diff tool failed in '<repository>': <error>*.
- **Refuses**: the palette's *Open the diff of a changed file or of a commit's file first* and *No diff tool found:
  choose one in Settings → External Tools*; the entry greyed out with the reason; *The diff tool '<name>' was not
  found: choose another one in Settings → External Tools*; *git's <key> is '<tool>', which runs in a terminal: choose a
  windowed tool in Settings → External Tools*; *git's <key> is '<tool>', which is not the name of a tool: …*; on
  Windows a `.cmd` or `.bat` tool of git's configuration: *git's <key> starts the batch file '<program>', which git
  cannot start safely …*; *No diff tool: choose one in Settings → External Tools, or set git's diff.tool*.
- **Settings**: `ctrlgit.diffTool.command` (empty: git's tool, else the first preset installed).
- **Uses**: `repo.trust` (a repository's own `difftool.<name>.cmd` runs only once trusted), `settings.open`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/external_tools.rs::e2e_open_in_diff_tool_from_the_menus_and_the_palette`,
  `ctrlgit-core/tests/test_diff_tool.rs::a_tool_of_settings_compares_the_working_tree_the_index_and_commits`,
  `…/test_diff_tool.rs::without_a_tool_in_settings_git_s_own_runs_and_a_terminal_one_is_refused`,
  `…/test_diff_tool.rs::the_working_tree_a_rename_and_a_pattern_name_go_to_the_tool_as_git_has_them`,
  `ctrlgit-core/tests/diff_tool_environment.rs::the_diff_tool_gets_none_of_ctrlgit_s_answers_for_the_user`,
  `ctrlgit-core/src/difftool.rs::the_arguments_compare_what_was_asked`.

Acceptance:

- [ ] *Open in Diff Tool* on an unstaged `b.txt` changed from `bee` to `bee changed` gives the tool `bee` and `bee
      changed`, and `git status --porcelain` is unchanged.
- [ ] *Git: Open File in Diff Tool* on the diff shown opens the same two versions.
- [ ] The arguments for a staged file are `difftool --no-prompt --cached -- :(literal)a.txt`.
- [ ] With `diff.tool=vimdiff` and nothing in Settings the entry is refused as a terminal tool; with
      `diff.guitool=meld` as well, Meld runs with `--gui`.
- [ ] A tool of Settings that is not installed greys the entry out with *was not found* and runs nothing.

### `diff.open-folders-in-diff-tool` — Open a commit or a comparison in the diff tool as folders

Opens the folder before a commit (or a range, or Compare's first revision) and the folder after it in the diff tool,
every changed file at once (`git difftool --dir-diff`).

- **Kind**: Operation
- **Function**: `ctrlgit_core::difftool::run_diff_tool(root, configured, range, &[], folders: true) ->
  AppResult<String>`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/external_tools.rs` (`commit_in_diff_tool`, `compare_in_diff_tool(None)`,
  `open_in_diff_tool`), `graph/canvas.rs` (`GraphAction::OpenCommitInDiffTool`), `app/actions.rs`.
- **Entry points**: *Open Commit in Diff Tool* in a commit's right-click menu; *Git: Open Commit in Diff Tool (Folder
  Diff)* for the commit or commits selected; *Git: Open Comparison in Diff Tool (Folder Diff)* for Compare's two
  revisions.
- **Commands**: `PaletteCommand::OpenCommitInDiffTool`, `PaletteCommand::OpenComparisonInDiffTool`
- **Offered when**: a commit (or several) is selected, or Compare has its two revisions; a diff tool is found that
  compares folders.
- **Reads**: the tool that would run, as `diff.open-in-diff-tool`, and whether it compares folders (VS Code, VSCodium,
  P4Merge and Sublime Merge do not).
- **Plan**: `git [-c difftool.ctrlgit.cmd=…] difftool [--tool=ctrlgit | --gui] --no-prompt --dir-diff <first parent |
  4b825dc642cb6eb9a060e54bf8d69288fbee4904> <commit> --`; several commits: `<base> <target>`; Compare: `<from> <to>`,
  or `[-R] <rev>` when one side is the working tree.
- **Thread**: background (*ctrlgit-diff-tool*), until the tool is closed; not cancellable.
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: *Opening commit <short hash> in <tool>…*, *Opening the commits selected in <tool>…* or *Opening the
  comparison in <tool>…*; a failure says *Diff tool failed in '<repository>': <error>*.
- **Refuses**: *Select a commit in the graph first*; *Choose the two revisions to compare in Compare first*; *No diff
  tool found: choose one in Settings → External Tools*; *The diff tool compares files, not folders: choose another one
  in Settings → External Tools*; from the core, *<tool> compares files, not folders: choose a tool such as Meld or
  Beyond Compare in Settings → External Tools*.
- **Settings**: `ctrlgit.diffTool.command`.
- **Uses**: `diff.open-in-diff-tool`, `compare.show`, `graph.select-commit`, `repo.trust`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/external_tools.rs::e2e_open_in_diff_tool_from_the_menus_and_the_palette`,
  `ctrlgit-core/tests/test_diff_tool.rs::vs_code_is_not_asked_to_compare_folders`,
  `ctrlgit-core/src/difftool.rs::tools_are_named_and_vs_code_compares_no_folders`,
  `ctrlgit-ui/src/modals/command_palette.rs::switched_off_features_and_missing_tools_say_why`.

Acceptance:

- [ ] *Open Commit in Diff Tool* on commit `second` gives the tool two folders, before (`a.txt`) and after (`a.txt`,
      `dir/c.txt`).
- [ ] With VS Code as the tool, *Git: Open Commit in Diff Tool (Folder Diff)* is unavailable with *The diff tool
      compares files, not folders: …* while *Git: Open File in Diff Tool* stays available.
- [ ] *Git: Open Comparison in Diff Tool (Folder Diff)* with Compare comparing `main` with *Working Tree* runs
      `difftool … --dir-diff main --`.
- [ ] With no commit selected the palette says *Select a commit in the graph first*.

### `diff.open-in-editor` — Open a file in the external editor

Opens the working-tree file in the external editor of Settings, in that editor's own window, from the file's folder.

- **Kind**: Operation
- **Function**: `ctrlgit_core::open_in_editor(path, command) -> Result<(), String>` (`ops/tools.rs`); availability
  from `ctrlgit_core::is_editor_available(command) -> bool`, answered from a cache refreshed off the window's thread.
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`open_file_in_external_editor`), `app/actions.rs`,
  `app/graph_tab.rs` (`InspectorAction::OpenInExternalEditor`).
- **Entry points**: *Open in <editor>* (*Open in VS Code*, Cursor, Zed, Sublime Text, IntelliJ IDEA or the program's
  name) in the menu of a file (working changes, a commit's files, **Files**, conflicts, Compare); *File: Open File
  Shown in External Editor*.
- **Commands**: `PaletteCommand::OpenFileShownInEditor`
- **Offered when**: a file of the working tree is shown, and the editor is found (else greyed out with why).
- **Plan**: no git command; `<editor> <file>` started in the file's folder (a `.cmd` shim on Windows without a
  console window).
- **Thread**: window: one PATH lookup and the program's start, once per click.
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: *Opened '<path>' in <editor>*.
- **Refuses**: the palette's *Open a file of the working tree first* and *No external editor found: choose one in
  Settings → External Tools*; *Could not open '<path>' in <editor>: <error>*.
- **Settings**: `ctrlgit.editor.command` (default `code`).
- **Uses**: `repo.open`, `settings.open`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_file_menus_name_the_built_in_and_the_external_editor`,
  `ctrlgit-ui/src/app/e2e_tests/external_tools.rs::e2e_settings_have_an_external_tools_page`.

Acceptance:

- [ ] The right-click menu of a changed file shows *Edit in CtrlGit* and *Open in <editor's name>*, not *Open in
      Editor*.
- [ ] *File: Open File Shown in External Editor* with a commit's file shown says *Open a file of the working tree
      first*.
- [ ] With `ctrlgit.editor.command` set to a program that is not installed, the entry is greyed out and the palette
      says *No external editor found: choose one in Settings → External Tools*.
