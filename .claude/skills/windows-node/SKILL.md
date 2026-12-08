---
name: windows-node
description: Run CtrlGit's Windows work from the Linux node over SSH with scripts/win.sh — sync the working tree to the Windows node without GitHub, run the Windows test suite, clippy, check and builds there, build the Windows and Linux release packages and fetch them back. Use when a change needs the Windows suite or lint, when verify asks for "Windows natively", when packaging a release, or when asked to run or look at anything on the Windows machine.
---

# The Windows node

Claude works on the Linux node (`omarchy`). The Windows node (`headlesswin11`, Windows 11, i5-10400T,
Intel UHD 630 with a dummy DisplayPort plug, autologon of `headless`, Docker Desktop, Inno Setup 6, cargo-about,
`gh`) is reached as SSH host `win` (key `~/.ssh/id_ed25519`, authorized in
`C:\ProgramData\ssh\administrators_authorized_keys` there). Its OpenSSH default shell is Windows PowerShell 5.1:
`ssh win "<PowerShell>"`.

After a reboot everything the node is used for comes back with no one at the machine: sshd at boot, then the
autologon of `headless`, which starts the desk agent's task and Docker Desktop (`"AutoStart": true` in
`%APPDATA%\Docker\settings-store.json`, and its `HKCU\…\Run` entry enabled under `Explorer\StartupApproved\Run`,
first byte `02`). Docker Desktop started over SSH
(`docker desktop start`) runs in session 0 and dies when that SSH connection closes: it is not a way to start it
for later jobs.

Everything goes through `scripts/win.sh`; `scripts/win.sh help` prints the usage.

| Command | Does |
| :--- | :--- |
| `win.sh sync` | Makes the Windows checkout match this working tree (committed or not). |
| `win.sh test [filter]` | sync, then `cargo test --workspace --locked --no-fail-fast [filter]`. Arguments starting with `-` go to `cargo test --locked` as they are, without `--workspace` (`win.sh test -p ctrlgit-core stash`). Ends with the summed `passed/failed/ignored` and each failed test. |
| `win.sh check` / `clippy` | sync, `cargo check` / `cargo clippy … -- -D warnings` on the workspace, all targets. |
| `win.sh build [--release]` | sync, `cargo build --locked -p ctrlgit`. |
| `win.sh package [--dry-run]` | sync, `scripts/package.ps1`: setup.exe and portable zip in `dist\` (`dist\dry-run\` with `--dry-run`). It packages the synced working tree: for a release, run it on the clean, tagged checkout (`release` skill). |
| `win.sh linux-packages [--dry-run]` | The Linux packages of tag `vX.Y.Z` (the version in `Cargo.toml`) in Docker on Windows, with the arm64 smoke test, copied into `dist\`. `--dry-run` packages the synced snapshot with no tag anywhere, into `dist\dry-run\`. |
| `win.sh fetch <dir> [--version X.Y.Z] [--dry-run]` | Copies `dist\ctrlgit-vX.Y.Z-*` (`dist\dry-run\` with `--dry-run`) into `<dir>`. |
| `win.sh shot [<steps>] [--repo <dir> \| --node-repo <folder>] [--hold <file>]… [--release] [--no-build]` | The real window: builds, ships a throwaway repository (or opens one already under the Windows checkout's `target/` with `--node-repo`, e.g. a 100 000-file benchmark repository too big to ship each time), has the desk agent play the steps in the desktop session, brings the shots back to `target/win-shots/<id>/` (`run-app` skill). |
| `win.sh run '<cmd.exe line>'` | Runs a command line in the checkout, without syncing. Avoid `"` in it. |
| `win.sh stop` | Stops a `win.sh` job still running on Windows, and its containers. |

- **Exit code and logs**: the exit code is the remote command's; 2 means `win.sh` refused or could not reach the node
  (the message says which). The full output of every job is in `target/win-logs/<time>-<cmd>.log` of the checkout it
  ran from: read the log rather than the task output.
- **Run long jobs in the background** (Bash `run_in_background`): a cold build of the test suite takes 15–25 minutes,
  a warm one a few; clippy after a test build is quick.
- **One job at a time.** A lock shared by every checkout and worktree of this node makes a second `win.sh` wait (it
  says who holds it), and a job refuses to start while one of an earlier `win.sh` still runs on Windows.
- **Stopping**: Ctrl+C or a SIGTERM to `win.sh`'s process group stops the remote job too. A SIGTERM to `win.sh`
  alone acts only once the remote command ends; a `win.sh` killed with SIGKILL, or a dropped connection, leaves it
  running. After stopping a background task, run `win.sh stop` (the next job refuses to start otherwise).
- `win.sh test` refuses to start while a container or a `docker build` runs on Windows: timing-sensitive tests fail
  under that load.
- **A failing test is reported, never retried until green.** Windows is slower (antivirus on every git process,
  2.0 GHz CPU): a timing failure that passes on Linux is still a finding.

## How sync works

- The working tree (tracked and untracked files, `.gitignore` respected) becomes a commit made with a temporary
  index under `refs/ctrlgit-node/snapshot`; the branch, the index and the stash are not touched. A clean tree syncs
  `HEAD` itself. Untracked files over 50 MB stop the sync; an untracked nested repository makes `git add` fail: ignore
  or move it.
- Only what the checkout lacks is bundled (`git bundle` excluding its `refs/ctrlgit-node/synced`), copied with `scp`
  and fetched there. Then every sync checks the commit out (detached HEAD) with `checkout -f` and `clean -fd`: any
  change made there is discarded, the ignored `target\` and `dist\` stay, so builds are incremental. A sync takes
  2–3 s; the first one sends the whole history (about 11 MB).
- The checkout is `C:\Users\headless\Projects\ctrlgit`, the only one on that machine, `core.autocrlf=true` like any
  Windows checkout. Never edit files there: change them here and sync. Its `main` stays where it was (behind
  `origin`, unused); nothing is pushed from it. `target\node\` there holds the last bundle and the release staging
  folders (`release\vX.Y.Z[-dry]\`).
- No GitHub round-trip: nothing is pushed to test.

## Desk agent

`scripts/windows-desk-agent.ps1` runs in the logged-on desktop (session 1), started at the logon of `headless` by the
scheduled task "CtrlGit desk agent". It polls `target\desk\inbox\` of the checkout, runs each job in
`target\desk\jobs\<id>\` and writes a heartbeat (`target\desk\agent.json`: time, whether the screen is usable)
that `win.sh shot` checks first (also during a job, with the job's id). When a sync changes its script it exits and
starts its task again. If it is not running, `win.sh shot` starts the task (starting the existing task is fine;
creating or changing it is Matteo's). A timeout, Ctrl+C or `win.sh stop` cancels a desk job: the agent stops at the
next step, closes the app and its child processes.

- Matteo creates the task once with
  `ssh win 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\headless\Projects\ctrlgit\scripts\windows-desk-agent.ps1 -Install'`
  (`-Uninstall` removes it). Claude never creates or changes scheduled tasks: if the task is missing, give him that
  command.
- A job drives CtrlGit only: before each input step the test app must be in front (one attempt to bring it back,
  then the job stops), and keys that leave it (`^{ESC}`, `%{TAB}`, `%{ESC}`) are refused. `--repo` refuses a
  repository with a network remote: the app on Windows could push with the credentials there.
- Notification toasts are off for `headless` (`HKCU\Software\Microsoft\Windows\CurrentVersion\PushNotifications`,
  `ToastEnabled=0`, set by Matteo), so none covers the bottom-right corner of the shots.
- It needs: autologon of `headless` (`AutoAdminLogon=1`, so a reboot brings it back), the screen never locked (the
  agent keeps the display awake; no password on the screen saver), and **no RDP**. The dummy DisplayPort plug gives
  the desktop 1920x1080.
- The script must exist in the synced tree: a sync from a branch older than the agent removes it from the checkout.
  The running agent goes on, but the task cannot start it again until a sync brings the script back.

## Rules

- Read-only probes need no `win.sh`: `ssh win "Get-PSDrive C"`, `ssh win "docker ps"`. Anything that changes the
  machine beyond the checkout (installing software, services, scheduled tasks, Defender, firewall,
  `authorized_keys`, Docker volumes) is Matteo's: prepare the command and ask him.
- Processes started over SSH live in session 0, with no desktop: the app cannot open a window there. The real window
  goes through the desk agent (above).
- Don't RDP into the node: RDP takes the console session and locks it. If it happened, `tscon 1 /dest:console` from
  an elevated prompt on the node gives the session back.
- Free space on C: matters (Docker's `docker_data.vhdx` only grows): `ssh win "Get-PSDrive C"` before a release.
