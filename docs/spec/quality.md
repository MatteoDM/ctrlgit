# Quality

What CtrlGit must be besides doing its features, in order of importance, and the scenarios that say it with numbers.
Each scenario names what checks it. Three kinds of check exist, and the table says which:

- **a test**: part of `cargo test --workspace`, run before every commit (`verify` skill) and on the Windows node
  (`scripts/win.sh test`); it fails when the scenario breaks.
- **a benchmark**: an `#[ignore]` test (`crates/ctrlgit-core/tests/bench_*.rs`, `crates/ctrlgit-ui/src/app/e2e_tests/
  bench.rs`) run by hand in release on the large repositories of `scripts/bench_repos.py`. It prints medians, p90 and
  maximum, and **asserts no number** but two, which fail over the budgets of QA15–QA19: `bench_budgets` and
  `bench_status`. The figure in the table is the reference of the `performance` skill or of
  `docs/reviews/MISURA_BASE_0.31.md`, and a change on a hot path reports it before and after.
- **the Performance Report** (*Help → Performance Report*): measures the repository open in the real window against
  the thresholds of criterion 3 of the 1.0 and copies the text. It is the only measure of a corporate antivirus.

"No test" is said where nothing checks the scenario.

The reference machines are the two nodes of `docs/reviews/MISURA_BASE_0.31.md`: Linux (i5-8400, SATA SSD, btrfs,
git 2.56.0) and Windows 11 (i5-10400T, NVMe, git 2.56.1.windows.2 with `core.fscache`, Defender's real-time protection
off). "The 100 000-file repository" is `scripts/bench_repos.py files`: 100 001 tracked files, 1 000 commits, 20 files
changed and 2 untracked.

## The goals

1. **Nothing lost without asking** (safety). An action never deletes, without a question, what git does not keep;
   when it deletes as git does, it says so first, and most actions can be undone. This comes before speed: the working
   tree's guard reads before every action that throws files away (D6), even where that costs a *Hard Reset* nine git
   processes instead of one.
2. **Git decides** (functional suitability). An action runs the command a user would type, and an in-process read
   gives exactly git's answer or leaves it to git (D3, D15). Traded: reads that gitoxide cannot reproduce stay with
   git and stay slow.
3. **Fast on very large repositories, on Windows under an antivirus** (performance efficiency). No git and no
   filesystem probe per frame, lists and diffs virtualized, caches bounded (D4, D5). Traded: simpler code (two paths
   for every read, layouts computed on threads, epochs), and new features (criterion 7 of the 1.0 stops them for a
   period of use).
4. **The same on Windows and Linux** (portability, compatibility). macOS is traded away for the 1.0 (D19).
5. **Set up and understood inside the window** (interaction capability). Every action in the command palette, its
   prerequisites said before it fails (D14).

Maintainability is held by the tools the project runs (clippy with `-D warnings`, `cargo fmt`, tests that read the
sources), not traded for any of the above; the shape of features is the subject of D1.

## Scenarios

### Safety: nothing lost without asking

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA1 | A discard of files, the bin on (default) | Every file git is about to delete or rewrite is in the system's bin first; if the bin refuses, git does not run | the files in the bin are exactly those git removed | test: `tests/discard_to_trash.rs` (`discarded_files_go_to_the_bin_and_git_restores_the_tracked_ones`, `a_deletion_git_refuses_after_the_bin_took_the_files_says_where_they_went`) |
| QA2 | Every discard, the autostash and *Put Back*, on one repository holding every case at once (nested, bare and broken repositories, *Assume Unchanged*, ignored files, submodules) | Each does what its preview said, nothing more | the working tree after equals the preview, bin on and off | test: `tests/discard_invariants.rs`; generated cases: `tests/discard_invariants_generated.rs` (more with `CTRLGIT_INVARIANT_CASES`) |
| QA3 | A command that deletes or rewrites working-tree files is added anywhere | It is written in `ops/working_tree_guard.rs`, or the test fails | 0 such commands outside the module, but the one listed exception | test: `tests/working_tree_rewrites.rs` (`only_the_guard_throws_away_or_rewrites_the_working_tree`); the other roads and CtrlGit's own deletions: `tests/other_ways_to_lose.rs` |
| QA4 | A force push after the background fetch moved the remote branch | The lease refuses; someone else's commits are never removed | push refused, remote unchanged | test: `tests/test_push_ops.rs` (`force_with_lease_refuses_after_a_background_fetch`, `force_with_lease_refuses_when_the_remote_moved_since_the_last_fetch`) |
| QA5 | Undo after a merge, a pull, a rebase or during an operation in progress | Refused, with a sentence saying why | no ref moves | test: `tests/ops_workflows_e2e.rs` (`undo_refuses_a_merge_a_pull_or_a_rebase`, `undo_refuses_during_a_merge_stopped_at_a_conflict`) |
| QA6 | `Ctrl+Z` while typing a commit message | Only the typing is undone | the branch does not move | test: `e2e_ctrl_z_while_typing_does_not_undo_a_commit` |
| QA7 | `config.json` with one value of the wrong type, cut short, or not UTF-8 | Only that value resets (or, for an unreadable file, all of them), the file as it was is kept as `config.json.bak`, the status message says so | 0 other settings lost | test: `config.rs` (`one_unreadable_value_keeps_the_other_settings`, `a_file_cut_short_is_kept_and_said_to_be_unreadable`, `a_file_not_utf8_costs_only_its_wrong_character_and_is_kept_byte_for_byte`). A file that exists but cannot be opened is not covered: [data.md](data.md#versions) |
| QA8 | *Hard Reset* on Windows with a file held open by another program, bin on or off | Refused before the bin or git touch anything, naming the file (decided in the 0.34 plan, D-E); a program that opens the file after the look, or a running `.exe` of the repository, can still stop it halfway, which the message then says with what the bin took | 0 files moved or written when refused | test: `tests/hard_reset.rs` (`reset_hard__a_file_held_open_refuses_before_anything_is_touched`, Windows) |

### Functional suitability: git decides

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA9 | Any commit detail, diff, status or refresh read in process | The same result as the git command it replaces, in everything the app shows or uses | 0 differences on the fixtures under every diff option, commits in ISO-8859-1 (every name of it, the header among the others) and in encodings left to git (Shift_JIS, ISO-8859-2, cp1252, unknown, empty, a NUL) included; 16 206 diffs identical on seven real histories (`ab3657d1`) | test: `tests/inproc_vs_cli.rs` (its Latin-1 fixtures: `graph_log_matches_git`, `graph_show__a_latin1_commit_reads_in_process_as_git_log_reencodes_it`, `graph_select_commit__the_detail_of_a_latin1_commit_is_what_git_show_gives`, `pr_proposal__a_latin1_commit_gives_the_title_and_body_git_gives`, `graph_show__a_commit_in_an_encoding_not_decoded_here_is_left_to_git`); on a real history: the same with `--ignored` and `CTRLGIT_COMPARE_REPO` |
| QA10 | `ctrlgit.git.inProcessReads` off | Every read runs its git command and gives the same result | 0 gix reads shown | test: `tests/inproc_setting.rs` |
| QA11 | A history whose commit dates are out of order (a clock behind) | The graph's walk, ahead/behind and the commits a push sends are git's, in git's order | equal to `git rev-list` on random histories, with and without a commit-graph | test: `the_commits_and_their_order_are_git_revlists_whatever_the_dates` (`git/inproc_walk.rs`), `tests/inproc_clock_skew.rs` |
| QA12 | Scrolling to the end of a history, page after page | The rows are those of one full read of as many rows | same hashes, parents and order; the Linux kernel scrolls to its last row | test: `tests/history_pages.rs`; 700 000 Linux kernel commits: benchmark `bench_history_pages`; the whole kernel, every ref (1 510 633 rows): `bench_graph_navigation` with `CTRLGIT_BENCH_DEADLINE_SECS`, 279 s to the last row, 1.67 GB live at the end, peak 3.26 GB, 1 286 MB live at a million rows (1 379 MB before the rows were made lighter), one frame over 100 ms (109 ms) in 252 108 (Linux node, 18/12/2026; before, stopped at 1 464 729 rows after 600 s) |
| QA68 | Random actions on random histories, often one before the other was read: commits, resets, merges, stashes, solo, hidden refs, a folder, pages, a search, another tab | The graph drawn is the one git gives, laid out from nothing: rows, lines, what is painted, names | 0 wrong graphs. 31/12/2026, 120 histories of 60 actions: Linux 9 073 graphs, 0 wrong, 111 s; Windows 9 066, 0 wrong, 935 s. On Linux 1 920 more with new seeds: 0 wrong | test: `e2e_tests/graph_shown.rs`, a few seeds with the suite; whole by hand: `graph_show__the_whole_proof_of_the_graph` |
| QA13 | An action cannot run now (no repository, an operation in progress, ...) | The palette lists it dimmed with the reason, before it fails | every `PaletteCommand` has a reason | test: `every_command_says_when_it_can_run`, `every_command_is_listed_once_with_a_category_and_its_own_title` |
| QA14 | *Interactive Rebase onto*, cherry-pick or revert of 900 commits, on Windows | The plan runs; no command line passes Windows' 32 767 characters | longest line 189 characters (was over 32 767 from 800 commits) | test: `tests/interactive_rebase_onto.rs` (`a_rebase_onto_a_branch_with_900_of_its_commits_lists_and_replays_the_rest`, `an_interactive_cherry_pick_of_900_commits_is_planned_in_four_short_commands`, `a_revert_of_900_commits_runs_with_short_command_lines`); benchmark `bench_rebase_onto` |

### Performance efficiency

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA15 | Any frame, any repository size | `logic()` + `ui()` stay within the frame budget | < 4 ms; idle graph frame 0.2 ms; 9 399 refs and 50 001 changes 3.45 ms | test: `budgets.rs::graph_show__e2e_a_frame_draws_what_is_on_screen_whatever_the_repository` (what a frame draws, not its time); benchmark `bench_budgets` fails over 4 ms (0.8 ms Linux, 1.1–1.4 ms Windows); also `bench_graph_navigation`, `bench_workflows`, `bench_sidebar` |
| QA16 | Opening the 100 000-file repository | The graph is drawn | ≤ 3 s (criterion 3); measured 0.11–0.14 s Linux, 0.30–0.36 s Windows | test: `budgets.rs::repo_open__e2e_the_git_processes_do_not_grow_with_the_repository`; benchmark `bench_budgets` fails over 3 s; Performance Report |
| QA66 | Opening a repository with 600 submodules, the trust check included | The graph is drawn, with as many git processes as with two submodules | ≤ 3 s on Windows (0.34 plan, phase 7); Windows node 1.8–1.9 s and 4 processes with `ignore = all` (was 28.5–28.9 s, 1 804), 2.5–2.6 s (3.2 s the first time) with the submodules' files looked at (was 29.2–30.1 s); Linux 0.27–0.29 s and 0.54–0.61 s, 3 processes (was 0.90–0.93 and 1.45–1.72 s, 1 802) | test: `budgets.rs::repo_open__e2e_the_git_processes_do_not_grow_with_the_submodules`; benchmark `bench_open_submodules` fails over 3 s |
| QA17 | The working tree's status read again after a change, 100 000 files | No slower than git | ≤ 1.2 × `git status` on the same machine (criterion 3); Windows node 1.04–1.16 × (was 1.64–1.71 ×: untracked files walked on several threads, `MISURA_FASE1_0.32.md`), Linux 0.78–0.91 × (was 1.03–1.12 ×); the work computer not measured yet | test: `refresh_ops.rs::changes_list__the_status_after_a_change_starts_no_git_process_whatever_the_files`; benchmark `bench_status` fails over 1.2 ×; Performance Report; roadmap, *Alta priorità* |
| QA18 | Scrolling the graph and the lists, 100 000-file repository | No frame stalls | no frame over 50 ms (criterion 3); longest 4.4 ms Linux, 28 ms Windows | the test of QA15; benchmark `bench_budgets` fails over 50 ms; Performance Report; also `bench_graph_navigation`, `bench_sidebar` |
| QA19 | A click on stage, discard of a file, or a diff | The window does not stop | ≤ 100 ms (criterion 3) and, for a diff, until it shows; measured at most 15 ms Linux, 32 ms Windows. A stage shows in 0.17 s Linux, 0.35 s Windows; a discard in 0.16 and 0.41 s; an unstage in 0.18 and 2.3 s (git's own time) | test: `budgets.rs::stage_files__e2e_a_click_on_diff_stage_or_discard_leaves_the_window_thread_alone` (no git process, no counted read on the window's thread); benchmark `bench_budgets` fails over 100 ms; Performance Report |
| QA20 | The idle refresh tick, and a full refresh, of an ordinary repository | No git process starts | 0 processes; idle tick with 5 000 changes 44 ms, full refresh 92 ms (Windows dev machine) | test: `tests/refresh_ops.rs` (`idle_refresh_runs_no_git_and_stashes_need_no_rev_list`, `full_refresh_runs_no_git_in_an_ordinary_repository`); times: benchmark `bench_workflows` |
| QA21 | Clicking through diffs and refreshing | No git process starts | 0 processes | test: `e2e_diffs_and_refreshes_start_no_git_process` |
| QA22 | Opening a conflict and saving it | Only `git add` runs | 1 process; 200-line conflict drawn in 11 ms (was 360 ms and 10 processes) | test: `e2e_opening_and_saving_a_conflict_runs_only_git_add`; times: benchmark `bench_conflicts` |
| QA23 | One request (a diff, a conflict, a full refresh) | The configuration files git reads are looked at once | 7 probes (was 63 and 70) | test: `tests/config_checks.rs` (`a_request_checks_the_configuration_files_once`) |
| QA24 | Loading 300 000 commits of the Linux kernel | Memory and frames stay bounded | heap 0.5 GB, worst frame 22 ms, 0 frames over 100 ms | benchmark `bench_graph` with `CTRLGIT_BENCH_MAX_ROWS=300000` |
| QA25 | Compare of 5 000 changed files | Costs what is on screen, freed when left | scroll frame 0.5 ms, jump 7 ms, ≤ 48 MB of diff text kept; heap after leaving 5 MB (**measured 12.6 MB on both nodes in 0.31, not explained**) | benchmark `bench_compare_navigation`; roadmap, *Bassa priorità* |
| QA26 | A history view closed | Its reading stops and its commits are freed | the rows are dropped | test: `e2e_a_closed_history_stops_reading_and_lets_go_of_its_commits` |
| QA27 | A 100 000-line diff | Drawn and scrolled smoothly | unified idle / scroll 1.0 / 1.5 ms, side by side 2.2 / 2.9 ms (Linux) | benchmark `bench_workflows` |
| QA28 | Listing a GitLab group of 5 000 projects, server at 200 ms a page | Pages asked several per process | 11 curl processes, 4.2 s (was 51 and 12.5 s) | benchmark `bench_hosting_pages`; process counts asserted by its tests (`forge::curl_processes_started`) |
| QA29 | The trust check of a repository with 20 submodules, on Windows | Runs on a thread at opening | 186–191 ms, 3 git processes (was 443–451 ms, 22), the window never waits | benchmark `bench_opening_a_repository_with_submodules` (`tests/bench_submodules.rs`), `bench_trust_check` (`tests/repo_trust.rs`) |
| QA67 | The search for nested repositories after opening one with 200 000 folders | On a thread; only a command that may enter a submodule waits for it, once | a branch made right after opening: 0.4 s (Linux, debug), 4.0 s (Windows, debug); the next one 4 and 126 ms | measured by hand on 23/12/2026; ordinary sizes in `bench_fetch_submodules` (`tests/bench_fetch_submodules.rs`) |
| QA30 | *Hard Reset* with its question, 100 000 files | The guard costs little beside git's own reset | 9 git processes; Windows 193 ms question, 3 669 ms reset of which 3 490 ms `git reset --hard` | benchmark `bench_hard_reset` |

### Compatibility

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA31 | git 2.39 to 2.56 | Every test of `ctrlgit-core` passes | 0 failures with 2.39.5, 2.43.7, 2.45.4 and 2.56.1 | `scripts/test-guard-with-git.sh`, by hand; not in `cargo test` |
| QA32 | A git older than 2.39 | A warning above the graph, never a block | the app runs | test: `an_old_git_is_said_with_the_guard_tested_from_the_recommended_version` |
| QA33 | A repository extension CtrlGit does not know | One more line in the question; nothing refused | git's own refusals unchanged | test: `tests/unknown_extensions.rs` |
| QA34 | `GIT_DIR` or `GIT_WORK_TREE` in the environment that started CtrlGit | git runs in the repository shown | 0 commands sent elsewhere | test: `tests/repository_environment.rs` |
| QA35 | A file system monitor that misses a change | No action loses it, the refresh shows it | the change survives discard, worktree removal, submodule update, bisect | test: `tests/fsmonitor_missed_change.rs` |
| QA36 | GitHub (with organizations) and GitLab.com, real accounts | *Test Connection*, clone from the list, pull requests with filters, checkout, *Create Pull Request…*, CI status work | all steps pass | criterion 5 of the 1.0, by hand; tests against a fake server (`test_http.rs`); Azure DevOps and Bitbucket never tried with a real account: *Preview* |

### Interaction capability

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA37 | Very long branch, file and repository names | No text overlaps, is squeezed or cut at an edge in panels, menus, dialogs and Settings | 0 layout problems | test: `e2e_layout_survives_very_long_names`, `e2e_menus_dialogs_and_settings_survive_very_long_names` |
| QA38 | A screen reader, or a test, looks for a control | Every field and every hand-painted row has a role and a name | every dialog field, palette row and Settings page named | test: `e2e_dialog_fields_palette_rows_and_settings_pages_are_named` |
| QA39 | The interface text size raised | Icons and rows grow with it; nothing overlaps | 0 overlaps | test: `e2e_icons_grow_with_the_interface_text_and_nothing_overlaps` |
| QA40 | Any shortcut | One source for code, palette, menus and the Keyboard Shortcuts page; no two share keys | 0 duplicates, every shortcut listed | test: `no_two_shortcuts_share_keys`, `every_shortcut_of_the_window_is_on_the_shortcuts_page`, `shortcuts_are_named_for_each_platform` |
| QA41 | Every preset theme | Text readable on its backgrounds | readable contrast in every preset | test: `presets_have_unique_ids_and_readable_text` (`theme.rs`); a high-contrast theme passing WCAG is a roadmap item |
| QA42 | A user on Windows installs CtrlGit | SmartScreen's warning is explained before it is met | the guide and the release page say *More info → Run anyway* and `SHA256SUMS.txt` | criterion 9 of the 1.0; no test: the guide's *Installing and First Launch*, the README's *First launch warnings* and the release page's part, `packaging/release-notes.md` |

### Reliability

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA43 | A thread that must answer (refresh, Git action, local job, a reader) panics | It answers with an error naming the panic; no "running" flag stays set; jobs queued after it still run | 0 stuck states | test: `a_panic_becomes_an_error_naming_it`, `a_job_after_a_panicking_one_still_runs_and_cancel_fails_the_queued_ones`, `the_pool_still_serves_after_a_panic_poisoned_its_lock`, `e2e_a_panic_reading_the_list_of_compare_ends_the_loading_and_says_so`, `e2e_a_panic_reading_a_page_of_the_history_is_said_and_the_rows_are_read_again`, `diff_image_diff__a_panic_decoding_ends_the_loading_and_says_so` |
| QA44 | *Cancel* during a clone whose transport hangs | Returns at once, removes what it downloaded | returns at once | test: `tests/clone_cancel.rs` (`a_cancelled_clone_returns_at_once_even_when_the_transport_hangs`) |
| QA45 | *Cancel* during a checkout, a stash or a submodule update | What git left half done is said, with the files, and *Put Back* or *Finish* offered | the message names the files | test: `tests/cancelled_checkout.rs`, `tests/interrupted_ops.rs` |
| QA46 | *Cancel* in the last seconds of the guard's `git diff` on a touched tree, Windows | `index.lock` is not left behind | **reproduced: left after 28 s of a 32 s read**; offered for removal | benchmark `bench_cancel_diff_lock`; roadmap, *Bassa priorità* |
| QA47 | The keychain is slow or missing at startup | The first frame does not wait; tokens come a moment later; a save meanwhile keeps them | 0 tokens lost | test: `tests/secrets_pending.rs` (`the_first_load_does_not_wait_for_the_keychain_and_a_save_meanwhile_keeps_its_tokens`), `an_unreachable_keychain_keeps_the_secrets_for_this_session_only` |
| QA48 | The app panics | The panic and its backtrace are in `ctrlgit_crash.log` in the temporary folder, also without `RUST_BACKTRACE` | the file is written before anything else | test: `a_panic_writes_its_backtrace_to_the_crash_log_without_rust_backtrace` (`tests/crash_log.rs`), `main_forgets_the_repository_of_the_environment_before_anything_starts` (the hook installed by `main`) |
| QA49 | Four weeks of daily use on work repositories after the last new feature | No new blocking or important defect in the last two; the crash log empty | criterion 7 of the 1.0 | by hand; no test |

### Security

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA50 | Opening a repository whose configuration or hooks would make git run its own programs | Nothing of it is read before the user trusts it; an ordinary repository opens directly | the check itself runs nothing | test: `tests/repo_trust.rs` (`an_ordinary_repository_runs_nothing`, `settings_hooks_and_included_files_that_run_commands_are_listed`), `tests/repo_trust_what_git_takes.rs`, `tests/trust_keys_cover_git.rs` |
| QA51 | A branch, tag, revision or remote named like an option (`-f`, `--output=…`) | Refused before it reaches git | 0 such arguments passed | test: `tests/option_like_names.rs` |
| QA52 | Tokens and API keys saved, or found in an older `config.json` | In the keychain only; never in `config.json` or its backups | 0 secrets in the files | test: `tokens_and_keys_are_saved_in_the_keychain_and_never_in_the_config_file`, `old_config_files_move_their_secrets_to_the_keychain` (`secrets.rs`) |
| QA53 | A request to a hosting service, and a redirect to another host | The token goes on curl's standard input, never on its command line; it does not follow a redirect to another host | token absent from the process list and from the second host | test: `tests/forge_redirects.rs`, `tests/forge_env_tokens.rs` |
| QA54 | A commit message asked of an AI provider | The diff reaches one recipient, on its standard input; what looks like a secret is shown and sent only on *Send to AI* | 0 recipients after a failure | test: `tests/ai_recipient.rs` (`a_diff_reaches_one_recipient_on_its_standard_input_and_nobody_after_a_failure`) |
| QA55 | A folder with no `.git` of its own inside a bare repository's files | git refuses it (`safe.bareRepository=explicit`) | 0 hidden bare repositories used | test: `tests/hidden_bare_repository.rs` |
| QA56 | The Markdown preview follows a link or an image | Only regular files inside the repository are read | 0 reads outside | test: `tests/contained_reads.rs`, `tests/contained_windows.rs` |

### Maintainability

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA57 | Before every commit | Build, the workspace suite, clippy and formatting pass | 0 failures, 0 clippy warnings (`-D warnings`), `cargo fmt --all --check` clean | the `verify` skill's commands, run by hand; the CI runs them again after a push |
| QA58 | A dialog of the main window opened anywhere but `open_dialog`, or an answer that writes `prompt_modal` | The suite fails | 0 such places | test: `crates/ctrlgit-ui/tests/dialog_openings.rs`, `dialog_actions_root.rs`, `background_answers_open_dialogs_only_through_offer_modal` |
| QA59 | A user-facing feature added | It has its palette command, setup path and tests, a `CHANGELOG.md` line and the user docs in the same commit | the `feature-completeness` checklist | partly by tests (QA13, QA40); the docs and changelog: no test |
| QA60 | The full test suite after a build | Runs in about one to two minutes | 1–2 min | no test |

### Portability

| # | When | What must happen | The measure | Checked by |
| --- | --- | --- | --- | --- |
| QA61 | The suite on Windows | Passes natively, as on Linux | 0 failures | `scripts/win.sh test`, by hand on the Windows node |
| QA62 | A diff tool that is a `.cmd` or `.bat` file, and a file name with `&` | The tool starts with its arguments quoted for `cmd.exe`; nothing else runs | 0 commands injected | test: `tests/diff_tool_batch.rs` |
| QA63 | *Open in Diff Tool* on many selected files, Windows | The tool starts | **fails above 834 paths of 28 characters** (about 460 of 60) | benchmark `bench_difftool_paths`; roadmap, *Bassa priorità* |
| QA64 | macOS | The libraries pass clippy for `aarch64-apple-darwin` | Actions builds the binary for each release and its tests run there; nobody has opened it | clippy cross-check, by hand; no test of the binary (D19) |
| QA65 | Display scale at 125 % and 150 %, Windows 10 and 11 | The window and its text fit | live checks of criterion 4 of the 1.0 | by hand; no test |
