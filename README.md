<div align="center">

<img src="apps/ctrlgit/assets/logo.svg" alt="CtrlGit logo" width="128">

# CtrlGit

**A desktop Git client written in Rust.**  
*A native window drawn with wgpu: no Electron, no web view, no Node.js.*

[![Latest release](https://img.shields.io/github/v/release/MatteoDM/ctrlgit?label=download)](https://github.com/MatteoDM/ctrlgit/releases/latest)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-orange.svg)](https://www.rust-lang.org/)
[![GUI](https://img.shields.io/badge/GUI-egui%200.37%20%2B%20wgpu-blue.svg)](https://github.com/emilk/egui)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Buy me a coffee](https://img.shields.io/badge/buy%20me%20a%20coffee-PayPal-0070ba?logo=paypal&logoColor=white)](https://paypal.me/neodimio91)

<img src="docs/images/demo.gif" alt="CtrlGit: a commit selected in the graph, its diff, a branch dragged onto main, and the command palette" width="900">

</div>

---

## ☕ Support

CtrlGit is free and open source. If it is useful to you, you can [buy me a coffee](https://paypal.me/neodimio91) on PayPal.

<a href="https://paypal.me/neodimio91"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-PayPal-0070ba?style=for-the-badge&logo=paypal&logoColor=white" alt="Buy me a coffee on PayPal"></a>

---

## 📖 Overview

**CtrlGit** is a native, keyboard-friendly desktop Git workbench written in Rust. Built with [`eframe`](https://github.com/emilk/egui/tree/master/crates/eframe) and [`wgpu`](https://wgpu.rs/), CtrlGit uses no web stack (Electron, WebKit, Chromium): it draws its window on the GPU, reads history, status and diffs in process with [gitoxide](https://github.com/GitoxideLabs/gitoxide) by default, and paints only the rows of a list or a diff that are on screen. The figures measured on very large repositories (frame times, memory) are in [`docs/spec/quality.md`](docs/spec/quality.md).

CtrlGit delivers an intuitive commit graph, interactive visual diffs with line-level partial staging, deep stash and worktree integration, and confirmations that say what an action would throw away before it runs.

<p align="center"><img src="docs/images/screenshot.png" alt="The CtrlGit window: branches on the left, the commit graph with tags, remotes and a stash, and the uncommitted changes with the commit box on the right" width="900"></p>

---

## ⚡ Highlights & Key Features

### 🎨 Hardware-Accelerated Commit Graph
- **16-Lane Color Palette**: Sixteen lane colours (a classic, rainbow or green set), adjusted to each theme.
- **Topological Merge Routing**: Automatic convergence detection, curved cubic Bézier connectors, pass-through routing, and trailing empty lane trimming.
- **Dedicated Stash Lanes**: Stashes visually branch off their parent base commit via distinct dashed purple curves and ringed purple commit dots.
- **Top WIP (Working Tree) Node**: Direct real-time visual connection from actual staged, unstaged, and conflict entries to `HEAD`, drawn as a dashed node and line in the checked-out branch's colour; Git's synthetic stash snapshot commits are filtered out of normal graph history.
- **Branch / Tag Column**: each commit's branches and tags have their own column left of the graph, joined to the commit's node by a line in its lane's colour, instead of crowding the commit message. A commit with several labels shows the checked-out branch first (then local branches, remote branches, tags) with a `+N` counter; hovering opens the whole list, every label with the actions it has on its own (menu, double-click, drag and drop). Narrowed, the first name is shortened, then only its icon shows; collapsed (double-click the column's edge), only the number of labels.
- **Full-Height Column Splitters**: Drag interactive column dividers to customize widths for Branch / Tag, Graph, Author, Date and Commit (hash) with automatic persistent layout.
- **Smooth Animated Scrolling**: Click any reference or search result to trigger smooth animated navigation to the target commit.

### 🌿 Interactive Branch Chips & Stash Rows
- **Double-Click Branch Checkout**: double-click a branch chip (local or remote) to check it out; a single click selects its commit. The graph stays in view.
- **Auto-Tracking & Fast-Forward on `origin/XXX`**:
  - If a local branch does not exist: automatically creates a local tracking branch `XXX` (`git checkout -b XXX --track origin/XXX`).
  - If a local branch already exists: checks out `XXX` and, when it tracks `origin/XXX`, is behind it and has no commits of its own, fast-forwards it with `git merge --ff-only origin/XXX`; otherwise it leaves it where it is and says why.
- **Stash Rows**: A stash has no label: its row has a purple node, a dashed line and its message, what was typed first and what Git added after it.
  - **Left-Click**: Shows the stash in the inspector.
  - **Right-Click**: Opens the stash's actions (*Apply Stash*, *Pop Stash*, *Branch from Stash…*, *Export Stash as Patch…*) above the entries of its commit, with *Hide Stash '<ref>' in Graph* and *Drop Stash…* at the end.
- **Tag Badges**: in the theme's warning colour; double-click checks the tag out.
- **Remote Tags**: Tags that exist on a remote but not locally (e.g. deleted only locally) appear as dashed tag badges in the graph and with a cloud icon in the sidebar, ready to restore or delete from the remote; a click on one fetches it back.
- **Worktree Badges**: `wt: <branch>` chips in the theme's info colour; a click selects the commit.
- **Local Branch Actions**: Right-click a local branch or drag it onto another branch to choose checkout, merge, fast-forward, or rebase actions.
- **In-place Merge Conflict Editor**: Working Changes marks conflicted files with a cyan warning icon; selecting one opens side-by-side current/incoming panels with line and whole-side selection, a conflict navigator, editable output, protected manual edits, save-and-stage, external-editor actions, and confirmed merge abort.

### 📝 Diff Viewer & Selective Partial Line Staging
- **Unified & Side-by-Side (Split) Diff Modes**: Seamless switching (remembered as the default) with 5 lines of surrounding context (`-U5`), or the whole file from the header button (*Collapse unchanged regions*); the changed words of replaced lines are tinted. A diff opens at its first change, and the header's arrows step to the previous or next one.
- **Select Lines Like Text**: drag, `Shift` + arrows, double or triple click, or click line numbers; `Ctrl + Click` picks single lines.
- **Stage & Discard Selected Changes**:
  - Right-click menu on the selection: **Stage Selected Lines**, **Discard Selected Lines** (or **Unstage Selected Lines** in a staged diff), and **Stage (N)**, **Discard (N)** or **Unstage (N)** in the diff header.
  - Builds a patch of the selected lines and applies it with `git apply --cached` to stage, `git apply --cached --reverse` to unstage, and `git apply --reverse` on the working tree to discard (after a confirmation, unless it is turned off in *Settings → Confirmations*).
- **Hierarchical File Tree & Flat File List**: Toggle between directory tree structure and flat file list in the stage inspector, with whole-row directory expanding and a *Collapse All* / *Expand All Folders* button in the header of a commit's, a comparison's and the working changes' files.
- **File and Folder Icons by Type**: from the Material Icon Theme, in every tree and list of files — files by name and extension (`Cargo.toml`, `package.json`, `Dockerfile`, `.rs`, `.ts`…), folders by name (`src`, `tests`, `docs`, `.github`…) open and closed, with light variants in light themes; one switch in *Settings → Appearance* brings back the simple icons.
- **Multi-Commit Selection Inspector**: `Ctrl + Click` two commits on any branch to compare them, or more to view their aggregated diff; `Shift + Click` selects a range along the history of a branch.
- **Markdown Preview**: a `.md` file reads as a page (the eye in its header or its diff's turns it on and off, `Ctrl + Shift + V`), set as GitHub sets Markdown, in the theme's colours: headings, lists and task lists, tables, quotes and GitHub's alerts, code in its syntax colours, the repository's images and Mermaid diagrams (drawn in Rust, no browser). Its links open files of the same revision, anchors go to their heading, web pages open in the browser; any other scheme (`file:`, `javascript:`…) and remote images are never opened.
- **File Blame**: *Toggle Git Blame* (also in the command palette) shows, on each line, the commit's short hash, age and author (date and message on hover); a click shows the commit in the graph.

### 📦 Comprehensive Stash Operations
- **Dedicated Stash Context Menu**: Right-click any stash commit in the graph to:
  - **Apply Stash**: Applies changes to the working tree and keeps the stash in the list (`git stash apply`).
  - **Pop Stash**: Applies changes and immediately drops the stash (`git stash pop`).
  - **Branch from Stash…**: Opens a modal to create and check out a new branch directly from the stash state (`git stash branch <name> <ref>`).
  - **Drop Stash**: Discards the stash entry safely (`git stash drop`).
  - **Open First Changed File of the Stash**: opens the diff of its first file (a click on the row shows the whole stash in the inspector).
- **Working Tree & Commit Context Stashing**:
  - Quick Stash all changes (including untracked files).
  - Stash Staged changes only (`--staged`).
  - Custom Stash Modal: Prompt for custom stash messages and flag toggles.
  - *Pop Latest Stash* and *Apply Latest Stash* (`stash@{0}`) from the working-changes row's menu and the command palette; *Pop* in the toolbar (right-click it to pick a stash).
- **Sidebar Stashes Section**: Always-visible collapsible section showing the stash count (including `0`), an empty-state hint (*No stashes*), a `+` that opens the Stash Changes dialog, and *Clear All Stashes…* (disabled while there are none).

### ☁️ Clone and Create on Your Hosting Accounts
- **The Repositories window** (`Ctrl + Shift + O`): *Open*, *Clone* and *Init* tabs.
- **Clone** lists *Clone with URL* and every hosting service: GitHub.com, GitHub Enterprise, GitLab.com, GitLab Self-Managed, Bitbucket.org, Bitbucket Data Center, Azure DevOps and Azure DevOps Server. A connected account shows its organizations, groups (subgroups indented), workspaces, projects or collections, and their repositories grouped by owner, group or project, with a fuzzy search, private and archived marks, HTTPS or SSH, the folder to clone into and the submodules option.
- **Init** a new repository: the first branch from git's `init.defaultBranch` (else `main`), a `.gitignore` from any of github/gitignore's templates (searched, several at once), a license from choosealicense.com with your name and the year, a README and a first commit; its remote typed, or created on one of your accounts (your account, an organization, a group, a workspace or a project; private or public) and pushed with `git push -u`. The templates are built in: offline, behind any proxy.
- **Connect an account in place**: a token, a server's URL, or *Sign in with browser* through Git Credential Manager (GitHub.com, Bitbucket.org, Azure DevOps) — the same form as *Settings → Cloud & Forge Integrations*.
- **Commits on their service**: *Open Commit on GitHub* (GitLab, Bitbucket, Azure DevOps) and *Copy Commit Link*, and links in commit messages: `#123`, `!45` and Jira keys by rules of yours.
- **GitHub.com and GitLab.com are tried with real accounts; GitHub Enterprise and GitLab Self-Managed are not yet tried with a real server; Bitbucket (Cloud and Data Center) and Azure DevOps (and Azure DevOps Server) are in *Preview***: they are built from their documentation and tried against stand-in servers, not yet with a real account, and the app marks them *Preview* where you choose the service (the Clone window's list, the account tabs and the kinds of a self-hosted server in *Settings → Cloud & Forge Integrations*). Cloning, pull requests and CI status there may not work as described.
- **Pull requests of GitHub, GitLab, Bitbucket (Cloud and Data Center) and Azure DevOps** in the sidebar and in a dialog: filtered by state, checked out with a double click, and created in the app: *Create Pull Request…* (from a branch's menu, by dropping a branch on another or from the command palette) proposes a title and a description from the commits and the repository's template, takes a draft, publishes a branch the server lacks first (*Publish and Create*), and still offers *Open on Web*. Their CI status (GitHub checks, GitLab pipelines, Bitbucket Pipelines and build statuses, Azure DevOps statuses) shows as ✓ / ✗ / ● / ○ beside them, the branch tips of the graph and the pushed branches. A remote on one of your company's servers listed in *Settings → Cloud & Forge Integrations* is on that server's service, whatever its host is called.
- **SSH Connections and Keys** (*Settings → SSH*): connect with the system's setup (the default, nothing changes), the local SSH agent or one key of CtrlGit's; generate an ed25519 key with a passphrase inside CtrlGit (no `ssh-keygen`, never over an existing file), add it to your accounts through their API (or copy it and open the service's page), choose how strictly host keys are checked and forget known hosts.
- **Light on the network and the memory**: every request runs off the UI thread and can be cancelled, the lists draw only the rows in view (thousands of repositories), and what the services listed is kept in a bounded cache, emptied by *Refresh* and freed when the window closes.

### 🛡️ Safety & Guardrails
- **Never-Automatic Force Push**: a push Git rejects is explained before anything is forced. When every commit only the remote has is yours and was part of your branch (an amend, a reword, a rebase, a reset), the **Force Push** dialog lists them and offers *Force Push with Lease*, *Compare…* or *Pull*, and the toolbar's Push already reads **Force Push ↑N**; when someone else pushed, **Push Rejected** names their commits and authors and offers *Pull* or *Force Push…*, whose confirmation says which of their commits it would delete; when you had also rewritten the branch and their commits can be re-applied (none is a merge), it offers *Integrate and Replace* too (their commits re-applied on top of yours, then a leased force push). A force push is leased (`--force-with-lease`) unless you choose *Force Push (--force)*. See [the User Guide, section 7](docs/USER_GUIDE.md#7-safe-force-push-with-lease).
- **Non-ASCII output**: the Git Console cuts long git output at a character boundary, never inside a multibyte character.
- **System terminal**: opens the repository in Windows Terminal (or `cmd`) on Windows, Terminal on macOS, and on Linux `$TERMINAL`, `xdg-terminal-exec` or the first installed emulator, in its own process group.

### 🗂️ Workbench Layout & Navigation
- **Graph view and navigation**:
  - **Find in Graph**: Search (`Ctrl + F`) highlights the loaded commits whose subject, author, email or hash match, says when it looked only in those, and steps through them; its funnel shows only the matching commits of the whole history, messages and branch names included.
  - **Solo Branch View**: shows only the history of one branch and its counterpart (a local branch's upstream, or the local branches that track a remote branch), from *Solo Branch '<name>' in Graph* in its menu.
  - **Range-Diff**: a branch against its previous version or its remote after a rebase or a force push, commit by commit (`git range-diff`), from the branch's menu or the palette.
  - **History of Lines**: the commits that changed the lines selected in a diff, a committed file or the blame (`git log -L`), each with the diff of just those lines.
  - **Search Code at a Commit**: `git grep` in the files as a commit has them, from the commit's menu or the palette, the file of the line picked shown beside the results.
  - **Show Graph From Here**: a commit and what comes before it, wherever it is in the history or in the reflog, without loading the commits after it; *Show in Graph* on a commit found goes there.
  - **First-Parent History**: *View → First-Parent History* shows only each branch's own line and its merges (`git log --first-parent`), kept for each repository.
  - **Action bar**: Undo, Redo, Fetch (its arrow picks Fetch All or a Pull variant as the default), Push, Branch, Stash, Pop, Open in Terminal, Editor (when the editor's command is found), Folder and Search, at the top of the Graph view; the bar wraps at any width.
  - **Configured Pull**: The primary Pull action honors the configured rebase and autostash preferences; the arrow beside the button makes a merge, fast-forward-only or rebase pull (or Fetch All) the button's action, and the command palette runs any of them.
  - **Responsive behavior**: Network operations and stash creation run in the background so the UI remains responsive while Git works.
  - **Cheap live refresh**: History is rebuilt only when refs actually move (detected from the filesystem); otherwise a refresh only reads the status of the working tree, in process (no git process), and remotes are fetched in the background every 5 minutes.
  - **External Directory Reveal**: One-click reveal of repository root in the system file manager.
  - **Open in Terminal**: opens the system terminal in the repository root.
  - **Git Console**: a bottom sliding drawer showing a live, searchable log of all executed Git commands, exit codes, execution times, and stdout/stderr output.
  - **Bisect**: start from a commit that worked (or one that is broken), then answer Good / Bad / Skip on each commit Git checks out until the first bad commit is found, in a view of its own with the candidates left.
- **Dual-Tab Left Sidebar**:
  - **Refs Tab**:
    - **Repositories** (click the repository's name at the top of the sidebar): every repository added, in categories of yours, to switch to, add or clone.
    - **Local Branches**: Checkmarked active branch, status pill, checkout, merge, rebase, drag-and-drop actions, rename, delete, upstream set or unset without a push, clean-up of the merged and gone branches, conflicts of a merge or a rebase previewed without touching the files.
    - **Remote Branches**: Remote tracking indicators, fast-forward alignment, delete remote branch.
    - **Tags**: Version tags, checkout, push, delete; remote-only tags with a cloud icon and restore.
    - **Submodules**: Ahead/behind indicators, recursive updates, commit alignment.
    - **Worktrees**: Linked worktree manager, add worktree, lock/unlock with reason, prune stale worktrees.
    - **Stashes**: Complete stash inventory with right-click actions.
  - **Files Tab**: the tree of the files git tracks, with a filter; a click opens a file, its menu reveals it in the file manager or opens it in an editor.
- **Conflicts**: the conflicted files, marked in cyan, in the working changes and the operation panel; a click opens the 3-way merge tool (current, incoming, editable Output).
- **Settings & Preferences View**:
  - Dedicated full-workbench settings interface with search and categorized navigation (General, Appearance, Git & Identity, Cloud & Forge Integrations, SSH, Graph View, Submodules & Worktrees, Git LFS, Diff, Blame & Merge, Editor & Line Endings, External Tools, Confirmations, AI Assistant, Keyboard Shortcuts); the search finds the rows of every page, and each setting's name shows its key on hover.
  - Saved in `config.json`, in the system's configuration folder (see *Configuration* below).

---

## 📁 Workspace Architecture

```
ctrlgit/
├── Cargo.toml                    # Root workspace configuration (Rust 2024 edition)
├── .claude/skills/               # Claude Code skills for working on this repository
├── .github/workflows/release.yml # CI (tests on Linux/Windows/macOS) and release pipeline
├── .github/workflows/spec.yml    # docs/spec/check.sh on every push to main and pull request
├── scripts/package.sh            # Packages release binaries (CtrlGit.app on macOS)
├── scripts/package.ps1           # Windows setup and portable zip (Inno Setup)
├── scripts/demo-repo.sh          # Throwaway repository to try the app on
├── .vscode/tasks.json            # VS Code tasks: build, run, test, lint, package
├── apps/
│   └── ctrlgit/                  # Main desktop entry point
│       ├── assets/               # Application icons and desktop assets
│       ├── src/main.rs           # eframe native window configuration & runner
│       ├── src/placement.rs      # Where the window opens on Windows: its size and position on the screen
│       └── src/windows_window.rs # Windows: the window fitted to the screen, centered, with the .exe's icons
├── crates/
│   ├── ctrlgit-core/             # Headless domain logic, parsers, and Git CLI execution
│   │   ├── src/
│   │   │   ├── config.rs         # Configuration loader & persistent JSON model
│   │   │   ├── error.rs          # Unified AppError and AppResult types
│   │   │   ├── git/
│   │   │   │   ├── discover.rs   # Repository discovery and root detection
│   │   │   │   ├── exec.rs       # Command runner with safe UTF-8 boundaries & logging
│   │   │   │   └── parse.rs      # Parsers of git's output: log, diffs, refs, status, worktrees
│   │   │   ├── interactive_rebase.rs # Interactive cherry-pick / rebase plans run as one `git rebase -i`
│   │   │   ├── ops/              # Git operations, one module per subject (remote, branch, stash, conflict, patch, ...)
│   │   │   ├── repo.rs           # Repository state assembler & commit detail builder
│   │   │   ├── types.rs          # Data transfer objects (Row, Branch, Stash, Diff, FileChange)
│   │   │   └── watcher.rs        # Multi-threaded filesystem watcher (crossbeam + notify)
│   │   └── tests/                # Integration tests against temporary Git repositories
│   └── ctrlgit-ui/               # Immediate-mode desktop interface (egui 0.37 + wgpu)
│       ├── tests/                # Headless UI tests (merge tool, public widgets)
│       └── src/
│           ├── app.rs            # Top-level CtrlGitApp, workbench layout, prompt modals, routing
│           ├── app/e2e_tests/    # Headless end-to-end tests driving the whole app, by topic
│           ├── console.rs        # Diagnostic Git command log drawer
│           ├── dialog.rs         # Safe native folder dialog launcher
│           ├── graph/
│           │   ├── canvas.rs     # GPU-painted commit graph, interactive chips & splitters
│           │   ├── lanes.rs      # Graph topology, merge convergence, and Bézier curves
│           │   └── mod.rs        # Graph view state and controls
│           ├── icons.rs          # Icons (bundled Phosphor font) and status badges
│           ├── inspector/
│           │   ├── blame_view.rs # File editor and interactive blame viewer
│           │   ├── conflict_merge/   # The merge tool, in place: two sides and the output (state, layout, ai, find, render)
│           │   ├── diff_view.rs  # Unified & Side-by-Side diff renderer with drag-selection
│           │   ├── file_tree.rs  # Hierarchical stage tree & flat file list
│           │   └── mod.rs        # Commit detail, multi-commit compare, stage controls
│           ├── modals/           # the Repositories window (Open / Clone / Init, hosting accounts), palette
│           ├── rebase_editor.rs  # Interactive cherry-pick / rebase editor (replaces the graph while open)
│           ├── settings/         # Settings content, categories, shortcuts, and filter search
│           ├── sidebar/          # Dual-tab sidebar (Refs tree and Files tab)
│           ├── splash/           # The startup animation over the window: five seals, the logo's ring
│           └── theme.rs          # Theme presets (13), palette tokens & typography
└── docs/                         # Detailed architectural & user guides
    ├── ARCHITECTURE.md           # Deep dive into engine internals, lanes, and memory model
    ├── DEVELOPMENT.md            # Building, running, testing and packaging; the VS Code tasks
    ├── ROADMAP.md                # What is still open: features, live checks, known limits
    ├── USER_GUIDE.md             # Complete user guide and workflow tutorials
    ├── spec/                     # The specification: feature catalog, quality scenarios, code rules
    └── reviews/                  # Closed code reviews, audits and plans, cited by the tests
```

---

## ⌨️ Interaction & Shortcuts Matrix

| Action | Shortcut / Gesture | Context |
| :--- | :--- | :--- |
| **Quick File Open** | `Ctrl + P` | Global: fuzzy find and open repository file |
| **Command Palette** | `Ctrl + Shift + P` | Global: Git actions, view toggles, commands |
| **New Tab** | `Ctrl + T` | Global: a tab with the first screen; the repository opened from it takes its place |
| **Close** | `Ctrl + W` | The file open in the file view, else the tab (also with a diff on screen; a repository's only tab stays) |
| **Quit** | `Ctrl + Q` | Global: asks first about edits, picks and plans not saved; not from a text field |
| **Switch Repo Tab** | `Ctrl + Tab` / `Ctrl + Shift + Tab` | Global: cycle active repository tab |
| **Reflog Explorer** | `Ctrl + H` | Global: inspect reflog history and restore |
| **Navigate Files / Lists** | `↑` / `↓` | Inspector / Diff Viewer / Reflog / Compare / Settings |
| **Previous / Next File** | `Alt + ↑` / `Alt + ↓` | Diff Viewer / File View / Compare |
| **Stage / Unstage the File Shown, Then the Next** | `Space` | Working Changes |
| **Previous / Next Change** | `Shift + F7` / `F7` | Diff Viewer, Compare; conflicts in the merge tool, also from its Output and find bar |
| **Hide / Show Reference** | Left-Click Eye Icon on Row / Section | Sidebar (Local, Remote, Tags, Stashes) |
| **Cross-Branch Operations** | Drag Branch onto Another Branch / Remote | Sidebar / Graph |
| **Find / Search Commits** | `Ctrl + F` | Diff, file view and merge tool: find bar; elsewhere: commit search |
| **Next / Previous Match** | `Enter` / `Shift + Enter` | Find bar |
| **Commit Staged Changes** | `Ctrl + Enter` | Commit message box |
| **Save the File** | `Ctrl + S` | File being edited / Compare (in the merge tool: **Save and mark resolved**) |
| **Previous Commit Messages** | `↑` / `↓` | Commit summary: the messages written before in the repository |
| **Refresh Repository** | `F5` | Global |
| **Undo Last Git Action** | `Ctrl + Z` | Global |
| **Redo Undone Git Action** | `Ctrl + Shift + Z` / `Ctrl + Y` | Global |
| **Open Repository** | `Ctrl + O` | Global |
| **Repositories window (Clone)** | `Ctrl + Shift + O` | Global: Open / Clone / Init, clone from a URL or from a hosting account |
| **Zoom In / Out / Reset** | `Ctrl + +` (or `Ctrl + =`) / `Ctrl + -` / `Ctrl + 0` | Global |
| **Toggle Git Console** | `Ctrl + J` | Global |
| **Toggle Terminal Drawer** | ``Ctrl + ` `` | Global, also from the shell |
| **Open / Exit Settings** | `Ctrl + ,` | Global |
| **Toggle Sidebar** | `Ctrl + Shift + B` | Global |
| **Toggle Inspector** | `Ctrl + B` | Global |
| **Close Modal / Exit Settings** | `Esc` | Global |
| **Back** | `Alt + Left` / mouse back (button 4) | Diff, file, merge tool or Settings: closes it (a merge tool with unsaved picks stays open and says so); Markdown preview: the links followed, then the diff it was opened from; submodule with nothing of these open: the main repository |
| **Toggle Word Wrap** | `Alt + Z` | Diff / File view / Compare |
| **Toggle Markdown Preview** | `Ctrl + Shift + V` | File view / Diff of a `.md` file |
| **Scroll the Preview** | `↑` / `↓`, `Page Up` / `Page Down`, `Home` / `End` | Markdown preview, under the pointer or after a click in it |
| **Select Text** | Drag, `Shift + Arrows`, double-click a word (`Esc` clears it) | Diff / File view |
| **Copy / Select All** | `Ctrl + C` / `Ctrl + A` | Diff / File view / Compare |
| **Rebase: Pick / Reword / Edit / Squash / Fixup / Fixup -C / Drop / Run** | `P` / `R` / `E` / `S` / `F` / `C` / `D` (`Delete` / `Backspace` drop too) on the selected rows (`Ctrl + Click`, `Shift + Click`, `Shift + ↑` / `↓`); `X` adds or removes a command after the current row; `Ctrl + ↑` / `Ctrl + ↓` move the current row | Rebase editor |
| **Bisect View: Good / Bad / Skip** | `G` / `B` / `S` | Bisect view |
| **Move Through Commits** | `↑` / `↓`, `Page Up` / `Page Down`, `Home` / `End` | Commit Graph |
| **Select Multiple Commits** | `Ctrl + Click` | Commit Graph |
| **Select Commit Range** | `Shift + Click`, or `Shift + ↑` / `Shift + ↓` | Commit Graph |
| **Scroll the Lanes Sideways** | `Shift` + wheel, a trackpad's sideways swipe | Commit Graph, when its lanes are wider than the Graph column |
| **Open the Selected Commit** | `Enter` | Commit Graph: its first file, as a double-click |
| **Drop the Selected Commits** | `Delete` (`⌫` on macOS) | Commit Graph: commits of the branch checked out, asks first; Undo puts them back |
| **Move Through the Refs** | `↑` / `↓`, `Enter` as a double-click (checks out a branch or tag, opens a worktree), `Esc` to leave | Sidebar, after a click on a branch, tag, worktree or stash |
| **Pick Several Refs** | `Ctrl + Click` / `Shift + Click`, then `Delete` | Sidebar (Stashes, Local, Remote, Tags) |
| **Edit a File from Compare** | Pencil in the bar or file header; `Ctrl + S` saves, `Esc` back | Compare |
| **Check Out Branch / Tag** | Double-Click its Label (a click selects the commit) | Commit Graph |
| **Inspect Stash Diff** | Left-Click Stash Row | Commit Graph |
| **Stash Actions Menu** | Right-Click Stash Row | Commit Graph |
| **Select Diff Lines** | Left Click + Drag | Diff Viewer |
| **Stage Selected Lines** | Right-Click Selection → Stage | Diff Viewer |
| **Discard Selected Lines**| Right-Click Selection → Discard | Diff Viewer |
| **Resize Columns** | Click & Drag Splitter Line | Branch / Tag, Graph, Author, Date, Commit |
| **Skip the Startup Animation** | Any key, click or wheel turn | Startup: it reaches nothing under the animation |

The in-app list is *Settings → Keyboard Shortcuts* (*Help → Keyboard Shortcuts*). On macOS `Ctrl` is `⌘` (but `Ctrl + Tab`,
`Ctrl + Shift + Tab` and ``Ctrl + ` `` keep Control, `⌃`), `Alt` is `⌥` and `Shift` is `⇧`: the menus, the command palette
and the Keyboard Shortcuts page write the keys that way there.

---

## 📥 Installation

Download the file for your system from the [latest release](https://github.com/MatteoDM/ctrlgit/releases/latest). CtrlGit runs the `git` command for every action that changes a repository (history, status and diffs are read in process by default), so Git must be installed and on `PATH`; the hosting services, the AI providers' APIs, avatars and the update check use `curl`.

| System | File | How |
|---|---|---|
| **Windows** (x64) | `ctrlgit-vX.Y.Z-windows-x86_64-setup.exe` | Run it and keep **Install for me only**: it installs into `%LOCALAPPDATA%\Programs\CtrlGit` with a Start menu entry and an uninstall entry under *Installed apps*, and **needs no administrator rights**. *Install for all users* puts it in `Program Files` and asks for them. It also adds **Open in CtrlGit** to Explorer's context menu of folders (a task you can untick; for every user with *Install for all users*). Silent installs: `/VERYSILENT /CURRENTUSER` (or `/ALLUSERS`; `/TASKS=""` leaves the menu out). |
| Windows, portable | `ctrlgit-vX.Y.Z-windows-x86_64-portable.zip` | Unzip anywhere and run `ctrlgit.exe`; nothing is installed. |
| **Debian / Ubuntu** | `ctrlgit-vX.Y.Z-linux-<arch>.deb` | `sudo apt install ./ctrlgit-vX.Y.Z-linux-x86_64.deb` |
| **Fedora / openSUSE** | `ctrlgit-vX.Y.Z-linux-<arch>.rpm` | `sudo dnf install ./ctrlgit-vX.Y.Z-linux-x86_64.rpm` |
| **Arch Linux** | `ctrlgit-vX.Y.Z-linux-<arch>.pkg.tar.zst` | `sudo pacman -U ctrlgit-vX.Y.Z-linux-x86_64.pkg.tar.zst` |
| **Any Linux** | `ctrlgit-vX.Y.Z-linux-<arch>.AppImage` | `chmod +x ctrlgit-*.AppImage` and run it; nothing is installed. |

Linux packages are built for `x86_64` and `aarch64`, and install `ctrlgit` in `/usr/bin` with a menu entry and icon.

**macOS, a preview.** From 0.35.0 a release has a `.dmg` for Apple silicon (`ctrlgit-vX.Y.Z-macos-arm64.dmg`) and one
for Intel (`ctrlgit-vX.Y.Z-macos-x86_64.dmg`): open it and drag CtrlGit to *Applications*. The tests run on macOS and
each image is checked to open, but nobody has tried the app's window on a Mac yet. The app is not notarized by Apple,
so macOS stops it at the first start. You can also build it from source ([Building & Running](#-building--running); the
Xcode Command Line Tools give the compiler, `xcode-select --install`).

**First launch warnings.** The Windows installer is not signed with a paid certificate yet, so Microsoft
Defender SmartScreen may stop it with *Windows protected your PC* and only a **Don't run** button: click **More
info** (it names the file and *Publisher: Unknown publisher*), then **Run anyway**. The portable `ctrlgit.exe`
may show the same window the first time it starts. A window that names *Smart App Control* (Windows 11) offers
no way past it: see the guide.

**Check the download.** Every release has a `SHA256SUMS.txt`: one line per file, its SHA-256 hash, two spaces
and the file's name. In the folder where you saved the file and `SHA256SUMS.txt`:
- **Windows**: `(Get-FileHash .\ctrlgit-vX.Y.Z-windows-x86_64-setup.exe).Hash` in PowerShell, or
  `certutil -hashfile ctrlgit-vX.Y.Z-windows-x86_64-setup.exe SHA256` in a Command Prompt, prints the hash: it
  must be the one on that file's line (capital or small letters alike).
- **Linux**: `sha256sum -c --ignore-missing SHA256SUMS.txt`; **macOS**: `shasum -a 256 -c --ignore-missing
  SHA256SUMS.txt`. A good file is listed with `OK` (`--ignore-missing` skips the files you did not download).

A hash that differs, or `FAILED`, means the file is not the one published: delete it and download it again;
*no file was verified* means the file is not in that folder under its published name (`…setup (1).exe`).
More in the user guide: [Installing and First Launch](docs/USER_GUIDE.md#installing-and-first-launch).

## 🚀 Building & Running

> **Using VS Code?** The repository ships tasks for every step below (*Terminal → Run Task…*, all
> named `CtrlGit: …`), including a safe run on a throwaway repository. What each one does:
> [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

### Prerequisites
- **Rust Toolchain**: Rust 1.95 or newer, edition 2024 (`rust-version` in `Cargo.toml`: egui 0.37 needs it).
- **Git CLI**: Git 2.39+ installed and accessible in `$PATH`. CtrlGit is tested from 2.39 on (the git of Debian 12; Ubuntu 24.04 has 2.43); older versions run, with a warning, but some of what it shows may be wrong (with one older than 2.37 what a confirmation says a discard or a Hard Reset throws away), *Stash staged* needs 2.35 and remembering a password for the session needs 2.31.
- **Linux GPU / Windowing Dependencies** (Ubuntu / Debian):
  ```bash
  sudo apt install -y pkg-config libx11-dev libxcb1-dev libxcursor-dev libxrandr-dev libxi-dev libwayland-dev libxkbcommon-dev
  ```
  *(Fedora / RHEL: `sudo dnf install -y libX11-devel libXcursor-devel libXrandr-devel libXi-devel wayland-devel libxkbcommon-devel`)*

### Development (Debug Build)
```bash
cargo run -p ctrlgit -- /path/to/git/repository
```
*If no path is specified, CtrlGit opens the last opened repository, else the repository the current directory is in, else its first screen (open, clone or create a repository).*

### Production (Optimized Release Build)
```bash
cargo build --release -p ctrlgit
```
The compiled, standalone native binary is created at:
```bash
./target/release/ctrlgit
```

### Running Tests
Execute the full test suite across all workspace crates:
```bash
cargo test --workspace
```

### Releases
The `CI and Release` workflow (`.github/workflows/release.yml`) runs on every push to `main`, every pull request and every
`v*` tag, except a change that touches only documents (Markdown files and `docs/`, but not `docs/spec/`, which tests
read); the `Specification` workflow (`.github/workflows/spec.yml`) runs `docs/spec/check.sh` on every push to `main`
and every pull request. Binaries are built only when the tests pass on Linux, Windows and macOS.

To publish a release:
1. Bump `version` in the workspace `Cargo.toml` (the version shown in Settings follows it) and rename the `[Unreleased]` section of [`CHANGELOG.md`](CHANGELOG.md) to `## [X.Y.Z] - YYYY-MM-DD`; that section, followed by [`packaging/release-notes.md`](packaging/release-notes.md) (SmartScreen, the macOS preview and `SHA256SUMS.txt`), becomes the release notes, and the release stops if it is missing.
2. Commit with `Cargo.lock` as `chore: release vX.Y.Z` and push `main`: with that message the workflow leaves the tests to the tag.
3. When the packaging, the workflow or a dependency with native code changed since the last release, a dry run: in *Actions → CI and Release → Run workflow* start the workflow on `main`. It runs the tests and builds the five platform builds without publishing anything; they are kept as run artifacts for 14 days.
4. Tag and push (after a green dry run, if there was one):
```bash
git tag vX.Y.Z
git push origin vX.Y.Z
```
Tags containing a `-` (for example `v0.3.0-rc.1`) are published as prereleases.
The tag must match the Cargo version, otherwise the release stops before building. The workflow publishes
a GitHub release with the files listed under [Installation](#-installation) and a `SHA256SUMS.txt`:
- Windows: the Inno Setup installer built from `packaging/windows/ctrlgit.iss` and a portable zip
- macOS: a `.dmg` per architecture with `CtrlGit.app` (ad-hoc signed, not notarized)
- Linux: `.deb`, `.rpm`, `.pkg.tar.zst` (from `packaging/linux/nfpm.yaml`) and `.AppImage`, per architecture

Every package ships `THIRD_PARTY_LICENSES.txt` next to `LICENSE`: the license notices of the crates
built into the binary.

Before uploading, each build job installs what it produced and checks it: the Windows installer is
installed per user and uninstalled, the `.deb` is installed with `apt`, the `.rpm`, pacman package and
AppImage contents are inspected, and the `.dmg` is mounted. On Windows the release `ctrlgit.exe` is a
GUI application with the CtrlGit icon embedded (`apps/ctrlgit/build.rs`): it opens no console window
(debug builds keep it for logs).

To package locally, run `scripts/package.sh` with no arguments (on Windows,
`powershell -File scripts/package.ps1`): it builds the release binary and writes this platform's
packages to `dist/`, named with the version from `Cargo.toml` (every platform needs
[cargo-about](https://github.com/EmbarkStudios/cargo-about) for the third-party license notices;
Linux needs [nFPM](https://nfpm.goreleaser.com) and [appimagetool](https://github.com/AppImage/appimagetool);
Windows needs [Inno Setup 6](https://jrsoftware.org/isinfo.php)).

The UI suite includes a headless end-to-end conflict-resolution test. It creates an isolated temporary Git repository, drives real pointer events through the egui editor, checks that both merge sides and the output are visible in the viewport, saves the selected result, and verifies the Git index and working tree. Run only this scenario with:
```bash
cargo test -p ctrlgit-ui --test conflict_editor_e2e
```
All Git fixtures use temporary repositories and are removed after each test; no user repository is changed.

---

## ⚙️ Configuration

CtrlGit stores user settings in standard operating system directories:
- **Linux**: `$XDG_CONFIG_HOME/ctrlgit/config.json` (by default `~/.config/ctrlgit/config.json`)
- **macOS**: `~/Library/Application Support/ctrlgit/config.json`
- **Windows**: `%APPDATA%\ctrlgit\config.json`

`CTRLGIT_CONFIG_DIR` points CtrlGit at another folder; the tokens, keys and passwords of those settings are then kept apart in the system keychain, under *CtrlGit (<the folder>)* (from 0.34: if you used the variable before, type them again once).

Beside it, `commit-messages.json` keeps the messages written in the commit box of each repository (`↑` / `↓` in the summary), those left half written too: up to 64 KB a repository and 1 MB in all. It is not part of the settings: export and import leave it out, and deleting it only forgets those messages. Several windows add to it without losing each other's messages, and a file CtrlGit cannot read, or one over its limits, is copied to `commit-messages.<date>-<time>.json.bak` before anything is written over it.

CtrlGit writes `config.json` whenever a setting changes (in Settings or in place, such as a column width) and on exit: edit it by hand while CtrlGit is closed. Every top-level key is optional and falls back to its default. A top-level key whose value CtrlGit cannot read goes back to its default (a file that is not JSON at all, every key); the original file is kept as `config.<date>-<time>.json.bak`, the ten latest copies kept, and the status bar says so. A file that is there but cannot be read is never written over. Importing settings asks first and copies `config.json` the same way. Example snippet:
```json
{
  "ctrlgit.ui.zoomFactor": 1.0,
  "ctrlgit.ui.scrollSpeed": 1.0,
  "ctrlgit.ui.theme": "dark-plus",
  "ctrlgit.ui.customTheme": { "background": "#1e1e1e", "accent": "#007acc" },
  "ctrlgit.repository.refreshIntervalSeconds": 5,
  "ctrlgit.fetch.autoIntervalMinutes": 5,
  "ctrlgit.fetch.autoPrune": true,
  "ctrlgit.toolbar.fetchAction": "fetchAll",
  "ctrlgit.sidebar.openSections": { "local": true, "tags": false, "stashes": false },
  "ctrlgit.graph.hiddenRefs": { "/path/to/repo": { "branches": ["origin/old"], "all_tags": true } },
  "ctrlgit.graph.firstParent": ["/path/to/repo"],
  "ctrlgit.ai.repositoryInstructions": { "/path/to/repo": "Keep imports sorted." },
  "ctrlgit.graph.initialLoadCommits": 1000,
  "ctrlgit.graph.showRefs": true,
  "ctrlgit.graph.refsWidth": 170,
  "ctrlgit.graph.showAuthor": true,
  "ctrlgit.graph.showDate": true,
  "ctrlgit.graph.dateFormat": "yyyy-mm-dd",
  "ctrlgit.graph.timeFormat": "24h",
  "ctrlgit.graph.showSha": true,
  "ctrlgit.graph.avatars": true,
  "ctrlgit.avatars.download": true,
  "ctrlgit.graph.branchLabelColors": true,
  "ctrlgit.diff.style": "unified",
  "ctrlgit.files.treeView": true,
  "ctrlgit.ui.materialFileIcons": true,
  "ctrlgit.ui.startupAnimation": "cinematic",
  "ctrlgit.ui.startupAnimationNext": 0,
  "ctrlgit.diff.wordWrap": false,
  "ctrlgit.markdown.mermaidDiagrams": true,
  "ctrlgit.diff.ignoreTrimWhitespace": false,
  "ctrlgit.flowDiff.collapseUnchanged": true,
  "ctrlgit.blame.enabled": true,
  "ctrlgit.blame.ignoreWhitespaceAndMoves": false,
  "ctrlgit.fileBlame.age.enabled": true,
  "ctrlgit.fileBlame.age.oldAfterDays": 730,
  "ctrlgit.conflicts.autoResolve": false,
  "ctrlgit.conflicts.fillWindow": true,
  "ctrlgit.conflicts.panesShare": 0.5,
  "ctrlgit.diff.hideSidebar": true,
  "ctrlgit.cherryPick.promptConfirmation": true,
  "ctrlgit.pull.mode": "gitConfig",
  "ctrlgit.commit.pushAfterCommit": false,
  "ctrlgit.pull.autostash": true,
  "ctrlgit.checkout.autostash": true,
  "ctrlgit.submodules.updateAfterCheckout": false,
  "ctrlgit.submodules.showStatusBadges": true,
  "ctrlgit.submodules.statusIntervalSeconds": 5,
  "ctrlgit.editor.command": "code",
  "ctrlgit.editor.fontSize": 14,
  "ctrlgit.editor.tabSize": 4,
  "ctrlgit.editor.lineEnding": "auto",
  "ctrlgit.git.inProcessReads": true,
  "ctrlgit.git.useCustomExecutable": false,
  "ctrlgit.git.executablePath": "",
  "ctrlgit.git.saveCredentials": true,
  "ctrlgit.ssh.mode": "system",
  "ctrlgit.ssh.privateKeyPath": "",
  "ctrlgit.ssh.publicKeyPath": "",
  "ctrlgit.ssh.strictHostKeyChecking": "ask",
  "ctrlgit.ssh.passphraseStorage": "ask",
  "ctrlgit.security.trustedRepositories": [],
  "ctrlgit.repo.speedupNoteDismissed": [],
  "ctrlgit.mergeTool.command": "",
  "ctrlgit.diffTool.command": "",
  "ctrlgit.confirm.hardReset": true,
  "ctrlgit.confirm.discardAll": true,
  "ctrlgit.confirm.deleteBranch": true,
  "ctrlgit.forge.ciStatus": true,
  "ctrlgit.forge.pullRequests": true,
  "ctrlgit.forge.pullRequestsAutoLoad": true,
  "ctrlgit.forge.autolinks": [{ "prefix": "ABC-", "url": "https://jira.example.com/browse/ABC-<num>" }],
  "ctrlgit.startup.reopenTabs": true,
  "ctrlgit.updates.check": true,
  "ctrlgit.discard.moveToTrash": true,
  "ctrlgit.integrations": {
    "github": { "enabled": true, "host": "github.com", "username": "", "preferred_protocol": "https", "auth": "credentialManager" },
    "gitlab": { "enabled": true, "host": "gitlab.com", "username": "", "preferred_protocol": "https" },
    "azure_devops": { "enabled": true, "host": "dev.azure.com", "username": "", "preferred_protocol": "https" },
    "bitbucket": { "enabled": true, "host": "bitbucket.org", "username": "", "preferred_protocol": "https" },
    "custom_hosts": [
      { "enabled": true, "host": "https://tfs.corp/tfs", "kind": "azureDevOpsServer",
        "collection": "DefaultCollection", "api_version": "6.0", "preferred_protocol": "https" }
    ],
    "pr_state_filter": "open",
    "pr_sidebar_limit": 25,
    "pr_include_drafts": true
  }
}
```
The four built-in accounts are the cloud services (`github`, `gitlab`, `bitbucket`, `azure_devops`; Azure DevOps takes the organization as `username`, Bitbucket the Atlassian account's email). An account signed in with **Sign in with browser** has `"auth": "credentialManager"` (GitHub, Bitbucket and Azure DevOps): its token is asked to Git Credential Manager (`git credential fill`, GCM as the only helper) and kept in memory while CtrlGit runs; without the key the account uses its token (`accessToken`). Each self-hosted server is an entry of `custom_hosts` with its `kind` (`githubEnterprise`, `gitlabSelfManaged`, `bitbucketDataCenter` or `azureDevOpsServer`) and, for Azure DevOps Server, its `collection` and the REST `api_version` *Test Connection* found. A built-in account that an older version pointed at a server of its own (GitHub Enterprise as the GitHub host, a TFS as the Azure DevOps host) becomes such an entry when the file is read. The enabled servers of `custom_hosts` also say the service of the repositories' remotes: a remote on a server's host is on that server's `kind`, told apart by the HTTPS port when two servers share a host.
`ctrlgit.startup.reopenTabs` opens the repository tabs of the last session again at startup (kept in `ctrlgit.openRepoTabs`, the one shown in `ctrlgit.lastOpenedRepo`); `false` opens only the last repository.
`ctrlgit.discard.moveToTrash` moves what a discard of files throws away (the changed and untracked files, as they are) to the system's Recycle Bin or Trash before git restores the tracked ones; `false` deletes them as git does.
`ctrlgit.updates.check` reads the latest release of CtrlGit on GitHub at most once a day (`ctrlgit.updates.lastCheck`, seconds since 1970) and keeps it in `ctrlgit.updates.latest`; a newer one is shown in the status bar, linked to its page. The request carries the github.com token CtrlGit already uses (the GitHub account of Settings, `GH_TOKEN` or `GITHUB_TOKEN`, the password CtrlGit saved for github.com, the GitHub CLI's), and none when there is none. `false` stops the daily look; *Help → Check for Updates* still looks when asked.
`ctrlgit.diffTool.command` is the diff tool of *Open in Diff Tool*, run by `git difftool` with `$LOCAL` and `$REMOTE`; empty (the default) leaves it to git's `diff.guitool` (else `merge.guitool`, `diff.tool`, `merge.tool`), else the first installed preset. `ctrlgit.forge.pullRequests` turns the pull requests (merge requests) on or off: `false` hides their section and commands and sends no request for them. `ctrlgit.forge.pullRequestsAutoLoad` reads their list when a repository opens and at each refresh; `false` reads it only when asked. In `ctrlgit.ai`, `enabled` turns every AI feature on or off, `commit_messages` and `conflicts` each one, and `ask_before_sending` (on by default) shows what goes, and to whom, before every request. Its `model` (and `conflict_model` for conflicts; empty, the same as `model`) go to the provider as they are; an empty `model` (the default) lets a CLI use its own default model, Gemini's API `gemini-flash-latest`, a custom endpoint its server's model, and OpenAI, Anthropic and Ollama ask for one. *Settings → AI Assistant* lists the models the provider offers.
`ctrlgit.forge.ciStatus` shows the CI status of the commits, branches and pull requests (GitHub checks, GitLab pipelines, Bitbucket Cloud's commit statuses and Pipelines, Bitbucket Data Center's build statuses, Azure DevOps statuses) read from the hosting service with the same tokens; `false` reads nothing. `ctrlgit.forge.autolinks` links references in commit messages to a tracker: text starting with `prefix` and followed by a number opens `url` with `<num>` replaced by the number (`#123` and `!45` link to the repository's service without a rule).
No secret is written to `config.json` (nor to its backups or to exported settings): the forge Personal Access Tokens and the AI assistant's API key typed in Settings are saved in the system's keychain (Secret Service on Linux, Keychain on macOS, Credential Manager on Windows) under the service *CtrlGit*, as `forge:<host>` (the exact server name) and `ai:<provider>`. A `token` or `api_key` left in a `config.json` of an older version is moved there at startup and removed from the file and its backups. When the keychain can't be reached, they are kept in memory for the session only, and Settings says so.
`ctrlgit.ui.theme` is one of `dark-plus` (default), `github-dark`, `one-dark`, `dracula`, `monokai`, `nord`, `gruvbox-dark`, `catppuccin-mocha`, `tokyo-night`, `solarized-dark`, `matrix`, `minghie`, `github-light`, or `custom`, `custom-2`, `custom-3` for the colors in `ctrlgit.ui.customTheme`, `ctrlgit.ui.customTheme2`, `ctrlgit.ui.customTheme3` (each may also hold a `name`; `#rrggbb` by key: `background` (the graph and other content), `chrome` (the side panels and the toolbar around it; without it, a step off `background`), `panel` (the title bar, status bar and inputs), `raised`, `hover`, `selection`, `border`, `codeBackground`, `text`, `mutedText`, `brightText`, `accent`, `info`, `success`, `warning`, `danger`, `highlight`, `conflict`, `added`, `removed`, and `lanes`: `classic`, `rainbow` or `green` for the graph's lane colors; a missing key keeps the Dark+ value). The theme does not follow the operating system's light or dark mode.

`ctrlgit.git.inProcessReads` reads the history, branches, status, commit details and diffs in process with gitoxide (`false` starts `git` for everything). CtrlGit runs the `git` found on `PATH`, or the executable in `ctrlgit.git.executablePath` when `ctrlgit.git.useCustomExecutable` is `true`. `ctrlgit.git.saveCredentials` saves the user name and password (or token) an HTTPS remote accepted in the system's keychain (Secret Service on Linux, Keychain on macOS, Credential Manager on Windows); `false` keeps them in memory while CtrlGit is open. `ctrlgit.security.trustedRepositories` lists the repositories whose own settings or hooks run commands that you chose to trust (by their `.git` folder); any other such repository asks before it opens. `ctrlgit.repo.speedupNoteDismissed` lists the repositories whose note *This repository is large: Git can be faster here* was dismissed.

`ctrlgit.ssh.mode` chooses how git reaches SSH remotes: `system` (default) changes nothing, so `core.sshCommand`, `~/.ssh/config` and a `GIT_SSH_COMMAND` already set work as with git in a terminal; `localAgent` uses the keys of the running SSH agent (on Windows the system's `C:\Windows\System32\OpenSSH\ssh.exe`, the only ssh that talks to Windows' `ssh-agent` service); `ctrlgitKey` uses the key in `ctrlgit.ssh.privateKeyPath` and only that one (`~` is the home folder; its passphrase is asked in CtrlGit's dialog). In the last two CtrlGit sets `GIT_SSH_COMMAND` for every git it starts, clones included, which wins over a repository's `core.sshCommand`, and passes `ctrlgit.ssh.strictHostKeyChecking`: `ask` (a new host is confirmed in CtrlGit's dialog), `acceptNew` (new hosts are trusted, changed keys refused) or `yes` (only hosts already in `~/.ssh/known_hosts`). The background fetch never asks: there ssh runs with `BatchMode=yes` and fails instead, unless the key's passphrase is remembered (see `passphraseStorage`). `ctrlgit.ssh.publicKeyPath` is the public key Settings shows and gives to the services. `ctrlgit.ssh.passphraseStorage` (also chosen in the dialog that asks a passphrase) says what becomes of an SSH key's passphrase — any key ssh asks about, in every mode — once typed and checked against the key: `ask` (default, nothing), `session` (kept in memory until CtrlGit closes) or `keychain` (also saved in the system's keychain, one entry per key fingerprint, checked again when read back, so it is not asked after a restart; protected there by the user's sign-in, as the tokens are). Remembered, it is given to ssh for that key only — the background fetch included, which then reaches SSH remotes with a protected key.

The external terminal is detected automatically (on Linux `$TERMINAL`, then `xdg-terminal-exec`, then common emulators such as `foot`, `gnome-terminal`, `ptyxis`, `alacritty`, `kitty`, `konsole`, `wezterm`, `xfce4-terminal` and `xterm`; Windows Terminal or `cmd.exe` on Windows, Terminal.app on macOS).

A panic writes its message and a backtrace to stderr and to `ctrlgit_crash.log` in the system temp directory (`/tmp` on Linux, `%TEMP%` on Windows), however CtrlGit was started.

CtrlGit draws with the GPU through wgpu. On Windows it uses DirectX 12, or OpenGL where the GPU has no DirectX 12 driver; the `WGPU_BACKEND` environment variable picks another graphics API (`dx12`, `vulkan` or `gl`). If the window never appears and there is no `ctrlgit_crash.log`, a graphics driver crashed: try another one with `WGPU_BACKEND`.

---

## 🤖 Developing with Claude Code

The repository ships project skills in [`.claude/skills/`](.claude/skills/) that Claude Code loads automatically:

| Skill | Use it to |
| :--- | :--- |
| [`add-git-operation`](.claude/skills/add-git-operation/SKILL.md) | Add or change a Git operation end to end (core `ops/`, parsers, UI wiring, confirmations, tests) |
| [`add-setting`](.claude/skills/add-setting/SKILL.md) | Add a persistent preference without breaking existing `config.json` files |
| [`write-tests`](.claude/skills/write-tests/SKILL.md) | Write core integration tests and headless egui end-to-end tests on throwaway repositories |
| [`run-app`](.claude/skills/run-app/SKILL.md) | Launch and debug the desktop app safely on a scratch repository |
| [`verify`](.claude/skills/verify/SKILL.md) | Check a change the way CI does before committing |
| [`release`](.claude/skills/release/SKILL.md) | Bump the version, tag and publish a release (only when asked with `/release`) |
| [`git-semantics`](.claude/skills/git-semantics/SKILL.md) | Check that an action runs git the way git and the GUIs professionals use would |
| [`feature-completeness`](.claude/skills/feature-completeness/SKILL.md) | Hold a user-facing feature to the bar: command palette, setup inside the app, prerequisites said before it fails |
| [`performance`](.claude/skills/performance/SKILL.md) | Keep frames, git processes and memory in budget on very large repositories, and measure it with the benchmarks |
| [`prossima-fase`](.claude/skills/prossima-fase/SKILL.md) | Carry on a phased plan: close the phase just done and hand the next one to a new session |
| [`project-spec`](.claude/skills/project-spec/SKILL.md) | Write or extend the specification in `docs/spec/` |
| [`windows-node`](.claude/skills/windows-node/SKILL.md) | Run the Windows suite, clippy and the release packages on a Windows machine over SSH (`scripts/win.sh`) |
| [`revisione-completa`](.claude/skills/revisione-completa/SKILL.md) | A full review of the project with all its checks, written up in `docs/reviews/` (only when asked with `/revisione-completa`) |

Invoke one explicitly with `/<skill-name>`, or just describe the task and Claude picks the matching skill.

---

## 🔒 Security

To report a vulnerability, use GitHub's private vulnerability reporting (**Security → Report a vulnerability**), never
a public issue: [SECURITY.md](SECURITY.md) says how, and which versions get fixes.

---

## 📄 License

CtrlGit is distributed under the [MIT License](LICENSE).
Copyright © 2024-2026 Matteo Dal Molin and Contributors.

Icons are from [Phosphor Icons](https://phosphoricons.com/) (MIT), bundled as
[`crates/ctrlgit-ui/assets/fonts/Phosphor.ttf`](crates/ctrlgit-ui/assets/fonts/LICENSE-Phosphor.txt).
The Init tab's `.gitignore` templates are from [github/gitignore](https://github.com/github/gitignore)
(CC0-1.0) and its licenses from [choosealicense.com](https://github.com/github/choosealicense.com)
(MIT), bundled in [`crates/ctrlgit-core/templates/`](crates/ctrlgit-core/templates/).
The file and folder icons are SVGs of [Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme)
(MIT), bundled in [`crates/ctrlgit-ui/assets/material-icons/`](crates/ctrlgit-ui/assets/material-icons/LICENSE).
The inline diff (which characters changed inside replaced lines) is ported from
[Visual Studio Code](https://github.com/microsoft/vscode)'s diff algorithm (MIT, Copyright (c) 2015 - present
Microsoft Corporation), as are the syntax colours of its Dark+ and Light+ themes:
[`crates/ctrlgit-core/licenses/LICENSE-vscode.txt`](crates/ctrlgit-core/licenses/LICENSE-vscode.txt).
The Markdown preview's Mermaid diagrams are drawn by [`merman`](https://crates.io/crates/merman-render),
which carries code translated from Mermaid and other projects; their notices, with those of every
crate in the binary, are in the `THIRD_PARTY_LICENSES.txt` each package ships.
