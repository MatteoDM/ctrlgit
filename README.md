# Gitardo

**Gitardo** is a high-performance, 100% pure Rust desktop Git client inspired by the lightweight, native-first architecture of tools like LightCraft.

Zero Electron, zero WebKit, zero Tauri, zero Node.js. Pure Rust with native GPU rendering via `egui` and `wgpu`.

---

## ⚡ Highlights & Features

- **100% Pure Rust Architecture**: Decoupled Cargo workspace separating domain logic (`gitardo-core`), GUI canvas and controls (`gitardo-ui`), and application runtime (`apps/gitardo`).
- **Hardware-Accelerated Graph Canvas**: GPU-painted commit graph with smooth bezier lane routing, commit dots, and branch/tag badge chips.
- **Multi-Select & Interactive Cherry-Pick**:
  - `Ctrl + Click` to select multiple disjoint or contiguous commits from the graph.
  - Interactive Cherry-Pick modal allowing per-commit reword (editing commit messages), pick, and skip.
- **Diff Viewer**:
  - Unified and Side-by-Side diff modes with syntax highlighting and line numbers.
  - Right inspector panel toggleable between hierarchical tree view and flat changed files list.
- **Selective Git Operations**:
  - Interactive staging, unstaging, selective discard, and stash.
- **Submodule Intelligence**:
  - Real-time submodule status tracking with green/yellow indicators showing ahead/behind and anchored commit alignment.
  - Automated recursive submodule updates when switching branches or cloning (configurable via Preferences).
- **Native File Watcher**: Instant UI updates on external Git changes via native OS notifications (`notify` crate).
- **Persistent Preferences**: Comprehensive settings dialog saving all behaviors to `~/.config/gitardo/config.json`.

---

## 📁 Workspace Architecture

```
gitardo-app/
├── Cargo.toml                    # Root Cargo workspace manifest
├── crates/
│   ├── gitardo-core/             # Git CLI execution, streaming parser, domain types, watcher
│   │   ├── src/
│   │   │   ├── config.rs         # Persistent configuration and preferences
│   │   │   ├── error.rs          # Unified error handling
│   │   │   ├── git/              # Command runner, parsers, repo discovery
│   │   │   ├── ops.rs            # Cherry-pick, stash, discard, diffs, branch, submodule
│   │   │   ├── repo.rs           # Repo state assembler
│   │   │   ├── types.rs          # Data structures for commits, refs, diffs, status
│   │   │   └── watcher.rs        # Crossbeam-threaded filesystem watcher
│   │   └── tests/                # Automated integration tests
│   └── gitardo-ui/               # egui immediate-mode desktop interface
│       └── src/
│           ├── app.rs            # eframe::App implementation
│           ├── graph/            # Lane calculation & GPU canvas painter
│           ├── inspector/        # Commit inspector, tree/flat files, diff view
│           ├── modals/           # Interactive cherry-pick & preferences dialogs
│           ├── sidebar/          # Local/remote branches, tags, stashes, submodules
│           └── theme.rs          # Modern developer dark theme palette
└── apps/
    └── gitardo/                  # Main desktop executable & asset bundling
        ├── assets/               # Application icons
        └── src/main.rs           # Native entry point
```

---

## 🚀 Building & Running

### Prerequisites
- Modern Rust toolchain (Rust 2024 edition / 1.85+)
- Linux GPU dependencies: `libx11-dev`, `libxcb1-dev`, `libxcursor-dev`, `libxrandr-dev`, `libxi-dev`, `libwayland-dev` (if building from source)

### Run in Debug Mode
```bash
cargo run -p gitardo -- /path/to/git/repository
```

### Build Optimized Release
```bash
cargo build --release -p gitardo
```
The compiled native executable will be located at `target/release/gitardo`.

---

## 🧪 Testing

Run automated tests across the workspace:
```bash
cargo test --workspace
```
