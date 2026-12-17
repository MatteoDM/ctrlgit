---
name: write-tests
description: Write or fix CtrlGit tests — ctrlgit-core integration tests against throwaway git repositories, and headless egui end-to-end tests that drive the whole CtrlGitApp with synthetic clicks and keys. Use when adding tests for a feature or bug fix, when a test is flaky or fails on Windows/macOS CI, or when asked how the test suite works.
---

# Write CtrlGit tests

All tests use real `git` on temporary repositories. Hard rules, because CI runs on Linux,
Windows and macOS and developers run the suite on their own machines:

- **Never** touch the developer's repositories, `$HOME` or real config. Every fixture lives under
  `std::env::temp_dir()` with a unique name (pid + nanos + counter) and is removed in `Drop` or at
  the end of the test.
- Every fixture repo sets `user.name`, `user.email` (`*@example.invalid`) and
  `core.autocrlf false`, and inits with `-b main` — otherwise results differ per machine/OS.
- Use `-q` on git setup commands and assert they succeeded with stderr in the message.
- Compare paths after `canonicalize()` (macOS `/var` → `/private/var`, Windows `\\?\` and the
  runners' short `C:\Users\RUNNER~1`): a path a test waits for the app to show is canonical too.
- A key in a label comes from `crate::keys::Shortcut` (`hint`, `label`), never written by hand:
  macOS names `Shift+F7` `⇧F7` and `Ctrl+Z` `⌘Z`, and only the CI's macOS runner would see it.
- A core test that compares a nested repository's `.git` before and after turns off git's
  automatic maintenance in the fixtures (`-c maintenance.auto=false` in its `git`, and
  `maintenance.auto false` in a bare repository it pushes to, whose `receive-pack` gets no `-c`):
  the commit's `maintenance run --auto --detach` took `maintenance.lock` mid-test on macOS.
- No sleeps for correctness; poll for a condition with a bounded loop (`run_until`).
- Anything that calls `save_config` or `load_config` must run in an isolated child process (below).

## Core integration tests — `crates/ctrlgit-core/tests/*.rs`

Each file is its own crate and copies a small fixture helper (there is no shared test-utils crate;
keep it that way unless asked). The canonical shape, from `test_conflict_ops.rs`:

```rust
static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn new() -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir()
            .join(format!("ctrlgit_<topic>_{}_{}", std::process::id(), nonce));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        Self(root)
    }
    fn path(&self) -> &Path { &self.0 }
}

impl Drop for TestRepo {
    fn drop(&mut self) { std::fs::remove_dir_all(&self.0).expect("remove temporary repository"); }
}

fn git(root: &Path, args: &[&str]) -> String { /* Command::new("git"), assert success, return stdout */ }
```

Then build the exact state you need with `git(...)` (a merge conflict, a stash, a bare remote for
push tests — see `test_push_ops.rs`), call the `ctrlgit_core` function under test with
`repo.path().to_str().unwrap()`, and assert on the repository with `git(...)` afterwards.

Files by topic: `test_repo.rs` (state assembly), `test_stash_ops.rs`, `test_push_ops.rs`,
`test_conflict_ops.rs` (merge/delete-modify/submodule conflicts), `ops_workflows_e2e.rs`
(multi-step workflows), `public_api_e2e.rs` (parsers, discovery, config, watcher, command log),
`test_live_repo.rs`, `ai_recipient.rs` (stand-ins for the AI CLIs, in an isolated child: a real
CLI must never run in a test).

Config round-trips use the isolated-child pattern in `public_api_e2e.rs`
(`config_load_save_round_trips_in_an_isolated_process`): the test re-executes its own binary with
`--exact <name>` and `XDG_CONFIG_HOME` pointing to a temp dir. It is `#[cfg(target_os = "linux")]`
because only Linux honours `XDG_CONFIG_HOME`.

## Headless UI end-to-end tests — `crates/ctrlgit-ui/src/app/e2e_tests/`

These live inside the crate (`#[cfg(test)] mod e2e_tests;` in `app.rs`) so they can build a
`CtrlGitApp` with `from_context` and read its private state. The harness and the helpers
(`Driver`, `run_isolated!`, fixtures) are in `mod.rs`; the tests are in one file per topic
(`branches.rs`, `changes.rs`, `conflicts.rs`, `diffs.rs`, `stash.rs`, `settings.rs`, ...), and a
new one goes in the file of its topic. Template:

```rust
#[test]
fn e2e_<area>_<behaviour>() {
    run_isolated!("e2e_<area>_<behaviour>", |area| {  // name MUST equal the fn name
        let repo = fixture_repo(area);                 // 2 commits + unstaged edit to dir/b.txt
        let mut d = Driver::open(&repo);               // waits until repo_state has changes

        d.click_label("Stash");                        // find widget by visible/accessible label
        d.run_until("the working tree to be stashed", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
        });
        assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
    });
}
```

- `run_isolated!` re-runs the test in a child process with `XDG_CONFIG_HOME` and `HOME` set to a
  temp area, because the app saves config on many clicks. Git reads only the area's `.gitconfig`
  (`GIT_CONFIG_GLOBAL`) and no system file (`GIT_CONFIG_NOSYSTEM`): the CI runners have Git LFS's
  filter there; a test that needs a system file sets `GIT_CONFIG_SYSTEM` and removes
  `GIT_CONFIG_NOSYSTEM` (`large_repos.rs`). The macro adds the test's module
  (`module_path!()`); the string must match the test function name exactly, and a child that ran
  no test fails the parent ("ran no test"). The child looks for `gh`, `glab` and the AI CLIs only
  in `cli_folder(area)` (`CTRLGIT_CLI_PATH`): a real CLI is never started, and a stand-in goes
  there. Nothing the test starts may outlive it: a process still writing in the area makes the
  cleanup fail ("Directory not empty", with what was left), as the real `gh` did. Git's own
  background work counts: since git 2.47 a commit, merge, rebase, `am` or fetch ends with
  `git maintenance run --auto --detach`, which under load took `.git/objects/maintenance.lock`
  during the cleanup. `run_isolated_in` turns it off in the area's `.gitconfig` (the child's
  `HOME`); a test that needs automatic maintenance turns it back on in its repository.
- A count compared before and after an action (`refresh_epoch`, git commands) is taken before
  anything can change it: the graph asks for a page as soon as it draws the first rows, and on
  a loaded machine that page comes back during the first `settle`. Compare with the read that
  opened the repository (`Driver::open_with_config_and_its_read`), or put what the action
  should reach past that first page.
- `Driver` feeds `RawInput` through the same `logic` + `ui` path eframe uses on a 1440×900
  viewport, and finds widgets through AccessKit and painted text. Helpers: `click_label`,
  `click_label_below_toolbar` (when the label also exists in the toolbar), `context_click_label`
  (right-click), `click`/`click_with(pos, button)`, `key(Key, Modifiers)`, `type_text`, `settle`,
  `run_until(what, predicate)`, `has`, `count_text`, `toggled`, `visible_labels` (print it when a
  label is not found). A new dialog goes through `exercise_window` (its controls used one by one,
  the window still whole and inside the screen after each, `assert_window_on_screen`).
- Git actions started with `run_git_action_async` and refreshes run on threads: after a click that
  runs git, always `run_until` the resulting `app.repo_state`, never assert immediately.
- `idle(app)` (`e2e_tests/hooks.rs`) is true while a read started by a click is still on its
  thread (`read_then`: the autostash question's read, a plan's read): no job runs yet. Wait for
  `app.reads_pending == 0 && idle(app)`, as `autostash_config.rs`, `branches.rs` and `hooks.rs`
  do, or a test asserts before the action it clicked has even been queued.
- Use `Driver::open_with(&repo, |app| ...)` to change initial state (e.g. expand a collapsed panel).
- For destructive actions test both: cancel/Escape leaves the files intact, and confirming runs it.
- Assert on the real repository (`git_stdout`, `fs::read_to_string`) as well as on `d.app` state.
- Layout: `d.layout_problems()` lists text drawn over other text, squeezed into a narrow
  column, or cut off at its clip edge instead of shortened with "…"; `d.overlay_problems(&before)`
  checks only what a menu or dialog added. A new panel, header or row that shows names (branches, tags, paths, authors) gets a
  step in `e2e_layout_survives_very_long_names`, which uses `long_names_repo` /
  `long_names_conflict_repo` and several `d.viewport` sizes. Build such rows with the `fit.rs`
  helpers (see `docs/ARCHITECTURE.md` §4.5).

Component-level UI tests that don't need the whole app (e.g. `tests/conflict_editor_e2e.rs`)
render one widget with `egui::Context::run_ui` / `ctx.run` and synthetic `RawInput`, then inspect
the emitted `Shape::Text` to check what is visible. A per-frame cost gets a test of the same
kind that counts the shapes a long document emits, so it stays O(visible)
(`unified_view_draws_only_the_rows_in_view`,
`the_ruler_draws_a_few_rectangles_per_lane_however_long_the_diff` in `diff_view.rs`). Pure helpers (lane layout, patch building, ref
ranking) get plain unit tests in the module's `mod tests`.

## Running

```bash
cargo test --workspace --locked --no-fail-fast      # what CI runs (Linux, Windows, macOS)
cargo test -p ctrlgit-core --test test_conflict_ops # one core integration file
cargo test -p ctrlgit-ui --lib app::e2e_tests       # all app e2e tests
cargo test -p ctrlgit-ui --lib app::e2e_tests::stash::e2e_toolbar_stash_then_pop_restores_the_change
cargo test -p ctrlgit-ui --test conflict_editor_e2e
```

Add `-- --nocapture` to see the `[git] ... $ git ...` lines every command prints, which is the
fastest way to see what an operation actually ran. Inside `run_isolated!` the child's output is
only shown when it fails.
