# CtrlGit User Guide

This guide provides an exhaustive walkthrough of all features, interactions, and workflows in **CtrlGit**.

---

## Table of Contents
1. [Workbench Overview](#1-workbench-overview)
2. [Commit Graph & Navigation](#2-commit-graph--navigation)
3. [Branching, Tracking & Fast-Forward](#3-branching-tracking--fast-forward)
4. [Diff Viewer & Line-Level Partial Staging](#4-diff-viewer--line-level-partial-staging)
5. [Stash Operations & Management](#5-stash-operations--management)
6. [Interactive Cherry-Pick, Rebase & Reword](#6-interactive-cherry-pick-rebase--reword) (and Bisect)
7. [Safe Force Push with Lease](#7-safe-force-push-with-lease)
8. [Worktrees & Multi-Directory Development](#8-worktrees--multi-directory-development)
9. [Submodule Intelligence](#9-submodule-intelligence)
10. [Diagnostic Console Drawer](#10-diagnostic-console-drawer)
11. [Preferences & Settings](#11-preferences--settings)
12. [Multi-Repository Tabs](#12-multi-repository-tabs)
13. [AI Assistant & CLI Bridges](#13-ai-assistant--cli-bridges)
14. [Git LFS Management & Auto-Prune](#14-git-lfs-management--auto-prune)
15. [Command Palette & Quick File Open](#15-command-palette--quick-file-open)
16. [Git Reflog Recovery Timeline](#16-git-reflog-recovery-timeline)
17. [Visual Image & Hex Diffs](#17-visual-image--hex-diffs)
18. [Reference Solo, Hide & Eye Toggles](#18-reference-solo-hide--eye-toggles-gitkraken-style)
19. [Cross-Branch Drag and Drop Operations](#19-cross-branch-drag-and-drop-operations)
20. [Cloud & Forge Integrations](#20-cloud--forge-integrations-github-gitlab-bitbucket-azure-devops) (Repository Management: Open, Clone, Init; accounts; SSH)
21. [Keyboard Arrow Navigation in Diffs & Lists](#21-keyboard-arrow-navigation-in-diffs--lists)
22. [Pull Requests & Code Review Workspace](#22-pull-requests--code-review-workspace)

---

## 1. Workbench Overview

CtrlGit's layout is structured for maximum productivity without clutter:

- **Top Bar**:
  - **Menus**: `File` and `Repository` sit on the left, like in most desktop applications.
  - **Repository › branch**: Next to the menus, the repository name (click it for the repository manager) and the current branch, shortened with "…" when long (hover for the full name). The branch is amber while a merge or rebase is in progress; during a rebase it names the branch being rebased. On a narrow window the tabs move right rather than hide the branch.
  - **Tabs**: Switch between `Graph`, `Compare` (diff two commits — with two commits selected in the graph, *Compare these two commits* always goes from the older to the newer, as `git diff old new`: every changed file's diff in one scrolling stream, with the changed files list on the right — click a file to bring it to the top, or step through them with the Previous/Next File arrows; the bar above the stream also switches between the changes and the whole file, hides changes that are only whitespace at the start or end of lines and wraps long lines (`Alt+Z`), as the diff header does; the overview ruler on the right of the stream marks the removed and added rows of the files drawn so far, and a click or a drag on it scrolls there; right-click a file or folder of the list, or a file's header, to copy its path or fold it; while a diff longer than the view scrolls by, its file's header stays pinned at the top of the stream (with its fold chevron and quick actions) until the next file pushes it out; diffs are read as they scroll into view, and leaving the tab frees them), and `Changes` (staged/unstaged staging area). The tabs are centred on the graph area, between the sidebar and the inspector. `Settings` is reached from *File → Settings* or `Ctrl + ,`.
  - **Search**: Commit search from the action bar's **Search** button (Ctrl+F when no diff or file is open), as in GitKraken: as you type, the loaded commits whose message, author or SHA match are highlighted, the others dimmed, and the first one is selected; `Enter`/`↓` goes to the next, `Shift+Enter`/`↑` to the previous ("2 of 5"). The funnel button instead shows only the matching commits, searched by git over the whole history. The query is plain text (`git log --fixed-strings`): `[WIP]` finds the commits that contain `[WIP]`.
  - **Solo View**: *Solo this Branch in Graph* (in any branch's right-click menu) shows only the commits reachable from that branch and from its upstream (`origin/…`), labelled with just those two; on a remote branch, with the local branches tracking it. Stashes made on one of those commits are shown too. Deleting the soloed branch shows every branch again. While it is on, a coloured banner above the graph has a **Show All Branches** button to leave it; the branch's menu offers the same.
  - **Git Action Bar** (anchored directly below the main toolbar and kept visible at all window widths):
    - **Undo** (`Ctrl+Z`): Takes back the last commit or amend (its changes come back staged; what else was staged stays staged), the last reset (a hard reset's files come back) or the last branch checkout. A stash, **Unstage All** or **Discard All** changes only files and does not count: Undo passes over it and takes back what came before (discarded changes do not come back). Anything else that moved the branch — a merge, pull, rebase, cherry-pick, revert or reword — is not undone: the status bar says so, and *Reset current branch to this...* on a commit of the graph moves the branch instead. Undo does nothing while a merge, rebase, cherry-pick, revert or bisect is in progress, since it would throw the operation away. When the undone commit is already on a remote, the status bar says that pushing again needs a force push. In a text field (the commit message, the conflict editor, a search box) `Ctrl+Z` undoes the typing and never runs Undo.
    - **Redo** (`Ctrl+Shift+Z` / `Ctrl+Y`): Restores what the last Undo reverted. It is enabled only right after an Undo and until another Git operation runs; in a text field the keys redo the typing.
    - **Running and Cancel**: while a Git command runs in the repository shown (a fetch, pull or push, a job queued from a dialog, the background fetch), the bar ends with a spinner, its name and **Cancel**, which stops it — with the ssh or Git LFS it started — and the commands waiting to run after it. Git is asked to stop first, so it removes its lock files. What Git leaves running on purpose for the commands after, such as its file-system monitor (`core.fsmonitor`), goes on. Commands that change a repository run one at a time in it, in the order you started them: clicking *Stage* during a pull stages once the pull is done. Other repositories go on meanwhile.
    - **Fetch**: Fetches updates from remotes (`git fetch --all`, with `--prune` while *Auto-Prune* is on). The arrow next to it picks what the button runs — *Fetch All*, *Pull (as set in Settings)*, *Pull (fast-forward only)* or *Pull (rebase)* — and the button is relabelled *Pull* for the pull variants. The choice is saved (`ctrlgit.toolbar.fetchAction`). CtrlGit also fetches every remote in the background every 5 minutes (configurable in *Settings → General → Remote Updates*), so remote branches and ahead/behind counts stay current. Remotes that need a password or passphrase are skipped instead of prompting; the first failure is shown in the status bar.
    - **Passwords, passphrases and unknown hosts**: when a fetch, pull, push, clone or submodule update you started needs something from you, a dialog asks for it over the window, as a terminal would: the user name and password (or token) of an HTTPS remote that no credential helper answers, the passphrase of an SSH key not loaded in `ssh-agent` (remembered as *Settings → SSH → Key passphrases* says, or as you choose in the dialog), or whether to trust an SSH host met for the first time — check its fingerprint against the one your Git host publishes before **Trust and Connect**, which adds it to `known_hosts`. `Enter` sends, `Esc` cancels (git then stops, as with an unanswered prompt). A user name and password (or token) the remote accepted is not asked again: the other submodules of an update, a fetch, another repository of the same host and account, the next time you open CtrlGit. CtrlGit saves it in the system's keychain — the Secret Service (GNOME Keyring, KWallet) on Linux, the Keychain on macOS, the Credential Manager on Windows — under the name *CtrlGit*; with *Settings → Git & Identity → Save credentials in the system keychain* off (`ctrlgit.git.saveCredentials`), only in memory while CtrlGit is open, as also happens when the keychain can't be reached. If the remote refuses it later (an expired token), it is forgotten and the next command asks. **Forget Saved Credentials** in the same place forgets them all. The server of an account with a token in *Settings → Integrations* (or connected from the Repository Management window) — the same host and port, over the account's protocol — is not asked either: git gets the account's token, with a user name the service takes with it (`x-access-token` on GitHub, `oauth2` on GitLab, `x-bitbucket-api-token-auth` on Bitbucket, the one in the remote's URL on Bitbucket Data Center, any on Azure DevOps) — GitLab.com, Bitbucket and Azure DevOps refuse your account's password from git, and GitHub always does. A token the server refuses is not given again until you change it in Settings: the next command asks. Your own credential helpers (`gh`, `libsecret`, Git Credential Manager) answer first. Load SSH keys in `ssh-agent`. Nothing typed is logged. Git and ssh ask by running CtrlGit itself (`GIT_ASKPASS`, `SSH_ASKPASS`), which reaches the open window through a socket only your user can open.
    - **Push**: Pushes changes to the upstream remote. Right-click it for **Push To…** (also in the *Repository* menu): pick a remote and type the branch to push to, which may have another name than yours (`git push <remote> <branch>:<target>`), and whether it becomes the upstream. When git refuses a plain push because the upstream's name is not the branch's — a `feature` branch created from `origin/main` tracks `origin/main`, and with `push.default=simple`, git's default, git does not guess — **Where to Push?** opens instead of an error: push to the upstream (`git push origin HEAD:main`) or to a branch of the same name, which then becomes the upstream. Other `push.default` values are left to git.
    - **Pull From…** (*Repository* menu): pulls a branch of any remote, with your pull mode, without changing the upstream (`git pull <remote> <branch>`); the arrow next to the branch name lists the branches known for that remote.
    - **Branch**: Quick branch creation from HEAD.
    - **Stash**: Saves working tree to stash. Right-click offers custom message prompt.
    - **Pop**: Pops latest stash (`stash@{0}`). Right-click opens pop menu for all stashes. Stash and Pop are dimmed when there is nothing to stash or pop.
    - **Terminal** (a system terminal in the repository root), **Editor** (opens the repository in your configured editor), **Folder** (the system file manager) and **Search** (Ctrl+F; the search field opens in the bar) follow the Git actions, in the same style.
  - **Panel toggles**: the two buttons at the top right show or hide the sidebar (Ctrl+Shift+B) and the inspector (Ctrl+B).
  - **Console Toggle (`>_`)** in the status bar opens the bottom diagnostic command log drawer. Its *Errors & Warnings* tab lists the commands that failed or printed a `warning:`.
  - **Status messages** appear in the middle of the status bar. A failure is shown in red and stays 15 seconds (longer while the pointer is on it); hover it to read the whole message, click it to open the Git Console with the command's output.
- **Left Sidebar**:
  - Dual tabs: **Refs** (Git branches, remotes, tags, worktrees, stashes, submodules) and **File Explorer** (repo file tree).
  - Click a section title to expand or collapse it; the state is remembered across repositories, submodules and restarts.
  - Branches are shown as a tree, as in GitKraken: every `/` in a name is a folder, so `fix/ui/a` is branch `a` in folder `ui` in folder `fix`, and all the branches starting with `fix/` share the `fix` folder (under `LOCAL`, and under each remote in `REMOTE`). A click on a folder closes or opens it; it shows how many branches it holds, and its eye hides or shows all of them in the graph. While the refs filter has text, every folder with a match is open.
- **Center Canvas**: Hardware-accelerated commit graph with interactive column dividers.
- **Right Inspector**: Commit metadata, changed files tree/list, and integrated diff viewer. A long commit message scrolls inside its own area: drag the grip under it to show more or less (the height is remembered, `ctrlgit.inspector.commitMessageHeight`), double-click the grip to reset it. Short messages take only the room they need.

---

## 2. Commit Graph & Navigation

### Commit Selection
- **Single Left-Click on Row**: Selects the commit and displays its files and summary in the right inspector. The graph canvas remains visible at all times.
- **`Ctrl + Click`**: Adds or toggles disjoint commits to the active multi-selection, on any branch. With two commits selected the inspector compares them with each other, from the older to the newer (`git diff older newer`), as GitKraken does; with more it shows the changes they bring together.
- **`Shift + Click`**: Selects the range from the last clicked commit to the target one, as GitKraken does: only the commits in the history of the newer of the two, so the commits of other branches drawn in between are left out. When the older one is not in that history, only the two are selected and compared.
- **Mouse Back Button (Button 4)**: Navigates back to the previous commit selection or view.

### Author Avatars
Each commit is drawn as its author's round avatar in a ring of its lane's colour, as GitKraken does; merge commits stay small hollow dots. The avatar is the picture the author set on [Gravatar](https://gravatar.com) for their commit email — the one GitKraken shows too — or, for GitHub's private addresses (`12345+login@users.noreply.github.com`), their GitHub account's picture. Without one, it shows their initials on a colour that stays the same for them everywhere. The same avatar is in the commit details.

Pictures are asked only for the authors on screen, one `curl` for all of them, through the proxy git uses (`http.proxy`) or `HTTPS_PROXY`, and kept for a week in the user's cache folder (`~/.cache/ctrlgit/avatars` on Linux, `~/Library/Caches/ctrlgit/avatars` on macOS, `%LOCALAPPDATA%\ctrlgit\avatars` on Windows); an address with no picture is asked again after half a day. Offline, the initials (or the last picture downloaded) stay. Gravatar receives the SHA-256 of the email, not the address: *Settings → Graph View → Download profile pictures* off (`ctrlgit.avatars.download`) keeps every address on the computer and shows initials only. *Avatars in the graph* off (`ctrlgit.graph.avatars`) brings back the plain dots and narrower lanes.

### Loading More History
The graph opens with the newest commits (*Settings → Graph View → Initial Commits to Load*, 1 000 by default, from 50 up to 50 000). Scrolling near its end, or clicking *Load more commits...*, loads the next 500 in the background, continuing from the last row shown; selecting a commit that is not loaded yet loads the commits up to it. A commit search with the funnel on, or a history that changed meanwhile, is read again whole with the larger limit.

### Branch / Tag Column
A commit's branches and tags are in the **Branch / Tag** column, left of the graph, as in GitKraken, and a line in the colour of the commit's lane joins them to its node; the commit message column keeps only the message (and the signature lock).

- **One label at a time**: a commit with several labels shows one, in this order: the checked-out branch or detached HEAD (`HEAD`, with a check mark), the other local branches, remote branches, tags, tags only on a remote, other worktrees, stashes. A local branch whose upstream points at the same commit shows a cloud instead of a second label. A `+N` counter after it says how many more there are.
- **Detached HEAD**: when checking out a specific commit directly or opening a submodule (which git leaves in detached HEAD), a `HEAD` label with a check mark is displayed on that commit like a checked-out branch badge, clearly indicating your current position in the graph history. Right-clicking the label offers *Create Branch Here...* and *Create Tag Here...*.
- **Hover for all of them**: the pointer on a commit's labels opens the whole list over the column, every name whole. Each label in it works as on its own: click selects the commit, double-click checks out, right-click opens its menu, drag onto another branch to merge, rebase or push. The list stays open while the pointer is on it or one of its menus is open.
- **Narrow and collapsed**: narrowing the column shortens the first name with "…" while the counter keeps its room, then shows only the label's icon; collapsed to its narrowest (double-click the column's edge, again to open it back), each commit shows how many labels it has. Hovering still opens the whole list.
- **Hidden**: right-click the column headers and untick *Branch / Tag* (or *Settings → Graph View → Show Branch / Tag Column*, `ctrlgit.graph.showRefs`) to put the labels back before the commit message, with the same counter and list. Its width is `ctrlgit.graph.refsWidth`.

### Interactive Column Splitters
Hover between the column headers (**Branch / Tag**, **Commit Graph**, **Author**, **Date**, **SHA**) in the graph to see the resize cursor. Click and drag left/right to resize columns. Widths are automatically remembered in configuration.

---

## 3. Branching, Tracking & Fast-Forward

### Branch Badge Checkout
In the commit graph, branch badges appear directly alongside their commits:
- **Double-Click on Any Branch Badge**: Checks out that branch without opening diffs or navigating away from the graph; a single click selects the commit.
- **Tooltips**: Hovering over any branch badge displays the exact command that will be executed.

### Checking Out or Creating a Branch with Uncommitted Changes
Git switches branches with uncommitted changes as long as they do not touch files that differ between the two commits; otherwise it refuses (*Your local changes … would be overwritten by checkout*). CtrlGit then does what GitKraken does: it stashes the changes (untracked files too), checks out — or creates and checks out, with *Create Branch Here...* on any commit — and applies them back on the branch, the staged ones staged. The status bar says so. If they conflict with the new branch, the files are left with conflict markers to resolve, and the changes stay in the stash *CtrlGit autostash before checking out '…'* as well, as `git stash pop` leaves them. *Settings → General → Checkout → Checkout with autostash* (`ctrlgit.checkout.autostash`, on by default) turns this off, and the checkout is refused as with git.

### Auto-Tracking Remote Branches (`origin/XXX`)
When clicking a remote branch chip (such as `origin/feature-auth`):
1. **If local branch `feature-auth` does not exist**:
   CtrlGit automatically creates the local branch tracking `origin/feature-auth` and checks it out:
   ```bash
   git checkout -b feature-auth --track origin/feature-auth
   ```
2. **If local branch `feature-auth` already exists**:
   CtrlGit checks out `feature-auth`, as `git checkout feature-auth` would. When it tracks `origin/feature-auth` and has no commits of its own, it is also fast-forwarded:
   ```bash
   git merge --ff-only origin/feature-auth
   ```
   When it tracks `origin/feature-auth` but has **diverged** from it — typically because someone rebased or force-pushed the remote branch — a **Branch Has Diverged** dialog asks, as GitKraken does:
   - **Reset Local to Here** checks out `feature-auth` and moves it to `origin/feature-auth`, dropping the commits only the local branch has. It is a `git reset --keep`, not `--hard`: uncommitted changes are kept (with *Checkout with autostash* on, through a stash when they touch files the reset changes), and **Undo** brings the dropped commits back.
   - **Checkout Local** checks out `feature-auth` as it is (pull to integrate the remote's commits).

   The same reset is in the right-click menu of the remote branch (its graph label, its sidebar row, or the commit it is on) as **Reset Local '\<branch\>' to Here...** whenever the local branch tracking it points elsewhere. A local branch that tracks another remote branch is left where it is and the status bar says why (clicking `upstream/main` never moves a `main` that tracks `origin/main`). A name is treated as a remote branch only when `refs/remotes/<name>` exists.

### Remote Branch Actions
Right-click a remote branch — its label in the graph or its row in the sidebar — for: checkout (creating the tracking branch when missing), *Reset Local to Here*, fast-forward / merge into / rebase the current branch onto it (only those that would do something), compare it with the current branch, create a branch, tag or worktree there, solo or hide it in the graph, copy its name, and delete it on the remote.

### Local Branch Push/Pull Status
The **LOCAL** sidebar section marks branches without an upstream as `LOCAL`. The first push sets up tracking automatically, preferring the configured push remote and then `origin`:
```bash
git push --set-upstream origin <branch>
```
For branches that already track a remote, the row shows `↑N` commits to push and `↓N` commits to pull; hover the badge to see the upstream and both counts. A `SYNC` badge means the local and remote branches are aligned.

### Local Branch Actions
Right-click a local branch — its row in the sidebar or its label in the graph — for the actions that apply to it right now: checkout (or pull/push for the current branch), merge into / fast-forward / rebase the current branch, create a branch or tag there, solo, **rename**, copy the name and delete. Actions that would do nothing are hidden: fast-forward only appears when it is possible, and merge/rebase disappear when the current branch already contains the branch. The right-click menu of a commit also lists *Rename branch* for every local branch on it.

In the graph, **double-click** a branch, remote branch or tag label to check it out; a single click selects the commit. In the sidebar, double-clicking a tag (or **Checkout Tag (detached)** in its menu) checks it out too, leaving HEAD detached at it.

**Drag and drop**: drag a branch (a graph label or a sidebar row, local or remote) onto a local branch (again a graph label or a sidebar row). A menu opens where you release it with the actions that make sense for the two branches: *Fast-forward target to source* (moves the target without checking it out, only when possible), *Merge source into target*, *Rebase target onto source* and *Rebase source onto target*. Merge and rebase check out the branch they change first. `Esc` or a click elsewhere closes the menu without doing anything.

### Fast-Forward via Context Menu
Right-click any commit row in the graph:
- If your current branch can be fast-forwarded to this commit, a dedicated action appears:
  **"Fast-forward '\<current\>' to this commit"**
- If remote branches reside on this commit, quick fast-forward actions align your local branch with them.

### Tags and Remote Tags
Local tags are yellow badges in the graph and rows under **TAGS** in the sidebar. Every fetch (manual or background) also reads the tag list of each remote, so a tag that exists on a remote but not locally (for example one you deleted only locally) stays visible:
- In the graph it is a **dashed, dimmed badge with a cloud icon** on the commit it points to.
- In the sidebar it is listed under **TAGS** with a cloud icon and the remote names.
- Click the badge, double-click the sidebar row, or choose **Restore Tag** to fetch it back as a local tag. The context menu can also copy its name or delete it from the remote.

**Push tag** and **Delete tag from remote...** use the remote `git push` uses for the checked-out branch: `branch.<name>.pushRemote`, `remote.pushDefault`, `branch.<name>.remote`, then `origin`, or the only remote. A fork whose branch pushes to `upstream`, or a repository without `origin`, gets its tags there; with several remotes and none of these set, the status bar asks you to set `remote.pushDefault` instead of guessing. The confirmation names the remote.

---

## 4. Diff Viewer & Line-Level Partial Staging

### Split & Unified Diff Modes
Toggle between **Side-by-Side (Split)** and **Unified** modes using the buttons in the diff header; the choice is the *Default Diff Presentation* setting and is kept after a restart. The diff viewer renders 5 lines of surrounding context (`-U5`), or the whole file when *Collapse unchanged regions* is off; the header's expand button (*Show Full File* / *Show Changes Only*) switches between the two and remembers it. A diff opens scrolled to its first change; the header's arrows (*Previous Change*, *Next Change*, `F7` and `Shift+F7`) step from one block of changed lines to the next, wrapping around at the ends. The chevrons beside the file's name (*Previous File*, *Next File*, `Alt+Up` and `Alt+Down`) go to the other files: in every view chevrons go from file to file and arrows move inside what is shown (changes, matches, conflicts). The diff, the file view and Compare keep what they share in the same order, and a control that doesn't apply to what is on screen is dimmed rather than hidden, so nothing moves under the mouse. The diff stays where it is when you drop the selection or stage, unstage or discard some of its lines, and keeps the line you are reading at the top when its layout changes: resizing the window with word wrap on, turning word wrap on or off, switching mode. Showing the whole file or the changes only, or the whitespace changes, brings the change you were looking at (the one stepped to, else the one nearest the middle of the view) to the middle of the view, as Compare does. The file view keeps its line the same way.

While a diff, a file or its history fills the centre the left sidebar steps aside, as in GitKraken, and comes back with the graph (`Esc`, *Graph*, the mouse's back button). `Ctrl+Shift+B` shows or hides it for the file on screen; *Settings → Appearance → Hide Left Sidebar in File Views* (`ctrlgit.diff.hideSidebar`) turns this off.

**Side by side, a selection shows on both sides.** Selecting lines on one side (by mouse, a click on the line numbers, `Shift` + arrows, or a `Ctrl`+click) marks the rows beside them on the other side too, and the caret's row is framed on both: what *Stage/Discard Selected Lines* take is visible on each side.

**Horizontal slide bar**: lines wider than the view scroll sideways from a slide bar fixed at the bottom of the view, so the end of a long line can be read anywhere in a long file: in the diff view, the file view and the Compare tab, where one bar moves every file of the stream (both sides in Side-by-Side).

**Synchronized Horizontal Scrolling**: In Side-by-Side (Split) mode and in the 3-Way Conflict Merge Editor, lateral (horizontal) scrolling is automatically synchronized between the base and head (or Current and Incoming) panes. Scrolling sideways via mouse wheel (or Shift+wheel), touchpad, keyboard caret movement, or dragging either column's horizontal slide bar immediately and synchronously moves both panes, keeping character indentation and corresponding code lines perfectly aligned across both sides.

**Side by side, lines line up as in VS Code.** Inside a block of replaced lines, a line goes beside its counterpart on the other side, found by comparing the block character by character: a line inserted in the middle of a modified block takes a row of its own, with an empty row on the other side, instead of pushing every following line out of line. Rows are painted edge to edge, and the changed text takes the whole height of its row, so consecutive changes read as one block of colour without lighter lines between them.

### The File and Its History
Next to *Toggle Git Blame* in the diff header:
- **File** (the pencil, *Edit File*; for a commit's file *Show the File as Committed*): the whole file instead of its changes. For a change in the working tree it is the file on disk, and you can edit it as in a code editor: line numbers, syntax colours, `Ctrl+S` to save (the file keeps its line endings, `\r\n` or `\n`), `Ctrl+Z` / `Ctrl+Y` for the typing. Enter keeps the line's indentation (one level more after `{`, `[`, `(` or `:`, and a closing bracket goes to its own line), Tab indents with what the file uses (tabs or spaces), with a selection Tab and Shift+Tab indent and outdent its lines, an opening bracket closes itself and typing the closer steps over it. While you type a word, the words of the file that start the same way are offered (`↑`/`↓`, `Enter` or `Tab` to insert, `Esc` to close): completion as VS Code does it without a language extension; CtrlGit does not run language servers, so there is no completion from types, go-to-definition or error checking. The header says *Editing ●* while there are edits to save, with a **Save** button next to it; they stay while you look at other files, and leaving the repository or quitting asks first. After saving, the diff shows the new changes. `Esc` leaves the text, a second `Esc` closes the diff. For a commit's file, **File** shows it as that commit has it, read-only. Files over 1 MB, binary or not in UTF-8 are not edited here.
- **File History**: the commits that changed the file, newest first, following it across renames (`git log --follow`), with author, date and short hash; the selected one's diff of the file is on the right. `↑`/`↓` move through them, a double click shows the commit in the graph. Opened from a commit's diff it is the history of the branch that holds the commit, also when that branch isn't checked out, with that commit selected, and it stays with the diff as you step to another file or commit. The list names that branch; when several hold the commit, a menu there reads it from another one. Long histories fill in while you use them: the spinner beside the count shows git is still walking. The file view (from **Files**) has the same button. For an image, each commit shows its image diff.

### Changed Words, Overview Ruler, Word Wrap and Encoding
- **Syntax colours**: diffs (in the diff view and in Compare) and files are coloured by language, with VS Code's Dark+ colours on a dark theme and Light+ on a light one. About 200 languages are recognised, by the file's name (`Makefile`, `Dockerfile`), its extension or a `#!` line: the grammars of Sublime Text and of `bat`. A diff's removed and added lines are coloured as their own side of the file, starting again at each hunk (what is above a hunk is not in the diff, so a comment opened there is not seen). Colouring runs in the background, on several cores for a long file: its first lines take their colours at once, the rest shows plain for a moment. Lines longer than 4,000 characters (minified files) stay plain.
- **Changed words**: inside replaced lines, what actually changed gets a darker tint within the red and green rows, in both modes, as in VS Code: each block of removed lines is compared character by character with the added lines after it, and the changes are widened to whole words. A change that runs on into the next line fills the rest of the row, so lines with little in common come out almost entirely dark; lines added or removed with nothing replacing them are dark as a whole.
- **Overview ruler**: the strip at the right of the diff (and of a file opened from **Files**) replaces the scrollbar, in three lanes as in VS Code's diff editor. On the right, one lane of removed lines (red) and one of added lines (green) over the whole file, with the part in view as a light box across both: click anywhere to jump there, drag the box to scroll. On the left, the caret's line as a short green line, the other occurrences of the selected text as short grey lines and the Ctrl+F matches as orange ones.
- **Selecting text**: click to place the caret, drag (or `Shift` + arrows, `Home`, `End`) to select, double-click a word, triple-click or click a line number for the whole line; `Ctrl+C` copies, `Ctrl+A` selects everything. The other occurrences of the selected text are highlighted (whole words for a selected word). In a diff of local changes the right-click menu stages, unstages or discards the lines the selection touches (marked in the gutter), and the header's buttons do the same; *Copy* and *Select All* are there in every diff. `Esc` drops the selection (a second `Esc` closes the diff).
- **Find (Ctrl+F)**: a find bar at the top right of the diff or file, filled with the selected text: *Match Case*, *Match Whole Word*, *Use Regular Expression*, "3 of 12", previous/next (`Shift+Enter`/`Enter`), *Find in Selection*, close (`Esc`). The caret moves to each match; all of them are highlighted and marked in the ruler.
- **Whitespace**: the ¶ button (*Show Leading/Trailing Whitespace Differences*, on by default) hides, when turned off, the changes that are only whitespace at the start or end of lines, as VS Code does; selected lines are still staged, unstaged or discarded, from the diff with those changes. A file whose only changes are such whitespace says so, with a **Show Whitespace Changes** button, instead of "no differences". When git cannot give a file's diff (a revision it cannot read, a path it refuses), the diff panel says *Git could not show the changes of this file* with git's message, never "no differences".
- **Word wrap**: the wrap button in the diff and file headers and in Compare's bar (or `Alt + Z`) wraps long lines instead of scrolling sideways; it is the *Word wrap* setting and is kept after a restart.
- **Encoding**: the button next to it shows the encoding the text was read in (`UTF-8` unless you pick another; amber when some bytes aren't valid UTF-8). Click it to read the diff or file again in another common encoding, or **Guess encoding** to detect it from the bytes. The choice is remembered per file until the app closes. Staging single lines needs the diff in UTF-8.

### Selecting Lines to Stage
1. Open any uncommitted file from the **WIP** row or stage inspector.
2. Select the lines as text: drag across them, extend with `Shift` + arrows, or click (and drag over) the line numbers.
3. `Ctrl + Click` adds or removes single lines, which needn't be next to each other.
4. In the **Side-by-Side** view a row is taken as a whole: selecting a removed line on the left also takes the added line beside it on the right, and the other way round, so a modified line is staged as a modification (as in VS Code). Rows with a line on one side only take that line, whichever side you select on: a selection on the left that crosses (or a drag that ends on) the empty rows beside lines added on the right takes those added lines too, and the other way round. In the **Unified** view each line is taken on its own.
5. The lines the actions take are marked in the gutter, on both sides of a row.

### Partial Staging and Discarding
With lines selected:
- **Diff header buttons**: **Stage Selected (N)** and **Discard Selected (N)**, or **Unstage Selected (N)** in a staged diff, where N counts the added and removed lines selected.
- **Right-Click Context Menu**: Right-click anywhere in the selection to trigger the same actions.
- **How it works under the hood**:
  CtrlGit constructs an in-memory unified patch preserving the exact line offset headers and executes:
  - `git apply --cached` (for staging selected lines without affecting unselected lines)
  - `git apply --reverse` (for discarding selected lines in the working copy safely)

  A removed line and the added line beside it stay together in the patch, so what is staged, unstaged or discarded lands where its row is: staging the first of two modified lines gives the new first line followed by the old second one, never the other way round. An unselected removed line stays in the index; an unselected added line stays in the file. Lines keep their exact bytes, line endings (`\r\n`) and trailing whitespace included.

### Discarding Whole Files
In the **Unstaged** list, the ✕ on a row, *Discard Changes...* in its right-click menu and **Discard (N)** for a selection throw away the changes that are not staged: a tracked file goes back to its staged version (`git restore --worktree`), and an untracked file is deleted. What is staged stays staged, as in VS Code, GitKraken or Fork: staging part of a file, editing it again and discarding keeps the staged part. **Discard all** in the header still takes everything back to the last commit, staged changes included. Each asks for confirmation (*Settings → Confirmations*).

**Committing.** Type a summary (and optionally a description) under the staged list and press **Commit** or `Ctrl+Enter` (from the message, or with no other text field or dialog taking the keys). The box empties when you commit; if git refuses the commit — a `commit-msg` or `pre-commit` hook, a missing identity, a signing failure — your message comes back, after anything typed meanwhile. Ticking **Amend** fills an empty box with the last commit's message, so amending to add a file keeps the message unless you change it; unticking it takes the message back out if you did not edit it. When the last commit is already on a remote branch, a warning says that amending it will need a force push. After a successful amend the box is unticked.

---

## 5. Stash Operations & Management

### Graph Stash Rows & Context Menu
Every stash is rendered in the graph as a distinct dashed purple branch off its base commit, with no label of its own; with many of them the graph's column grows to show them, up to half of the view, unless you dragged it to a width of your own. Its row, like its line in the sidebar and its title in the inspector, starts with the message typed for the stash, followed in a darker grey by what Git added (`On main`):
- **Left-Click on a Stash Row**: Shows the stash in the inspector. Files that were untracked when the stash was saved (`git stash -u`) are listed separately under *Untracked Files*; applying the stash restores them as untracked files.
- **Right-Click on a File of the Stash** (in its changed or untracked files): **Apply This File from Stash** brings only that file's stashed changes back into the working tree and leaves the stash as it is, so you can take its files one at a time. Like `git stash apply`, the change goes in unstaged, a file the stash added is added to the index again, and an untracked file comes back untracked (Git refuses if a file of that name is already there). When the file has changed since the stash was saved, Git merges it in three ways: a clean merge is staged, a clash leaves the file under **Conflicts** in the Working Changes panel. If the file has uncommitted changes the stashed ones don't fit with, nothing is changed and the status bar says why.
- **The Stash in the Inspector**: its header names it (`stash@{N}`, the message on hover) with **Apply**, **Pop**, *Branch from stash* and *Drop*, and says which commit it was *Saved on*; its row in the sidebar stays highlighted, and the bar of one of its files' diffs shows the stash too.
- **Several Stashes at Once**: `Ctrl + Click` stashes in the sidebar to pick them one by one, `Shift + Click` to pick a run, then right-click one of them for **Drop N stashes**, or press `Delete`; one confirmation drops them all. Local branches (*Delete N branches*, the checked-out one kept), remote branches (*Delete on the remote*) and tags (*Push* / *Delete N tags*) are picked the same way. `Esc` drops the picks.
- **Right-Click on a Stash Row**:
  - **Hide Stash in Graph**: Hides this stash from the graph; the sidebar shows it again.
  - **Apply Stash**: Applies the stash changes to your current working tree while retaining the stash entry (`git stash apply stash@{N}`).
  - **Pop Stash**: Applies the stash changes and immediately deletes it from the stash list (`git stash pop stash@{N}`).
  - **Branch from Stash...**: Opens a modal to enter a new branch name and checks out a new branch starting from the stash commit (`git stash branch <name> stash@{N}`).
  - **Drop Stash**: Permanently removes this stash (`git stash drop stash@{N}`).
  - **View Stash Diff in Stage**: Shows all file modifications recorded in the stash.

### Working Directory Stashing
- **WIP Row Context Menu**:
  - **Quick Stash**: Stashes all uncommitted changes including untracked files (`git stash push --include-untracked`).
  - **Stash Staged Only**: Stashes only files in the index (`git stash push --staged`).
  - **Stash with Options...**: Opens a prompt modal where you can enter a descriptive stash message and toggle flags.
- **Pop Latest Stash**: Accessible via the top toolbar button or context menu on any graph row.
- **Unresolved conflicts**: Git cannot stash unmerged index entries. CtrlGit reports this directly and provides a conflict-resolution button instead of relying on Git's generic “needs merge” error.

### Merge and Stash Conflict Resolution
While a merge, rebase, cherry-pick or revert is in progress, the right panel becomes a **Merge Conflicts** panel: it says what is happening (*Merging feature into main*, *Rebasing feature onto main*), lists the **Conflicted Files** (right-click one to *Mark resolved*, or use **Mark all resolved** after fixing them in another tool; a file that still has a line starting with `<<<<<<<` or `>>>>>>>` followed by a space or the end of the line — the markers `git diff --check` finds, of the size the `conflict-marker-size` attribute sets — is not staged, and a dialog lists it with **Mark resolved anyway** for a file whose content really has such lines; a heading underlined with `=======` or an indented example of markers is not a conflict) and the **Resolved Files**, and has the buttons that finish the operation — **Commit and Merge** (with the same Summary / Description boxes as a normal commit, prefilled from Git's message), **Continue Rebase**, **Continue Cherry-pick** or **Continue Revert** — and **Abort**, which asks for confirmation. Finishing never opens an external editor. A bar under the action bar says so too — *Rebase in progress · Rebasing feature onto main · 2 conflicted files* — with **Resolve Conflicts (N)**, which brings the conflicts panel into view and opens the next conflicted file, or, once nothing is left in conflict, **Continue Rebase…** (**Commit and Merge…**, ...), which shows the panel to review the message and finish; and **Abort**, which asks for confirmation. A stash-apply conflict has no operation to finish, so its conflicted files stay in the Working Changes panel under **Conflicts**. While it is stopped, the commits it has already replayed are in the graph (they sit on a detached HEAD until it ends), so each **Continue** shows the commit it just made.

**Skipping a commit.** A rebase, cherry-pick or revert stopped at a commit also offers **Skip commit abc1234** above the buttons: it drops that commit — its changes and how you resolved them — and goes on with the next one, after a confirmation. It is the way on when keeping your side of every conflict leaves nothing to commit: a cherry-pick or revert can't continue with an empty commit (a rebase drops it by itself).

The merge tool opens on the first conflicted file as soon as git stops, from any view, without waiting for the repository to be read again; the right panel fills in around it.

**Interrupted operations.** An operation stopped at a conflict stays in progress in the repository: quit CtrlGit, open another repository or a submodule, and the conflicts panel is back when you return. What lives only in the window is asked about before it is lost: closing the window while a Git command runs (*Quit when finished* waits for it; *Quit now* stops it midway, leaving a rebase in progress to continue or abort later), and quitting or switching with picks in the merge tool or an interactive rebase plan not started yet. A commit message edited in the conflicts panel is kept while you visit another repository. A Git command stopped midway can leave a lock file (`.git/index.lock`) that makes every later change fail with *File exists*: when that happens, the file is older than 30 seconds and no Git command of CtrlGit's is running in the repository, CtrlGit offers to remove it. Remove it only if no other Git program (a terminal, an editor) is still working there: Git keeps the lock for as long as a checkout or a commit with its hooks lasts. A submodule or worktree with an operation in progress shows a ⚠ badge in the sidebar, and CtrlGit refuses to commit a staged submodule that is in the middle of one.

**Git's messages.** CtrlGit runs git with its messages in English (`LC_MESSAGES=C`), as VS Code does, whatever your language: the errors it recognises — a branch not fully merged, a stale `index.lock`, a rejected push, an empty cherry-pick — are recognised in every locale, and the messages shown match the English of the app. The rest of your locale (the character set of file names, what hooks print) is left as it is.

**Git hooks.** The repository's hooks run as they do with git, rebase, cherry-pick and revert included (git runs `prepare-commit-msg` on each replayed commit, and `commit-msg` when a cherry-pick or revert is continued after a conflict). Some hooks cannot work on a replayed commit: one that reads the branch name fails on a rebase's detached HEAD (*ref HEAD is not a symbolic ref*), one that checks the branch's issue id rejects a commit picked from another branch. When a hook stops a replay, the conflicts panel offers **Continue without hooks**, which goes on this once without them; the status bar points to it when a Continue fails with no conflict left. To skip them every time, turn on *Settings → Git & Identity → Skip hooks when replaying commits* (`ctrlgit.git.skipHooksWhenReplaying`, off by default). Skipping points `core.hooksPath` at `/dev/null` on Linux and macOS and at a new empty folder of the running app on Windows, for those commands only — never at a shared folder another user could put hooks in. Normal commits, amends and merge commits always run every hook.

Selecting a conflicted file (cyan `C` badge) opens the 3-way merge tool in the centre. The header shows the file and its number of conflicts, **Open in <tool>** (your external merge tool, see below) and **Save and mark resolved**. Below, **A** (what is checked out) and **B** (what is coming in) are side by side, each titled *Commit abc1234 on branch* (*from branch* for the commit a rebase is replaying) beside a **tick** that takes that whole side for every conflict of the file. Tick A and then B to keep both, A's lines first; tick B and then A for the opposite: the output follows the order of the ticks, and the titles show which side is *1st* and *2nd*. Tick a side again to take it out. Conflict blocks are tinted with a coloured bar on the left, and lines both sides have alike sit dimmed on the same row, so what differs stands out. Each block starts with a row of its own, *Conflict 1: 5 lines, 3 alike*, with the same tick for that conflict alone: it concatenates in the order ticked too, so each conflict can take A, B or both in either order, also after a tick in the titles, and the row says which side is *1st* and *2nd in the output*. A tick in a title touches every conflict, so use it first and refine block by block; a dash in a tick means only part of that side is taken. Click any line of a block, or its checkbox, to add it to the output (click again to remove it), in any order and from both sides. An empty side can be ticked too, which removes the block.

A conflict always holds each side whole, as `git merge-file --diff3` shows it. By default git moves the lines both sides open or close alike out of a conflict: of two functions added at the same place it would leave one closing `}` outside, so that keeping both lost it. CtrlGit works the conflict out again from the file's three versions when you open it, and keeps what git wrote only if the file was edited since then or the result would not be the same merge.

The ruler beside B shows the whole file: conflicts in red until they are resolved and in green after, the matches of a search in orange, and the part in view as a light box. Click it, or drag the box, to take A, B and the Output there. Drag the divider between A and B and the **Output** to give one more height than the other (`ctrlgit.conflicts.panesShare`, remembered after a restart), or double-click it to put it back in the middle. The **Output** below is an editable text editor: every line keeps the colour and letter of where it came from (A, B, or ✎ when typed by hand), and an unresolved conflict shows both sides between `<<<<<<< A` / `=======` / `>>>>>>> B` markers, tinted red with `!` in the gutter, so it can never be saved by accident. **A**, **B** and the **Output** scroll as one, from whichever of the three you scroll: the lines they share stay together, a conflict passes in all of them at once even when it is longer in one than in the others, and the three reach both ends of the file together. Sideways too: the same column of the text stays at the left edge of all three, as far as each has text to show. Its toolbar shows *conflict N of M* with ▲/▼ to move between conflicts, or `F7` and `Shift+F7`, which work from the Output and the find bar too and leave the text alone, wrapping around from the last to the first (both the A/B panes and the output scroll to centre the conflict), and, for the current conflict, **Clear Selections** and, when the sides have lines alike, **Combine** (the changes of both, those lines once). With several conflicted files, the merge tool's title has chevrons and *file 1 of 3* to go from one to the next (`Alt+Up`, `Alt+Down`), dimmed while your picks are not saved. **Find** (`Ctrl+F`, or the magnifier in the toolbar) searches A, B or the Output, whichever is under the pointer, or the Output when it is none of them: a bar at the top right of that zone with *Match Case*, *Match Whole Word*, *Use Regular Expression* and "3 of 12", starting from the text selected in the Output. `Enter` and `Shift+Enter` go through the matches, the other two zones follow, and `Esc` closes the bar before the merge tool. **Auto-resolve with AI** asks the provider chosen in Settings about the conflicts still open: every time, for that file alone, a window says what is sent, how much, to whom and whether it leaves this computer, and **Show exactly what is sent** shows the text itself; nothing leaves before you answer it, and it goes to that recipient alone, never to another one if that one fails. Without an API key the recipient is the provider's own CLI, which runs with its tools off, in an empty folder, and gets the text on its standard input; Antigravity, if you chose it, is refused files and commands but keeps web search and subagents, which the window says. A model of Ollama's cloud counts as leaving this computer. Conflicts you picked or typed in stay private. Up to 100 KB goes out, or what *Text Sent, at Most* in Settings says: the two sides, the common ancestor, and five lines around each conflict, and your rules (*Conflict Instructions* in Settings, for all repositories and for this one). Long files go in several requests, which the window counts and shows; an answer cut off is asked for again in two halves, and what came back stays if the rest fails. Conflicts use a stronger model than commit messages unless you chose one (*Model for Conflicts*); the window names the model that answers. Some things never go: lockfiles and generated files, for any model, since they come from a tool; and to a model that is not on this computer, files of credentials (`.env`, keys) and any conflict with what looks like a secret, which the window lists while the others go. **Cancel request** stops the wait, as does closing the file. The answers go in the Output as if you had typed them, on lines marked **AI** until you review them, with what the AI did and how confident it is above the text of each conflict, and a conflict it could not decide stays open. CtrlGit then checks each answer itself, with no model and nothing leaving this computer: words found nowhere in the file, brackets that add up as on neither side, a line of the common ancestor now there twice, the line before or after the conflict repeated in the answer, nothing of what either side changed. What it finds is listed under the answer and lowers the confidence shown, which says what the AI claimed if it differs. An answer that keeps only one side is shown too but lowers nothing, as that is often right. On a JSON file that was valid on both sides, saving also says if the answers broke it. A line above says how many wait for a review: **Next to review** goes through them, its arrow lists them all. **Accept** keeps an answer, changing it counts as reviewing it, **Ask again…** tells the AI what to do differently on that conflict (after the same window, and if it gives up, its earlier answer stays), **Discard** brings that conflict back, and **Reset** takes all the answers out, leaving what you picked or typed elsewhere. Saving with answers of low confidence you have not looked at asks first. Nothing is saved until you press **Save and mark resolved**. You can type straight into the output to fix what picking whole lines cannot, with the words of the file offered from the second letter of a word (`↑`/`↓` choose, `Enter` or `Tab` insert, `Esc` closes the list before the merge tool); a conflict whose lines you edit by hand has its A/B checkboxes locked so they do not overwrite your text, while every other conflict can still be picked (your text stays where it is), and **Discard edits** returns to the selections. **Save and mark resolved** is enabled once every conflict is resolved, by picking lines or by editing its lines and removing its conflict markers, and no conflict marker was typed elsewhere; it writes the file and stages it. If one side deletes the file, choosing that side stages the deletion, and **Keep base version** in the title stages the file as it was before either side changed it; *Restart conflicts* brings the conflict back, after asking: what you wrote or picked to resolve it is lost. If the file stops being conflicted while it is open — the operation is aborted or skipped, here or from a terminal — the editor closes and the graph is shown again.

**External merge tool.** *Settings → General → Merge Tool* offers presets — VS Code, VSCodium, Meld, KDiff3, Beyond Compare, P4Merge, Sublime Merge, IntelliJ IDEA, TortoiseGitMerge — marked ✓ when installed, or any command of your own where `$BASE`, `$LOCAL` (A), `$REMOTE` (B) and `$MERGED` (the file to write) are replaced by the files (`ctrlgit.mergeTool.command`; empty uses the first installed preset). The card shows what will run. **Open in <tool>** writes the three versions to temporary files, opens the tool and waits for it to close: if the file has no conflict markers left it is staged as resolved and the next conflict opens, otherwise the merge editor reloads what the tool saved. Binary or unusual conflicts offer *Use current version* / *Use incoming version* instead.

---

## 6. Interactive Cherry-Pick, Rebase & Reword

The interactive editor replaces the graph while it is open. It lists one row per commit, newest at the top like the graph (the commits are applied bottom to top), with its action, author, short hash and subject. It opens from the right-click menu of the graph:

- **Cherry-Pick N commit(s)...** (`Ctrl + Click` several commits first): the selected commits are applied on top of HEAD. The header reads *Applying N commits onto <branch>*.
- **Interactive rebase from here...** on a commit of the checked-out branch: every commit from that one to HEAD is rewritten. The header reads *Rebasing <branch> onto <parent commit>* (or *its root commit*) and warns when some of them are already on a remote, since the branch will then need a force push.
- **Edit messages of N commits...** when several commits of the checked-out branch are selected: the same rebase, from the oldest selected commit, with the selected commits already set to *Reword*.

For each commit choose an action from its menu or with a key on the selected row:

| Action | Key | Effect |
| --- | --- | --- |
| **Pick** | `P` | Apply the commit as-is. |
| **Reword** | `R` | Apply it with a new message, edited in the box under the row (body included). |
| **Edit** | `E` | Apply it and stop the rebase there, so you can amend it (change files and commit with *Amend*) or add commits after it; then **Continue Rebase**. The status bar says *Stopped at abc1234 to edit it*. |
| **Squash** | `S` | Combine it with the kept commit below it, keeping both messages. Not available for the bottom commit. |
| **Fixup** | `F` | Combine it with the kept commit below it, keeping only that commit's message (`git rebase`'s `fixup`). Not available for the bottom commit. |
| **Drop** | `D` | Leave the commit out. |

**Running a command after a commit.** **+ exec** at the right of a row (or `X`) opens a box under it for a shell command run once that commit is applied, as an `exec` line of `git rebase -i` — for example `cargo test`, to check that every commit builds. It runs in the repository folder with the same shell git uses for `exec`; if it fails, the rebase stops right there with its output in the status bar: fix the problem and **Continue Rebase**, or **Abort**. **− exec** removes the command.

Reorder rows by dragging them (anywhere on the row, `⠿` marks it) or with `Ctrl + ↑` / `Ctrl + ↓` (`⌘` on macOS); `↑` / `↓` move the selection. **Reset** restores the original list, **Cancel** (or `Esc`) closes the editor without changing anything, and **Start Cherry-Pick** / **Start Rebase** runs the plan in the background. It is disabled, with the reason shown, while the plan cannot run (for example a reworded commit with an empty message, or every commit of a cherry-pick dropped). Merge commits cannot be replayed in this editor, so a range that contains one is refused.

**Reverting or cherry-picking a merge commit.** **Revert N commit(s)** runs at once for ordinary commits (it has no `...`). When the selection has a merge commit, **Revert N commit(s)...** and **Cherry-Pick N commit(s)...** first ask which parent's side to keep, as `git revert -m` / `git cherry-pick -m` need: *Parent 1*, the branch it was merged into (the usual choice: a revert then undoes what the merge brought in, a cherry-pick applies what it brought), or *Parent 2*, the branch that was merged; each is shown with its commit and the branches on it. The number applies to every merge selected.

The plan runs as one `git rebase -i` with uncommitted changes stashed and restored meanwhile. If a commit conflicts, the rebase stops like any other: resolve it in the conflicts panel and **Continue Rebase** (the remaining rewords, commands and stops are still applied) or **Abort**.

### Editing any commit message
Right-click a commit of the checked-out branch → **Edit commit message...** (or **Reword** in the commit details) opens its full message, body included. The last commit is amended. For an older commit, it and every commit after it on the branch are written again: the same files, author, date and message (only the one you edited gets the new message), each pointing at the new commit before it, and the branch is moved to the new tip. Nothing is merged or replayed again, so merges — including ones made with `-s ours` or fixed by hand — keep exactly their files, and the working folder and the staging area are not touched. GPG signatures of the rewritten commits are dropped, as with any rebase. The dialog says how many commits get new ids and warns when they were already pushed, since the branch will then need a force push. It is refused while a merge, rebase, cherry-pick or revert is in progress.

### Messages while a rebase, cherry-pick or revert is stopped
When one of these stops at a conflict, the conflicts panel shows **Message of commit abc1234** with that commit's own message in the Summary / Description boxes. Edit it before **Continue** to change it; at the next stop the panel loads the next commit's message. Only the `# Conflicts:` block git appends is left out (with the repository's `core.commentChar`): lines of the message itself that start with `#`, such as `## Summary` or `#123`, are shown and kept.

A message typed in CtrlGit — a commit, an amend, a reword, a merge commit, the message of a stopped operation — is recorded as typed, apart from blank lines and trailing spaces (`--cleanup=whitespace`): lines starting with `#` are part of it, whatever `commit.cleanup` says (that setting is for git's editor, where such lines are comments).

### Finding the commit that broke something (Bisect)
Bisect finds the first bad commit by halving the commits in between at each answer.
- **Start** from the graph: right-click a commit → **Git Bisect** → **Start Bisect: It Worked Here** (that commit is good and the checked-out one is bad), or **Start Bisect: It's Broken Here** (that commit is bad; then pick a good one among its ancestors with **Mark Good**). A bisect started on the command line with only good commits asks for the bad one instead: the pick button reads **Mark Bad**.
- The **Bisect** view replaces the graph and a **Bisect** tab appears next to *Graph* and *Compare*. Git checks out a commit to test: the card **Test this commit** shows it (its changes are in the inspector); build it or run your test (*Terminal* and *Editor* are in the toolbar), then answer **Good**, **Bad** or **Skip** (for a commit that can't be tested), or press `G`, `B` or `S`. The header counts the commits left and about how many answers remain.
- The list shows the candidates and the good commits: the one being tested, those skipped, the bad one. Click a commit to see its details; right-click it to mark it good, bad or skipped.
- When it is found, **First bad commit** shows it: **Finish and Show in Graph** ends the bisect (Git checks out the branch you started from) and selects it in the graph; **Finish** only ends it. **Stop Bisect** ends it at any time.
- On the *Graph* tab a bar says a bisect is in progress, with **Open Bisect** and **Stop**. A bisect started on the command line shows up the same way.

---

## 7. Safe Force Push with Lease

CtrlGit strictly enforces **explicit confirmation** before any destructive push:

- If a push is rejected because the remote branch has commits yours doesn't (someone else pushed, or you rewrote commits you had pushed), CtrlGit will **NEVER** silently force push. A **Push Rejected** dialog offers:
  - **Pull** (the main button): brings the remote's commits into your branch with your pull setting; then push again.
  - **Force Push…**: opens the force push confirmation below, for when those commits must really go.
  - **Cancel (`Esc`)**.
- A push the server refuses for other reasons (a protected branch, a server hook: `[remote rejected]`) only shows the server's message: neither a pull nor a force push fixes it.
- The **Confirm Force Push** dialog (also from *Force Push…* in the Push button's and the current branch's right-click menus):
  - **Force with Lease (Safe) (`--force-with-lease`)**: overwrites the remote branch only if every commit on it, as last fetched, is one your branch contained at some point (its tip now, or anything its reflog went through), and only if the remote has not moved since. It refuses when someone else pushed commits you never pulled — even when the background fetch already brought them into `origin/…`, which would make a plain `--force-with-lease` pass. This is what `git push --force-with-lease --force-if-includes` checks, done by CtrlGit so it works with any git version.
  - **Force (`--force`)**: Unconditional overwrite.
  - **Cancel (`Esc`)**: Closes the dialog without sending any commands.

---

## 8. Worktrees & Multi-Directory Development

CtrlGit provides first-class support for Git linked worktrees:
- **Sidebar Worktrees Section**:
  - Displays all active worktrees with path, checked-out branch, and lock status.
  - **"+" (Add worktree...)**, or *Create Worktree...* in the right-click menu of a local or remote branch: **Check out** is what the worktree starts from — a branch, a remote branch, a tag or a commit (*Pick…* lists them). **New branch** creates a branch there (`git worktree add -b`); left empty, a local branch is checked out as itself and anything else is checked out detached. Picking a remote branch proposes a local branch of the same name, which tracks it. **Folder** is optional: empty, the worktree goes next to the repository, in `<repo>.worktrees/<branch>` (a `/` in the branch becomes `-`, and so do the characters Windows refuses in file names; a Windows device name such as `nul` gets a `-`; the folder pattern is *Settings → Git Worktrees Storage*, `${repo}.worktrees` by default), as in VS Code. A branch already checked out in a worktree, or a name already taken, is said before Git runs. When the repository has submodules, **Initialize and update submodules (recursive)** (on by default) clones them in the new worktree (`git submodule update --init --recursive`), so it is ready to build.
  - **Lock / Unlock**: Lock a worktree with an optional descriptive reason to prevent automatic pruning.
  - **Prune Worktrees** (command palette, *Git: Prune Worktrees*): forgets the worktrees whose folder was deleted (`git worktree prune`).
- **Graph Worktree Badges**: Commits checked out in linked worktrees show a cyan fork badge (`wt: <branch>`). Click to switch active repository context.

**Files for new worktrees.** *Settings → Submodules & Worktrees → Files for New Worktrees* lists untracked files and folders a new worktree needs but git leaves out: *Copy files and folders* (one path per line, such as `.env`) are copied from the main worktree (a symbolic link inside them is copied as a link, as `cp -R` does; on Windows without Developer Mode a link to a file is copied as the file, and a link to a folder is not copied), *Link folders* (such as `node_modules`) are linked so every worktree shares them (on Windows linking needs Developer Mode). Nothing already in the new worktree is overwritten, and the Add Worktree dialog says what it will bring.

---

## 9. Submodule Intelligence

- **Real-Time Indicators**: Submodules in the sidebar display status dots:
  - **Green**: Submodule is synchronized and clean.
  - **Yellow**: Submodule has uncommitted changes or has diverged from parent pointer.
- **Recursive Updates**: Right-click any submodule to update recursively (`git submodule update --init --recursive`).
- **Back to the Main Repository**: Inside a submodule, the top bar starts with the main repository, `↖ main-repo › submodule › branch`; click it (or press `Alt + Up` / `Alt + Left`, the mouse's back button, or *Repository → Return to Main Repo*) to go back. On a narrow window it shrinks to `↖`, but it is always there. A submodule's detached HEAD shows as its commit, *1a2b3c4 (detached)*.
- **Open Submodule**: Opens the submodule directory directly in a new CtrlGit window.

- **Reopening at startup**: started without a path (`ctrlgit /path/to/repo`), CtrlGit opens the repository that was open last, if it still exists; otherwise it opens the current directory.
- **Missing repositories**: opening a repository that was deleted or moved removes it from the recent list and its group; CtrlGit stays on the repository that is open or, if that one is gone too, opens the first listed repository that still exists.
- **Fast switching**: opening a submodule and coming back (or switching between recent repositories) shows the last known graph at once, then checks the repository in the background. If commits, branches, tags, remote refs or submodule states changed meanwhile, the view is updated within a moment; nothing stale stays on screen.
---

## 10. Diagnostic Console Drawer

Press **`Ctrl + \``** or click the **`>_`** button in the top toolbar to toggle the bottom diagnostic console drawer:
- Displays a chronological log of every executed Git command.
- Shows timestamp, latency in milliseconds, process exit code, and stdout/stderr output.
- Text search filter to locate specific git operations.
- "Copy All" and "Clear" buttons for easy reporting and debugging.

---

## 11. Preferences & Settings

Press **`Ctrl + ,`** or use *File → Settings* to open **Settings**. A search box filters every category; changes are saved immediately.
- **General**: Performance (*Read backend*: *Built-in fast reader (gitoxide) + git*, the default, reads the history, branches, stashes, working-tree status, commit details and diffs inside CtrlGit instead of starting `git` for each, which matters where every `git` command is slow, as on Windows machines with antivirus scanning; *Git only* uses `git` for everything. *Git executable*: *System git (PATH)*, the default, runs the `git` found on `PATH`; *Custom* runs the one you type (used once you press `Enter` or leave the field) or pick with *Browse…*, for example a newer or portable Git, and warns when no file is at that path; the built-in reader then reads the system configuration of that Git, as it does, and stays in use), pull defaults (*Pull mode*: *As configured in Git*, the default, runs `git pull` as your `pull.rebase`, `pull.ff` and `branch.<name>.rebase` say, and merges when none is set; *Merge* (`--no-rebase`), *Rebase* (`--rebase`, or `--rebase=merges` when git is set to keep merges) or *Fast-forward only*; every Pull — toolbar, branch menu, *Repository → Pull*, a rejected push — uses it, and its label says which; plus autostash), repository refresh interval (default every 5 seconds; 1 to 60 seconds; at most every 30 seconds while the window is in the background), automatic fetch interval (default every 5 minutes, `0` turns it off), *Auto-Prune* (`ctrlgit.fetch.autoPrune`, on by default, as in GitKraken: every fetch — the toolbar's, the background one, a remote's *Fetch*, and every pull — passes `--prune`, so the remote branches deleted on the remote disappear from the sidebar and the graph; off, git's own `fetch.prune` / `remote.<name>.prune` decide), *Checkout with autostash* (see Branching), clone and workspace defaults, external code editor, prompts (*Prompt before cherry-pick*: review the commits in the interactive cherry-pick editor, or apply them right away), recent repositories.
- **Appearance**: Color theme, panel sizes, interface zoom (default 100%, which scales everything; `Ctrl +` / `Ctrl -` step it by 10% and `Ctrl 0` resets it), *Interface Font Size* (the text of toolbars, lists, panels and menus, 10–22 px, default 16, apart from the code's *Editor → Font size*, 9–24 px, default 14, to balance the two; rows, columns, badges and icons grow with the interface's text), sidebar (`Ctrl + Shift + B`) and inspector (`Ctrl + B`) visibility, Git action bar. Pick one of the preset themes from its preview (Dark+, GitHub Dark, One Dark, Dracula, Monokai, Nord, Gruvbox Dark, Catppuccin Mocha, Tokyo Night, Solarized Dark, Matrix, Minghie, GitHub Light), or **Custom** to choose every color yourself: click a swatch to open the color picker or type a `#rrggbb` value, and pick the graph's lanes (*Classic*, *Rainbow* or *Green*), and use *Start from* to load a preset's colors; *Customize* copies the selected preset into the custom theme. The change applies at once and the theme stays the same whatever the system's light or dark mode.
- **Cloud & Forge Integrations**: your accounts on GitHub, GitLab, Bitbucket and Azure DevOps, in the cloud or on your company's servers (tokens, *Sign in with browser*): see [Accounts in Settings](#accounts-in-settings).
- **SSH**: how git connects over SSH, the SSH key (choose, generate, copy, add to your accounts), strict host key checking and the known hosts: see [SSH Connections](#ssh-connections).
- **Git & Identity**: Author name and e-mail attached to your commits; *Credentials*: *Save credentials in the system keychain* (on by default) and **Forget Saved Credentials** (which forgets the remembered SSH passphrase too); *Skip hooks when replaying commits*.
- **Graph View**: Number of commits loaded at start, the Branch / Tag column (`ctrlgit.graph.showRefs`, `ctrlgit.graph.refsWidth`, see [Branch / Tag Column](#branch--tag-column)), Author / Date / SHA columns, author avatars (*Avatars in the graph*, `ctrlgit.graph.avatars`, and *Download profile pictures*, `ctrlgit.avatars.download`, see [Author Avatars](#author-avatars)), branch and lane colours. Under the Date column, *Date format* picks the day order (`yyyy-mm-dd`, the default, `dd/mm/yyyy` or `mm/dd/yyyy`, `ctrlgit.graph.dateFormat`) and *Time* adds the hour after it: none (default), 24-hour `HH:mm` or 12-hour `hh:mm AM/PM` (`ctrlgit.graph.timeFormat`), in this computer's time zone. The column widens to fit.
- **Submodules & Worktrees**: *Update submodules after checkout* (off by default, as in git: with `submodule.recurse=true` git updates them during the checkout itself; on, CtrlGit runs `git submodule update` after each checkout on the submodules you initialised — never `--init`, so a submodule left out on purpose is not cloned — and reports the outcome in the status bar), recursive updates, status badges in the sidebar, worktree folder.
- **Diff & Blame**: Default diff style (unified or split, also switched from the diff header); *Default File List* (`ctrlgit.files.treeView`: the changed files as a *Tree* or one *Path* per file, also switched from the header of any list and kept after a restart; each folder's subfolders come before its files, both in natural order, `f2` before `f10`, in a tree as in the list of paths, Compare's stream of diffs and *Previous / Next File*); *Word wrap* in the diff and file views (`Alt + Z`); *Show leading/trailing whitespace differences*; *Collapse unchanged regions* (5 lines around each change, or the whole file); *Auto-resolve trivial conflicts* (the conflict editor pre-selects a side when both sides agree or only one changed, written only when you save); *Hide Left Sidebar in Conflict View* (automatically hides the left sidebar while the three-pane conflict editor is open to maximize horizontal space, on by default); blame: show the blame toggle, ignore whitespace and moved lines (`-w -M`), and an age heat-map stripe from recent to old after a number of days.
- **Editor & Line Endings**: Font size (default 14) and tab size (default 4) of code in the diff viewer, blame view and conflict editor; line endings of files CtrlGit saves, such as resolved conflicts (*Keep the file's*, LF or CRLF); and Git's `core.autocrlf` for this repository or globally (*Not set*, `true`, `input`, `false`). `true` is the usual choice on Windows and `input` on macOS and Linux; changing it affects checkouts and commits from then on, not files already in your folder.
- **Git LFS** and **AI Assistant**: see [Git LFS Management & Auto-Prune](#14-git-lfs-management--auto-prune) and [AI Assistant & CLI Bridges](#13-ai-assistant--cli-bridges).
- **Confirmations**: Choose which destructive actions (discard all, discard files, discard selected lines, hard reset, drop stash, clear stashes) ask before running. All are on by default.
- **Shortcuts**: Keyboard and mouse cheat sheet.

**Terminal** in the status bar, left of *Git Console*, slides an integrated terminal up over the bottom of the graph (it takes the console's place; the sidebar and inspector stay as they are). Its shell (`$SHELL`, `cmd.exe` on Windows) starts in the root of the open repository, or of the submodule you opened. Each shell has a tab: **+** after the tabs starts another one there, a click on a tab shows that shell and its ✕ kills it. Each repository has its own shells: opening another one shows that one's, while those you leave keep running and are there as you left them when you come back. While it has the keyboard every key goes to the shell, Escape and Ctrl+Z included; click outside it to use CtrlGit's shortcuts again. Drag over text to select it and press Ctrl+C to copy (Ctrl+C with nothing selected interrupts the command), Ctrl+V pastes, the wheel scrolls back, and dragging its top edge resizes it. The arrow at the right slides it away and the shells keep running. The bin kills the shell in view; with a repository's last shell the drawer closes too. All the shells, of every repository, end when CtrlGit closes, and only then. When a shell exits, Enter starts a new one.

The external terminal opened by the toolbar's terminal button is detected automatically (on Linux `xdg-terminal-exec` first, then common emulators). Panel widths you drag are saved when you let go. Settings are saved to `~/.config/ctrlgit/config.json` (macOS: `~/Library/Application Support/ctrlgit/`, Windows: `%APPDATA%\ctrlgit\`).


---

## 12. Multi-Repository Tabs

CtrlGit supports working across multiple repositories simultaneously via horizontal tabs. Each repository keeps its own context for as long as CtrlGit runs: the graph search and its path and branch filters, the refs and files filters, the commit message being written, what Compare and the Reflog show and filter by, the encodings picked for its files, its terminals, the sidebar tab, the open tab and where the graph was scrolled. Coming back, all of it is as you left it. The repository list's filter, the console (one log of every repository) and Settings stay shared.
- **Open New Tab**: `Ctrl+T` or the `+` button on the top tab bar opens an additional repository tab.
- **Close Tab**: `Ctrl+W` or clicking the `✕` icon on any inactive or active tab closes it.
- **Switch Tabs**: `Ctrl+Tab` cycles forward through tabs, and `Ctrl+Shift+Tab` cycles backward.
- **Status Indicators**: Each tab shows the repository name, current branch chip, and a dirty indicator badge (`*`) when uncommitted changes exist.

### Repositories that run commands of their own

A repository's own settings and hooks can name programs that Git runs while it only reads: a
`.gitattributes` filter (`filter.<name>.clean`) on every status, `core.fsmonitor` on every command
that looks at the files, the `post-index-change` hook whenever Git refreshes the index. In a
terminal that happens when you type a command; CtrlGit reads a repository as soon as it opens it.
So a repository downloaded as an archive, or copied from someone else, could run anything just by
being opened.

When a repository has such settings in its `.git/config` (or the files it includes) or hooks in
`.git/hooks` — its own, or those of a submodule checked out in it, at any depth (shown as
`submodule <path>: …`), since git runs inside a submodule too — CtrlGit lists them in
**Trust This Repository?** before reading anything of it:
**Trust and Open** opens it and remembers the answer (for all its worktrees), **Don't Open** leaves
it closed and the repository you had open stays. Ordinary repositories open directly, and so do
the Git LFS filters and hooks as `git lfs install` writes them, hooks identical to those of your
own `init.templateDir`, files of `.git/hooks` that are not named after a hook (Git never runs
a `pre-commit.bak`), and credential helpers named without `!` or a path. Your global and
system settings are yours and never count. *Settings → Git & Identity → Trusted Repositories*
lists the trusted ones; **Forget** asks again next time (`ctrlgit.security.trustedRepositories`).

---

## 13. AI Assistant & CLI Bridges

Generate Conventional Commit messages automatically from staged (or working tree) changes:
- **One-Click Generation**: Click the `AI Generate` button above the commit box or run the Command Palette command. The click sends the changes without asking first: the staged diff, or the unstaged one and the names of the untracked files when nothing is staged, up to 32 KB. To anything but a model on this computer nothing goes if the changes hold a file of credentials (`.env`, keys) or what is clearly a secret, as for conflicts: the status bar says what to unstage. A value that only may be a secret, such as `password = "..."`, is asked about first: a dialog names the files it is in and can show exactly what would be sent, and nothing goes unless you choose *Send to AI*.
- **One Recipient**: *Settings → AI Assistant* says who gets it, the status bar says it again as it goes, and it goes to that recipient alone, never to another one if that one fails. With an API key, it is the provider's endpoint. Without one:
  - **Claude**: Claude Code CLI (`claude`), with your subscription.
  - **Gemini**: Gemini CLI (`gemini`), with your login.
  - **GitHub Copilot**: Copilot CLI (`copilot`), with your login, and its own default model.
  - **OpenAI / Codex**: Codex CLI (`codex`) when it is installed, or else Copilot CLI. Codex is chosen because it is installed, whether or not you are logged in to it, and a failure does not move on to Copilot: to use Copilot with Codex installed, choose **GitHub Copilot**.
  - A CLI runs with its tools off, in an empty folder of its own, and gets the text on its standard input. It has 120 seconds to answer, as does an endpoint, and *Wait for an Answer* changes that.
- **Antigravity**: `agy` is used only if you choose it, never by default. It runs in an empty folder of its own with a timeout, and reading files, writing them and running commands are refused, whatever its own settings allow. Web search and subagents cannot be refused, so what the text says could lead it to use them. On Windows the text is an argument, visible in the list of running programs. Settings and the confirmation for conflicts say so; a commit message says so in the status bar, with no question asked.
- **Cloud & Local Providers**: Supports Claude, Gemini, OpenAI, Copilot, Ollama (local LLM), and custom BYOK HTTP endpoints. A custom endpoint needs an API key.
- **Settings & Async Test**: *Settings → AI Assistant* has a card for the provider, one for commit messages and one for merge conflicts, and shows only what counts with the recipient you have: a CLI has no endpoint, token limit or temperature, Anthropic's API takes no temperature, Copilot and Codex use their own default model. Commit messages send up to 32 KB of diff (*Diff Sent, at Most*, 4 to 100 KB) with the list of files whole, and wait 120 seconds (*Wait for an Answer*, 30 to 300, as this request cannot be cancelled); conflicts send up to 100 KB for a file (*Text Sent, at Most*, 20 to 500 KB), in requests of about 20 KB one after the other, each waiting 180 seconds (*Wait for Each Request*, 60 to 1800). An answer through an API is at most 8000 tokens, so one conflict of more than about 24 KB does not come back whole, whatever the limit. *Test Connection* takes the same route and names who answered.
- **API keys**: Each provider keeps its own key, saved in the system's keychain (under *CtrlGit* as `ai:<provider>`), never in `config.json`; choosing another provider shows that provider's key, so a key is never sent to another provider. When the keychain can't be reached, the key is kept for the session only, and *Settings → AI Assistant* says so. The provider's environment variable (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`) is used when no key is typed.

---

## 14. Git LFS Management & Auto-Prune

Git Large File Storage (LFS) integration provides GitKraken parity:
- **Dedicated Settings**: Access *Settings → Git LFS* to view system binary status and repository configuration: how many LFS files the checked-out commit has, how many were never downloaded (only their pointers are in the working tree; *Download Them* runs `git lfs pull`), and whether git runs the LFS filter in the repository (*Initialize* runs `git lfs install --local` when it doesn't).
- **Auto-Prune**: Enable `ctrlgit.lfs.autoPrune` to prune the local LFS cache in the background after a background fetch, a fetch or a pull, in repositories that use LFS.
- **Retention Threshold**: Set `ctrlgit.lfs.pruneOlderThanDays` (default 30 days) to keep recent binaries while reclaiming disk space. Pruning (Auto-Prune, *Prune LFS Cache Now*, or the palette) keeps the objects of the checked-out commit, of commits not pushed yet, and of the commits of that many days before each branch's latest one, on branches changed in that time (`lfs.fetchrecentrefsdays` and `lfs.fetchrecentcommitsdays` for that prune).
- **Track & Untrack**: Add or remove glob patterns (`*.psd`, `*.onnx`, `*.zip`) directly modifying `.gitattributes`.
- **Lock Management**: The locks dialog (*Git LFS: View Locked Files…* in the palette, or *Manage LFS Locks…* in a file's *Git LFS…* menu) and *Settings → Git LFS* list the files locked on the server, who holds each lock and since when. *Unlock* releases your own locks; *Force Unlock…* takes someone else's away, after a confirmation. Lock a file before changing it from its menu in the Files tab (*Lock (Git LFS)*) or in the working changes (*Git LFS… → Lock LFS File*). A push that changes a file someone else locked is stopped: the status bar names the files and who holds them.
- **Diffs**: A file stored in LFS is compared as itself, read from the local LFS cache (nothing is downloaded): images in the image diff, other files in the hex view. A version not in the cache shows as its pointer.

---

## 15. Command Palette & Quick File Open

Keyboard-driven productivity shortcuts:
- **Command Palette (`Ctrl+Shift+P`)**: Search and execute all Git actions, view toggles, stash commands, and modal dialogs with fuzzy matching.
- **Quick File Open (`Ctrl+P`)**: Instantly search and jump to any tracked file in the repository tree.
- **Virtualized Results**: Results lists render with row virtualization for 60 FPS performance even on repositories with 50,000+ files.

---

## 16. Git Reflog Recovery Timeline

Recover lost commits, detached states, or accidental branch resets:
- **Toggle Reflog (`Ctrl+H`)**: Opens the dedicated Reflog Explorer above the workbench.
- **Branch/Ref Picker**: Switch between `HEAD`, local branches, and remote refs.
- **One-Click Actions**: Checkout commit, create branch at reflog state, soft/mixed/hard reset, copy hash, or export commit patch.
- **When and who**: each entry shows when the reference moved and who moved it (the reflog's own time and identity, as `git reflog --date` shows them), not the commit's date and author; the list follows your commits, checkouts and resets as they happen.

---

## 17. Visual Image & Hex Diffs

Inspect binary assets and image modifications with precision:
- **Image Diff Viewer**: Supports PNG, JPG, SVG, and WEBP with three GPU-accelerated modes:
  - **2-Up**: Side-by-side comparison of old and new images with dimensions and byte size.
  - **Swipe**: Interactive draggable divider bar to inspect pixel transitions.
  - **Onion Skin**: Opacity slider to overlay new image directly on top of old image.
- **Images in Files**: An image opened from **Files** shows alone, fitted to the view or at 1:1, with its dimensions and weight. Its **File History** button goes to the Image Diff Viewer, one commit at a time. An SVG can still be edited or blamed as text; a file in Git LFS is read from the local cache.
- **Images in Compare**: Each changed image shows its before and after, small, with their dimensions and weight, above the text diff for an SVG. Click one to open the Image Diff Viewer in place of the list of diffs: the arrow keys step through the files, Esc goes back. An image past 64 megapixels or 64 MB says it is too large to preview, and still opens.
- **Hex Diff Viewer**: Inspect non-image binary files with side-by-side 16-byte hex chunk diffing, byte modification highlights, and ASCII preview.


---

## 18. Reference Solo, Hide & Eye Toggles (GitKraken Style)

Control which branches, tags, and stashes are rendered on the graph canvas to eliminate visual clutter:
- **Individual Eye Toggles**: Hover over any local branch, remote branch, tag, or stash row in the sidebar to reveal the eye icon (`Codicon::Eye`). Clicking it instantly mutes/hides that specific reference from the canvas (turning the icon amber `Codicon::EyeClosed`).
- **Section-Level Bulk Toggles**: The headers for `LOCAL`, `REMOTE` (and remote group sub-headers such as `origin`), `TAGS`, and `STASHES` feature a section-level eye toggle. Clicking the section eye hides or reveals all references in that category simultaneously. Each branch folder (`fix/`) has one too, for the branches in it. After hiding all tags or stashes, the eye of a single one shows it again while the others stay hidden; tags made later are hidden too, until the section eye shows all of them.
- **Hidden while the branches change**: the graph is drawn from the branches there are when it is read, not those there were when something was hidden: a branch deleted (here, from a terminal, or pruned by a fetch) is left out, one created or fetched since is shown, and a hidden one renamed stays hidden under its new name. A hidden branch, tag or stash that no longer exists is forgotten, so the banner counts only what is really hidden. A remote renamed keeps its hidden branches hidden. The checked-out branch always keeps its label in the graph, even when hidden: its commits are always shown, and the label says where the working tree is; it is hidden again once you leave it.
- **Kept per repository**: what a repository hides stays with it, as in GitKraken — switching to another tab and back, or restarting CtrlGit, shows it hidden as it was left (`ctrlgit.graph.hiddenRefs`, by repository folder). *Show All* forgets it.
- **Canvas Solo Mode**: Right-click any branch chip in the graph canvas or sidebar and select *Solo Branch* to isolate that single branch while dimming all other noise.

---

## 19. Cross-Branch Drag and Drop Operations

Perform branch operations fluidly by dragging branches directly in the sidebar or across canvas nodes:
- **Local Branch onto Remote Branch**: Dragging any local branch onto a remote branch (or remote header) opens an intuitive drop action menu:
  - `Push '<local>' to '<target>'`: Pushes commits using explicit refspecs without requiring a local checkout.
  - `Push '<local>' and set upstream to '<target>'`: Pushes and tracks upstream (`-u`).
  - `Force Push (with lease) to '<target>'`: Safely force-pushes with lease verification.
  - `Compare '<local>' with '<target>'`: Opens the Compare stream between the two refs.
  - `Create Pull Request`: Launches PR creation in browser or in-app modal.
  - `🔄 Rebase '<local>' onto '<target>'`: Directly rebases the local branch onto the remote ref.
- **Remote Branch onto Local Branch**: Offers *Fast-Forward*, *Merge*, *Rebase*, and *Compare*.
- **Remote Branch onto LOCAL Header**: Creates and checks out a new tracking local branch in one gesture.

---

## 20. Cloud & Forge Integrations (GitHub, GitLab, Bitbucket, Azure DevOps)

### Repository Management: Open, Clone, Init

`Ctrl+Shift+O` (*File → Clone Repository...*, the sidebar's clone button, the command palette) opens the **Repository Management** window on its *Clone* tab, as GitKraken does. `Esc` or *Cancel* closes it, except while a clone or a creation runs.
- **Open**: **Browse for a Repository…** picks a folder with the system's dialog (a folder inside a repository opens that repository), and the recent repositories open with a click. `Ctrl+O` still goes straight to the folder dialog.
- **Clone**: on the left *Clone with URL* and every hosting service — GitHub.com, GitHub Enterprise, GitLab.com, GitLab Self-Managed, Bitbucket.org, Bitbucket Data Center, Azure DevOps, Azure DevOps Server — with one row per company server you added and, under each, whether it is connected (*Signed in with the browser*, *Connected with a token*, *Not connected*). *Clone with URL* takes any HTTPS or SSH address.
  - **A service not connected** shows the same form as its account here in Settings: the token (with **Generate New Token in Browser...** and the scopes it needs), Bitbucket's email, the Azure DevOps organization, a server's URL and an Azure DevOps Server's collection, and **Sign in with browser (Git Credential Manager)** where GCM can (GitHub.com, Bitbucket.org, Azure DevOps). **Connect** lists the account's repositories; a self-hosted service without a server adds the one you typed to *Self-hosted servers*. The token goes to the system's keychain, as in Settings. **Account…** opens the form again for a connected account, **Back** returns to the list.
  - **A connected service** lists its namespaces — *Your repositories* and the organizations on GitHub; *Your projects* and every group on GitLab, subgroups indented under their parent; the workspaces on Bitbucket; the projects and your personal repositories on Bitbucket Data Center; the organizations on Azure DevOps and the collections on Azure DevOps Server — and the repositories of the one picked (the first at the start), grouped by owner, group or project, with a lock on private ones and *archived* on those that can be cloned but not pushed to. **Search repositories** filters them fuzzily, on the name or the full path, the best matches first. A list longer than 5 000 is cut, and says so: clone the others with their URL. **Refresh** asks the service again. A request the service refuses shows its reason (an expired token, a missing scope, a wrong URL) with **Try again**.
  - **Clone with** *HTTPS* or *SSH* (the account's *Preferred Remote Protocol* first) shows the address used. **Clone into** is the folder (*Browse…*; the default is *Settings → General → clone folder*), **Folder name** follows the repository picked until you edit it, and the line under them says where it goes or why it can't (a file, a folder not empty). **Clone submodules too** clones them recursively. **Clone**, `Enter` or a double-click on the repository starts the clone, with git's progress and **Cancel clone**, which removes what it downloaded; the repository opens when it is done.
  - The lists are read in the background, never while drawing; with Git Credential Manager the browser may open only after one of your clicks (a service, a namespace, **Try again**, **Refresh**), while reopening the window asks GCM only for a token it has. What the services listed is kept while the window is open (up to 16 MB) and forgotten when it closes.
- **Init**: a new repository, as GitKraken makes it.
  - **Create in** is the parent folder (shared with Clone, *Browse…*), **Name** the repository's folder (created, or an existing folder that is not a repository yet: what it has stays untracked), **Description** goes in the README and on the service. **First branch** is git's `init.defaultBranch`, or `main` when it is not set (`git init -b`; before Git 2.28, `git init` then HEAD pointed at the branch). The line under them says where the repository goes or why it can't (no parent folder, a file, a repository already, a file CtrlGit would write already there: nothing is ever written over).
  - **.gitignore templates** on the right: every template of [github/gitignore](https://github.com/github/gitignore) (languages, and editors, systems and tools from its `Global` folder), with a fuzzy search; tick several and the `.gitignore` has each under a `### Name ###` heading, in the order ticked. **License**: the texts of [choosealicense.com](https://choosealicense.com) (MIT, Apache 2.0 and GPL v3 first), with the year, the **Copyright holder** (git's `user.name` by default) and the project's name filled in. **README.md** has the name and the description. The templates are built into CtrlGit: no network, no proxy.
  - **First commit** (on by default, *Initial commit*) commits only the files above (an empty commit when there are none), never what the folder already had.
  - **Remote**: *Local only*; *URL*, any address; or **Create on a service**: one of your connected accounts (Clone tab or *Settings → Integrations*), **Where** (your account or an organization on GitHub; your projects or a group where you are at least Developer on GitLab; a workspace on Bitbucket; a project or your personal space on Bitbucket Data Center; a project of an organization or collection on Azure DevOps), **Private** or **Public** (on Azure DevOps the project decides), **Push with** HTTPS or SSH. The repository is created empty on the service, then here. **Remote name** is `origin` unless you change it, and **Push the first commit** sends it with `git push -u`.
  - **Create Repository** runs it all off the window: a name already taken on the service is said there and nothing is made here; a step failing after the repository exists here (a push the server refuses) opens it anyway, with the error in the status bar. When it is done the new repository opens.

### Accounts in Settings

Manage remote forge authentication and code review credentials under *Settings → Cloud & Forge Integrations*:
- **Supported Providers**: one tab per cloud service — GitHub (`github.com`), GitLab (`gitlab.com`), Bitbucket (`bitbucket.org`) and Azure DevOps (`dev.azure.com`, legacy `visualstudio.com`) — and a **Self-hosted servers** tab for your company's GitHub Enterprise, GitLab Self-Managed, Bitbucket Data Center and Azure DevOps Server (TFS). Each server has its service, its URL (with the path it is served under, such as `https://tfs.corp/tfs`) and its token; **Add Server** adds one. A page of the server pasted from the browser works too: what only the service's pages have is left out (a project or repository page of GitHub Enterprise and Bitbucket Data Center, GitLab's `/-/…` and `/dashboard` pages, Azure DevOps Server's collection and `/_git/…` pages); a GitLab group or project page can't be told from the path a server is served under, so give GitLab its server's address. GitHub Enterprise Cloud with data residency (`<name>.ghe.com`) is a GitHub Enterprise server: its API is at `api.<name>.ghe.com`. On Bitbucket, an API token goes with your Atlassian account's email: without it the error says so.
- **Bitbucket**: Bitbucket Cloud takes an *API token* (app passwords no longer work since June 2026) with the email of your Atlassian account, which goes in *Atlassian Account Email*; Bitbucket Data Center takes an *HTTP access token*.
- **Azure DevOps**: the organization goes in *Organization*, by its name or its URL as the browser shows it (`https://dev.azure.com/<organization>/`) (or leave it empty with a token made for *All accessible organizations*). An Azure DevOps Server also needs its *Project Collection* (`DefaultCollection` unless your administrator made others); `Test Connection` finds the newest REST API version the server answers (2.0 on TFS 2015 up to 7.1 on Azure DevOps Server 2022) and keeps it in *REST API Version*, which you change only if the server needs an older one.
- **Settings of older versions**: a GitHub account that pointed at a GitHub Enterprise server, or an Azure DevOps account that pointed at a TFS (with the collection as user name), moves to *Self-hosted servers* with its token; the GitHub and Azure DevOps tabs are the cloud services again A server of Azure DevOps Server saved without a collection gets the one its URL ends in (`https://tfs.corp/tfs/Projects`), or `DefaultCollection` when the URL ends at the server, as older versions read it.
- **Personal Access Tokens (PAT)**: Save a token per host, with password masking. A token is sent only to the server it was saved for (the exact host name: never to `github.com.example.net`), and `GITHUB_TOKEN` / `GH_TOKEN` from the environment only to github.com, `GH_ENTERPRISE_TOKEN` only to a GitHub Enterprise server of *Self-hosted servers* or the one in `GH_HOST` (never to any server whose name merely contains "github"), `GITLAB_TOKEN` only to gitlab.com, a GitLab Self-Managed server of *Self-hosted servers* or the one in `GITLAB_HOST`, `AZURE_DEVOPS_EXT_PAT` only to Azure DevOps or an Azure DevOps Server of *Self-hosted servers*. Without one, the password CtrlGit saved in the system keychain for the server's HTTPS remotes is used. Tokens never appear on a command line: curl reads the request from its standard input. Saved tokens are kept in the system's keychain (Secret Service, Keychain or Credential Manager, under *CtrlGit* as `forge:<host>`), never in `config.json`; one an older version left in `config.json` is moved there at startup. When the keychain can't be reached (no Secret Service running, a locked keyring), the page says so and tokens are kept in memory until CtrlGit closes: use the environment variables above instead.
- **Sign in with browser (Git Credential Manager)**: on the GitHub, Bitbucket and Azure DevOps tabs, next to the token. Git Credential Manager (GCM, installed with Git for Windows; on macOS and Linux see https://aka.ms/gcm) opens its window and the sign-in in your browser, with the OAuth apps those services already accept — no token to create, and it works where a company allows only approved apps. Azure DevOps needs the *Organization* first (GCM finds your Microsoft Entra tenant through it). CtrlGit asks GCM with `git credential fill` (GCM alone, not the other credential helpers you configured), keeps the token in memory while it runs — never in its keychain entries nor in `config.json`, and never shown — tells GCM once the service accepted it (`git credential approve`, so git's HTTPS remotes use it too), and when the service refuses a token it tells GCM (`reject`) and asks once more. A password saved in GCM (an older sign-in with user name and password) is not a token the API takes: CtrlGit says so and leaves it in GCM, where git still uses it — use a Personal Access Token, or remove that saved credential from GCM and sign in again. While the browser is open the account shows *Waiting for the browser…* with **Cancel**, which stops git and GCM but not the browser; it gives up after five minutes. Signed in, the account says *Signed in with Git Credential Manager* and *Connected to … as …*, with **Sign in again** and **Use a token instead** (back to the Personal Access Token, which was kept; GCM keeps its token for git). After a restart the token is asked to GCM again when needed: the pull requests of the open repository ask only for one GCM has without opening a window. When GCM is not installed the page says so, with **Check Again**. GitLab.com has no such button: GCM's GitLab tokens can clone and push but lack `read_api`, so the API needs a Personal Access Token; the self-hosted servers use tokens too.
- **Asynchronous Connection Test**: Click `Test Connection` on any account or server to ask the service who the token belongs to (GitHub and GitLab `/user`, Bitbucket `/user` or Data Center's `whoami`, Azure DevOps' profile or `connectionData`); the answer, or what to check (the token, its scopes, the URL, the collection), shows next to that account only.
- **Enterprise servers and certificates**: Supports custom HTTP ports (e.g. `:8080`), IIS virtual directories and TFS collections. The server's certificate is always checked, so a token is never sent to a server pretending to be yours: for a company certificate authority, add it to the system's trusted certificates (or point `CURL_CA_BUNDLE` to it).
- **Pull requests in the sidebar**: a click shows the pull request in the *Pull Requests* dialog, a double click checks it out. Without `gh`/`glab`, the checkout fetches `refs/pull/<n>/head` (GitLab: `refs/merge-requests/<n>/head`) into a `pr-<n>` (`mr-<n>`) branch, which is only created or moved forward: commits you made on it are never reset. Azure DevOps keeps no ref for a pull request's own commits: without `az`, its source branch is checked out, tracking the remote one, as `az repos pr checkout` does; when a completed pull request's branch was deleted, the status bar says so. On GitLab the section, menus and messages say *merge request* and number them `!<n>`. Public projects are listed without a token (GitLab and Azure DevOps REST APIs).

### SSH Connections

*Settings → SSH* sets how git reaches SSH remotes (`git@github.com:…`, `ssh://…`), under **Connect with** (`ctrlgit.ssh.mode` in `config.json`):
- **System** (`system`, the default): CtrlGit changes nothing. Your `~/.ssh/config`, a repository's `core.sshCommand` and a `GIT_SSH_COMMAND` you set work as with git in a terminal.
- **Local SSH agent** (`localAgent`): the keys of your running SSH agent. On Windows that is the system's OpenSSH (`C:\Windows\System32\OpenSSH\ssh.exe`), the only ssh that talks to Windows' *OpenSSH Authentication Agent* service; Git for Windows' own ssh does not see it. Pageant is not supported yet.
- **CtrlGit's key** (`ctrlgitKey`): the private key of the *SSH Key* card (`ctrlgit.ssh.privateKeyPath`) (`~` is your home folder), and only that one (`-i <key> -o IdentitiesOnly=yes`). A passphrase is asked in CtrlGit's dialog.

In the last two modes CtrlGit gives every git it starts, clones included, its own `GIT_SSH_COMMAND`, which **wins over a repository's `core.sshCommand`**: the mode you choose holds for every repository; pick *System* to let a repository's own command apply. They also pass `ctrlgit.ssh.strictHostKeyChecking`: `ask` (the default: a host never seen before is confirmed in CtrlGit's dialog, with its fingerprint), `acceptNew` (new hosts are trusted and remembered, a changed key is refused) or `yes` (only hosts already in `~/.ssh/known_hosts`). The background fetch never asks anything: there ssh runs in batch mode, and a remote that needs a passphrase or an unknown host's confirmation is skipped until you fetch it yourself: the status bar says so once (*Background fetch skipped a remote that needs an answer*), and **Fetch** asks it in CtrlGit's dialog. With a key protected by a passphrase and no agent holding it, that is every background fetch of its remotes, unless CtrlGit remembers the passphrase (*Key passphrases*, below) — or use *Local SSH agent* with the key loaded in the agent.

**Key passphrases** (in the *SSH Connection* card, `ctrlgit.ssh.passphraseStorage`, and in the dialog that asks a passphrase, under *Remember it*: the same setting) says what becomes of the passphrase of an SSH key once you typed it in CtrlGit's dialog — any key ssh asks about, in every mode: your own `~/.ssh` keys in the *System* mode as much as CtrlGit's key:
- **Ask every time** (`ask`, the default; *No* in the dialog): nothing; ssh asks it whenever it needs it, and the background fetch skips the remotes that need it.
- **Remember until CtrlGit closes** (`session`): kept in memory, asked again after a restart.
- **Remember in the system keychain** (`keychain`): kept in memory and saved in the system's keychain (Credential Manager on Windows, Keychain on macOS, Secret Service on Linux), where CtrlGit's tokens are, one entry per key (`ssh-passphrase:<the key's fingerprint>`): it is not asked again after a restart, and the background fetch works from the start. A passphrase there is protected by your sign-in to the computer, as the tokens are: whoever uses your account, or a program running as you, can read it — the page says so. When the keychain can't be used, the page says so and passphrases last the session only.

Either way a passphrase is remembered only once it opened its key (CtrlGit opens the key itself to check, after ssh got the answer): a wrong one is never remembered. In the keychain it is checked twice: before it is saved, and when it is read back — the first time ssh asks for that key after a restart; one that no longer opens the key (the file was replaced) is deleted from the keychain and you are asked again. It is given to ssh asking for that key's passphrase only — ssh's own question, `Enter passphrase for key '<file>':`, never a server's prompt or a password question that merely mentions a key — while the key file is as it was: git's own questions (HTTPS user names and passwords) never get it, and the background fetch, which can now use the key, still asks nothing else (no host to trust, no password). It is never written to a file of CtrlGit's nor logged, and is overwritten in memory when CtrlGit closes. A choice made in the dialog becomes the setting. Choosing *Ask every time* forgets them all; leaving *Remember in the system keychain* deletes the saved copies (those in memory stay while you chose *until CtrlGit closes*); moving from *until CtrlGit closes* to the keychain saves those in memory, checked again. **Forget**, next to *Remembered for … keys* or *Saved in the system keychain for … keys*, and *Settings → Git & Identity → Forget Saved Credentials* drop them from memory and from the keychain. ssh names the key file in its question (`C:/…`, `C:\…`, Git for Windows' `/c/…` are the same file); a path of 100 characters or more is cut by ssh, and only CtrlGit's own key can then be told.

The **SSH Key** card has the private and public key (*Browse…*, or a path typed and confirmed with `Enter`; the public key defaults to the private key's `.pub`). Under them CtrlGit says what it found, read without asking the passphrase: the type, the `SHA256:` fingerprint, the comment, whether a passphrase protects it — or why it can't be used (the two files are not a pair, a PuTTY `.ppk` to export as OpenSSH, an older PEM key whose `.pub` you need to choose). **Copy Public Key** copies it.
- **Generate New Key…** makes an ed25519 pair in OpenSSH's format: where to save it (the first free of `~/.ssh/ctrlgit_ed25519`, `ctrlgit_ed25519_2`, …: an existing file, such as your `id_ed25519`, is never replaced), a comment (your Git email), and the passphrase twice (it can stay empty, with a warning: then anyone who copies the file can use the key). The private half is encrypted as `ssh-keygen` does and readable by you alone (`0600`; on Windows an access list with only your user, which the system's ssh requires). No `ssh-keygen` runs, so the passphrase is on no command line. The new key is used at once: the mode becomes *CtrlGit's key*.
- **Add the Key to Your Accounts** lists the connected accounts of *Cloud & Forge Integrations*, and each account's card there has the same button, **Add SSH Key to <service>** (or **Generate SSH Key…** when no key is set up yet: it opens the form here and adds the new key to that account). GitHub, GitHub Enterprise, GitLab, Bitbucket and Bitbucket Data Center get the key through their API, named *CtrlGit on <computer>*; a key already there says so. Each account keeps what it answered under its button until the key changes, so adding the key to the next account does not hide the previous one's note. When the token can't add keys (Git Credential Manager's GitHub token lacks `write:public_key`, its GitLab token lacks `api`) or the service has no API (Azure DevOps), the key is copied and the account's SSH keys page opens: paste it there. Azure DevOps has long accepted RSA keys only: if it refuses an ed25519 key, add an RSA key you already have.

**Known Hosts** lists the servers ssh has trusted (`~/.ssh/known_hosts` of the ssh git runs: in git's home folder — `HOME`, or on Windows without it `%HOMEDRIVE%%HOMEPATH%` when that folder exists, as Git for Windows reads it — and in *Local SSH agent* mode on Windows in the profile, which the system's ssh reads), with their key type and fingerprint; a hashed line shows *(hashed)*. **✕** next to a host, then **Remove**, forgets it, as `ssh-keygen -R` does: ssh asks to trust it again the next time it connects. Its `@revoked` and `@cert-authority` lines stay, as with `ssh-keygen -R`: a revoked key is never trusted again by forgetting its host. **Forget Host** does the same for a name you type (`host` or `[host]:port`), hashed lines included. Every other line of the file, comments included, stays as it was.

---

## 21. Keyboard Arrow Navigation in Diffs & Lists

Navigate files and lists fluidly with arrow keys without leaving the keyboard:
- **Diff Inspector Files**: Press `↓` (`ArrowDown`) or `↑` (`ArrowUp`) when viewing commits or WIP changes to step through the list of modified files. The active diff preview updates in real time, and the file tree automatically expands parent folders and scrolls the active file into view (`scroll_to_me`).
- **Toolbar Chevrons**: Click the `Codicon::ChevronUp` ("Previous File (Alt+Up)") or `Codicon::ChevronDown` ("Next File (Alt+Down)") buttons in the diff top bar or blame view toolbar to jump between files.
- **List Navigation**: `ArrowUp` and `ArrowDown` navigate seamlessly across Compare stream files (in the order of the changed files list, which scrolls along), Reflog recovery timeline entries (one entry at a time; press `Enter` to jump to the commit in the graph), and Settings categories. In the Compare revision fields they move through the list of references, `Enter` picking one.
- **Compare with the Working Tree**: pick *Working Tree* in Compare's From or To field (or *Compare with Working Tree* in a commit's menu) to compare a revision with the files on disk, uncommitted changes included; untracked files are not listed, as with `git diff <rev>`.
- **Editing from Compare**: the pencil in Compare's bar or a file's header (or *Edit File* in its menu) edits the working-tree copy of the file in place of the stream: `Ctrl+S` saves, `Alt+Up`/`Alt+Down` go to the previous/next file, `Esc` goes back to the stream.
- **Text Input Protection**: Global navigation shortcuts automatically yield when typing in text edit fields or commit boxes (`wants_keyboard_input()`), ensuring text selection and cursor movement remain uninterrupted.

---

## 22. Pull Requests & Code Review Workspace

Browse, filter, and inspect forge pull requests directly in the left sidebar:
- **Quick Status Filter Toolbar**: Select `[Open]`, `[All]`, `[Merged]`, `[Closed]`, or toggle `[Drafts ✓]` right below the section header to filter pull requests instantly in memory.
- **Dynamic Header Badge**: The section counter badge reflects the count of pull requests matching the active filter (e.g. `(3)` for 3 active open PRs instead of a confusing total).
- **Progressive Pagination**: View 25 items at a time by default with a `Show more` button at the bottom of the list and a `Browse All...` shortcut to open the full modal dialog.
- **Empty State Helper**: When no pull requests match the active filter, a quick `Show all` button allows viewing the complete list with one click.
- **Display Preferences**: Configure the default status filter, sidebar limit (10, 25, 50, 100, or unlimited), and draft inclusion under *Settings → Cloud & Forge Integrations*.
