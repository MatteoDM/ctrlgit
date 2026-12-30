---
name: performance
description: Keep CtrlGit fast and lean on very large repositories and on Windows machines with an antivirus — frame budget, git process starts, filesystem probes, list and diff virtualization, background reads, caches with bounds and owners — and measure it with the benchmarks. Use when writing or reviewing code that runs every frame, draws a list or a diff, reads git or the filesystem, adds a cache or a background thread, or when asked about slowness, memory use, lag, stutter or "it freezes on a big repo".
---

# Performance on large repositories

CtrlGit must stay smooth on repositories with hundreds of thousands of commits, comparisons of
thousands of files and working trees with thousands of changes, on a corporate Windows laptop
where an antivirus inspects every process start and every file open. Reason about cost in terms
of *what the user sees* and *how many times the OS is asked*, not in terms of the small fixture
the tests use.

## Rule 0 — faster, never worse

An optimization is done only when it makes the targeted path faster **and nothing else gets
worse**: no other benchmark slower, no click that answers later, no frame that stutters, no
behavior that changes (same output as git, same labels, same errors, same files written). A
speed-up that trades away responsiveness or a feature is a regression, not an optimization.

- Measure the path before touching it, and again after: the benchmark that covers it (add one
  if none does) and the benchmarks of the paths the change also runs through. Put both numbers
  in the commit message. A number that got worse is a blocker, not a footnote.
- Keep behavior identical: a new in-process read gets a comparison against the `git` command it
  replaces in `tests/inproc_vs_cli.rs` and a check in `tests/inproc_setting.rs` that with the
  setting off it runs that command, a cache gets a test that it follows every change of its
  inputs (typing included, not only the code paths that bump a version), a batched command
  gets a test that one bad file still lets the others through.
- Assert the gains so they stay: process counts (`git_commands_since`), O(visible) loops, the
  benchmark's numbers in this file.
- When a cost can't be removed without changing what the user gets, leave it, and list it under
  the known remaining costs below rather than trading it away.

## The budgets

| What | Budget | Why |
| --- | --- | --- |
| `logic()` + `ui()` of one frame | < 4 ms, any repository size | 60 fps with room for tessellation and the GPU; egui redraws on every mouse move |
| A click until its result shows | < 100 ms | in-process reads (gix) take 1–10 ms |
| The idle refresh tick | ~ one in-process `status` | it runs every few seconds, forever |
| `git` processes per user action | 1–3, independent of how many files are selected | 40 ms each here, 100 ms–1 s each under a corporate antivirus |
| Memory a closed view keeps | ~0 | users notice a 3 GB process that does nothing |

## Rule 1 — nothing per frame that asks the OS

`ui()` and `logic()` run 60 times a second. A filesystem probe (`metadata`, `exists`, `is_file`,
`read_dir`), a PATH lookup (`which`), reading config or starting a process there is a bug, even
if it is 0.1 ms on Linux: on Windows each file open goes through the antivirus filter.

- Real case: `is_editor_available` (a `which` over every PATH directory) was called by the
  toolbar and the status bar on every frame: **36 ms per frame in every view**. It now answers
  from a cache refreshed on a background thread (`ops::is_editor_available`).
- Cache the answer, keyed by its inputs, and refresh it off the UI thread or on an event
  (setting changed, window focused, refresh finished). Never in `ui()`.
- grep for these in any UI change: `std::fs`, `Path::exists`, `is_file`, `is_dir`, `which::`,
  `Command::new`, `git_exec`, `load_config`.

## Rule 2 — every frame costs what is on screen

Any per-frame loop over *all* files, commits, lines or refs is O(repository) and will be slow on
somebody's repository.

- **Shapes the clip throws away cost all the same**: epaint tessellates every shape a painter
  is given, clipped or not. A graph row skips the lane lines whose two ends are past the graph
  column (`lane_line_shows`); the test `e2e_graph_rows_paint_only_the_lanes_inside_the_graph_column`
  counts the lines painted wholly outside their clip.
- **Lists**: `ScrollArea::show_rows` for fixed-height rows; for trees, flatten the visible rows
  once (rebuilt when the tree, the filter or a fold changes) and `show_rows` them
  (`app/compare_view.rs`, `FileList`). `panel_kit::skip_offscreen_row` still walks every row —
  fine for hundreds, not for 50 000: a list inside a larger scroll area (the working changes,
  a commit's files) uses `panel_kit::rows_in_view`, which draws the rows in view and takes the
  others' place in two steps, with the step the drawn rows really take (a button allocated
  inside a row moves the cursor less than its height). A tree drawn with egui's collapsing
  folders passes over a folder wholly out of view with the height it measured
  (`file_tree::FolderHeights`, keyed by folder id and by which folders are open, drawn whole
  while folders animate). Nothing per row that is O(list): a row's context menu makes the
  selection it acts on when it opens, not on every frame (it was a pass over 50 000 files per
  row drawn).
- **Checks over the whole text belong to the text, not the frame**: deciding whether a diff is
  binary or a Git LFS pointer read the whole diff three times a frame (10 ms of a frame on the
  100k-line diff, found in the code review's phase 6); `CtrlGitApp::diff_text_is_binary` keeps
  the answer behind a `Weak` of the text.
- **Variable heights** (the Compare stream): `ScrollArea::show_viewport`, prefix sums of
  measured or computed heights, draw only the items in the viewport, and keep an anchor (the
  item at the top and its offset) so items above changing height don't move what is on screen
  (`compare_view::Stream`). Pad the content to the full computed height, and turn off
  `scroll.kinetic.rubber_band` when you set offsets yourself, or egui springs the view back.
- **Long text** (diffs, files): parse and lay the text out once — the diff's lines as byte
  ranges of the text (`diff_view::ParsedDiff`, nothing borrowed, so it is kept with the
  layout instead of parsed every frame: 3 ms of a 100k-line diff's frame), every row's top and
  height, the hunk banners, the ruler's marks (`diff_view::DiffLayout`,
  `blame_view::FileLayout`), rebuilt only when the text, the mode or the wrap width change, and
  shrunk to fit once built (a grown `Vec` can hold twice what it uses) — then find the first
  visible row by
  binary search and paint only the rows inside the clip rect (`paint_rows`). What would
  otherwise be measured or searched per frame belongs to the layout: the widest line of each
  side (`widths`), side by side the nearest row with a line on each side (`prev_on_side`, for
  a pointer over a long run of additions), a file's line count (`LineCount`).
- **Key derived data by the text, not by its address**: a freed allocation is the first one the
  allocator hands to the next text of that size, so `(ptr, len)` keys go stale and can slice a
  string at the wrong bytes. Keep the text in an `Arc<str>` and give the cached value a
  `Weak<str>` of it (`DiffLayout::is_for`): while the weak is alive the address can't be
  reused, so the same address is the same text. Data derived from a layout is keyed by its
  `serial`.
- **Summaries are O(pixels), not O(lines)**: the overview ruler joins its marks per pixel row
  *in each lane separately*. Joining only consecutive marks of one kind fell apart in a unified
  diff, where removed and added lines alternate: one rectangle per line, **27.8 ms per frame**
  on a 100k-line diff (5.8 ms once per lane). A shape-count test keeps it
  (`the_ruler_draws_a_few_rectangles_per_lane_however_long_the_diff`).
- **Work found per block, not per line**: the changed-text tint is found per block of replaced
  lines and kept per block, under a byte bound; a block too long to compare is known from its
  lines' lengths (a lower bound of what the comparison counts) before any line is copied, and
  is kept as one "changed as a whole" value instead of a range per line. The pointer's place in
  the diff (`hit_test`, which lays out the line under it) is found once a frame and shared by
  the press, the drag and the hover.
- **Derive from a selection when it changes**: what the stage/discard actions take
  (`selected_lines`, `selected_changes`) is rebuilt only when the selection, the picked lines
  (`picked_version`) or the layout change (`selection_seen`) — Ctrl+A over a 100k-line diff is
  100k hash inserts. Searches a selection triggers (its other occurrences) wait until the drag
  ends instead of scanning the document on every mouse move.
- **Per-row data that repeats the row above is kept as the difference**: a graph row's layout
  lists every open lane, and the Linux kernel keeps 500-700 open, so a thousand lines a row
  were 10.8 GB for 300 000 rows. `graph::lane_store::LaneStore` keeps each row as ops against
  what the row above predicts (about 2 lines a row), a checkpoint every 128 rows, and rebuilds
  only the rows in view; every row is checked when stored and kept whole if it would not come
  back exactly. Lay out and store one row at a time (`GraphLanes::lay_out_each`): collecting a
  whole history's layouts first is the peak the store avoids.
- **No per-frame allocations proportional to n**: no `to_lowercase()` of every path to filter,
  no `clone()` of the file list, no `format!` per hidden row, no `Vec` of all rows. Compute when
  the input changes and keep it (`compare_list` is rebuilt only when the comparison or the
  filter changes).
- Lookups by path in a loop over paths: use a `HashMap<path, index>`, not `iter().find` or
  `Vec::contains` (quadratic). The same for "the n-th conflict": `iter().filter().nth(n)`
  inside a loop is quadratic; keep an index (`conflict_pieces`), and a picked-line lookup
  instead of `choices.contains` per drawn row.
- **Editors over a whole file** (the conflict editor's output is a `TextEdit`): egui lays out
  all of its text, but everything *around* it must still be O(visible): derive the panes' rows
  and their widest line once per file, keep the line-origin layout until the selections or the
  text change (`refresh_layout` compares the text it was built from, so typing invalidates
  it), and draw the gutter only for the rows inside `ui.clip_rect()`. Use
  `response.changed()` rather than cloning the text every frame to compare. A 20 000-line
  conflict went from **24 ms to 1.3 ms per frame**. Whether the layout is current is itself a
  comparison of the whole output: ask it a few times a frame, never once per conflict
  (`resolved_count`, not `is_resolved` in a loop; test
  `a_frame_compares_the_whole_output_a_few_times_however_many_conflicts_are_resolved`).
- **A memo in front of egui's text layout must keep the paragraphs itself.** egui lays out a
  long text paragraph by paragraph and keeps each one only through the frames that ask it for
  that text. A memo that gives the last galley back without asking (`SyntaxColours::layout`,
  so the coloured text isn't built every frame) leaves egui with nothing kept after one frame:
  every edit laid the whole text out again (**141 ms per pick** in the 20 000-line merge
  Output, **965 ms** in a file of code, against 17 ms before it had colours). The memo keeps
  the paragraphs' galleys by the hash of their job and joins them with `Galley::concat`, as
  egui does (`layout_in_paragraphs`, held to egui's galley by
  `laying_out_by_paragraph_gives_the_galley_egui_gives`); the ones an edit of the whole text
  leaves behind are freed on a thread (50 ms on the click's frame otherwise). A kept galley
  points into the font atlas at one zoom: drop it when the atlas fill goes down (egui emptied
  it) or `pixels_per_point` changes.
- **Bulk actions do the expensive step once**: "Take all" picked each conflict and rebuilt the
  output after each (O(conflicts × file)); pick all, rebuild once (120 ms → 15 ms).

## Rule 3 — read in process, batch what must be `git`

- Reads go through gix in `git/inproc.rs` / `inproc_state.rs` with a `git` fallback when gix
  can't reproduce git's output (see `docs/ARCHITECTURE.md` 3.2). This is a hard rule, not a
  speed trade-off: no difference in what the app shows or uses, or `Err`; a read that can't be
  made so stays `git`, however much faster gix would be; with the setting off nothing gix
  produced is shown. The other side of the rule: don't pay to copy output the app drops (a
  diff's header lines). Details and the required tests: `add-git-operation` skill, 1a.
- Writes use `git`, but **never one process per file**: pass all paths to one command, split by
  `ops::command_line_batches` (Windows cuts a command line at 32 767 characters — staging
  thousands of files in one command used to fail there). `discard_files` went from `2N + 1`
  processes to at most 4. If a batch fails, retry its paths one by one so the others still apply
  (`run_or_one_by_one`).
- Checks around an operation (does this ref exist, the latest stash, unresolved conflicts) are
  reads: do them in process (`reference_exists`, `latest_stash`, `unmerged_paths`).
- Clicks on conflicts read in process too: the stages from the index (`unmerged_entries`),
  the three versions (`blob_texts`), the side labels (`short_id`, `head_branch`,
  `branches_at`). Opening a conflict used to start 10 git processes and Save 16 (**360 ms /
  490 ms here, seconds under an antivirus**); now 0 and 1 (the `git add`). "Mark resolved" on
  a selection is one `git add` for all of it (`mark_conflicts_resolved`), not one per file.
- Resolve a revision once (`ops::resolve_commit`) and pass the commit id to every later read:
  no `rev-parse` per file, results cacheable by id (`inproc_cache`), and no surprise if the
  branch moves meanwhile.
- **Never gix's `rev_walk(..).with_hidden(tips)`**: it paints every commit between the hidden tips
  and the walk's start before yielding anything (`compute_hidden_frontier`), and with dates out of
  order it gives commits the hidden side has (code review of 2026-11-25, M27). A walk that hides
  commits is `git::inproc_walk::rev_list`, git's own `limit_list`: git's commits in git's order,
  stopping once only uninteresting commits are queued (and five more). Hiding many tips still
  costs what it costs git: hiding a reflog of 20 000 states took 90 ms a refresh on 30 000
  commits with gix, over a minute on the kernel; look for a cheaper sufficient condition first
  (`rewritten_here` only checks that the upstream's tip is a state of the reflog).
- Assert the number of processes in tests: `git_commands_since` (UI e2e) /
  `get_git_command_log` (core) — see `discarding_many_files_runs_a_few_git_commands`.

## Rule 4 — the filesystem on Windows

- One `metadata()` = open + query + close, each inspected by the antivirus (~30 µs here, far more
  on a corporate laptop). A directory listing returns size and time of all its entries at once,
  and `DirEntry::metadata()` costs nothing extra on Windows. For many files in few directories,
  list the directories (`gitdir::file_stamps`): the refresh tick with 5 000 changed files went
  from 222 ms to 44 ms.
- Prefer the watcher and fingerprints (`history_fingerprint`) to re-reading.
- **One look at the configuration per request.** Every in-process read checks that the
  configuration git reads hasn't changed (`config_stamp`: `.git`, `commondir`, the repository's
  `config` and `config.worktree`, the user's and the system's files — 6–8 probes here). The reads
  that answer one request share one check (`inproc::config_checked_once`), taken at the first
  read, and pass it to the threads they start (`config_checks(root).spawn(s, …)`, the full
  refresh): opening a conflict went from 63 probes to 7, a full refresh from 70 to 7, a cached
  diff or commit from 3 checks to 1. An edit made outside the app before the request is still
  seen by all its reads; one made while it runs, by the next request. Asserted by
  `tests/config_checks.rs` and `a_config_edit_made_outside_the_app_just_before_a_read_is_seen`.
  Never around a write of git configuration or a settings change.
- Shortcuts for that check that change what the user sees, so not taken: reusing it for a time
  or until an event (the watcher doesn't watch the user's and system's files, and its events
  arrive after the read that should have seen the edit); resolving the git dirs once per root
  (a `.git` file pointed elsewhere, `git worktree repair` or a moved worktree, would go
  unseen). Listing the git dir instead of three lookups (`file_stamps`) would save two opens per
  check on Windows only; not done, unmeasured there, and worth little at one check a request.

## Rule 5 — background work that can be outrun

- Never block the UI thread on git or disk. Results come back over a channel tagged with an
  epoch or request id; stale ones are dropped.
- When the user can ask faster than reads finish (scrolling, jumping, arrow keys), use a
  **queue the view rewrites every frame** in priority order (in view first, then a few ahead),
  read by a small fixed number of workers (`compare_view::DiffQueue`), instead of one thread per
  request that keeps reading what is no longer wanted.
- Keep the number of concurrent gix readers small: each pooled handle carries up to
  `PACK_CACHE_BYTES + OBJECT_CACHE_BYTES` (96 MB) of caches.

## Rule 6 — every cache has a bound and an owner

- A bound in bytes (not entries): `inproc_cache::CAPACITY_BYTES`, the Compare tab's
  `DIFF_MEMORY_BUDGET` with eviction farthest from the view first, the view layouts'
  `code_view::cached` (16 entries and 64 MB per slot, through `CacheSize::heap_bytes`, which
  counts the text a layout's `Weak` keeps allocated).
- An owner that frees it when the view closes: leaving Compare calls
  `release_compare_memory` (its diffs, the core cache's copies, spare gix handles). The old
  Compare kept every diff it ever loaded (235 MB after a 5 000-file comparison, GBs on a real
  one) until the next comparison. Each view's layouts have a slot of their own, freed when the
  view closes: `release_diff_layouts` (the diff closes), `release_embedded_diff_layouts`
  (leaving Compare), `release_file_layouts` (the file view closes).
- Count duplicates: a diff in the UI cache *and* in the core cache is paid twice.
- `HashMap::clear()` keeps the allocation; replace the map (`= HashMap::new()`) or
  `shrink_to_fit()` when freeing memory is the point.

## Measure, don't guess

Build the large repositories once (a few seconds each), outside the project:

```bash
python scripts/bench_repos.py compare <scratch>/big-compare     # 5 000 files changed
python scripts/bench_repos.py history <scratch>/big-history     # 30 000 commits, 5 000 changes, a 100k-line diff
```

Then, in release mode (debug is 10–50× slower and misleading). The benchmarks start the app with
nothing that goes on the network (`bench_config`: no background fetch, CI statuses, pull request
list, avatars or update check; no `gh` or `glab`), and run git and gix with no user or system
configuration (`isolate_bench_config`), so the numbers compare between machines; `CTRLGIT_BENCH_USER_CONFIG=1` measures with yours (a `diff.algorithm=histogram` there
alone makes the 100k-line diff take seconds to read). `--features heap-count` turns on the
allocator that counts the heap (`CountingAlloc`); without it the heap figures print as NaN, and
the normal test run never pays for it:

```bash
CTRLGIT_BENCH_REPO=<scratch>/big-compare cargo test --release -p ctrlgit-ui --features heap-count --lib bench_compare -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<scratch>/big-history cargo test --release -p ctrlgit-ui --features heap-count --lib bench_graph -- --ignored --nocapture
# a clone of the Linux kernel, stopped at 300 000 rows, what the rows hold printed every 100 000:
CTRLGIT_BENCH_REPO=<linux> CTRLGIT_BENCH_MAX_ROWS=300000 CTRLGIT_BENCH_CHECKPOINT=100000 cargo test --release -p ctrlgit-ui --features heap-count --lib bench_graph -- --ignored --nocapture
# the same with the graph search open on a query while the history loads (hits checked at the end):
CTRLGIT_BENCH_REPO=<linux> CTRLGIT_BENCH_MAX_ROWS=300000 CTRLGIT_BENCH_SEARCH=fix cargo test --release -p ctrlgit-ui --features heap-count --lib bench_graph -- --ignored --nocapture
# the in-process history walk alone, in pages of 500, timed every 25 000 commits, and how many
# parents come out before a child (clock skew: each one that straddles two pages is a full re-read):
CTRLGIT_BENCH_REPO=<linux> CTRLGIT_BENCH_MAX_ROWS=800000 cargo test --release -p ctrlgit-core --test bench_history_walk -- --ignored --nocapture
# the rows loaded in pages against a full read of as many (same hashes, parents and order):
CTRLGIT_BENCH_REPO=<linux> CTRLGIT_BENCH_MAX_ROWS=700000 cargo test --release -p ctrlgit-core --test bench_history_pages -- --ignored --nocapture
# Discard all with the bin on, on a clone you can lose (the bin is the tests' stand-in, a rename:
# put TMPDIR on the clone's drive; the system's Recycle Bin is not measured):
TMPDIR=<same drive> CTRLGIT_BENCH_REPO=<clone> CTRLGIT_BENCH_MODIFIED=20000 CTRLGIT_BENCH_UNTRACKED=5000 cargo test --release -p ctrlgit-core --test bench_discard -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<scratch>/big-history cargo test --release -p ctrlgit-ui --features heap-count --lib bench_workflows -- --ignored --nocapture
python scripts/bench_repos.py conflicts <scratch>/big-conflicts # a merge stopped at 300 conflicts, one 20 000 lines long
CTRLGIT_BENCH_REPO=<scratch>/big-conflicts cargo test --release -p ctrlgit-ui --features heap-count --lib bench_conflicts -- --ignored --nocapture
python scripts/bench_repos.py conflicts-code <scratch>/big-conflicts-code # the same, the long file in Rust: the Output in colour
CTRLGIT_BENCH_REPO=<scratch>/big-conflicts-code cargo test --release -p ctrlgit-ui --features heap-count --lib bench_conflicts -- --ignored --nocapture
# a conflict's sides and Restart: how long the window stops per click and the processes it starts
# (the folder is emptied and made into a merge stopped at 8 binary conflicts; the bin is the stand-in):
CTRLGIT_BENCH_REPO=<scratch>/sides CTRLGIT_TRASH_DIR=<scratch>/sides-bin cargo test --release -p ctrlgit-ui --features heap-count --lib bench_conflict_sides -- --ignored --nocapture
# the conflicts' `git add`s and the opening of one: how long the window stops, when the result shows, and the git
# processes and counted reads on its thread (the folder is emptied and made into a merge with conflicts):
CTRLGIT_BENCH_REPO=<scratch>/writes cargo test --release -p ctrlgit-ui --features heap-count --lib bench_conflict_writes -- --ignored --nocapture
# a file opened in the file view (short, 100 000 lines, 45 MB, deleted from the disk), the blame of 100 000 lines, the
# Git LFS menu of a file in a repository of 100 000 (BIG): how long the window stops, when the result shows (the
# folder is emptied and made into the repository):
CTRLGIT_BENCH_REPO=<scratch>/views cargo test --release -p ctrlgit-ui --features heap-count --lib bench_file_views -- --ignored --nocapture
# the budgets QA15, QA16, QA18 and QA19 of docs/spec/quality.md, asserted: it fails when one is over (QA17 is
# bench_status's, asserted there on the same repository):
CTRLGIT_BENCH_REPO=<scratch>/files100k cargo test --release -p ctrlgit-ui --features heap-count --lib bench_budgets -- --ignored --nocapture
```

The diff of a real source file, with its syntax colours (the benchmarks above use text the
highlighter barely touches): any repository with an unstaged change to `CTRLGIT_BENCH_FILE`; with
`CTRLGIT_BENCH_BASE` it also scrolls the Compare tab from that commit to `HEAD`. It times idle,
scrolling and pointer frames in both modes, wrapped and not, and clicking through the changed
files (until each diff is drawn, and the first frame, where the layout is built):

```bash
CTRLGIT_BENCH_REPO=<clone> CTRLGIT_BENCH_FILE=src/big.rs CTRLGIT_BENCH_BASE=HEAD~15 cargo test --release -p ctrlgit-ui --features heap-count --lib bench_code_diff -- --ignored --nocapture
```

What the refs sidebar adds to a frame, by its sections and with a filter (any repository with
many refs; the sidebar is timed shown and hidden, alternating):

```bash
CTRLGIT_BENCH_REPO=<clone> cargo test --release -p ctrlgit-ui --features heap-count --lib bench_sidebar -- --ignored --nocapture
```

The refresh's working-tree status, in process against `git status`, and the git processes it
starts (`sparse <dir> [files] [kept] [sparse_index]` builds a sparse checkout; any repository works):

```bash
python scripts/bench_repos.py sparse <scratch>/big-sparse
CTRLGIT_BENCH_REPO=<scratch>/big-sparse cargo test --release -p ctrlgit-core --test bench_status -- --ignored --nocapture
```

Opening and refreshing a repository with hundreds of submodules, git processes counted (`submodules <dir> [count]
[hidden] [changed]`: `hidden` 1 sets `ignore = all`, `changed` adds untracked files; the second one fails over 3 s):

```bash
python scripts/bench_repos.py submodules <scratch>/subs600 600
CTRLGIT_BENCH_REPO=<scratch>/subs600 cargo test --release -p ctrlgit-core --test bench_submodules bench_opening -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<scratch>/subs600 cargo test --release -p ctrlgit-ui --lib bench_open_submodules -- --ignored --nocapture
```

What the refresh's read of the worktrees costs with many of them: the operation in progress in
each and the branch a rebase or a bisect holds there (it builds its own repository with 300 linked
worktrees, `CTRLGIT_BENCH_WORKTREES` to change it, a third in a rebase and some in a bisect, or
reads `CTRLGIT_BENCH_REPO`):

```bash
cargo test --release -p ctrlgit-core --test bench_worktrees -- --ignored --nocapture
```

Opening a repository, a full refresh and the refresh every few seconds, with the git processes of each (any
repository; `CTRLGIT_BENCH_REFTABLE=1` makes a small one with its references in a reftable in the empty folder given).
Reference, `big-history` and `files100k`: 60 / 37 / 32 ms and 102 / 78 / 77 ms on Linux, 140 / 114 / 56 ms and 200 / 170 /
147 ms on Windows, no git process but one inside another repository:

```bash
CTRLGIT_BENCH_REPO=<scratch>/big-history cargo test --release -p ctrlgit-core --test bench_refresh -- --ignored --nocapture
```

The search of the whole history (the funnel), and the way of one found into the graph. The first, by question: how long,
the first found, how long until it ends once stopped, the memory held, and, with `CTRLGIT_BENCH_COMMITS=1` on a clone, what a
new commit costs with the search on. The second, in the window: its frames, a refresh meanwhile, *Show in Graph* of the
oldest found. Numbers of both nodes: `docs/reviews/STUDIO_STORIA_PASSO2_0.37.md`:

```bash
CTRLGIT_BENCH_REPO=<linux> CTRLGIT_BENCH_QUERIES='usb|author:torvalds usb' CTRLGIT_BENCH_MAX_ROWS=1000 cargo test --release -p ctrlgit-core --test bench_commit_search -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<linux> CTRLGIT_BENCH_QUERIES='"Linux 3.4"' cargo test --release -p ctrlgit-ui --features heap-count --lib bench_search_history -- --ignored --nocapture
```

What watching a repository costs: how long the watch takes to start with thousands of loose refs, and
how many refreshes and git processes the same bursts of changes cause (it builds its own repository,
500 folders of ten branches, `CTRLGIT_BENCH_REF_FOLDERS` to change it). Reference: 6.7 ms on Linux
(12.5 with `notify` 8), 0.6 ms on Windows; one refresh a burst, two on Windows, no git process:

```bash
cargo test --release -p ctrlgit-core --test bench_watcher -- --ignored --nocapture
```

The points of criterion 3 of the 1.0 (`docs/reviews/MISURA_BASE_0.31.md`, the numbers of both nodes):
the Hard Reset's guard (question and reset, git processes), the *Interactive Rebase onto* plan
with hundreds of commits already in the other branch (the Windows command-line limit), the diff tool
with many paths, and whether *Cancel* during the guard's read leaves `index.lock` (it touches every
file first). The Hard Reset and lock ones change the repository: give them a clone you can lose.

```bash
python scripts/bench_repos.py files <scratch>/files100k              # 100 000 files, the criterion's repository
python scripts/bench_repos.py rebase-onto <scratch>/rebase-onto      # feature with 1 500 commits already in `landed*`
CTRLGIT_BENCH_REPO=<clone of files100k> cargo test --release -p ctrlgit-core --test bench_hard_reset -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<scratch>/rebase-onto cargo test --release -p ctrlgit-core --test bench_rebase_onto -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<scratch>/files100k cargo test --release -p ctrlgit-core --test bench_difftool_paths -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<clone of files100k> cargo test --release -p ctrlgit-core --test bench_cancel_diff_lock -- --ignored --nocapture
```

On Windows these run with `win.sh run`, on repositories under the checkout's `target\bench\`; the
*Performance Report* in the real window with `win.sh shot <steps> --node-repo target/bench/files100k
--release`, the text brought back by the steps file's `clip` step (`run-app` skill).

**A change of up to ~10 % after a commit that doesn't touch the code being measured can be code
layout, not a regression.** The linker puts ctrlgit-core's code before the dependencies' code, so
any change in ctrlgit-core moves the code of zlib-rs, gix and the rest by a multiple of 16 bytes,
and the same loops run faster or slower depending on where they fall in the processor's 32- and
64-byte code blocks. `bench_status` on `big-sparse` went from 24.9 to 27.3 ms between `093ad79`
and `438761a`, which changed nothing the status runs (code review 2026-12-01b, M6). A `#[cold]`
that "fixed" it the same morning only moved the code again, and an `#[inline(never)]` would too.
To recognize it:

- **The sign in the binary.** The functions that run have the same sizes in the two binaries
  (`nm -S -C`: the gix, zlib_rs and `tree_index_status` symbols), and only their addresses modulo
  64 differ. `gdb` with a breakpoint shows whether the function blamed runs at all.
- **The padding test (Linux).** Each file in `tests/` is a binary of its own, so the padding goes
  in the same file as the timed code: a local, uncommitted edit of `bench_status.rs`, or a scratch
  test with its own loop. That file's code is linked first, so 16–64 bytes of padding move
  everything after it without changing the library:
  `core::arch::global_asm!(".section .text.zzpad,\"ax\",@progbits", ".globl zzpad", ".p2align 6", "zzpad:", ".skip 16, 0x90", ".text");`
  then `unsafe extern "C" { static zzpad: u8; }`, and, in the timed test,
  `std::hint::black_box(&raw const zzpad);` so that the linker keeps it. Build it with 16, 32, 48
  and 64. If the same commit's time moves by as much as the difference you were chasing, that
  difference is layout. On `8a5766c` the padding alone moved the in-process status from 25.6 to
  27.0 ms.

**When you compare two commits, build both with every function on a 64-byte boundary.** Then a
function's place relative to those blocks depends on its own code, not on what the linker put
before it. Copy the binary aside after each build: the second commit's binary has the same name.

```bash
RUSTFLAGS="-C llvm-args=-align-all-functions=6" CARGO_TARGET_DIR=<scratch>/target-aligned cargo test --release -p ctrlgit-core --test bench_status --no-run --locked
cp <scratch>/target-aligned/release/deps/bench_status-<hash> <scratch>/bench_status-<commit>
```

It costs a target folder of its own and, because the flags change, a full rebuild of every
dependency the first time (about 20 minutes on a busy machine); after that, only ctrlgit is
rebuilt. The shipped builds don't use it (Matteo's choice for M6): it is for measuring only. Report
the aligned numbers next to the usual ones. The standard library comes compiled and stays
unaligned.

How M6 was closed (Linux, load 1.1–2.6, three alternated rounds, `bench_status` medians):

| `big-sparse` | as built | aligned |
| --- | --- | --- |
| `185446d` (the review's baseline) | 24.6–24.8 ms | 25.1–25.4 ms |
| `093ad79` (just before `438761a`) | 24.8–24.9 ms | 25.0–25.3 ms |
| `8a5766c` | 27.2–27.3 ms | 25.0–25.5 ms |

The alignment leaves the real costs in place. `big-assumed` is `big-history` with 3 000 of its
files marked *Assume Unchanged* (`git update-index --assume-unchanged` on them). There, the
handling of those entries added on 2026-12-01 (code review 2026-12-01, M5 and B3) still takes
18.8–19.1 → 20.5–20.8 ms aligned, a cost that was accepted.

A long listing of a hosting service (a GitLab group of 5 000 projects from a server on 127.0.0.1
taking `CTRLGIT_BENCH_LATENCY_MS` a page), the `curl` processes it starts, and eight pages by one
curl each against one curl for all:

```bash
CTRLGIT_BENCH_LATENCY_MS=200 cargo test --release -p ctrlgit-core --test bench_hosting_pages -- --ignored --nocapture
```

Every request to a service's API is a `curl` process (~45 ms here, far more under a corporate
antivirus): a listing reads its pages a few at a time, each group by one curl
(`hosting::numbered_pages`, `forge::curl_get_many`), and the tests count the processes
(`forge::curl_processes_started`, per thread).

`bench_conflicts` restarts the merge each run (Save resolves files). Benchmarks run with
AccessKit off, as the window does without a screen reader: with it on, a long `TextEdit` builds
a node per row and the numbers are 2× too slow. Turn it on only for the untimed frame that
finds a widget to click.

They print median/p90/max frame times (with tessellation, as the window does) and the heap the
test binary holds (`live_mb`, a counting allocator in `e2e_tests/mod.rs`). Run them before and after
a change and put both numbers in the commit message. Reference numbers on the Windows 11 dev
machine, after the work that introduced this skill:

| Benchmark | Number |
| --- | --- |
| idle frame on the graph | 0.2 ms (was 37 ms) |
| scroll to the end of a 30 000-commit history, 500 more at a time / worst frame (Linux) | 0.67 s / 5.4 ms (was 11 s / 23 ms: each page a full refresh and every row laid out again) |
| Compare, 5 000 files: scroll frame / jump until shown | 0.5 ms / 7 ms (was 22 ms / 69 ms) |
| Compare, scrolling through every file | 0.9 ms (was 172 ms with all loaded) |
| Compare, 120 changed 12-megapixel PNGs: scroll frame / heap at its peak / after leaving (Linux) | 0.39 ms / 194 MB / 1.7 MB (whole images would hold 11 GB; each preview's decode stays on its worker) |
| heap after leaving Compare | 5 MB (was 235 MB) |
| idle refresh tick, 5 000 changes / full refresh | 44 ms / 92 ms (was 222 ms / 347 ms) |
| the refresh's status in a sparse checkout, 4 000 of 100 000 files (`bench_status`, `sparse`) | 30 ms, 0 git processes (was 330 ms, 2: every `skip-worktree` entry sent it to git); with a sparse index 58 ms, 0 (was 188 ms, 2) |
| the refresh's status on 100 000 files (`bench_repos.py files`, *Performance Report*): Windows node / Linux node | 157–175 ms, 1.04–1.16 × `git status` / 67–70 ms, 0.88–0.91 × (was 251–257 ms, 1.64–1.71 × / 78–86 ms: gitoxide's walk for untracked files on one thread, now `git::untracked_walk` on a thread per processor; `bench_status_parts` splits the read) |
| the refresh's status with a sparse index, 600 000 files, 2 of 50 folders (`sparse <dir> 600000 2 1`, Linux) | 18.9 ms, `git status` chosen by `status_choice` (was 299 ms in process: the whole index expanded on every refresh; review 2026-11-16, M13) |
| 100k-line diff, side by side | 7 ms per frame (was 17 ms) |
| 100k-line diff, unified: idle / scroll frame (Linux dev machine) | 1.0 ms / 1.5 ms (was 27.8 ms / 23.4 ms with a ruler rectangle per line, then 5.3 / 5.8 ms parsing the diff every frame, then 11.6 / 12.1 ms checking the whole diff for binary content three times a frame) |
| idle graph frame with 9 399 refs and 50 001 changes (`big-wide`, Linux) | 3.45 ms (was 35 ms: every sidebar row and every changed file walked each frame) |
| working changes, 50 001 files as a tree / flat; Files tab, 80 001 files all open (Linux) | 0.85 / 0.13 ms; 0.2 ms (was 13.2 / 7.5 ms; 12.4 ms) |
| 100k-line diff, side by side: idle / scroll frame (Linux dev machine) | 2.2 ms / 2.9 ms (was 5.4 / 6.7 ms parsing the diff every frame) |
| graph of 300 000 Linux kernel commits (`bench_graph`, `CTRLGIT_BENCH_MAX_ROWS=300000`, Linux): heap / worst frame while loading | 0.5 GB / 22 ms (was 10.8 GB, every row's lanes kept whole, / 5.4 s, a copy of every open lane's hash on every row; then 4.0 s, a full re-layout after a `Reload` on the UI thread; then 273 ms, the old rows freed and the new ones walked there) |
| the same 300 000 rows, loaded by scrolling to the end with a commit selected: frames of 100 ms or more, worst frame / time to the end (Linux) | 0, 22 ms / 44 s (was 5, 0.9 s in all, up to 273 ms: the frames of a `Reload` freed the old rows and walked the new ones for "on HEAD's branch" on the UI thread; before that 209, 28.6 s / 89 s: each page walked the whole history again for the details panel's "on HEAD's branch" (`inspector::on_head`), and was laid out on the UI thread, up to 10 ms a page) |
| the same, with the graph search open (`CTRLGIT_BENCH_SEARCH=fix`): frames of 100 ms or more / worst frame / time to the end (Linux) | 0 / 20-44 ms / 44-45 s, heap peak 788-892 MB over six runs (was 174-190, 24-26 s in all / 160-185 ms / 89-91 s: with the first hit shown, a commit not known to be on HEAD's branch, each page walked the whole loaded history again for the details panel's "on HEAD's branch", 85-155 ms a page past 190 000 rows, heap peak 790-850 MB; before that 372, 67 s / 381 ms / 122 s: each page searched every loaded row again, up to 100 ms, and a `Reload` searched them on the UI thread) |
| the same 300 000 rows, 240 000 rows deep: the arrow key, every frame / until the details are drawn; a commit's context menu held open, a frame (Linux) | 0.9-1.2 ms / 4.1-15.6 ms (median); 3.3-4.2 ms (was 3.0-3.2 ms / 12.8-14.4 ms; 5.3-5.4 ms in the same runs, against the 8.6 ms here before: each row painted every open lane, 500-700, also those right of the graph column that the clip threw away, review 2026-11-18, M33. Before that 52-55 ms / 56-59 ms: the details panel walked the rows for each commit selected, `inspector::on_head`; 172-181 ms: the menu asked `is_ancestor` three times a frame, each a map of every row and a walk) |
| the same 300 000 rows: scrolling deep 3 rows a frame / frames while loading to the end, median (Linux) | 1.2-1.6 ms / 1.0-1.5 ms (was 3.0-3.5 ms / 2.8-3.0 ms: the lanes past the graph column painted, M33) |
| the whole Linux kernel, every ref, loaded to its last row (`bench_graph`, `CTRLGIT_BENCH_DEADLINE_SECS=1800`, Linux, 0.34 plan phase 6a): rows / time / live at the end / peak / frames of 100 ms or more; live at a million rows | 1 510 633 / 279 s / 1.67 GB / 3.26 GB / 1 (109 ms); 1 286 MB (was stopped at 1 464 729 rows after 600 s, 2.28 GB, 1 379 MB at a million: a commit in ISO-8859-1 failed the in-process walk, and every page after it was `git log --skip`; the rows also kept an unused copy of their lanes and their own author and email, now shared through `Names`) |
| graph of 700 000 Linux kernel commits loaded to the end (`bench_graph`, `CTRLGIT_BENCH_MAX_ROWS=700000`, Linux, three runs): time to the end / heap peak / open of the first 1 000 rows / frames of 100 ms or more | 54-55 s / 1.66-1.73 GB / 263-282 ms / 0 (was 261-267 s, 1.86-1.91 GB, 198-310 ms, 0: 13 full re-reads of the loaded history, one for each child dated before a parent in an earlier page, 1 s at 26 000 rows to 16 s at 623 000; the page now takes in the child with its parent, reading 2 000-10 000 commits ahead (`HistoryWalk::page_len`); `bench_history_walk` simulates the cuts) |
| `bench-hist` (200 001 commits in a line) with the graph search open (`module 7`): worst frame while loading / time to the end (Linux) | 11 ms / 7 s (was 80 ms / 23 s) |
| the same 300 000 rows: a jump between 30% and 60% / scrolling 3 rows a frame, median (max) | 4.7 ms / 3.3 ms (5.7 ms) (was 4.0 ms / 3.1 ms (4.5 ms) with the rows' lanes kept whole: the rows in view are now rebuilt from a checkpoint) |
| 100k-line diff: heap at the end of `bench_workflows` (Linux) | 33 MB (was 38.6 MB with both modes' layouts kept and grown vectors) |
| Ctrl+F in the 100k-line diff, a key of the query (Linux) | 9 ms median (was 19.5 ms: every line's tabs expanded to search it) |
| open a 200-line conflict until drawn | 11 ms, 0 git processes (was 360 ms, 10) |
| trust check of a repository with 20 submodules (`bench_submodules`, Windows) | 186–191 ms, 3 git processes, on a thread at open (`start_trust_check`): the window never waits for it (was 443–451 ms, 22: a `git config` per submodule, now one per level, `trust_batch.rs`) |
| a repository with 600 submodules in long paths, each at another commit (`bench_repos.py submodules`, `bench_open_submodules`, `bench_opening_a_repository_with_submodules`, 0.34 plan phase 7), Windows: until the graph is drawn / trust check / full refresh / tick | 1.8–1.9 s, 4 git processes / 0.73–0.77 s, 3 / 1.0–1.2 s, 1 / 262–263 ms, 0 (was 28.5–28.9 s, 1 804 / 9.5–9.6 s, 602 / 19.1 s, 1 202 / 2.2 s, 1). With the submodules' files looked at (no `ignore = all`): 2.5–2.6 s, 3.2 s the first time (was 29.2–30.1 s) |
| the same on Linux | 0.27–0.29 s, 3 git processes / 72–75 ms, 3 / 182–188 ms, 0 / 114–122 ms, 0 (was 0.90–0.93 s, 1 802 / 254–266 ms, 602 / 649–673 ms, 1 200 / 196 ms, 0); with the files looked at 0.54–0.61 s (was 1.45–1.72 s) |
| 300 such submodules beside 200 000 changes (Linux): trust check / full refresh / tick | 39–45 ms, 3 git processes / 0.76–0.79 s, 1.5 s the first time, 0 / 565–572 ms (was 131–138 ms, 302 / 1.2–1.5 s, 600 / 739–749 ms) |
| Save a conflict and open the next one | 82 ms, 1 git process (was 490 ms, 16) |
| the same, off the window's thread (`bench_conflict_writes`, 0.34 plan phase 6b, medians of three runs), Windows: the window stops / the next conflict on screen | *Save and mark resolved* 2.7-2.9 / 74-75 ms (was 71-77 / the same); *Mark resolved* 2.0-2.6 / 75-83 ms (was 65-66 / the same); the external tool closed 1.8-2.7 / 295-296 ms (was 68 / 289-294); a conflict opened 1.1-1.6 / 8-10 ms (was 5.7-6.4 / the same); *Mark resolved* beside 2 000 recorded resolutions 2.0-2.6 / 147-150 ms (was 77-78 / 218-219). No git process and no counted read on the window's thread (was 1 and up to 11) |
| the same on Linux | 1.9 / 7.7-7.8 ms (was 6.1-6.3 / the same); 1.0-1.1 / 6.4-6.5 ms (was 4.5-4.6); 1.1 / 12.2-12.3 ms (was 5.2-5.3 / 12.4-12.5); 0.8 / 4.0-4.1 ms (was 1.3); 1.0-1.1 / 7.1-8.3 ms (was 5.0-5.2 / 11.5-11.6). The cost of the thread: the result shows 2-3 ms later where git is fast |
| a file opened in the file view (`bench_file_views`, 0.34 plan phase 6c, medians of three runs), Windows: the window stops / the text on screen | 100 000 lines 8.9 / 17.6 ms (was 15.9 / 16.7); 45 MB 48.5 / 98 ms (was 98 / 99); deleted from the disk 1.1 / 60 ms (was 57 / 57.5, `git show` on the window's thread); 0 git processes and 0 reads on it (was 1 and 2) |
| the same on Linux | 6.4 / 10.2 ms (was 9.1 / 9.6); 39.5 / 65.6 ms (was 65.1 / 65.6); 0.8 / 3.1 ms (was 3.7 / 4.2). What is left is the layout of the text |
| the blame of 100 000 lines of 10 commits (`bench_file_views`): idle / scroll frame, heap (Linux; Windows) | 0.5 / 1.1 ms, 63 MB; 0.7 / 1.4 ms, 63 MB (was 692 / 691 ms, 1.6 GB; 818 / 813 ms: every line drawn on every frame). `git blame` itself takes 1.4 s there on Linux, 10 s on Windows, and 75 s with `diff.algorithm=histogram` in the user's configuration: git's cost, on a thread |
| the Git LFS menu of a file, 100 000 files: the window stops / the entries known, the first time (Linux; Windows) | 0.1 / 22 ms; 0.1 / 35 ms (was 20.4; 31.6 ms, 9 reads on the window's thread) |
| the submodule check before a push, on the push's thread, Linux kernel, commits the remote lacks: 70 / 235 / 1 999 (Linux, 0.34 plan phase 6b) | in process 82 / 102 / 480 ms; with git commands 23 / 44 / 202 ms and 3 processes a push, also without submodules (was 1). 9 166 commits: 1.2 s and 620 MB at the peak in process; past 20 000 it stops counting (~235 ms) and reads only the paths a `.gitmodules` declares |
| a GitLab group of 5 000 projects (`bench_hosting_pages`, Windows): server at 200 ms a page / instant | 4.2 s / 1.0 s, 11 curl processes (was 12.5 s / 2.3 s, 51: one curl per page, in turn); three pages, instant: 185 ms (was 176 ms: the third page is asked with a fourth, the answers through files) |
| configuration probes: opening a conflict / a full refresh (Linux) | 7 / 7 (was 63 / 70: a check per read) |
| the worktrees' operations and the branches a rebase or a bisect holds there, 300 worktrees (`bench_worktrees`, Linux): all / each; a full refresh | 10.0-10.1 ms / 33.4-33.7 µs; 29.0 ms (was 9.0-9.2 ms / 30.1-30.6 µs and 27.7-28.9 ms reading the operations alone: a `BISECT_LOG` probe per worktree, `head-name` or `BISECT_START` only where one is in progress) |
| whether the branch was rewritten here, for the toolbar's *Force Push ↑N* (`bench_rewritten`, a reflog of 20 000 entries, Linux): upstream's tip in the reflog / not in it (all its 5 000 newest entries read) | 0.1 ms / 2.8 ms, 0 git processes; the same 0.1 ms on the kernel (1.5 million commits); a full refresh of `big-history` 36-38 ms as before (a first version walked from every reflog state, as `git rev-list <tip> --not <reflog>`: gix painted down to the oldest, 129 ms a refresh, over a minute on the kernel) |
| the refresh's ahead/behind and `rewritten_here` walked as git walks (`git::inproc_walk`, review 2026-11-25 M27; `bench_rewritten`, `big-history` with `main` amended after its push / 5 000 commits ahead, Linux) | 0.16 ms / counts 9.3–9.4 ms (was 0.14 ms / 10.8–11.8 ms with gix's walk, wrong with dates out of order: the 0.02 ms are git's five commits of `SLOP`); Linux kernel, 43 branches without a commit-graph: 478 s (was 575 s; git 22 s) |
| 20 000-line conflict: idle / scroll frame | 1.3 ms / 1.6 ms (was 24 ms) |
| 20 000-line conflict: Take all | 15 ms (was 120 ms) |
| 20 000-line conflict: pick a side and go to the next one / Take all (Windows) | 19 ms / 16 ms (was 141 / 128 ms with the Output's galley memo, 17 / 13 ms before the Output had colours) |
| 20 000-line conflict in Rust (`conflicts-code`): pick / Take all / idle (Windows) | 69 ms / 310–380 ms / 2.6 ms (was 965 ms / 310–420 ms / 2.6 ms: every pick laid the coloured Output out whole) |
| 20 000-line conflict, every conflict resolved: idle frame (Windows) | 1.5 ms (was 5.6 ms: the AI button asked each of the 500 conflicts whether it was open, each time comparing the whole output) |
| click a changed Rust file until its side-by-side diff is drawn, worst of 39 (Linux) | 10 ms (was 44 ms lining up every block on the UI thread) |
| syntax colours of a 6 655-line Rust file: all / the first lines shown (Linux, i3-1215U: 2 performance + 4 efficiency cores) | 274 ms / 99 ms (was 717 ms, all at once) |
| syntax colours of a 5 600-line C++ file (all in a namespace) / 3 250-line TypeScript | 558 ms / 203 ms (was 959 ms / 292 ms) |

To find where a frame goes, time `logic` and `ui` separately and bisect `ui()` with
`Instant::now()` prints around its panels — that is how the PATH lookup was found. Remove the
prints before committing.

- **Work that grows with the change, not the view, leaves the UI thread**: lining up the blocks
  of a side-by-side diff (`inline_block_diff`, ~10 ms for a rewritten block of 16 000
  characters) runs on the UI thread only up to `SYNC_ALIGN_CHARS`; the rest goes to
  `AlignWorker` and the layout is built again when it answers. Syntax colours are found on their
  own worker. Measure a frame that builds a layout (`bench_code_diff`'s first frames), not only
  steady scrolling.
- **Syntax colours on all the cores, without changing one**: a document of 1 000+ lines is cut
  into parts that other threads read from a *guess* of the grammar's state (its top level, or
  the state learned at a cut whose line starts the same way); the worker reads the parts in
  order and, where a guess was wrong, reads again only until its state equals one the guessed
  reading kept at a checkpoint (`syntax::highlight_in_parts`). syntect's `ParseState` and
  `HighlightState` are `Eq`, so the colours are always one reading's
  (`highlighting_in_parts_on_several_threads_gives_the_colours_of_one_reading`). Helpers join
  after 25 ms and leave a core free (a short diff never takes the cores its click needs), and
  stop after three parts in a row whose guess was wrong for most of them, so a document the
  guesses don't fit reads at one thread's speed. The first lines are published every 150 ms
  (`Highlights::complete` false); the editor keeps an earlier text's full colours over them.
  Measure with `cargo run --release -p ctrlgit-ui --example bench_syntax [files]`, not a test:
  the test binary's counting allocator makes allocating threads wait on one atomic.

- **A full refresh brings what the frame that shows it would compute**: the refresh's thread
  also walks the new rows from HEAD (`branch_menu::Reachable`, handed to the graph with the
  layout: the details panel's and the menus' "on HEAD's branch") and searches them for the
  graph search, beside the layout (`refresh::RefreshAhead`, each answer taken only for the rows,
  commit and query it was found for), and what the new state replaces is freed on a thread
  (`worker::free_on_thread`: 88 ms for 283 000 kernel rows, 25 ms for their hash index). A walk
  beside the layout uses the layout's index (`AncestryWalk::new` with `hash_to_idx`) rather than
  a map of its own: 26 MB more at once otherwise, while the old rows are still alive. Pages
  appended are searched alone (`graph_search_rows_appended`).

- **Work on rows appended goes on from where it stopped**: the rows reachable from HEAD
  (`branch_menu::Reachable`: a flag per row, 300 KB on 300 000 rows, and the commits reached
  past the rows) go on over each page from those commits with the graph's own map of the rows
  (`GraphCanvasState::rows_index`), instead of walking every row again; their answers are the
  ones a walk of all the rows gives, tested on generated histories paged at random. Do the
  same for any answer over the rows that a page appended can only extend.

- **An answer over the whole history is found once, not per frame or per click**: whether a
  commit is in another's history (`GraphCanvasState::is_ancestor`) is a lookup in HEAD's
  reachable rows, or a walk with the graph's map kept per pair for the rows held
  (`branch_menu::Ancestry`), asked only while that map is the rows'; menus drawn every frame
  they are open, and the details panel on each commit selected, ask it. Anything a menu or a
  panel shows that depends on the whole history goes through such a cache, never a walk in the
  draw code.

Known remaining costs worth attacking next: the first question of a pair other than "in
HEAD's history" after the rows change walks them once with the graph's map (a commit's menu
240 000 rows deep in the kernel: one 21 ms frame when it opens, then 6 ms); HEAD's reachable
rows are walked on the UI thread once when no refresh brought them (a cached tab shown again,
rows laid out here; not measured); the heap figures of `bench_graph` on the kernel vary by about 60 MB
between identical runs (peak 781-845 MB, end 484-548 MB), compare several runs; and
the graph's rows themselves
stay in memory (about 1.1–1.3 KB a row live on the kernel: text 390–430 B, the `Row` structs about 150–200 B, lanes
about 220 B, the hash index about 80–100 B; the whole kernel, 1 510 633 rows, holds 1.67 GB at the end and peaks at
3.26 GB during its six full re-reads, which the roadmap's F1 removes); the sidebar still visits every row of its open
sections, builds the branch trees and (with a filter) lowercases every name each frame (1.8 ms
with 9 400 refs on Linux; on Windows 2.1 ms, 2.5–4 ms with a filter typed, 1.7 ms even when the
filter shows no row, 0.5 ms on GIMP's 1 400 refs — `bench_sidebar`; accepted as is in the code
review, the fix is keeping the lowercased names and built trees until the refs or the filter
change); the working changes as a tree compare the whole list each frame to know
whether to build the tree again (0.7 ms with 50 000 files); Ctrl+P searches all the files on each
key (33 ms with 80 000); the graph keeps a line of each commit's description (at most 200 bytes), read with the log: 4% on loading 30 000 commits (565 → 590 ms) and 0.8 MB more without bodies, what the rows show; syntax colours cost about 0.9 s of a core per
10 000 lines (syntect with the pure Rust regex engine, chosen to build without C on every
platform), split over the cores for long documents but read again from the top on every edit
in the file editor (no reuse of the states of the lines above the edit); with `diff.algorithm=histogram` (in the user's
config) the benchmark's 100k-line diff takes 8 s to read in process (`git diff` itself takes
about a minute on it); `get_compare_files` still starts `git diff --name-status` once per
comparison (gix lacks git's exact rename detection here); `config_stamp` still probes 6–8
files once per request (each a file open under an antivirus); the first frame of a very long
conflict output (egui lays out the whole `TextEdit` once: 150 ms for 20 000 lines, then it reuses the laid-out lines); in colour, an edit of a long file still builds the coloured text whole and hashes every line to find the ones it changed (the 69 ms of a pick in `conflicts-code`), *Take all* lays nearly every line out again (310–380 ms), and the colours of a new text arriving lay out again every line whose colours changed (a 530–600 ms frame on 20 000 lines of Rust, as before); a Ctrl+F query
that matches a third of a 100k-line diff costs about 20 ms a key, twice the search, since the
current match it selects searches for its occurrences too.

## Review checklist

- [ ] Nothing in `ui()`/`logic()` touches the filesystem, PATH, config or a process.
- [ ] Per-frame work is O(visible), not O(files / commits / lines); no per-frame O(n)
      allocations.
- [ ] No git process per file; long path lists are batched; reads are in process.
- [ ] Several in-process reads for one request share one configuration check
      (`config_checked_once`, `config_checks(root).spawn` for the threads it starts).
- [ ] New background reads are cancellable (epoch) and bounded in concurrency.
- [ ] New caches have a byte bound, an eviction order and an owner that frees them.
- [ ] Cached data is tied to its text (`Arc` + `Weak`), never to a bare pointer and length.
- [ ] Summaries of the whole document (the ruler) cost O(pixels); state derived from the
      selection is rebuilt only when it changes.
- [ ] Benchmarked in release on the large repositories when the change touches a hot path,
      before and after, and no benchmark or behavior got worse (Rule 0).
