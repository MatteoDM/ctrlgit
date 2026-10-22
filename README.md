# CtrlGit

<div align="center">

**A high-performance, 100% pure Rust desktop Git client.**  
*Native hardware-accelerated rendering. Zero Electron. Zero WebKit. Zero Tauri. Zero Node.js.*

[![Rust](https://img.shields.io/badge/rust-2024%20edition-orange.svg)](https://www.rust-lang.org/)
[![GUI](https://img.shields.io/badge/GUI-egui%200.37%20%2B%20wgpu-blue.svg)](https://github.com/emilk/egui)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Tests](https://img.shields.io/badge/tests-cargo%20test%20--workspace-brightgreen.svg)]()

</div>

---

## 📖 Overview

**CtrlGit** is a native, keyboard-friendly desktop Git workbench written entirely in pure Rust. Built with [`eframe`](https://github.com/emilk/egui/tree/master/crates/eframe) and [`wgpu`](https://wgpu.rs/), CtrlGit bypasses the heavy web stacks (Electron, WebKit, Chromium) to achieve instantaneous startup, negligible memory overhead (< 60 MB RAM), and consistent 60+ FPS immediate-mode GPU rendering.

Inspired by the polished visual organization of modern tools like GitKraken and VS Code, CtrlGit delivers an intuitive commit graph, interactive visual diffs with line-level partial staging, deep stash and worktree integration, and bulletproof safety guardrails.

---

## ⚡ Highlights & Key Features

### 🎨 Hardware-Accelerated Commit Graph
- **16-Lane Color Palette**: Beautiful high-contrast palette adapted from VS Code Dark+ for crystal-clear branch tracking.
- **Topological Merge Routing**: Automatic convergence detection, curved cubic Bézier connectors, pass-through routing, and trailing empty lane trimming.
- **Dedicated Stash Lanes**: Stashes visually branch off their parent base commit via distinct dashed purple curves and hollow purple commit dots.
- **Top WIP (Working Copy) Node**: Direct real-time visual connection from actual staged, unstaged, and conflict entries to `HEAD`; Git's synthetic stash snapshot commits are filtered out of normal graph history.
- **Full-Height Column Splitters**: Drag interactive column dividers to customize widths for Commit Graph, Author, Date, and SHA with automatic persistent layout.
- **Smooth Animated Scrolling**: Click any reference or search result to trigger smooth animated navigation to the target commit.

### 🌿 Interactive Branch & Stash Chips
- **One-Click Branch Checkout**: Click any branch badge chip (local or remote) to switch branches immediately **without opening the diff viewer or hiding the graph canvas**.
- **Auto-Tracking & Fast-Forward on `origin/XXX`**:
  - If a local branch does not exist: automatically creates a local tracking branch `XXX` (`git checkout -b XXX --track origin/XXX`).
  - If a local branch already exists: checks out `XXX` and runs `git merge --ff-only origin/XXX` to cleanly align local and remote branches without merge commit clutter.
- **Interactive Stash Chips**: Dashed purple badges with hover highlight, pointing-hand cursor, and helpful tooltips.
  - **Left-Click**: Inspects the stash diff in the stage panel immediately.
  - **Right-Click**: Opens dedicated stash actions (*Apply*, *Pop*, *Branch from Stash*, *Drop*, *View Diff*).
- **Interactive Tag Badges**: Warning-yellow badges with one-click checkout.
- **Worktree Badges**: Cyan chips displaying linked worktrees with quick jump.
- **Local Branch Actions**: Right-click a local branch or drag it onto another branch to choose checkout, merge, fast-forward, or rebase actions.
- **In-place Merge Conflict Editor**: Working Changes marks conflicted files with a cyan `C`; selecting one opens side-by-side current/incoming panels with line and whole-side selection, a conflict navigator, editable output, protected manual edits, save-and-stage, external-editor actions, and confirmed merge abort.

### 📝 Diff Viewer & Selective Partial Line Staging
- **Unified & Side-by-Side (Split) Diff Modes**: Seamless switching with syntax highlighting and 5 lines of surrounding context (`-U5`).
- **Drag-to-Select Line Ranges**: Hold the left mouse button and drag across diff lines to select precise contiguous ranges (highlighted in soft blue `rgba(50, 110, 175, 0.45)`).
- **Stage & Discard Selected Changes**:
  - Context menu on selected lines: **"➕ Stage Selected Lines"** and **"🗑 Discard Selected Lines"**.
  - Floating pill actions above the selection for single-click execution.
  - Generates bidirectional unified patches applied via `git apply --cached` (for staging) or `git apply --reverse` (for discarding) directly to the working directory.
- **Hierarchical File Tree & Flat File List**: Toggle between directory tree structure and flat file list in the stage inspector, with whole-row directory expanding and collapse/expand all shortcuts.
- **Multi-Commit Selection Inspector**: `Ctrl + Click` multiple commits to view the aggregated diff and unified file impact across ranges.
- **File Blame Tab**: Line-by-line blame viewer displaying author, date, commit SHA, and quick navigation to ancestral commits.

### 📦 Comprehensive Stash Operations
- **Dedicated Stash Context Menu**: Right-click any stash commit in the graph to:
  - **📥 Apply Stash**: Applies changes to the working tree and keeps the stash in the list (`git stash apply`).
  - **🍿 Pop Stash**: Applies changes and immediately drops the stash (`git stash pop`).
  - **🌿 Branch from Stash...**: Opens a modal to create and checkout a new branch directly from the stash state (`git stash branch <name> <ref>`).
  - **🗑 Drop Stash**: Discards the stash entry safely (`git stash drop`).
  - **📄 View Stash Diff in Stage**: Loads the full patch into the inspector.
- **Working Copy & Commit Context Stashing**:
  - Quick Stash all changes (including untracked files).
  - Stash Staged changes only (`--staged`).
  - Custom Stash Modal: Prompt for custom stash messages and flag toggles.
  - Quick Pop & Apply latest stash (`stash@{0}`) from the graph context menu or toolbar.
- **Sidebar Stashes Section**: Always-visible collapsible section showing the stash count (including `0`), an empty-state hint, a `+` quick-stash action, and a clear-all control when stashes exist.

### 🛡️ Safety & Guardrails
- **Never-Automatic Force Push**: When Git rejects a push due to divergence or rebasing, CtrlGit prompts an explicit confirmation modal with:
  - **Force with Lease (Safe)** (`--force-with-lease`): Overwrites remote only if no collaborator has pushed since your last fetch.
  - **Force (--force)**: Explicit override.
  - **Cancel (Esc)**: Abort without touching the remote.
- **UTF-8 Multibyte Boundary Protection**: Safe string slicing guarantees preventing CLI logging panics when parsing non-ASCII or multibyte character output.
- **Safe Terminal Spawning**: Launches native external terminals (`kitty`, `alacritty`, `wezterm`, `gnome-terminal`, `xterm`, etc.) via detached process groups without blocking or crashing the parent UI.

### 🗂️ Workbench Layout & Navigation
- **Top Toolbar**:
  - **Integrated Commit Search**: Instant filtering by commit subject, author, or SHA directly from the top bar.
  - **Solo Branch View**: Restrict graph view to show only commits reachable from the selected branch.
  - **Fast Actions**: Undo, Fetch All, Pull, Push, Branch, Stash, and Pop stay together in a dedicated wrapped Git action bar below the main toolbar at every window width, including full screen.
  - **Configured Pull**: The primary Pull action honors the configured rebase and autostash preferences; right-click offers fast-forward-only and rebase variants.
  - **Responsive behavior**: Network operations and stash creation run in the background so the UI remains responsive while Git works.
  - **External Directory Reveal**: One-click reveal of repository root in the system file manager.
  - **Terminal Launcher**: Launches configured terminal in the repo root.
  - **Diagnostic Console Drawer**: Bottom sliding drawer showing a live, searchable log of all executed Git commands, exit codes, execution times, and stdout/stderr output.
- **Dual-Tab Left Sidebar**:
  - **Refs Tab**:
    - **Repositories**: Active repository info, quick recent-repo switcher, and group categories with lag-free category creation.
    - **Local Branches**: Checkmarked active branch, status pill, checkout, merge, rebase, drag-and-drop actions, rename, delete.
    - **Remote Branches**: Remote tracking indicators, fast-forward alignment, delete remote branch.
    - **Tags**: Version tags, checkout, push, delete.
    - **Submodules**: Ahead/behind indicators, recursive updates, commit alignment.
    - **Worktrees**: Linked worktree manager, add worktree, lock/unlock with reason, prune stale worktrees.
    - **Stashes**: Complete stash inventory with right-click actions.
    - **Conflicts**: Per-file cyan status badges; select a conflicted file to open the central three-way editor.
  - **File Explorer Tab**: Complete filesystem tree of the repository with whole-row clicking and double-click to reveal.
- **Settings & Preferences View**:
  - Dedicated full-workbench settings interface with categorized navigation (General, Git, Appearance, Keybindings, Graph, Terminal).
  - Persisted to standard OS configuration paths (`~/.config/ctrlgit/config.json`).

---

## 📁 Workspace Architecture

```
ctrlgit-app/
├── Cargo.toml                    # Root workspace configuration (Rust 2024 edition)
├── apps/
│   └── ctrlgit/                  # Main desktop entry point
│       ├── assets/               # Application icons and desktop assets
│       └── src/main.rs           # eframe native window configuration & runner
├── crates/
│   ├── ctrlgit-core/             # Headless domain logic, parsers, and Git CLI execution
│   │   ├── src/
│   │   │   ├── config.rs         # Configuration loader & persistent JSON model
│   │   │   ├── error.rs          # Unified AppError and AppResult types
│   │   │   ├── git/
│   │   │   │   ├── exec.rs       # Command runner with safe UTF-8 boundaries & logging
│   │   │   │   └── parse.rs      # Streaming parsers for log, diffs, refs, status, worktrees
│   │   │   ├── ops.rs            # Staging, partial diff patches, branch, stash, worktree ops
│   │   │   ├── repo.rs           # Repository state assembler & commit detail builder
│   │   │   ├── types.rs          # Data transfer objects (Row, Branch, Stash, Diff, FileChange)
│   │   │   └── watcher.rs        # Multi-threaded filesystem watcher (crossbeam + notify)
│   │   └── tests/                # Core unit and integration test suite (27 tests)
│   └── ctrlgit-ui/               # Immediate-mode desktop interface (egui 0.37 + wgpu)
│       └── src/
│           ├── app.rs            # Top-level CtrlGitApp, workbench layout, modals, routing
│           ├── console.rs        # Diagnostic Git command log drawer
│           ├── dialog.rs         # Safe native folder dialog launcher
│           ├── graph/
│           │   ├── canvas.rs     # GPU-painted commit graph, interactive chips & splitters
│           │   ├── lanes.rs      # Graph topology, merge convergence, and Bézier curves
│           │   └── mod.rs        # Graph view state and controls
│           ├── icons.rs          # Vector-painted Codicons (GitBranch, Stash, Tag, Sync, etc.)
│           ├── inspector/
│           │   ├── blame_view.rs # File editor and interactive blame viewer
│           │   ├── diff_view.rs  # Unified & Side-by-Side diff renderer with drag-selection
│           │   ├── file_tree.rs  # Hierarchical stage tree & flat file list
│           │   └── mod.rs        # Commit detail, multi-commit compare, stage controls
│           ├── modals/           # Interactive Cherry-Pick, Worktree, and Stash modals
│           ├── settings.rs       # Settings content, categories, shortcuts, and filter search
│           ├── sidebar/          # Dual-tab sidebar (Refs tree and File Explorer)
│           └── theme.rs          # VS Code Dark+ color palette & typography
└── docs/                         # Detailed architectural & user guides
    ├── ARCHITECTURE.md           # Deep dive into engine internals, lanes, and memory model
    └── USER_GUIDE.md             # Complete user guide and workflow tutorials
```

---

## ⌨️ Interaction & Shortcuts Matrix

| Action | Shortcut / Gesture | Context |
| :--- | :--- | :--- |
| **Search Commits** | `Ctrl + F` | Global / Toolbar |
| **Commit Staged Changes** | `Ctrl + Enter` | Stage Inspector |
| **Stage All Changes** | `Ctrl + Shift + A` | WIP Row / Stage |
| **Unstage All Changes** | `Ctrl + Shift + U` | Stage Inspector |
| **Refresh Repository** | `Ctrl + R` or `F5` | Global |
| **Toggle Diagnostic Console** | `Ctrl + \`` | Global |
| **Open Preferences** | `Ctrl + ,` | Global |
| **Select Multiple Commits** | `Ctrl + Click` | Commit Graph |
| **Select Commit Range** | `Shift + Click` | Commit Graph |
| **Checkout Branch** | Left-Click Branch Chip | Commit Graph |
| **Inspect Stash Diff** | Left-Click Stash Chip | Commit Graph |
| **Stash Actions Menu** | Right-Click Stash Chip / Node | Commit Graph |
| **Select Diff Lines** | Left Click + Drag | Diff Viewer |
| **Stage Selected Lines** | Right-Click Selection → Stage | Diff Viewer |
| **Discard Selected Lines**| Right-Click Selection → Discard | Diff Viewer |
| **Resize Columns** | Click & Drag Splitter Line | Graph / SHA / Date / Author |
| **Back Navigation** | Mouse Button 4 | Graph / Views |

---

## 🚀 Building & Running

### Prerequisites
- **Rust Toolchain**: Rust 2024 edition (version 1.85 or newer recommended).
- **Git CLI**: Git 2.30+ installed and accessible in `$PATH`.
- **Linux GPU / Windowing Dependencies** (Ubuntu / Debian):
  ```bash
  sudo apt install -y pkg-config libx11-dev libxcb1-dev libxcursor-dev libxrandr-dev libxi-dev libwayland-dev libxkbcommon-dev
  ```
  *(Fedora / RHEL: `sudo dnf install -y libX11-devel libXcursor-devel libXrandr-devel libXi-devel wayland-devel libxkbcommon-devel`)*

### Development (Debug Build)
```bash
cargo run -p ctrlgit -- /path/to/git/repository
```
*If no path is specified, CtrlGit opens the current working directory.*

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
The `CI and Release` workflow (`.github/workflows/release.yml`) runs on every push and pull request.
Binaries are built only when the tests pass on Linux, Windows and macOS.

To publish a release, bump `version` in the workspace `Cargo.toml`, commit it, then tag it:
```bash
git tag v0.2.0
git push origin v0.2.0
```
The tag must match the Cargo version, otherwise the release stops before building. The workflow publishes
a GitHub release with these archives and a `SHA256SUMS.txt`:
- `ctrlgit-vX.Y.Z-linux-x86_64.tar.gz` and `ctrlgit-vX.Y.Z-linux-aarch64.tar.gz`
- `ctrlgit-vX.Y.Z-windows-x86_64.zip`
- `ctrlgit-vX.Y.Z-macos-arm64.tar.gz` and `ctrlgit-vX.Y.Z-macos-x86_64.tar.gz` (each contains `CtrlGit.app`)

The macOS app is ad-hoc signed, not notarized. On first launch macOS may block it: right-click the app and choose *Open*.

The UI suite includes a headless end-to-end conflict-resolution test. It creates an isolated temporary Git repository, drives real pointer events through the egui editor, checks that both merge sides and the output are visible in the viewport, saves the selected result, and verifies the Git index and working tree. Run only this scenario with:
```bash
cargo test -p ctrlgit-ui --test conflict_editor_e2e
```
All Git fixtures use temporary repositories and are removed after each test; no user repository is changed.

---

## ⚙️ Configuration

CtrlGit stores user settings in standard operating system directories:
- **Linux**: `~/.config/ctrlgit/config.json`
- **macOS**: `~/Library/Application Support/ctrlgit/config.json`
- **Windows**: `%APPDATA%\ctrlgit\config.json`

Example configuration snippet:
```json
{
  "theme": "dark",
  "font_size": 13.0,
  "default_diff_mode": "split",
  "diff_context_lines": 5,
  "auto_fetch": true,
  "auto_fetch_interval_minutes": 5,
  "auto_update_submodules": true,
  "branch_label_colors": true,
  "show_author": true,
  "show_date": true,
  "show_sha": true,
  "terminal_emulator": "auto"
}
```

---

## 📄 License

CtrlGit is distributed under the [MIT License](LICENSE).
Copyright © 2024-2026 Matteo Dal Molin and Contributors.
