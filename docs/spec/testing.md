# Testing

How CtrlGit is tested: the kinds of tests, where they live and how they run, how they make the repositories they
need, what keeps them deterministic, what a change runs before it is committed, how an acceptance line of a card
becomes a test, and what no test reaches. The rules the tests follow are theme 11 of [code-rules.md](code-rules.md);
the `write-tests` skill (`.claude/skills/write-tests/SKILL.md`) has the fixtures and the harness in detail.

Every test runs the real `git` on repositories it makes and removes, never on the developer's repositories, settings,
keychain or bin. A grep of the sources on 2026-12-11 counts about 3 100 functions marked `#[test]` (some only on
one platform) and 45 marked `#[ignore]` (benchmarks, the generated invariants, tests that need the network or a
program installed).

## The kinds, from cheapest to most real

| Kind | Tests what | Where | How it runs |
| --- | --- | --- | --- |
| Unit | Pure helpers: lane layout, patch building, fuzzy ranking, parsers on recorded git output, config migrations, key names per platform | `mod tests` of the module in `src/`, or a `*_tests.rs` beside it (`ops/tests.rs`, `ops/platform_tests.rs`) | `cargo test -p ctrlgit-core --lib`, `cargo test -p ctrlgit-ui --lib <module>` |
| Source scans | Rules of the code: only the guard rewrites the working tree, dialogs open only through `open_dialog`, only the credential code writes git settings into the environment, texts keep their line continuations, no emoji in labels, `main` clears the repository's variables first | `crates/ctrlgit-core/tests/working_tree_rewrites.rs`, `other_ways_to_lose.rs`, `source_texts.rs`, `git_config_environment.rs`; `crates/ctrlgit-ui/tests/dialog_openings.rs`, `dialog_actions_root.rs`; `apps/ctrlgit/tests/startup_environment.rs`; `icons.rs` | with the suite |
| Core integration | Every operation of `ctrlgit-core` against a throwaway repository, asserted on the repository afterwards; workflows of several steps; in-process reads against the `git` command they replace | `crates/ctrlgit-core/tests/*.rs`, one file per topic (`test_stash_ops.rs`, `test_push_ops.rs`, `ops_workflows_e2e.rs`, `inproc_vs_cli.rs`, …) | `cargo test -p ctrlgit-core --test <file>` |
| The executable | The `ctrlgit` binary in the roles git starts it in: askpass client, credential helper, diff tool launcher | `apps/ctrlgit/tests/` (`askpass.rs`, `diff_tool_batch.rs`, `diff_tool_environment.rs`) | `cargo test -p ctrlgit` |
| UI components | One widget drawn with `egui::Context::run_ui` and synthetic input, its painted text and shapes inspected; shape counts that keep a long document O(visible) | `crates/ctrlgit-ui/tests/conflict_editor_e2e.rs`, `public_ui_e2e.rs`; `diff_view.rs` and other modules' tests | `cargo test -p ctrlgit-ui --test conflict_editor_e2e` |
| Headless end-to-end | The whole `CtrlGitApp` driven by synthetic clicks and keys through the same `logic` + `ui` path eframe uses, widgets found by their accessible names and painted text, the repository checked afterwards | `crates/ctrlgit-ui/src/app/e2e_tests/`, one file per topic (`branches.rs`, `changes.rs`, `stash.rs`, `palette.rs`, …), the harness in `mod.rs` | `cargo test -p ctrlgit-ui --lib app::e2e_tests` |
| Generated invariants | Random repositories from a seed; every discard, restore, *Put Back*, autostash, submodule action and Hard Reset held to its preview and to `git status` | `crates/ctrlgit-core/tests/discard_invariants_generated.rs`, `tests/common/random_repos.rs` | by hand, `#[ignore]`d (below) |
| The proof of the graph | Random actions on histories made from a seed; the graph the window draws (rows, lines, shapes painted, names) held to `git log`, its lines followed one by one, and faults put in the product that it must see | `crates/ctrlgit-ui/src/app/e2e_tests/graph_shown.rs` and its folder, `crates/ctrlgit-ui/src/graph_faults.rs` | a few seeds and every fault with the suite; whole by hand, `#[ignore]`d (below) |
| Older and newer git | The core suite and the generated invariants with git 2.39.5, 2.43.7 and the newest release, each built from source | `scripts/test-guard-with-git.sh` | by hand, Linux and macOS |
| Benchmarks | Frame times, clicks, git processes and heap on large repositories, in release | `crates/ctrlgit-core/tests/bench_*.rs`, `crates/ctrlgit-ui/src/app/e2e_tests/bench.rs`, `crates/ctrlgit-ui/examples/bench_syntax.rs`; repositories from `scripts/bench_repos.py` | by hand, `#[ignore]`d (below) |
| Windows suite | The whole suite on Windows 11 with Git for Windows and its antivirus, including the `cfg(windows)` tests (`e2e_tests/windows_pass.rs`, `tests/contained_windows.rs`, `tests/file_in_use.rs`) | the Windows node | `scripts/win.sh test [filter]` from the Linux node |
| The real window | GPU, windowing, native pickers, external programs, what the eye checks | the app on a virtual screen (Linux) or the desk agent (Windows) | the `run-app` skill (below) |

There is no `benches/` folder and no benchmark framework: a benchmark is an ignored test that prints its numbers.
macOS is tested only by the *CI and Release* workflow (`macos-latest`); before a push, the macOS code is only linted
from Linux (`cargo clippy … --target aarch64-apple-darwin`) and read.

## Throwaway resources

**Repositories.** A core integration file has its own small fixture (`TestRepo`): a folder under
`std::env::temp_dir()` named after the topic, the process id, the time in nanoseconds and a counter, created at the
start and removed in `Drop`. The repository is built with plain `git` commands, each with `-q` and checked for
success with its stderr in the message: `git init -b main`, `user.name`, `user.email` at `example.invalid`,
`core.autocrlf false`. A remote is a bare repository in the same kind of folder (`test_push_ops.rs`). The few helpers
shared by several files are in `crates/ctrlgit-core/tests/common/`, included by `#[path]`.

**The isolated child.** Every e2e test, and anything that saves or loads the settings, runs in a child process of the
test binary (`run_isolated!` in `e2e_tests/mod.rs`; the config round-trip of `public_api_e2e.rs`). The child gets a
throwaway area and these variables pointing into it: `HOME`, `XDG_CONFIG_HOME`, `CTRLGIT_CONFIG_DIR`, the SSH folder,
`CTRLGIT_CLI_PATH` (where `gh`, `glab` and the AI CLIs are looked for: only the stand-ins a test puts there) and
`CTRLGIT_TRASH_DIR` (the bin's stand-in, a folder). In an e2e test's child the area's `.gitconfig` is git's global
file (`GIT_CONFIG_GLOBAL`, whatever the caller set) and the system's is not read (`GIT_CONFIG_NOSYSTEM`): the runners
of GitHub Actions install Git LFS's filter in the system file. That `.gitconfig` turns off git's automatic maintenance,
which since git 2.47 outlives the command that starts it and held `.git/objects/maintenance.lock` during the cleanup.
Nothing the test starts may outlive it: the area is removed whole, and a process still writing there fails the
cleanup.

**Stand-ins for the system.** The system's bin and keychain are turned on only by `main`
(`trash::use_system_trash`, `secrets::use_keychain`): a test gets a folder for the bin and no keychain at all, the
memory only; a test of the real keychain uses a service of its own (`use_keychain_service_for_tests`) and is
`#[ignore]`d. A CtrlGit started by hand on scratch settings (`CTRLGIT_CONFIG_DIR`) uses the keychain service
`CtrlGit (<that folder>)`, never the user's. The REST clients of the hosting services talk to a server on `127.0.0.1` that answers from a list
(`crates/ctrlgit-core/src/test_http.rs`). The external opener records what it would open (`external::take_opened`),
and the system's file pickers are counted, never opened. The editor of the settings a test starts with is one no
machine has (`NO_EDITOR`), so the toolbar is the same everywhere.

**The awkward cases.**

- *Windows.* Paths are compared after `canonicalize()` (`\\?\` prefixes; on macOS `/var` is `/private/var`). Areas
  have short names, since Windows paths stop at 260 characters. A file held open by another program is reproduced by
  `tests/file_in_use.rs`, and in the real window by `win.sh shot --hold <file>`. Git for Windows' shell runs hooks
  written with CRLF (`windows_pass.rs`). Every git process and file open is slowed by the antivirus: a timing failure
  on Windows that passes on Linux is a finding, not noise.
- *Line endings.* The Windows checkout is CRLF (`core.autocrlf=true`), the fixtures set `core.autocrlf false`, and no
  test compares text containing `\r\n`. Files are never edited in the Windows checkout: `win.sh sync` replaces it.
- *The user's git configuration.* The e2e tests and the tests of `ctrlgit-core` read neither the user's nor the
  system's. e2e tests through the child's `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_NOSYSTEM`; the tests of `ctrlgit-core`,
  its library's and every integration test (each includes `tests/common`, `tests/source_texts.rs` checks it), through `src/test_isolation.rs`, which
  before `main` points `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` at empty files of the process's own under the
  temporary folder, so the fixtures' git, CtrlGit's own commands and the in-process reads all see only what a test
  sets (`core_tests__ctrlgit_s_git_reads_no_configuration_of_whoever_runs_them`). Not `GIT_CONFIG_NOSYSTEM`: with it
  gitoxide reads no system file at all, not even the one a `git` chosen in Settings names. A test that needs a file
  of its own still sets the variable (`speedups.rs`, `inproc_setting.rs`); a benchmark run with
  `CTRLGIT_BENCH_USER_CONFIG=1` reads the user's, on purpose.
- *The in-process switch.* `inproc::set_enabled` is read by every thread of the process: a core test that compares
  the in-process read with git's takes a lock of its binary before switching it, and turns it on again after.
  `common::in_process_reads()` does both, a failure included; the older files that have a lock of their own
  (`nested_repositories.rs`, `history_pages.rs`, …) keep it. The unit tests of `ctrlgit-ui` outside the e2e child
  and the tests of `apps/ctrlgit` that start a bare `git` still read the user's configuration.
- *Load.* Timing-sensitive tests fail while a Docker build runs; `win.sh test` refuses to start while a container or a
  `docker build` runs on the Windows node, and on the Linux node the suite is not run during one.
- *git versions.* The guard copies rules of git, so its tests run with the oldest tested git and the newest
  (`scripts/test-guard-with-git.sh`); git 2.54 needs its own handling of hooks set in the settings
  (`tests/config_hooks_git_versions.rs`).

## Determinism

- **No sleep decides a result.** A test waits for a condition with a bounded loop: `Driver::run_until(what,
  predicate)` (30 s), `settle` (20 s). After a click that runs git, the test waits for `app.repo_state`, never asserts
  at once; a read a click started is waited for with `app.reads_pending == 0 && idle(app)`.
- **Counts taken before anything can change them.** A count of refreshes or git commands compared before and after an
  action is taken from the read that opened the repository (`Driver::open_with_config_and_its_read`), since the graph
  asks for a page as soon as it draws.
- **A fixed screen.** The `Driver` draws a 1440×900 viewport with egui's embedded fonts and the bundled icon font
  (`Phosphor.ttf`), so the layout checks (`layout_problems`, `overlay_problems`) give the same answer on every machine.
  There are no image snapshots: views are checked by their accessible names, the text painted, the shapes emitted and
  the layout problems.
- **Seeds.** The generated invariants use SplitMix64 with a fixed seed by default; a failure prints its seed and its
  smallest case, and `CTRLGIT_INVARIANT_SEED`, `CTRLGIT_INVARIANT_CASES`, `CTRLGIT_INVARIANT_ONLY` run it again. The
  same seed gives the same case on every platform (a link is built differently where links need a privilege).
  The proof of the graph uses the same generator: `CTRLGIT_GRAPH_SEED`, `CTRLGIT_GRAPH_HISTORIES`,
  `CTRLGIT_GRAPH_ACTIONS`; its seed gives the history and the actions, not how far the reads are when the next one comes.
- **Time.** Fixtures that depend on dates set `GIT_AUTHOR_DATE` and `GIT_COMMITTER_DATE`; the others depend on the
  order of commits, not their time.
- **Nothing from the network.** Tests that need it are `#[ignore]`d with the reason (`avatars.rs`: "needs the
  network"; `lfs_hooks_submodules_live.rs`: needs git-lfs). The benchmarks start the app with `bench_config`: no
  background fetch, CI statuses, pull request list, avatars or update check, and no CLI.

## Special suites

**Generated invariants**, after any change to the guard (`ops/working_tree_guard.rs`, `working_tree_preview.rs`) or to
the discards, and before a release:

```bash
cargo test -p ctrlgit-core --test discard_invariants_generated -- --ignored
CTRLGIT_INVARIANT_CASES=2000 CTRLGIT_INVARIANT_SEED=0x1234 cargo test -p ctrlgit-core --test discard_invariants_generated -- --ignored --nocapture 2>&1 | grep -v '^\[git\]'
```

**The proof of the graph**, after any change to how the history is read, kept, paged or laid out, on Linux and on Windows;
it must print no wrong graph ([DEVELOPMENT.md](../DEVELOPMENT.md), *The proof of the graph*):

```bash
cargo test -p ctrlgit-ui --lib --locked --release graph_show__the_whole_proof -- --ignored --nocapture 2>&1 | grep -v '^\[git\]'
```

**Older and newer git**, before a release and when a git is released (a failure is a defect, never a test to skip):

```bash
scripts/test-guard-with-git.sh --build <version>
scripts/test-guard-with-git.sh
```

**In-process reads against a real history**, after a change to a read of `git/inproc*.rs`; it must print 0
different:

```bash
CTRLGIT_COMPARE_REPO=<repo> cargo test -p ctrlgit-core --test inproc_vs_cli existing_repository_matches_git -- --ignored --nocapture
```

**Benchmarks**, in release, on repositories built once outside the project, for a change on a hot path (before and
after; the numbers go in the commit message). The full list is in the `performance` skill:

```bash
python scripts/bench_repos.py history <scratch>/big-history
CTRLGIT_BENCH_REPO=<scratch>/big-history cargo test --release -p ctrlgit-ui --features heap-count --lib bench_graph -- --ignored --nocapture
```

`--features heap-count` turns on the allocator that counts the heap; the normal run never pays for it.

## What a change runs before it is committed

The `verify` skill, which mirrors the CI's Test and Lint jobs:

1. While iterating: `cargo check --workspace --all-targets --locked`, then the subset of the change
   (`cargo test -p ctrlgit-core`, `cargo test -p ctrlgit-ui --lib app::e2e_tests`, one file or one test).
2. Always before saying it is done, in the background: `cargo test --workspace --locked --no-fail-fast`. Without
   `--no-fail-fast` the first failing test binary hides the ones after it, the UI tests last.
3. `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings`; for code under
   `cfg(windows)` or `cfg(target_os = "macos")`, the cross clippy of the two libraries.
4. A change that can behave differently on Windows (paths, processes, line endings, file locking, the antivirus'
   slowness, `cfg(windows)`): `scripts/win.sh test` and `scripts/win.sh clippy`.
5. Dependencies changed: `cargo deny check`. The guard or a discard changed: the generated invariants. A hot path
   changed: its benchmarks before and after. The reading, the pages or the lines of the graph changed: the proof of
   the graph, whole, on both systems.
6. A visible change: its card, the user guide and `CHANGELOG.md` in the same commit (R2.7), and
   `docs/spec/check.sh` (step 6 of the verify skill; see the [code rules' table](code-rules.md#what-the-tools-check)).

What ran is reported with its numbers, Linux and Windows apart, and what could not be checked is said (the real
window, macOS). A failing test is reported with its output, never retried until green.

## From an acceptance line to a test

Each acceptance line of a card (see [the feature contract](feature-contract.md#the-card)) becomes at least one test:

1. **Where.** A line about what the repository ends up as goes in the core integration file of its topic; a line about
   what the user sees, clicks or is asked goes in the e2e file of its topic; a line about a refusal is tested at the
   level that refuses (the palette's reason is an e2e test, a core precondition a core test). A destructive action has
   both: cancelled, nothing changes; confirmed, it runs.
2. **Name.** The card's identifier with `_` for `.` and `-`, then `__`, then the line as a sentence
   ([R11.1](code-rules.md)): the line "a name already taken is refused" of the card branch.create becomes
   `branch_create__refuses_a_taken_name`. The identifier starts the name, also in an e2e test.
3. **What it asserts.** The exact values of the line: the git command as the Git Console shows it (`git_commands_since`
   or `get_git_command_log`), the text on screen, the state of the repository afterwards (`git status --porcelain`,
   `rev-parse`, the file's content). A refusal asserts the message and that nothing changed.
4. **The card.** Its **Tested by** line lists the test as `path::test_name`.

Existing tests keep their names until their card is touched; then a test that covers it is renamed, or a new one
added. `docs/spec/check.sh --tests` lists the cards no test names (284 of 330 on 2026-12-11, 275 on 2026-12-13): that list is
this page's debt, and it only shrinks.

## What no test reaches

The headless driver cannot exercise the GPU, the window manager, the system's dialogs or the programs CtrlGit starts.
These are checked by hand in the real window, with the `run-app` skill:

- **Always on a throwaway repository** and a scratch settings folder (`CTRLGIT_CONFIG_DIR`), never Matteo's; a stray
  instance is stopped by its PID after checking that its path is `target/debug`.
- **Linux node**: the Xvfb screen `:99` (`DISPLAY=:99 WAYLAND_DISPLAY=`), wgpu in software; screenshots with
  `import -window root`; clicks and keys through XTest.
- **Windows node**: `scripts/win.sh shot <steps>` builds the app, ships a throwaway repository (or opens one under the
  checkout with `--node-repo`), has the desk agent play the steps in the desktop session and brings back to
  `target/win-shots/<id>/` the screenshots, `drive.log`, the app's standard output (the `[git]` trace) and its
  standard error (a panic). `--hold <file>` keeps a file open as an editor would.

The checklist, for a change that touches them and before a release:

- [ ] The window opens on each GPU path: DirectX 12 and OpenGL on Windows (Vulkan is left out there), Vulkan or OpenGL
      on Linux, Wayland and X11; it opens maximized the first time and where it was closed afterwards (`window.ron`).
- [ ] The folder and file pickers: `zenity` or `kdialog`, then rfd's own, on Linux; the system's on Windows and macOS.
- [ ] *Terminal*, *Editor* and *Folder* open the right program on the repository's folder (Windows Terminal or
      `cmd.exe`; Terminal.app; `$TERMINAL`, `xdg-terminal-exec` or the first terminal found on Linux).
- [ ] A discard with the bin on puts the files in the system's Recycle Bin or Trash, and they can be put back.
- [ ] Tokens and remembered credentials survive a restart in the system's keychain.
- [ ] HTTPS and SSH prompts appear in CtrlGit's dialog against a real remote, and a cancelled push or fetch stops
      git and ssh.
- [ ] A command is slow but the window keeps drawing under the Windows antivirus (`win.sh shot`, 15 s after a git
      action).
- [ ] A file held open by another program during a checkout, a rebase or a discard (`--hold`).
- [ ] The packages install and start on each platform: the release workflow's smoke tests, or the `release` skill's
      local ones when a release is built without Actions.
- [ ] macOS (out of the 1.0, decision D19): no machine of the setup runs CtrlGit there; a change under
      `cfg(target_os = "macos")` is said as not run.

Accessibility is checked only for names and roles (R10.4); a screen reader and the keyboard alone are not tested by
any test.
