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
  and stop it when done. On Linux it needs a Wayland or X11 session (`WAYLAND_DISPLAY`/`DISPLAY`); on the Linux node, the virtual screen below.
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

Stop a stray instance by PID after checking its path (`target/debug`), never by name: Matteo has CtrlGit installed.

## Observe

- **Git trace**: every git invocation prints `[git] <repo> $ git <args>` to stdout — read the
  background task output to see exactly what a click ran. The same log (with exit code, timing,
  stdout/stderr) is in the in-app console drawer: `Ctrl+\`` or `Ctrl+J`.
- **Logs**: `RUST_LOG=debug` enables `env_logger` output on stderr (`RUST_LOG=ctrlgit_ui=debug`
  to narrow it).
- **Panics**: the panic hook writes message + backtrace to stderr and to `ctrlgit_crash.log` in the OS temp dir (`/tmp` on Linux, `%TEMP%` on Windows)
  (`std::env::temp_dir()`, see `apps/ctrlgit/src/main.rs`). Release builds on Windows have no console, so this file is the only place a panic shows up; it has the backtrace whatever `RUST_BACKTRACE` says.
- **Screenshots**: on the Linux node, the virtual screen below; on Windows, `win.sh shot` (below). The window
  title is `CtrlGit`.

## Linux node: the virtual screen

Claude's session on the Linux node has no display (`WAYLAND_DISPLAY`/`DISPLAY` empty; the Hyprland that runs belongs
to the login screen). Use the Xvfb virtual screen `:99` (1600x1000x24; start it with
`Xvfb :99 -screen 0 1600x1000x24 &` if `pgrep -x Xvfb` finds none):

```bash
DISPLAY=:99 WAYLAND_DISPLAY= CTRLGIT_CONFIG_DIR=<scratchpad>/cfg target/debug/ctrlgit <throwaway repo>   # background
DISPLAY=:99 import -window root <scratchpad>/shot.png                                                  # screenshot
```

wgpu falls back to software rendering there (DRI3 warnings are harmless). There is no `xdotool`: drive clicks and keys
with a small Python `ctypes` script on `libXtst.so.6` (`XTestFakeMotionEvent`/`XTestFakeButtonEvent`/
`XTestFakeKeyEvent`, after `XSetInputFocus` on the app's top-level window, since Xvfb has no window manager).
Computer-use is bound to Matteo's laptop, not to this node: never use it to look at the app.

## Windows node: the real window through the desk agent

Processes started over SSH live in **session 0**, which has no desktop: CtrlGit cannot open a window there with any
backend (DirectX 12 panics creating the swapchain, `0x887A0022`; Vulkan segfaults in the Intel UHD 630 driver;
OpenGL finds no adapter). This is not a CtrlGit bug. The real window runs in the logged-on desktop (session 1)
through the **desk agent** (`scripts/windows-desk-agent.ps1`), a persistent process there that the scheduled task
"CtrlGit desk agent" starts at the logon of `headless`. From the Linux node:

```bash
scripts/win.sh shot <scratchpad>/steps.txt                       # demo repository from scripts/demo-repo.sh
scripts/win.sh shot <scratchpad>/steps.txt --repo <scratchpad>/repo --hold a.txt
```

It syncs and builds `target\debug\ctrlgit.exe` on Windows (`--release` for the release build, `--no-build` to reuse
the last one), packs the throwaway repository (the default is `scripts/demo-repo.sh`; `--repo` takes one built here),
queues the job and waits. The agent starts that build with `CTRLGIT_CONFIG_DIR` in the job folder (a first start,
never `%APPDATA%\ctrlgit`), plays the steps, stops the app by PID (only a build under `target\`) and marks the job
done. The shots and logs come back to `target/win-shots/<id>/`: open the PNGs with the Read tool. `--hold <file>`
keeps a file of the repository open without sharing write or delete, as an editor or Excel does, for the "file in
use" paths of rebase, checkout and discard.

The steps file is one step per line (the format is in the header of `scripts/windows-desk-agent.ps1`):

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

- `activate` waits (up to 60 s) for the test window and brings it to the front; start with it, then sleep a few
  seconds for the first frame. `keys` takes `SendKeys` syntax (`^` Ctrl, `+` Shift, `%` Alt, `{ENTER}`); `type` sends
  text literally.
  `clip <name>` saves the clipboard's text to `shots/clipNN-<name>.txt`: the text the app copied (the *Performance
  Report*), whole, without reading it off a screenshot.
- A big repository built on Windows once (e.g. `scripts/bench_repos.py files`, its `.git` copied there and checked
  out under the checkout's `target\bench\`) is opened with `--node-repo target/bench/<name>` instead of `--repo`:
  nothing is shipped, and it stays after the job.
- Leave **15 s after an action that runs git** when the machine is loaded: the antivirus slows every git process, and
  a shot taken too early shows the busy state.
- Prefer the command palette and shortcuts to clicks: they do not depend on the layout. For a click, take a first run
  with only `activate` and `shot`, and read the coordinates off that screenshot (`drive.log` prints the window
  rectangle).
- **Reading the results**: the PNGs are the whole desktop (1920x1080, the dummy DisplayPort plug), in step order.
  Status-bar messages are at the bottom left of the window, toasts at the bottom right; Windows notifications may
  cover the bottom-right corner. `drive.log` says what each step did, `app.log` is the app's stdout (the `[git]`
  trace of every command the steps caused), `app.err.log` its stderr (a panic and its backtrace). If no window
  appears, read `app.err.log` first.

**When `win.sh shot` says the agent is not running or the screen is not usable**, it prints what it found (who is
logged on, whether the session is locked, the agent's processes, the task's state and its log). The fixes:

- *Task not created*: Matteo runs, once (it registers the task for the logon of `headless` and starts it):
  ```bash
  ssh win 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\headless\Projects\ctrlgit\scripts\windows-desk-agent.ps1 -Install'
  ```
  Claude never creates or changes scheduled tasks; `-Uninstall` removes it.
- *Nobody logged on*: the node logs on `headless` automatically at boot (autologon, `AutoAdminLogon=1`); a reboot
  brings the desktop and the agent back.
- *Screen locked or console taken*: nobody should RDP into the node: RDP takes the console session and locks it when
  it disconnects. `tscon 1 /dest:console` from an elevated prompt on the node gives the session back to the console.
  The agent keeps the display awake while it runs; the screen saver must not ask for a password.
- When a sync changes its script the agent starts its task again; if it is not running at all, `win.sh shot` starts
  the task. Its log is `target\desk\agent.log` in the Windows checkout. A timeout, Ctrl+C or `win.sh stop` cancels
  the job: the app and its child processes are closed.

## Prefer a headless test when possible

Most UI behaviour can be checked without a window by an e2e test in
`crates/ctrlgit-ui/src/app/e2e_tests/` (see the `write-tests` skill) — faster, deterministic, and
it runs in CI. Use the real window for visual/layout questions, GPU/windowing issues, native
dialogs (`rfd` folder picker), external terminal/editor launching and file-manager reveal, which
the headless driver cannot exercise.
