# Platform

What CtrlGit asks of each operating system, and where in the code it asks it. CtrlGit runs on Windows, Linux and
macOS and promises the same behavior on the three ([product.md](product.md#what-stays-the-same)); where it cannot,
the user guide says so. Platform code is gated with `#[cfg(windows)]`, `#[cfg(unix)]`,
`#[cfg(target_os = "linux")]` and `#[cfg(target_os = "macos")]` inside the module that owns the need, so that the rest
of the program calls one function on every platform.

The facts below are taken from the code as of 2026-12-11. A statement marked *(not verified)* comes from a dependency's
documented behavior and was not checked in its source.

## The interface

| Area | What the rest of the program sees | Where |
| --- | --- | --- |
| Window and drawing | `eframe::run_native` with the wgpu renderer; `CtrlGitApp` is an `eframe::App`; the app sets the backends, the size and the icons before the window shows | `apps/ctrlgit/src/main.rs`, `windows_window.rs`, `placement.rs` |
| Start-up environment | Functions `main` calls before any thread: complete the environment, forget the repository it names | `ctrlgit-core/src/launch_env.rs` |
| Settings folder | `config::get_config_path()`: the path of `config.json`; `window.ron` and `commit-messages.json` beside it; `CTRLGIT_CONFIG_DIR` replaces the folder | `ctrlgit-core/src/config.rs` |
| Running git | `git::exec::git_exec*` (arguments in, text or bytes out, `AppResult`), `find_git()`, `cancellable(flag, f)`, `command_line_runs` | `ctrlgit-core/src/git/exec.rs` |
| Stopping what git started | `stop_process_tree(child, tree)` with a `ProcessTree` (a process group on Unix, a job object on Windows) | `git/exec.rs` |
| Questions of git and ssh | `askpass::let_git_ask(cmd)`, `askpass::forbid_prompts(cmd)`; the executable started as askpass client or credential helper; the dialog in the window | `ctrlgit-core/src/askpass.rs`, `credential_cache.rs` |
| SSH | `ssh::set_ssh(mode)`, `ssh::apply(cmd)`: the `GIT_SSH_COMMAND` of the mode | `ctrlgit-core/src/ssh/` |
| Secrets | `secrets::*` over the `Keychain` trait; `SystemKeychain` only in the app, memory in tests | `ctrlgit-core/src/secrets.rs`, `credential_cache.rs` |
| The bin | `trash::move_to_trash(paths)`, `bin_name()`, `why_the_bin_would_not_keep_them(paths)`; a folder stand-in in tests | `ctrlgit-core/src/trash.rs` |
| Watching a repository | `watcher::start_watcher(root, tx) -> WatcherHandle`; the root's name sent on a debounced change | `ctrlgit-core/src/watcher.rs` |
| Opening a folder, a file or a link | `external::open(ctx, target, failure)`, on a thread; a failure comes back as a status message | `ctrlgit-ui/src/external.rs` |
| Terminal and editor | `ops::open_terminal(path)`, `ops::open_in_editor(path, command)`, `ops::is_editor_available(command)` (cached, looked up on a thread) | `ctrlgit-core/src/ops/tools.rs` |
| Integrated terminal | `TerminalSession::spawn(ctx, cwd, rows, cols)`: a shell in a pseudo-terminal | `ctrlgit-ui/src/terminal.rs` |
| File pickers | Functions of `dialog` that answer on a channel; one picker at a time | `ctrlgit-ui/src/dialog.rs` |
| Scrolling | `scroll::WheelScaling::apply` on the raw input; the system's lines per notch | `ctrlgit-ui/src/scroll.rs` |
| Paths | `discover::canonical_path`, `simplify_verbatim_path` | `ctrlgit-core/src/git/discover.rs` |
| Files of a repository's content | `contained` reads: regular files inside the repository's folder | `ctrlgit-core/src/contained.rs` |
| Fonts | Fonts built into the binary; nothing read from the system at start | `ctrlgit-ui/src/icons.rs`, `epaint_default_fonts` |
| Crash log | The panic hook writes `ctrlgit_crash.log` in `std::env::temp_dir()` | `apps/ctrlgit/src/main.rs` |

The allocator is mimalloc on every platform (`#[global_allocator]` in `main.rs`).

## Windows

| Need | Calls, libraries, crates |
| --- | --- |
| Window | winit through eframe; the window's position, size (fitted to the screen) and icons are set before it shows (`windows_window.rs`: `windows-sys` `Win32_UI_WindowsAndMessaging`, `Win32_UI_HiDpi`, `Win32_Graphics_Dwm`); the icons come from the `.exe`'s resources (`winresource` in `apps/ctrlgit/build.rs`). Release builds are GUI programs (`windows_subsystem = "windows"`): no console, so `ctrlgit_crash.log` is the only trace of a panic. |
| GPU | wgpu with DirectX 12 and OpenGL as the fallback, never Vulkan unless `WGPU_BACKEND` names it (`windows_backends`): Intel's Vulkan driver crashed the app before its window appeared. Textures as large as the adapter allows, at least 8192 (`surface_limits`). |
| Settings folder | `%APPDATA%\ctrlgit\`, from the Known Folder API (`directories::BaseDirs`): setting `APPDATA` does not move it, only `CTRLGIT_CONFIG_DIR` does. |
| Home folder | `launch_env::use_git_s_home_folder`: `HOME` is set to the home Git for Windows uses (`%HOMEDRIVE%%HOMEPATH%` when it exists, else `%USERPROFILE%`) when it is not the profile, so in-process reads and SSH settings look where git does. |
| Keychain | Windows Credential Manager (`keyring` 4, `windows-native-keyring-store`), service `CtrlGit`. |
| Bin | The Recycle Bin through the shell's `ITransferSource::RecycleItem`, which only recycles (`trash` crate, COM apartment-threaded, on a thread of its own, `ctrlgit-trash`): all files of a discard in one call, file by file. Refused before anything is touched, with why, for a network drive, a removable drive, a bin turned off or set to delete at once, or one too small, and for a name the shell could take for another file (`aux.txt`). |
| Starting a process | `CREATE_NO_WINDOW` on every git and helper (`hide_console_window`); a `.cmd` or `.bat` program (`code.cmd`) runs through `cmd.exe` with its console hidden. A command line stops at 32 767 characters, so long lists of paths are split under `COMMAND_LINE_BUDGET` (24 000). |
| Cancelling git | The process joins a job object (`CreateJobObjectW`, `AssignProcessToJobObject`); a cancel stops its processes one by one, sparing git's daemons (`GIT_DAEMONS`: the fsmonitor daemon, the credential cache), then `taskkill /T /F /PID`. git cannot remove its locks then: CtrlGit removes the `index.lock` and `HEAD.lock` the stopped command took, never one another process holds open. |
| Questions of git and ssh | A loopback TCP port (`127.0.0.1:0`) and a random token. Git for Windows' `GIT_ASK_YESNO` ("Should I try again?", a file held open) is answered in CtrlGit's dialog. `DISPLAY=:0` is set when absent, so that Windows 10's own OpenSSH (8.1, before `SSH_ASKPASS_REQUIRE`) asks askpass. |
| SSH agent | *Local agent* mode runs the system's `OpenSSH\ssh.exe`, the only ssh that talks to Windows' `ssh-agent` service; *System* mode leaves Git for Windows' ssh and its configuration in charge. Private keys are protected with a security descriptor that lets only the user read them (`ssh/keys.rs`). |
| Opening a folder or a link | The `open` crate with `ShellExecuteExW` (feature `shellexecute-on-windows`), on a thread: PowerShell took 1.3–1.5 s and failed where a policy limits it. *Reveal in folder* opens the folder. |
| Terminal | `wt.exe -d <folder>` (Windows Terminal), else `cmd.exe /c start cmd.exe` in the folder. |
| Editor | The command of Settings, found on `PATH` also as `<name>.cmd` and `<name>.exe`. |
| File watcher | `notify`'s `RecommendedWatcher` (ReadDirectoryChangesW) *(not verified)*. |
| Integrated terminal | `portable-pty`'s native pseudo-terminal (ConPTY) with its default program, `%ComSpec%` *(not verified)*. |
| File pickers | `rfd` (the system's dialogs). |
| Wheel | The lines and characters a notch scrolls, from `SystemParametersInfoW` (`SPI_GETWHEELSCROLLLINES`), read at start and when the window comes back to the front. |
| Packages | `setup.exe` (Inno Setup, per-user install without admin by default, `MinVersion=10.0`, unsigned) and a portable zip, x86_64 only. |

## Linux

| Need | Calls, libraries, crates |
| --- | --- |
| Window | winit through eframe, Wayland and X11 (eframe features `wayland`, `x11`); app id `ctrlgit`, the name of `ctrlgit.desktop`, so docks show the installed icon; maximized the first time, asked again once shown. |
| GPU | wgpu's default backends, Vulkan and OpenGL (`WGPU_BACKEND` picks one); on the Linux node's Xvfb screen, software rendering. |
| Settings folder | `$XDG_CONFIG_HOME/ctrlgit/`, else `~/.config/ctrlgit/`. |
| Keychain | The Secret Service over D-Bus (`keyring` 4, `zbus-secret-service-keyring-store`): GNOME Keyring, KWallet. A keychain that cannot be reached keeps the secrets in memory for the session, and Settings says so. |
| Bin | The freedesktop.org trash (`~/.local/share/Trash`, or the `.Trash-<uid>` of another drive), `trash` crate, feature `freedesktop`. A symbolic link does not go to a Trash on another file system (for example from a drive where the user cannot make `.Trash-<uid>`): links are moved first, so the discard is refused with every file where it was. |
| Starting a process | `std::process::Command`; a git that may be cancelled runs in a process group of its own (`process_group(0)`); a git that may not ask runs in a session of its own (`setsid`), so ssh never reaches the terminal CtrlGit was started from. Terminals and editors are started detached: null standard streams, a process group of their own. |
| Cancelling git | A git that may be running a hook first gets `SIGINT`, as `Ctrl+C` gives it, and 10 s to end on it. `SIGTERM` to the group, which git answers by removing its lock files; the whole group is waited for (a group seen empty gets no more signals), and `SIGKILL` goes to what is left after 2 s. Nothing is removed by CtrlGit after a stop on Unix. git 2.55 and later puts its fsmonitor daemon in a session of its own, so the stop spares it. |
| Questions of git and ssh | A Unix socket in a folder created new with mode `0700`, and a random token. |
| SSH agent | The `ssh` on `PATH` with the user's `SSH_AUTH_SOCK`. Private keys are written with mode `0600` in a `0700` folder. |
| Opening a folder or a link | The `open` crate (`xdg-open` and the desktop's equivalents) *(not verified)*, on a thread. |
| Terminal | `$TERMINAL`, else `xdg-terminal-exec --dir=<folder>`, else the first of `foot`, `x-terminal-emulator`, `gnome-terminal`, `ptyxis`, `alacritty`, `kitty`, `konsole`, `wezterm`, `xfce4-terminal`, `xterm` found on `PATH`, with its own working-folder flag; else the folder is opened. |
| Editor | The command of Settings, found on `PATH`. |
| File watcher | `notify`'s `RecommendedWatcher` (inotify) *(not verified)*. |
| Integrated terminal | `portable-pty`'s Unix pseudo-terminal with the user's shell (`$SHELL`) *(not verified)*, `TERM=xterm-256color`, `COLORTERM=truecolor`. |
| File pickers | `zenity`, else `kdialog`, each in a process of its own; else `rfd`. |
| Packages | AppImage, `.deb`, `.rpm`, `.pkg.tar.zst` for x86_64 and aarch64, built in `ubuntu:22.04`; they depend on `git`, `libxkbcommon` and the EGL and OpenGL libraries (`packaging/linux/nfpm.yaml`). |
| Building | `pkg-config`, and the development files of fontconfig, xkbcommon, Wayland, X11 (Xcursor, Xrandr, Xi), Mesa's OpenGL and udev (the CI's list). |

## macOS

macOS is out of the 1.0 (decision D19): no machine of the setup is a Mac, and the `ctrlgit` binary has never been
opened on one. The code below compiles for macOS and its libraries pass clippy for `aarch64-apple-darwin`; the test
suite runs on the macOS runners of GitHub Actions (`macos-latest`); what the window does there is read from the code,
not seen.

| Need | Calls, libraries, crates |
| --- | --- |
| Window | winit through eframe; the Dock icon of a running CtrlGit is `icon-macos.png` (Apple's grid). |
| GPU | wgpu's default backend on macOS, Metal *(not verified)*. |
| Start-up environment | An app opened from the Dock or the Finder has the system's minimal `PATH` and no `LANG`: `launch_env::complete_for_an_app_opened_from_the_dock` adds Homebrew's folders and those `path_helper` reads (`/etc/paths`, `/etc/paths.d`) at the end of `PATH`, and sets a UTF-8 `LANG` when no locale is set. |
| Settings folder | `~/Library/Application Support/ctrlgit/`. |
| Keychain | The macOS Keychain (`keyring` 4, `apple-native-keyring-store`). |
| Bin | The Trash through `NSFileManager`, in process: the `trash` crate's default asks Finder through `osascript`, which needs the *Automation* permission and takes every path in one argument. Finder's *Put Back* is what this way loses. |
| Starting and cancelling a process | As on Linux (process groups, `setsid`, `SIGINT` where a hook may run, `SIGTERM`, then `SIGKILL`). A process being started as a signal goes out may miss it there: it is stopped by force 2 seconds later, and can leave its lock *(read from Apple's sources and one red run, not reproduced)*. Apple's git (2.50) does not move its fsmonitor daemon out of the group: a cancel stops it, and the next command starts it again. |
| Questions of git and ssh | A Unix socket in a `0700` folder and a random token, as on Linux. |
| SSH agent | The `ssh` on `PATH` with `SSH_AUTH_SOCK`. |
| Opening a folder or a link | The `open` crate (the `open` command) *(not verified)*. |
| Terminal | `open -a Terminal <folder>`. |
| Editor | The command of Settings on `PATH`; else `open -a "<application>"` for `code`, `cursor`, `subl`, `zed`, `idea`, `charm`, found in `/Applications`. |
| File watcher | `notify`'s `RecommendedWatcher` (FSEvents) *(not verified)*. |
| Integrated terminal | `portable-pty`'s Unix pseudo-terminal with the user's shell *(not verified)*. |
| File pickers | `rfd` (the system's panels). |
| Packages | A `.dmg` for arm64 and one for x86_64, ad-hoc signed, not notarized, `LSMinimumSystemVersion` 11.0 (`scripts/package.sh`); in every release from 0.35.0, as a preview (D31). |

## Cross-cutting

**Paths.** A repository is known by its folder as UTF-8 text (`root: &str` through `ctrlgit-core`); the folder given
at start is read with `args_os`, so a name that is not Unicode is still a folder. On Windows, `canonicalize` gives
verbatim paths (`\\?\C:\repo`, `\\?\UNC\server\share`) that editors, terminals and remote URLs do not understand: the
prefix is removed when the plain path means the same and is shorter than 260 characters (`simplify_verbatim_path`).
Paths in tests are compared after `canonicalize()` on both sides (macOS' `/var` is `/private/var`).

**Long paths.** Windows' `MAX_PATH` (260) is kept in mind where CtrlGit writes paths (the short names of the test areas,
the verbatim form kept beyond 260); git's own `core.longpaths` is the user's setting, left as it is. The command line's
limit (32 767 characters) is met by splitting long lists of paths over several commands.

**Encodings.** git's output is read in `-z` and `%x00` forms, and with `core.quotePath=false` where a command prints
paths as text, so paths arrive as git wrote them. A file's content in another encoding than UTF-8 is detected
(`chardetng`) and decoded (`encoding_rs`) for the diff and the file view. git's messages are forced to English
(`LC_MESSAGES=C`, `LANGUAGE` removed), whatever the user's locale, because CtrlGit recognises some of them.

**Line endings.** CtrlGit leaves line endings to git and to the repository's `core.autocrlf` and `.gitattributes`;
Settings has a card to set `core.autocrlf`. The test fixtures set `core.autocrlf false`. The project's own Windows
checkout is CRLF and its Linux one LF; `.gitattributes` keeps the Init templates byte for byte and the shell scripts
LF.

**Antivirus and slow process starts.** On a Windows machine with an antivirus every process start and every file open
costs tens of milliseconds to a second. The whole program is shaped by it: no git process and no filesystem probe per
frame, one git command for a selection, in-process reads with gix, one look at the configuration files per request
(rules R3.1 to R3.7 of [code-rules.md](code-rules.md)).

**The environment.** `main` removes the variables that would send every git to another repository
(`GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, … `launch_env::REPOSITORY_VARIABLES`) before any thread starts, on
every platform; it keeps those that add settings (`GIT_CONFIG_PARAMETERS`, `GIT_CONFIG_COUNT`) or choose a program
(`GIT_SSH_COMMAND`, `GIT_EXEC_PATH`).

**git.** CtrlGit runs the `git` on `PATH` (resolved once) or the executable chosen in Settings. It is tested from git
2.39 on (`RECOMMENDED_GIT`, Debian 12's git): every test of `ctrlgit-core` passes with 2.39.5, 2.43.7 (Ubuntu 24.04),
2.45.4 and 2.56.1 (`scripts/test-guard-with-git.sh`, 0.32 phase 7); `docs/ROADMAP.md` says what fails below. An older git runs, with a warning above the graph, never a block. What
an older git lacks:

| git | What depends on it |
| --- | --- |
| 2.30 | `git maintenance start`, proposed among the speed-ups of large repositories (`MAINTENANCE_GIT`) |
| 2.31 | Remembering a password for the session |
| 2.35 | *Stash staged* (`git stash push --staged`) |
| 2.37 | Below it, what a confirmation says a discard or a Hard Reset throws away may be wrong (the guard's tests pass with 2.39 and 2.42, not with 2.35; README) |
| 2.38 | `rebase --update-refs` for stacked branches (`UPDATE_REFS_GIT`); `merge-tree --write-tree` for the conflict preview (`MERGE_TREE_GIT`) |
| 2.45 | `merge-tree --merge-base` with trees, which replaying a rebase commit by commit needs (`MERGE_TREE_TREES_GIT`; 2.44 wants a commit there) |
| 2.47 | Commits, merges, rebases and fetches end with `git maintenance run --auto --detach`, which outlives them (the tests turn it off) |
| 2.51 | `pull.autoStash` is read, and decides a pull's autostash alone (`PULL_AUTOSTASH_GIT`) |
| 2.54 | Hooks set in the settings are switched off by name, one by one, for *Continue without hooks* (`config_hooks_off_by_name`) |
| 2.55 | The fsmonitor daemon leaves the process group, so a cancel spares it on Unix |

**OpenSSH.** Questions reach CtrlGit's dialog through `SSH_ASKPASS` with `SSH_ASKPASS_REQUIRE=force`, from OpenSSH
8.4; Windows 10's own 8.1 asks askpass only with a `DISPLAY`, which CtrlGit sets.

## Minimum versions

| What | Minimum | Where it is set |
| --- | --- | --- |
| Rust | 1.95, edition 2024 (egui 0.37 needs it) | `rust-version` in the root `Cargo.toml` |
| Windows | Windows 10, x86_64 | `MinVersion=10.0` in `packaging/windows/ctrlgit.iss` |
| macOS | 11.0, arm64 and x86_64 | `LSMinimumSystemVersion` in `scripts/package.sh` |
| Linux | The glibc of Ubuntu 22.04, x86_64 and aarch64; Wayland or X11 | `scripts/release_linux.sh`, the build images |
| GPU | DirectX 12 or OpenGL (Windows), Vulkan or OpenGL (Linux), Metal (macOS), textures of 8192 pixels | `apps/ctrlgit/src/main.rs` |
| git | 2.39 tested; older runs with a warning | `RECOMMENDED_GIT`, `crates/ctrlgit-core/src/ops/tools.rs` |
| OpenSSH | 8.4 for the questions in CtrlGit's dialog (8.1 on Windows 10, with `DISPLAY`) | `askpass.rs` |

## What is wanted and not yet true

- **macOS is not supported for the 1.0** (decision D19). Only the *CI and Release* workflow (`macos-latest`) runs the
  suite on macOS, again since 16/12/2026; the macOS code is linted from Linux and read, and nobody has opened the
  window on a Mac. It becomes true when a Mac joins the setup the way the Windows node did.
- **Nothing is signed by a certificate.** The Windows installer is unsigned, so SmartScreen warns at first (the guide
  explains it and `SHA256SUMS.txt`); the macOS app is ad-hoc signed and not notarized. Signing is left until after the
  1.0 (decision D19).
