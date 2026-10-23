# Changelog

All notable changes to CtrlGit. The release workflow publishes the section matching the tag
as the GitHub release notes, so add a `## [X.Y.Z]` section before tagging `vX.Y.Z`.

## [Unreleased]

### Added
- Installers for every platform. Windows: a setup that installs for the current user only by
  default, with no administrator rights (or for all users, with them), plus a portable zip.
  macOS: a `.dmg` to drag CtrlGit into Applications. Linux: `.deb`, `.rpm`, Arch `.pkg.tar.zst`
  and `.AppImage`, for x86_64 and aarch64.
- `ctrlgit.exe` carries the CtrlGit icon, and on Linux the window is matched to its menu entry
  and icon.
- Long commit messages scroll in an area you resize by dragging the grip below them.
- An interactive rebase editor, shown in place of the graph: reorder commits by dragging or
  with `Ctrl+↑/↓`, and pick, reword, squash or drop each one (`P`/`R`/`S`/`D`). It opens for a
  cherry-pick of the selected commits onto HEAD, for *Interactive rebase from here...* on a
  commit of the current branch, and for *Edit messages of N commits...* to reword several
  commits at once. It runs as one `git rebase -i`, so a conflict stops it like any rebase.

### Changed
- Large diffs open and scroll smoothly: the unified diff view draws only the rows on screen
  (a 12,000-line diff went from ~230 ms for the first frame and ~25 ms per frame to ~9 ms and
  under 1 ms), and drag-selecting lines no longer slows down with the diff length.
- Clicking a file loads its diff in the background with a spinner instead of freezing the
  window while git runs; the open diff also refreshes in the background while you edit.
- Opening or switching repositories no longer lists every tracked file up front; the *Files*
  tab loads the list in the background when it is shown.
- The `git` executable is located once instead of searching `PATH` on every command.
- Selecting a commit, staging and unstaging (files, all changes, selected lines), committing,
  checking out and confirmed discards/resets no longer freeze the window while git runs. They
  go through one background queue in click order, so a commit always includes what was staged
  just before it, and several quick clicks are queued instead of rejected.

### Fixed
- Rebase, reword, cherry-pick and revert no longer stop on every commit in repositories whose
  hooks read the branch name or check an issue id in the message; Continue no longer fails the
  same way. Normal commits still run the hooks.
- Commits already replayed by a rebase or cherry-pick in progress appear in the graph after
  each Continue.
- Opening a repository that was deleted or moved removes it from the list and falls back to
  one that exists.
- Sidebar sections (LOCAL, REMOTE, SUBMODULES, TAGS, WORKTREES, STASHES) remember whether they
  are expanded or collapsed when switching repositories or submodules and across restarts;
  LOCAL and SUBMODULES are no longer forced open on every repository switch.
- Sidebar rows keep their status badges (`SYNC`, `GONE`, `synced`, `current`, ...) pinned to the
  right when the sidebar is narrow: names are shortened with "…" first, then badges switch to a
  compact form, instead of overlapping the icon and the name.

## [0.3.0] - 2026-10-22

First published release with downloadable builds for Linux (x86_64, aarch64), Windows (x86_64)
and macOS (Apple Silicon, Intel).

### Added
- Background fetch of every remote, every 5 minutes by default
  (*Settings → General → Remote Updates*, `0` turns it off). Remotes that need a password or
  passphrase are skipped instead of opening a prompt; the first failure is shown in the status bar.
- The window refreshes as soon as it regains focus.
- Remote tags: a tag that exists on a remote but not locally (for example deleted only locally)
  is shown as a dashed badge with a cloud icon in the graph and under *TAGS* in the sidebar, and
  can be restored or deleted from the remote. The list is updated on every fetch.

### Changed
- Much cheaper live refresh: history is rebuilt only when refs actually move, detected from the
  filesystem. An idle repository now costs one `git status` per refresh instead of ~22 git
  processes, and submodules are inspected only when one of them moves.
- The refresh timer slows to 30 seconds while the window is in the background.
- A full refresh requested while another refresh is running is queued instead of dropped.
- Switching to a submodule and back, or between recent repositories, shows the last graph at
  once and revalidates it in the background instead of reloading from scratch.

### Fixed
- Windows: no console window opens next to the app, and git commands no longer flash `cmd`
  windows.
- Windows: repositories, the external editor, terminal and file manager use plain `C:\...`
  paths instead of `\\?\C:\...`; paths already saved in the configuration are cleaned up.
- Windows: VS Code, Cursor and VSCodium installed as `.cmd` launchers open the repository in a
  new window, like on Linux and macOS.
- The file watcher follows linked worktrees and `packed-refs`, and ignores `FETCH_HEAD`, `index`
  and lock files.
- The crash log is written to the system temp directory on every platform.
- Opening a submodule no longer keeps the parent's *solo branch* filter, which could leave the
  graph empty.
