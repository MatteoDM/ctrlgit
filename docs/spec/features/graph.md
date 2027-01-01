# Commit graph

The commit graph in the middle of the window: how its lanes are routed, what each row and chip shows, how commits are
selected, its columns and splitters, the authors' avatars, loading more history, finding commits, and what the graph
shows (a path, first parents, one branch, the branches, tags and stashes not hidden). The actions the graph's menus
start (checkout, cherry-pick, reset, rebase, stash, …) are cards of their own areas, named here by identifier. The
guide describes it in [§2 Commit Graph & Navigation](../../USER_GUIDE.md#2-commit-graph--navigation) and
[§18 Reference Solo, Hide & Eye Toggles](../../USER_GUIDE.md#18-reference-solo-hide--eye-toggles); downloading the
avatars and a commit on its hosting service are in [forge.md](forge.md).

### `graph.show` — The commit graph

The list of commits drawn with lanes, newest first, with the WIP row on top, so the user sees the history of every
branch at once and picks a commit to look at.

- **Kind**: View
- **Function**: `crate::graph::canvas::render_graph_canvas(ui, state: &mut GraphCanvasState, repo: &RepoState,
  selected_hashes, _branch_label_colors, keyboard: bool, wip_message) -> Option<GraphAction>`
  (`crates/ctrlgit-ui/src/graph/canvas.rs`); the history is read by `ctrlgit_core::repo::assemble_repo_state`
  (`crates/ctrlgit-core/src/repo.rs`), in-process by `graph_walk_inproc` / `LogWalk::start_with`
  (`git/inproc_state.rs`).
- **Implemented in**: `CtrlGitApp::render_graph_center` (`crates/ctrlgit-ui/src/app/graph_tab.rs`), which draws the
  banners, the canvas, and answers each `GraphAction`; the solo and hidden-refs banners in `app.rs`.
- **Entry points**: the **Graph** tab of the top bar; the palette's *View: Show the Graph* (`PaletteCommand::ShowGraph`,
  an `app.` command).
- **Offered when**: a repository is open.
- **Reads**: the refs and the first page of history (`graph.load-more`), on every refresh (`repo.refresh`).
- **Plan**: in-process (gix) walk from `refs/heads/*`, `refs/remotes/*`, `refs/tags/*`, `HEAD` and the stashes, in
  git's default order (committer date, newest first), then children put before their parents. When gix cannot answer
  (a path or message filter), git:
  `git log -z --encoding=UTF-8 --max-count=<n> --format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1f%b --branches --remotes
  --tags --ignore-missing HEAD --stdin` with the stash hashes on standard input (`GIT_OPTIONAL_LOCKS=0`).
- **Encodings**: a row's text is what `git log --encoding=UTF-8` gives, whatever `i18n.logOutputEncoding` says
  (`git::commit_text`). A commit whose `encoding` header (looked for among all the headers, as git does) names
  ISO-8859-1 (`ISO-8859-1`, `ISO8859-1`, `ISO_8859-1`, `LATIN1`, `LATIN-1`, any case) is decoded in process, a byte
  per character as iconv does (0x80–0x9F are the C1 controls, not windows-1252's characters), author, email and
  message alike. Any other encoding, an empty name, or a NUL in a Latin-1 commit: git converts those commits alone,
  `git log --no-walk --stdin -z --encoding=UTF-8 --format=<the same>` once per page with their ids, and the walk goes
  on in process.
- **Scrolled down**, the commits in view stay where they are when others come above them (`repo.refresh`).
- **Thread**: *background*: the read, the lane layout and the row index run on the refresh thread
  (`ctrlgit-bg-refresh`, `app/refresh.rs`); an answer of an older refresh is dropped; it cannot be cancelled. The
  canvas draws only the rows in view; signature checks and avatars are asked only for the rows drawn and answered on
  threads. No git and no file read per frame.
- **After**: rows:
  - the **WIP row** (only with working changes): a dashed hollow circle, a green `+N` badge and
    *// WIP: Uncommitted changes (1 file modified)* (or the title typed in the commit box); a click opens
    `changes.show`;
  - a **commit row**: the chips (`graph.ref-labels`), the node (`graph.avatars`), the signature lock (*Verified*,
    *Signed*, *Unverified*), the subject with the description after it in a dimmer colour, Author, Date and the
    7-character SHA (`graph.columns`).
  Above the graph, in this order: solo (`graph.solo`), hidden refs (`graph.hide-ref`), then the git check, what could
  not be read (`repo.unread-part`), the operation, hooks and bisect banners, the path filter (`graph.path-filter`) and first-parent (`graph.first-parent`)
  banners.
- **Refuses**: with a history that can't be read, *Can't read the history* and why (`repo.unread-part`); with nothing to list: *No commits to show* and *A new repository gets its first commit once files are
  added to its folder. A search, a path filter or hidden branches can also leave nothing to list.*
- **Uses**: `repo.unread-part`, `graph.lanes`, `graph.ref-labels`, `graph.select-commit`, `graph.columns`, `graph.avatars`,
  `graph.load-more`, `graph.commit-menu`, `ci.status`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__a_view_past_the_rows_read_is_told`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_commits_in_view_that_are_gone_are_looked_for_once`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_scrolled_without_end_the_graph_is_read_once_more_only`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_a_view_scrolled_while_it_is_read_stays`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_a_few_rows_short_of_the_view_a_page_is_read`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__of_two_places_the_one_that_is_gone_does_not_lose_the_other`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_commits_that_come_leave_the_view_near_the_end_of_the_rows`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_a_view_a_reset_brought_to_the_top_shows_what_comes`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_a_view_a_squash_brought_to_the_top_shows_what_comes`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_at_the_top_of_another_view_what_comes_is_seen`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_the_view_is_held_by_a_commit_under_one_rewritten`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_more_commits_than_the_rows_below_the_view_leave_it_too`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_the_view_is_held_through_moves_of_every_kind`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_show__e2e_commits_that_come_leave_those_in_view_where_they_are`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_an_empty_graph_says_why`,
  `e2e_tests/graph.rs::e2e_graph_selects_a_commit_row`,
  `e2e_tests/graph.rs::e2e_signed_commit_displays_verified_badge_in_graph_and_details`,
  `crates/ctrlgit-ui/src/graph/canvas.rs::wip_summary_tests::the_wip_row_tells_files_from_submodules_with_work_inside`,
  `e2e_tests/changes.rs::e2e_lists_show_the_title_and_the_rest_of_the_message_after_it`,
  `crates/ctrlgit-core/tests/history_pages.rs::pages_give_the_rows_of_a_full_read_in_process_and_with_git`,
  `crates/ctrlgit-core/tests/inproc_vs_cli.rs::graph_show__a_latin1_commit_reads_in_process_as_git_log_reencodes_it`,
  `inproc_vs_cli.rs::graph_show__a_commit_in_an_encoding_not_decoded_here_is_left_to_git`,
  `history_pages.rs::graph_show__rows_are_utf8_whatever_i18n_log_output_encoding_says`,
  `history_pages.rs::graph_show__the_graph_of_a_sha256_repository_is_what_git_log_gives`,
  `crates/ctrlgit-core/src/git/commit_text.rs::graph_show__latin1_bytes_0x80_to_0x9f_are_the_c1_controls_as_iconv_gives_them`,
  `commit_text.rs::graph_show__the_encoding_header_is_found_as_git_finds_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph_shown.rs::graph_show__the_graph_drawn_is_the_one_git_gives`,
  `graph_shown.rs::graph_show__a_clone_completed_and_dates_before_1970_are_drawn_as_git_gives_them`,
  `graph_shown.rs::graph_show__the_whole_proof_of_the_graph` (by hand),
  `history_pages.rs::graph_show__a_commit_dated_before_1970_is_where_git_log_puts_it`,
  `e2e_tests/scrolling.rs::graph_show__a_shorter_list_is_in_view_from_its_first_frame`,
  `e2e_tests/scrolling.rs::graph_show__commits_stay_where_they_are_as_the_changes_go_near_the_end`,
  `e2e_tests/scrolling.rs::graph_show__a_tab_is_not_drawn_where_another_was_scrolled`.

Acceptance:

- [ ] Scrolled to the 60th commit, three commits made in a terminal leave it at the top of the view, as far into its row; at
      the top of the graph they are seen.
- [ ] With 1 modified file the WIP row reads *// WIP: Uncommitted changes (1 file modified)*; with 2 files and 2
      submodules with work inside, *2 files modified, 2 submodules with changes inside*.
- [ ] A repository without changes has no WIP row; the first row is `HEAD`'s commit.
- [ ] A repository whose refs all lead to nothing to list shows *No commits to show*.
- [ ] A commit signed with a trusted key shows the lock with *Verified*.
- [ ] Opening a repository runs no `git log` when in-process reads are on and no filter is set.
- [ ] The rows of the graph are the same whether read in-process or with `git log` (same hashes, same order).
- [ ] A commit dated before 1970 is above all the others, as in `git log`, whoever reads.
- [ ] Scrolled down 300 rows, one branch shown alone with 12 commits has them in view in the first frame.
- [ ] A commit with `encoding ISO-8859-1` (or `latin-1` after another header) reads in process as `git log` shows it:
      *Cafè crème* and the C1 controls of 0x80, 0x92, 0x9F; no git runs.
- [ ] Commits in Shift_JIS, ISO-8859-2, cp1252, an unknown or empty encoding, or Latin-1 with a NUL read as `git log`
      gives them, with one `git log --no-walk --stdin` for all of them.
- [ ] With `i18n.logOutputEncoding=ISO-8859-1` the rows, the search, a commit's details, a file's history, the rebase
      plan and the authors read with git are UTF-8.
- [ ] The graph of a SHA-256 repository is what `git log` gives, whole and in pages.

### `graph.lanes` — Lane routing

Gives each loaded commit a lane (column), a colour and the lines that join it to its parents, from the rows alone, so
that the graph can be drawn and extended page by page.

- **Kind**: Derivation
- **Function**: `crate::graph::lanes::GraphLayout::next(&mut self, hash: &str, parents: &[String], is_stash: bool)
  -> GraphRowLayout`, `GraphLayout::next_working_tree(&mut self, parents)`, and
  `GraphLanes::lay_out_with_options(rows, head, has_wip, stash_hashes, LaneOptions)` / `GraphLanes::extend`
  (`crates/ctrlgit-ui/src/graph/lanes.rs`); compact storage in `graph/lane_store.rs`; layouts made off the window's
  thread in `graph/full_layout.rs`.
- **Implemented in**: `GraphCanvasState::update_cache` (`graph/canvas.rs`); `read_ahead` and `lay_out_page`
  (`app/refresh.rs`).
- **Thread**: a full read is laid out on the refresh thread, a page of more history on the history thread, with every row
  again when it brings the `HEAD` the WIP row waits for; the canvas takes a layout only of its own rows, one by one, from
  its own inputs (`LayoutInputs`, `PageLayout::continues`). When only the WIP row comes or goes the rows are laid out again on
  `ctrlgit-bg-lines` (`LinesUnderWay`): meanwhile the graph is drawn as it was, without that row, or with it saying *No
  changes*, and the files changed are listed at once. Changes that go back, or a history that moves, stop it; pages that come
  meanwhile are added. So are the lines of a stash kept of a list that can't be read, when the history moves and has its
  commit; the rows put back as a search is left with a history that can't be read are laid out on the refresh thread. The
  window's thread lays out only the list of a search (dots, no line), and lines where a thread fails.
- **Uses**: `graph.show`, `graph.load-more`, `graph.first-parent`, `graph.path-filter`, `graph.filter-search`.
- **Tested by**: `crates/ctrlgit-ui/src/graph/lanes.rs::test_merge_and_convergence`,
  `graph/lanes.rs::a_first_parent_history_draws_its_merges_without_a_lane_for_what_they_merged`,
  `graph/lanes.rs::the_commits_a_search_found_are_dots_in_one_lane_without_lines`,
  `graph/lanes.rs::the_working_tree_line_is_dashed_down_to_head_in_its_lane_colour`,
  `graph/lanes.rs::rows_appended_in_pages_get_the_layouts_of_laying_out_all_at_once`,
  `graph/lane_store.rs::every_row_is_rebuilt_as_laid_out_whatever_the_history_and_options`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph_shown.rs::graph_lanes__a_line_lost_or_led_elsewhere_is_seen`,
  `graph_shown.rs::graph_lanes__the_proof_sees_every_fault`,
  `graph/full_layout.rs::graph_lanes__the_row_of_the_changes_comes_and_goes_laid_out_on_a_thread`,
  `graph/full_layout.rs::graph_lanes__pages_that_come_meanwhile_are_laid_out_too`,
  `graph/full_layout.rs::graph_lanes__the_stashes_kept_are_followed_by_a_thread`,
  `e2e_tests/unread.rs::graph_lanes__e2e_with_the_stashes_unread_a_thread_lays_out_a_history_that_moves`,
  `e2e_tests/unread.rs::graph_filter_search__e2e_left_with_the_history_unread_a_thread_lays_out_the_graph`,
  `graph/full_layout.rs::graph_lanes__lines_no_thread_gives_are_laid_out_here`,
  `graph/full_layout.rs::graph_lanes__lines_let_go_of_are_not_gone_on_with`,
  `e2e_tests/kept_rows.rs::graph_lanes__e2e_the_row_of_the_changes_comes_and_goes_with_the_window_free`,
  `graph/full_layout.rs::graph_lanes__the_line_of_the_changes_follows_head_laid_out_on_a_thread`,
  `graph/full_layout.rs::graph_lanes__lines_to_a_head_that_moved_on_are_not_drawn`,
  `graph/full_layout.rs::graph_lanes__a_page_goes_on_from_the_lines_drawn`,
  `graph/full_layout.rs::graph_lanes__a_page_of_rows_not_drawn_yet_goes_on_from_theirs`,
  `graph/full_layout.rs::graph_lanes__a_page_of_rows_that_went_holds_nothing_back`,
  `graph/full_layout.rs::graph_lanes__the_lines_laid_out_wake_the_window`,
  `graph/full_layout.rs::graph_lanes__a_way_to_a_commit_counts_the_rows_drawn`,
  `graph/full_layout.rs::repo_switch_tab__the_lines_of_a_tab_go_with_its_rows`,
  `kept_rows.rs::graph_lanes__e2e_the_row_that_comes_on_the_way_to_a_commit_does_not_move_its_end`,
  `kept_rows.rs::graph_lanes__e2e_the_page_that_brings_head_leaves_the_window_free`.

Rules of its result:

- **Input**: the rows in display order (children before parents), each with its parents (first parent first); `HEAD`;
  whether there is a WIP row; the stashes drawn (hidden ones left out); `LaneOptions { path_filtered, first_parent,
  search_results }`.
- **Output**: per row, `GraphRowLayout { col, color, is_merge, top, bottom }`; each line is
  `GraphLine { from, to, color, is_dashed, is_stash }`.
- **Open lanes**: each open lane waits for one hash. A commit takes the leftmost lane waiting for it; every other lane
  waiting for it converges into it (a top line from that lane to the commit's) and is freed; every other open lane
  passes straight through.
- **New tip**: a commit no lane waits for takes the first free lane (a hole left by a freed lane), else a new lane on
  the right. Trailing empty lanes are trimmed after each row; there is no other compaction and no maximum.
- **Parents**: the first parent continues in the same lane, with the same colour. Each other parent of a merge reuses
  a lane already waiting for it, or takes a new one, with a bottom line from the commit to that lane.
- **Colour**: given when a lane is taken (a counter), kept along the first-parent chain; the theme draws lane colour
  `n` as `LANES[n % 16]`. Colour follows the lane, not the branch.
- **Merge**: `is_merge = parents.len() > 1 && !is_stash`, in every mode.
- **Stash**: only its first parent is linked; its lines are dashed and drawn purple.
- **WIP row**: laid out as `WORKTREE` with parent `HEAD`; its lines are dashed in its colour down to `HEAD`, which
  keeps that colour. When `HEAD` is not loaded, the WIP row has no line; once a later page brings `HEAD`, everything
  is laid out again. A commit above `HEAD` takes the colours of every row below by one, so the lines without the WIP row
  are not those with it: all of them are laid out again when it comes or goes.
- **Path filter**: every line is dashed.
- **First-parent**: parents after the first are never linked; a merge is still a merge, with no line to what it merged.
- **Search results** (the funnel): no parent is linked; every row is lane 0, colour 0, without lines, the WIP row too.
- **Pages**: parents not loaded keep their lane open down to the last row; appending a page continues from the saved
  state and gives exactly the layouts of laying out all rows at once.
- **Storage**: each row is kept as its difference from a prediction, with a checkpoint every 128 rows; the rows in view
  are rebuilt with 24 rows of margin; a row that would not come back identical is stored whole.

Worked examples:

| Rows (hash[parents]) | Options | Result |
| --- | --- | --- |
| m1[c2,f1], c2[c1], f1[c1], c1[] | none | m1 col 0, merge, 2 bottom lines, the second from 0 to 1; c2 col 0; f1 col 1; c1 col 0 with a top line from 1 to 0 |
| m[b,f1], b[a], a[] | first-parent | every col 0; m is a merge with 1 bottom line; 1 lane |
| m[b,f1], b[a], a[] | none | 2 lanes |
| p2[x2], p1[x1], m[x3,x4], c2[c1], c1[] | search results | every row (col 0, colour 0), no lines; m still a merge; 1 lane (more than 3 without the option) |
| t1[c1], c2[c1], c1[], HEAD = c2, WIP | none | the WIP line is dashed, passes t1 dashed, enters c2 in the WIP colour; c2's own bottom line is solid |

Acceptance:

- [ ] A merge `m1[c2,f1]` over `c2[c1]`, `f1[c1]` puts `f1` in lane 1 and joins it back into lane 0 at `c1`.
- [ ] Laying out a history in pages of any size gives the same layouts as laying it out at once.
- [ ] With first-parent on, `m[b,f1]`, `b[a]`, `a[]` needs 1 lane; without, 2.
- [ ] With search results, every row is in lane 0 with no line.
- [ ] Under a path filter every line is dashed.
- [ ] A stash's lines are dashed and link only its first parent.
- [ ] With `refs/stash` damaged and a commit made, or a search closed with `packed-refs` damaged, the window lays out no line
      itself; a stash's lines are still dashed.
- [ ] The first change of a clean tree, and the last one that goes, lay out no line on the window's thread: the files are
      listed in that frame, and the commits in view and the selection stay where they are as the WIP row comes or goes.

### `graph.ref-labels` — Branch / Tag column and its chips

Shows a commit's branches and tags as one chip and a `+N` counter in the Branch / Tag column, joined by a line in the
lane's colour to the commit, so that many names do not push the message away.

- **Kind**: View
- **Function**: `commit_ref_labels`, `fit_ref_cell`, `ref_label_chip`, `ref_counter_chip`, `paint_ref_cell`,
  `expanded_ref_labels`, `ExpandedRefs::stays_open` (`crates/ctrlgit-ui/src/graph/canvas.rs`).
- **Implemented in**: `render_graph_canvas` (`graph/canvas.rs`); the chips' menus are `local_branch_menu`,
  `remote_branch_menu`, `tag_menu`, `remote_tag_menu`, `head_menu`.
- **Entry points**: the chips of a row; the pointer on a commit's chips opens the list of all of them; right-click the
  column headers, **Branch / Tag**; *Settings → Graph View → Show Branch / Tag Column*; double-click the column's edge.
- **After**: one chip per commit, in this order: the checked-out branch or a detached `HEAD` (check mark), the other
  local branches, remote branches, tags, tags only on a remote (dashed border), other worktrees (*wt: name*). A local
  branch whose upstream is on the same commit shows a cloud in its chip instead of a second chip. `+N` says how many
  more. Narrowed, the name is shortened with "…" (the counter keeps its room), then only its icon, then only the count.
  On a chip: click selects the commit (`graph.select-commit`); double-click checks out a local branch, a remote branch
  or a tag (`branch.checkout`, `tag.` area); right-click opens the branch, tag or HEAD menu (*Create Branch Here…*,
  *Create Tag Here…* on a detached `HEAD`); dragging a branch chip onto another branch offers merge, rebase, push or
  compare (`branch.` drag and drop); a click on a tag only on a remote brings it back (`tag.` area).
  The list of a commit's labels opens over its cell when the pointer is on the cell and the cell has more than one
  label or a shortened one; it stays open while the pointer is on it or the menu of one of its labels is open, and it
  is the only one open: the pointer on another commit's labels closes it, whatever other menu is open (a commit's).
  It opens under the open menus; a name longer than the list (`MAX_EXPANDED_REF_WIDTH`, 420 points at a 13-point
  interface font, in proportion with it) is shortened there and whole in its tooltip.
- **Settings**: `ctrlgit.graph.showRefs` (default on; off, the chips go before the message, in up to 40 % of its
  room); `ctrlgit.graph.refsWidth` (default 170, 30 to 600; double-click on the edge toggles 30 and 170).
- **Uses**: `graph.columns`, `graph.hide-ref` (a hidden branch has no chip, except the one checked out),
  `graph.solo` (only the soloed refs have chips), `app.context-menus` (the menus of a commit and of its labels).
- **Tested by**: `crates/ctrlgit-ui/src/graph/canvas.rs::a_narrowing_cell_shortens_the_label_then_shows_its_icon_then_the_count`,
  `graph/canvas.rs::a_commit_lists_the_checked_out_branch_first_and_folds_its_upstream_into_it`,
  `graph/canvas.rs::a_detached_head_commit_shows_head_label_first`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_branch_tag_column_shows_the_first_label_and_opens_every_label_on_hover`,
  `e2e_tests/branches.rs::e2e_a_collapsed_branch_tag_column_still_shows_that_a_commit_has_labels`,
  `e2e_tests/branches.rs::e2e_hiding_the_branch_tag_column_puts_the_labels_before_the_message`,
  `e2e_tests/menus.rs::graph_ref_labels__with_the_commit_menu_open_a_second_cut_label_opens_once_and_stays`.

Acceptance:

- [ ] `main` (checked out), `topic` and a tag on one commit show the chip of `main` and *2 more labels*; the pointer
      on it lists `topic` too.
- [ ] `main` with `origin/main` on the same commit shows one chip with a cloud, no `origin/main` chip.
- [ ] A detached `HEAD` shows a `HEAD` chip first; its right-click menu has *Create Branch Here…* and *Create Tag
      Here...*.
- [ ] Narrowed to 22 px, a commit with three labels shows only its count; with one label, its icon.
- [ ] Unticking *Branch / Tag* in the headers' menu sets `ctrlgit.graph.showRefs` to false, removes the header
      *BRANCH / TAG* and draws the chip left of the subject.
- [ ] A stash on a commit gives no `stash@{0}` chip.
- [ ] With a commit's menu open, the pointer moved from one shortened label to another closes the first list and
      opens the second once: frame by frame, each name is either shortened or whole, never both in turn, and the
      window asks for no more frames once the pointer stops.

### `graph.select-commit` — Select commits

Selects one commit to see it in the inspector, several to see what they bring together, or two to compare them.

- **Kind**: View
- **Function**: `history_range(rows, anchor, end)` and `selected_rows(hash_to_idx, rows, selected)` (the selected
  commits in the graph's order, newest first; `graph/canvas.rs`); the keys in `render_graph_canvas`.
- **Implemented in**: `CtrlGitApp::select_commit_in_graph` / `select_commit_internal` and
  `update_commit_selection_details` (`crates/ctrlgit-ui/src/app.rs`); the `GraphAction::SelectCommit`,
  `ToggleSelectCommit`, `SelectRange` and `OpenCommitDiff` arms (`app/graph_tab.rs`); `replacements`
  (`app/refresh.rs`) for a selection whose row went away.
- **Entry points**: click a row or its node; `Ctrl+Click` (`⌘`-click on macOS) adds or removes a commit; `Shift+Click`
  selects a range from the last commit clicked; `↑`/`↓` one row, `PageUp`/`PageDown` one view, `Home`/`End` the first
  and last loaded rows, `Shift+↑`/`Shift+↓` a range, `Enter` opens the selected commit's first file; double-click
  opens the commit's first file.
- **Offered when**: the keys work when no dialog is on top, no text field has the keys, no popup is open and no other
  modifier is held.
- **Reads**: the commit's details on a thread (`diff.show`); with two or more, the files between them
  (`get_compare_files`) on a thread.
- **Thread**: *window* for the selection itself (no git); the reads it starts are *background*.
- **After**: a click, a double click and the menu are of the commit whose row was pressed, wherever the graph has moved
  it when the button is released (`list_row::of`); of none when it has gone.
  One commit: its message, files and diff in the inspector. Two: *Comparing 2 Commits*, from the older row
  to the newer (`git diff older newer`). More: *N Commits Selected*, from the first parent of the oldest to the
  newest. A range keeps only the commits in the history of the newer of the two; when the older is not in it, only
  the two. Row 0 with a WIP row opens the working changes. When the selected row goes away: a reworded, amended or
  rebased commit stays selected in its new version (same date, author and email); a dropped commit or stash gives
  the selection to the row now in its place, for several selected and dropped together the place of the first, also when
  a refresh reads the repository between one drop and the next; otherwise nothing is selected. The graph does not
  scroll.
- **Uses**: `diff.show`, `compare.two-commits`, `graph.load-more` (a commit not loaded yet), `graph.lane-scroll`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/rewrite.rs::graph_select_commit__a_stage_in_a_stopped_rebase_still_follows_the_commit`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_select_commit__e2e_a_click_is_on_the_commit_pressed_though_the_graph_moves`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_select_commit__e2e_two_clicks_on_two_commits_open_no_file`,
  `crates/ctrlgit-ui/src/graph/canvas.rs::a_shift_click_range_keeps_only_the_history_of_the_newer_commit`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_shift_click_selects_the_history_and_ctrl_click_compares_any_two_commits`,
  `e2e_tests/graph.rs::e2e_shift_arrows_select_a_range_and_enter_opens_the_commit`,
  `e2e_tests/graph.rs::e2e_end_selects_the_last_row_loaded`,
  `e2e_tests/graph.rs::e2e_a_reworded_commit_stays_selected_in_its_new_version`,
  `crates/ctrlgit-ui/src/app/refresh.rs::tests::a_vanished_selection_goes_to_the_new_version_or_to_the_row_in_its_place`,
  `crates/ctrlgit-ui/src/app/e2e_tests/rewrite.rs::graph_select_commit__a_selection_made_while_a_rebase_is_stopped_goes_to_the_next_row`,
  `crates/ctrlgit-ui/src/app/e2e_tests/rewrite.rs::graph_select_commit__two_deletions_apart_while_a_rebase_is_stopped_keep_no_place`,
  `crates/ctrlgit-ui/src/app/e2e_tests/rewrite.rs::graph_select_commit__one_selected_while_a_rebase_is_stopped_is_followed_to_its_new_version`,
  `crates/ctrlgit-ui/src/app/refresh.rs::graph_select_commit__two_commits_alike_are_followed_each_to_its_own_version`,
  `crates/ctrlgit-ui/src/app/refresh.rs::graph_select_commit__a_place_kept_from_a_read_in_the_middle_wins_when_it_is_higher`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_dropping_the_selected_stash_selects_the_row_in_its_place_without_moving`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::graph_select_commit__a_refresh_between_two_stash_drops_keeps_the_place_of_the_first`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::graph_select_commit__a_stash_selected_by_a_refresh_between_two_drops_gives_its_place_on`,
  `crates/ctrlgit-core/tests/inproc_vs_cli.rs::graph_select_commit__the_detail_of_a_latin1_commit_is_what_git_show_gives`.

Acceptance:

- [ ] The details of a commit with `encoding ISO-8859-1`, read in process, are what `git show` gives (subject, body,
      author, committer); a commit in another encoding is read by git.
- [ ] In rows `m2, f2, m1, f1, base` (merges `m2`, `m1` of `f2`, `f1`), `Shift+Click` from `m2` to `base` selects
      `m2, m1, base`; from `f2` to `base`, `f2, f1, base`; from `m2` to `f1`, only `m2, f1`.
- [ ] Pressed on a commit, the WIP row coming above it before the button is released: that commit is selected, or its menu
      opens, with the left button and the right.
- [ ] `Ctrl+Click` on two commits of different branches shows *Comparing 2 Commits* from the lower row to the upper.
- [ ] With 2 500 commits loaded, `End` selects the last loaded row.
- [ ] `Shift+↓` twice from a commit selects three; `Enter` with one commit selected opens its first file.
- [ ] With a rebase stopped at a conflict and a commit not replayed yet selected, a stage leaves it selected, and *Continue*
      selects its new version.
- [ ] Rewording the selected commit leaves its new version selected; dropping the selected stash selects the row now
      in its place, without scrolling.
- [ ] Two selected stashes dropped together, with a refresh between the two drops, leave selected the row now where the
      higher one was.

### `graph.columns` — Columns and splitters

Lets the user size, hide and show the Branch / Tag, Graph, Author, Date and SHA columns of the graph, and keeps the
widths.

- **Kind**: View
- **Function**: `calculate_graph_columns` and the header and splitter drawing in `render_graph_canvas`
  (`graph/canvas.rs`).
- **Implemented in**: `graph/canvas.rs`; the widths are copied to the settings and saved once no pointer button is
  down (`app.rs`).
- **Entry points**: drag the edge between two headers; double-click an edge; right-click the headers: *Columns* with
  **Branch / Tag**, **Author**, **Date**, **Commit Hash**, then *Reset Columns*; *Settings → Graph View → Graph
  Table Columns*.
- **After**: the headers read *BRANCH / TAG*, *GRAPH*, *COMMIT MESSAGE*, *AUTHOR*, *DATE*, *COMMIT*. Double-click on the
  Author, Date or SHA edge hides the column (width 0) or brings back its default; on the Graph edge, collapses it or
  brings back its automatic width. Dragging a column under 8 px hides it; a hidden column comes back only from the
  menu or Settings. A narrow window hides Author, then Date, then the SHA; the lanes keep up to 25 % of the width.
  *Reset Columns* gives back the automatic graph width, 170 / 130 / 85 / 68 px, every column, and the first
  lane (`graph.lane-scroll`).
- **Settings**: `ctrlgit.graph.graphWidth` (automatic; 40 to 1200), `ctrlgit.graph.refsWidth` (170; 30 to 600),
  `ctrlgit.graph.showRefs`, `ctrlgit.graph.authorWidth` (130; 80 to 300), `ctrlgit.graph.dateWidth` (85; 60 to 220),
  `ctrlgit.graph.shaWidth` (68; 50 to 160), `ctrlgit.graph.showAuthor`, `ctrlgit.graph.showDate`,
  `ctrlgit.graph.showSha` (on).
- **Uses**: `graph.ref-labels`, `graph.lane-scroll`, `settings.save`.
- **Tested by**: `crates/ctrlgit-ui/src/graph/canvas.rs::responsive_graph_columns_fit_the_available_width`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::graph_columns__e2e_reset_columns_shows_the_columns_turned_off`,
  `graph/canvas.rs::responsive_graph_columns_hide_author_before_date_and_sha`,
  `graph/canvas.rs::responsive_graph_columns_restore_user_columns_when_width_grows`,
  `graph/canvas.rs::the_lanes_keep_their_width_before_author_date_and_hash`,
  `crates/ctrlgit-ui/src/app/e2e_tests/layout.rs::e2e_the_graph_keeps_its_room_beside_both_panels_in_a_narrow_window`,
  `e2e_tests/settings.rs::e2e_a_narrow_date_column_drops_the_year_of_this_years_commits`.

Acceptance:

- [ ] Narrowing the window hides the Author column before the Date column, and the Date column before the SHA.
- [ ] Unticking *Author* in the headers' menu sets `ctrlgit.graph.showAuthor` to false.
- [ ] Double-clicking the SHA edge hides the column; ticking *Commit Hash* brings it back at 68 px.
- [ ] *Reset Columns* sets the Branch / Tag column to 170, Author 130, Date 85, SHA 68, and shows every column.
- [ ] A width dragged and released is in `config.json` (`ctrlgit.graph.authorWidth`) after a restart.

### `graph.lane-scroll` — Scroll the lanes sideways

When the rows in view have more lanes than the Graph column is wide for, the lanes scroll sideways inside the column.

- **Kind**: View
- **Function**: `lane_scroll_bar` and `max_scroll_x_of` (`graph/canvas.rs`).
- **Implemented in**: `render_graph_canvas` (`graph/canvas.rs`); the position per repository tab in `RepoView`
  (`app/repo_view.rs`).
- **Entry points**: `Shift` and the wheel over the list; a trackpad's sideways swipe; the bar at the bottom of the
  Graph column (drag its handle, or press the track to centre the handle there).
- **Offered when**: the widest row in view has more lanes than the column shows and the column is at least 24 px wide;
  the bar shows while the pointer is on the list.
- **Thread**: *window*, no git.
- **After**: the scroll never goes past the widest row in view. A commit selected with the arrow keys or jumped to
  (a search, a branch's tip) brings its lane into view with one lane of margin; a click on a row does not move it.
  Each repository tab keeps its own position for the session; *Reset Columns* goes back to the first lane.
- **Uses**: `graph.columns`, `graph.select-commit`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_graph_lanes_past_the_column_scroll_sideways`,
  `e2e_tests/graph.rs::e2e_graph_rows_paint_only_the_lanes_inside_the_graph_column`.

Acceptance:

- [ ] With 300 open lanes, `Shift` and the wheel scroll the lanes and leave the vertical position as it was.
- [ ] Dragging the handle to the end shows the last lanes; every node moves left by the offset.
- [ ] A press at the start of the track brings the offset under a quarter of its maximum.
- [ ] `↓` to a commit whose lane is out of view brings its node inside the column; a click on a row does not scroll.

### `graph.avatars` — Author avatars in the graph

Draws each commit as its author's round picture, or initials, in a ring of its lane's colour, so that who wrote what
can be seen down the graph.

- **Kind**: View
- **Function**: `crate::avatars::paint_avatar(painter, center, radius, name, email)`, `initials`, `avatar_color`
  (`crates/ctrlgit-ui/src/avatars.rs`).
- **Implemented in**: the node drawing of `render_graph_canvas` (`graph/canvas.rs`); `avatars::sync`, once a frame
  (`app/messages.rs`).
- **Entry points**: always on while *Avatars in the graph* is on.
- **Thread**: a draw is a lookup; the first sight of an email asks the `ctrlgit-avatars` thread, which serves the disk
  cache first and downloads (`forge.` area); only the authors of rows drawn are asked; at most 512 pictures are kept
  as textures.
- **After**: a commit is a 9 px avatar in a 2 px ring of its lane's colour; merge commits and stashes stay small
  hollow dots; without a picture, the initials of the first and last names on a colour chosen by the email, the same
  everywhere. Off, plain dots and narrower lanes (16 px instead of 24).
- **Settings**: `ctrlgit.graph.avatars` (on); `ctrlgit.avatars.download` (on; off, initials only).
- **Uses**: `forge.` (downloading the pictures), `graph.lanes`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_commits_show_their_author_avatar_and_settings_turn_it_off`,
  `crates/ctrlgit-ui/src/avatars.rs::initials_take_first_and_last_names`,
  `avatars.rs::pictures_arrive_as_textures_and_offline_authors_keep_their_initials`.

Acceptance:

- [ ] Offline, a commit of the end-to-end tests' author shows the initials *CE* on its colour.
- [ ] A picture served for the author's email replaces the initials.
- [ ] Turning *Avatars in the graph* off draws plain dots; turning *Download profile pictures* off asks no picture.
- [ ] A merge commit is a hollow dot, not an avatar.

### `graph.load-more` — Load more history

The graph opens with the newest commits and reads the next ones in pages as the user scrolls, so that a history of
hundreds of thousands of commits opens at once.

- **Kind**: Read
- **Function**: `ctrlgit_core::repo::load_more_history(root: &str, cursor: HistoryCursor, count: usize) ->
  HistoryPage` (`crates/ctrlgit-core/src/repo.rs`).
- **Implemented in**: `CtrlGitApp::load_more_commits` and `apply_more_commits` (`app/refresh.rs`); the
  `GraphAction::LoadMore` arm (`app/graph_tab.rs`); `jump_to`, `show_in_graph`, `settle_the_jump` and
  `render_not_reached_note` (`app/graph_jump.rs`) for a commit not loaded yet.
- **Entry points**: scrolling within 12 rows of the end; the last row *Load more commits...*; a commit not loaded yet,
  **chosen** (a branch's tip, a tag, a parent in the details, a blamed line, `Esc` from a search) or **asked for** (*Show
  in Graph* of a file's history, of *Range-Diff*, of *Search Code* and of a commit found, *View in Commit Graph*,
  *Finish and Show in Graph*).
- **Offered when**: the history has more commits than loaded (`has_more`).
- **Plan**: in-process, the walk continues where it stopped; with git, the same `git log` as `graph.show` with
  `--skip=<rows walked>`; a reference that moves between two of git's reads makes it read again from the start (three times
  at most, then the next refresh does). A commit in an encoding git must convert does not stop the walk: git reads those commits of the
  page alone (`graph.show`, *Encodings*). A commit not loaded: how many come before it in the graph shown (solo, hidden
  branches, path and first parents included), by `git rev-list [--first-parent] [--parents] --stdin [-- <path>]` from its own tips,
  under a path with `--parents`, as the graph is read (git lists other commits without),
  read until it names the commit or 50 000 others (`GraphView::commit_down`, on a thread), then the pages up to it plus
  150. The place of a commit found is known from the search: no `git rev-list`.
- **Thread**: *background* (`ctrlgit-bg-history`), the page's lanes laid out there too; an older answer is dropped; it
  cannot be cancelled. The history is read again whole with the larger limit when there is no cursor (the funnel
  search, the end reached, a refresh running) or the history moved meanwhile.
- **After**: 500 more rows appended (`MORE_COMMITS_PAGE`), the same as a full read with the larger limit. A commit
  chosen or asked for is scrolled to. When it is past the first 50 000, or not in the graph, one asked for is shown from
  it down (`graph.from-commit`); for one chosen the graph stays, and a line above it says why with *Show in Graph* beside
  it: *1a2b3c4 is more than 50000 commits down the graph, too far to load*; *1a2b3c4 is not in the graph: some branches,
  tags or stashes are hidden* (or *only 'x' is shown*, *it follows first parents only*, *it is filtered by a path*, *the graph is
  shown from … down*, *no branch, tag or stash has it*); *Where 1a2b3c4 is in the graph can't be read: <error>*. What is no commit is said so, with no walk of the history,
  nothing selected and no *Show in Graph*: a tag or a remote branch chosen in the sidebar at once, from the read of the
  references (*The tag v2.6.11 is on no commit: it names a folder of files*, or *a file*); any other id once it is looked at
  (one object, on the thread: *1a2b3c4 is no commit: it is a folder of files*, *1a2b3c4 is not in this repository*). A stash with
  no row is reached by the commit it was made on. Another commit chosen, a search of the whole history or the wheel ends a jump: none stays on to
  move the view later. The arrows in the Reflog start none: the graph goes to the last entry once it is shown. A commit
  missing from the repository (a damaged disk) ends the history of its branch: the commits after it are shown, and a
  note names it (*Part of the history can't be read*).
  A commit chosen that the graph said it does not come to stays chosen when others come, until no reference has it any
  more (rewritten, reset away).
- **Settings**: `ctrlgit.graph.initialLoadCommits` (1 000; 50 to 50 000).
- **Uses**: `graph.lanes`, `graph.show`, `graph.from-commit`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/graph_jump.rs::graph_load_more__a_tag_on_no_commit_is_said_with_no_walk`,
  `crates/ctrlgit-core/tests/commit_search.rs::graph_first_parent__a_commit_of_a_path_is_found_where_the_graph_has_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph_jump.rs::graph_load_more__a_commit_the_graph_does_not_come_to_stays_chosen`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_load_more__e2e_a_repository_that_is_gone_is_not_read_at_every_frame`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_load_more__e2e_a_way_to_a_place_that_falls_past_the_rows_ends_there`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_load_more__e2e_a_way_to_a_commit_that_falls_past_the_rows_ends_there`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_load_more__e2e_the_page_after_the_rows_read_for_the_view_follows_them`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_load_more__e2e_a_way_to_a_commit_ends_there_though_others_come`,
  `crates/ctrlgit-core/tests/history_pages.rs::pages_give_the_rows_of_a_full_read_in_process_and_with_git`,
  `history_pages.rs::a_page_read_in_process_starts_no_git_and_one_read_by_git_skips_what_is_shown`,
  `history_pages.rs::a_page_of_a_history_that_moved_reads_it_again`,
  `history_pages.rs::a_message_search_has_no_cursor_and_the_end_of_the_history_none_either`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_scrolling_to_the_end_of_the_graph_appends_pages_without_reading_the_history_again`,
  `e2e_tests/graph.rs::e2e_selecting_a_commit_past_the_loaded_rows_loads_the_pages_up_to_it`,
  `history_pages.rs::graph_load_more__a_latin1_commit_past_the_first_page_is_read_in_process_without_a_full_read`,
  `history_pages.rs::graph_load_more__a_commit_in_another_encoding_is_read_by_git_alone_and_the_walk_goes_on`,
  `history_pages.rs::graph_load_more__a_failed_in_process_read_past_the_first_page_reads_on_with_git`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::graph_load_more__e2e_selecting_a_commit_not_loaded_counts_on_a_thread`,
  `e2e_tests/graph.rs::graph_load_more__rows_read_before_the_first_frame_ask_for_no_page`,
  `e2e_tests/graph_jump.rs::graph_load_more__show_in_graph_reaches_a_commit_not_loaded`,
  `graph_jump.rs::graph_load_more__a_parent_clicked_in_the_details_moves_the_graph`,
  `graph_jump.rs::graph_load_more__finish_and_show_in_graph_goes_to_the_commit`,
  `graph_jump.rs::graph_load_more__a_commit_of_a_hidden_branch_is_said_and_no_jump_stays_on`,
  `graph_jump.rs::graph_load_more__in_solo_only_the_pages_up_to_the_commit_are_read`,
  `graph_jump.rs::graph_load_more__a_reflog_entry_brings_the_graph_to_its_commit`,
  `graph_jump.rs::graph_load_more__the_arrows_in_the_reflog_count_nothing`,
  `graph_jump.rs::graph_load_more__a_place_that_cannot_be_counted_is_said`,
  `graph_jump.rs::graph_load_more__a_page_that_lacks_the_commit_gone_to_does_not_end_the_jump`,
  `graph_jump.rs::graph_load_more__a_stash_dropped_during_the_jump_to_it_is_let_go`,
  `graph_jump.rs::graph_load_more__a_jump_goes_on_when_the_history_moves_under_it`,
  `graph_jump.rs::graph_load_more__a_jump_the_user_scrolled_away_from_does_not_start_again`,
  `graph_jump.rs::graph_load_more__a_commit_rewritten_during_the_jump_is_followed`,
  `graph_jump.rs::graph_load_more__scrolling_by_hand_ends_a_jump`,
  `crates/ctrlgit-core/tests/commit_search.rs::graph_show__a_commit_missing_leaves_the_commits_above_it_and_is_named`,
  `tests/commit_search.rs::graph_show__a_missing_commit_back_shows_what_comes_before_it`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph_shown.rs::graph_load_more__a_long_history_is_drawn_as_git_gives_it`,
  `history_pages.rs::graph_load_more__a_commit_made_while_git_reads_the_history_shows_none_twice`,
  `shallow_cut.rs::graph_load_more__a_clone_completed_in_a_terminal_is_read_again`,
  `e2e_tests/graph.rs::graph_load_more__a_refresh_that_crosses_a_page_takes_no_rows_away`,
  `e2e_tests/graph.rs::graph_load_more__a_page_read_again_adds_to_the_rows_there_are`,
  `e2e_tests/commit_search.rs::graph_load_more__a_search_opened_again_ends_the_jump_to_the_commit_chosen`.

Acceptance:

- [ ] With `ctrlgit.graph.initialLoadCommits` at 50, scrolling to the end appends pages without reading the history
      again and without laying out lanes on the window's thread.
- [ ] With it at 50, in a window that shows fewer than 38 rows, a repository opened and not scrolled has 50 commits
      loaded, also when they are read before the first frame.
- [ ] A page read in-process starts no git; one read by git passes `--skip` with the rows already shown.
- [ ] Selecting `main~701` with 50 loaded appends pages up to it; the rows equal a full read with the new limit; no
      `rev-list` runs on the window's thread.
- [ ] *Show in Graph* on a file's commit 700 down, with 50 loaded, brings it into view; so does the one of *Range-Diff*,
      and a parent clicked in the details.
- [ ] The tip of a hidden branch, clicked, loads nothing and says why; *Show in Graph* beside it shows it.
- [ ] Twenty arrows in the Reflog run no `git rev-list`; back on the graph, one.
- [ ] A Latin-1 commit past the first page is read in process, with no full read; one in ISO-8859-2 by one `git log
      --no-walk --stdin`, and the next pages are in process again.
- [ ] An in-process read that fails for another reason (a grafts file) reads the history again, then pages with
      `--skip`.
- [ ] The Linux kernel scrolls to its last row (1 510 633 with every ref; `quality.md`, QA12).
- [ ] A page asked after the history moved reads it again whole.
- [ ] A commit made between two of git's reads of the history (a shallow clone, a path) shows no commit twice.
- [ ] A page that a refresh crosses keeps its rows, and one read again whole adds to the rows there are, also when they are more
      than the limit (commits dated long before their parents).
- [ ] After `git fetch --unshallow` in a terminal the next refresh, or the next page, reads the history again.
- [ ] The setting is clamped to 50 to 50 000.

### `graph.find` — Find commits in the graph

Highlights the loaded commits that match what the user types, dims the others and steps through them.

- **Kind**: View
- **Function**: `CommitSearchQuery::parse(query: &str)` and `rows_found(&self, rows: &[Row], mailmap: &Mailmap) -> Vec<&Row>`
  (`crates/ctrlgit-core/src/commit_search.rs`), the one place that compares a commit with a question, also for the
  funnel; `search_rows` (`crates/ctrlgit-ui/src/app/graph_search.rs`).
- **Implemented in**: `render_graph_search`, `graph_search_label`, `update_graph_search`, `step_graph_search`,
  `close_graph_search` (`app/graph_search.rs`).
- **Entry points**: the action bar's **Search**; `Ctrl+F` (`Shortcut::Find`) when no diff or file is open; *View →
  Find in Graph*; the palette.
- **Commands**: `PaletteCommand::FindInGraph` (*View: Find in Graph*).
- **Offered when**: a repository is open.
- **The question** (the funnel's too): every word must be there, in any order; a phrase in quotes as written, over a
  line end too; letters in any case, accents included, whatever the system's language. A word is looked for in the
  subject, the author's name and email (the commit's and those of `.mailmap`), and at the **start** of the hash, from 4
  characters. `author:`, `since:` (`after:`), `until:` (`before:`), `regex:` and `/…/` are filters, their names in any
  case: two `author:` are both of one person; the dates are the author's, those of the graph's column, a day
  (`2026-01-31`) or seconds since 1970 of nine digits or more; a regular expression is read as typed, in any case, one
  line at a time, and not on the hash.
- **Thread**: *window*, no git; the matches are kept per query and per history read, a page appended searches only its
  rows, and a full read finds them on the refresh thread. `.mailmap` is read once with each full read
  (`git/mailmap.rs`).
- **After**: the first match (the newest) is selected; the counter reads *1 of 2*, *? of 2* when the selected commit
  is not a match, with *in 1000 loaded* while the history has more; `Enter`/`↓` the next (*Next Result (Enter,
  Down)*), `Shift+Enter`/`↑` the previous, wrapping around; `Esc` closes. `path:<p>` or `-- <p>`: *Enter shows only
  this path*, and `Enter` sets the path filter (`graph.path-filter`).
- **Refuses**: the palette: *Open a repository first*. No match: *None in 1000 loaded*, or *No results* when every
  commit is loaded, with *Search the whole history* (the funnel) beside it, *Search all* alone where
  there is no room for both. A question it cannot ask finds nothing and
  selects nothing: *author: wants a name or an email*, *since: wants a date, as 2026-01-31*, *regex: <reason>*,
  *path: goes alone, then Enter*; in grey while it is only not finished, else in red.
- **Uses**: `graph.filter-search`, `graph.select-commit`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_find__e2e_follows_the_mailmap_though_the_history_is_still`,
  `crates/ctrlgit-ui/src/app/e2e_tests/commit_search.rs::graph_find__no_match_says_it_looked_in_the_loaded_commits_only`,
  `commit_search.rs::graph_find__a_short_word_of_hex_digits_is_no_hash`,
  `commit_search.rs::graph_find__a_regex_is_read_as_typed_and_sees_the_email`,
  `commit_search.rs::graph_find__a_filter_not_understood_is_said_and_selects_nothing`,
  `commit_search.rs::graph_find__a_name_of_the_mailmap_is_found_as_the_one_in_the_commit`,
  `crates/ctrlgit-core/tests/commit_search.rs::graph_find__finds_what_the_funnel_finds_but_for_bodies_and_names_of_refs`,
  `tests/commit_search.rs::graph_find__the_mailmap_is_read_as_git_reads_it`,
  `crates/ctrlgit-core/src/commit_search.rs::a_question_that_cannot_be_asked_says_why`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_graph_search_highlights_matching_commits_and_steps_through_them`,
  `e2e_tests/graph.rs::e2e_graph_search_follows_a_rewritten_history`,
  `e2e_tests/graph.rs::e2e_the_graph_search_searches_only_the_commits_appended_and_finds_what_searching_all_finds`,
  `e2e_tests/repos.rs::e2e_each_repository_keeps_its_own_searches_drafts_and_comparison`,
  `crates/ctrlgit-core/tests/test_repo.rs::test_commit_search_query_quoted_and_rerere_and_gpgsign_config`.

Acceptance:

- [ ] `Ctrl+F` and `s` in a history with two subjects containing `s` select the newest and show *1 of 2*.
- [ ] *Next Result (Enter, Down)* shows *2 of 2*; once more, *1 of 2*.
- [ ] With 50 commits loaded of 120, a word only an older commit has shows *None in 50 loaded*, and *Search the whole
      history* finds it.
- [ ] Three characters of a hash, or seven from its middle, find nothing; its first four find it.
- [ ] `since:20260101` shows *since: wants a date, as 2026-01-31*, dims no row and leaves the selection.
- [ ] `regex:^\S+$` finds the subjects without a space, not those with one.
- [ ] `Esc` closes the search and no row stays dimmed.
- [ ] Each repository tab keeps its own query.

### `graph.filter-search` — Show only the matching commits

The funnel of the search box looks for the commits that match in the whole history the graph can show, and shows only
them, as dots in one column.

- **Kind**: Read
- **Function**: `ctrlgit_core::history_search::search(root, query, view: &GraphView, list, stop, news) ->
  AppResult<SearchAnswer>`; `catch_up`, when the history moved; `found_rows`, a page of the list
  (`crates/ctrlgit-core/src/history_search.rs`).
- **Implemented in**: `HistorySearch`, `start_the_search`, `take_the_found`, `go_on_searching` and `show_the_found`
  (`app/found.rs`); `Funnel`, `set_graph_search_filter`, `search_the_history` and `settle_the_found`
  (`app/graph_search.rs`).
- **Entry points**: the funnel in the graph's search box (*Show only matching commits (searches the whole history)*);
  *Search the whole history* beside a *Find* with no match; the palette; each change of the query then searches again,
  once the typing pauses for 200 ms or with `Enter`.
- **Commands**: `PaletteCommand::SearchHistory` (*View: Search the Whole History*).
- **Offered when**: the search box is open.
- **The question**: as `graph.find`, looked for also in the rest of the message and in the names the graph shows on a
  commit: branches, tags and stashes, not the hidden ones.
- **Plan**: in process, no git: a walk in `git log`'s order from the graph's own starting points (those of solo, of the refs not
  hidden, or of the commit it is shown from), each commit compared as `commit_search` says. git reads the history instead,
  for the same comparison, in a shallow clone, with grafts or replaced objects, with SHA-256 or a *reftable*, with in-process reads off
  and with a path filter: one `git log -z --encoding=UTF-8 --format=… --ignore-missing --stdin [-- <path>]`, the
  starting points on its standard input. The texts in an encoding only git converts are asked of `git log --no-walk
  --stdin`, a block at a time; past eight blocks git goes on with the whole history from there (`--skip`). Before it,
  for a question that is only a hash of 7 characters or more, the commits that begin with it are read by their id: in process,
  or with `git rev-parse --disambiguate=<hash>` and `git log --no-walk` on what it gives, where git reads the history. The
  commit-graph is not used (decision D36).
- **Thread**: *background*, its own (`ctrlgit-search`, one that walks and two that compare): no refresh waits for it.
  It stops, with its git, at another question, at `Esc`, at another path, solo or hidden branch, at a switch of tab and
  as the window closes. Held in memory: 32 bytes for each commit found, and the rows listed.
- **When the history moves** (a commit, a fetch, a reset): a search under way ends first; then only the commits that came
  are looked at, with those a branch, a tag or a stash came to or left, and the ones gone are taken out: the list is the one
  of a search from the start, but for commits of the same second, which may stay as they were. Another scope,
  path or `.mailmap`, a history cut elsewhere, a commit dated before its parent where what moved changes the order of
  others, and *Refresh* (`F5`) look through all of it again, the list staying until the new one is whole.
- **After**: the counter reads *Searching…*, then *1 of 37 so far* while the search goes on, and *1 of 37* at its end:
  every commit found is counted. A commit asked for by its hash is the first listed, at once, before the search has gone
  through the history; whether the graph shows it is said at the end. 500 are listed; near the end of the list the next 500 are read by their hash. The rows are in the graph's
  order, by the commit's date, so that those found later go after the others. The first row is selected for a new
  question, unless the user went on to something else meanwhile; a refresh leaves the selection and an open diff alone,
  also when the commit selected is not among those found; one rewritten is followed to its new version. Commits that
  come above leave the list, scrolled down, where it is. A row that does not show the match says where it is: the line of
  the message, the branch or tag, *.mailmap: Name <email>*. `Enter`/`↓` and `Shift+Enter`/`↑` step as in `graph.find`,
  past the last one listed too, once the next are read, unless another was chosen meanwhile. Two found and selected are compared from the one in the other's history, whatever their
  dates. Closing the search, or turning the funnel off, keeps the commits selected and goes to the one selected
  (`graph.load-more`); *Show in Graph* in a row's menu does it wherever the commit is (`graph.from-commit`). They stay
  selected, over the next refreshes and another tab too, also when the graph does not show them (a hidden branch, solo,
  first parents). One found and then rewritten or reset away, so that no branch, tag, stash nor `HEAD` has it (one `git
  rev-list --stdin --not <all of them>` for all the commits selected), leaves nothing selected. A commit found by its hash outside the graph is listed
  as *Not in the commits the graph shows*, and counted (*1 of 1, not in the graph*). First-parent is not applied: the
  whole history of the branches shown is searched.
- **Refuses**: nothing found: *No results*, and the graph *No commits to show*. A commit missing from the repository, or
  git failing: what is found stays, the other branches are looked through, *3 of 12, then it stopped* (*The search
  failed* with none), and the status *The search stopped before the end: <error>*. A question that cannot be asked: as
  `graph.find`; the graph stays on the question before.
- **Uses**: `graph.lanes` (dots in one column), `graph.find`, `graph.load-more`, `graph.from-commit`.
- **Tested by**: `crates/ctrlgit-core/tests/commit_search.rs::graph_filter_search__a_stash_under_a_path_is_found_with_first_parents_only`,
  `crates/ctrlgit-ui/src/app/e2e_tests/commit_search.rs::graph_filter_search__e2e_many_commits_chosen_cost_one_git`,
  `crates/ctrlgit-ui/src/app/e2e_tests/commit_search.rs::graph_filter_search__e2e_one_chosen_while_a_page_comes_stays_chosen`,
  `crates/ctrlgit-core/tests/commit_search.rs::graph_filter_search__catching_up_on_a_hash_finds_what_a_whole_search_finds`,
  `crates/ctrlgit-core/tests/commit_search.rs::graph_filter_search__a_stash_of_a_solo_asked_for_by_its_hash_is_followed`,
  `crates/ctrlgit-core/tests/commit_search.rs::graph_filter_search__a_stash_of_a_solo_is_found_under_a_path_only_when_it_changes_it`,
  `crates/ctrlgit-core/tests/commit_search.rs::graph_filter_search__a_commit_asked_for_by_its_hash_is_the_first_found`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_filter_search__e2e_a_commit_outside_the_graph_says_so_at_the_end`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_filter_search__e2e_closing_it_reads_no_commit_again`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_filter_search__e2e_a_hidden_tag_deleted_leaves_the_list_where_it_is`,
  `crates/ctrlgit-core/tests/commit_search.rs::graph_filter_search__several_words_are_found_in_any_order`,
  `tests/commit_search.rs::graph_filter_search__one_word_finds_what_git_finds`,
  `tests/commit_search.rs::graph_filter_search__a_search_starts_no_git_and_one_where_git_reads_the_history`,
  `tests/commit_search.rs::graph_filter_search__in_process_and_git_find_the_same_commits`,
  `tests/commit_search.rs::graph_filter_search__catching_up_finds_what_a_whole_search_finds`,
  `tests/history_pages.rs::graph_filter_search__commits_of_one_second_are_listed_as_the_graph_has_them`,
  `tests/commit_search.rs::graph_filter_search__a_clock_behind_loses_no_commit_found`,
  `tests/commit_search.rs::graph_filter_search__a_name_put_on_a_commit_found_keeps_it`,
  `tests/commit_search.rs::graph_filter_search__a_query_that_matches_everything_counts_all_and_lists_a_page`,
  `tests/commit_search.rs::graph_filter_search__a_commit_missing_is_said_not_zero_results`,
  `tests/commit_search.rs::graph_filter_search__a_history_in_an_encoding_git_converts_is_searched_by_git_from_there`,
  `crates/ctrlgit-ui/src/app/e2e_tests/commit_search.rs::graph_filter_search__a_refresh_keeps_the_commit_selected_and_closing_stays_on_it`,
  `e2e_tests/commit_search.rs::graph_filter_search__a_stage_and_a_commit_of_the_terminal_leave_the_diff_open`,
  `e2e_tests/commit_search.rs::graph_filter_search__a_commit_not_among_the_found_stays_selected`,
  `e2e_tests/commit_search.rs::graph_filter_search__closing_on_a_commit_not_loaded_reaches_it`,
  `e2e_tests/commit_search.rs::graph_filter_search__closing_on_a_commit_gone_selects_no_other`,
  `e2e_tests/commit_search.rs::graph_filter_search__closing_on_a_commit_the_graph_does_not_show_keeps_it`,
  `e2e_tests/commit_search.rs::graph_filter_search__closing_on_a_commit_first_parents_pass_by_keeps_it`,
  `e2e_tests/commit_search.rs::graph_filter_search__rows_that_come_during_the_click_do_not_lose_it`,
  `e2e_tests/commit_search.rs::graph_filter_search__a_commit_rewritten_behind_another_tab_is_let_go`,
  `e2e_tests/commit_search.rs::graph_filter_search__a_commit_gone_from_a_long_history_is_not_too_far_down`,
  `e2e_tests/commit_search.rs::graph_filter_search__a_search_nobody_waits_for_is_stopped`,
  `e2e_tests/commit_search.rs::graph_filter_search__the_counter_says_searching_until_the_rows_are_the_querys`,
  `e2e_tests/commit_search.rs::graph_filter_search__esc_during_a_search_brings_the_whole_history_back`,
  `e2e_tests/commit_search.rs::graph_filter_search__a_commit_missing_is_said_not_zero_results`,
  `e2e_tests/commit_search.rs::graph_filter_search__the_end_of_the_found_brings_more_of_them`,
  `e2e_tests/commit_search.rs::graph_filter_search__new_commits_are_added_and_the_choice_follows`,
  `e2e_tests/commit_search.rs::graph_filter_search__commits_that_come_do_not_move_the_list_under_the_pointer`,
  `e2e_tests/commit_search.rs::graph_filter_search__two_found_are_compared_by_their_history`,
  `e2e_tests/commit_search.rs::graph_filter_search__once_the_history_is_read_again_nothing_is_said_of_a_stop`,
  `e2e_tests/commit_search.rs::graph_filter_search__leaving_it_with_the_branches_unread_shows_the_history_of_before`,
  `e2e_tests/commit_search.rs::graph_filter_search__a_commit_first_parents_pass_by_stays_over_a_tab_left_at_once`,
  `e2e_tests/commit_search.rs::graph_filter_search__two_commits_first_parents_pass_by_stay_over_a_refresh`,
  `crates/ctrlgit-core/tests/test_repo.rs::searching_commits_matches_the_text_not_a_pattern`,
  `crates/ctrlgit-ui/src/graph/lanes.rs::the_commits_a_search_found_are_dots_in_one_lane_without_lines`,
  `crates/ctrlgit-core/tests/history_pages.rs::a_message_search_has_no_cursor_and_the_end_of_the_history_none_either`,
  `history_pages.rs::a_thousand_refs_in_a_search_or_a_muted_scope_go_on_gits_standard_input`.

Acceptance:

- [ ] In the Linux kernel's history, the whole hash of its first commit, or 10 characters of it, lists that commit within
      0.1 s, first; the count at the end is that of the commits with that hash or that text.
- [ ] `[WIP]` with the funnel on lists the commit *[WIP] draft* only; `[fix` lists *[fix later*.
- [ ] `usb fix` lists *fix usb hub*; `"usb fix"` does not.
- [ ] `author:rossi login` and `regex:^login` list a commit older than 2 200 others of the same author.
- [ ] With the funnel on, every row is in lane 0 with no line, and `base` (not matching) is gone.
- [ ] With a found commit selected, a refresh keeps it; `Esc` brings every commit back, that one selected and in view.
- [ ] With the diff of a change open, a stage and a commit of the terminal's leave the diff and the funnel open.
- [ ] A word typed is one search, however fast, and runs no git; where git reads the history, `Esc` during it ends that git.
- [ ] A word that 2 700 commits have shows *1 of 2700* and lists 500; at the end of the list, the next 500.
- [ ] With the funnel on, a commit from a terminal that matches is listed first, and no search starts again.
- [ ] With one branch shown alone and a commit in its middle among those found, a tag put on it leaves it there.
- [ ] A stage with a search under way shows at once, and the search goes on.
- [ ] A thousand refs in scope go on git's standard input, not the command line.
- [ ] Rows read between the press on the funnel and its release leave the click to the funnel.

### `graph.path-filter` — Filter the graph by a path

Shows only the commits that changed a file or a folder, with a banner naming the path.

- **Kind**: View
- **Function**: `Filter::Path` read by `ctrlgit_core::repo::refresh_repo_state` (`crates/ctrlgit-core/src/repo.rs`).
- **Implemented in**: `CtrlGitApp::set_graph_path_filter(&mut self, path: Option<String>)` and
  `render_path_filter_banner` (`app/graph_search.rs`).
- **Entry points**: *Filter Graph by '<path>'* in the menu of a file (the working changes, a commit's files, **Files**,
  Compare); *Filter Graph by Folder '<path>'* on a folder; *Filter Graph by this File* in the diff header, Compare and
  the file view; `path:<p>` in the search box; to clear it: the banner's ×, `Esc` with the search closed, the palette.
- **Commands**: `PaletteCommand::ClearPathFilter` (*View: Clear Path Filter from Graph*).
- **Plan**: always git: `git log -z --max-count=<n> --format=… [--first-parent] --parents
  --branches --remotes --tags --ignore-missing HEAD --stdin -- <path>` (no `--follow`), in pages.
- **Thread**: *background* (the refresh thread), paged as `graph.load-more`.
- **After**: the selection is cleared; the banner reads *Path Filter:* and the path; lines are dashed; the WIP row
  shows only with changes under the path. Status *Filtering commit graph by path: '<p>'*, *Cleared path filter*. Kept
  per repository tab for the session, not saved.
- **Refuses**: the palette: *The graph is not filtered by a path*.
- **Uses**: `graph.lanes`, `graph.first-parent`, `graph.load-more`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_path_filter__e2e_a_long_branch_deleted_in_view_reads_no_further`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_path_filter__e2e_scrolled_down_it_reads_no_more_than_it_shows`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_graph_path_filter_isolates_commits_and_renders_dashed_lines`,
  `e2e_tests/graph.rs::e2e_context_menu_filter_graph_by_file`,
  `e2e_tests/repos.rs::e2e_a_repository_left_filtered_is_read_filtered_on_the_way_back`,
  `crates/ctrlgit-ui/src/graph/lanes.rs::test_path_filter_dashed_bezier_lines`.

Acceptance:

- [ ] *Filter Graph by 'dir/b.txt'* on a working change shows the banner *Path Filter:* `dir/b.txt` and only the
      commits that changed it; `Esc` clears it.
- [ ] Filtering by the folder `dir/` lists the 3 commits that changed something in it.
- [ ] With the filter and first-parent on, the read passes `--first-parent`.
- [ ] *View: Clear Path Filter from Graph* without a filter says *The graph is not filtered by a path*.
- [ ] A repository tab left filtered is read filtered when shown again.

### `graph.from-commit` — Show the graph from a commit

Shows one commit and what comes before it, wherever it is in the history, so that a commit of years ago is seen with
its branches and merges without loading the commits after it.

- **Kind**: View
- **Function**: `Scope::From` in `ctrlgit_core::repo::refresh_repo_state` (`crates/ctrlgit-core/src/repo.rs`).
- **Implemented in**: `CtrlGitApp::show_graph_from`, `show_whole_graph`, `show_in_graph` and
  `render_from_commit_banner` (`app/graph_jump.rs`).
- **Entry points**: *Show Graph From Here* in the menu of a commit, of a branch and of a reflog entry, a lost commit too;
  *Show in Graph* and the like, for a commit the pages can't reach (`graph.load-more`); the palette.
- **Commands**: `PaletteCommand::ShowGraphFromCommit` (*View: Show Graph From the Selected Commit*, the one
  checked out when none is) and `PaletteCommand::ShowWholeGraph` (*View: Show the Whole Graph*).
- **Offered when**: always on a commit; the palette needs one in the repository.
- **Plan**: in process, or `git log … --stdin` with the commit on standard input: what `git log <commit>` lists, in pages.
  `--first-parent` with `graph.first-parent`.
- **Thread**: *background* (the refresh thread), paged as `graph.load-more`.
- **After**: the commit is the first row, selected; a bar says *Graph from a commit:* *<hash> (<subject>) and what comes
  before it: not what came after, nor the other branches* (*reading <hash> and what comes before it…* until it is there; from
  the first commit, whose graph is one row, *<hash> has no parent: nothing comes before it (<subject>). What came after
  is not shown*; in a shallow clone *<hash> is where this shallow clone ends: nothing before it is here…*), with
  **Show the Whole Graph**. The WIP row shows only from
  `HEAD`. Solo, the hidden refs and the path filter wait, their banners away; choosing solo or a path leaves this view. The funnel
  searches what is shown. **Show the Whole Graph**, `Esc` (after a diff, a search and a selection of several) and the
  palette bring back the graph as it was, on the row it was on; the commit selected stays so, also where that graph lacks
  it. Kept per repository tab for the session, not saved.
- **Refuses**: the palette: *The repository has no commit yet*; *The graph is not shown from a commit*. The commit is in
  the repository no more: *<hash> is no longer in the repository; showing the whole graph*. An id that is no commit: the whole
  graph, with the reason in the line above it, as in `graph.load-more`.
- **Uses**: `graph.load-more`, `graph.first-parent`, `graph.solo`, `graph.hide-ref`, `graph.path-filter`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/graph_jump.rs::graph_from_commit__shows_what_comes_before_it_and_goes_back_where_it_was`,
  `graph_jump.rs::graph_from_commit__solo_and_the_path_filter_come_back_after`,
  `graph_jump.rs::graph_from_commit__a_commit_found_far_down_is_shown_with_what_comes_before_it`,
  `graph_jump.rs::graph_from_commit__show_in_graph_goes_back_to_the_whole_graph_for_a_commit_after_it`,
  `graph_jump.rs::graph_from_commit__the_commit_chosen_stays_on_the_way_back`,
  `graph_jump.rs::graph_from_commit__from_a_commit_found_it_goes_back_where_the_graph_was`,
  `graph_jump.rs::graph_from_commit__its_commits_are_not_the_whole_graph_when_that_is_unread`,
  `graph_jump.rs::graph_from_commit__a_commit_pruned_brings_the_whole_graph_back`,
  `graph_jump.rs::graph_from_commit__each_view_of_the_graph_comes_back_with_its_tab`,
  `graph_jump.rs::graph_from_commit__an_id_that_is_no_commit_is_said`,
  `graph_jump.rs::graph_from_commit__the_first_commit_says_that_nothing_comes_before_it`.

Acceptance:

- [ ] *Show Graph From Here* on `main~400` lists what `git log main~400` lists, `main~400` first and selected.
- [ ] **Show the Whole Graph** brings back the rows loaded before, on the row that was on top.
- [ ] In solo, going there and back leaves solo on; with a path filter, its banner is away meanwhile and `Esc` comes back to it.
- [ ] From a lost commit of the reflog, **Show the Whole Graph** leaves that commit selected.
- [ ] *Show in Graph* on a commit found 1 200 000 commits down shows the graph from it, without the rows above it.
- [ ] Another repository's tab and back: the graph is still from that commit.
- [ ] From the first commit, the bar says that nothing comes before it.

### `graph.first-parent` — First-parent history

Shows only each branch's own line and its merges, as `git log --first-parent`, so that a main branch fed by pull
requests reads as one merge per pull request.

- **Kind**: Operation
- **Function**: the `first_parent` flag of `ctrlgit_core::repo::assemble_repo_state` (`--first-parent`, or a
  one-parent in-process walk).
- **Implemented in**: `CtrlGitApp::first_parent_history` and `set_first_parent_history(on)`,
  `render_first_parent_banner` (`app/graph_search.rs`).
- **Entry points**: *View → First-Parent History* (a check box); the banner's × (*Show the whole history*); the
  palette.
- **Commands**: `PaletteCommand::ToggleFirstParent` (*View: Toggle First-Parent History (git log --first-parent)*, with
  its On / Off state).
- **Offered when**: a repository is open; the palette also needs a commit.
- **Plan**: in-process walk following first parents, or `git log … --first-parent …`; applies to the path filter and
  to the graph from a commit, not to the funnel search.
- **Thread**: *background* (the refresh thread); the setting is saved at once.
- **Danger**: None, it changes only what the graph shows.
- **Undo**: turn it off again; `undo.undo` does not count it.
- **After**: banner *First-parent history:* *each branch's line and its merges*; status *The graph shows the
  first-parent history: each branch's line and its merges*, off *The graph shows the whole history*. Merges are
  drawn as merges with no line to what they merged.
- **Refuses**: the palette: *The repository has no commit yet*.
- **Settings**: `ctrlgit.graph.firstParent`, the set of repository folders that show it (empty by default; kept by a
  settings reset).
- **Uses**: `graph.lanes`, `settings.save`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_first_parent__e2e_the_commits_in_view_are_not_looked_for_in_another_view`,
  `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_the_graph_shows_the_first_parent_history_from_the_view_menu_and_the_palette`,
  `e2e_tests/graph_jump.rs::graph_first_parent__a_tab_left_before_it_is_read_comes_back_with_it`,
  `e2e_tests/kept_rows.rs::graph_first_parent__e2e_a_tab_left_with_the_rows_of_before_is_read_again`,
  `e2e_tests/kept_rows.rs::repo_switch_tab__e2e_a_commit_that_came_under_a_search_is_there_on_the_return`,
  `crates/ctrlgit-ui/src/graph/full_layout.rs::graph_first_parent__rows_that_stay_keep_their_lines`,
  `crates/ctrlgit-core/tests/history_pages.rs::a_first_parent_history_gives_git_log_first_parent_and_its_pages_the_full_reads`,
  `crates/ctrlgit-ui/src/graph/lanes.rs::a_first_parent_history_draws_its_merges_without_a_lane_for_what_they_merged`.

Acceptance:

- [ ] *View → First-Parent History* shows the banner *First-parent history:* and adds the repository's folder to
      `ctrlgit.graph.firstParent`.
- [ ] The palette's command turns it off; the banner goes and the folder leaves the setting.
- [ ] Read by git, the history passes `--first-parent` and its pages give the rows of a full read.
- [ ] A merge's second parent's commits are not listed; the merge still shows as a merge.
- [ ] In a repository without commits the command says *The repository has no commit yet*.

### `graph.solo` — Solo a branch

Shows in the graph only the commits of one branch and its counterpart, labelled with just those two, to read a
branch's history without the others.

- **Kind**: View
- **Function**: `crate::branch_menu::solo_refs(repo, solo_ref)` (`crates/ctrlgit-ui/src/branch_menu.rs`); `Scope::Refs`
  in `ctrlgit_core::repo::refresh_repo_state`.
- **Implemented in**: `CtrlGitApp::set_solo(Option<String>)` (`app/refresh.rs`); the `BranchAction::Solo`,
  `SoloRemote` and `ExitSolo` arms (`app/actions.rs`); the banner in `app.rs`.
- **Entry points**: *Solo Branch '<name>' in Graph* (`labels::solo_in_graph`) in a local or remote branch's menu
  (sidebar and graph chip), beside *Hide Branch '<name>' in Graph* (targeted review of 0.33, minor 22); on the
  soloed branch, *Show All Branches (exit solo)*; the banner's **Show All Branches**.
- **Plan**: the walk starts only from the soloed refs (in-process, or `git log … --stdin` with the refs on standard
  input): a local branch and its upstream; a remote branch and the local branches that track it. Stashes made on a
  commit of the first page are added and the walk done again.
- **Thread**: *background* (the refresh thread).
- **After**: banner *Solo Mode*, *Showing only the history of 'topic' and 'origin/topic'*; only those branches have
  chips (tags and worktrees of them keep theirs); the hidden-refs banner is not shown. When the soloed branch no
  longer exists: status *'<name>' no longer exists; showing every branch*. Kept per repository tab for the session,
  not saved.
- **Uses**: `graph.ref-labels`, `graph.hide-ref` (ignored while solo is on).
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_solo__references_that_keep_moving_are_not_read_whole_without_end`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_solo__a_place_that_moves_between_two_reads_is_looked_for_again`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_solo__a_whole_read_for_the_view_reads_no_commit_twice`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_solo__a_whole_read_for_the_view_takes_the_place_of_the_first_or_changes_nothing`,
  `crates/ctrlgit-ui/src/app/e2e_tests/kept_rows.rs::graph_solo__e2e_many_commits_leave_those_in_view_with_a_stash_further_down`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_solo_mode_has_a_visible_exit_button`,
  `e2e_tests/branches.rs::e2e_solo_mode_lays_out_only_the_branch`,
  `e2e_tests/branches.rs::e2e_solo_mode_shows_the_upstream_and_hides_other_branches`,
  `e2e_tests/branches.rs::e2e_solo_mode_ends_when_the_branch_is_deleted`,
  `e2e_tests/remotes.rs::e2e_solo_mode_on_a_remote_branch_shows_its_history`,
  `crates/ctrlgit-core/tests/test_stash_ops.rs::solo_mode_shows_the_stashes_made_on_its_history`,
  `crates/ctrlgit-core/tests/history_pages.rs::graph_solo__a_stash_on_a_commit_that_another_stash_brings_up_is_shown`,
  `e2e_tests/branches.rs::graph_hide_ref__a_branchs_menu_names_it_to_hide_show_or_solo`.
- **Differs**: no palette command solos the branch checked out or leaves solo, though both have a target without the
  mouse (`feature-completeness` skill; `modals/command_palette.rs` has none).

Acceptance:

- [ ] Solo on `topic` draws the chips `topic` and `origin/topic`, not `main` nor `origin/main`.
- [ ] Solo on `main` with a side branch lays out one lane.
- [ ] **Show All Branches** in the banner leaves solo and every branch is drawn again.
- [ ] Deleting the soloed branch leaves solo with *'topic' no longer exists; showing every branch*.
- [ ] A stash made on a commit of the soloed branch is drawn, also where a clock behind puts that commit above its children.

### `graph.hide-ref` — Hide a branch, tag or stash

Leaves a branch, tag or stash out of the graph with its eye in the sidebar, to remove clutter; each repository keeps
what it hides.

- **Kind**: Operation
- **Function**: `Scope::Muted` in `ctrlgit_core::repo::refresh_repo_state` (`crates/ctrlgit-core/src/repo.rs`): the
  walk starts from the refs shown now.
- **Implemented in**: the `SidebarAction::ToggleMuteBranch`, `ToggleMuteAllLocalBranches`,
  `ToggleMuteAllRemoteBranches`, `ToggleMuteBranchFolder`, `ToggleMuteRemoteGroup`, `ToggleMuteTag`, `ToggleMuteStash`,
  `ToggleHideTags`, `ToggleHideStashes` arms and `BranchAction::ToggleMute` (`app/actions.rs`); `toggle_mute_tag`,
  `toggle_mute_stash`, `remember_hidden_refs`, `restore_hidden_refs`, `forget_vanished_mutes` (`app/refresh.rs`);
  the eyes in `crates/ctrlgit-ui/src/sidebar/mod.rs`.
- **Entry points**: the eye of a local branch, remote branch, tag, remote-only tag or stash row (shown on hover); the
  section eyes of LOCAL, REMOTE, each remote, each branch folder, TAGS and STASHES; *Hide Branch '<b>' in Graph* /
  *Show Branch '<b>' in Graph* in a local or remote branch's menu (`labels::hide_in_graph`, as the tags' and stashes';
  targeted review of 0.33, minor 22); *Hide Tag '<t>' in Graph* / *Show Tag '<t>' in Graph* in a tag's menu (sidebar,
  local or remote tag, and graph) and *Hide Stash 'stash@{N}' in Graph* / *Show Stash …* in a stash's (sidebar, and the
  stash row of the graph): near the end of the tag and stash menus, after a separator, before what deletes (interface
  review 0.33, B6). The palette finds *View: Show All Hidden Branches, Tags and Stashes* by `mute` and `unmute` too.
- **Plan**: the history is read again from the refs not hidden (on standard input), `--tags` or the tags shown one by
  one, `HEAD`, and the stashes shown; no `--exclude`.
- **Thread**: *background* (the refresh thread).
- **Danger**: None, nothing in the repository changes.
- **Undo**: the same eye shows it again; `graph.show-all-hidden` shows everything; `undo.undo` does not count it.
- **After**: the eye turns amber; the banner reads *Elements hidden in graph: 1 branch, all tags but 1, 2 stashes*
  after one painted eye, with **Show All** at its right: the button is laid out first, the sentence takes the room
  left, cut with "…" and whole on hover (interface review 0.33, F2). The checked-out branch keeps its chip while hidden. A section eye hides all of it unless all
  are hidden, then shows all; after hiding all tags or stashes, the eye of one shows it again, and tags or stashes
  made later are hidden too. A branch renamed in CtrlGit (or a remote renamed) stays hidden; a hidden ref that no
  longer exists is forgotten. Status *Hiding branch '<b>' in graph*, *Showing branch '<b>' in graph* (and the like for
  tags, stashes and sections).
- **Settings**: `ctrlgit.graph.hiddenRefs`, by repository folder: `branches`, `tags`, `stashes` (commit hashes),
  `all_tags`, `all_stashes`; the entry is removed when nothing is hidden.
- **Uses**: `graph.show`, `graph.ref-labels`, `settings.save`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/repos.rs::e2e_what_a_repository_hides_comes_back_with_it_in_another_tab_and_after_a_restart`,
  `e2e_tests/branches.rs::e2e_a_hidden_branch_checked_out_keeps_its_label_in_the_graph`,
  `e2e_tests/branches.rs::e2e_a_hidden_branch_renamed_stays_hidden`,
  `e2e_tests/branches.rs::e2e_a_branch_deleted_while_another_is_hidden_leaves_the_graph_whole`,
  `e2e_tests/stash.rs::e2e_single_tags_and_stashes_show_again_after_hide_all`,
  `crates/ctrlgit-core/tests/history_pages.rs::a_muted_scope_walks_the_branches_there_are_now_not_the_ones_it_was_chosen_on`,
  `e2e_tests/branches.rs::graph_hide_ref__e2e_the_hidden_bar_fits_700_px_with_one_eye`,
  `e2e_tests/branches.rs::graph_hide_ref__a_branchs_menu_names_it_to_hide_show_or_solo`,
  `crates/ctrlgit-core/tests/history_pages.rs::graph_hide_ref__commits_of_one_second_come_in_one_order_whoever_reads`,
  `…/history_pages.rs::graph_hide_ref__a_tag_whose_name_is_not_utf8_keeps_its_commits`,
  `crates/ctrlgit-core/src/repo.rs::tests::graph_hide_ref__a_branch_that_goes_or_cannot_be_read_meanwhile_is_still_shown`.

Acceptance:

- [ ] With a branch hidden, commits of one second are in the same order read in process and by git (a path, a shallow clone).
- [ ] The eye of `hidden` writes `{"branches":["hidden"]}` under the repository's folder in `ctrlgit.graph.hiddenRefs`;
      `hidden` stays hidden in another tab and after a restart.
- [ ] A hidden branch checked out keeps its chip.
- [ ] A hidden branch renamed in CtrlGit stays hidden under its new name.
- [ ] After hiding all tags, the eye of one tag shows it and the banner reads *all tags but 1*.
- [ ] Deleting a branch while another is hidden leaves every other commit in the graph.
- [ ] At 700 px, with a branch, all tags and all stashes hidden, the banner's sentence ends before **Show All** and
      the banner has one eye.

### `graph.show-all-hidden` — Show all hidden branches, tags and stashes

Shows again everything the eyes hid in the repository, in one step.

- **Kind**: Operation
- **Function**: none in the core: it empties the hidden refs and reads the repository again.
- **Implemented in**: the `PaletteCommand::UnmuteAllBranches` arm of `execute_palette_command` (`app/actions.rs`); the
  banner's button (`app.rs`); `remember_hidden_refs` (`app/refresh.rs`) saves the empty set.
- **Entry points**: the hidden-refs banner's **Show All**; the palette, where the code's old words, `mute` and
  `unmute`, still find it.
- **Commands**: `PaletteCommand::UnmuteAllBranches` (*View: Show All Hidden Branches, Tags and Stashes*).
- **Offered when**: something is hidden; the banner is not shown while solo is on.
- **Thread**: *background* (the refresh thread).
- **Danger**: None.
- **Undo**: none; the eyes hide them again.
- **After**: every branch, tag and stash is drawn; the repository's entry leaves `ctrlgit.graph.hiddenRefs`; solo, if
  on, stays. From the palette, status *Showing all hidden branches, tags and stashes in the graph again*; the
  banner's button says nothing.
- **Refuses**: the palette: *Nothing is hidden in the graph*.
- **Settings**: `ctrlgit.graph.hiddenRefs`.
- **Uses**: `graph.hide-ref`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/repos.rs::e2e_what_a_repository_hides_comes_back_with_it_in_another_tab_and_after_a_restart`,
  `e2e_tests/branches.rs::e2e_muted_branches_and_rerere_info`,
  `crates/ctrlgit-ui/src/modals/command_palette.rs::app_command_palette__the_old_words_of_a_renamed_command_find_it`.

Acceptance:

- [ ] **Show All** in the banner removes the repository's key from `ctrlgit.graph.hiddenRefs` and draws the hidden
      branch again.
- [ ] The palette's command with a hidden tag and a hidden stash draws both again.
- [ ] With nothing hidden the command says *Nothing is hidden in the graph*.

### `graph.commit-menu` — A commit's right-click menu

The menu of a commit's row: the actions of the other areas on that commit, or on the commits selected.

- **Kind**: View
- **Function**: the commit menu of `render_graph_canvas` (`graph/canvas.rs`), returning a `GraphAction`.
- **Implemented in**: the `GraphAction` arms of `render_graph_center` (`app/graph_tab.rs`).
- **Entry points**: right-click a commit row (a stash row adds its stash entries first); `Delete` on selected commits
  drops them (`rebase.drop-commits`).
- **After**: the actions of every day first, what renames and deletes last, in submenus of their own, never at the top
  (interface review 0.33, X3). In order, each group after a separator: on a stash row, *Stash: stash@{N}*, its message,
  *Apply Stash*, *Pop Stash*, *Branch from Stash…*, *Export Stash as Patch…* (`stash.` area); *Open First Changed
  File* (*… of the Stash*; `diff.show`), *Open Commit in Diff Tool* (`diff.open-in-diff-tool`); what is on the commit,
  to check out: *Current branch: <b>* (a label), *Check Out '<b>'* for each other local branch (`branch.checkout`),
  *Check Out '<b>' (Fast-Forward to '<origin/b>')* or *Check Out '<origin/b>' as '<b>'* for a remote branch
  (`branch.track-remote`), *Check Out Tag '<t>' (Detached HEAD)* (`tag.checkout`), *Check Out Commit (Detached HEAD)*
  (`reset.checkout-commit`); *Fast-forward '<current>' to this commit* and *Fast-forward '<current>' to
  '<origin/current>'* (`branch.fast-forward`); *Create Branch Here…* (`branch.create`), *Create Tag Here…*
  (`tag.create`); *Merge into '<current>'* (`merge.into-current`), *Rebase '<current>' onto this* (`rebase.onto`), not
  on a commit the branch contains; *Cherry-Pick 1 commit(s)...* (`pick.cherry-pick`), *Revert 1 commit(s)*
  (`pick.revert`), *Reset '<branch>' to Here* ▸ *Soft Reset (Keep Changes Staged)*, *Mixed Reset (Keep Changes
  Unstaged)*, *Hard Reset (Discard Changes)…* (`reset.to-commit`, `reset.hard`), greyed with HEAD detached and no operation stopped:
  *HEAD is detached: check out a branch to reset it*; *Edit commit message...* (`commit.reword`), *Interactive rebase from
  here...* (`rebase.interactive`), *Drop Commit...* (red, `rebase.drop-commits`), fixup, squash and autosquash
  (`rebase.` area); *Compare with HEAD*, *Compare with Working Tree* (`compare.two-commits`); *Git Bisect* ▸
  (`bisect.start`); *Export Commit* ▸ (`patch.export`, `patch.export-archive`), *Search Code at This Commit…*
  (`history.search-code`), *Show in Graph* on a commit a search found (`graph.load-more`), *Show Graph From Here*
  (`graph.from-commit`); *Copy Commit Hash (SHA)*, *Copy Commit Message* (the whole message), *Copy Subject*; *Open
  Commit on <service>*, *Copy Commit Link* (`forge.open-commit`, the same name as the commit's card and the palette);
  then, last: **Branches on This Commit** ▸ with *Rename Branch '<b>'…* and *Delete Branch '<b>'…* for each local
  branch (no delete for the one checked out; `branch.rename`, `branch.delete`), *Delete All N Local Branches…* with two
  or more to delete, *Reset Local '<b>' to '<origin/b>'…* (warning color, `branch.reset-local-to-remote`) and *Delete Remote
  Branch '<origin/b>'…* (`branch.delete-remote`) for each remote branch; **Tags on This Commit** ▸ with *Delete Tag
  '<t>'…* and *Delete Tag '<t>' from Remote…* for each tag and *Delete All N Tags…* with two or more (`tag.delete`,
  `tag.delete-remote`); on a stash row, *Hide Stash 'stash@{N}' in Graph* (`graph.hide-ref`) and *Drop Stash…*
  (`stash.drop`). Every entry that deletes is red. On a stash row there is no fast-forward, merge, rebase, reset,
  cherry-pick or revert: the stash's commit, a merge with the index, is no place for a branch (targeted review of
  0.33, decision D4, 16/12/2026), and *Apply Stash* is the way to its changes (0.34 plan, phase 8). With a stash among
  several commits selected, *Cherry-Pick N commit(s)...* and *Revert N commit(s)* are greyed: *A stash is selected:
  apply it from STASHES*. The two submenus, as every menu that names a branch or a
  tag, are at most 420 points wide (`popup::within_window`; targeted review of 0.33, minor 1). The *Stashes (n)* submenu, with *Pop Latest Stash* and *Apply Latest
  Stash*, is on the uncommitted-changes (WIP) row's menu only, not on a commit's. An entry that cannot run is greyed
  with its reason, such as *A merge commit can't be dropped: revert it instead*. With several commits selected and the
  menu on one of them, it says *N commits selected* and offers only what acts on them all, first *Cherry-Pick N
  commit(s)...*, *Revert N commit(s)*, *Squash N Commits...* (the interactive rebase editor with the newer ones set to
  Squash into the oldest; greyed unless they follow each other on the branch checked out) and, after the rewrites
  (*Edit messages of N commits...*, *Drop N Commits...*) and *Compare these two commits* for two, *Copy N Commit
  Hashes* (one per line, newest first, a stash selected copied by its id too, as its own row's menu copies it;
  *Copied N commit hashes*; off when only the working tree row is selected, saying *Only the working tree row is
  selected*); no entry that acts on one commit. *Copy Commit
  Message* copies the whole message, read once (*Copied the commit message*); *Copy Subject* its first line (*Copied the
  commit subject*).
- **Thread**: whether a commit is on the current branch is answered from the loaded rows, else asked once on a thread
  (*Finding out whether this commit is on the current branch…* meanwhile) and kept for 64 commits. An entry that waits for
  git (*Fast-forward…*, *Check out… (Fast-Forward to…)*) is there from the first frame, off with the reason, and stays so
  after a no. Those that are there until git says the commit is on the branch, or is not (*Merge into…*, *Rebase onto…*, the
  rewrites), go with its answer.
- **Uses**: the cards named above.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/graph.rs::e2e_search_code_finds_the_lines_of_a_commit_from_the_palette_and_the_commit_menu`,
  `graph.rs::graph_commit_menu__e2e_several_commits_selected_offer_only_what_acts_on_them_all`,
  `graph.rs::graph_commit_menu__e2e_copy_commit_message_copies_the_whole_message`,
  `crates/ctrlgit-ui/src/graph/canvas.rs::two_compared_commits_go_from_the_older_to_the_newer`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::graph_commit_menu__deletions_are_last_in_submenus_of_their_own`,
  `branches.rs::graph_commit_menu__has_only_what_acts_on_the_commit`,
  `branches.rs::graph_commit_menu__a_stash_row_offers_nothing_that_takes_its_commit_for_one_of_the_history`,
  `e2e_tests/menus.rs::graph_commit_menu__the_branches_and_tags_submenus_keep_to_420_points`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::graph_commit_menu__copy_hashes_with_a_stash_selected_copies_its_id_too`,
  `e2e_tests/kept_rows.rs::graph_commit_menu__looks_only_at_the_parents_of_its_commit`.

Acceptance:

- [ ] On a commit with a branch and a tag, no entry before the last group renames or deletes; *Delete Branch '<b>'…*
      is in **Branches on This Commit** and *Delete Tag '<t>'…* in **Tags on This Commit**.
- [ ] A commit's menu has no *Stashes (n)*; the WIP row's has it.
- [ ] With HEAD detached, *Reset 'HEAD' to Here* is greyed and says *HEAD is detached: check out a branch to reset it*;
      stopped in a rebase, it is not.
- [ ] The menu of a stash's row has no *Cherry-Pick* and no *Revert*; with the stash and a commit selected, both are
      greyed and say *A stash is selected: apply it from STASHES*.
- [ ] With two commits selected, the menu offers *Compare these two commits*.
- [ ] With three commits selected, the menu on one of them offers *Cherry-Pick 3 commit(s)...*, *Revert 3 commit(s)*,
      *Squash 3 Commits...* and *Copy 3 Commit Hashes*, and neither *Reset '<branch>' to Here* nor *Check Out Commit
      (Detached HEAD)*.
- [ ] *Squash 3 Commits...* on three commits in a row opens the rebase editor with the newer two set to Squash; on two
      commits apart it is greyed with *Select commits next to each other on the branch to squash them*.
- [ ] *Copy Commit Message* on a commit with a body copies subject and body.
- [ ] With a commit and a stash selected, *Copy 2 Commit Hashes* copies both ids, one per line, newest first; with
      only the working tree row selected it is greyed and says *Only the working tree row is selected*.
- [ ] On a merge commit, *Drop Commit...* is greyed with *A merge commit can't be dropped: revert it instead*.
- [ ] *Search Code at This Commit…* opens Search Code on that commit.
- [ ] On a stash row, the menu starts with *Stash: stash@{0}* and its stash entries, and ends with *Hide Stash
      'stash@{0}' in Graph* and *Drop Stash…*.
- [ ] On a stash row, no *Fast-forward …*, *Merge into …*, *Rebase … onto this* or *Reset '<branch>' to Here*.
- [ ] With a branch and a tag of 200 characters on a commit, **Branches on This Commit** and **Tags on This Commit**
      are at most 420 points wide, their entries cut with "…".
