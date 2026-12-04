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
- **Screenshots**: on Linux/Hyprland use computer-use or `grim`; the window title is `CtrlGit`. On
  the Windows test machine, see the next section.

## Windows test machine: the real window from session 0

On the Windows test machine Claude Code runs under the SSH server (`server.exe`), so every process
it starts lives in **session 0**, which has no desktop. CtrlGit cannot open a window there with any
backend, and this is not a CtrlGit bug: DirectX 12 panics creating the swapchain (`0x887A0022`),
Vulkan segfaults in the Intel UHD 630 driver, OpenGL finds no adapter. A `cargo run` from Claude
therefore always fails on this machine; use a headless e2e test, or the script below.

The **computer-use tools are bound to Matteo's Linux PC** (`hostPlatform: linux`), not to this
machine: never use them to look at or click this Windows desktop.

[`scripts/windows-real-window.ps1`](../../../scripts/windows-real-window.ps1) reaches the logged-on
desktop (session 1, the machine logs on automatically) through two temporary scheduled tasks with an
interactive logon (what `schtasks /it` does): one starts the test build with `CTRLGIT_CONFIG_DIR` in
a scratch folder, the other plays a steps file (clicks, keys, text) and saves DPI-aware
`CopyFromScreen` screenshots. At the end it stops the test app by PID (only a build under
`target\`, started by this run, never the installed CtrlGit), releases any file it held and deletes
both tasks. It refuses the real settings folder and an `-Exe` outside `target\`.

**Matteo runs it, not Claude.** The auto-mode classifier refuses creating scheduled tasks from
Claude (even with Matteo's confirmation in the chat), and the permission rule that would allow it is
his to add. So: build, prepare the throwaway repository and the steps file in the scratchpad, then
give Matteo the one command in its own `bash` block (the app shows a Run button), with absolute
paths:

```bash
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/windows-real-window.ps1 -Repo "<scratchpad>\demo-repo" -Steps "<scratchpad>\steps.txt" -Out "<scratchpad>\real-window"
```

Only if Matteo has added a permission rule for it himself may Claude run that command. It takes about
a minute plus the steps' sleeps, prints the screenshots, the driver log and any panic, and exits 1 if
anything failed.

- `-Exe`: the default is `target\debug\ctrlgit.exe` next to the script. In a worktree with no
  build of its own, pass the main checkout's (`C:\Users\headless\Projects\ctrlgit\target\debug\ctrlgit.exe`)
  after checking it was built from the code under test, or build the worktree first.
- `-HoldOpen "<file>;<file>"`: keeps those files open without sharing write or delete for the whole
  run, as an editor or Excel does, for the "file in use" paths of rebase, checkout and discard.
- `-ConfigDir`: by default `<Out>\cfg`, emptied at each run (a first start, maximized window); pass a
  folder to keep settings between runs.

The steps file (the format is in the script's header) is one step per line:

```text
# open the palette and run Rebase Current Branch onto... main
activate
sleep 5000
shot start
keys ^+p
sleep 800
type Rebase Current Branch onto
sleep 800
keys {ENTER}
sleep 1000
type main
sleep 800
keys {ENTER}
sleep 15000
shot after-rebase
```

- `activate` waits (up to 60 s) for the test window and brings it to the front; start with it, then
  sleep a few seconds for the first frame. `keys` takes `SendKeys` syntax (`^` Ctrl, `+` Shift,
  `%` Alt, `{ENTER}`); `type` sends text literally.
- Leave **15 s after an action that runs git** when the machine is loaded (a build or the test suite
  running): the antivirus slows every git process, and a shot taken too early shows the busy state.
- Prefer the command palette and shortcuts to clicks: they do not depend on the layout. For a click,
  take a first run with only `activate` and `shot`, read the coordinates off that screenshot
  (`drive.log` prints the window rectangle) and keep `-ConfigDir` so the layout stays the same.
- One driver run plays the whole file. If you ever change the script to start a task twice, wait until
  the task is no longer `Running` first: Windows silently ignores a start of a running task.

**Reading the results**: open the PNGs in `<Out>\shots\` with the Read tool (`NN-name.png`, in step
order; the whole desktop, 1920x1080 on this machine). A console window (the task's PowerShell)
may show behind the app: ignore it. Status-bar messages are at the bottom left of
the window, toasts at the bottom right; Windows notifications may cover the bottom-right corner.
`<Out>\drive.log` says what each step did (and `ERROR ...` with a hint when the screen is locked),
`<Out>\app.log` is the app's stdout (the `[git]` trace of every command the steps caused), and
`<Out>\app.err.log` its stderr (a panic and its backtrace). If no window appears, look at
`app.err.log` first, then `ctrlgit_crash.log` in `%TEMP%`.

## Prefer a headless test when possible

Most UI behaviour can be checked without a window by an e2e test in
`crates/ctrlgit-ui/src/app/e2e_tests/` (see the `write-tests` skill) — faster, deterministic, and
it runs in CI. Use the real window for visual/layout questions, GPU/windowing issues, native
dialogs (`rfd` folder picker), external terminal/editor launching and file-manager reveal, which
the headless driver cannot exercise.
