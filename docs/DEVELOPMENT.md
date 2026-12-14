# Developing CtrlGit

How to build, run, test and package CtrlGit day to day, and what each VS Code task does. For how the
code is organised, see [ARCHITECTURE.md](ARCHITECTURE.md); for what the app does, the
[User Guide](USER_GUIDE.md).

---

## 1. Setup

1. **Rust** 1.95 or newer (edition 2024; `rust-version` in `Cargo.toml`), installed with [rustup](https://rustup.rs).
2. **Git** 2.39+ on `PATH`. CtrlGit runs the `git` command for every operation and is tested
   from 2.39 on (older versions run, with a warning; *Stash staged* needs 2.35 and remembering a
   password for the session needs 2.31).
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

Every task is a plain command in a terminal: anything in this guide can also be typed by hand, and
the command each task runs is shown below.

---

## 2. The workspace in one minute

```
apps/ctrlgit/        the executable: window setup and the panic hook (crash log)
crates/ctrlgit-core/ Git logic, no UI: runs git, parses its output, config.json
crates/ctrlgit-ui/   the egui interface: graph, inspector, modals, rebase editor
scripts/             package.sh (installers), demo-repo.sh (throwaway repository)
packaging/           Linux (nFPM, .desktop) and Windows (Inno Setup) packaging files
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

- `main`: four commits and an **uncommitted change** to `README.md`, for staging, committing,
  discarding and stashing;
- `topic`: three commits branched from `main~2`, for **cherry-pick, merge, rebase** and the
  **interactive rebase editor** (right-click a commit → *Cherry-Pick* or *Interactive rebase from
  here…*);
- `conflict`: changes the same line of `shared.txt` as `main`. Merge or rebase it to try the
  **conflict panel** and the 3-way merge editor.

The safe run also gives the app **its own settings** on Linux (`XDG_CONFIG_HOME` points to
`target/demo-config`), so your real `~/.config/ctrlgit/config.json`, recent repositories included,
is left alone. On macOS and Windows the settings location does not follow that variable, so the app
reads and saves your normal settings.

Both run tasks set `RUST_BACKTRACE=1`: if the app panics, the terminal shows where. The same report
is written to `ctrlgit_crash.log` in the system temporary folder (`/tmp` on Linux, `%TEMP%` on
Windows). Every git command the app runs is printed in the terminal (`[git] <repo> $ git …`) and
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
every push to `main`, and no release is built unless it passes on all three. Tests run on the debug profile.

Writing new tests is covered by the [`write-tests`](../.claude/skills/write-tests/SKILL.md) skill.

**Generated invariants.** `crates/ctrlgit-core/tests/discard_invariants_generated.rs` builds random
repositories from a seed (`tests/common/random_repos.rs`) and holds every discard, restore,
*Put Back*, *Undo Stash Apply*, autostash, submodule action and Hard Reset to its preview and to
`git status` (the Hard Reset in one case in ten, drawn apart: `CTRLGIT_INVARIANT_RESET=off` gives
a seed printed before 2026-12-05 the action it stood for; half the committed files replaced by a
folder with a repository get the repository at their very path instead, drawn apart too:
`CTRLGIT_INVARIANT_AT_THE_FILE=off` gives a seed printed before 2026-12-07 the case it stood for).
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
trace of the commands CtrlGit runs, dozens of lines a case). The classes found and not fixed yet
are left out by the named filters of `KNOWN` in the test; `CTRLGIT_INVARIANT_KNOWN=fail` counts
them too. The generator's own two tests (same seed, same case; the minimization) build no
repository and stay in the normal run.

**Testing with other git versions.** The working tree's guard (the confirmations of the
discards, *Discard All*, the Hard Reset, the autostash and the stash, and the rebase that sets
files aside) foresees by itself what git throws away, copying rules of git. So its tests, and
those of the git semantics rules, run with the oldest git CtrlGit is tested with (2.39.5, the git
of Debian 12 and of macOS, `RECOMMENDED_GIT` in `crates/ctrlgit-core/src/ops/tools.rs`), the git of
Ubuntu 24.04 (2.43.7) and the newest one released, each built from its sources into
`~/.cache/ctrlgit-gits/<version>`:

```bash
scripts/test-guard-with-git.sh                  # 2.39.5, 2.43.7 and the newest version in the cache
scripts/test-guard-with-git.sh 2.56.1           # one version of the cache
scripts/test-guard-with-git.sh --build 2.57.0   # download, check and build a version into the cache
```

It puts that git first on `PATH` (where CtrlGit and the tests' fixtures find it) and runs every
test of `ctrlgit-core`, unit and integration, then the generator's 100 cases (*Generated
invariants*, below), and with the oldest git (2.39.5) every test of `ctrlgit-ui` too; the numbers
of each git are printed at the end, the output is in `target/git-versions/<version>.log`. All of
`ctrlgit-core` rather than a list of files: the guard and the git semantics rules live there, and
a list would miss the next test. The UI tests drive the actions that run git end to end (the
stops of a rebase, the conflicts, the hooks), where an old git showed defects the core's tests
did not (the targeted review of 0.32: I4, I8 and two tests that took a new git for granted);
they run with the oldest git only, as the usual suite runs them with a recent one. Building git needs a C compiler, `make` and the
headers of zlib, curl and OpenSSL (`build-essential libz-dev libcurl4-openssl-dev libssl-dev`
on Debian). A test that needs a feature of a newer git checks `ops::git_version` and says it is
skipped, and why; CtrlGit's own code takes the way every git follows, or one for the older git
(as git would do it), never a feature turned off.

**Old gits on Linux only.** The older gits run on the Linux node, not on the Windows one, where
the usual suite runs with the node's Git for Windows (a recent one): what changes between git
versions is git's own code (how `rev-list --stdin`, `range-diff`, `stash store`, the sequencer or
`safe.bareRepository` behave), the same on every system, and the old gits CtrlGit is tested for
are those of Linux distributions (Debian 12, Ubuntu 24.04) and macOS (Apple's git is 2.39). Git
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
CTRLGIT_BENCH_REPO=/tmp/big-history cargo test --release -p ctrlgit-ui --features heap-count --lib bench_ -- --ignored --nocapture
```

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
platform (`ctrlgit-v0.3.0-linux-x86_64.AppImage`, …). It needs:

- **Everywhere**: [cargo-about](https://github.com/EmbarkStudios/cargo-about)
  (`cargo install --locked --features cli cargo-about`), which writes `THIRD_PARTY_LICENSES.txt`,
  the license notices of every crate in the binary, shipped next to `LICENSE` in every package
  ([`scripts/third_party_licenses.sh`](../scripts/third_party_licenses.sh), configured in
  `packaging/about.toml`), and at its end the notices of the Init tab's templates
  (`packaging/about.hbs`), of the components `merman-render` carries (the Mermaid diagrams of the
  Markdown preview, from its sources in Cargo's registry) and of Material Icon Theme (the file and
  folder icons, `crates/ctrlgit-ui/assets/material-icons/LICENSE`).
- **Linux**: [nFPM](https://nfpm.goreleaser.com) and
  [appimagetool](https://github.com/AppImage/appimagetool) on `PATH`. CI pins the versions it uses
  in `.github/workflows/release.yml`; download the same ones.
- **macOS**: nothing extra (`codesign` and `hdiutil` ship with the system). The app is ad-hoc
  signed, not notarized.
- **Windows**: [Inno Setup 6](https://jrsoftware.org/isinfo.php), installed for all users or per
  user. The task runs [`scripts/package.ps1`](../scripts/package.ps1), which builds the same setup
  and portable zip as CI (`ctrlgit-v0.7.0-windows-x86_64-setup.exe`, `…-portable.zip`).

A machine builds only its own platform's packages. Packages for every platform come from the
release workflow (next section).

`dist/` is ignored by Git: do not commit packages.

---

## 4. From a change to a release

1. Work on a branch; try the change with **Run on demo repository (safe)**.
2. Run **Verify before commit**, then commit. A user-facing change also adds a line under
   `## [Unreleased]` in `CHANGELOG.md`, in the same commit.
3. Push and open a pull request: the *CI and Release* workflow runs the tests on Linux, Windows and
   macOS and builds every package without publishing it.
4. To publish, follow [Releases in the README](../README.md#releases): bump the version in
   `Cargo.toml`, rename `[Unreleased]` in `CHANGELOG.md` to the version, push a `vX.Y.Z` tag. The workflow builds,
   installs and checks every package, then attaches them to a GitHub release.

The maintainer's own setup has two machines: a Linux node where development happens, and a Windows node driven from
it over SSH by [`scripts/win.sh`](../scripts/win.sh), which syncs the working tree without GitHub and runs the
Windows tests, real-window screenshots and the Windows and Linux release packages there (`scripts/win.sh help`).
It is tied to that setup (the SSH host and the Windows paths are fixed in the script).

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
