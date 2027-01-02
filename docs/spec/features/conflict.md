# Conflicts

Resolving the files git leaves in conflict, whatever stopped there (a merge, a rebase, a cherry-pick or revert, a pull,
a stash applied, a file applied from a stash, a patch applied with a 3-way merge): the list of conflicted files, the
3-way merge tool and its Output, saving and marking a file resolved, keeping one side or the base, putting the conflicts
back, an external merge tool, git's recorded resolutions (rerere), and asking the AI to resolve the conflicts of a file.
Finishing or aborting the operation itself belongs to `operation.continue-operation` and `operation.abort`. The guide
describes this in [Merge and Stash Conflict Resolution](../../USER_GUIDE.md#merge-and-stash-conflict-resolution) and,
for the AI, in [AI Assistant & CLI Bridges](../../USER_GUIDE.md#13-ai-assistant--cli-bridges). The guide
describes rerere in the same section, *Recorded resolutions (rerere)*.

### `conflict.list` — The conflicted files

Lists the files git left in conflict, each with a cyan warning icon, and opens the merge tool on the one clicked.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::get_unresolved_conflict_paths(root) -> AppResult<Vec<String>>` (the paths, read with
  the repository's state).
- **Implemented in**: the *Conflicts (N)* list of the working changes (`crates/ctrlgit-ui/src/inspector/mod.rs`), the
  *Conflicted Files* and *Resolved Files* of the operation panel (`inspector/operation_panel.rs`), the bar under the
  action bar (`app/conflicts.rs`).
- **Entry points**: a click on a conflicted file opens it in the merge tool (`conflict.resolve`); its right-click
  menu: *Open in Merge Tool*, *Open in <tool>* (*Open in External Merge Tool* when the program has no name;
  `conflict.open-in-merge-tool`), *Edit in CtrlGit*, *Open in <editor>*, *Reveal in File Manager*, *Mark resolved*
  (`conflict.mark-resolved`), *Copy Relative Path*, *Copy Full Path* (`app.context-menus`); **Mark all resolved** in the operation panel; **Resolve Conflicts (N)**
  in the bar, which opens the next conflicted file; **Restart Conflicts** in the bar (`conflict.restart`).
- **Reads**: the unmerged paths with the repository's state, on the refresh's thread; nothing per frame.
- **Thread**: window, drawing what the refresh read.
- **Uses**: `conflict.resolve`, `conflict.mark-resolved`, `conflict.open-in-merge-tool`, `conflict.restart`,
  `operation.continue-operation`, `operation.abort`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_merge_conflict_is_resolved_and_committed_from_the_conflicts_panel`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_conflict_resolution_auto_opens_counts_commits_and_restarts`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_a_stash_applied_onto_conflicts_shows_the_working_changes`.

Acceptance:

- [ ] A merge that stops on `a.txt` lists it under the operation panel's *Conflicted Files*, and the bar under the
      action bar shows **Resolve Conflicts (1)**.
- [ ] A stash applied in conflict, with no operation in progress, lists its files under **Conflicts** in the working
      changes.
- [ ] Clicking a conflicted file opens it in the merge tool; once marked resolved it moves to *Resolved Files*.

### `conflict.resolve` — The 3-way merge tool

Shows a conflicted file as its current side (**A**), its incoming side (**B**) and an editable **Output**, to build the
resolution by picking lines and conflicts or by typing, then save it.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::get_conflict_versions(root, path) -> AppResult<ConflictVersions>` (the base, the
  two sides and the working file, read in-process, `git show :N:<path>` as the fallback);
  `conflict_text::widen_conflicts` for the conflicts it shows (`conflict.whole-sides`).
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/conflict_merge/` (`render.rs`, the picks, the Output, the find
  bar, the AI's answers), opened from `app/graph_tab.rs`; the keys in `app/shortcuts.rs`.
- **Entry points**: a click on a conflicted file (`conflict.list`); it opens by itself on the first conflicted file as
  soon as git stops, from any view (`operation.panel`); it fills the window (`ctrlgit.conflicts.fillWindow`): the left
  sidebar and the inspector step aside, the operation's bar with **Abort** and **Resolve Conflicts (N)** stays above
  it, and they come back with ✕ or `Esc`, after the last file is resolved, after **Abort**, and for that time with
  their own buttons (`Ctrl+Shift+B`, `Ctrl+B`) or **Resolve Conflicts (N)**, which shows the panel it names. In it:
  the tick of each pane title (that side for every conflict) and of each *Conflict N: …* row, a click on a line,
  **Clear Selections**, **Combine**, *Take all of A* / *Take all of B*, **Discard edits**, ▲/▼ or `F7` / `Shift+F7`
  (*Next conflict, after the last the first (F7)*), `Alt+Up` / `Alt+Down` between conflicted files, `Ctrl+F` for find,
  `Esc` (*Close the merge tool (Esc)*, after the find bar), **Save and mark resolved** (`conflict.save`) or `Ctrl+S`
  (from the Output and the find bar too; when the button is off, the status bar says its reason and nothing is
  written), **Open in <tool>** (`conflict.open-in-merge-tool`), **Auto-resolve with AI** (`conflict.resolve-with-ai`),
  **Keep base version** (`conflict.keep-base`); for a file that cannot be shown as text, *Use current version (…)* /
  *Use incoming version (…)* (`conflict.use-side`); for a file one side deleted and the other changed, no panes: *This
  file was deleted on one side and changed on the other*, which side did what, **Keep modified version**, **Delete the
  file**, **Keep base version**, and the modified version below (`conflict.use-side`, `conflict.keep-base`), or, when
  it is binary or too large to show, why in its place; a file one side renamed and the other deleted says *deleted it*
  of the side without it; a file added on one side only (git's *added by us* / *added by them*, as when both sides
  renamed a file differently): *This file was added on one side only*, the side that *added it* and the side that
  *does not have it*, **Keep the file** and **Delete the file**. The title's buttons go to a line of their own when
  the file's name, its place and its count would not fit beside them. The Output's header is one row when it is wide
  enough, otherwise *Output* and the conflict navigator on one row and the buttons on the next. **Reset Output**,
  beside **Clear Selections**, puts the Output back as the file was opened (the picks made on opening by
  `ctrlgit.conflicts.autoResolve` included), after its question; the file on disk is not touched. Pane **B** of a
  stash CtrlGit applied in conflict is named *Stash '<message>'*. A drag that starts on the line numbers selects no
  text; in the Output a line stands between the numbers and the text. A conflicted file with no conflict marker left
  whose text is not side A (resolved in another editor, or by rerere) opens with the Output as the file is on disk, no
  side ticked, and the line *'<path>' was changed after git wrote its conflict: the Output shows it as it is on disk.
  Save keeps it; tick A or B to replace it.*; a tick on A or B replaces that text, and **Reset Output** brings it
  back. So does a file with every conflict solved by hand and a marker forgotten in it: the Output shows the file as it
  is, the line above adds *A conflict marker is left at line <n> (<marker>): remove it to save, or tick A or B to replace
  the text.*, and **Save and mark resolved** is off until it is gone. With a conflict still whole in the file, that one is
  shown to solve and the text solved by hand stays around it, with no such line. A file with no marker that is side A, as git leaves a path with the `-merge` attribute, opens with A
  ticked.
- **Commands**: `PaletteCommand::ResetMergeToolOutput` (*Git: Reset the Merge Tool's Output…*).
- **Asks**: **Reset Output**: *Reset the Output of '<path>'? The lines picked and the text typed in it are removed,
  and its conflicts are back as when the file was opened. This cannot be undone; the file on disk is not touched.*,
  **Keep** (or `Esc`) and **Reset**; then *Reset the Output of '<path>'*. Asked because the picks have no undo (Matteo's
  decision of 14/12/2026).
- **Refuses**: palette: *The merge tool's Output is shown for a text file in conflict: open one first*; *Nothing
  picked or typed in the Output since the file was opened* (the button is disabled with *Nothing picked or typed since
  the file was opened*). With picks or text not saved, a gesture of the user's that would show something else in the
  merge tool's place (`↓` / `↑`, `Alt+Down` / `Alt+Up`, the header's arrows, a click on another file, on the same one,
  on a commit, a branch or a reflog entry, any choice of commits in the graph, the **Graph** tab, *View → Graph*, and
  **Graph** back from *Compare*, *Reflog* or *Settings*) changes nothing: the merge tool stays, or comes back, on
  screen and the status bar says *Your picks for '<path>' are not saved: save them, or close the merge tool to drop
  them* (`merge_picks_stay`, `app/shortcuts.rs`); *Edit File* opens no editor behind it. An answer about something
  else (*Delete Tag*, *Drop Stash*) leaves it on screen. A file CtrlGit opens itself (the next conflict after a save,
  a new step's) is not held back; a commit CtrlGit selects itself (the first one the graph's filter finds after a
  refresh, a bisect step) is not selected, and nothing is said (`select_commit_quietly`).
- **Offered when**: a file is unmerged. A working file that is a submodule, a symbolic link, binary or not UTF-8, or
  too large ("The working file is too large to edit here (N MB)…") shows no text: only the side buttons. So does a file
  one of whose sides is binary or not UTF-8, UTF-16 too (*The incoming version is binary or not UTF-8; use a side or
  external editor.*): its lines, picked, would be saved with other bytes.
- **Reads**: the three versions, the working file, the sides' names and the external tool on a thread when the file
  opens; the syntax colours in the background. Nothing per frame. One file is read at a time: asked for another
  meanwhile, the last one asked opens.
- **Thread**: background read (`app/conflict_opening.rs`), whoever asks (a click, a key, a stop, the next conflict after
  one resolved, a tab shown again): what the window shows stays until the file is read, and the merge tool does not
  open if the user shows another commit, file or view meanwhile (another tab stays in front: it opens behind). The picks and the Output are the window's own state.
- **Settings**: `ctrlgit.conflicts.fillWindow` (default on: *Merge Tool Fills the Window*, card **Merge Tool** of
  *Settings → Diff, Blame & Merge*, with the next one; the left sidebar and the inspector step aside while the merge
  tool is open; `Ctrl+Shift+B` and `Ctrl+B` show them for this time; read from
  `ctrlgit.conflicts.hideSidebar`, the key before 0.32), `ctrlgit.conflicts.autoResolve`
  (default off: *Auto-resolve trivial conflicts*, picks on opening the conflicts with no doubt),
  `ctrlgit.conflicts.panesShare` (default 0.5: the height of A and B against the Output, set by dragging the divider,
  reset by a double-click).
- **Uses**: `conflict.whole-sides`, `conflict.save`, `conflict.use-side`, `conflict.keep-base`,
  `conflict.open-in-merge-tool`, `conflict.resolve-with-ai`, `conflict.restart`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve__e2e_the_graph_tab_keeps_picks_not_saved_on_screen`,
  `conflicts.rs::conflict_resolve__e2e_a_commit_chosen_in_the_graph_keeps_picks_not_saved`,
  `conflicts.rs::conflict_resolve__e2e_an_answer_about_something_else_keeps_picks_not_saved`,
  `conflicts.rs::conflict_resolve__e2e_without_picks_the_graph_shows_as_ever`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve__e2e_a_marker_forgotten_by_hand_keeps_the_text_and_holds_save`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve__e2e_a_side_not_utf8_is_taken_with_its_bytes`,
  `crates/ctrlgit-core/tests/conflict_keeps_bytes.rs::conflict_resolve__a_side_that_is_not_utf8_is_taken_whole`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/picks.rs::ticking_both_sides_cascades_in_the_order_clicked`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/picks.rs::combining_keeps_each_change_and_the_shared_lines_once`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/output.rs::an_unresolved_conflict_keeps_both_sides_between_markers`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_f7_goes_through_the_conflicts_from_the_output_and_the_find_bar`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_the_merge_tool_steps_through_the_conflicted_files`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_leaving_a_repository_with_unsaved_merge_tool_picks_asks_first`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/sideways.rs::conflict_resolve__line_numbers_stay_while_the_text_scrolls_sideways`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/sideways.rs::conflict_resolve__bands_reach_the_right_edge_when_scrolled_sideways`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/sideways.rs::conflict_resolve__output_keeps_the_columns_of_a_and_b_without_jumping_back`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/sideways.rs::conflict_resolve__pane_bands_reach_the_right_edge_past_wide_letters`,
  `ctrlgit-ui/src/app/e2e_tests/stop_view.rs::conflict_resolve__a_new_stop_on_the_same_file_is_read_again`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_a_refresh_with_the_graph_filter_on_leaves_the_picks_alone`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_an_editor_asked_for_with_picks_not_saved_is_not_opened`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve__e2e_markers_of_the_files_own_size_are_not_a_resolution`,
  `ctrlgit-ui/src/app/e2e_tests/stop_view.rs::conflict_resolve__a_file_opened_before_the_read_keeps_its_picks`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/sideways.rs::conflict_resolve__the_caret_moved_home_is_not_hidden_under_the_line_numbers`,
  `ctrlgit-core/src/config.rs::conflict_resolve__the_old_hide_sidebar_key_is_read_and_fill_window_saved`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_the_merge_tool_fills_the_window_and_esc_brings_the_panels_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_the_close_button_brings_the_panels_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_the_panel_buttons_bring_them_back_for_this_time`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_resolve_conflicts_in_the_bar_shows_the_panel_it_names`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_the_last_file_resolved_brings_the_panels_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_abort_brings_the_panels_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_with_the_setting_off_the_panels_stay`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_the_setting_is_on_the_diff_blame_and_merge_page`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_a_narrow_header_never_draws_the_count_over_the_buttons`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_a_stash_in_conflict_fills_the_window_and_esc_brings_the_panels_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/stop_view.rs::operation_panel__a_merge_stopped_on_conflicts_fills_the_window_under_its_bar`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/picks.rs::conflict_resolve__reset_output_keeps_the_picks_made_when_opened`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_reset_output_asks_and_puts_the_output_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_as_it_was_left`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_on_the_next_conflict_if_its_file_was_resolved`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_the_output_header_leaves_no_empty_band`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_b_names_the_stash_applied_in_conflict`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/sideways.rs::conflict_resolve__a_drag_from_the_line_numbers_selects_nothing`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/sideways.rs::conflict_resolve__a_line_parts_the_output_numbers_from_the_text_scrolled_sideways`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/scroll.rs::conflict_resolve__scrolling_down_past_the_end_never_draws_the_text_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::conflict_resolve__the_merge_tool_closes_on_a_resolved_file_while_another_repository_has_a_job`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve__ctrl_s_saves_the_output_and_marks_it_resolved`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_resolve__e2e_a_conflict_is_read_off_the_window_thread_and_the_last_asked_opens`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_resolve__e2e_a_conflict_read_after_the_user_left_does_not_open`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_resolve__e2e_a_conflict_clicked_as_a_job_ends_is_the_one_that_opens`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_resolve__e2e_a_conflict_resolved_while_it_was_read_does_not_stay_open`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_resolve__e2e_the_step_before_does_not_stay_open_after_a_click_that_fails`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_resolve__e2e_a_job_s_end_does_not_bring_back_a_conflict_left`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_resolve__e2e_a_click_on_the_file_just_resolved_keeps_the_next_one_coming`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_the_arrow_keys_keep_picks_not_saved`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_resolve__e2e_clicks_elsewhere_keep_picks_not_saved`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve__e2e_a_file_git_left_as_side_a_opens_with_a_picked`.

Acceptance:

- [ ] Two conflicted files clicked in a row, the first not read yet: the second opens, with no git process and no read
      of the disk on the window's thread.
- [ ] A conflicted file clicked as a *Mark resolved* ends: the one clicked opens, not the next one.
- [ ] A conflict resolved, or its operation aborted, in a terminal while its file is read opens nothing and says nothing.
- [ ] A conflicted file clicked, then *Compare* shown before it is read: the merge tool does not open over it.
- [ ] Ticking A then B in a conflict's row puts A's lines first in the Output, and the row says *1st* and *2nd in the
      output*; B then A gives the opposite order.
- [ ] An unresolved conflict shows in the Output between `<<<<<<< A`, `=======` and `>>>>>>> B`, and **Save and mark
      resolved** stays disabled.
- [ ] `F7` on the last conflict goes to the first; `Shift+F7` on the first goes to the last; the Output's text is
      unchanged.
- [ ] With three conflicted files, `Alt+Down` opens the second and the title says *file 2 of 3*.
- [ ] With `ctrlgit.conflicts.fillWindow` on, opening a file in the merge tool hides the left sidebar and the
      inspector, and the operation's bar keeps **Abort**; off, both stay.
- [ ] ✕, `Esc`, the last file resolved and **Abort** each bring the sidebar and the inspector back; `Ctrl+B` and
      `Ctrl+Shift+B` bring them back for that time only, the settings unchanged; **Resolve Conflicts (N)** shows the
      conflicts panel.
- [ ] A config file of before 0.32 with `"ctrlgit.conflicts.hideSidebar": false` keeps the panels beside the merge tool,
      and is saved back as `"ctrlgit.conflicts.fillWindow": false`.
- [ ] At any window width the title never draws *(N conflicts)* over its buttons: they go to a line of their own.
- [ ] Leaving the repository with picks not saved asks first.
- [ ] With picks not saved, `↓`, `↑`, `Alt+Down`, `Alt+Up`, a click on another conflicted file, on the same one, on a
      changed file, a branch or a reflog entry keep the merge tool on screen with its picks, write nothing and say
      *Your picks for '<path>' are not saved: save them, or close the merge tool to drop them*.
- [ ] With picks not saved, a click on **Graph**, and one on it back from *Compare*, keep the merge tool on screen
      with its picks and the same sentence; without, the graph shows, and a click on a commit selects it.
- [ ] With picks not saved, a refresh with the graph's filter on neither shows the graph nor says to save them.
- [ ] With picks not saved, *Edit File* of another file opens no editor.
- [ ] A conflicted file whose markers are of its own `conflict-marker-size` is not taken for one resolved on disk.
- [ ] A conflicted file with no marker that is side A (a path with the `-merge` attribute) opens with A ticked.
- [ ] The merge tool open on a stash applied in conflict, then a merge started in a terminal that stops on the same file:
      once read, the tool shows the merge's conflict.
- [ ] Scrolling A, B or the Output sideways moves the three to the same column, every frame, the Output too when its
      lines are shorter than theirs; the line numbers, the bands' accent bars and the ticks stay at the left of each
      pane, and the bands of the conflicts reach the right edge of the view.
- [ ] In the Output scrolled sideways, the caret moved to a line's start brings that start into view, clear of the
      line numbers.
- [ ] A file opened in the merge tool before the repository is read after the stop keeps what was typed in it once
      the repository is read.
- [ ] `Ctrl+S` with every conflict resolved, the keyboard in the Output, saves and stages the file; with a conflict
      still open it writes nothing and the status bar says *Resolve every conflict first: …*.
- [ ] **Reset Output** is disabled until a line is picked or typed; after *Take all of B* it asks *Reset the Output of
      '<path>'?*: **Keep** changes nothing, **Reset** puts the Output back as it was opened, with the picks
      `ctrlgit.conflicts.autoResolve` made then; the file on disk is unchanged. *Git: Reset the Merge Tool's Output…*
      asks the same.
- [ ] Another repository's tab shown at a stop, then this one again: the merge tool open on the second conflicted file
      comes back on it; closed, it stays closed; once the tab is closed and the repository opened again, the stop
      shows again on the first file.
- [ ] The merge tool left open on `b.txt`, `b.txt` resolved in a terminal while another tab is shown: back, the merge
      tool is open on `a.txt`, still in conflict.
- [ ] The merge tool open on `b.txt` in B while a job of A waits: `b.txt` resolved in a terminal, B's next read closes
      it (only B's own jobs and actions hold it open, between two stops).
- [ ] At 1000x700, the panels shown or not, the Output's header leaves no empty band above the text.
- [ ] A drag that starts on a pane's line numbers selects no text; a click there still ticks the line.
- [ ] Scrolled sideways, the Output shows a line between its line numbers and the text.
- [ ] A stash applied by CtrlGit that stops in conflict names pane B *Stash '<message>'*.
- [ ] Scrolling down past the end of the panes or the Output never draws the text back from the top.

### `conflict.save` — Save the Output and mark the file resolved

Writes the Output over the working file and stages it, which marks the conflict resolved.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::save_conflict_resolution_with(root, path, text, line_ending) -> AppResult<()>`,
  after `ctrlgit_core::ops::check_conflict_file_unchanged(root, path, opened, output)` (or, for *Overwrite*,
  `ctrlgit_core::ops::save_conflict_over_changed_file(root, path, text, line_ending)`).
- **Implemented in**: `CtrlGitApp::save_conflict_output` and `save_conflict_output_over`
  (`crates/ctrlgit-ui/src/app/conflicts.rs`), from the `InspectorAction` arm of **Save and mark resolved** in
  `crates/ctrlgit-ui/src/app/graph_tab.rs`; **File Changed on Disk** is `PromptModal::SaveConflictOverChangedFile`
  (`app/prompt_modal.rs`).
- **Entry points**: **Save and mark resolved** in the merge tool's header (its tooltip names `Ctrl+S`); `Ctrl+S` in the
  merge tool, also from its Output and find bar (`merge_save_keyed`, `app/shortcuts.rs`), the same action with the
  same question, only when the button is on: else the status bar says the button's reason
  (`conflict_merge::save_refusal`), nothing written.
- **Offered when**: every conflict is resolved, by picks or by editing its lines and removing its markers, and no
  conflict marker was typed elsewhere (`can_save`).
- **Asks**: when AI answers of low confidence were not reviewed: **Answers Not Reviewed**. When the file changed on
  disk since the merge tool opened it: **File Changed on Disk**, *'<path>' was changed by another program since the
  merge tool opened it, and nothing was written. Overwrite writes the Output over that change (the file goes to the
  <bin> first); reloading opens the file again as it is on disk and drops your picks.* (the part in brackets only with
  `ctrlgit.discard.moveToTrash` on), **Cancel** (or `Esc`), **Reload from Disk** and **Overwrite**.
- **Plan**: the file read again and compared with the text the merge tool opened (or with an Output a save of it wrote
  already, whose `git add` failed); changed, nothing is written and **File Changed on Disk** asks. Otherwise the
  file written with the line endings of `ctrlgit.editor.lineEnding`, then `git add -- ':(literal)<path>'`.
  A side taken whole that has `\r\n` in git keeps them with *Auto*. **Overwrite** moves the file to the bin first when
  `ctrlgit.discard.moveToTrash` is on, then writes it with the permissions and the line endings it had, and stages it.
  Where git does not read the executable bit from the disk (`core.fileMode` off, as on Windows) and the versions have
  different ones, `git update-index --chmod=+x` (or `-x`) gives the one the merge gives (the side that changed it);
  **Reload from Disk** opens the file again as it is on disk. A file one side deleted is not saved here: its own
  buttons resolve it (`conflict.use-side`, `conflict.keep-base`).
- **Thread**: background, a queued job (*Saving '<path>'*): the write and `git add`, with the repository's write lock.
  Until it ends the merge tool keeps the file, its picks and its Output read-only, and **Save and mark resolved** and
  the buttons that keep a version are off with the reason.
- **Danger**: None: it writes what the user built; the conflict markers can be put back (`conflict.restart`). A file
  another program changed is not written over without **File Changed on Disk**; **Overwrite** sends that change to
  the bin first when the bin is on.
- **Undo**: not by `undo.undo`; `conflict.restart` puts the conflict back.
- **After**: *Saving '<path>'…*, then *Resolved '<path>'* and the next conflicted file opens; the merge tool closed
  meanwhile stays closed. When the write or git fails, *Could not save conflict resolution: …* and the file stays open
  with its picks. Leaving the repository while it runs says *'<path>' is still being saved: if that fails, …*. A save
  confirmed (**Answers Not Reviewed**) while a side runs waits for it, in its repository only: showing another
  repository drops it with the merge tool.
- **Refuses**: a write with no room left: *… No space left on device …. The file is as it was.*, still in conflict (rule
  R9.9); "No text conflict markers were detected; use the external editor and mark the file resolved"; "Review
  each conflict section before saving this file"; "A conflict marker is left in the Output: remove it, or tick A or B
  to replace the text"; "Save: wait until '<job>' finishes" while another save, a side, *Mark resolved* or a restart
  runs; from the core: "Conflict markers remain in the working file; resolve them before staging.", and "'<path>' is
  in conflict over another change than when it was opened: nothing was written" when a *Skip* or a *Continue* queued
  before the save stopped on the same file (its index entries are compared): the file then opens as it is now;
  "'<path>' was changed by another program since the merge tool opened it: nothing was written", then **File Changed
  on Disk**; for *Overwrite* with the bin on, "'<path>' could not go to the <bin>: …. Nothing was written".
- **Settings**: `ctrlgit.editor.lineEnding`, `ctrlgit.discard.moveToTrash`.
- **Uses**: `conflict.resolve`, `conflict.restart`.
- **Tested by**: `crates/ctrlgit-core/tests/whole_files.rs::conflict_save__on_a_full_disk_leaves_the_conflict`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_reload_from_disk_shows_the_file_also_with_a_marker_left`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_opening_and_saving_a_conflict_runs_only_git_add`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_merge_conflict_is_resolved_and_committed_from_the_conflicts_panel`,
  `ctrlgit-core/tests/test_conflict_ops.rs::edited_conflict_resolution_is_written_and_staged`,
  `ctrlgit-core/tests/test_conflict_ops.rs::refuses_to_mark_file_resolved_while_markers_remain`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::conflict_save__a_save_waiting_in_a_repository_never_saves_in_another`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve__ctrl_s_saves_the_output_and_marks_it_resolved`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_save__e2e_the_write_and_the_next_conflict_leave_the_window_thread_alone`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_save__e2e_a_save_git_refuses_keeps_the_picks`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_save__e2e_the_merge_tool_closed_meanwhile_stays_closed`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_save__e2e_a_click_on_the_file_being_saved_keeps_its_picks`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_save__e2e_a_save_behind_a_skip_leaves_the_next_step_in_conflict`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_save__e2e_refused_over_another_conflict_the_file_opens_as_it_is_now`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_a_file_resolved_on_disk_before_it_opens_is_kept`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_a_save_after_one_git_refused_is_not_asked_about`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_overwrite_answered_on_another_tab_writes_at_once`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_the_next_file_resolved_in_another_editor_is_kept`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_a_resolution_rerere_wrote_is_kept`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_a_tick_replaces_the_text_from_disk_and_reset_brings_it_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_a_file_changed_by_another_program_is_asked_about`,
  `crates/ctrlgit-core/tests/conflict_keeps_bytes.rs::conflict_save__the_permission_is_the_one_the_merge_gives`,
  `crates/ctrlgit-core/tests/conflict_keeps_bytes.rs::conflict_save__overwrite_keeps_the_permission_and_the_line_breaks`,
  `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_save__e2e_a_side_taken_whole_keeps_its_line_breaks`.

Acceptance:

- [ ] Opening a conflicted file and saving it runs only `git add -- :(literal)<path>` in the Git Console, and the file
      is no longer unmerged.
- [ ] A conflict resolved by typing and removing its markers enables **Save and mark resolved**; the file on disk is
      the Output, with the line endings of `ctrlgit.editor.lineEnding`.
- [ ] A typed `<<<<<<< ` line elsewhere keeps **Save and mark resolved** disabled.
- [ ] After a save, the status bar says *Resolved '<path>'* and the next conflicted file opens.
- [ ] A save and the opening of the next conflict start no git process and read no file on the window's thread; while
      the save waits in the queue the status bar says *Saving '<path>'…*, and a pick or a key changes nothing.
- [ ] With `.git/index.lock` left by another git, the save says why it failed and the merge tool keeps the picks.
- [ ] A save clicked while *Skip commit* runs, whose next stop is the same file: nothing is written, the file stays in
      conflict and the merge tool shows the new step's versions.
- [ ] A save waiting for a side in A, then B shown with a conflict of the same path, saves nothing in B.
- [ ] A conflicted file resolved in another editor or by rerere before it opens shows its text from disk with no side
      ticked; **Save and mark resolved** (or `Ctrl+S`) stages it with that text unchanged.
- [ ] A file solved by hand in another editor with one `>>>>>>>` line forgotten opens with its text in the Output and
      **Save and mark resolved** off, naming the line; the line removed, it saves the text as it is.
- [ ] On such a file, a tick on A puts A's lines in the Output; **Reset Output** brings back the text from disk.
- [ ] The file changed by another program after the merge tool opened it: **Save and mark resolved** writes nothing,
      the file stays unmerged and **File Changed on Disk** asks; **Cancel** keeps the picks, **Reload from Disk** opens
      the file as it is on disk, **Overwrite** puts the changed file in the bin and writes and stages the Output.
- [ ] A Save whose `git add` git refused, then other picks saved: written and staged, without **File Changed on Disk**.
- [ ] **Overwrite** on a script changed by another program, with the bin on: it is still executable, on disk and staged.
- [ ] With `core.fileMode=false`, a script the incoming branch made executable is staged as `100755`, saved or taken.

### `conflict.mark-resolved` — Mark files resolved as they are on disk

Stages conflicted files as they are on disk, after an edit in another program, and asks before staging a file that
still has conflict markers.

- **Kind**: Operation
- **Function**: `ctrlgit_core::mark_conflicts_resolved(root, paths) -> Vec<(String, AppError)>`;
  `mark_conflicts_resolved_with_markers(root, paths)` after the question.
- **Implemented in**: `CtrlGitApp::mark_conflicts_resolved_in` and `after_conflicts_marked`
  (`crates/ctrlgit-ui/src/app/conflicts.rs`), `PromptModal::MarkResolvedWithMarkers`.
- **Entry points**: *Mark resolved* in a conflicted file's menu (*Stage the file as it is now on disk*); **Mark all
  resolved** in the operation panel.
- **Asks**: when a file still has a line starting with `<<<<<<<` or `>>>>>>>` followed by a space or the end of the line
  (the markers `git diff --check` finds, of the `conflict-marker-size` the attributes set): **Conflict Markers Remain**,
  listing the files, with **Mark resolved anyway**.
- **Plan**: `git add -- ':(literal)<path>' …`; a file deleted on disk: `git rm --cached -f -- ':(literal)<path>' …`.
- **Thread**: background, a queued job (*Marking '<path>' as resolved*, *Marking N files as resolved*), in the order of the clicks as *Stage* is:
  several files may be marked in a row, and one already waiting is not queued again.
- **Danger**: Confirm, because a file with markers would be committed with them: asked only then.
- **Undo**: not by `undo.undo`; `conflict.restart` puts the conflicts back.
- **After**: *Marking '<path>' as resolved…*, then *Marked N file(s) as resolved*; the file open in the merge tool
  gives way to the next conflict.
- **Refuses**: "Mark resolved: wait until '<job>' finishes" while a save, a side or a restart of the repository runs;
  "Conflict markers remain in the working file; resolve them before staging."; "Nothing was marked as resolved: the
  operation is at another step than when you asked" when a *Skip* or a *Continue* ran before it.
- **Uses**: `conflict.list`, `conflict.restart`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_files_with_leftover_markers_are_marked_resolved_only_when_confirmed`,
  `ctrlgit-core/tests/test_conflict_ops.rs::leftover_markers_block_mark_resolved_until_confirmed`,
  `ctrlgit-core/tests/test_conflict_ops.rs::refuses_to_mark_file_resolved_while_markers_remain`,
  `ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_mark_resolved__e2e_files_marked_in_a_row_are_queued_off_the_window_thread`,
  `ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_mark_resolved__e2e_it_waits_for_a_save`,
  `ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_mark_resolved__e2e_a_file_with_markers_is_asked_about_after_the_job`,
  `ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_mark_resolved__e2e_behind_a_skip_nothing_is_marked`,
  `ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_mark_resolved__e2e_behind_a_skipped_patch_nothing_is_marked`,
  `ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_mark_resolved__e2e_the_file_takes_no_picks_beside_another_save`.

Acceptance:

- [ ] *Mark resolved* on a file edited without markers runs `git add -- :(literal)<path>` and moves it to *Resolved
      Files*.
- [ ] A file still holding `<<<<<<< ours` opens **Conflict Markers Remain**; it stays unmerged until **Mark resolved
      anyway** is clicked.
- [ ] `a.txt` and then `b.txt` marked while another job runs are staged one after the other, with no git process and no
      read of the disk on the window's thread.
- [ ] *Mark resolved* waiting behind a *Skip* that stops on the same file stages nothing.
- [ ] *Mark resolved* while a save runs does nothing and the status bar says to wait.
- [ ] A heading underlined with `=======` alone is not a marker: the file is marked without a question.

### `conflict.use-side` — Use the current or the incoming version

Keeps one side of the file in conflict whole, as `git checkout --ours` / `--theirs` would, and stages it; the side that
deletes the file stages the deletion.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::resolve_conflict_with_side(root, path, use_current) -> AppResult<Vec<String>>`
  (the files the bin took).
- **Implemented in**: `CtrlGitApp::keep_conflict_version(path, KeptVersion::Current | KeptVersion::Incoming |
  KeptVersion::Deletion { .. } | KeptVersion::Modified { .. } | KeptVersion::Added { .. })`, the side chosen mapped by `KeptVersion::chosen` for
  the buttons and the palette alike (`crates/ctrlgit-ui/src/app/conflicts.rs`).
- **Entry points**: in the merge tool, *Choose which version to keep; this stages and resolves the conflict
  immediately:* with *Use current version (<label>)* and *Use incoming version (<label>)* (a binary file, a link, a
  submodule, a file too large); for a file one side deleted and the other changed, **Keep modified version** (the
  side that changed it) and **Delete the file** (the side that deleted it), under the sentence that says which side
  did what, a binary file too; for a file added on one side only, **Keep the file** (hover *Keep the file as <side>
  added it, and stage it*) and **Delete the file** (*Leave the file out, as <side> has it, and stage the deletion*);
  the command palette, on the file open in the merge tool.
- **Commands**: `PaletteCommand::UseCurrentVersionOfConflict`, `PaletteCommand::UseIncomingVersionOfConflict`
- **Offered when**: the merge tool shows the side buttons (`offers_sides`: no text conflicts and the working file not
  shown as text, or a file one side deleted, `deleted_side`).
- **Plan**: `git checkout --ours -- ':(literal)<path>'` or `git checkout --theirs -- ':(literal)<path>'`, then `git add
  -- ':(literal)<path>'`; the side that deletes it: `git rm -f -- ':(literal)<path>'`; a submodule's side: that
  commit checked out in it; the side that deletes a submodule: `git rm` of a clean submodule. A file one side deleted
  or added alone, with the in-process reads on (the default): **Delete the file** starts one git process, **Keep
  modified version** / **Keep the file** at most two while the file on disk is still the side kept (as git left it):
  the checkout is left out then, and `git rev-parse --show-toplevel` when the repository's `.git` is its own folder
  with no `core.worktree`. A file changed since, or on Windows a side with the executable bit, is checked out as
  before (with the bin on, after comparing it: up to four).
- **Thread**: background, a queued job (*Using the current version of '<path>'*).
- **Danger**: Confirm, because git writes over the file as it is, a resolution half done included: not asked (git
  asks nothing either, Matteo's decision of 2026-12-05 in the `git-semantics` skill); with `ctrlgit.discard.moveToTrash`
  on, the file goes to the bin first when it is not already the side kept.
- **Undo**: not by `undo.undo`; `conflict.restart` puts the conflict back, and the bin has the file as it was.
- **After**: *Used current version for '<path>'* (or *incoming*); for a file one side deleted, from the buttons or the
  palette alike, **Keep modified version**: *Kept the modified version of '<path>'*, **Delete the file** (or the
  palette's side that deleted it): *Deleted '<path>'*; **Keep the file**: *Kept '<path>'*; with *; '<path>' as it
  was is in the <bin>* when the bin took it; the next conflicted file opens: the first after the one resolved, in
  git's order, then from the top.
- **Refuses**: "'<path>' is in conflict over another change than when it was opened: nothing was written", as
  `conflict.save`; palette: "The merge tool offers the current and incoming versions for a binary file, a link, a
  submodule or a file one side deleted: open one first"; "A conflict is being resolved or restarted: wait until it is written". "Could
  not use selected conflict version: …"; a Git repository where the file goes, and, with the bin off, anything else in
  the way; the side that deletes a submodule holding work.
- **Settings**: `ctrlgit.discard.moveToTrash`.
- **Uses**: `conflict.resolve`, `conflict.restart`.
- **Tested by**: `ctrlgit-core/tests/test_conflict_ops.rs::conflict_versions_can_be_selected_and_stash_explains_blocker`,
  `ctrlgit-core/tests/test_conflict_ops.rs::choosing_deleted_side_stages_file_deletion`,
  `ctrlgit-core/tests/conflict_sides.rs::a_side_over_a_resolution_half_done_bins_the_file_first`,
  `ctrlgit-core/tests/conflict_links.rs::a_conflict_of_symbolic_links_is_resolved_with_a_side_not_a_merge_tool`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_a_side_kept_over_a_changed_file_says_the_file_is_in_the_bin`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_a_side_runs_once_in_the_queue_and_opens_the_next_conflict`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_use_side__e2e_a_file_one_side_deleted_says_who_and_keeps_the_modified_version`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_use_side__e2e_delete_the_file_deletes_it_as_the_side_that_did`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_use_side__e2e_a_file_the_incoming_side_deleted_is_kept_as_changed_here`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_use_side__the_button_and_the_palette_say_what_was_kept_of_a_deleted_file`,
  `crates/ctrlgit-ui/src/app/e2e_tests/merge_tool_window.rs::conflict_use_side__e2e_a_file_added_on_one_side_is_kept_as_the_file`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/output.rs::conflict_use_side__a_file_added_on_one_side_says_so_with_keep_the_file`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/output.rs::conflict_use_side__a_binary_file_one_side_deleted_says_who_and_offers_delete_the_file`,
  `ctrlgit-core/src/ops/tests.rs::conflict_use_side__a_deleted_file_kept_or_deleted_runs_few_processes`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::conflict_use_side__cancel_stops_a_side_and_a_restart_waiting_in_the_queue`,
  `crates/ctrlgit-core/tests/submodules_keep_their_work.rs::conflict_use_side__deleting_a_submodule_looks_in_those_nested_in_it`.

Acceptance:

- [ ] *Use incoming version* on a binary `logo.png` runs `git checkout --theirs -- :(literal)logo.png` and `git add`;
      the file is B's and no longer unmerged.
- [ ] With the file changed by hand and the bin on, the status bar says *Used incoming version for 'logo.png';
      'logo.png' as it was is in the Trash* (the bin's name on that system).
- [ ] Choosing the side that deleted the file stages its deletion.
- [ ] A file deleted by A and changed by B shows *This file was deleted on one side and changed on the other*, A *deleted
      it*, B *changed it*, **Keep modified version**, **Delete the file** and **Keep base version**, and no pane to
      tick: **Keep modified version** leaves B's file staged, **Delete the file** stages its deletion.
- [ ] On that file, **Keep modified version** and *Git: Use Incoming Version of the Open Conflict* both say *Kept the
      modified version of '<path>'*; *Git: Use Current Version of the Open Conflict* deletes it and says *Deleted
      '<path>'*.
- [ ] *Git: Use Current Version of the Open Conflict* with a text conflict open is dimmed with "The merge tool offers
      the current and incoming versions for a binary file, a link, a submodule or a file one side deleted: open one
      first".
- [ ] Two clicks on a side run it once, and the next conflicted file opens after it.
- [ ] A file renamed `b.txt` on one side and `c.txt` on the other shows, for `b.txt`, *This file was added on one side
      only* with **Keep the file** and **Delete the file**; **Keep the file** says *Kept 'b.txt'* and `c.txt` opens
      next.
- [ ] A binary file deleted by one side shows which side deleted it and **Delete the file**, and why it is not shown.
- [ ] On a file as git left it, with the bin on and off, **Delete the file** runs one git process and **Keep modified
      version** at most two.
- [ ] **Cancel** while the side waits in the queue says *Cancelled* and the file stays as it was.

### `conflict.keep-base` — Keep the base version

Keeps the common ancestor of a file one side deleted, as it was before either side changed it, and stages it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::resolve_conflict_with_base(root, path) -> AppResult<Vec<String>>`.
- **Implemented in**: `CtrlGitApp::keep_conflict_version(path, KeptVersion::Base)`
  (`crates/ctrlgit-ui/src/app/conflicts.rs`).
- **Entry points**: **Keep base version** beside **Keep modified version** and **Delete the file** in the merge tool
  (a file one side deleted); the command palette.
- **Commands**: `PaletteCommand::KeepBaseVersionOfConflict`
- **Offered when**: the file open in the merge tool was deleted by one side and has a base (`offers_base`); a conflict
  with both sides offers no base.
- **Plan**: `git checkout-index --stage=1 --force -- <path>`, then `git add -- ':(literal)<path>'`.
- **Thread**: background, a queued job (*Keeping the base version of '<path>'*).
- **Danger**: Confirm, because the file as it is is written over: not asked, as for `conflict.use-side`; with
  `ctrlgit.discard.moveToTrash` on, it goes to the bin first when it differs from the base.
- **Undo**: not by `undo.undo`; `conflict.restart`.
- **After**: *Used base version for '<path>'*; the next conflicted file opens.
- **Refuses**: palette: "The merge tool offers the base version for a file one side deleted: open one first"; "A
  conflict is being resolved or restarted: wait until it is written"; "'<path>' has no base version to keep."
- **Settings**: `ctrlgit.discard.moveToTrash`.
- **Uses**: `conflict.resolve`, `conflict.restart`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_a_file_one_side_deleted_keeps_its_base_version`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_a_conflict_with_both_sides_offers_no_base_version`,
  `ctrlgit-core/tests/test_conflict_ops.rs::keeping_the_base_of_a_deleted_file_writes_and_stages_stage_one`,
  `ctrlgit-core/tests/test_conflict_ops.rs::a_conflict_without_a_base_refuses_to_keep_it`,
  `ctrlgit-core/tests/conflict_sides.rs::keeping_the_base_bins_the_file_as_it_was`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/output.rs::synthesizes_conflict_when_one_side_deleted_the_file`.

Acceptance:

- [ ] A file modified on one side and deleted on the other shows **Keep base version**; clicking it writes the base's
      content and stages it.
- [ ] A conflict where both sides changed the file has no **Keep base version**, and the palette command is dimmed with
      "The merge tool offers the base version for a file one side deleted: open one first".
- [ ] A conflict with no base is refused with "'<path>' has no base version to keep."

### `conflict.restart` — Put the conflicts back

Brings the conflicts of this commit back as git left them, replacing what was picked, typed, saved or marked resolved.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::restart_conflict_resolution(root, paths) -> AppResult<RestartedConflicts>`; its
  question reads the bin with `ctrlgit_core::ops::restart_conflicts_bin(root, paths) -> BinRead`.
- **Implemented in**: `CtrlGitApp::restart_conflicts` (`crates/ctrlgit-ui/src/app/conflicts.rs`),
  `PromptModal::RestartConflictsConfirm` (`app/prompt_modal.rs`).
- **Entry points**: **Restart Conflicts** in the bar under the action bar (*Reset all conflicts of this commit back to
  their initial conflicted state*); the command palette.
- **Commands**: `PaletteCommand::RestartConflicts`
- **Offered when**: an operation is in progress or files are in conflict, and something was staged or edited since git
  stopped (`conflicts_restartable`). After *Apply This File from Stash* or *Apply Patch* left conflicts, with no
  operation, it restarts that apply's conflicts only.
- **Asks**: **Restart Conflicts**: "Put the conflict markers back in <what>? What you wrote or picked to resolve them is
  replaced: each file as it is on disk now goes to the <bin> first, unless it is exactly one side's version or the
  base, which stay to pick again." (with the bin off: "… is lost: Move discarded files to the <bin> is off in Settings →
  Confirmations."); **Keep resolutions** (the default, `Esc`) or **Put markers back**. It opens at once
  (`CtrlGitApp::ask_restart_conflicts`); with the bin on and one that may refuse (Windows), what the bin would make of
  the files is read on a thread, *Checking what the Recycle Bin would keep…* meanwhile and *Put markers back* off
  until then; a bin that would not keep them is said in its place (*This can't run with the Recycle Bin: …*), the
  question promises nothing of the bin (*… What you wrote or picked to resolve them is replaced.*), and the button
  stays off; a read that could not start is said there too, instead of waiting.
- **Reads**: `git ls-files --unmerged -z` and, during an operation or after such an apply, `git ls-files
  --resolve-undo -z`.
- **Plan**: `git checkout --conflict=merge -- ':(literal)<path>' …` in batches for the files with both sides; a file
  without both sides (modify/delete) put back in the index with `git update-index --index-info` and written as git's
  merge left it.
- **Thread**: background, a queued job (*Restarting conflict resolution*).
- **Danger**: Confirm, because what was written or picked is replaced; with `ctrlgit.discard.moveToTrash` on, each file
  goes to the bin first.
- **Undo**: not by `undo.undo`; the bin has the files as they were.
- **After**: the message typed for the operation stays. *Restarted conflict resolution for N file(s)*, with the bin's note; *Nothing to restart: no conflict of
  this commit was resolved*.
- **Refuses**: palette: "No conflicts to restart"; "Nothing resolved yet: no conflict to restart"; "A conflict is being
  resolved or restarted: wait until it is written". "Could not restart conflict resolution: …".
- **Settings**: `ctrlgit.discard.moveToTrash`.
- **Uses**: `conflict.list`, `stash.apply-file`, `patch.apply`.
- **Tested by**: `ctrlgit-core/tests/test_conflict_ops.rs::restart_conflict_resolution_restores_staged_three_way_and_delete_modify_conflicts`,
  `ctrlgit-core/tests/conflict_sides.rs::restarting_bins_a_resolution_and_not_a_side`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_restart_conflicts_says_where_the_resolution_goes_and_bins_it`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_restart_after_an_apply_from_a_stash_leaves_a_merge_already_committed_alone`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_a_side_git_refuses_is_said_and_restart_runs_once`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_restart__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_restart__e2e_a_read_that_cannot_start_is_said_in_the_question`,
  `ctrlgit-ui/src/modals/command_palette.rs::restart_conflicts_is_offered_only_with_something_to_put_back`,
  `crates/ctrlgit-ui/src/app/e2e_tests/switched.rs::conflict_use_side__cancel_stops_a_side_and_a_restart_waiting_in_the_queue`,
  `app/e2e_tests/written_messages.rs::conflict_restart__keeps_the_typed_message`.

Acceptance:

- [ ] After `a.txt` was saved resolved during a merge, **Restart Conflicts** asks; **Put markers back** makes `a.txt`
      unmerged again with git's markers, and the resolution is in the bin.
- [ ] **Keep resolutions** changes nothing.
- [ ] With a bin that would not keep `a.txt` as resolved by hand, the question says why nothing can run, promises
      nothing of the bin, and *Put markers back* stays off; `a.txt` is unchanged.
- [ ] A modify/delete conflict marked resolved comes back unmerged with its two stages.
- [ ] Just after git stopped, with nothing resolved, *Git: Restart Conflict Resolution…* is dimmed with "Nothing
      resolved yet: no conflict to restart".
- [ ] After *Apply This File from Stash* left a conflict, a merge committed before it is not put back in conflict.
- [ ] **Cancel** while the restart waits in the queue says *Cancelled* and the resolution stays.

### `conflict.open-in-merge-tool` — Open a conflict in the external merge tool

Opens the conflicted file in the external merge tool chosen in Settings, waits for it to close, and stages the file
when the tool saved it and no conflict marker is left.

- **Kind**: Operation
- **Function**: `ctrlgit_core::mergetool::run_merge_tool(root, path, command) -> AppResult<MergeToolOutcome>`;
  `mergetool::effective_merge_tool(config)` (the command set, else the first preset installed).
- **Implemented in**: `CtrlGitApp::launch_merge_tool` and `finish_merge_tool` (`crates/ctrlgit-ui/src/app/conflicts.rs`).
- **Entry points**: **Open in <tool>** in the merge tool's header (*Open in External Merge Tool*); *Open in <tool>* in a
  conflicted file's menu (the *Conflicts* list and the operation panel); the command palette, on the file in the merge
  tool, else the first conflicted one.
- **Commands**: `PaletteCommand::OpenConflictInMergeTool`
- **Offered when**: a file is in conflict and a merge tool is found.
- **Asks**: with picks or text not saved for that file, **Picks Not Saved**: *Your picks for '<path>' are not saved.
  The external tool starts from the versions in conflict, without them, and what it saves replaces them. Closed
  without saving, they stay as they are.*, **Cancel** (or `Esc`) and **Open the Tool**. Nothing without them.
- **Plan**: `git checkout-index --stage=1 --prefix=<temporary folder>/ -- <path>`, the same with `--stage=2` and
  `--stage=3`; the tool started with `$BASE`, `$LOCAL`, `$REMOTE` and `$MERGED` replaced, and waited for; then, when
  it changed the file and no markers are left, `git add -- ':(literal)<path>'`.
- **Thread**: background: the tool runs and is waited for on a thread of its own, where the first preset installed is
  looked for too when it is not known yet; the `git add` after it is a queued job, as `conflict.mark-resolved`.
- **Danger**: None: the tool writes the file the user saves in it.
- **Undo**: not by `undo.undo`; `conflict.restart`.
- **After**: *Waiting for <tool> to close…*; *Marking '<path>' as resolved…*; then *Resolved '<path>' in <tool>* and the next conflict opens, or *<tool>
  closed; '<path>' still has conflict markers* and the merge tool reloads the file.
- **Refuses**: closed without saving, the file stays in conflict and the picks as they were: *<tool> closed without
  saving; '<path>' is still in conflict*. Palette: "No conflicts to resolve"; "No merge tool found: choose one in
  Settings → External Tools" (the click opens that Settings page). "The merge tool '<name>' is not installed or not in
  PATH. Choose another one in Settings → External Tools."; a link: "'<path>' is a symbolic link in conflict: a merge
  tool cannot merge it. Use the current or the incoming version instead."; "Could not start <tool>".
- **Settings**: `ctrlgit.mergeTool.command` (*Settings → External Tools → External Merge Tool*: presets VS Code,
  VSCodium, Meld, KDiff3, Beyond Compare, P4Merge, Sublime Merge, IntelliJ IDEA, TortoiseGitMerge, or a command of
  one's own; empty uses the first preset installed).
- **Uses**: `conflict.resolve`, `conflict.use-side`, `settings.open`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_open_in_merge_tool__e2e_picks_not_saved_are_asked_about_and_stay`,
  `conflicts.rs::conflict_open_in_merge_tool__e2e_what_the_tool_saves_after_the_question_is_staged`,
  `conflicts.rs::conflict_open_in_merge_tool__e2e_asks_nothing_without_picks_to_lose`,
  `ctrlgit-core/tests/test_conflict_ops.rs::merge_tool_gets_base_ours_and_theirs_and_is_waited_for`,
  `ctrlgit-core/tests/test_conflict_ops.rs::a_missing_merge_tool_is_reported_with_where_to_choose_another`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_external_merge_tool_resolves_the_file_when_it_closes`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_settings_choose_a_merge_tool_preset`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_a_merge_tool_closing_frees_only_its_own_file`,
  `ctrlgit-ui/src/modals/command_palette.rs::switched_off_features_and_missing_tools_say_why`,
  `ctrlgit-ui/src/app/e2e_tests/window_thread.rs::conflict_open_in_merge_tool__e2e_the_tool_closing_stages_off_the_window_thread`.

Acceptance:

- [ ] With a line picked and not saved, **Open in <tool>** asks **Picks Not Saved**; **Cancel** starts nothing, and a
      tool closed without saving leaves the picks and the conflict. Without picks the tool starts at once.
- [ ] With a tool command that writes a resolved file and exits, *Git: Open Conflict in External Merge Tool* stages the
      file and the status bar says *Resolved '<path>' in <tool>*.
- [ ] The tool closing starts no git process and reads no file on the window's thread.
- [ ] A tool that exits leaving the markers leaves the file unmerged, with *<tool> closed; '<path>' still has conflict
      markers*.
- [ ] The tool gets the base, the current and the incoming versions as three files.
- [ ] With no tool found, the command is dimmed with "No merge tool found: choose one in Settings → External Tools".
- [ ] A conflict of symbolic links is refused before any tool starts.

### `conflict.rerere-run` — Apply the recorded resolutions

Runs git's rerere on the files in conflict, so the resolutions recorded for the same conflicts earlier are written
again.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::rerere_run(root) -> AppResult<String>`; the state line from
  `ops::get_rerere_info(root) -> RerereInfo` (`rerere.enabled`, the count of `rr-cache`, the files of `MERGE_RR`).
- **Implemented in**: the `PaletteCommand::RerereRun` arm (`crates/ctrlgit-ui/src/app/actions.rs`); the line *rerere:
  active (N cached)* and *• N files recorded* of the operation panel (`inspector/operation_panel.rs`).
- **Entry points**: the command palette only.
- **Commands**: `PaletteCommand::RerereRun`
- **Offered when**: files are in conflict.
- **Plan**: `git rerere`.
- **Thread**: background (`run_git_action_async`, cancellable); the panel's line is read in the background too
  (`operation.panel`).
- **Danger**: None: git writes only the resolutions it recorded, and stages them only with `rerere.autoUpdate`.
- **Undo**: not by `undo.undo`; `conflict.restart` puts the markers back.
- **After**: *Applying rerere recorded resolutions completed*.
- **Refuses**: palette: "No conflicts to resolve"; "Rerere failed: …".
- **Uses**: `conflict.rerere-toggle`, `conflict.restart`.
- **Tested by**: `ctrlgit-core/src/ops/rerere_and_lfs_tests.rs::test_rerere_and_lfs_queries`,
  `ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_muted_branches_and_rerere_info`,
  `ctrlgit-ui/src/app/e2e_tests/window_thread.rs::operation_panel__e2e_the_rerere_line_is_read_off_the_window_thread`.

Acceptance:

- [ ] With `rerere.enabled=true` and a conflict resolved and committed once, the same conflict met again is written
      resolved by *Git: Apply Recorded Conflict Resolutions (rerere)*.
- [ ] With rerere enabled, the operation panel shows *rerere: active (N cached)*, N the folders of `rr-cache`.
- [ ] With no conflict, the command is dimmed with "No conflicts to resolve".

### `conflict.rerere-toggle` — Turn the reuse of recorded resolutions on or off

Flips `rerere.enabled` in the repository's git config.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::rerere_set_enabled(root, enabled) -> AppResult<()>`, after
  `ops::get_rerere_info(root).enabled`.
- **Implemented in**: the `PaletteCommand::RerereToggle` arm (`crates/ctrlgit-ui/src/app/actions.rs`), a queued job
  (*Toggling rerere*).
- **Entry points**: the command palette only.
- **Commands**: `PaletteCommand::RerereToggle`
- **Offered when**: a repository is open.
- **Reads**: `rerere.enabled` (unset: whether `rr-cache` exists), in the job.
- **Plan**: `git config rerere.enabled true` or `git config rerere.enabled false`.
- **Thread**: background, a queued job.
- **Danger**: None.
- **Undo**: the same command again.
- **After**: *Git rerere enabled* or *Git rerere disabled*.
- **Refuses**: "Open a repository first"; "Failed to toggle rerere: …".
- **Uses**: `conflict.rerere-run`.
- **Tested by**: *none* (no test runs the command;
  `ctrlgit-core/src/ops/rerere_and_lfs_tests.rs::test_rerere_and_lfs_queries` reads the state).
- **Differs**: the palette shows no On / Off beside it (`PaletteCommand::state`,
  `crates/ctrlgit-ui/src/modals/command_palette.rs:1248`, has no `RerereToggle` arm), which the `feature-completeness`
  skill wants for a toggle; and no Settings row shows or sets it.

Acceptance:

- [ ] With `rerere.enabled` unset and no `rr-cache`, the command writes `rerere.enabled=true` and says *Git rerere
      enabled*.
- [ ] Run again, it writes `rerere.enabled=false` and says *Git rerere disabled*.
- [ ] The palette shows the toggle's state beside *Git: Toggle Reuse of Recorded Resolutions (rerere.enabled)* (fails
      today).

### `conflict.resolve-with-ai` — Resolve the conflicts with the AI

Sends the conflicts still open in the file in the merge tool to the AI provider chosen in Settings, after saying what
goes where, and puts its answers in the Output for review; nothing is saved. Up to 100 KB
of a file goes by default (*Text Sent, at Most*, 20 to 500 KB; `AI_CONFLICT_KB_RANGE`), in requests of about 20 KB
one after the other (`CONFLICT_BATCH_BYTES`), each with 180 seconds by default (60 to 1800 seconds).

- **Kind**: Operation
- **Function**: `ctrlgit_core::ai::prepare_conflicts(config, request) -> AppResult<AiConflictSend>` (what goes, what
  stays, in batches), then `ctrlgit_core::ai::resolve_conflicts_with_ai(config, send, cancel, progress)`.
- **Implemented in**: `CtrlGitApp::confirm_conflicts_for_ai`, `send_conflicts_to_ai`, `take_ai_conflicts_answer`,
  `stop_ai_turned_off` (`crates/ctrlgit-ui/src/app/conflicts.rs`), `PromptModal::ResolveWithAi`.
- **Entry points**: **Auto-resolve with AI** in the merge tool; *Ask again…* on one answered conflict.
- **Offered when**: AI and its conflicts feature are on, and the file is not one a tool writes.
- **Asks**: **Resolve with AI** (`ai.confirm-send`): "Send N conflict(s) of '<path>' to <who>?", whether it leaves this
  computer ("… will leave this computer. Do this only if this file may be sent there." or "… go to the model on this
  computer."), the conflicts that stay ("Conflict N stays on this computer: it holds what looks like <kind>.") and the
  doubtful ones ("Conflict N may hold a password or a key: look at it before sending."), "The answer goes in the Output
  for you to review: nothing is saved."; *Show exactly what is sent*; **Cancel** or **Send to AI**. Not asked when
  *Ask before sending* is off and nothing is doubtful or withheld.
- **Reads**: nothing from git: the two sides, the base and five lines around each open conflict, from the merge tool;
  the instructions of Settings for all repositories and for this one.
- **Plan**: no git command; at most 100 KB by default (`conflict_max_kb`, 20 to 500), in requests of about 20,000 bytes,
  each answer at most 8,000 tokens, a temperature of at most 0.2, a timeout of 180 s by default.
  The model is **Model for Conflicts** (`conflict_model`), or when it is empty **Model Identifier** (`model`), sent
  as it is (`ai.provider`); with neither, an API that wants a model refuses before anything goes ("AI resolution not
  started: No model is chosen for …").
- **Thread**: background: what goes is prepared on a thread (the program that answers is looked for there), and
  goes to the one it was prepared for, with the settings of then; the request on a thread of its own,
  cancellable (*Cancel request*, or closing the file).
- **Danger**: Confirm, because the file's text leaves this computer for a provider not on it: asked by default.
- **Undo**: nothing is saved: **Discard** brings a conflict back, **Reset** takes all the answers out.
- **After**: *Asking <who> about '<path>'...*, then *The AI resolved N of M conflict(s) in '<path>': review them in
  the Output*; the answers on lines marked **AI**, with the confidence and what CtrlGit's own checks found.
- **Refuses**: "AI is off: turn it on in Settings → AI Assistant"; "Auto-resolve with AI is off: turn it on in Settings
  → AI Assistant"; "<name> is written by a tool: take one side and let the tool write it again"; "AI resolution not
  started: …", among them "'<path>' looks like <kind>: it stays on this computer. Nothing was sent." and "The conflicts
  of '<path>' hold what looks like <kind>: they stay on this computer. Nothing was sent."; "AI resolution failed: …";
  "'<path>' was being saved or replaced when the AI answered: its answer was left out";
  "The request to the AI was cancelled"; "Nothing was sent: <off>"; "Nothing was sent: the conflicts of '<path>' changed meanwhile" (while they were prepared); "AI resolution stopped, the rest was not sent:
  <off>".
- **Settings**: `ctrlgit.ai` (its `conflicts`, `conflict_model`, `conflict_instructions`, `conflict_max_kb`,
  `conflict_timeout_seconds`, `ask_before_sending`), `ctrlgit.ai.repositoryInstructions`; the provider is the `ai.`
  cards'.
- **Uses**: `ai.confirm-send`, `conflict.resolve`, `conflict.save`.
- **Tested by**: `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve_with_ai__e2e_what_was_prepared_goes_to_the_one_it_was_prepared_for`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::conflict_resolve_with_ai__e2e_another_file_is_asked_for_while_one_is_prepared`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal`,
  `ctrlgit-core/src/ai.rs::conflict_resolve_with_ai__conflicts_take_their_own_model_or_that_of_commit_messages`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_conflict_instructions_of_the_settings_reach_the_ai_for_their_repository`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_turning_the_ai_off_stops_a_conflict_resolution_under_way`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/ai.rs::the_ai_gets_only_the_conflicts_still_open_with_the_lines_around_them`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/ai.rs::a_file_written_by_a_tool_is_not_for_the_ai`,
  `ctrlgit-ui/src/inspector/conflict_merge/tests/ai.rs::the_checks_lower_what_the_ai_says_and_keep_what_it_said`.
- **Differs**: no palette command resolves the open file's conflicts with the AI, though it has a target without the
  mouse (the file in the merge tool, as the side commands have): the only `AI:` command is the commit message
  (`crates/ctrlgit-ui/src/modals/command_palette.rs:857`), against `feature-completeness` rule 1.

Acceptance:

- [ ] **Auto-resolve with AI** opens **Resolve with AI**; nothing reaches the provider before **Send to AI**, and
      **Cancel** sends nothing.
- [ ] The text sent has only the conflicts still open, each with its sides, its base and five lines around it.
- [ ] The answers go in the Output on lines marked **AI**; the file on disk is unchanged until **Save and mark
      resolved**.
- [ ] A lockfile in conflict is refused with "<name> is written by a tool: take one side and let the tool write it
      again".
- [ ] Turning AI off in Settings while a request runs stops it with "AI resolution stopped, the rest was not sent:
      …".
- [ ] Another provider chosen in Settings after the click gets nothing: what was prepared goes to the one it was prepared
      for, the one the confirmation names.
- [ ] The repository's *Conflict Instructions* are in the text sent for that repository only.

### `conflict.whole-sides` — Conflicts with each side whole

Works each conflict out again from the file's three versions so that it holds each side whole, as `git merge-file
--diff3` would, instead of the lines both sides share being moved out of it.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::conflict_text::widen_conflicts` (`crates/ctrlgit-core/src/conflict_text.rs`), called by
  `get_conflict_versions`; it returns nothing when it cannot be sure.
- **Implemented in**: the read of `conflict.resolve`.
- **Tested by**: `ctrlgit-core/tests/test_conflict_ops.rs::whole_conflicts_agree_with_git_on_random_merges`,
  `ctrlgit-core/tests/test_conflict_ops.rs::a_long_shared_stretch_does_not_split_two_functions_added_together`,
  `ctrlgit-core/tests/test_conflict_ops.rs::a_file_edited_after_git_wrote_its_conflict_keeps_what_was_edited`,
  `ctrlgit-core/tests/test_conflict_ops.rs::whole_conflicts_do_not_depend_on_the_conflict_style_configured`.

Rules of its result:

- Inputs: the base, the current and the incoming versions, and the working file as git wrote it.
- Output: the conflicts with each side whole, or nothing, in which case the merge tool shows what git wrote.
- Invariant: resolving every conflict with A gives A's merge as `git merge-file --diff3` would; the same for B.
- Nothing when the working file was edited since git wrote it, or when the result would not be the same merge.
- Example: two functions added at the same place → one conflict holding each function with its closing `}`, so that
  keeping both keeps both braces.

Acceptance:

- [ ] On random merges, the conflicts agree with `git merge-file --diff3` whatever `merge.conflictStyle` says.
- [ ] Two functions added at the same place, taken both, give two closing braces.
- [ ] A file edited after git wrote its conflict is shown as it is on disk.
