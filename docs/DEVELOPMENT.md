# Developing CtrlGit

How to build, run, test and package CtrlGit day to day, and what each VS Code task does. For how the
code is organised, see [ARCHITECTURE.md](ARCHITECTURE.md); for what the app does, the
[User Guide](USER_GUIDE.md).

---

## 1. Setup

1. **Rust** 1.85 or newer (edition 2024), installed with [rustup](https://rustup.rs).
2. **Git** 2.30+ on `PATH`. CtrlGit runs the `git` command for every operation.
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
afterwards. CI runs **Test everything** on Linux, Windows and macOS for every push, and no release
is built unless it passes on all three. Tests run on the debug profile.

Writing new tests is covered by the [`write-tests`](../.claude/skills/write-tests/SKILL.md) skill.

**Benchmarks** run on large throwaway repositories built by `scripts/bench_repos.py` (Python 3
and git), in release mode, and are skipped by the normal test run:

```bash
python scripts/bench_repos.py compare /tmp/big-compare     # 5 000 files changed between two commits
python scripts/bench_repos.py history /tmp/big-history     # 30 000 commits, 5 000 changes, a 100k-line diff
CTRLGIT_BENCH_REPO=/tmp/big-compare cargo test --release -p ctrlgit-ui --lib bench_compare -- --ignored --nocapture
CTRLGIT_BENCH_REPO=/tmp/big-history cargo test --release -p ctrlgit-ui --lib bench_ -- --ignored --nocapture
```

They print frame times and heap use; the [`performance`](../.claude/skills/performance/SKILL.md)
skill explains the budgets, the rules that keep large repositories fast, and reference numbers.

### Quality

| Task | Command | Notes |
| :--- | :--- | :--- |
| **Clippy** | `cargo clippy --workspace --all-targets --locked` | The codebase already has warnings (mostly `collapsible_if`). Check that the files you changed add none. |
| **Format current file** | `rustfmt --edition 2024 <open file>` | Formats only the file in the editor. |
| **Verify before commit** | Test everything, then Clippy | The check to run before committing or opening a pull request. |

Do not run `cargo fmt` on the whole workspace: the code is not rustfmt-clean, and it would rewrite
thousands of unrelated lines and bury your real change in the diff. Format new files, and files
that were already clean. **Format current file** is the safe way to do that.

### Package

| Task | What it produces in `dist/` |
| :--- | :--- |
| **Package for this platform** | Linux: `.AppImage`, `.deb`, `.rpm`, `.pkg.tar.zst`. macOS: `.dmg`. Windows: the setup `.exe` and the portable `.zip`. |
| **Clean** | Deletes `target/` (every build, several GB) and `dist/`. |

On Linux and macOS the task runs [`scripts/package.sh`](../scripts/package.sh) with no arguments:
it builds the release binary, takes the version from `Cargo.toml` and names the files after the
platform (`ctrlgit-v0.3.0-linux-x86_64.AppImage`, …). It needs:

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

---

## 5. Troubleshooting

- **`error: the lock file … needs to be updated but --locked was passed`**: you changed a
  dependency. Run `cargo build` once without `--locked` to update `Cargo.lock`, and commit it.
- **Run tasks fail on Linux with Wayland/X11 or GPU errors**: the system libraries from the setup
  section are missing, or the task was started without a graphical session.
- **`bash` not found, or the demo task fails, on Windows**: the demo task runs Git Bash from its
  default folder (`C:\Program Files\Gitinash.exe`), not the `bash` on `PATH`, which may be
  WSL's. The other tasks work from any default terminal, Command Prompt included.
- **`nfpm` or `appimagetool` not found**: install them as described in the Package section, or
  point the `NFPM` and `APPIMAGETOOL` environment variables at them.
- **The app crashed**: read the terminal output, or `ctrlgit_crash.log` in the temporary folder.
