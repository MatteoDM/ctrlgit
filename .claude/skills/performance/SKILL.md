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

- **Lists**: `ScrollArea::show_rows` for fixed-height rows; for trees, flatten the visible rows
  once (rebuilt when the tree, the filter or a fold changes) and `show_rows` them
  (`app/compare_view.rs`, `FileList`). `panel_kit::skip_offscreen_row` still walks every row —
  fine for hundreds, not for 50 000.
- **Variable heights** (the Compare stream): `ScrollArea::show_viewport`, prefix sums of
  measured or computed heights, draw only the items in the viewport, and keep an anchor (the
  item at the top and its offset) so items above changing height don't move what is on screen
  (`compare_view::Stream`). Pad the content to the full computed height, and turn off
  `scroll.kinetic.rubber_band` when you set offsets yourself, or egui springs the view back.
- **Long text** (diffs): skip invisible rows arithmetically, as one block of space
  (`diff_view::visible_rows`), and build per-row data only for the visible range
  (`split_rows_in`). Don't measure every line every frame: cache derived metrics keyed by the
  content (`split_widths` in egui temp memory).
- **No per-frame allocations proportional to n**: no `to_lowercase()` of every path to filter,
  no `clone()` of the file list, no `format!` per hidden row, no `Vec` of all rows. Compute when
  the input changes and keep it (`compare_list` is rebuilt only when the comparison or the
  filter changes).
- Lookups by path in a loop over paths: use a `HashMap<path, index>`, not `iter().find` or
  `Vec::contains` (quadratic).

## Rule 3 — read in process, batch what must be `git`

- Reads go through gix in `git/inproc.rs` / `inproc_state.rs` with a `git` fallback when gix
  can't reproduce git's output (see `docs/ARCHITECTURE.md` 3.2). A new read should do the same,
  and get a row in `tests/inproc_vs_cli.rs`.
- Writes use `git`, but **never one process per file**: pass all paths to one command, split by
  `ops::command_line_batches` (Windows cuts a command line at 32 767 characters — staging
  thousands of files in one command used to fail there). `discard_files` went from `2N + 1`
  processes to at most 4. If a batch fails, retry its paths one by one so the others still apply
  (`run_or_one_by_one`).
- Checks around an operation (does this ref exist, the latest stash, unresolved conflicts) are
  reads: do them in process (`reference_exists`, `latest_stash`, `unmerged_paths`).
- Resolve a revision once (`ops::resolve_commit`) and pass the commit id to every later read:
  no `rev-parse` per file, results cacheable by id (`inproc_cache`), and no surprise if the
  branch moves meanwhile.
- Assert the number of processes in tests: `git_commands_since` (UI e2e) /
  `get_git_command_log` (core) — see `discarding_many_files_runs_a_few_git_commands`.

## Rule 4 — the filesystem on Windows

- One `metadata()` = open + query + close, each inspected by the antivirus (~30 µs here, far more
  on a corporate laptop). A directory listing returns size and time of all its entries at once,
  and `DirEntry::metadata()` costs nothing extra on Windows. For many files in few directories,
  list the directories (`gitdir::file_stamps`): the refresh tick with 5 000 changed files went
  from 222 ms to 44 ms.
- Prefer the watcher and fingerprints (`history_fingerprint`) to re-reading.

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
  `DIFF_MEMORY_BUDGET` with eviction farthest from the view first.
- An owner that frees it when the view closes: leaving Compare calls
  `release_compare_memory` (its diffs, the core cache's copies, spare gix handles). The old
  Compare kept every diff it ever loaded (235 MB after a 5 000-file comparison, GBs on a real
  one) until the next comparison.
- Count duplicates: a diff in the UI cache *and* in the core cache is paid twice.
- `HashMap::clear()` keeps the allocation; replace the map (`= HashMap::new()`) or
  `shrink_to_fit()` when freeing memory is the point.

## Measure, don't guess

Build the large repositories once (a few seconds each), outside the project:

```bash
python scripts/bench_repos.py compare <scratch>/big-compare     # 5 000 files changed
python scripts/bench_repos.py history <scratch>/big-history     # 30 000 commits, 5 000 changes, a 100k-line diff
```

Then, in release mode (debug is 10–50× slower and misleading):

```bash
CTRLGIT_BENCH_REPO=<scratch>/big-compare cargo test --release -p ctrlgit-ui --lib bench_compare -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<scratch>/big-history cargo test --release -p ctrlgit-ui --lib bench_graph -- --ignored --nocapture
CTRLGIT_BENCH_REPO=<scratch>/big-history cargo test --release -p ctrlgit-ui --lib bench_workflows -- --ignored --nocapture
```

They print median/p90/max frame times (with tessellation, as the window does) and the heap the
test binary holds (`live_mb`, a counting allocator in `e2e_tests.rs`). Run them before and after
a change and put both numbers in the commit message. Reference numbers on the Windows 11 dev
machine, after the work that introduced this skill:

| Benchmark | Number |
| --- | --- |
| idle frame on the graph | 0.2 ms (was 37 ms) |
| Compare, 5 000 files: scroll frame / jump until shown | 0.5 ms / 7 ms (was 22 ms / 69 ms) |
| Compare, scrolling through every file | 0.9 ms (was 172 ms with all loaded) |
| heap after leaving Compare | 5 MB (was 235 MB) |
| idle refresh tick, 5 000 changes / full refresh | 44 ms / 92 ms (was 222 ms / 347 ms) |
| 100k-line diff, side by side | 7 ms per frame (was 17 ms) |

To find where a frame goes, time `logic` and `ui` separately and bisect `ui()` with
`Instant::now()` prints around its panels — that is how the PATH lookup was found. Remove the
prints before committing.

Known remaining costs worth attacking next: `parse_diff` runs every frame for the open diff
(3 ms on 100k lines — cache an owned parse); `get_compare_files` still starts `git diff
--name-status` once per comparison (gix lacks git's exact rename detection here); `config_stamp`
probes five config files on every in-process read.

## Review checklist

- [ ] Nothing in `ui()`/`logic()` touches the filesystem, PATH, config or a process.
- [ ] Per-frame work is O(visible), not O(files / commits / lines); no per-frame O(n)
      allocations.
- [ ] No git process per file; long path lists are batched; reads are in process.
- [ ] New background reads are cancellable (epoch) and bounded in concurrency.
- [ ] New caches have a byte bound, an eviction order and an owner that frees them.
- [ ] Benchmarked in release on the large repositories when the change touches a hot path.
