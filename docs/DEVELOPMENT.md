# Developing CtrlGit

How to build, run, test and package CtrlGit day to day, and what each VS Code task does. For how the
code is organised, see [ARCHITECTURE.md](ARCHITECTURE.md); for what the app does, the
[User Guide](USER_GUIDE.md).

---

## 1. Setup

1. **Rust** 1.95 or newer (edition 2024; `rust-version` in `Cargo.toml`), installed with [rustup](https://rustup.rs).
2. **Git** 2.39+ on `PATH`. CtrlGit runs the `git` command for every operation and is tested
   from 2.39 on (older versions run, with a warning, but some of what CtrlGit shows may be wrong:
   with one older than 2.37, what a discard or Hard Reset confirmation lists; *Stash staged* needs
   2.35 and remembering a password for the session needs 2.31).
3. **Linux only**: the windowing and GPU libraries listed in the
   [README](../README.md#prerequisites).
4. **VS Code** with the **rust-analyzer** extension. VS Code proposes it when you open the folder
   (it is listed in `.vscode/extensions.json`). The tasks use its `$rustc` problem matcher, which
   turns compiler errors into clickable entries in the *Problems* panel.

Open the repository folder in VS Code, then run tasks from **Terminal → Run Task…** or
`Ctrl+Shift+P` → *Tasks: Run Task*. All of them start with `CtrlGit:`, so typing `ctrl` filters the
list. Each one shows a one-line description under its name.

Shortcuts:

| Keys | Runs |
| :--- | :--- |
| `Ctrl+Shift+B` | **CtrlGit: Build (debug)**, the default build task |
| `Ctrl+Shift+P` → *Tasks: Run Test Task* | **CtrlGit: Test everything (as CI)**, the default test task |

Every task is a plain command in a terminal: anything in this guide can also be typed by hand. The
Build, Test and Quality tables give each task's command and the Package section names the script its
task runs; the commands of the Run and Clean tasks are in `.vscode/tasks.json`.

---

## 2. The workspace in one minute

```
apps/ctrlgit/        the executable: window setup and the panic hook (crash log)
crates/ctrlgit-core/ Git logic, no UI: runs git, parses its output, config.json
crates/ctrlgit-ui/   the egui interface: graph, inspector, modals, rebase editor
scripts/             packaging (package.sh, package.ps1, third_party_licenses.sh, release_linux.sh),
                     demo-repo.sh (throwaway repository), bench_repos.py (benchmark repositories),
                     test-guard-with-git.sh (old gits), icon and template generators, and win.sh
                     with windows-desk-agent.ps1 (the maintainer's Windows node)
packaging/           Linux (nFPM, .desktop) and Windows (Inno Setup) packaging files, cargo-about's
                     configuration (about.toml, about.hbs), the text every release page ends with
```

Two build profiles matter:

- **debug** (`target/debug/`): what `cargo build` and `cargo run` make. CtrlGit's own crates
  compile quickly and keep debug info; the dependencies (gix, egui, wgpu, syntect) are optimised
  even here (`[profile.dev.package."*"]` in `Cargo.toml`), built once and then cached, or reading
  a large repository in process would be several times slower than `git`. On Windows it keeps a
  console window for logs. Use it while developing.
- **release** (`target/release/`): optimised, what the installers contain. Takes minutes to build.

---

## 3. Tasks

### Build

| Task | Command | Use it when |
| :--- | :--- | :--- |
| **Build (debug)** | `cargo build -p ctrlgit` | You want the app compiled without starting it. |
| **Check workspace** | `cargo check --workspace --all-targets --locked` | You only want compile errors, as fast as possible: it type-checks everything, tests included, without producing binaries. |
| **Build (release)** | `cargo build --release --locked -p ctrlgit` | You need the optimised binary, for example to judge performance on a large repository. |

`--locked` makes Cargo use exactly the dependency versions in `Cargo.lock`, as CI does: if the lock
file would have to change, the command fails instead of silently updating it.

### Run

| Task | What it opens |
| :--- | :--- |
| **Run on demo repository (safe)** | A throwaway repository in `target/demo-repo`, recreated from scratch each time. |
| **Run on a repository…** | The repository whose path you type. |
| **Create demo repository** | Only recreates `target/demo-repo` (the safe run task does this first). |

**Prefer the demo repository.** CtrlGit performs real Git operations, including destructive ones
(discard, hard reset, stash drop, force push). The demo repository is built by
[`scripts/demo-repo.sh`](../scripts/demo-repo.sh) and contains:

- `main`: five commits and an **uncommitted change** to `README.md`, for staging, committing,
  discarding and stashing;
- `topic`: three commits branched from `main~3` (the commit that adds `shared.txt`), for
  **cherry-pick, merge, rebase** and the **interactive rebase editor** (right-click a commit →
  *Cherry-Pick* or *Interactive rebase from here…*);
- `conflict`: changes the same line of `shared.txt` as `main`. Merge or rebase it to try the
  **conflict panel** and the 3-way merge tool.

The safe run also gives the app **its own settings** on Linux (`XDG_CONFIG_HOME` points to
`target/demo-config`), so your real `~/.config/ctrlgit/config.json`, recent repositories included,
is left alone. On macOS and Windows that variable is not read: set `CTRLGIT_CONFIG_DIR` to a scratch
folder to keep a manual run away from your settings (on every platform the settings, the window's
state, the commit message history and the avatar cache then go there, and the keychain entries go
under the service `CtrlGit (<that folder>)`, never the `CtrlGit` of your real tokens).

The tests of `ctrlgit-core` read none of your git configuration: `src/test_isolation.rs`, included
by every test binary through `tests/common`, points `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` at
empty files of the process's own before `main`. A new integration test file starts with
`mod common;` (`tests/source_texts.rs` checks it).

Both run tasks set `RUST_BACKTRACE=1`: if the app panics, the terminal shows where. The same report,
backtrace included whatever the environment says (`ctrlgit_core::crash_log`), is written to
`ctrlgit_crash.log` in the system temporary folder (`/tmp` on Linux, `%TEMP%` on Windows). Every git command the app runs is printed in the terminal (`[git] <repo> $ git …`) and
listed in the in-app console (`Ctrl+J`).

Closing the window ends the task. To restart after a code change, run the task again: it recompiles
what changed.

### Test

| Task | Command | What it covers |
| :--- | :--- | :--- |
| **Test everything (as CI)** | `cargo test --workspace --locked --no-fail-fast` | All the tests, exactly as CI runs them. |
| **Test core** | `cargo test -p ctrlgit-core --locked` | Git operations and parsers. |
| **Test UI end-to-end** | `cargo test -p ctrlgit-ui --lib --locked app::e2e_tests` | The whole app driven with synthetic clicks and keys, with no window. |
| **Test matching a name…** | `cargo test --workspace --locked <text>` | Only the tests whose name contains the text you type, such as `rebase_editor` or `stash`. |

No test touches your repositories: each one creates temporary repositories and deletes them
afterwards. CI runs **Test everything** on Linux, Windows and macOS for every pull request and
every push to `main`, and the release workflow builds nothing unless it passes on all three (see
section 4). Tests run on the debug profile.

Writing new tests is covered by the [`write-tests`](../.claude/skills/write-tests/SKILL.md) skill.

**Generated invariants.** `crates/ctrlgit-core/tests/discard_invariants_generated.rs` builds random
repositories from a seed (`tests/common/random_repos.rs`) and holds the file discards (not the
hunk or line discards), *Restore*, *Put Back*, *Undo Stash Apply*, the autostash of a checkout,
the submodule discard and *Deinitialize*, and the Hard Reset to their preview and to
`git status` (the Hard Reset in one case in ten, drawn apart: `CTRLGIT_INVARIANT_RESET=off` gives
a seed printed before 2026-12-05 the action it stood for; half the committed files replaced by a
folder with a repository get the repository at their very path instead, drawn apart too:
`CTRLGIT_INVARIANT_AT_THE_FILE=off` gives a seed printed before 2026-12-07 the case it stood for;
one case in four is built in a sparse checkout, drawn apart likewise:
`CTRLGIT_INVARIANT_SPARSE=off` gives a seed printed before 2026-12-01 the case it stood for;
three in ten have ignore rules not committed, drawn apart too: `CTRLGIT_INVARIANT_RULES=off` gives a seed printed
before 2026-12-24 the case it stood for).
It is out of the normal run (`#[ignore]`): run it by hand **before a release** and **after any
change to the guard** (`crates/ctrlgit-core/src/ops/working_tree_guard.rs`,
`working_tree_preview.rs`) **or to the discards** (the actions above, in `ops/index.rs`,
`restore.rs`, `stash.rs`, `branch.rs`, `submodule.rs`, `replay.rs`). Alone it runs 100 cases from a fixed seed
(about 11 s on Linux; 50 on macOS, 11 on Windows, about 45 s there: one case per action, the fewest that tries them all); a longer run, or the one case a failure printed
and its smallest case by the ids of its elements:

```bash
cargo test -p ctrlgit-core --test discard_invariants_generated -- --ignored
CTRLGIT_INVARIANT_CASES=2000 CTRLGIT_INVARIANT_SEED=0x1234 cargo test -p ctrlgit-core --test discard_invariants_generated -- --ignored --nocapture 2>&1 | grep -v '^\[git\]'
CTRLGIT_INVARIANT_SEED=0x4f105aa64dd59803 CTRLGIT_INVARIANT_CASES=1 CTRLGIT_INVARIANT_ONLY=2 CTRLGIT_INVARIANT_KNOWN=fail CTRLGIT_INVARIANT_VERBOSE=1 cargo test -p ctrlgit-core --test discard_invariants_generated -- --ignored --nocapture 2>&1 | grep -v '^\[git\]'
```

A failure prints its seed and the smallest case that fails the same way (the `grep` hides the
trace of the commands CtrlGit runs, dozens of lines a case). The classes found that stay (one that does
as git does, said by the user guide, and one with its roadmap item) are left out by the named filters of `KNOWN` in
the test; `CTRLGIT_INVARIANT_KNOWN=fail` counts them too. The generator's own tests (same seed, same case; the minimization) build no repository,
and a third replays the seeds of the classes already fixed, building only those cases; all three
stay in the normal run.

**The proof of the graph.** `crates/ctrlgit-ui/src/app/e2e_tests/graph_shown.rs` makes histories from a seed (dates
behind, ahead and equal, merges of up to six parents, several roots, stashes; with linked worktrees, shallow and then
completed, with commits dated before 1970, of more than 5 000 commits), does random actions on them in the headless app,
often before the one before was read, and holds the graph the window draws to git: every row to a `git log` of the test's
own, every line laid out again from nothing and followed from each commit down to its parents, the shapes painted for the
rows in view, the names beside the commits. Lines laid out on the window's thread are counted apart and not accepted, however
right: a thread had to, and the window would stand still over a long history. The usual suite runs a few fixed seeds and every fault of
`crates/ctrlgit-ui/src/graph_faults.rs`. Run the whole proof by hand, in release, on Linux and on Windows, **after any
change to how the history is read, kept, paged or laid out**: such a change does not go in when it finds one graph wrong.

```bash
cargo test -p ctrlgit-ui --lib --locked --release graph_show__the_whole_proof -- --ignored --nocapture 2>&1 | grep -v '^\[git\]'
```

It runs 120 histories of 60 actions, in as many processes as there are cores, six at most (under 2 minutes on the Linux node, 15 on the Windows one), and prints how many
graphs it compared, in which views, and how many differ. `CTRLGIT_GRAPH_HISTORIES`, `CTRLGIT_GRAPH_ACTIONS` and
`CTRLGIT_GRAPH_PROCESSES` change how much, `CTRLGIT_GRAPH_SEED` the first seed (1). A wrong graph prints its seed, the
action and what differs; that history alone:

```bash
CTRLGIT_GRAPH_SEED=10197 CTRLGIT_GRAPH_HISTORIES=1 cargo test -p ctrlgit-ui --lib --locked graph_show__the_whole_proof -- --ignored --nocapture 2>&1 | grep -v '^\[git\]'
```

**New seeds find what the first 120 do not**, one or two rare cases in every 480 histories while there were some: before a change
to the history goes in, run 480 of them too (8 minutes), with `CTRLGIT_GRAPH_SEED` at a number not used before and
`CTRLGIT_GRAPH_HISTORIES=480`.

The seed gives the same history and the same actions; what is still being read when the next one comes depends on the
machine. On Windows from the Linux node: `scripts/win.sh test -p ctrlgit-ui --lib --release graph_show__the_whole_proof --
--ignored --nocapture`.

It accepts no defect: what it prints as *known* is right and not whole yet (a stash or a commit past the rows loaded) or
in an order the cards leave open (commits of one date). *Faults*: `CTRLGIT_GRAPH_FAULT=late-page` (or another name of
`Fault::ALL`) puts a defect in the product, in the test build only, and the proof must fail: it says how many graphs that
fault makes wrong. A new way of reading or drawing the graph adds the fault it could have to `graph_faults.rs`, and
`graph_lanes__the_proof_sees_every_fault` runs it.

**Testing with other git versions.** The working tree's guard (the confirmations of the
discards, *Discard All*, the Hard Reset, the autostash and the stash, and the rebase that sets
files aside) foresees by itself what git throws away, copying rules of git. So its tests, and
those of the git semantics rules, run with the oldest git CtrlGit is tested with (2.39.5,
`RECOMMENDED_GIT` in `crates/ctrlgit-core/src/ops/tools.rs`, for the 2.39 series of Debian 12),
2.43.7 (for the 2.43 series of Ubuntu 24.04) and the newest one built into the cache (build the
latest release into it first with `--build`), each built from its sources into
`~/.cache/ctrlgit-gits/<version>`:

```bash
scripts/test-guard-with-git.sh                  # 2.39.5, 2.43.7 and the newest version in the cache
scripts/test-guard-with-git.sh 2.56.1           # one version of the cache
scripts/test-guard-with-git.sh --build 2.57.0   # download, check and build a version into the cache
```

It puts that git first on `PATH` (where CtrlGit and the tests' fixtures find it) and runs every
test of `ctrlgit-core`, unit and integration, then the generator's default run (100 cases on
Linux, 50 on macOS; *Generated invariants*, above), and with the oldest git (2.39.5) every test
of `ctrlgit-ui` too; the numbers of each git are printed at the end, the output is in
`target/git-versions/<version>.log`. All of
`ctrlgit-core` rather than a list of files: the guard and the git semantics rules live there, and
a list would miss the next test. The UI tests drive the actions that run git end to end (the
stops of a rebase, the conflicts, the hooks), where an old git showed defects the core's tests
did not (the targeted review of 0.32: I4, I8 and two tests that took a new git for granted);
they run with the oldest git only, as the usual suite runs them with a recent one. Building git
needs a C compiler, `make` and the development headers of the libraries git links (the script
turns off only gettext and Tcl/Tk; git's `INSTALL` lists the rest); a build that fails leaves its
log in `~/.cache/ctrlgit-gits/src/build-<version>.log`. A test that needs a feature of a newer
git checks `ops::git_version` and says it is skipped, and why; CtrlGit's own code takes the way
every git follows, or one for the older git (as git would do it), never a feature turned off.

**Old gits on Linux and macOS only.** `scripts/test-guard-with-git.sh` is written for Linux and
macOS; on Windows the usual suite runs with a current Git for Windows. What changes between git
versions is git's own code (how `rev-list --stdin`, `range-diff`, `stash store`, the sequencer or
`safe.bareRepository` behave), the same on every system, and the old gits CtrlGit is tested for
are those of Linux distributions (Debian 12, Ubuntu 24.04) and macOS (Apple's git is 2.50). Git
for Windows updates itself and has no LTS of its own; what differs there (paths, processes, the
antivirus) is what the Windows suite tests. Decided in 0.32 phase 7 (`docs/reviews/PIANO_0_32.md`).

**When a new git comes out**, before the next release:
1. `scripts/test-guard-with-git.sh --build <version>`, then `scripts/test-guard-with-git.sh`.
2. A test that fails is a defect to fix, in CtrlGit or in the test, never a test to skip: the
   guard may now promise what that git does not do. Read the release notes for what changed.
3. A new repository extension in that git (`setup.c`, `handle_extension`) goes into
   `KNOWN_EXTENSIONS` (`crates/ctrlgit-core/src/git/extensions.rs`) once the guard handles it;
   until then the confirmations say their list may be incomplete in a repository that uses it.

**Init templates.** The `.gitignore` templates and the licenses of the Init tab are built into
the binary from `crates/ctrlgit-core/templates/` (kept byte for byte by `.gitattributes`). To
take newer ones, clone [github/gitignore](https://github.com/github/gitignore) and
[choosealicense.com](https://github.com/github/choosealicense.com) with
`git -c core.autocrlf=false clone --depth 1 …` and run
`python scripts/update_templates.py <gitignore> <choosealicense>`: it rewrites the folder and
`crates/ctrlgit-core/src/templates/index.rs`, with the commits it took them from.

**Logo and app icons.** `apps/ctrlgit/assets/logo.svg` and the app icons beside it (`icon.svg`,
`icon-small.svg` for 16-32 px, the PNGs, `icon.ico`, `icon.icns`) are all made from one geometry by
`python3 scripts/app_icons.py` (needs `rsvg-convert`). The Windows and Linux icons fill their square;
`icon.icns` and `icon-macos.png` (the Dock icon of a running CtrlGit) keep Apple's grid. Change the
geometry there and run it; the startup animation draws the same mark
(`crates/ctrlgit-ui/src/splash/emblem.rs`), so change it there too.

**Benchmarks** run on large throwaway repositories built by `scripts/bench_repos.py` (Python 3
and git), in release mode, and are skipped by the normal test run:

```bash
python scripts/bench_repos.py compare /tmp/big-compare     # 5 000 files changed between two commits
python scripts/bench_repos.py history /tmp/big-history     # 30 000 commits, 5 000 changes, a 100k-line diff
CTRLGIT_BENCH_REPO=/tmp/big-compare cargo test --release -p ctrlgit-ui --features heap-count --lib bench_compare -- --ignored --nocapture
CTRLGIT_BENCH_REPO=/tmp/big-history cargo test --release -p ctrlgit-ui --features heap-count --lib bench_graph -- --ignored --nocapture
CTRLGIT_BENCH_REPO=/tmp/big-history cargo test --release -p ctrlgit-ui --features heap-count --lib bench_workflows -- --ignored --nocapture
CTRLGIT_BENCH_REPO=/tmp/big-history cargo test --release -p ctrlgit-ui --features heap-count --lib bench_sidebar -- --ignored --nocapture
CTRLGIT_BENCH_REPO=/tmp/a-copy cargo test --release -p ctrlgit-ui --features heap-count --lib bench_refresh_deep -- --ignored --nocapture
```

The last one commits to its repository, so on a copy: what a stage, a commit and the first change of a clean tree cost with the
whole history loaded, or with the first page alone (`CTRLGIT_BENCH_FIRST_PAGE=1`).

Run one benchmark at a time, named by its filter: some build their own repository in the folder
`CTRLGIT_BENCH_REPO` names and delete what is there first (`bench_conflict_sides`), others need a
repository of their kind (`bench_conflicts` resets the repository and merges `incoming`: run it on
`bench_repos.py conflicts`) or a file named by `CTRLGIT_BENCH_FILE` or `CTRLGIT_BENCH_MD`.

The look before a stash of the whole working tree is measured against the stash itself on a
repository the benchmark builds (5 000 files by default, `CTRLGIT_BENCH_FILES` for more; the
numbers of phase 4 are in `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`):

```bash
cargo test --release -p ctrlgit-core --test bench_stash_read -- --ignored --nocapture
```

They print frame times and heap use (the heap only with `--features heap-count`, which the
normal test run leaves off); the [`performance`](../.claude/skills/performance/SKILL.md)
skill explains the budgets, the rules that keep large repositories fast, and reference numbers.

### Quality

| Task | Command | Notes |
| :--- | :--- | :--- |
| **Clippy** | `cargo clippy --workspace --all-targets --locked -- -D warnings` | No warnings allowed. Lint levels are in `[workspace.lints]` in `Cargo.toml`. |
| **Format** | `cargo fmt --all` | The whole workspace is rustfmt-clean. |
| **Check formatting** | `cargo fmt --all --check` | |
| **Verify before commit** | Test everything, Clippy, Check formatting | What CI checks: run it before committing or opening a pull request. |

CI runs the same checks in the *Lint* job (Linux only: code under `cfg(windows)` or
`cfg(target_os = "macos")` is compiled by the tests on those platforms but not linted).
The *Dependencies* workflow runs `cargo deny check` (configured in `deny.toml`) on every change to
the dependencies and once a week: known vulnerabilities, yanked versions, licenses, sources.
Locally: `cargo install --locked cargo-deny`, then `cargo deny check`.

The formatting of the whole workspace is one commit, listed in `.git-blame-ignore-revs`; to have
`git blame` skip it: `git config blame.ignoreRevsFile .git-blame-ignore-revs`.

### Package

| Task | What it produces in `dist/` |
| :--- | :--- |
| **Package for this platform** | Linux: `.AppImage`, `.deb`, `.rpm`, `.pkg.tar.zst`. macOS: `.dmg`. Windows: the setup `.exe` and the portable `.zip`. |
| **Clean** | Deletes `target/` (every build, several GB) and `dist/`. |

On Linux and macOS the task runs [`scripts/package.sh`](../scripts/package.sh) with no arguments:
it builds the release binary, takes the version from `Cargo.toml` and names the files after the
platform (`ctrlgit-v<version>-linux-x86_64.AppImage`, …). It needs:

- **Everywhere**: [cargo-about](https://github.com/EmbarkStudios/cargo-about)
  (`cargo install --locked --features cli cargo-about`), which writes `THIRD_PARTY_LICENSES.txt`,
  the license notices of every crate in the binary, shipped next to `LICENSE` in every package
  ([`scripts/third_party_licenses.sh`](../scripts/third_party_licenses.sh), configured in
  `packaging/about.toml`), and at its end the notices of the Init tab's templates
  (`packaging/about.hbs`), of the components the `merman` and `dugong` crates carry (the Mermaid diagrams
  of the Markdown preview, from their sources in Cargo's registry), of Material Icon Theme (the file and
  folder icons, `crates/ctrlgit-ui/assets/material-icons/LICENSE`) and of Visual Studio Code, whose
  inline diff algorithm and syntax colours CtrlGit ports (`crates/ctrlgit-core/licenses/LICENSE-vscode.txt`).
- **Linux**: [nFPM](https://nfpm.goreleaser.com) and
  [appimagetool](https://github.com/AppImage/appimagetool) on `PATH`. CI pins the versions it uses
  in `.github/workflows/release.yml`; download the same ones.
- **macOS**: nothing extra (`codesign` and `hdiutil` ship with the system). The app is ad-hoc
  signed, not notarized.
- **Windows**: [Inno Setup 6](https://jrsoftware.org/isinfo.php), installed for all users or per
  user. The task runs [`scripts/package.ps1`](../scripts/package.ps1), which builds the same setup
  and portable zip as CI (`ctrlgit-v<version>-windows-x86_64-setup.exe`, `…-portable.zip`).

A machine builds only its own platform's packages. Packages for every platform come from the
release workflow (next section).

`dist/` is ignored by Git: do not commit packages.

---

## 4. From a change to a release

1. Work on a branch; try the change with **Run on demo repository (safe)**.
2. Run **Verify before commit**, then commit. A user-facing change also adds a line under
   `## [Unreleased]` in `CHANGELOG.md`, in the same commit.
3. Push and open a pull request: the *CI and Release* workflow runs the tests on Linux, Windows and
   macOS and the *Lint* job. Packages are built only for a `vX.Y.Z` tag, or by a manual run
   (*Actions → CI and Release → Run workflow*), which keeps them as run artifacts without publishing.
4. To publish, follow [Releases in the README](../README.md#releases): bump the version in
   `Cargo.toml`, rename `[Unreleased]` in `CHANGELOG.md` to the version, push a `vX.Y.Z` tag. The workflow builds,
   installs and checks every package, then attaches them to a GitHub release.

When GitHub has no macOS machine free, the macOS tests or builds are cancelled after 15 minutes and nothing is
published: `gh run rerun <id> --failed` tries again only what did not pass, and keeps the packages already built.

The maintainer's own setup has two machines: a Linux node where development happens, and a Windows node driven from
it over SSH by [`scripts/win.sh`](../scripts/win.sh), which syncs the working tree without GitHub and runs the
Windows tests, real-window screenshots and the Windows and Linux release packages there (`scripts/win.sh help`).
It is tied to that setup (the Windows paths are fixed in the script; the SSH host is `win` unless
`CTRLGIT_WIN_HOST` names another).

---

## 5. Troubleshooting

- **`error: the lock file … needs to be updated but --locked was passed`**: you changed a
  dependency. Run `cargo build` once without `--locked` to update `Cargo.lock`, and commit it.
- **Run tasks fail on Linux with Wayland/X11 or GPU errors**: the system libraries from the setup
  section are missing, or the task was started without a graphical session.
- **`bash` not found, or the demo task fails, on Windows**: the demo task runs Git Bash from its
  default folder (`C:\Program Files\Git\bin\bash.exe`), not the `bash` on `PATH`, which may be
  WSL's. The other tasks work from any default terminal, Command Prompt included.
- **`nfpm` or `appimagetool` not found**: install them as described in the Package section, or
  point the `NFPM` and `APPIMAGETOOL` environment variables at them.
- **`cargo-about not found`, or it rejects a license**: install it as described in the Package
  section. A dependency under a license that is not listed in `packaging/about.toml` stops the
  packaging: check that it allows MIT distribution, then add it there and in `deny.toml`.
- **The app crashed**: read the terminal output, or `ctrlgit_crash.log` in the temporary folder.
- **The window never appears, and there is no `ctrlgit_crash.log`**: a GPU driver crashed the
  process, which Rust cannot catch; Windows' Event Viewer (*Windows Logs → Application*) names
  the DLL. Pick another graphics API with `WGPU_BACKEND` (`dx12`, `vulkan` or `gl`). On Windows
  the default is DirectX 12 with OpenGL as the fallback, because Intel's Vulkan driver crashed
  the app on a UHD 630 (driver 31.0.101.2141).
