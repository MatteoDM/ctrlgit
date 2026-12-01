---
name: run-app
description: Build, launch and debug the CtrlGit desktop app (eframe/wgpu window) on a safe throwaway repository, read its git command trace and crash log, and take screenshots. Use when asked to run, start, try, screenshot or debug the app, reproduce a UI bug, or confirm a change works in the real window rather than only in tests.
---

# Run and debug CtrlGit

## Launch

```bash
cargo run -p ctrlgit -- /path/to/repository     # debug build
cargo build --release -p ctrlgit && ./target/release/ctrlgit /path/to/repository
```

- The single positional argument is the repository; without it the app opens the last repository,
  else the repository the current directory is in, else the first screen (no git runs there). Paths are canonicalized at startup.
- It is a GUI process that keeps running: start it in the background (Bash `run_in_background`)
  and stop it when done. On Linux it needs a Wayland or X11 session (`WAYLAND_DISPLAY`/`DISPLAY`).
- First-time Linux builds need the system packages listed in `README.md` (CI installs
  `pkg-config libfontconfig1-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev
  libxrandr-dev libxi-dev libgl1-mesa-dev libudev-dev`).

## Use a throwaway repository, never a real one

The app runs real git operations (discard, hard reset, stash drop, force push) and saves its
config on many clicks. To try a change, build a scratch repo in the session scratchpad and point
the app at it:

```bash
repo=<scratchpad>/demo-repo
git init -q -b main "$repo" && cd "$repo"
git config user.name Demo && git config user.email demo@example.invalid
printf 'one\n' > a.txt && git add a.txt && git commit -qm base
git checkout -qb feature && printf 'two\n' >> a.txt && git commit -qam feature
git checkout -q main && printf 'local edit\n' >> a.txt     # leaves a working-tree change
```

To keep the developer's settings untouched as well, always run with a temporary config dir:
`CTRLGIT_CONFIG_DIR=<scratchpad>/cfg cargo run -p ctrlgit -- "$repo"` (PowerShell:
`$env:CTRLGIT_CONFIG_DIR = "<scratchpad>\cfg"`). It works on every platform; `XDG_CONFIG_HOME` only
on Linux, and `APPDATA` never (Windows takes the folder from the Known Folder API). Otherwise the app
reads and writes `~/.config/ctrlgit/config.json` (macOS `~/Library/Application Support/ctrlgit/`,
Windows `%APPDATA%\ctrlgit\`). If a run may have used the real config anyway, check its
`lastOpenedRepo`, `recentRepos` and `repoGroups` for scratch paths.

On Windows, computer-use's `open_application` starts a new instance (the installed CtrlGit, or a
new debug one) without that variable: start the test build only from the shell, and bring its
window forward by clicking it. Stop a stray instance by PID after checking its path, never by
name.

## Observe

- **Git trace**: every git invocation prints `[git] <repo> $ git <args>` to stdout — read the
  background task output to see exactly what a click ran. The same log (with exit code, timing,
  stdout/stderr) is in the in-app console drawer: `Ctrl+\`` or `Ctrl+J`.
- **Logs**: `RUST_LOG=debug` enables `env_logger` output on stderr (`RUST_LOG=ctrlgit_ui=debug`
  to narrow it).
- **Panics**: the panic hook writes message + backtrace to stderr and to `ctrlgit_crash.log` in the OS temp dir (`/tmp` on Linux, `%TEMP%` on Windows)
  (`std::env::temp_dir()`, see `apps/ctrlgit/src/main.rs`). Release builds on Windows have no console, so this file is the only place a panic shows up. Use `RUST_BACKTRACE=1` for a full trace.
- **Screenshots**: on Linux/Hyprland use computer-use or `grim`; the window title is `CtrlGit`.

## Prefer a headless test when possible

Most UI behaviour can be checked without a window by an e2e test in
`crates/ctrlgit-ui/src/app/e2e_tests/` (see the `write-tests` skill) — faster, deterministic, and
it runs in CI. Use the real window for visual/layout questions, GPU/windowing issues, native
dialogs (`rfd` folder picker), external terminal/editor launching and file-manager reveal, which
the headless driver cannot exercise.
