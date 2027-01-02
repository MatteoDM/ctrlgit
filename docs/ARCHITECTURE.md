# CtrlGit Architecture

This is the architecture page of the [specification](spec/README.md).

This document describes how **CtrlGit** is built: its crates, internal data structures and algorithms.

---

## 1. Core Design Philosophy

CtrlGit rests on four choices:
1. **Rust throughout**: no Node.js runtime, no web view, no Electron or Tauri layer. The memory allocator, mimalloc,
   is a C library compiled in; the platform's window and font libraries are reached through Rust bindings.
2. **Native GPU Acceleration**: Immediate-mode GUI rendering via [`egui 0.37`](https://github.com/emilk/egui) backed
   by [`wgpu`](https://wgpu.rs/): in the benchmarks a frame's `logic()` and `ui()` stay under 4 ms, and the
   100 000-file repository's graph is drawn 0.11–0.36 s after it is opened (quality QA15, QA16).
3. **Strict Separation of Concerns**: Headless domain logic and Git parsing (`ctrlgit-core`) are completely decoupled from UI controls and rendering (`ctrlgit-ui`).
4. **Failures contained**: a thread that must answer turns a panic into an error (`repo_work::run_caught`), the
   command log cuts text on UTF-8 boundaries, external terminals start detached (on Linux in a process group of their
   own), and the window reads every channel without blocking.

---

## 2. Workspace Layout & Crates

```
ctrlgit/
├── Cargo.toml                    # Root workspace manifest
├── apps/
│   └── ctrlgit/                  # Desktop executable
│       ├── assets/               # The logo (logo.svg) and the app icons, all made by scripts/app_icons.py
│       ├── build.rs              # Windows: the icon and version information embedded in ctrlgit.exe
│       ├── src/main.rs           # Native window, or the askpass / credential helper / diff tool launcher when git starts CtrlGit
│       ├── src/windows_window.rs # Windows: the window fitted to the screen, centered and maximized the first time, given the .exe's icons
│       ├── src/placement.rs      # The arithmetic of where it opens on Windows
│       └── tests/                # The executable as askpass and credential helper, the diff tool launcher, the startup environment
└── crates/
    ├── ctrlgit-core/             # Headless domain engine
    │   ├── src/
    │   │   ├── lib.rs            # Crate root and re-exports
    │   │   ├── ai.rs             # AI assistant: providers (CLI agents, Ollama, HTTP APIs), commit messages, conflict resolutions and their checks
    │   │   ├── ai/               # models.rs: the models a provider offers, asked of the provider
    │   │   ├── account_credentials.rs # The tokens of the accounts of Settings → Cloud & Forge Integrations, given to git over HTTPS
    │   │   ├── askpass.rs        # Questions of git and ssh (passwords, passphrases, host keys) answered in the window
    │   │   ├── autolinks.rs      # Links in commit messages: issue references and the rules of Settings
    │   │   ├── avatars.rs        # Authors' profile pictures: lookup, download and cache
    │   │   ├── bisect.rs         # git bisect: start, mark, reset, and where the search stands
    │   │   ├── ci_status.rs      # CI status of a commit (GitHub, GitLab, Bitbucket, Azure DevOps) and its bounded cache (CiCache)
    │   │   ├── commit_message.rs # The commit box's message: `commit.template`, the messages written before, their co-authors
    │   │   ├── config.rs         # Persistent settings & JSON serialization
    │   │   ├── conflict_text.rs  # Conflict markers, and conflicts with each side whole (in process)
    │   │   ├── contained.rs      # Working-tree files a repository asks to read (Markdown images, the .md files links lead to, the Markdown file itself): regular files inside it only, links followed by hand
    │   │   ├── credential_cache.rs # Credentials the remote accepted, in memory and in the system keychain
    │   │   ├── encoding.rs       # Text encodings offered by the views, and guessing one
    │   │   ├── error.rs          # AppError & AppResult error types
    │   │   ├── forge/            # create_pr.rs (a pull request through the REST APIs), proposal.rs (its title and description); their tests
    │   │   ├── forge.rs          # GitHub, GitLab, Azure DevOps, Bitbucket: a remote's service (ForgeHosts), pull / merge requests through gh, glab and the REST APIs; forge/create_pr.rs creates one through the REST APIs, forge/proposal.rs proposes its title and description (the window: modals/create_pull_request.rs)
    │   │   ├── fuzzy.rs          # Fuzzy matching for the command palette and the file search
    │   │   ├── git/
    │   │   │   ├── mod.rs        # The git layer's modules
    │   │   │   ├── discover.rs   # Finding repositories in folders, the repository a folder opens (on disk, no git), canonical paths
    │   │   │   ├── exec.rs       # Git CLI execution, environment, cancellation, the command log
    │   │   │   ├── extensions.rs # Repository extensions (`extensions.*`) CtrlGit does not know, read in process for the guard's question
    │   │   │   ├── gitdir.rs     # A repository's Git directories and the history fingerprint read from files
    │   │   │   ├── head.rs       # Whether the branch checked out has a commit: yes, no, or it could not be read
    │   │   │   ├── reftable.rs   # The branch checked out and a stopped cherry-pick or revert where references are in tables
    │   │   │   ├── inproc.rs     # In-process reads (gix): status, commit details, file diffs
    │   │   │   ├── inproc_cache.rs # Results of in-process reads that cannot change (by full object id)
    │   │   │   ├── inproc_push.rs # In-process reads of the check before a push: gitlinks the pushed commits change, submodule commits no remote has
    │   │   │   ├── inproc_walk.rs # `git rev-list <tips> --not <hidden>` in process, walked as git walks it (dates out of order too)
    │   │   │   ├── status_choice.rs # With a sparse index: the faster of the in-process status and git's, timed per repository, git judged against the files
    │   │   │   ├── untracked_walk.rs # The in-process status's walk for untracked files, gitoxide's walk on several threads
    │   │   │   ├── inproc_state.rs # In-process reads (gix) of a full refresh: log, refs, stashes
    │   │   │   ├── left_locks.rs # The lock files a git CtrlGit stopped leaves behind, removed when they are its own
    │   │   │   ├── parse.rs      # Parsers of git's output into the domain types
    │   │   │   └── submodule_url.rs # Where git really fetches a submodule from, against the URL `.gitmodules` gives
    │   │   ├── hex_diff.rs       # Hex dump diff of binary files: aligned 16-byte rows
    │   │   ├── hooks.rs          # Hooks git runs here, which each operation runs, which one stopped it
    │   │   ├── hosting/          # GitHub, GitLab, Bitbucket, Azure DevOps (cloud and self-hosted) REST clients: accounts, namespaces, repositories, creating one (create_repo.rs); sign-in with Git Credential Manager (gcm.rs)
    │   │   ├── inline_diff.rs    # Changed characters inside replaced lines (VS Code's algorithm)
    │   │   ├── interactive_rebase.rs # Interactive cherry-pick / rebase plans run as one `git rebase -i`
    │   │   ├── launch_env.rs     # macOS: the PATH and locale an app opened from the Dock lacks; Windows: git's HOME
    │   │   ├── mergetool.rs      # External 3-way merge tools: presets, command template, running one
    │   │   ├── difftool.rs       # External diff tools through `git difftool`: presets, git's diff.tool, --dir-diff; a .cmd/.bat tool started through `ctrlgit --launch-diff-tool` (quoting for cmd.exe)
    │   │   ├── ops/              # Every Git operation, one module per subject, re-exported as `ops::*`
    │   │   │   ├── mod.rs        # Shared helpers and the re-exports
    │   │   │   ├── branch.rs     # Checkout (with autostash), fast-forward, create, rename, delete
    │   │   │   ├── clone.rs      # Cloning
    │   │   │   ├── commands_ahead.rs # The commands a stopped rebase has left: what to ask, what was typed or allowed here
    │   │   │   ├── conflict.rs   # Conflicts: versions, resolving, markers left, line endings, rerere
    │   │   │   ├── diff.rs       # Diffs of the working tree, of commits and of a comparison
    │   │   │   ├── git_view.rs   # Repair Git's File Status: the index rewritten without git's caches
    │   │   │   ├── gitignore.rs  # Adding paths to .gitignore
    │   │   │   ├── grep.rs       # Search Code: git grep at a commit, streamed, with a limit
    │   │   │   ├── init.rs       # Creating a repository (Init): git init -b, files, first commit, remote, push -u
    │   │   │   ├── history.rs    # Blame, files at a revision, a file's history, the reflog, commit search
    │   │   │   ├── index.rs      # Stage, unstage, discard, assume-unchanged, skip-worktree, commit
    │   │   │   ├── lfs.rs        # Git LFS: install, track, locks, prune, pull
    │   │   │   ├── line_history.rs # The history of some lines (git log -L), streamed
    │   │   │   ├── lost.rs       # Commits nothing reaches any more (git fsck), dropped stashes
    │   │   │   ├── nested.rs     # Folders that are Git repositories of their own, not submodules: their panel, what staging one needs
    │   │   │   ├── operation.rs  # The operation in progress: continue, abort, skip; stale lock files
    │   │   │   ├── held_files.rs # The files a git apply writes, held under a second name while it runs: back when it fails halfway
    │   │   │   ├── hidden_autostash.rs # The changes git set aside for a pull, merge or rebase that then failed: back in the files, or in the list
    │   │   │   ├── partial.rs    # Actions git did in part: a checkout or submodule update with a file in use, a stash saved but not cleaned
    │   │   │   ├── patch.rs      # Patches and archives exported and applied
    │   │   │   ├── permissions.rs # The permissions git does not keep, given back to a file it writes again
    │   │   │   ├── picked_lines.rs # Hunks and selected lines staged, unstaged or discarded, in the file's own bytes
    │   │   │   ├── preview.rs    # Conflict preview of a merge or a rebase (git merge-tree --write-tree)
    │   │   │   ├── range_diff.rs # Two versions of a branch compared (git range-diff)
    │   │   │   ├── remote.rs     # Fetch, pull, push (with its lease), the remotes
    │   │   │   ├── replay.rs     # Merge, rebase, reset, cherry-pick, revert
    │   │   │   ├── restore.rs    # A file restored as a revision has it, or saved elsewhere
    │   │   │   ├── reword.rs     # Rewording a commit and rewriting the commits after it
    │   │   │   ├── set_aside.rs  # Untracked files a rebase tracks only on its way: set aside in the Git directory while it runs, put back after
    │   │   │   ├── sparse.rs     # Sparse checkout (cone folders) and shallow clones
    │   │   │   ├── speedups.rs   # Large repositories: health, commit-graph, maintenance, untracked cache; fsmonitor shown (where it is set), never proposed
    │   │   │   ├── stash.rs      # The stash
    │   │   │   ├── submodule.rs  # Submodules
    │   │   │   ├── submodule_push.rs # Before a push: the submodule commits it records that no remote of the submodule has
    │   │   │   ├── tag.rs        # Tags, their signatures, tags on remotes
    │   │   │   ├── tools.rs      # External tools: terminal and editor
    │   │   │   ├── twin_blocks.rs # A change that fits more than one place of a file: merged as git stash apply merges it
    │   │   │   ├── undo.rs       # Undo and redo of the last action that moved HEAD
    │   │   │   ├── worktree.rs   # Linked worktrees
    │   │   │   ├── working_tree_guard.rs # The one place that throws away or rewrites working-tree files (see below)
    │   │   │   ├── working_tree_preview.rs # What a guarded action would do, read without changing anything (the question's preview)
    │   │   │   └── *tests.rs     # Unit tests (tests, platform_tests, editor_name_tests, rerere_and_lfs_tests)
    │   │   ├── perf_report.rs    # The Performance Report's reads: status in process and with git status, the system, the antivirus
    │   │   ├── prefetch.rs       # Reads ahead of the click: diffs of the selected commit, details around it
    │   │   ├── whole_files.rs    # The user's files written whole or left as they were: the editor, the merge tool, exports
    │   │   ├── remote_tags.rs    # Tags published on remotes, listed after every fetch and cached
    │   │   ├── repo.rs           # State assembler, incremental refresh, history pages
    │   │   ├── secrets.rs        # Forge tokens and AI keys of Settings, in memory and in the system keychain
    │   │   ├── ssh/              # SSH mode of every git (GIT_SSH_COMMAND), key pairs made and read in process, known_hosts
    │   │   ├── templates/        # The Init tab's .gitignore and license templates, built in (index.rs written by scripts/update_templates.py)
    │   │   ├── test_http.rs      # Tests only: a web server on 127.0.0.1 that answers the REST clients (forge, hosting) from a list
    │   │   ├── text_diff.rs      # Line diffs between two texts in memory
    │   │   ├── trash.rs          # The system's Recycle Bin / Trash for discards (a folder of their own for tests)
    │   │   ├── trust.rs          # Which repositories may run their own commands (config, hooks)
    │   │   ├── trust_batch.rs    # The settings of many submodules read with one git, each file's kept apart
    │   │   ├── trust_nested.rs   # The nested repositories that run commands of their own, kept out of git's way
    │   │   ├── trust_keys.rs     # Every git, Git LFS and GCM setting, with whether it runs a command
    │   │   ├── types.rs          # Domain data models
    │   │   ├── update_check.rs   # The latest CtrlGit release on GitHub, once a day
    │   │   ├── watcher.rs        # Filesystem watcher of the Git directories, debounced
    │   │   └── worker_pool.rs    # The same read of many things, on a few threads, in order
    │   └── tests/                # Integration tests on temporary repositories
    └── ctrlgit-ui/               # Immediate-mode desktop UI
        ├── src/
        │   ├── lib.rs            # Crate root
        │   ├── app.rs            # CtrlGitApp: its state, construction, the frame (`logic`, `ui`), commit selection, job queues, action toolbar
        │   ├── app/
        │   │   ├── action_check.rs # Whether Stage, Unstage and Discard did what they said, from the refresh after them
        │   │   ├── actions.rs    # What sidebar, branch, drop and command palette actions do
        │   │   ├── bisect.rs     # Bisect: start, mark, the view kept in step, the banner
        │   │   ├── branch_tools.rs # Upstream set / unset, Clean Up Branches
        │   │   ├── ci_status.rs  # CI status: batches read on a thread, the marks' data
        │   │   ├── click_reads.rs # Reads a click asks for (rebase plan, commit message, reflog): git on a thread, the answer applied in logic()
        │   │   ├── coauthors.rs  # Co-authors of a commit, picked from the repository's authors
        │   │   ├── code_search.rs # Search Code: the grep thread and the file shown
        │   │   ├── commit_links.rs # A commit on its service, and the links of commit messages
        │   │   ├── compare_view.rs # Compare tab: virtualized diff stream, prioritized diff reads, image previews
        │   │   ├── conflict_preview.rs # Preview Conflicts: the read and the dialog
        │   │   ├── create_pull_request.rs # The Create Pull Request window's reads, push and request
        │   │   ├── conflict_opening.rs # A conflict opened in the merge tool: its versions read on a thread, the last one asked shown
        │   │   ├── commands_ahead.rs # "Run the Commands of This Rebase?", then the same Continue or Skip again
        │   │   ├── conflicts.rs  # Operations stopped on conflicts: banner, mark resolved, restart, merge tool, AI
        │   │   ├── diffs.rs      # A file's diff, contents, blame and history: read, settings, patches, drawn
        │   │   ├── dialog_runs.rs # What a dialog's answer runs, in the repository the dialog is about (`run_dialog`)
        │   │   ├── e2e_tests/    # Headless end-to-end tests, one file per topic, harness in mod.rs
        │   │   ├── external_tools.rs # The external diff tool on a file, a commit, a stash, a range or Compare, and the external merge tool, on a thread of their own
        │   │   ├── git_check.rs  # Which git is installed, read once
        │   │   ├── git_autostash.rs # The question before an action that sets the changes aside and puts them back (git's autostash)
        │   │   ├── git_view.rs   # The note on git's out-of-date view and Repair Git's File Status
        │   │   ├── graph_search.rs # Graph search (Ctrl+F) and the path filter
        │   │   ├── graph_tab.rs  # The Graph tab: the inspector and the central view
        │   │   ├── unread.rs     # The note on what could not be read, and the parts each action goes by
        │   │   ├── hidden_autostash.rs # The note about changes a stopped pull left aside: Put Them in the Stash List
        │   │   ├── half_done.rs  # A checkout stopped halfway by Cancel: Put Back, or Finish Checking Out
        │   │   ├── hooks.rs      # A hook that stopped an operation: its note in line and the retry without it, per repository
        │   │   ├── large_repo.rs # Large repositories: health read on a thread, the note, the Sparse Checkout window
        │   │   ├── latest.rs     # A reader thread that reads only the latest request
        │   │   ├── line_history.rs # History of the selected lines
        │   │   ├── markdown_view.rs # The file view's Markdown preview: opened, a file read at a commit, its links followed at the same revision and back
        │   │   ├── message_history.rs # Previous commit messages: the file, what a tab or CtrlGit closed leaves there
        │   │   ├── messages.rs   # What `logic()` does each frame: settings, timers, background threads' answers
        │   │   ├── nested_repos.rs # Folders that are repositories of their own: their row, their panel (after the trust check), open, add, stage
        │   │   ├── open_dialog.rs # The one place a dialog opens, born with its repository (`open_dialog`, `offer_modal`)
        │   │   ├── panel_widths.rs # How wide the sidebar and the inspector are drawn in a narrow window
        │   │   ├── perf_report.rs # Performance Report: measures the repository open against the 1.0 thresholds, copies the text
        │   │   ├── prompt_modal.rs # Prompt and confirmation dialogs (PromptModal, DestructiveAction)
        │   │   ├── push_refusal.rs # A refused push explained on its thread: Force Push, Push Rejected, Integrate and Replace
        │   │   ├── range_diff.rs # Range-Diff: its base and the read
        │   │   ├── ref_picker.rs # Compare tab's revision picker
        │   │   ├── reflog_view.rs # Reflog tab
        │   │   ├── refresh.rs    # Refreshes, history pages, auto-fetch, hidden refs, solo
        │   │   ├── repo_tab_bar.rs # The bar of repository tabs: whole tabs only, the others in the arrow's menu
        │   │   ├── repo_tabs.rs  # Opening, switching and closing repositories and the window
        │   │   ├── repo_view.rs  # What belongs to one repository: searches, filters, commit message, comparison
        │   │   ├── repo_windows.rs # What is on screen about one repository, and what showing another does with it
        │   │   ├── repo_work.rs  # One write at a time per repository; the local Git worker
        │   │   ├── restore_file.rs # Restore a file or files as a revision has them; save a version
        │   │   ├── shortcuts.rs  # Keyboard shortcuts
        │   │   ├── status_bar.rs # Status bar: repository, notifications, Terminal, Git Console, zoom
        │   │   ├── submodule_push.rs # Every push of the parent: the submodule check, Submodule Commits Not Pushed
        │   │   ├── submodules.rs # Edit, Discard Submodule Changes, Delete Submodule, Remove Worktree: the dialogs and their jobs
        │   │   ├── tabs.rs       # Tabs of the title bar and the bars below it
        │   │   ├── top_bar.rs    # Title bar: menus, primary tabs, Settings gear, panel toggles
        │   │   ├── update_check.rs # The daily update check and its notice
        │   │   └── working_changes.rs # Working changes: stage, discard, the commit
        │   ├── askpass_dialog.rs # The dialog that answers git's and ssh's questions
        │   ├── avatars.rs        # Authors' avatars: picture or initials
        │   ├── bisect_panel.rs   # Bisect view (replaces the graph while a bisect runs)
        │   ├── branch_menu.rs    # A local branch's menu and drag, shared by the graph and the sidebar
        │   ├── buttons.rs        # Solid, tinted and segment buttons
        │   ├── toggles.rs        # The themed Switch (settings) and CheckBox (options, lists, menus)
        │   ├── ci_marks.rs       # The ✓ / ✗ / ● / ○ marks of CI status
        │   ├── console.rs        # Live Git diagnostic command log drawer
        │   ├── dialog.rs         # Safe native dialog launcher
        │   ├── disclosure.rs     # The arrow and title that open and close a section or a folder
        │   ├── external.rs       # Opens folders, files and links with the system's program, on a thread
        │   ├── external_editor.rs # A file's menu: Edit in CtrlGit, Open in <the external editor>, Open in Diff Tool, the external merge tool
        │   ├── tool_probe.rs     # Which external tools are installed and what a command runs: looked up on a thread, cached
        │   ├── file_icons/       # File and folder icons by type (Material Icon Theme subset), glyphs of the font atlas drawn by their own rasterizer
        │   ├── fit.rs            # Text that fits: shortened names, chips, controls first
        │   ├── graph/
        │   │   ├── canvas.rs     # Graph painter, Branch / Tag column, column splitters
        │   │   ├── full_layout.rs # Rows laid out on the thread that read them (a refresh, a page), taken by the canvas
        │   │   ├── lane_store.rs # The rows' lane layouts kept compact, the rows on screen rebuilt
        │   │   ├── lanes.rs      # Topological routing, merge convergence, and Bézier curves
        │   │   └── mod.rs        # Graph view state
        │   ├── icons.rs          # Icons (bundled Phosphor icon font) and file status badges
        │   ├── keys.rs           # Every keyboard shortcut, one source for the code, the palette and Settings
        │   ├── labels.rs         # The names of the actions menus, buttons and the palette offer, written once
        │   ├── inspector/
        │   │   ├── mod.rs        # The right panel: commit details, working changes, stage controls
        │   │   ├── blame_view.rs # Interactive blame viewer and the file view
        │   │   ├── code_editor.rs # The file editor: TextEdit with line numbers, colours, word completion, save
        │   │   ├── editor_find.rs # Ctrl+F in the file editor: the views' find bar, matches, occurrences
        │   │   ├── code_view.rs  # Shared by diff and file views: wrapping, highlights, overview ruler
        │   │   ├── commit_info.rs # The selected commit's information card
        │   │   ├── conflict_merge/ # Three-way merge tool: state, ai, layout, find, render; tests/
        │   │   ├── diff_view.rs  # Unified & Side-by-Side diff renderer with drag-selection
        │   │   ├── file_tree.rs  # Stage file tree & flat file list (folders before files: TreeName, as types::natural_path_cmp sorts every list)
        │   │   ├── hex_diff.rs   # Hex dump diff viewer
        │   │   ├── history_view.rs # A file's history: its commits and the diff of the one selected
        │   │   ├── hook_note.rs  # The note of a hook that stopped an operation: which hook, its last lines, the ways on
        │   │   ├── image_diff.rs # Image diff: 2-Up, Swipe, Onion Skin
        │   │   ├── message_box.rs # The commit messages being written: the one place that empties or replaces them, keeping what the user wrote
        │   │   ├── operation_panel.rs # The conflicts panel while an operation is in progress
        │   │   ├── panel_kit.rs  # Building blocks shared by the right-hand panels
        │   │   └── word_completion.rs # Completion from the words of the text being edited
        │   ├── markdown/         # The Markdown preview: parse.rs (pulldown-cmark into blocks, on a worker), render.rs
        │   │                     # (only the blocks in view laid out, the top block kept in place), links.rs (where a link
        │   │                     # leads, schemes refused), html.rs (the README's presentational HTML read into tags and
        │   │                     # text), images.rs (the repository's images at the revision), mermaid.rs
        │   │                     # (merman → SVG → resvg texture, on a worker, its layout with a time limit)
        │   ├── modals/           # Add Worktree, the Repositories window (clone_repo.rs, hosting_browser.rs, init_repo.rs), command palette, Search Code, Range-Diff, Create Pull Request and Sparse Checkout windows
        │   │                     # (prompt/confirmation dialogs live in app/prompt_modal.rs)
        │   ├── rebase_editor.rs  # Interactive cherry-pick / rebase editor (replaces the graph while open)
        │   ├── scroll.rs         # Wheel and trackpad scrolling: notches and pixels to points, before egui sees them
        │   ├── settings/         # Settings page: mod.rs (categories, state, sidebar), widgets.rs, and
        │   │                     # general, appearance, git, large_repos, lfs, shortcuts, ai, integrations, ssh, tools (External Tools) sections
        │   ├── popup.rs          # Closing the menu or popup the code is in (Ui::close is disallowed); context menus kept by what they act on (Response::context_menu is disallowed)
        │   ├── sidebar/          # Sidebar (Git refs & file explorer); branch_tree.rs: branches as folders; keys.rs: its arrow keys
        │   ├── splash/           # Startup animation over the window: 5 seals (variants.rs), the emblem, glow meshes (paint.rs)
        │   ├── syntax.rs         # Syntax colours: grammars, token kinds, the highlighting worker
        │   ├── terminal.rs       # Integrated terminal: shells in pseudo-terminals, in a drawer
        │   ├── theme.rs          # Theme presets, derived palette, egui visuals, fonts
        │   ├── theme_picker.rs   # Settings > Appearance theme gallery and custom editor
        │   ├── toolbar.rs        # The file bars' controls: one icon, tooltip and place per action; filter fields
        │   ├── view_state.rs     # What egui keeps of a repository's view (sidebar folders, change sections), forgotten when its tab closes
        │   ├── window_state.rs   # The window's place and size between runs, in window.ron (written by the app, restored by eframe)
        │   └── worker.rs         # The answer of a thread started for one piece of work, read a frame at a time
        └── tests/                # Public-API UI tests, the merge tool's, and tests that read the sources (action names, where dialogs open, the root a dialog's action runs in, disabled reasons)
```

---

## 3. `ctrlgit-core`: The Headless Engine

### 3.1 Command Runner & Safe UTF-8 Truncation (`git/exec.rs`)
`ctrlgit-core` runs git (the one on PATH, or the one chosen in Settings) with `std::process::Command`, its output
captured through pipes. What the Git Console keeps of it is bounded:
- Multibyte Boundary Slicing: the command log keeps at most 8,000 bytes of a command's stdout and 4,000 of its stderr. Instead of raw byte indexing (which panics if split inside a multi-byte UTF-8 character), it cuts with the private `safe_truncate_str`:
  ```rust
  fn safe_truncate_str(s: &str, max_bytes: usize) -> &str {
      if s.len() <= max_bytes {
          s
      } else {
          let mut idx = max_bytes;
          while idx > 0 && !s.is_char_boundary(idx) {
              idx -= 1;
          }
          &s[..idx]
      }
  }
  ```
- Command Diagnostic Log: the last 120 commands (`MAX_LOG_ENTRIES`) are kept in a thread-safe ring buffer with command line, timestamp, execution latency in milliseconds, exit status, and the truncated stdout/stderr.
- Questions (`askpass.rs`): git never prompts on a terminal (`GIT_TERMINAL_PROMPT=0`). A command the user started gets `GIT_ASKPASS` and `SSH_ASKPASS` pointing at the CtrlGit executable, with `SSH_ASKPASS_REQUIRE=force`; started that way (`CTRLGIT_ASKPASS_SOCKET` set), `main` runs `askpass::run_as_askpass` instead of the window: it sends the question and a 256-bit token to the `AskpassServer` of the window that started git — a Unix socket in a new `0700` folder under `XDG_RUNTIME_DIR` (or the temporary directory), a loopback TCP port on Windows — and prints the answer. The UI thread shows one question at a time (`askpass_dialog.rs`). While a question waits, a thread reads a copy of its connection (`hang_up_of`): the client sends nothing after its question, so the read returns only when the client is gone — its git stopped with everything it started (*Cancel*, a time limit: the process group on Unix, the job on Windows) — and then the question is withdrawn (`AskpassRequest::withdrawn`, an atomic read): the dialog closes and says so, and one waiting behind it is never shown. An answer given after that reaches nobody and is overwritten. Nothing typed is logged, and answers are overwritten once sent. `git_exec_without_prompts` (background fetch, remote tags) and any git started on the UI thread (which would wait for itself) forbid every prompt instead: empty `GIT_ASKPASS`, `SSH_ASKPASS_REQUIRE=never`, `GCM_INTERACTIVE=never`, and on Unix a session of its own (`setsid`) so ssh can't reach a terminal.
- Session credentials (`credential_cache.rs`): every git CtrlGit starts, prompts allowed or not, also gets CtrlGit as its last `credential.helper`, added through `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_n`/`GIT_CONFIG_VALUE_n` (after any entries already there, and inherited by the git processes it starts, such as a submodule's clone) as `!'<ctrlgit>' --git-credential`. Started with that argument, `main` runs `askpass::run_as_credential_helper`, which sends git's `get`/`store`/`erase` lines to the same server with `CTRLGIT_CREDENTIAL_TOKEN` — a second token that allows only these exchanges, so the git that may not ask gets it too. The server's own threads answer them from a `CredentialCache` in memory (matched as git's `credential_match` does; an `erase` removes the entry only with the refused password), never through the UI thread, and, with `ctrlgit.git.saveCredentials` (`askpass::set_save_credentials`, set every frame like the other git switches), from the system's keychain through the `keyring` crate (`credential_cache::SystemKeychain`, service `CtrlGit`): per URL, an entry `git:<protocol>://<host>[/<path>] <user>` with the password, one `git:<protocol>://<host>[/<path>]` naming the last user (git asks without one unless the URL has it), and `git:saved` listing them for **Forget Saved Credentials** (`AskpassServer::forget_credentials`, on a thread of its own). A credential read from the keychain and stored again is not rewritten; a keychain error is logged once and leaves the memory only for the session. Every call to `SystemKeychain` (the credential helper, the saved password `forge::get_saved_forge_token` falls back to, the `secrets` thread) goes through a `BoundedKeychain`: it runs on a `ctrlgit-keychain` thread and is waited for at most 5 s (`KEYCHAIN_TIMEOUT`); one with no answer gives the keychain up until CtrlGit closes, every later call failing at once, so no reader waits on a Secret Service that never answers. `credential_cache::system_keychain_answers` (an atomic load) lets the status bar say it once (`CtrlGitApp::say_keychain_given_up`) and `secrets::status` report it to Settings. The user's helpers come first; nothing is written to CtrlGit's own files.
- Batch diff tools on Windows (`difftool.rs`): git's shell (Git for Windows' MSYS bash) starts a `.cmd` or `.bat` file through `cmd.exe` without quoting its arguments for it, so a file name with `&` ran a command. For such a tool the `difftool.ctrlgit.cmd` line starts the CtrlGit executable with `--launch-diff-tool <tool> <args…>` (`difftool::set_tool_launcher`, set by the window like the askpass program); `main` checks that argument first (the git that started it has the askpass variables, emptied) and `difftool::run_as_tool_launcher` starts the tool with `std::process::Command`, which quotes for `cmd.exe`, and returns its exit code. Without a launcher (a test binary) such a tool is refused.
- Account tokens for git (`account_credentials.rs`): the server wraps each exchange in `account_credentials::around_typed`. A `get` the typed credentials don't answer is answered with the token of the account of that server (`IntegrationsConfig::token_account_for_host`: exact host name, an enabled account with a token typed in Settings — an account signed in with GCM is GCM's, a helper of the user's) when git's protocol is the account's, with the user name of `hosting::git_username` (the one git asks with, else `x-access-token`, `oauth2`, `x-bitbucket-api-token-auth`, none for Bitbucket Data Center, `pat` for Azure). The token given back by `store` is not stored among the typed credentials (it lives in the keychain under `forge:<host>`); an `erase` of it puts it in a refused list for the session, so the next command asks the user until the token changes. The UI gives the accounts with `account_credentials::set_accounts` only when `config.integrations` differs from the ones last given (`applied_accounts`).
- Hosting services (`hosting/`): the REST clients of the eight services the Clone and Init windows and Settings work with — `HostingKind` (GitHub, GitHub Enterprise, GitLab, GitLab Self-Managed, Bitbucket, Bitbucket Data Center, Azure DevOps, Azure DevOps Server) and `HostingApi`, one account ready to send requests: its web and API bases, a `Credential` (Bearer; Basic with the account's email for a Bitbucket API token or with an empty user for an Azure PAT; an Azure token starting `eyJ` is a Microsoft Entra token, sent as Bearer) whose `Debug` never prints the secret, and for Azure the organization or collection and the `api-version`. Every request goes through `forge::curl_request_stoppable`, or `forge::curl_get_many` for a group of pages (token on curl's standard input, certificate checked, cancellable; curl's path looked up once, `forge::curl_binary`); a GitLab 401 is tried once more with `PRIVATE-TOKEN` and no redirects. An answer that is not data becomes a `HostingError` sentence naming what to check (token and scopes, URL, organization or collection, a sign-in page). Azure DevOps Server's version is found by `detect_api_version`: the server's 400 for a version too new names its latest, otherwise the older ones are tried in turn. `list_namespaces` and `list_repositories` give the first two columns of the Clone window: GitHub's account (`/user/repos` with every affiliation, so a token without `read:org` still reaches its organizations' repositories) and organizations; GitLab's own projects and every group the account is a member of (`min_access_level=10`, or gitlab.com lists all public groups), sorted by full path so a subgroup follows its parent, their projects read with `simple=true` (a fifth of the bytes; it lacks `archived`, so the archived ids come from a second `archived=true&simple=true` read, and an older server whose short form lacks `visibility` is read in full); Bitbucket's workspaces (`/user/workspaces`, `/workspaces?role=member` where missing) and a workspace's repositories grouped by project; Bitbucket Data Center's personal repositories (`~<user>`) and projects; Azure DevOps' organizations (the account's, or the profile's through `_apis/accounts`) and a server's collections, each read in one `_apis/git/repositories` request grouped by project (a server older than the account's version is asked again in the one `detect_api_version` finds). Numbered pages (GitHub, GitLab, Azure's projects) are read by `numbered_pages`: as many pages at once as it has read, from 1 to `PAGES_AT_ONCE` (1, 1, 2, 4, 8, 8…), each group by one curl process (`HostingApi::get_json_many` → `forge::curl_get_many`: `parallel`, `parallel-max` 4 and `parallel-immediate` in curl's config, each answer to a file of a private temporary folder, a refused GitLab group tried once more together with `PRIVATE-TOKEN`), so 5 000 repositories are 10 processes instead of 50 and the server answers four pages at a time; a page asked past the end is not looked at. Pages that follow a link from the previous answer (Bitbucket) are read one by one by `read_pages`. Both stop at `MAX_PAGES` (`Listing::truncated` says when it stopped there); Bitbucket's `next` link is followed only on the API it came from, so the token never goes to another host. Each `RemoteRepository` has its HTTPS and SSH URLs (empty where the server has no SSH), web page, default branch and whether it is private or archived. `config::IntegrationsConfig` keeps the four cloud accounts built in and the self-hosted servers in `custom_hosts` with their `kind`; `IntegrationsConfig::sanitize` moves a built-in account an older version pointed at a server of its own there. The tests answer from a server on 127.0.0.1 (`test_http.rs`, shared with `forge.rs`): no request leaves the machine. `bitbucket_pull_requests` lists a Bitbucket repository's pull requests for `forge` (Cloud: every state asked for, `sort=-updated_on`, `next` followed only on its API; Data Center: `start` until `isLastPage`), up to `PULL_REQUEST_LIMIT`.
- A remote's service (`forge.rs`): `parse_forge_url` takes a remote URL apart (`split_remote_url`) and asks `ForgeHosts` first — the enabled self-hosted servers of `IntegrationsConfig::custom_hosts`, each with its name, HTTP(S) port, web address and path (from `HostingApi::new`, so a pasted page keeps only the server's path). A remote on such a host is on that server's service (`ForgeProvider::from_hosting`), with the server's address as its host and, for GitLab Self-Managed and Bitbucket Data Center, the path its API names (the server's path and Data Center's `scm/` cut). Accounts of two services on one host are told apart by an HTTPS remote's port; otherwise, and for hosts no server names, the name and the URL's shape decide (`by_name_and_shape`). The servers are kept in memory (`known_forge_hosts`), replaced by `remember_forge_hosts` whenever `config::load_config_checked` or `config::save_config` runs, so the per-frame callers (`branch_menu::has_forge_remote`, the palette's context) read no file; `parse_forge_url_with` takes them explicitly for the tests. Bitbucket's pull requests go through `hosting::HostingApi` (`forge::bitbucket_api` signs it with the account of Settings, GCM's token without a window, or the keychain's password; `list_bitbucket_pull_requests` tries a refused token once more without it and says which account to add), never a curl of `forge.rs`'s own; its checkout is git alone (`refs/pull-requests/<n>/from` on Data Center; the source branch, or the fork's URL built from its `workspace/repo` after checking it, on Cloud). `forge::create_pull_request_url` builds every service's create page for *Open on Web* of the *Create Pull Request* window (`CreatePullRequestWindow::web_url`), the only way CtrlGit opens it. Bitbucket Cloud's list gives a pull request's head commit in 12 characters: `forge::complete_head_commits` completes it in process (`git::inproc::resolve_commit`, no git process) when the repository has the commit, so the pull request's CI mark and the graph's share one status.
- Creating a pull request (`forge/create_pr.rs`, `forge/proposal.rs`; the window: `modals/create_pull_request.rs` and `app/create_pull_request.rs`): REST API only, with the account of Settings, never `gh` or `glab`. `PullRequestAccess::for_remote` signs the requests as the pull request list and the CI status do (Bitbucket: `forge::bitbucket_api`; the others: `get_saved_forge_token` in a `HostingApi` of `hosting_kind`, so GitHub Enterprise, GitLab Self-Managed and Azure DevOps Server use their server's API) and notes a Git Credential Manager token. `create_pull_request(access, info, NewPullRequest)` posts through `HostingApi::post_json` — GitHub `repos/{p}/pulls` (`owner:branch` from a fork), GitLab `projects/{source}/merge_requests` (a draft is a `Draft:` title; from a fork it is created on the fork with `target_project_id`), Azure `…/_apis/git/repositories/{r}/pullrequests` (`isDraft`, api-version 6.0; not from a fork), Bitbucket Cloud `repositories/{w}/{r}/pullrequests` (`source.repository` for a fork) and Data Center `projects/{P}/repos/{r}/pull-requests` (`fromRef`/`toRef`, `draft` from 8.18) — and returns `CreatedPullRequest` (number, web page, draft as the server made it). A pull request already open for the same branches is looked up and returned with `already_open` (GitHub 422 then `pulls?head=`; GitLab 409 then `!iid`; Azure 409 TF401179 then `searchCriteria`; Data Center 409 `DuplicatePullRequestException` with `existingPullRequest`, else the open ones into the target; Bitbucket Cloud, whose answer is not documented, by a `q=` search before posting). Refusals are `CreatePullRequestError`: `NeedsAccount` (no token, 401/203, sign-in pages), `NoPermission` (403, with the scope each service needs), `BranchNotOnServer`, `NothingToPropose` (the same branch, no commits), `Failed`. `known_problem` says before sending what is known: no token; on GitLab a GCM token (no `api` scope) or a personal token whose `personal_access_tokens/self` lacks `api`; Azure's 4 000-character description limit is checked too. `propose_pull_request` proposes the title and description from `base..head` (one commit: subject and body; several: the branch name made readable and the subjects, merges left out) and the service's template, which wins over the commits (GitHub `.github`/root/`docs` and `PULL_REQUEST_TEMPLATE/`, GitLab `.gitlab/merge_request_templates/Default.md` with its `%{…}` variables, Azure `.azuredevops`/`.vsts`/`docs`/root with `branches/<target>`, Bitbucket Cloud `.bitbucket/pull_request_template.md` from the source branch); every template found is returned for a choice. `branch_publication` says from the refs alone (`repo::local_branches`, the refresh's `for-each-ref`) whether the head has no upstream, a gone one, or commits the server lacks, and its name there. Tests: `forge/create_pr_tests.rs` (server on 127.0.0.1), `tests/pull_request_proposal.rs`. The window (`CreatePullRequestWindow`) only draws and edits what it holds: `open_create_pull_request` builds the head (`BranchPublication::of` the branch the refresh read) and the bases (every remote branch of a remote `parse_forge_url` recognizes, `upstream`, the head's remote and `origin` first) from the repository state; `read_for_create_pr` reads on a thread (`read_then`) the access, `known_problem`, `propose_pull_request` and, for a branch with no upstream, `ops::push_remote`, tagged with an epoch so a reading for an older base is dropped; *Publish and Create* runs `ops::push_branch_to` through `run_git_action_async("Publish branch")`, whose answer `create_pr_published` takes from the git-action channel; the request runs on `ctrlgit-create-pull-request` with a cancel flag the window's *Cancel* sets, and its answer is a channel the window polls each frame. The base list is filtered with `fuzzy_search` only when the filter changes and drawn with `show_rows`. Tests: `app/e2e_tests/pull_request_window.rs` (a server on 127.0.0.1, a local bare repository as the push URL).
- CI status (`ci_status.rs`, `ci_marks.rs`, `app/ci_status.rs`): the views list the commits they drew (`CiMarks::drawn`: those that may be read again by themselves, then apart the passed and skipped ones, which never take their place; each list at most 64 a frame, in strings kept from frame to frame); once a frame the app asks `CiCache` which are due and reads at most 8 on the `ctrlgit-ci-status` thread, where `CiAccess::for_remote` finds how to sign the requests once a batch (`ci_token`; for Bitbucket `forge::bitbucket_api`, whose `Credential` carries the email an API token goes with). `read_ci_status_with` reads GitHub's check runs and statuses, GitLab's pipelines and Azure's statuses with curl (GitLab also each newest pipeline's `bridges`, the pipelines its trigger jobs started), and Bitbucket through `HostingApi::get_answer` (the answer whatever its status, so a rate limit, a sign-in page and a missing repository are told apart as for the others): Cloud's `commit/{sha}/statuses` following `next` on the same API, Data Center's `rest/build-status/1.0/commits/{sha}` by `start` until `isLastPage` (it lists every build of the commit on every version; the repository's `commits/{sha}/builds` only where that answers 404), at most 100 checks. `STOPPED` / `CANCELLED` are failures, `UNKNOWN` neutral. `CiCache` keeps the answers by commit, at most 2 MiB per repository (`CI_CACHE_BYTES`), owned by the app; the last 3 repositories left keep theirs, back with their tab (`OTHER_REPOSITORIES_KEPT`), and turning CI status off clears it; a running status is read again after a growing pause, one seen finishing once more after `SETTLE_PAUSE` (3 minutes: a CI in stages), a commit a tag was pushed on after `PUSHED_PAUSE` (`CiCache::pushed`, from `JobFollowUp::TagsPushed`), a failed one (a job run again on the same commit) only when the last batch carried a token (`CiCache::set_signed_in`, kept per repository), a passed one only when `CiCache::resume` is given it among the commits drawn (*Refresh CI Status*, an account changed: in Settings, where nothing is drawn, the commits drawn first once back); `CiCache::next_read` says when the app comes back (`request_repaint_after`), never while nothing drawn is due; a rate limit or a missing account pauses every read, and `unauthenticated_reads_per_hour` keeps GitHub and Bitbucket Cloud without a token within their hourly limit.
- The Repositories window (`ctrlgit-ui/src/modals/clone_repo.rs`, `Ctrl+Shift+O`): tabs *Open*, *Clone*, *Init*; `render` returns a `RepoManagementAction` (clone, open a path, browse to open, a repository created) that `app.rs` carries out, the clone on its `ctrlgit-bg-clone` thread inside `repo_work::run_caught`. The clone starts its own git, in a process group of its own on Unix and a job object on Windows, so **Cancel** stops what git started too (`git-remote-https`, ssh, `index-pack`, git-lfs) with `exec::stop_process_tree`, then removes the folder it made or empties the empty one chosen. Its Clone tab's services are `modals/hosting_browser.rs`: `Service::all` lists *Clone with URL*, the four cloud accounts and each server of `custom_hosts` (or, for a self-hosted kind without one, the form that adds one); an account not connected (`is_connected`: enabled, a token or a GCM sign-in, a server URL) shows `settings::connect_account_form`, the rows of Settings → Cloud & Forge Integrations (`account_fields`, `token_row`, the GCM sign-in, whose answer the window also takes with `settings::receive_sign_in`). A connected one lists its namespaces and the picked namespace's repositories, each request on a `ctrlgit-hosting-list` thread through `gcm::shared().call` with its own cancel flag (the namespace left is stopped; closing the window stops all) and `interactive` only within two frames of a click. Answers carry a generation and a request number, so those of a closed window or a replaced request are dropped. They go in a cache per account and namespace bounded by `CACHE_BYTES` (16 MB, estimated from the strings' capacities), evicting the least recently shown listings but never those on screen; *Refresh* forgets the account's entries and `release` (window closed, clone finished) frees the whole cache. The repositories' rows (group headings and repositories, by index) are built when the listing or the search changes (`build_rows`, fuzzy on name and full path, groups ordered by their best match) and drawn with `show_rows`, so a frame costs the rows in view; the lower part (folder, options, buttons) is measured and the lists get the rest of the window's fixed size.
- Sign-in with Git Credential Manager (`hosting/gcm.rs`): for GitHub.com, Bitbucket.org and Azure DevOps (`gcm::supports`; GitLab's GCM tokens lack `read_api`, servers use tokens), an account with `auth: credentialManager` gets its token from `git -c credential.helper= -c credential.helper=manager -c credential.useHttpPath=true credential fill` — GCM as the only helper, `protocol=https`, the host and for Azure the organization as `path` — on standard input. The git runs outside any repository with `english_messages`, a hidden console, `GIT_TERMINAL_PROMPT=0`, no askpass and without CtrlGit's own helper (`GIT_CONFIG_COUNT` removed); a sign-in leaves `GCM_INTERACTIVE` unset, so GCM opens its window and the browser, and the reads that run on their own set it to `never`. It goes through `run_stoppable_in` with `StopScope::GitOnly`: cancelling or the five-minute timeout stops git, the shell and `git-*` programs of the job (GCM) but not a browser GCM started, which `taskkill /T` or a process group would end too (on Unix only git is stopped). The console logs the command and git's errors, never its output. `CredentialManager` keeps the tokens of the session in memory by host and path, `approve`s one after the first request the service accepts, and on a 401 `reject`s it, forgets it and fills once more — only when it has the shape of a token of the API (`is_api_token`: GitHub's `gho_`/`ghu_`/`ghp_`/`github_pat_`, Azure's `eyJ` or a 52+ character PAT, a long Bitbucket token that is not an `ATBB`/`ATATT` credential): a password saved in GCM, which git still uses, is only forgotten in the session and the error says to use a Personal Access Token (`CredentialManager::call`, which every request of such an account goes through; `sign_in` is `call` with `whoami`). `HostingApi::for_account` sends a GCM token as Bearer (never with Bitbucket's email). `quiet_token` serves `forge::get_saved_forge_token` (pull requests) without a window and does not ask again for five minutes after a miss; `IntegrationsConfig::token_for_host` leaves out the typed token an account signed in with GCM keeps for **Use a token instead**. Whether GCM is installed is `git credential-manager --version`, asked once on a thread when a cloud account shows. Tests play GCM with a shell script as the credential helper (`gcm::Helper`, which also points the API at the test server): token, approve, reject and retry, a saved password left alone, Azure's organization, GCM missing, cancel.
- Init (`ops/init.rs`, `hosting/create_repo.rs`, `templates/`, the window's `modals/init_repo.rs`): `ops::initialize_repository` makes a `NewRepository` — `check_new_repository` first (`new_repository_problem`: the parent exists, the folder is neither a file nor a repository and has none of the files to write; the branch through `git check-ref-format --branch`; names that would be options), then the folder (`create_dir`, removed again if `git init` fails), `git init -b` (git < 2.28: `git init` and `symbolic-ref HEAD`), the files with `create_new` (never over a file), a first commit of those paths only (`--cleanup=whitespace`, `--allow-empty` with none), `remote add`, and `ops::push`, which sets the upstream. A step failing after `git init` returns `InitFailure { created: true }`, so the window opens the repository with the error. `new_repository_defaults` reads `init.defaultBranch`, `user.name` and `user.email` with one `git config --get-regexp` in the temporary folder. `hosting::create_repository` creates an empty repository (GitHub `user/repos` or `orgs/{org}/repos` with `auto_init` off; GitLab `projects` with `namespace_id`; Bitbucket `repositories/{workspace}/{slug}`; Bitbucket Data Center `projects/{key}/repos`; Azure `{org}/{project}/_apis/git/repositories`) and reads the answer with each service's `repository` parser; a name taken is one sentence whatever the service says it with. `creation_namespaces` is `list_namespaces` but GitLab's groups where the account is at least Developer (`min_access_level=30`) and Azure's projects of each organization or collection (`NamespaceKind::AzureProject`, id `<organization>/<project id>`). `templates` holds github/gitignore's root and `Global/` templates and choosealicense.com's licenses as `include_str!` (about 600 KB, paged in only when read), with `combined_gitignore` (`### Name ###` headings) and `LicenseTemplate::fill` (`[year]`, `[fullname]`, `[project]`, `[email]`; Apache's appendix brackets stay). The tab never runs git or the network in a frame: git's defaults (`ctrlgit-init-defaults`), the account's places (`ctrlgit-init-namespaces`, cancelled when another account is picked or the window closes) and the creation (`ctrlgit-init`: the check, the service, then `initialize_repository`, its step shown) run on threads; the folder is checked on the UI thread (a few file-system probes, `new_repository_problem`) only when it, the name or the files change; the template rows are built when the search changes and drawn with `show_rows`. The window can't be closed nor change tab while a creation runs; it returns `RepoManagementAction::Initialized`, which the app opens.
- SSH (`ssh/`): `ssh::set_ssh` takes the three settings every frame (a string comparison; only a change rebuilds the command and looks for Windows' `System32\OpenSSH\ssh.exe`) and `ssh::apply`, called by `git_command` and by the clone, which starts its own git, sets `GIT_SSH_COMMAND`: nothing in the *System* mode, the system's ssh for *Local agent*, `ssh -i '<key>' -o IdentitiesOnly=yes` for *CtrlGit's key*, each with `-o StrictHostKeyChecking=<ask|accept-new|yes>` and, for a git that may not ask (`git_exec_without_prompts`), `-o BatchMode=yes` — unless `ssh::passphrase` remembers passphrases (`ctrlgit.ssh.passphraseStorage`: `ask`, `session`, `keychain`; also chosen in the dialog, whose answer carries the choice through `AskpassRequest::answer_remembering`; applied every frame by `passphrase::set_storage`, which only on a change queues work). Any key ssh names in its question, in every mode: `key_file` reads the path (`~`, Windows' `C:\…`, Git for Windows' `/c/…`; one cut by ssh at 100 bytes only for CtrlGit's own key). `passphrase::offer` remembers what the user typed once `keys::passphrase_opens` decrypted the key with it (after the answer went to ssh); `answer_for` gives it back for that key while its file is as it was, and with `keychain`, the first time after a restart, reads it from `secrets` (entry `ssh-passphrase:<fingerprint>`) on the question's thread and keeps it only if it still opens the key, deleting it otherwise. Saving and deleting go through one thread of their own, in order (`Save` checks the passphrase again first; `DeleteAll` = `secrets::remove_prefix`). Leaving `keychain` deletes the saved copies; `session` → `keychain` saves those in memory through `Save`; `forget` (and *Forget Saved Credentials*) drops both. `on_exit` waits for that thread (`passphrase::settle`) before `secrets::flush`, then overwrites memory (`forget_session`). The askpass server answers a remembered passphrase without a dialog, and while remembering is chosen `askpass::forbid_prompts` gives the ssh of a git that may not ask `SSH_ASKPASS` with a third token, answered remembered passphrases and nothing else (`GIT_ASKPASS` stays empty), and returns `true` so `ssh::apply` leaves out `BatchMode`, which would not run askpass. Questions still go through askpass (`SSH_ASKPASS_REQUIRE=force`, and on Windows `DISPLAY=:0` when unset: Windows 10's own ssh, 8.1, runs askpass only with a `DISPLAY` and knows no `SSH_ASKPASS_REQUIRE`). `ssh::keys` makes ed25519 pairs with the `ssh-key` crate (bcrypt-pbkdf and aes256-ctr as `ssh-keygen`, no process, the passphrase never on a command line), writes the private half with `create_new` and `0600`, on Windows with `CreateFileW` and a protected access list naming only the user's SID (`O:<sid>D:P(A;;FA;;;<sid>)`, set at creation), and reads public halves and SHA256 fingerprints, from a private key too without its passphrase. `ssh::known_hosts` lists `known_hosts` and removes a host as `ssh-keygen -R` does, hashed names (`|1|salt|hash`, HMAC-SHA1) included, keeping its `@revoked` and `@cert-authority` lines and every other byte, and replacing the file by a rename (of the file a link points to, when it is one). Its folder is that of the ssh git runs (`ssh::ssh_home`): git's `HOME` (`ssh::home_dir`; on Windows `main` sets it to Git for Windows' home when that is not the profile, `launch_env::use_git_s_home_folder`), or the profile for Windows' own ssh in the local agent mode, which does not read `HOME`; the same home expands every `~` CtrlGit reads (`ssh::expand_home`). `ssh::SSH_DIR_ENV` (`CTRLGIT_SSH_DIR`) replaces that `.ssh` for what CtrlGit lists and makes, as the e2e tests do, so that no test writes in the user's own. The UI page is `settings/ssh.rs`: its threads (key check, generation, known hosts, uploads) answer through `ssh::tick`, called every frame Settings is open and, outside Settings, by `settings::receive_ssh_answers` while an answer is awaited, so a key made from an account's card is set up and added there whatever page shows, and even when Settings was left. `hosting::ssh_keys` adds a public key to an account (`HostingApi::post_json`, which returns any status for the caller to read): GitHub and GitLab `user/keys`, Bitbucket `users/{uuid}/ssh-keys`, Bitbucket Data Center `rest/ssh/1.0/keys`; a 403/404 (a token without the scope) or Azure DevOps (no API) gives `SshKeyUpload::OpenPage` with the account's keys page; a key already there is `AlreadyThere`; a 401 stays an error so `gcm::CredentialManager::call` can ask for a new token.
- Hooks that stop an operation (`hooks.rs`, `app/hooks.rs`, `inspector/hook_note.rs`): the refresh reads which hooks git runs (`hooks::active_hooks_with`, `RepoState::hooks`: one look at the hooks folder where the `core.hooksPath` read with the identity says it is; a hook's file is read only when new or changed, to name its manager). `hooks::hooks_run_by` is the one table of which hooks each operation runs; `hooks::hook_stop` names the hook that most likely stopped a failed action from git's words, the hooks there and the conflicts read after it. The UI says it in line: the operation panel's warning when something is left in progress (`InspectorState::hook_stop`), the commit's note (`commit_hook_stop`), else a note above the graph (`HookNotice`); all three belong to the repository (`RepoView`, kept for the return to its tab). *Retry without pre-rebase* / *Retry without any hooks* run the kept action again (`run_git_action_retryable`, `queue_retryable_job_in`, which write what was checked out when it failed, `Retryable::ran_on`) only while that branch and commit are checked out, inside `git::exec::without_pre_rebase` (`--no-verify` on a `git rebase` that starts) or `git::exec::without_hooks`, which adds `git::exec::no_hooks_config` (`core.hooksPath=<a folder with no hooks>` and `hook.<event>.enabled=false` for each event) to every git that thread starts.
- The repository a folder opens (`git/discover.rs`, `app.rs`, `app/repo_tabs.rs`): found on disk, with no git, so a repository's settings never run before its trust question. `find_repo_root` walks up from the folder (one `lstat` each) to the nearest one with a `.git` of its own, of any kind (one git skips or that leads nowhere then asks the trust question, never says "not a repository"); a folder in a working tree's `.git` gives that working tree, and only a folder in a submodule's or a linked worktree's Git folder asks git (`rev-parse`, stopped after 5 s), whose answer counts only when it has a `.git` of its own. `repository_to_open` gives the folder given or the one CtrlGit started in: the folder itself when it has a `.git`, else what `find_repo_root` finds. So the folder opened always has a `.git` of its own and a trust key: never a folder git takes for a working tree through another repository's settings (`core.worktree`, a subfolder of one set `core.bare`). *File > Open Repository* and a folder dropped on the window share one rule (`repository_of_folder`: a bare repository and a folder in no repository are said, not opened). At startup (`CtrlGitApp::from_context`): the folder given (`ctrlgit <folder>`, *Open in CtrlGit*), else the saved tabs and the last repository (`startup_tabs`, the ones still repositories), else, with no folder given, the repository the current folder is in, else the first screen (a folder given and not opened leaves the first screen and says why). The one chosen opens at once when it is trusted or known to run nothing this session, else after its trust check; it becomes `last_opened_repo` only in `open_at_startup`, once it opens. *Don't Open* (or `Esc`) on its question takes it from the tabs and the last repository.
- Trusting a repository (`trust.rs`, `app/repo_tabs.rs`): before CtrlGit reads a repository it has not seen this session, `trust::commands_run_by` lists what its own settings and hooks would have git run: the repository's `git config --list --show-scope --includes -z` read for the local and worktree keys that run a program, as the table of `trust_keys.rs` says (every key git, Git LFS and Git Credential Manager read, each *runs nothing*, *runs a command* — always or by a rule on its value: a `credential.helper` that is not a plain name, filters other than Git LFS's own, `protocol.*.allow` that lets `ext::` run, a boolean or a command for `core.fsmonitor` and `pager.<cmd>` —, *runs only when the user calls it* (`alias.*`, but those git calls itself), or *judged by its own check* (`core.worktree`, `hook.<name>.event`/`enabled`); `tests/trust_keys_cover_git.rs` fails on any key `git help --config` prints that the table does not classify; the keys git does not print are kept by hand), the executable hooks of its hooks folder (those `git lfs install` writes, exactly, do not count), and the same for every submodule git takes for one: a folder inside the working tree that `.gitmodules` lists or the index records as a gitlink, with its `.git` there, and every Git folder under `modules/` of the Git folder (and of a linked worktree's own), checked out or not, since a fetch goes into it; 16 levels deep, at most 1000 repositories, each `git config` stopped after 10 s (a FIFO the settings include waits for good), a longer list in proportion; a submodule that can't be read counts. `alias.*` counts when `help.autoCorrect` (the user's own too) runs git's guess, and a `core.hooksPath` the user set to a relative path is a folder of the working tree, whose hooks are the repository's. A repository is read only through a `.git` git takes: one git skips (an empty folder, a `HEAD` git does not take) or one closed by its permissions is said not read, which asks. A repository is trusted by its shared Git folder, canonical (`trust_key`; a linked worktree by its own Git folder when a `config.worktree`, its own or the main one's, has settings), saved in `ctrlgit.security.trustedRepositories`. The submodules are read a level at a time, with one git for a level (0.34 plan, phase 7: 600 submodules took 602 processes, 9.5 s on the Windows node): `trust_batch.rs` gives `git config --file - --list --includes --show-origin -z` one `[include]` per configuration file, each between two markers of its own, counts a marker only when its origin is the standard input, and adds the user's settings as the repository's own list has them (two more git, whatever the submodules, when those have conditional includes). A submodule whose settings git may read differently alone is asked alone, with a git of its own, 8 at a time (`worker_pool.rs`): one whose settings or `.gitmodules` may name other files (`[include]`, `[includeIf …]`: a path the repository chooses is never opened by the git that reads the others, `/dev/stdout` took back what it had written) or whose `.git` is a link (`/proc/self/cwd/…` is another folder for a git started elsewhere), a repository format or extension that changes the read, a `core.bare` or `extensions.preciousObjects` that is no boolean, a `core.worktree` with no value, a `config.worktree`, a linked worktree, a file git stops on (nothing is taken from a git that did not end well: the others of its list are asked again without that file), and all of them when the user's conditional includes set something the check judges. `repo_trust__submodules_asked_together_give_what_each_gives_alone` compares both ways (`commands_run_by_asked_one_by_one`) on every case it builds. The check runs git, so it never runs on the UI thread: `start_trust_check` runs it on `ctrlgit-trust-check` and counts it in `reads_pending`; the repository that is open stays on screen (at startup, the empty window) until `take_trust_check`, read every frame, opens the new one — through `open_at_startup` when it was the startup repository — or shows *Trust This Repository?*. An answer lost (`worker::answer_or`) asks too. Asking for another repository first drops the pending check, whose answer then opens nothing. A repository found to run nothing is remembered for the session (`trust_checked`, by its folder and its own Git folder, `trust::check_key`: another folder whose `.git` names the same Git folder has submodules of its own).
- Settings secrets (`secrets.rs`): the forge tokens (`ForgeAccountConfig::token`) and the AI key (`AiConfig::api_key`) are `skip_serializing` — read from old files only. `config::parse_config` fills them from a process-wide `SecretStore` and `save_config` hands them back to it; the store keeps them by keychain entry (`forge:<forge_host_name>`, `ai:<provider>`, and `settings:saved` listing them) and one `ctrlgit-secrets` thread reads the keychain at startup (`secrets::use_keychain`: `main` gives it the system keychain and tests one in memory, so no test reaches the real one) and writes only what changed, 400 ms after the last change; `on_exit` flushes it. A config file that still holds secrets is migrated (`secrets::migrate`): once the keychain has them, `config::remove_secrets_from_files` strips them from `config.json` and its `.bak` copies. A keychain error, or no answer within 5 s, leaves the memory only for the session (`secrets::status`, shown in Settings). Every load of the config waits for that read but the window's first one (`config::load_config_checked_without_waiting`): it goes on without the secrets, marked `secrets_pending` (a save then leaves the keychain alone, its empty fields being no answer), and `config::fill_pending_secrets` fills them on the first frame after the read, so a keychain that does not answer never holds the first frame; the forge reads load the config on their own threads and wait there.
- The commit box's message (`commit_message.rs`, `app/message_history.rs`): `commit.template` and the comment character are read with the identity (`Identity::commit_template`, one file read when configured, up to 64 KB), and the box starts from the template when empty. The messages written are a `MessageHistory` (`commit-messages.json` beside `config.json`, per repository, 64 KB each and 1 MB in all), read once at startup into `InspectorState::message_history`, recorded by `commit_staged` before git runs, and by whatever takes the place of a message being written or closes its field (`inspector/message_box.rs`, the one file that empties or replaces the message fields, held by `tests/written_texts.rs`), and written by one `commit-message-history` thread that saves only the newest copy waiting. A test not isolated in its own config folder never writes it. The co-authors offered (`commit_message::repository_authors`, `app/coauthors.rs`) come from one `git log --branches --remotes --max-count=5000 --format=%aN%x09%aE` on a thread, the first time the box's person menu (or the palette's *Add Co-Author*) opens in a repository, kept in `InspectorState::coauthors`; `with_trailer` adds the trailer to the description's trailer block.
- The window's state (`apps/ctrlgit/src/main.rs`, `ctrlgit-ui/src/window_state.rs`): with eframe's `persistence` feature, eframe restores the window's normal size and position, maximized and fullscreen from `window.ron` beside `config.json`, brought back onto the monitors there are (Windows, macOS). eframe does not save it (`persist_window: false`): it would save the size at egui's zoom but restores it at zoom 1, before the app sets its zoom; keep for a maximized window the normal geometry it saw at creation or at its last unmaximized save; save a window closed minimized as 0 x 0 at -32000; and, its value differing from a corrected one, rewrite the file every 30 s. `WindowState` writes it instead from `CtrlGitApp::save` (on exit and every 30 s, eframe's storage writing the file only when the value changed): the size at zoom 1, and its own normal geometry, the one restored or the centered one of a first launch on Windows, then the last one seen unmaximized in the frame's `ViewportInfo` (not the frame the zoom changes on; a maximized window moved to another monitor takes it along; a minimized one changes nothing). macOS: egui reads the maximized state only at creation, so the frame is saved as it is, zoomed or not. `persist_egui_memory` is off, so egui's own memory is never written. `main` tells a restored window apart by the fullscreen flag eframe sets on its builder only then (`was_restored`). The first time, the window opens maximized: on Windows `windows_window::prepare` centers it, then maximizes it still hidden and cloaked, so restoring it down gives the centered window; on Linux it is also asked once the window is shown (X11 window managers ignore a hidden window's request).

### 3.2 In-Process Reads (`git/inproc.rs`)
Starting a `git` process has a fixed cost, much higher on Windows machines whose antivirus
inspects every process start. The reads behind a click run
inside CtrlGit with [gitoxide (`gix`)](https://github.com/GitoxideLabs/gitoxide) instead:
- `get_commit_detail` (selecting a commit: message, people, dates, changed files, a stash's
  untracked files).
- `get_file_diff` between two commits (`DiffSource::Commit` and `DiffSource::Compare`) and
  `get_compare_file_diff`, and of the working tree (`Staged`, `Unstaged`, `Worktree` and
  untracked files), reading the working-tree side through git's conversions (`autocrlf`, `eol`,
  clean filters).
- `working_status`, the `git status --porcelain=v1 -z` of every refresh (`status_porcelain`). The
  untracked files are found by `git/untracked_walk.rs` beside gitoxide's status (which then walks
  nothing): gitoxide's own walk (`gix_dir::walk`) reads one folder at a time, and on Windows listing
  the folders is most of a status (on the 100 000-file repository the read was 1.64–1.71 ×
  `git status`, now 1.04–1.16 ×: quality QA17). The same walk runs on several threads, each from a folder of a
  shared queue, a thread per processor (at most 16; none started when the index has no folder big
  enough to hand over, as in a small submodule), a thread handing the tracked folders it meets to
  one that waits for work: only folders of 64 tracked files or more, at most 256 walks below the
  root, since each costs a dozen looks at the disk (gitoxide's check of its path, whether the
  working tree is a repository). A thread the system refuses, or a walk that fails, sends the status
  to git, and the error is the first failure, not the "Interrupted" of the walks it stopped. Only tracked folders are
  handed over and only when the walk holds no entry back for collapsing, so what it lists is one
  walk's. Tested by `tests/inproc_vs_cli.rs`
  (`repo_refresh__untracked_files_walked_on_several_threads_are_the_ones_git_lists`); measured by
  `tests/bench_status_parts.rs`. With
  a sparse index (`index.sparse`), `git/status_choice.rs` times it and `git status` (which reads
  only the cone) per repository and uses the faster, timing the other again every 20 reads
  (`PROBE_EVERY`; 32 repositories remembered): a fixed threshold can't know the machine. Every
  read that times git is a sandwich, in process → `git status` → in process: when the two
  in-process reads agree and git differs, git's untracked cache is out of date, git is not used
  there until two sandwiches in a row agree, the read shown is the in-process one, and
  `WorkingState::git_view_out_of_date` puts a note above the graph whose *Repair Git's File Status*
  (`ops::refresh_git_view`) rewrites the index without git's caches. Tested in
  `tests/status_choice.rs` and `tests/refresh_git_view.rs`. Every git CtrlGit starts in a
  repository runs with `core.fsmonitor=false` (`exec::ignore_fsmonitor` in `git_command`, and the clone; not `git
  config`, which would read it back as the user's value), `status` and `commit` included: git looks at the files, as the
  in-process read does, so a change the monitor missed is never invisible to an action, and the
  monitor plays no part in choosing the status reader (`tests/fsmonitor_missed_change.rs`). The same commands get
  `log.showSignature=false` (`exec::no_signatures_in_logs`): with it on, `git log` and `git show` print the check of
  each signature before the format asked for, which would read as the commit's message
  (`tests/log_show_signature.rs`).
  A git run in a folder with no `.git` of its own (or its `-C` folder) also gets
  `safe.bareRepository=explicit` (`exec::refuse_hidden_bare_repositories`, one probe per git
  started; everywhere inside `exec::refusing_bare_repositories`), so a bare repository's files
  found by looking up are refused; not in a working tree, where the `-c` would reach the user's
  hooks (`tests/hidden_bare_repository.rs`). `main` removes `GIT_DIR` and the other variables
  that move the repository before any thread starts (`launch_env::REPOSITORY_VARIABLES`,
  `tests/repository_environment.rs`).
- The configuration `ops::repo_health` reads when a repository opens (`speedup_config`: the
  speed-ups of large repositories, sparse checkout, promisor remotes), compared with `git config
  --get-regexp` in `tests/speedups.rs`; a string key set without a value is left to git.
- What opening a conflict reads: its index stages (`ls-files --unmerged`), the three versions
  (`show :N:path`) and the side labels (`rev-parse --short`, `symbolic-ref --short HEAD`,
  `for-each-ref --points-at`), also used by the refresh's operation details.
- Every read of a full refresh, in `git/inproc_state.rs`: the graph's `git log` (git's default
  order: committer date, ties in arrival order; `--first-parent` too, `LogWalk::start_with`),
  `for-each-ref` with upstreams and
  ahead/behind, `stash list`, remotes, identity, bisect refs, and
  `worktree list` when there are no linked worktrees. A refresh after an operation in an ordinary
  repository starts no `git` process (`refresh_ops.rs` checks it).
- Never, though gitoxide opens the repository (`inproc::only_git_reads`): the references, and what depends on them, where
  they are in a reftable (`extensions.refStorage`), as it finds none and says there is none; the configuration and the
  index are still read in process there. And everything in a linked worktree whose `includeIf "gitdir:…"` it takes
  otherwise than git. The index gitoxide keeps is used only while its file is the same (`inproc::index_of`).
- **A read that fails is not an empty answer.** Each part of a full refresh gives what it read or why it could not
  (`src/unread.rs`), listed in `RepoState::unread`; the window puts back what it showed of it
  (`RepoState::keep_what_was_read`) before it decides anything on the new state. A tick that can't read the status leaves the
  list as it was (`WorkingSnapshot::unread`). `tests/unread_reads.rs` counts the reads whose failure is dropped.
- Where each submodule is (`inproc_state::submodule_position`, for the sidebar's `1↑ 2↓`): its HEAD and the commits
  ahead and behind the one recorded, `git -C <path> rev-parse --verify HEAD` and `git rev-list --left-right --count`,
  read only for a submodule that moved or is in conflict, a few at a time (`worker_pool::map`, 8 threads). Left to
  git: a `.git` git does not take, reftable and SHA-256, shallow clones, grafts, replace refs, and a commit missing from
  a partial clone, which git may fetch. Compared in `tests/inproc_vs_cli.rs`
  (`submodule_status__the_position_of_a_submodule_matches_git`).
- Which gitlinks moved, in the status (`inproc::gitlinks_moved`): the commit of each gitlink of the index, declared in
  `.gitmodules` or not, against the HEAD of its folder's repository, as git's `ce_compare_gitlink`. gitoxide's own look
  at the submodules is off: it reads `.gitmodules` again for each of them and opens their repository through the `../..`
  of the `.git` file, which in a deep folder is longer than Windows allows and sent every refresh there to `git status`.
  Left to git, the whole status: a submodule whose branch is a symbolic ref, whose `HEAD` is not written as git writes
  it, or whose configuration git may refuse or names a format gitoxide does not read.
- What a new pull request is proposed from (`forge::propose_pull_request`, one configuration
  check): the commits of `base..head` (`inproc_state::range_commits`, `git log -z
  --encoding=UTF-8 --format=%H%x1f%P%x1f%s%x1f%b`, at most 1 001 of them, ordered afterwards from
  their parents alone so the order is the same whichever read gave them; a commit in ISO-8859-1
  is decoded as git decodes it, a byte per character (`git::commit_text`); shallow clones,
  grafts, replace refs and commits in any other encoding are left to git), the folders where templates live
  (`inproc_state::tree_entries`, `git ls-tree -z --full-tree`, one command for the root and one
  for the other folders; a submodule asked as a folder lists itself, as git does) and the
  templates' text (`blob_texts`, `git cat-file --batch`).
- The check before a push (`ops::unpushed_submodules`, only when a push is asked), in `git/inproc_push.rs`: `push.recurseSubmodules` / `submodule.recurse`
  (`git config --get-regexp`), the remote the push goes to (`ops::push_remote`'s `git config` and
  `git remote`), the gitlinks the pushed commits change (`git log -c --raw --root --full-history
  <tip> --not --remotes=<remote>` and `git ls-tree <tip>`; only the folders a commit changes against every
  parent are read) with the names the `.gitmodules` of those commits give them (`git config --blob`), and in each submodule
  the commits no remote-tracking branch reaches (`git rev-list --all --not --remotes`) with the
  branches that hold them (`git for-each-ref --contains`); then, for each submodule with commits
  to push and no `push.recurseSubmodules` / `submodule.recurse` of its own, the same reads in it
  against its own submodules, down to 16 levels (`DEEPEST_LEVEL`; git's `on-demand` goes below a submodule
  only when that submodule's own setting says so). Shallow clones, grafts, replace refs, a
  remote named like a pattern, a submodule with linked worktrees, and more than 20 000 commits to
  push (`MAX_WALKED`: a first push to an empty remote, or one never fetched, where git reads only the
  paths some `.gitmodules` of those commits declares, and nothing when no submodule ever was) are left to git
  (`tests/submodule_push.rs` compares both on every case it builds, and on a real repository with
  `CTRLGIT_COMPARE_REPO` and `--ignored`).
- Every walk of these reads that hides commits (`<tips> --not <hidden>`: ahead/behind, the
  commits a push sends and those a submodule's remotes lack, the commits only the upstream has,
  a pull request's range) goes through `git/inproc_walk.rs`, which walks as `git rev-list` does
  (`limit_list`: newest first by committer date, ties in arrival order, uninteresting marked
  through every commit already read, five commits more once only uninteresting ones are
  queued), so it gives git's commits, in git's order, when dates are out of order (a clock behind;
  code review of 2026-11-25, M27), and stops where git stops instead of reaching the oldest
  hidden tip. Ahead/behind is git's `%(upstream:track)`, one walk `tip...upstream` hidden by
  their merge bases (gix's `merge_bases_many`) with the left side marked
  (`inproc_walk::ahead_behind`, as `stat_branch_pair`): two walks `tip --not upstream` and back
  differ from it on skewed histories. gix's `rev_walk(..).with_hidden(..)` is not used: its frontier paint
  (`compute_hidden_frontier` in `gix-traverse` 0.64) counts as the visible side's a commit dated
  after the hidden commits above it. `the_commits_and_their_order_are_git_revlists_whatever_the_dates`
  compares both on random histories with dates out of order, with and without a commit-graph.
- Whether the branch checked out was rewritten here after it was pushed (`ops::rewritten_here`,
  `inproc_push::rewritten_here`), read by the full refresh only while the branch is behind its
  upstream, for the toolbar's *Force Push ↑N*: the commits only the upstream has (at most 200,
  each the user's, else it stops), then the newest 5 000 entries of the branch's reflog
  (`REFLOG_LOOKED`), newest first, until it finds the upstream's tip (not there: nothing, rather than a walk from every state of the branch, which
  gix paints down to the oldest one).
  It has no `git` counterpart in the refresh: with in-process reads off, or a push that does not
  go to the upstream (a push remote of its own, a push refspec, a mirror), nothing is read and a
  refused push explains itself with git (`ops::explain_push_refusal`, the same answer:
  `tests/test_push_ops.rs` compares them).

Their output matches the `git` commands they replace (`show -s`, `diff-tree -r --name-status`,
`diff -U5 --no-ext-diff --submodule=short`) in everything the app shows or uses, so parsers and
the UI don't change. For a diff that is everything from the first hunk on, and whether a
`--- /dev/null` line marks a new file; of the header lines before it (`diff --git`, modes, `index`,
the `---`/`+++` paths), skipped by the diff view (`parse_diff`), the patch of selected
lines (`ops/picked_lines.rs`) reads only the modes, so the others only look like git's (ids cut to 7 digits, paths not
quoted) and options that change only them (`diff.noprefix`, `core.abbrev`, ...) are ignored.
Diffs use git's algorithm from `diff.algorithm` (Myers, minimal or histogram) with its indent
heuristic (`diff.indentHeuristic`), git's hunk headers and function names (cut at 80 bytes and at
the first invalid UTF-8 byte, like git), `diff.suppressBlankEmpty`, binary detection and `-diff`
attributes. Whatever is not reproduced faithfully (`patience`, which gitoxide would quietly
replace with histogram, a named diff driver such as `diff=cpp`, external diff drivers, textconv,
`diff.interHunkContext`, commit encodings other than UTF-8 and ISO-8859-1 (the graph's walk has git convert those commits alone, `git log --no-walk --stdin --encoding=UTF-8`, and goes on in process; a commit's details and a range go to git whole), a `working-tree-encoding` gitoxide cannot convert as git does (a name it does not know, `UTF-16` without a byte-order mark, and on Windows and macOS any encoding past `UTF-16` and `ISO-8859-1`: gitoxide's tables, on for Linux only in `crates/ctrlgit-core/Cargo.toml`, are glibc's, and those systems' iconv converts some bytes otherwise), type changes, mode-only changes, staged
renames, a renamed file's diff (`git diff -M -- <old> <new>`, never cached), conflicts' combined diffs, a sparse index (except for the status, which expands its folders in memory into `skip-worktree` files, as git's `ensure_full_index` does), and for the status a `skip-worktree` file of a sparse checkout found on disk (git clears its bit and compares it; the other `skip-worktree` entries are read in process, skipped as git skips them: tested in `tests/large_repos.rs` and `tests/inproc_vs_cli.rs`; gitoxide's walk takes a folder whose entries, two or more, are all `skip-worktree` for one a sparse checkout leaves out and lists none of its untracked files, which git lists, so one of its entries is marked `UPTODATE` in a copy of the index in memory, and such a folder that is a file on disk now goes to git: `entries_to_walk_skip_worktree_folders`, tested in `tests/discard_invariants.rs`; when untracked files are listed, each `assume-unchanged` entry is marked `skip-worktree` in its place in that copy (`index_to_walk`), because gix-dir 0.32 and 0.33 take the kind of an `ASSUME_VALID` entry from the index without looking at the disk, where git's walk looks: a file marked so that is a folder now was not walked and its untracked files had no row, and with `core.ignoreCase` a link put where the folder of such a file was was walked through, to a folder anywhere, where git lists the link; gitoxide compares neither flag with the disk, and its walk looks at the disk for a `skip-worktree` entry, so the list is git's with no probe per file. The folders passed over count those entries too, and with `core.ignoreCase` no folder entry is marked `UPTODATE`, since gitoxide's walk then looks at the disk for every folder; an `assume-unchanged` `.gitignore` that is not a file on disk sends the read to git (`assumed_ignore_files_on_disk`: gitoxide reads a `skip-worktree` one from the index, git does not read an `assume-unchanged` one), and an untracked row whose path is an `assume-unchanged` entry is dropped, as git lists none (`without_assumed_paths`)), shallow clones, replace refs, CRLF already
in the index under `autocrlf`) returns an error and the caller runs `git` as before. `CTRLGIT_NO_INPROC=1` or
turning off the `ctrlgit.git.inProcessReads` setting forces `git` everywhere: callers check
`inproc::enabled()`, and every read declines on its own when it is off (`open` /
`require_enabled`), so a forgotten check still runs `git`. The repository is opened once and
opened again when its, the user's or the system's configuration file changes, or another `git` is
chosen in Settings (`config_stamp`, which also keys `inproc_cache`). The reads that answer one
request (a conflict's versions and side labels, a diff with its cache lookups, a refresh) look at
those files once, at their first read (`config_checked_once`). gitoxide finds the system
configuration of the `git` on PATH; for a `git` chosen in Settings the reader asks it for its
system-wide files (`git config --show-scope`, once per choice) and opens the repository with them
(`open_with_system_files`: `system_config_path`, and `git_installation_config_path` for a second
one). If that `git` reads more than two system files, or the files gitoxide loaded differ from its
list, every read declines and that `git` answers. Writes still use `git`: local ones on the
repository's `ctrlgit-local-git` worker, network and long ones on a `ctrlgit-git-action` thread
(section 5, item 8).

`tests/inproc_vs_cli.rs` checks both paths give the same result on every commit and changed file
of fixture repositories, under every diff option above (diffs compared on what the app uses,
`observable`), and the same status, working-tree diffs,
log order and refresh reads. Run with `--ignored` and `CTRLGIT_COMPARE_REPO=<path>` it compares a
real history (`CTRLGIT_COMPARE_LIMIT` commits): any diff that differs from git's fails it, and the
diffs left to git are counted by reason. `tests/inproc_setting.rs` checks that with the setting
off every read runs its `git` command and gives the same result, and that a chosen `git` with
another system configuration gets its own results.

### 3.3 Parsers (`git/parse.rs`)
The parsers read git's machine formats (records separated by NUL, fields by `\x1f`, porcelain output) into owned
domain types (`String` fields, nothing borrowed from git's output), so names with spaces or newlines in commits, refs,
stashes and status are read right. Worktree paths come from `git worktree list --porcelain -z` from Git 2.36
(`repo::worktree_list_with_git`); an older git has no `-z`, and a path with a line break is misread there (spaces at
its ends are kept, the value never trimmed).
- **`parse_log`**: reads `git log -z --format=LOG_FORMAT` (records by NUL, fields by `%x1f`) into `Commit` values, the
  description cut to a preview.
- **`parse_diff_stat`**: Parses `--name-status -z` outputs into `FileChange` structs.
- **`parse_status`**: Parses `git status --porcelain=v1 -z` into a `WorkingState`: staged, unstaged (untracked files
  among them, status `?`) and conflicts.
- **`parse_stashes`**: Extracts stash reference (`stash@{N}`), commit hash, parent hash, subject message, and timestamp.
- **`parse_worktrees`**: Parses `git worktree list --porcelain`, with `-z` or without, into `Worktree` records with branch, path, and lock indicators.

### 3.4 Staging, Unstaging and Discarding Lines (`ops/picked_lines.rs`)
The window passes what was picked and the diff it shows (`PickedLines`), never a patch: the text on screen has no
permissions, may not be the file's bytes, and may be old.
1. `read_shown_diff` gives the diff to show, the bytes git gave when the text is not them (a file that is not UTF-8, or
   read in another encoding), and why its lines are off when they are not the file's (`textconv`, a file that became a
   link, an encoding that moves the lines).
2. At the click, on the job's thread, `apply_picked_lines` reads the change again in the file's bytes
   (`diff_for_lines`: in process when it can, without `textconv`, 5 lines of context) and finds the lines picked in it
   (`find_again`): the same bytes at the same place of the version the action leaves alone, which must be the blob named
   in the `index` line of the diff shown (or at the same places of both, when only that one changed). Not there: refused, and the window reads the diff again.
3. `patch_of` writes the patch of those lines alone, applied forward whatever the action. A run of removed lines and the
   added lines after it is walked in the rows the side-by-side view shows (`DiffSelectionState::rows_of_hunk`), or as
   `inline_block_diff` pairs them, so what is staged of a row lands where the row is.
4. `own_apply` has the options of every `git apply` of a patch CtrlGit makes: `--whitespace=nowarn
   --no-ignore-whitespace`, over the user's `apply.*`. `tests/patches_keep_their_bytes.rs` reads the sources and fails on
   a `git apply` without them, or on a patch written elsewhere; a user's patch file is applied with the user's settings.

---

## 4. `ctrlgit-ui`: Immediate-Mode UI Architecture

### 4.1 Topology & Graph Lane Routing Engine (`graph/lanes.rs`)
The commit graph uses a multi-lane routing algorithm:
- **`GraphLayout` State**: Tracks active columns in `lanes: Vec<Option<String>>` and per-branch color indices in `colors: Vec<usize>`.
- **Decoupled Color Index**: Color counters increment per branch fork rather than being locked to column indices, ensuring branch colors remain consistent down the graph.
- **Convergence Detection**: For each commit, the algorithm scans all active lanes. Any lane waiting for the current commit's hash generates a top Bézier merge line leading into the commit's column.
- **Trailing Lane Trimming**: Empty trailing lanes are popped immediately to keep the graph compact.
- **Stashes**: Branch solely off their base commit (parent 0) and are rendered with dashed purple curves.
- **WIP Row**: Anchored at the top, generating connection lines down to the current `HEAD` commit.
- **Compact storage** (`graph/lane_store.rs`): a row's layout lists every open lane, and a large
  history keeps hundreds open, nearly all of them going straight on as in the row above.
  `LaneStore` keeps each row as the difference from what the row above predicts (its lanes going
  straight on), with the bottom of the row above kept whole every 128 rows. The canvas asks it for the rows in view (`prepare`, then `get`),
  rebuilt from the nearest such checkpoint with a margin, into buffers it reuses. When a row is
  stored, its encoding is checked against its layout (`gives`, with the predictions the view
  will make from the same lines, and the row's explicit lines counted as the view counts them);
  one that would not come back the same is stored whole, so what is drawn is always what
  `GraphLayout` made. Rows are laid out and stored one at a time (`GraphLanes::lay_out_each`,
  `extend_each`), never a whole history's layouts at once.
- **Laid out where the rows are read** (`graph/full_layout.rs`): a full refresh (refs moved, or a
  page that answered `Reload`) has every row laid out again, which on a large history is too
  long for a frame. The refresh's thread lays them out after reading them (`FullLayout::of`) and sends the
  layout with the state; `update_cache` takes it (`layout_ahead`) only when it is of the very rows
  it draws (`Rows::are_those`: each the same one in memory) and its `LayoutInputs`
  — the repository, HEAD, the path filter, first-parent, the stashes
  drawn — equal those of the state. A cached tab keeps its lines with its rows
  (`CachedRepo::lines`). The UI thread lays lines out only when a thread failed, or a part of the
  repository could not be read (`full_layouts_here`, which the proof of the graph does not accept). Until the refresh answers, the old
  rows stay drawn with their own layout; a stale refresh is dropped with its layout (the
  refresh epoch), and `invalidate_cache` drops a layout not taken yet.
- **The working-tree row comes or goes over rows that stay** (`GraphCanvasState::follow_the_changes`): the
  canvas draws the lines it has, with that row or without as they have it (`last_has_wip`, never
  `has_wip` of the state), and a `ctrlgit-bg-lines` thread lays the rows out again (`LinesUnderWay`). Taken whole
  in one frame; of pages that came meanwhile the thread goes on from what it has; while a page is on its way from the
  lines drawn (`page_asked`) they stay. Nothing else of the refresh waits for it: a full one over a
  history that is still goes the same way (`LayoutInputs::same_but_for_the_changes`).
- **The rest of a full refresh off the UI thread too** (`refresh::RefreshAhead`): beside the
  layout, on scoped threads of its own, the refresh's thread walks the new rows from HEAD
  (`branch_menu::Reachable`, the rows `is_ancestor`'s walk from HEAD reaches, through the
  layout's `hash_to_idx`, built first, instead of a map of its own), which the layout carries
  to the graph (`FullLayout::head_reachable`) and which answers the inspector's "on HEAD's
  branch" for the commit whose details were shown when it started; and it searches the rows for
  the graph search's query (`search_rows`). Each
  answer is taken only for the rows it was found in (`graph_rows_epoch`, the layout's
  `LayoutInputs`) and for the same commit and HEAD (`InspectorState::cached_on_head`) or the
  same query (`graph_search_ahead`); otherwise the UI thread finds it as before, so the answer
  is always the one a walk or a search of the rows shown gives. What the new state replaces (the old
  rows, the graph's hash index and lane store) is freed on a `ctrlgit-free` thread
  (`worker::free_on_thread`). Loading 300 000 Linux kernel commits: worst frame 22 ms, none over
  100 ms (quality QA24).
- **Pages laid out where they are read** (`graph/full_layout.rs`): a page of commits appended
  (`HistoryPage::More`) is laid out by the `ctrlgit-bg-history` thread that reads it. When the
  page is asked for, the canvas hands it where its lanes stand after the last row
  (`page_start`: a copy of its `GraphLanes`, a `LaneStore::tail` that encodes rows as the store
  would, the stashes drawn); `PageStart::lay_out` lays the page out from them and the layout
  comes back with the rows. `update_cache` takes it (`page_ahead`) only when it continues the
  very lanes, rows (hashes and parents) and stashes it would lay out itself
  (`PageLayout::continues`, `GraphLanes` being `Eq`) and the store has not moved since
  (`LaneStore::append`), and lays the page out on the UI thread otherwise. A page that brings the HEAD the
  working-tree row waits for comes with every row laid out again (`PageLines::WithThoseAbove`). The result is the
  same either way, so no layout made for other rows can be drawn.

### 4.2 GPU Painting (`graph/canvas.rs`)
- The graph is drawn with egui painter shapes (`circle_filled`, `line_segment`, `CubicBezierShape`), tessellated by
  egui and drawn by wgpu.
- **Merge Commits**: Hollow nodes with colored outlines.
- **Stash Commits**: Hollow nodes with purple outlines and purple center dots.
- **Branch Badges**: drawn in the Branch / Tag column with `ui.interact`: a click selects the commit (on a tag only on
  a remote it fetches the tag), a double click checks the branch or tag out, a right click opens its menu, and
  dropping one on another opens the drop menu (fast-forward, merge, rebase, interactive rebase, push, compare, pull
  request).
- **Column Splitters**: Full-height hitboxes between graph columns enable smooth drag resizing.

### 4.3 Inspector & Diff Viewer (`inspector/diff_view.rs`, `inspector/code_view.rs`)
- **Layout once, paint what is visible**: a `DiffLayout` holds the diff parsed once (`ParsedDiff`: each line's kind, numbers and byte range in the text, nothing borrowed, so it lives between frames), and gives every row its top and height (several rows' worth when long lines wrap), the hunk banners, each line's row and the overview ruler's change marks. It is built once per diff, mode and wrap width, with the widest line of each side and, side by side, the nearest row with a line on each side (for a pointer over an empty side), and kept in a small cache (`code_view::cached`): one slot per view, at most 16 entries and 64 MB, one mode per diff (switching modes builds the other layout again rather than keeping both), freed by its owner when the view closes (`release_diff_layouts`, `release_embedded_diff_layouts` when leaving Compare, `release_file_layouts`). Each frame finds the first visible row by binary search and paints only the rows inside the clip rect, so frame cost depends on the window height, not the diff length. The diff text is an `Arc<str>`, so the panel takes it each frame without copying it; a layout holds a `Weak` of the text it was built from, which keeps that memory from being reused by another text, so the same address always means the same text.
- **Changed text**: each block of removed lines and the added lines after it is compared the way VS Code does (`ctrlgit_core::inline_diff`, ported from its `computeDiff` and `refineDiff`): its lines are matched by their text without the whitespace at their ends, then each run of unmatched lines is compared character by character with the same heuristics and Myers' path; the lines are compared as written (tabs included) and the ranges found placed in the lines as shown, tabs expanded, the first time one of its lines is drawn, and kept per block (8 MB a layout); lines with no counterpart, and blocks too long to compare (known from their lengths before any line is copied), are tinted as a whole. The Compare stream follows the whitespace toggle as the diff view does.
- **Side-by-side alignment**: a split layout lines the sides of each block up as VS Code does (`inline_diff::inline_block_diff`, a port of `computeRangeAlignment`); the changed parts found go in the layout's inline cache. While it is built it compares at most `SYNC_ALIGN_CHARS` (12 000) characters on the UI thread; past that it leaves the blocks in order (`align_pending`) and `AlignWorker`, one LIFO thread, compares every block (up to `ALIGN_BUDGET_CHARS` per diff, given up when no view holds the text); the layout is then built again from what it found (`DiffLayout::current`), and the scroll anchor keeps the line in view. A rebuild of the same text (another width, wrap) reuses the previous layout's comparisons (`peek_cached`).
- **Compare's ruler**: each file drawn reports its layout's change marks once per layout (`render_diff_content` → `DrawnChanges`); `Stream::ruler_marks` joins them at the files' offsets only when a height or a file's marks change, and `overview_ruler` paints them per pixel row.
- **Markdown preview** (`markdown/`): the file view's text (`editor_file_content`, of the working tree or of `editor_revision`, read on a worker by `app/markdown_view.rs`) is read into blocks by `pulldown-cmark` on a `ctrlgit-markdown` thread, at most 4 documents kept by text identity (`Weak<str>`). `render::show` keeps a height per block (estimated from its text, measured once laid out), lays out only the blocks near the view and keeps the block at the top in place as estimates become heights (`PreviewState::anchor`, as `compare_view::Stream`); text is `egui::Label`s, so it selects and copies; a block's layout is kept for its width, text size, image or diagram state, theme (`theme::theme_generation`) and `pixels_per_point`, and all are dropped when the font atlas fill goes down (egui emptied it). A table wider than the text column keeps its columns at a readable width and each of its rows (blocks of their own) is a horizontal `ScrollArea` that follows one offset per table (`PreviewState::table_x`), the last row showing the bar. The arrows, Page Up/Down and Home/End scroll the view while the pointer is over it or it was clicked last (`PreviewState::has_keys`, which `handle_shortcuts` asks before stepping through files). A link is classified before anything opens (`links::classify`): headings of the page, files of the repository at the same revision, `http`/`https`/`mailto` for the browser, any other scheme refused with its reason. The working tree's files the preview reads — its images, the `.md` files its links lead to, the document itself — go through `ctrlgit_core::contained` (`regular_file_within`: a symbolic link is resolved by hand one component at a time and followed only while it stays inside the repository, no target outside it ever touched, a share on Windows included, and on macOS the folder's name compared without regard to case or NFC/NFD as APFS compares it; the file is then opened without following a link or waiting on a FIFO (`O_NOFOLLOW | O_NONBLOCK`, `FILE_FLAG_OPEN_REPARSE_POINT` on Windows) and, on Unix, refused unless it is the file the walk found (device and inode); `read_regular_file_within` reads at most its limit plus one byte. The small files of a Git directory the refresh reads — `.git`, `commondir`, `HEAD`, `packed-refs`, an embedded repository's `config` — go through `contained::read_small_file`/`open_regular`: regular files only, never waited on, at most 1 MiB but `packed-refs`, read line by line up to the branch). Repository images are read and decoded on a thread (`images.rs`, 20 MB, 2048² px, 8192 px on a long side; an SVG drawn by `image_diff::rasterize_svg_at`, as in the image diff and Compare's previews (refused first when `svg_too_deep` — an iterative walk of the roxmltree document, `svg_nesting` — finds elements nested deeper than `SVG_MAX_DEPTH` = 1024, since usvg's own limit leaves out what is inside `<text>`; an SVG in a `data:` URL is checked the same way by `svg_options`' data resolver and left out; then drawn on a `ctrlgit-svg` thread whose 256 MiB stack, `SVG_STACK`, is address space committed only as used, for chains of references usvg does not bound) at the screen's `pixels_per_point` within 2048 × that and 4096 px, drawn again when it changes while its old texture stays shown, its `<image href>` never read and its text in the interface's fonts from `image_diff::svg_fonts`), remote ones never; an image is laid out at its own size in points (one CSS pixel to one point, as a browser), or the `width`/`height` of its `<img>`, narrowed to the column (`render::image_size`); an image's own size is kept within 16 384 points a side, its proportions kept and finite (`images::bounded_size`, in `decode` and `image_size`), and an SVG's texture within the context's `max_texture_side`. An HTML block made only of the tags `html::is_known` lists is read by `html::tokens` and fed to the same reader as Markdown (`Reader::html_open`/`html_close`; a block's end closes every tag opened since the innermost `<div>`/`<center>`, which alone stay open around the Markdown after them, as in a browser: `Block::center`); any other HTML stays a `Kind::Html` block shown as its text. Past 256 tags kept open (`MAX_OPEN_TAGS`) a tag that is not void does nothing, so unclosed tags cost no quadratic reading and never style the rest of the document; an image's `alt` (and a tooltip's URL) is cut at 64 KB like a block. Mermaid blocks go through `merman` (pure Rust, without its EPL-2.0 ELK layout) with the theme's colours and our font's widths, then `resvg` into a texture at the screen's scale (`mermaid.rs`, 4 s deadline, 64 KB source, 16 Mpx and 8192 px a side), 32 kept within 128 MB, two drawn at once. Both caches never evict an entry asked for on the current frame (with more in view than they keep, they grow until the view moves instead of drawing the same ones again), take every finished answer once a frame, and bound what they decode (images: three at once, 16 384 px a side and 256 MB per decode, 48 kept within 128 MB). A block shows at most 64 KB of text.
- **Syntax colours** (`syntax.rs`): `syntect` with `two-face`'s grammars and the pure Rust regex engine. A theme of our own maps scopes to token kinds (the kind is the colour's red channel), painted at draw time in Dark+ or Light+ (`Token::color`). Requests are taken by one `ctrlgit-syntax` worker, newest first, at most 12 kept (`syntax::highlights`, keyed by view id and text identity); a document of 1 000 lines or more is cut into parts that helper threads read alongside it, and its colours are shown as they are found (`PUBLISH_EVERY`); a diff is two streams (old side, new side) restarted at each hunk (`DiffLayout::syntax_lines`), its context lines feeding both. `CodeLine::tokens` carries the colours as byte ranges of the tab-expanded text (`colored_ranges`).
- **Crisp rows** (`code_view::fill_crisp`): row backgrounds, changed-text highlights and gutter stripes are one-colour meshes snapped to pixels, without egui's anti-aliased edge, so touching rows leave no seam.
- **Line kept in view**: the diff view keeps the line at the top of the view as an anchor (`ScrollAnchor`: its numbers and the points into its row); a new layout (width, wrap, mode, whole file, whitespace, a reloaded diff) scrolls back to it. The file view keeps its top line the same way. Code views turn egui's rubber band off, which would pull an offset set past last frame's content back.
- **File mode and editor** (`code_editor.rs`): the diff header's *File* toggle shows the working-tree file in a `CodeEditor` (one per path in `CtrlGitApp::editors`, so unsaved edits survive navigation and are listed by `unsaved_work`), or a commit's file read-only (`ops::file_at_revision`, drawn by `render_clean_code`). The editor is an egui `TextEdit` with a layouter that colours each line from the last highlights whose line text is unchanged (matched from the start, or from the end past an edit), so typing never waits for the worker. Keys the text box would handle differently (Enter, Tab, brackets, Ctrl+S, the completion list's keys) are taken out of the frame's events first (`edit_for`). Ctrl+F (`editor_find.rs`) reuses the views' `find_bar`, `find_all` and `overview_ruler` over the text as lines (`EditorDocument`, positions converted to and from the text box's characters); the matches are found again only when the query or the syntax snapshot (an `Arc` replaced only when the text changes) does, and only the galley rows in view are highlighted. `code_editor::shown_editor` names the editor drawn on the last frame, which Ctrl+F and Esc act on. The editor is laid out as the file view (`render_clean_code`): the same gutter constants (`FILE_GUTTER_W`, `FILE_NUMBER_RIGHT`, `FILE_TEXT_PAD`), drawn outside its scroll area so it stays put sideways, rows of `file_row_height` (the view's row height rounded to whole screen pixels, since egui puts each row of a `TextEdit` on a pixel), the overview ruler and slide bar, no scroll bars. Where a file is scrolled travels between the two as a `code_view::ScrollSpot` (line at the top, points into it, sideways offset): the view keeps it in `CodeViewState::scrolled` and takes one in `scroll_to`, the editor keeps `CodeEditor::spot` and opens at one with `go_to_spot`; a diff converts its top line with `DiffSelectionState::file_spot` / `show_file_spot`, the Compare stream with `compare_spot_in_view` / `compare_show_spot`.
- **File history** (`history_view.rs`): `ops::read_file_history` (`git log --follow -M --name-status`, literal pathspecs) runs through `git_exec_stream` on a `ctrlgit-file-history` thread, with no limit: `FileHistoryParser` takes each commit as soon as its line of changes is there, and the commits come to the UI in batches, appended to an `Arc<Vec<_>>` that frames look at without copying. Then each selected commit's diff of the file (`get_change_diff` with the path the file had then). For an image there is no text diff to read: the view draws `ImageDiffState` for that commit, the one state of the diff and the file view, so only one pair of images is decoded at a time, and the file view reads the file with `read_file_image_raw_bytes` and shows it with `render_single`; `logic()` frees the textures once neither view is open. From a commit's diff `ops::file_history_start` starts the walk at `HEAD` if it holds that commit, else at the newest local, then remote, branch that does (of branches with the same date, the furthest: `bring_the_furthest_first`), else at the commit itself; the branches that hold it are offered in the list. `FileHistoryState` remembers path and commit, and the diff view reads the history again when either changes under it. Dropping the state cancels the walk, which kills git even while it writes nothing, and `logic()` drops it when no view shows it. Answers carry a number never reused, so late ones, even from another repository, are dropped.
- **Blame of a diff**: `BlameSource` is the revision and path the open diff shows (`committed_version`, shared with the file as committed; `HEAD` for a file gone from the working tree; nothing for the working tree's file). `ops::get_file_blame_at` reads `git blame <commit>`, whose `--line-porcelain` holds the file's lines too, and caches it by commit (`Key::BlameAt`); `keep_blame_on` (`app/file_reads.rs`) asks again when the source changes under it, and `follow_files_changed_on_disk` after a refresh that changed the file or `HEAD`. The file view reads there too (`ops::file_to_show`), and both refuse over `DIFF_SIZE_LIMIT` until *Show Anyway*.
- **Overview ruler** (`code_view::overview_ruler`): replaces the vertical scrollbar of the diff and file views, in three lanes (removed and added lines under the view's slider on the right; caret, occurrences and find matches on the left), and scrolls by setting the `ScrollArea` offset on the next frame. Each lane joins its marks per pixel row on its own, so a unified diff whose removed and added lines alternate draws a few hundred rectangles, not one per line. Sideways scrolling is per column with a slide bar, or off when lines wrap.
- **Text selection and find** (`code_view::CodeViewState`, `CodeDocument`): both views implement `CodeDocument` (a diff's lines in order, side by side the removed ones only on the left and the added ones only on the right) so the caret, the selection, the keyboard, Ctrl+C, the occurrences of the selection and the Ctrl+F bar are one implementation. One `interact` over the visible content turns presses, drags and multi-clicks into positions (`hit_test`, `nearest_byte`), found once a frame. Searches run once per query over the whole document (`find_all`, capped at 19 999 matches) and are cached with the layout (`MatchCache`); a frame looks up the visible lines' matches by binary search. The Compare stream's diffs select the same way (`EmbeddedSelection` passed to `render_diff_content`): one selection for the stream, in the file that holds it (`Stream::selection`); the other files drawn get a blank state the stream takes over once something is selected there, so a file out of view costs nothing. In a working-tree diff, the lines the selection touches (and those picked with Ctrl+click) are what the stage, unstage and discard actions take (`selected_lines`), derived again only when the selection, the picked lines or the layout change. The occurrences of a selection are searched once the drag ends, not on every move.
- **Hunk lines**: `parse_diff` and `ops::PickedLines` read a file header (`diff`, `index`, `---`, `+++`) only before a file's first `@@`; inside a hunk, `--- x` is the removed line `-- x`. Both number a hunk's lines the same way (without `\ No newline` lines), which is what the selection's `(hunk, line)` pairs refer to.
- **Which commits are in which ones' history** (`GraphCanvasState::is_ancestor`,
  `branch_menu::Ancestry`): the inspector's "on HEAD's branch", the graph's commit and
  branch menus, the sidebar's branch menus and the branch drop menu ask whether a commit is in
  another's history over the loaded rows (`branch_menu::is_ancestor`: a walk of the rows, with
  a map of them built for it, too slow to run every frame on a large history). The graph answers them
  beside its `hash_to_idx`, and only while that map is the rows' (`rows_index`: `None` unless
  the graph holds exactly these rows, after it lays out rows appended or read again; until
  then the walk with a map of its own answers). Whether a commit is in HEAD's history is a
  lookup in the rows reachable from HEAD (`branch_menu::Reachable`: a flag per row and the
  commits reached past the rows), found on the refresh's thread beside the layout (4.1) or
  here once, and gone on from those commits over the rows of each page appended, never walking
  them all again: rows are only appended to, so its row indexes stay valid, a commit reached
  stays reached, and one not reached is known not to be once every commit reached is in the
  rows. Any other pair is walked once with the graph's map for the rows held (at most
  `Ancestry::MAX_ANSWERS` kept, forgotten when rows are appended), so a menu held open asks
  nothing more after its first frame. The menus get these answers as a function
  (`ancestry: &dyn Fn(&str, &str) -> Option<bool>`), which their tests give `is_ancestor`
  itself. The inspector keeps its answer for the commit shown
  (`InspectorState::cached_on_head`): a known one stays when a page is appended (a path through
  the rows is still there; a walk that ended inside them reaches none of the new rows); an
  unknown one (HEAD's history leaves the rows: a commit off HEAD's history while HEAD's
  history is still loading) is asked again once over more rows (`catch_up_on_head`), after the
  graph is drawn in the frame that appends a page and has the page's rows in its map; the panel
  shows the unknown answer for that one frame. Tests compare every answer with `is_ancestor`'s
  on generated histories, paged at random.
- **Graph search** (`CtrlGitApp::update_graph_search`, `app/graph_search.rs`): matches the loaded commits in memory when the query changes or the rows are read again (a full refresh can bring as many commits with the same first one, a side branch rewritten; its thread searches them ahead, 4.1); the canvas dims the others (`GraphCanvasState::search_matches`). A page of commits appended searches only its own rows (`graph_search_rows_appended` moves the hits' key to the new `graph_rows_epoch` and marks where the new rows start), so the hits and the commit the search is on are those of a search of every row, at the cost of the page. What a question means is decided once, in `ctrlgit_core::commit_search` (`CommitSearchQuery::matches`), for the rows and for the whole history. The funnel is a job of its own (`app/found.rs`, `HistorySearch`), no part of a refresh: with it on a refresh asks for `Filter::Message` and brings no commits, and the rows on screen stay. `ctrlgit_core::history_search::search` walks the history in process on one thread (`LogWalk::next_raw`, from `GraphView::starts`, the hashes the refs had when they were read) and compares on two; the results are put back in the walk's order and sent as they come, the first page with their rows, the others as `Hits` (hash, date, place in the walk). git reads the history instead where the walk would not be its own, from the commit the walk came to (`git log --skip`), for the same comparison; git does no matching, since `--grep` and `--author` read phrases, commit dates and the system's language. `GraphView::is_same` tells whether the repository just read is the one searched: if not, `catch_up` looks at the commits between the old starting points and the new ones, once the search under way ended. The graph's own rows are put aside (`GraphRows`) for a return that can't read the history. Dropping a `HistorySearch` stops its threads and its git.
- **Encodings** (`ctrlgit_core::encoding`): diffs and files read as UTF-8 unless one is picked; another encoding reads the diff through `git diff` as bytes (`ops::get_change_diff_in_encoding`) on the diff worker thread, and guessing uses byte order marks, UTF-8 validity and `chardetng`.
### 4.4 Compare Tab (`app/compare_view.rs`)
A comparison can change thousands of files, so the tab costs what is on screen:
- Both revisions are resolved to commits once (`ops::resolve_commit`); the file list comes from one
  `git diff --name-status` and each diff from the in-process reader by commit id, both cacheable in `inproc_cache`,
  except a renamed file's diff, read by git. A comparison with the working tree reads the list and each diff with git,
  uncached.
- The stream of diffs is a `ScrollArea::show_viewport` over prefix sums of each file's height (measured when drawn, computed from its diff before that, a spinner's before it is read). Only the files in the viewport are laid out. An anchor (a file and its distance from the top of the view) keeps what is on screen in place when files above it change height; a file clicked in the list stays the anchor until the user scrolls.
- `DiffQueue`: each frame the view lists the diffs it wants (in view, then six below and two above) and the queue is rewritten in that order; two worker threads read from it, so a jump never waits behind reads of files scrolled past. Answers carry an epoch and are dropped once stale.
- At most `DIFF_MEMORY_BUDGET` (48 MB) of diff text is kept, dropping the files farthest from the view. Leaving the tab frees all of it, the core cache's copies and the spare gix handles (`release_compare_memory`); the files and the scroll position stay.
- The changed files list is built once per comparison and filter, and its tree is flattened to rows drawn with `show_rows`.

- **Images**: an image is a fixed-height 2-Up in the stream (`Preview`, `PREVIEW_H`), so the layout never waits for it. A second `DiffQueue` (`for_previews`, two workers, a few files around the view) reads both versions in process (`read_diff_images_raw_bytes`, which takes the working tree as a side) and makes them small on its thread (`decode_preview`: at most 640×440, and nothing past 64 megapixels or 64 MB, since decoding takes the whole image in memory). The textures are kept under `PREVIEW_MEMORY_BUDGET`, the farthest from the view dropped first, and leaving the tab frees them. A PNG, JPG or other image with no text reads no diff; an SVG keeps its text diff under the preview, so the ruler and the change steps add `Preview::height`. A click opens one image in the shared `ImageDiffState` in place of the stream (`compare_image`): whole images are only ever held for one file.

### 4.5 Theme, Buttons & Icons (`theme.rs`, `buttons.rs`, `icons.rs`)
- **Sections and folders that open and close** (`disclosure.rs`): one behaviour everywhere, the sidebar's sections': the arrow (egui's triangle) and the title are one target, with the hand and the arrow lit over it, and the buttons beside a title keep their own clicks. The sidebar's sections and the folders of the file trees are egui `CollapsingState` headers: `hand_over` puts the hand on egui's arrow, and a tree whose rows keep their own open state (`FolderFold`) follows the arrow's click with `toggle_with_title`, or egui's toggle is undone on the next frame. A section drawn by hand (the changes panel's *Unstaged Files*, *Staged Files*, …; `panel_kit::section_header` of the merge conflicts panel) uses `section_title`, which keeps whether it is open in egui's memory for the session; its `reveal` argument opens it again when the keyboard steps to one of its files. A title that keeps its own state (the AI's answers in the merge tool) uses `toggle_title`, the arrow and title `section_title` draws, flipping the `bool` it is given.
- **A header's title, then its buttons** (`panel_kit::header_row`): a section's header measures its buttons first (`panel_kit::buttons_size`), lays out the title in what they leave, then the buttons from left to right, flush right. egui hands the keyboard on with Tab in the order widgets are laid out, so a row laid out from its right edge gave it to the buttons first and to the title last. A vertical `ScrollArea` with anything clickable at its right edge calls `panel_kit::keep_clear_of_scroll_bar` first thing in its content: egui's scroll bars float over the content's last points and take the pointer there.
- **Scrolling** (`scroll.rs`): every view scrolls through egui's `ScrollArea`s (the graph through its own offset), so the wheel and the trackpad are scaled once, in `raw_input_hook`, before egui reads them. A notch (`MouseWheelUnit::Line`) is `WHEEL_NOTCH_POINTS` (egui's `line_scroll_speed`), times the lines (or characters, sideways) Windows says a notch scrolls over its default 3; *one screen at a time* turns it into a page. A trackpad pixel (`Point`) is `PIXEL_POINTS` points, counted before the interface zoom (egui-winit divides pixels by it), and a gesture winit sends without a `Start` (Wayland, after a notch) gets one, so egui adds it at once instead of spreading it. *Scroll Speed* (`ctrlgit.ui.scrollSpeed`) multiplies both; the zoom key held with the wheel is left to zoom. egui's smoothing is kept.
- **Switches and check boxes** (`toggles.rs`): every on/off control goes through `Switch` (a setting that applies at once: the Settings rows, *Preferences*) or `CheckBox` (an option of what a button does next, an item of a list, a menu entry), drawn from the palette and the widget visuals, with the focus ring, `Role::Switch` / `Role::CheckBox` for AccessKit and Space/Enter; `ui.checkbox` is not used.
- **Colors**: a theme picks 20 colors (`ThemeColors`: surfaces, text, accents, diff added and
  removed) and a lane set for the graph (`LaneSet`). `Palette::derive` computes every other color
  from them (diff tints, selection, borders, hover, text on filled buttons), lightening tints and
  darkening fixed colors on a light theme. The current palette lives in atomics and is read with
  plain functions (`text_muted()`, `diff_add_code_bg()`, `lane_color(i)`), so a new theme applies
  on the next frame. Never hard-code a `Color32` for UI chrome: use these, `mix`, `overlay` or
  `adapt` (fixed colors such as file-type icons). Still hard-coded, so they ignore the theme and
  do not adapt to a light theme or a custom palette: the Reflog tab's badges, the ASSUMED /
  SKIPPED labels of the locally ignored files dialog and the fills of the changes panel's
  *assumed* / *skipped* badges, the image diff's BEFORE / AFTER label fills (2-Up and Swipe),
  the image viewer's transparency checkerboard and the 2-Up divider line, the hex diff's tints, the find-match background and the overview ruler's occurrence and find
  marks.
- **Surface layers**: the title and status bars are the deepest layer (`bar_frame`, the
  `bg_secondary` color, also the inputs'), the side panels, the toolbar band over the graph
  (`chrome_band`) and the compare file list are `chrome` (`chrome_frame`), and the content they
  frame — graph, diffs, settings — is `bg_primary`, the panels' default fill. Cards and popups
  raised on the content take `chrome` too; the active primary tab is painted in `chrome`
  down to the title bar's edge, so it opens into the band below. A new side or top panel picks
  the frame of its layer instead of the default one.
- **Presets** (`PRESETS`) and the custom theme come from `ctrlgit.ui.theme` /
  `ctrlgit.ui.customTheme` via `resolve_theme`; `logic()` (`app/messages.rs`) re-applies on change.
  `apply_theme` installs the same egui visuals for the light and the dark OS theme and pins the
  preference, so the operating system's mode never changes the app.
- **Buttons**: plain buttons take egui's visuals; colored ones come from `buttons.rs`
  (`solid_button` with a `Tone` for a main action, `tinted_button` for list and section actions,
  `segment_button` for small switches), all with `RADIUS` corners. The colored ones are a
  `ToneButton`: a fill of its own turns off egui's hover and focus looks, so it paints them
  (lighter hovered, darker pressed, `paint_focus_ring` with the keyboard). `Tone::Danger` is for
  what throws work away and nothing else; a dialog's main action is its one solid button.
- **States of painted controls**: a control that paints itself (`toolbar_button`, the icon
  buttons, `row_action_button` at the end of a file's row) shows hover, pressed (`bg_active`)
  and focus (`theme::paint_focus_ring`), and has an accessible name (`icons::accessible`).
  `toolbar_button_with` separates the name from the text shown ("Pull ↓3" is the button named
  "Pull") and can emphasize the step to take next.
- **Dialogs** (`app/prompt_modal.rs`): `theme::modal_backdrop` dims the window under a dialog
  and `theme::modal_layer` makes its window egui's modal layer, so nothing below answers the
  pointer or takes Tab. `enter_submits` reads Enter as "do it" only from a text field or from
  nowhere; `safe_choice` is the answer of a confirmation that keeps things as they are, focused
  when it opens; `name_is_valid` shows what is wrong with a name being typed under its field:
  `ops::ref_name_problem` (git's `check-ref-format` rules, no process), then a name the
  repository already has (`name_problem`, from the `RepoState` given to the dialog); `select_all` and `stay_in_field` keep a rename's field
  ready to type in. A new dialog uses them instead of reading keys itself.
- **Working changes from the keyboard** (`app/working_changes.rs`): `Space`
  (`stage_selection_and_move_on`), a double click on a row and the whole-file buttons of the
  diff's bar stage or unstage through `move_working_files`, which also selects the file after
  them in the list they leave (`working_file_after`, in the order the lists show). Space is
  read only when no control has the keyboard and no caret is in the diff, like the arrows.
- **Bars that split** (`fit::row_with_trailing`): the controls' width is remembered to choose
  between one row and two. Split, the row follows its controls: the first split frame notes
  how far their width on one line is from the one the joined row measured, and a later change
  (a selection cleared takes its buttons away) moves the remembered width by as much, so the
  row joins up again when they fit. Nothing is touched while the controls stay the same,
  which is what keeps a bar at the threshold from flipping between its two layouts. Controls
  that change together with the bar's width have nothing to be compared with: such a bar
  uses one `toolbar::bar` id per set (`diff_bar` / `diff_bar_wide`).
- **Refused commits and kept messages**: the commit box shows `InspectorState::commit_error`
  above its button (`commit_error_note`, with `commit_failure_hint` for the failures that
  have one answer) and sets its room aside from the height it drew last frame.
  `CtrlGitApp::set_status` also keeps every message in `ConsoleDrawerState::messages` (the
  last `MESSAGES_KEPT`), the console's *Messages* tab.
- **Selected rows**: `theme::paint_row_bg(painter, rect, selected, hovered)` for a list's row
  (the selection wins over the pointer). The file lists keep `paint_azzurrino_selection`.
- **Elevation and outlines** (`Palette::visuals`): one shadow recipe, straight down
  (`popup_shadow` for menus, `window_shadow` for dialogs); `control_border` outlines a control
  at rest; `on_selection` is the colour of text over `bg_selected`. `DIALOG_MARGIN` is the room
  between a window's edge and what it holds.
- **Icons**: `Codicon` names an icon; `paint_codicon` draws its glyph from the bundled Phosphor
  font (`assets/fonts/Phosphor.ttf`, regular weight, MIT), centred on the glyph's drawn bounds;
  the two sidebar-layout icons are painted by hand, and *Eye Closed* is the Eye glyph crossed by a
  line.
  `install_icon_font` puts the font after the text font in the proportional family (it also maps
  a-z) and last in the monospace one. `paint_file_status` draws a file's git status (M, A, D, R,
  ?, C) as a tinted square with a symbol; use it for every file list.
- **File and folder icons** (`file_icons/`): every tree and list of files draws its icons with
  `inspector::file_tree::paint_file_icon` and `paint_folder_icon`, nothing else. With
  `ctrlgit.ui.materialFileIcons` on they draw a subset of Material Icon Theme (MIT, the SVGs in
  `assets/material-icons/`); `table.rs`, written by `scripts/material_icons.py` from the theme's
  npm package, lists the SVGs and the theme's own mapping from exact file names, extensions and
  folder names, sorted in lower case: a row costs a binary search per dot of its name, without
  allocating. An icon is a glyph of egui's font atlas: a Private Use character that
  `file_icons::rasterizer` draws with `resvg` the first time it is drawn at a pixel size (at most
  96 px, `MAX_PX`) and again after egui empties the atlas, drawn on whole pixels in the same mesh
  as the row's text; a light theme takes the `_light` variants. Off, the Phosphor file glyph
  colored by extension and one folder glyph.
- **Icons in labels**: a menu item, button or status that starts with an icon writes the
  Phosphor glyph as an escape in its text (`"\u{E4A6} Delete Branch"`, the codes are those of
  `Codicon::glyph`, or any Phosphor icon's), never an emoji: emoji come from another font, with
  their own colours, sizes and baselines on each system, while a glyph takes the text's colour
  and size. Arrows and marks that are part of a sentence (`↑3`, `→`, `▼`) stay text.

### 4.6 Text That Fits (`fit.rs`)
Branch, tag, remote and file names have no length limit, so variable text never decides the
layout. Three rules, each with a helper in `fit.rs`:
- **One line, shortened**: names in rows and headers are cut with "…" to the room they have
  (`Label::truncate`, `fit::elided`, `fit::paint_elided`, `fit::paint_elided_clipped`,
  `fit::paint_name_and_suffix` for "name (3)"), with the full text on hover where it is a
  widget. Painted rows never rely on a clip rect alone: clipping cuts characters in half.
- **Chips** (`fit::chip`, `fit::chip_within`): a ref chip never wraps inside. In a wrapping row
  it moves whole to the next line, and a chip wider than the row is shortened. A chip that would
  not show a few characters is left out.
- **Graph labels** (`graph/canvas.rs`, `fit_ref_cell`): a commit's labels live in the Branch /
  Tag column, one at a time with a "+N" counter that always keeps its room. As the column
  narrows, the first name is shortened, then only its icon is shown, then only the number of
  labels; hovering the cell opens every label whole in a list over it.
- **Controls first** (`fit::row_with_trailing`): buttons on the right are laid out before the
  text on the left, which gets what is left. When that is less than a minimum, the row splits:
  the text on one line, the buttons below, right-aligned and wrapping.

`e2e_layout_survives_very_long_names` opens repositories with very long branch, remote, tag,
author and path names at 1440, 1100 and 860 px wide, on the graph, the commit card, the working
changes, Compare, the conflicts panel and the merge tool, and fails on any text drawn over other
text, squeezed into one or two characters per row, or cut off at the edge of its area instead of
shortened (`Driver::layout_problems`; code and text fields, which scroll sideways, are exempt from
the last rule). `e2e_menus_dialogs_and_settings_survive_very_long_names` does the same for branch
and commit menus, the rename and delete dialogs and Settings, comparing only what each menu or
dialog adds (`Driver::overlay_problems`). A new panel or header with variable text should be
added to them.

---

## 5. Concurrency & Safety Model

1. **Filesystem Watcher**: Runs in a separate background thread using `notify::RecommendedWatcher`. It watches the worktree's Git directory (`HEAD`, `MERGE_HEAD`, ...), the common directory (`packed-refs`) and `refs/` recursively, resolving `gitdir:`/`commondir` so linked worktrees and submodules watch the right place. `FETCH_HEAD`, `ORIG_HEAD`, `index` and lock files are ignored, and opens and closes are not asked for (`watcher::EVENT_KINDS`: on Linux they would fill the system's queue), nor on Windows creations, for which `notify` opens each new file. An event that says notifications were lost (`Event::need_rescan`) counts as a change. Debounced events (500 ms after the last change, at most one every 1.5 s) are sent over an unbounded `crossbeam_channel` and polled on every UI frame without locking; they only trigger an incremental refresh, and only when they name the repository shown. The thread sleeps until an event or the end of the debounce (no polling); `WatcherHandle` owns the `notify` watcher, so dropping it closes the thread's channel and the thread ends.
2. **Safe Terminal Spawning**: on Linux, external terminals start in a process group of their own
   (`process_group(0)`) with `Stdio::null()` for stdin/stdout/stderr; on Windows through `wt.exe` (or
   `cmd /c start`), on macOS through `open -a Terminal`. The window is unaffected when the terminal process exits or
   fails.
3. **Guardrails for Destructive Git Actions**: hard reset, the discards, dropping or clearing stashes and deleting a
   branch ask first, most through a `ctrlgit.confirm.*` setting that can turn the question off; a force push always
   asks; a rebase starts at once and asks only when git's autostash would throw away what it does not save
   (`app/git_autostash.rs`).
   Every git command that throws away or rewrites files of the working tree — the `git clean`, `git restore` and `git checkout -- <paths>` of the discards, of *Put Back*, of a file restored from a revision and of *Undo Stash Apply*, the checkout's autostash (`git stash push --include-untracked`), *Hard Reset*, the sides of a conflict and *Restart Conflict Resolution* (`checkout --ours/--theirs`, `checkout-index --stage=N --force`, `rm -f`, `checkout --conflict=merge`: the file as it was goes to the bin when its content, hashed through the filters, is not what is kept), every `git submodule update` (`update_submodules`, which refuses first to check a submodule out over files of the user's) and every move to the bin — is written in one module, `ops/working_tree_guard.rs`. A `Guard`, made for one action, reads once what it must keep and gives each command its arguments: the repositories `git clean -fd` would delete (a `.git` git cannot open, a bare repository; a walk of the untracked folders that never enters an ignored one, checked in process with gix's exclude stack) go out of every clean (`-e /path/`, `clean_batches`) and of the bin, and are named in the final message (`Guard::say`, from the same read); files marked *Assume Unchanged* under a folder or `.` go out of every `restore`/`checkout` (`:(exclude,literal)`, on standard input past the command line); nothing recurses into submodules; *(in the Trash)* is said only when the bin took something, and a bin that refuses halfway names what it took. The autostash is refused, with why, when the stash would destroy what it never saves (`autostash_refusal`). `tests/working_tree_rewrites.rs` reads the crate's sources and fails when one of these commands is written outside the module, but for the one exception it lists with its reason (the user's own *Stash Changes…*); it reads `clean`, `restore`, `checkout -- <paths>`, `checkout-index` (but with `--prefix`), `rm` (but `--cached` or a dry run), `stash push`, `submodule deinit`, `submodule update` and `reset --hard`; `tests/discard_invariants.rs` runs every discard, the autostash and *Put Back* on one repository with every case at once, the bin on and off, and holds each to its preview. **Read first, act after**: each guarded action is a read that changes nothing (`Guard::plan_discarding`, `Guard::plan_a_restore`: what it keeps and why, what goes, what the bin takes) followed by the commands. The read is public as `ops::working_tree_preview(root, &WorkingTreeAction)` → `WorkingTreePreview { lost, to_trash, aside, kept: [KeptPath { path, why: KeptWhy }], refusal, … }` (`lost` names a folder that goes whole by the files in it, as the list of changes shows untracked files one by one) for every discard, *Discard All*, the checkout's autostash, *Put Back*, *Undo Stash Apply*, a restore, *Discard Submodule Changes*, `deinit` and *Hard Reset*. A discard's confirmation opens with the list on screen and reads it on a thread (`app::prompt_modal::GuardRead`), its destructive button off until the read is there; the `*_asked` discards (`discard_files_asked`, `discard_unstaged_files_asked`, `discard_unstaged_changes_asked`, `discard_all_asked`) read again before their first command and refuse, with nothing touched, when they would lose a path the read the user saw did not name (`WorkingTreePreview::check_still`, *changed since the question*). That read names first what it would lose beyond the rows of the list the action was asked from (`WorkingTreePreview::beyond`: a file saved after the list was read, untracked files the list hides), so nothing goes that the question did not say.
4. **Background Work**: repository refreshes run on `ctrlgit-bg-refresh`, slow Git actions (fetch, pull, push, stash, merge) on `ctrlgit-git-action`, a clone on `ctrlgit-bg-clone`, the periodic remote fetch on `ctrlgit-auto-fetch`. Results come back over crossbeam channels drained in `logic()` (`app/messages.rs`) each frame; a refresh epoch discards snapshots that are stale because the repository, a Git action or a local job changed it in the meantime. One user Git action runs at a time per repository (`git_actions`); a full refresh requested while another refresh runs is queued, not dropped. The threads that must answer (refresh, Git actions, local jobs, Compare's diff readers, the diff and details readers; not yet the history page or Compare's file list) run their work inside `repo_work::run_caught`: a panic becomes an error that still answers, so no "running" flag stays set forever. Two threads do not yet: the history page thread (`ctrlgit-bg-history`, only its layout is caught), after whose panic the next scroll falls back to a full refresh, and Compare's file-list thread (`ctrlgit-compare`), after whose panic the spinner stays until the next comparison. The threads of the dialogs and Settings pages that answer once (Integrations, SSH and Init's defaults: started with `worker::on_thread`; Init's namespaces and creation, and the trust check: threads of their own) are read with `worker::answer_or`, which takes a channel closed without an answer — the thread panicked or never started — as an answer lost, shown as an internal error (Init's defaults: the form keeps its own values; the trust check: a reason to ask), so a window that can't close while the work runs is never stuck.
5. **Incremental Refresh** (`repo::refresh_repo_state`): every refresh returns a `RefreshCursor`. The next one first hashes the history from the filesystem alone (`git/gitdir.rs::history_fingerprint`: `HEAD` by its content and mtime; loose refs, `packed-refs`, the stash reflog, `config` and `ctrlgit/remote-tags` by size and mtime). If it moved, or there is no cursor, the whole `RepoState` is rebuilt (`RefreshOutcome::Full`). Otherwise only the status of the working tree is read (in process; `git status` with in-process reads off): an unchanged status, operation and submodule fingerprint gives `Unchanged`, anything else a `WorkingSnapshot` applied with `RepoState::apply_working`, keeping the commit rows. Submodules are re-inspected only when one of them moved or the uncommitted work inside one changed; no submodule costs a process of its own (the gitlinks read in process, else with as few `ls-tree` as fit on a command line; the branch from its `HEAD` file; one that moved as in 3.2). The list of changes is gone over a few times in all, not once per submodule (`repo::rows_looked_at_on_this_thread` counts it for the tests), and the submodules' files are read on at most 8 threads. With `ctrlgit.submodules.showStatusBadges` the cursor keeps what to read of each checked-out submodule's own working tree (`SubmoduleLook`, after `submodule.<name>.ignore`) and a fingerprint of the `(changed, untracked)` counts found there: a tick reads those statuses a few at a time in process (`git::parse::submodule_worktree_statuses`, the same reader as the parent's) once `ctrlgit.submodules.statusIntervalSeconds` (5 s by default, 30 s before 26/11/2026) have passed since the last read, or when the app asks (`RefreshCursor::read_submodules_next_time`, on the window coming back); a full refresh reads them always. The submodules are read again only when the counts move. The time of the last read (`ReadAt`) is not part of what a refresh compares. With in-process reads off they are read only with the other submodule changes, never a git process per submodule per tick. An idle repository costs one in-process status per tick, plus one per checked-out submodule each interval (measured by `tests/bench_submodules.rs`). What a refresh read is shown once no button of the mouse is down over the window, in the frame after the release (`app/messages.rs::Press`), and a graph row takes its clicks by the commit it shows, not by its place (`list_row.rs`): a click is on what was pressed. Explicit refreshes (F5, after Git actions, filter changes, opening a repository) are always full; the timer, the watcher, window focus and background fetches use the incremental path. The timer slows to 30 seconds while the window is unfocused.
6. **Background Fetch**: every `ctrlgit.fetch.autoIntervalMinutes` (default 5, first run 3 seconds after opening a repository with remotes) `ops::fetch_in_background` runs `git fetch --all --no-write-fetch-head --quiet` (with `--prune` while `ctrlgit.fetch.autoPrune` is on, the default) through `git_exec_without_prompts` (`askpass::forbid_prompts`), so a remote that needs a password fails silently instead of opening a dialog. Failures are reported once in the status bar; one that only needed an answer (`ops::background_fetch_needs_an_answer`: ssh's *Permission denied (publickey)* in batch mode, *Host key verification failed*, git's *terminal prompts disabled*) is told as a remote skipped, not as a failure; new remote commits move `refs/remotes`, which triggers a full refresh with updated ahead/behind counts.
7. **Remote Tags** (`remote_tags.rs`): Git keeps no refs for tags on remotes, so after every fetch `git ls-remote --tags <remote>` runs for each remote and the result (remote, tag, peeled commit) is cached in `<common git dir>/ctrlgit/remote-tags`. The file is rewritten only when its content changes, and it is part of the history fingerprint, so a new or vanished remote tag triggers a full refresh and an unchanged fetch does not. `RepoState::remote_only_tags` lists cached tags with no local ref; push/delete-remote-tag update the cache without network.
8. **Keeping Git off the UI thread**: clicking a file starts `get_file_diff` on a `ctrlgit-diff` worker; answers carry a request id and path, and anything older than the latest request or for a file no longer selected is dropped. The sidebar's *Files* tab lists tracked files on a `ctrlgit-list-files` worker only when the tab is shown. The `git` binary on PATH is resolved once (`exec::find_system_git`); `exec::find_git` returns the executable chosen in Settings instead when one is set (`exec::set_git_executable`, applied every frame like the in-process reader toggle; Settings changes it once a typed path is confirmed with Enter, not at every key). Commit details load on a `ctrlgit-commit-detail` worker (the inspector shows a spinner; stale answers are dropped). The diff and the details readers are `latest::LatestReader`s: one thread each, and a new request replaces the one waiting, so holding an arrow key reads the commit it stops at instead of a read per commit passed. Local operations that change the index or working tree — stage/unstage (files, all, selected lines), commit, checkout, the dialogs' jobs and confirmed destructive actions — go through a `ctrlgit-local-git` worker per repository (`queue_local_job`, `app/repo_work.rs`): they never block the window, run strictly in click order (a commit cannot overtake the staging clicked before it), and trigger a single refresh when the repository's queue drains, dropping the refresh that was in flight. Network operations keep using `run_git_action_async`. Every write to a repository — local job, Git action, background fetch — first takes that repository's write lock (`repo_work::WriteLocks`), so two git commands that write never run at once in one repository (they used to collide on `index.lock`). Saving a conflict's Output, marking files resolved, keeping a version, *Restart* and the rerere toggle are local jobs as well, and so are the `git config` writes of the Settings cards: no write runs on the UI thread. While a conflict is saved or a version kept (`conflict_jobs`) the merge tool shows its file read-only. A conflict is opened by one path, whoever asks (`app/conflict_opening.rs`): its versions are read on a thread, one at a time, the last one asked opens, and not if the user shows another commit, file or view meanwhile (another tab stays in front, and it opens behind). A Save and a version kept carry the index entries the conflict was opened with, *Mark resolved* the operation's step: a job that runs after a skip or a continue, and finds another conflict of the same file, refuses. The writes run inside `exec::cancellable` with the repository's cancel flag: the toolbar's **Cancel** sets it, the git running stops with what it started (its process group gets `SIGTERM`, so git removes its lock files, then `SIGKILL`; on Windows the processes of the job object git was started in are stopped (but git's own daemons), then `taskkill /T /F` stops git's process tree), and what is queued after it fails at once. *Remove Git Lock File* is offered only while no git of CtrlGit's runs in the repository. Leaving a repository lets go of what the in-process reader keeps of it (`inproc::forget_repository`: its pooled gix handles and their caches, its cached reads).
9. **Loading more commits** (`repo::load_more_history`): a full refresh leaves in `RepoState::history` a `HistoryCursor`: the in-process walk (`inproc_state::LogWalk`: its date-ordered queue and the commits seen) or, when git walks, the commits shown so it continues with `git log --skip`, plus the commits walked past the last row and the history fingerprint. Scrolling to the end (or selecting a commit not loaded) takes the cursor out of the state and reads the next page on a `ctrlgit-bg-history` thread; the page is appended to the rows (tagged with `graph_rows_epoch`, so a page for rows read again meanwhile is dropped) and the page's lanes are continued on the `ctrlgit-bg-history` thread (4.1; on the UI thread with `GraphLanes::extend` only when that layout does not continue the rows) instead of laying out every row again. A page gives exactly the rows a full read of as many rows gives. The walk reads ahead (`lookahead`, as many commits as there are rows, between 2 000 and 10 000) and the page is cut (`HistoryWalk::page_len`) where no commit still to come has a parent in it: git's order is by date alone, so a commit dated before its parent (clock skew: 396 pairs in the first 800 000 commits of the Linux kernel) comes after it, `children_before_parents` puts it first, and a page appended to rows already shown cannot move a parent that is in an earlier page. The page grows to hold both (a few rows more than asked for; `commit_limit` counts the rows really loaded, and the first read of a limit does the same). The page also keeps at least one commit waiting after it, reading further when it took in everything read, since that commit is what tells `has_more`. A full read of as many rows can see a child out of reach before the pages do and bring it up above its parent (the page that reaches the child asks for that read too). Where it still can't — the fingerprint moved, a child further from its parent than the lookahead, a stash based on a commit of the page in solo mode (a tip of the full read), an in-process walk that git must take over — it answers `Reload` and the state is read again whole, as before, its rows laid out on the refresh's thread (4.1). A commit chosen elsewhere goes through `app/graph_jump.rs`: its place is counted in the graph shown (`GraphView::commit_down`) and the pages up to it are read, or the graph is read again from it down (`Scope::From`, kept with the tab in `GraphPlace`), or a line above the graph says why not. A parent that is not in the repository ends its line of the walk, not the walk (`LogWalk::missing_said`, `UnreadPart::cut_short`). Every action ends in a full refresh, and most (staging, discarding) leave the history as it was. The rows are a `rows::Rows`: a list of shared commits (`Arc<Row>`), copied by its handle, that carries which read of the history it is of (`HistoryRead`: the files' fingerprint, the commits the references were read at, the cuts, what was walked). The window gives its rows and cursor to the refresh (`rows::Shown`); a full read whose `HistoryKey` is theirs gives back the very list, whatever pages came after, and the window keeps the lines it has (`CtrlGitApp::keeps_the_graph`); another one walks with the commits at hand (`rows::Known`), reading from their objects only those it lacks. A row is given again only when the walk in process read it (`WalkedAt`): git writes other parents for the commits of a path and of a history cut. Nothing else keeps the rows: they go with the tab that shows them, a refresh still reading them included. `F5` (`ReadsFromNothing`) takes none of it. `tests/history_pages.rs` compares every page with a full read, in process and with git.
10. **Repository Cache**: when the app switches repository (into a submodule and back, or between recent repositories) it keeps up to 16 recently left `RepoState`s (`REPO_CACHE_SIZE`) with their `RefreshCursor`. Returning shows the cached state immediately and starts an incremental refresh; the cursor's fingerprints decide whether history, the working tree or submodules changed while the repository was not shown.
11. **Dialogs opened by background answers** (`app/open_dialog.rs`): an answer that arrives after the click that asked for it never replaces what is on screen. The answers of `read_then` are applied through `apply_answer`, which holds the dialog on screen aside while the answer runs and hands what it opened to `offer_modal`, however it opened it; the answers taken from the channels each frame (`app/messages.rs`) call `offer_modal` themselves, and a test (`background_answers_open_dialogs_only_through_offer_modal`) refuses a `prompt_modal = Some(` there. `offer_modal` shows the dialog when nothing is on top (another dialog, the palette, a window, a popup) and otherwise queues it in `pending_modal`, shown in the order they came as each is answered; switching repository drops the queue. A question the same as the one on screen, set aside or queued (its `Debug` form) is not asked twice, and a read whose answer asks or acts (`read_once_then`: the drop plan, the undo of a stash apply, a force push's destination, a reword's message, the nested repositories a Stage covers) runs once at a time, so Delete held down or a double click asks once. The dialog set aside while an answer runs is still seen by the answer's own checks (`dialog_open`, `dialog_on_top`).
12. **Dialogs belong to their repository** (`app/open_dialog.rs`, `app/repo_windows.rs`): a dialog asks about the repository shown where its action started, and runs there only. It is born with that root: `open_dialog(root, modal)` is the one place a dialog opens (`offer_modal` and `show_dialog_over` go through it, and so does a dialog that hands over to another, which `render_prompt_modal` gives back in `handed_over`), with the root taken where the action started (the repository shown on the click, or the one a background read was asked in); it gives the dialog its root (`prompt_modal_root`) and a number of its own (`prompt_modal_instance`), and a root that is no longer the one shown opens nothing and the status says so (every caller passes the repository shown, or a background answer's, which is applied only while that repository is shown; the dialog a stale dialog hands over to is the one case it can stop). A test (`crates/ctrlgit-ui/tests/dialog_openings.rs`) reads the sources and refuses a dialog written anywhere else, tests apart: into `prompt_modal`, its root and number, `answer_under_dialog` or `pending_modal`, through a `&mut` handed on, or a `PromptModal` written in place through a reference. `bind_dialog`, called at the start of each frame, before the dialog is drawn, while an answer is applied and before the repository shown changes, clears the root of a dialog closed and gives one to a dialog a test put on screen by hand; `pending_modal` holds each waiting dialog with its root, and only the shown repository's are shown. `open_repository_now` closes a dialog of the repository it leaves, whatever its kind, and drops the waiting ones (the status bar names each one closed), and what a dialog's button hands back (`DialogRun`) runs in the dialog's repository: `run_dialog` (`app/dialog_runs.rs`), the one function that runs an answer, gets the dialog's root, drops the answer when that root is no longer the one shown (the last line of defence: a switch has closed the dialog), and hands the root to each action, which works there: its git commands, the jobs it queues (`queue_local_job_in`, `queue_retryable_job_in`, `queue_destructive_in`, `run_git_action_async_in`), the reads it starts (`read_then_in`) and the dialogs it opens (`open_dialog(root, …)`). The actions shared with clicks and menus take `root` too, and their old form passes the repository shown (`checkout_branch` calls `checkout_branch_in`). A test (`crates/ctrlgit-ui/tests/dialog_actions_root.rs`) follows the calls from `run_dialog` through the methods of `CtrlGitApp` (`self.f(…)`, `app.f(…)` in an answer's closure, `(*self).f(…)`, `Self::f`, `CtrlGitApp::f`) and refuses a reading of `self.repo_root` other than a comparison; it does not enter the functions that open or leave a repository by its path or draw the one shown (its `STOPS`, each with the reason), and it refuses a `DialogRun` taken apart (or renamed) anywhere else, anything but methods of the app in `dialog_runs.rs`, and the app handed to a function it can't follow. What a dialog does while it is drawn (its fields, a picker, the clipboard) touches no repository: what runs git goes through `DialogRun`, *Remove lock file* too. A dialog's buttons hand back only what it runs (*Edit Submodule*'s `SubmoduleRun`, *Merge* and *Rebase* of the conflict preview), not a whole menu's action, so the walk stays on what a dialog can do. What would switch repository under a dialog waits for it instead: a folder picked with *Open Repository* (the system's dialog is not modal), a repository a job opens (`JobFollowUp::OpenRepository`) and the answer of a trust check wait in `picked_folder_waiting` or for `something_on_top` to clear; dropped folders, the tabs, the back keys and the palette are stopped by the dialog itself. A dialog shown over another one (`show_dialog_over`: *Quit CtrlGit?*, *Close Repository Tab?*, *Leave This Repository?*) sets the one on screen aside at the front of `pending_modal`, so *Stay* gives it back as it was (a second *Quit CtrlGit?* updates the first), and the answer of *Test Patch* reaches a dialog set aside too. A dialog set aside keeps its number in `pending_modal` and comes back with it (0 marks one never shown, which gets a number when shown); the numbers come from a counter of their own (`dialog_numbers`), so the next dialog still gets a new one. A system picker opened by a dialog's **Browse…** is told back to the app (`dialog::DialogPickers`), which records who asked (`file_pick_asker`, `folder_pick_asker`: the dialog's root and number, the clone window, or Settings' default clone folder); the path picked goes to that dialog only, on screen or set aside (`dialog_numbered`), and is said not used once it is closed. The keyboard focus goes to a dialog's safe answer once per dialog (its number, its title, and again once the read it waits for is there: `waiting_for_its_read`). The app's own menus and windows that act on a repository are part of the model: the drop menu of a branch (`branch_drop_menu`, which carries its `root`) counts in `dialog_on_top`, so the keys, the palette and what would switch repository wait for it, `Esc` closes it alone, and a `DropMenuOutcome::Run` of another root is dropped, as a `DialogRun` is. `close_what_is_about_the_repository_left` (`app/repo_windows.rs`), called by `open_repository_now` and wherever a repository leaves the screen with none after it yet (a tab closed while the next one's trust check runs, the last tab removed), closes the dialogs (`close_dialogs_left`), that menu, the palette and its pick, *Create Pull Request* (a request already sent is said as such, not as unanswered), *Search Code*, *Range-Diff*, *Sparse Checkout*, the Settings page's questions about the repository (the pickers of a commit template and a signing key, *Turn On for This Repository…* of the file system monitor, *Force Unlock…* of an LFS lock: `SettingsState::close_what_is_about_the_repository_left`), and egui's popups, and returns the sentence naming each that asked something (said at once, and again after the next read when one follows). The windows with a root implement `RepoWindow` (its root, and what the status bar says when a switch closes it: `Closed::Unanswered`, `After` or `Silently`). The function names every field of `CtrlGitApp` in one pattern without `..`, and `SettingsState` and `LargeRepo`, which hold windows of their own, do the same, so a field added to any of them does not compile until it is put among what a switch closes or among the rest, with the reason it stays (a system picker that checks its root when it answers, the view that `swap_repo_view` keeps and `open_repository_now` resets). The states it names whole (the inspector, the sidebar, the graph, the palette…) and egui's memory are not looked into: a question about the repository added there is put in the registry by hand; the Settings page offers *Apply … to Current Repository* only once the repository's values are in its fields (`identity_of_repository_shown`); the windows still close themselves when their `root` is not the one shown. A read of `read_once_then` is one at a time per repository and name (`reads_in_flight`), so a read of a repository left never holds back the same click in the next one. *Save This Version As…* (the system's dialog, not modal) carries its root, and a place chosen once another repository is shown saves nothing.

---

## 6. UI Event Flow

Panels don't change the repository themselves. `render_sidebar`, `render_graph_canvas` and `render_inspector` return action enums (`SidebarAction`, `GraphAction`, `InspectorAction`); the app matches on them — `SidebarAction` in `dispatch_sidebar_action` (`app/actions.rs`), `GraphAction` and `InspectorAction` in `app/graph_tab.rs` — and calls `ctrlgit-core`. The command palette (`modals/command_palette.rs`) lists `PaletteCommand`s whose `unavailable` reads a `PaletteContext` the app fills from the state it holds (`palette_context`, no git or disk), runs them in `execute_palette_command` through the same methods the buttons call, and asks what a command acts on in a second step (`open_pick`, answered in `handle_palette_pick`). Shortcut names come from `keys.rs` (`Shortcut::label`, per platform) for the menus, tooltips, palette and the Keyboard Shortcuts page; `app/git_check.rs` checks the git executable on a thread when it changes. The Settings page asks the same way: what it wants run (`request_identity_apply`, `request_signing_apply`, `request_lfs_action`, `request_forget_credentials`, the folder and file pickers) is taken by `ui()` on the next frame. Actions that need input open a `PromptModal`; actions that can lose work go through `DestructiveAction` and `request_destructive`, which asks for confirmation unless the matching `ctrlgit.confirm.*` setting is turned off.

Panels also read on their own, without changing anything: from files on the UI thread, cached (`.gitattributes` for Git LFS), and on threads of their own (the rerere cache and `MERGE_RR` in the conflicts panel, the command palette's file list, git's configuration and the Git LFS state in Settings).

---

## 7. Testing

All tests use the real `git` binary on temporary repositories and never touch the user's repositories or configuration:
- `crates/ctrlgit-core/tests/`: integration tests for operations, parsers, conflicts, push/stash workflows, configuration and the watcher.
- `crates/ctrlgit-ui/src/app/e2e_tests/`: headless end-to-end tests, one file per topic (`branches.rs`, `diffs.rs`, `stash.rs`, ...) and the harness in `mod.rs`. A `Driver` feeds synthetic pointer and keyboard events through the same `logic` + `ui` path eframe uses and locates widgets through AccessKit labels. Each test runs in a child process with `XDG_CONFIG_HOME`/`HOME` pointing to a temporary folder and `CTRLGIT_CONFIG_DIR` to a folder inside it (on Windows and macOS only that variable keeps the real `config.json` out of reach), and looks for the hosting and AI CLIs only in a folder of that area (`forge::CLI_PATH_ENV`, `CTRLGIT_CLI_PATH`), so the ones installed on the machine never run, and keeps the bin's stand-in there too (`trash::STAND_IN_DIR_ENV`, `CTRLGIT_TRASH_DIR`): the area is removed whole. The benchmarks start the app with `bench_config` (no background fetch, CI statuses, pull requests, avatars or update check) and no CLI.
- `crates/ctrlgit-ui/tests/`: public-API UI tests, the merge tool's, and tests that read the sources of `ctrlgit-ui`
  (action names, where dialogs open, the root a dialog's action runs in, a reason on every control turned off).

CI (`.github/workflows/release.yml`) runs `cargo test --workspace --locked --no-fail-fast` on Linux, Windows and macOS for every push to `main` and every pull request, and before any release build. A `v*` tag builds the packages of the three systems, checks them and publishes the release; the commit of a release (`chore: release v…`) runs no tests on `main`, because its tag does.

---

## 8. Context and Containers

Two views of what CtrlGit talks to and what runs, in the C4 model's first two levels. The modules graph of section 9
is the third; the code is the fourth.

### Context: who and what CtrlGit talks to

```mermaid
flowchart LR
  user([Person: a developer<br/>uses git every day, large repositories])
  app[System: CtrlGit<br/>Rust desktop app, egui and wgpu]
  git[External: git<br/>installed, 2.39 or newer recommended]
  helpers[External: what git starts<br/>ssh, git-lfs, Git Credential Manager,<br/>credential helpers, hooks, filters]
  curl[External: curl<br/>installed]
  cli[External: gh and glab<br/>when installed]
  keychain[(OS: keychain<br/>Secret Service, Keychain, Credential Manager)]
  bin[(OS: Recycle Bin / Trash)]
  tools[External: file manager, system terminal,<br/>external editor, diff and merge tools]
  files[(CtrlGit's files<br/>config.json, commit-messages.json, window.ron, avatars)]
  subgraph untrusted [Not trusted: what a repository or a server sends]
    repos[(Repositories on disk<br/>working tree, .git, hooks, config)]
    hosting[External: hosting service APIs<br/>GitHub, GitLab, Bitbucket, Azure DevOps]
    ai[External: AI providers<br/>HTTP APIs, Ollama, CLI agents]
    web[External: avatars and the update check<br/>Gravatar, GitHub]
  end
  user -->|clicks, keys, drops| app
  app -->|runs commands, reads stdout, logs each in the Git Console| git
  git -->|starts| helpers
  git -->|reads and writes| repos
  app -->|reads in process with gix; writes its own files in .git| repos
  helpers -->|questions back to the window: askpass, credential helper| app
  app -->|HTTPS requests, URL and token on stdin| curl
  curl -->|REST, JSON| hosting
  curl -->|requests| ai
  curl -->|requests| web
  app -->|lists and checks out pull requests| cli
  cli -->|REST| hosting
  app -->|tokens, keys, credentials| keychain
  app -->|discarded files| bin
  app -->|opens folders, files, links; starts tools| tools
  app -->|settings, history, window, cache| files
```

A repository's own configuration can make git run programs (filters, hooks, `core.fsmonitor`, credential helpers):
CtrlGit reads it before anything else and opens such a repository only once the user trusts it (`trust.rs`). Every git
CtrlGit starts in a repository but `git config` runs with `core.fsmonitor=false`.

### Containers: what runs and what is stored

```mermaid
flowchart TB
  user([Person: a developer])
  subgraph proc [CtrlGit process]
    window[Window thread<br/>eframe: logic and ui each frame]
    workers[Worker threads<br/>refresh, Git actions, local Git worker per repository,<br/>readers, background fetch, watcher]
    askserver[Askpass server<br/>Unix socket in a 0700 folder; loopback TCP on Windows]
  end
  askclient[CtrlGit executable, started by git<br/>askpass client, credential helper, diff tool launcher]
  gitp[git processes<br/>and the ssh, git-lfs, hooks they start]
  curlp[curl processes<br/>one per request or batch of pages]
  clip[gh, glab, AI CLI agents<br/>child processes]
  pty[Shells in pseudo-terminals<br/>the terminal drawer]
  config[(config folder<br/>config.json, .bak, commit-messages.json, window.ron)]
  cache[(cache folder<br/>avatars)]
  gitdir[(Git directory<br/>ctrlgit/remote-tags, ctrlgit-stash-applied,<br/>ctrlgit-set-aside, ctrlgit-rebase, ctrlgit-reword,<br/>rebase-merge/ctrlgit-drop, ctrlgit-integrate)]
  keychain[(OS keychain)]
  user -->|events| window
  window -->|jobs, requests over channels| workers
  workers -->|answers over crossbeam channels, read each frame| window
  workers -->|spawn, stdin, stdout, cancel by process group| gitp
  gitp -->|GIT_ASKPASS, credential.helper| askclient
  askclient -->|question and token over the socket| askserver
  askserver -->|dialog, answer| window
  workers -->|spawn, URL and token on stdin| curlp
  workers -->|spawn| clip
  window -->|keys typed, screen read| pty
  window -->|save on change and on exit| config
  workers -->|pictures| cache
  workers -->|records of operations| gitdir
  workers -->|secrets, debounced| keychain
```

## 9. Modules and who may use whom

The crates, and the main modules of each, as they are. `apps/ctrlgit` uses both crates; `ctrlgit-ui` uses
`ctrlgit-core`; `ctrlgit-core` uses no UI crate. Edges marked `X` are in the code and should not be there; they are
listed under the graph.

```text
apps/ctrlgit (main.rs: the window, or askpass / credential helper / diff tool launcher when git starts it)
   │
   ├──────────────────────────────► ctrlgit-ui
   │                                   app (CtrlGitApp: state, logic(), ui(), handlers, job queues, messages)
   │                                     │ draws and reads actions back from
   │                                     ▼
   │                                   views: sidebar, graph, inspector, modals, settings, markdown,
   │                                          rebase_editor, bisect_panel, terminal, splash
   │                                     │ use
   │                                     ▼
   │                                   kit: theme, buttons, toggles, icons, fit, scroll, popup, disclosure, keys, labels, view_state, …
   │                                     │
   │       app ──────────────────────────┼──► ctrlgit_core::ops, repo, config, forge, ai, …   (handlers, on threads)
   │       views ── reads ───────────────┼──► ctrlgit_core::ops (cached reads)                       (1)
   │       app, inspector ───────────────┼──► ctrlgit_core::git::exec (cancel flags, hooks switches) (2)
   ▼                                     ▼
ctrlgit-core
   services:  forge, forge/, hosting/, ci_status, avatars, ai, update_check     (HTTPS through curl)
   settings:  config, secrets, credential_cache, account_credentials, askpass, ssh/, trust, trust_keys
   state:     repo (RepoState, refresh, history pages), prefetch, watcher, remote_tags
   actions:   ops/ (one module per subject; working_tree_guard), interactive_rebase, bisect, hooks,
              mergetool, difftool, commit_message
   git layer: git/ (exec, inproc*, parse, gitdir, discover, status_choice, left_locks, extensions, submodule_url,
              untracked_walk)
   pure:      text_diff, inline_diff, hex_diff, conflict_text, fuzzy, encoding, autolinks
   data:      types, error

   intended direction:  services, settings ─► state ─► actions ─► git layer ─► data
   in the code also:
     git layer ── X ──► repo, ops        (git/ calls repo::working_status, repo::get_commit_detail,
                                          ops::diff_context_lines, ops::PushRefusal, ...)          (3)
     data      ── X ──► ops, repo, git   (types.rs names ops::StashApplied, repo::HistoryCursor, ...) (4)
     repo ◄──── X ────► ops              (each calls the other)                                    (5)
     config ◄── X ────► forge, hosting   (config remembers the forge hosts; forge reads config)    (6)
     config ◄── X ────► secrets          (config fills and hands back the secrets;
                                          secrets reads the config's types)                        (7)
```

1. Views read through `ctrlgit_core::ops` on their own: cached file reads on the window thread (`.gitattributes`) and
   reads on threads of their own (section 6).
2. The UI sets and reads `git::exec`'s switches directly (cancel flags, hooks off for a retry, the git executable);
   these are control, not git commands.
3. Edges (3) to (7) are cycles between modules of `ctrlgit-core`. The crate compiles as one unit, so nothing breaks, but a module of
   the git layer cannot be read or tested without the state and the operations above it.

Each edge marked `X` is a gap, for the roadmap to take where it pays ([decision D1](spec/decisions.md)).

## 10. From an action to its effect

The path of an action that runs git, for example *Delete Branch* from a branch's menu, *Stash Changes…* from the
palette or *Discard* in the Unstaged list:

1. **Input.** A view returns an action (`SidebarAction`, `GraphAction`, `InspectorAction`, a `BranchAction` of
   `branch_menu.rs`) or a palette row runs `execute_palette_command` (once `PaletteCommand::unavailable` said it can
   run), or a key reaches `app/shortcuts.rs` (names from `keys.rs`). All end in the same `CtrlGitApp` method,
   `dispatch_sidebar_action` (`app/actions.rs`) or its neighbours in `app/graph_tab.rs` and the file of the area.
2. **What the handler knows.** It decides from the state the app already holds (`RepoState`, the selection). When it
   needs git first (a drop's plan, where a force push goes, a reword's message), it starts `read_then_in` or
   `read_once_then` on a `ctrlgit-read-*` thread (`app/click_reads.rs`) and goes on when the answer arrives.
3. **Questions and confirmation.** A question is a `PromptModal` opened through `open_dialog(root, …)` or, from a
   background answer, `offer_modal` (`app/open_dialog.rs`): the dialog belongs to the repository where the action
   started. An action that can lose work goes through `request_destructive(DestructiveAction)`, which asks unless its
   `ctrlgit.confirm.*` setting is off; for the working tree the question shows the guard's preview
   (`ops::working_tree_preview`). The answer runs through `run_dialog` (`app/dialog_runs.rs`), in the dialog's
   repository only.
4. **Queued.** `remember_before_writes` keeps what the working tree held; Redo is cleared. A local write goes to
   `queue_local_job_in` (or `queue_destructive_in`, `queue_retryable_job_in`): the repository's `ctrlgit-local-git`
   worker, in click order. A network or long action goes to `run_git_action_async_in`, one per repository on a
   `ctrlgit-git-action` thread. The status bar says `label…`; the action bar shows a spinner and **Cancel**.
5. **On the thread.** The work takes the repository's write lock (`repo_work::hold`), runs inside
   `repo_work::run_caught` (a panic becomes an error that still answers) and `exec::cancellable` (the repository's
   cancel flag), and calls `ctrlgit_core::ops::<area>::<verb>(root, …)`.
6. **git.** The core function builds the command line and runs it through `git/exec.rs` (`git_exec`, `git_command`):
   no terminal prompts, CtrlGit as askpass and last credential helper, `core.fsmonitor=false`,
   `log.showSignature=false`, the SSH mode of
   Settings. Each command is recorded in the Git Console's log (the last 120: command line, time, duration, exit
   status, the start of stdout and stderr). A question git or ssh asks comes back to the window through the askpass
   server and its dialog (`askpass_dialog.rs`).
7. **Result.** The answer comes back over a channel and `logic()` takes it (`app/messages.rs`): the status message
   (`set_status`; a failure stays 15 seconds and opens the Git Console when clicked), a dialog for what comes next
   (a refused push, conflicts, a hook that stopped it, what a cancel left half done: `writes_ended`).
8. **Undo.** The app keeps no journal: `ops::undo` reads `HEAD`'s reflog, which git wrote. A drop of commits marks its
   entry `ctrlgit-drop`; a stash applied in conflict leaves `ctrlgit-stash-applied` in the Git directory for *Undo
   Stash Apply*; a discard went to the bin (D7). What Undo cannot take back it refuses, saying why.
9. **Read again.** `refresh_after_git_action`, or one refresh when a repository's local queue drains, drops the
   refresh in flight (its epoch) and starts a full one on `ctrlgit-bg-refresh`. Its answer replaces `RepoState` only if
   its epoch is still the current one. The watcher sees the Git directory change too; its event leads to an
   incremental refresh, which reads the status again and, when the history fingerprint has not moved since, nothing
   more.

## 11. Threads

| Thread | What runs there | How it talks |
| --- | --- | --- |
| Window (`main`) | eframe's loop: `logic()` (answers of every channel, timers, settings applied) and `ui()` (drawing), every frame; reads from memory, plus: cached file reads (section 6), the Init tab's folder check; no git (`exec::take_window_thread_work` counts it in the tests) | starts the others; reads their channels without blocking |
| `ctrlgit-bg-refresh` | a refresh (`repo::refresh_repo_state`: full or incremental), the graph's layout, HEAD's reachable rows and the graph search on scoped threads beside it | crossbeam channel, tagged with the refresh epoch |
| `ctrlgit-bg-history` | the next page of history and its layout | channel, tagged with `graph_rows_epoch` |
| `ctrlgit-local-git` (one per repository) | local writes in click order: stage, unstage, commit, checkout, the dialogs' jobs, confirmed destructive actions | job queue in, channel out; one refresh when the queue drains |
| `ctrlgit-git-action` (one per action, one action per repository) | fetch, pull, push, merge, rebase and other long actions | channel (`git_action_rx`) |
| `ctrlgit-bg-clone` | the clone of the Repositories window, cancellable | channel |
| `ctrlgit-auto-fetch` | the background fetch, prompts forbidden | channel |
| `ctrlgit-watcher` | `notify` on the Git directories; debounced (500 ms after the last change, at most one every 1.5 s) | unbounded channel, polled each frame |
| `ctrlgit-diff`, `ctrlgit-commit-detail` | the diff and the details of the selection (`latest::LatestReader`: the newest request only) | request id; stale answers dropped |
| `ctrlgit-compare`, `ctrlgit-compare-diff` | Compare's file list and diffs (`DiffQueue`, rewritten each frame in priority order) | queue and channels |
| `ctrlgit-read-*` | the reads a click asks for (`read_then_in`) | channel, applied by `apply_answer` |
| Readers of the views | file history, line history, blame, Search Code (`ctrlgit-grep`), lost commits, the palette's files, LFS state and locks, tag details, image and hex diffs, syntax colours (`ctrlgit-syntax`), side-by-side alignment (`ctrlgit-diff-align`), the Markdown preview (`ctrlgit-markdown`), Mermaid (`ctrlgit-mermaid`), SVG images (`ctrlgit-svg`), and others named `ctrlgit-*` | a channel each, or `worker::on_thread` read with `worker::answer_or` |
| `ctrlgit-prefetch` | reads ahead of the click: diffs and details around the selected commit | fills `inproc_cache` |
| `ctrlgit-avatars`, `ctrlgit-ci-status`, `ctrlgit-pull-requests`, `ctrlgit-update-check`, `ctrlgit-hosting-list` | requests to services through `curl` | channels; CI in batches of commits due |
| `ctrlgit-askpass` and `ctrlgit-askpass-question` | the askpass server: accepts git's and ssh's questions and credential exchanges | the question to the window over a channel; the answer back on the socket |
| `ctrlgit-secrets`, `ctrlgit-keychain`, `ctrlgit-ssh-passphrase` | reading the keychain at startup, writing what changed (debounced) | shared store under a lock |
| `ctrlgit-trash` | moving discarded files to the system's bin (COM on Windows) | called and waited on by the guard's job |
| `ctrlgit-trust-check`, `ctrlgit-git-check`, `ctrlgit-repo-health`, `ctrlgit-tool-probe`, `ctrlgit-editor-lookup` | the checks of a repository or a tool that must not hold a frame | `worker::on_thread`, or a cache refreshed in the background |
| `terminal-reader` (one per shell) | the pseudo-terminal's output into the `vt100` parser | the parser behind a mutex; a repaint request when the drawer shows it |
| `ctrlgit-free` | dropping what a new state replaces (old rows, hash index, lane store) | none |

Every thread that must answer runs its work inside `repo_work::run_caught`, except, so far, the history page thread
and Compare's file-list thread: after a panic on the first, the next scroll falls back to a full refresh; after one on
the second, Compare's spinner stays until the next comparison. Concurrency is bounded: one reader thread
per `LatestReader`, a fixed number of Compare readers, one Git action per repository, one CI batch at a time.

## 12. State

- **The window** (`CtrlGitApp`, `app.rs`): the settings (`config: AppConfig`), the repository shown (`repo_root`,
  `repo_state: Option<RepoState>`), the views' state (`graph_state`, `inspector_state`, the sidebar's, Compare's), the
  dialog on screen and those waiting (`prompt_modal`, `pending_modal`), the queues and what runs (`repo_work`,
  `git_actions`). What belongs to one repository (searches, filters, the commit message being written, a comparison)
  is a `RepoView` (`app/repo_view.rs`), kept per repository tab (`app/repo_tabs.rs`); the last 16 repositories left are
  kept with their `RefreshCursor` (`REPO_CACHE_SIZE`).
- **The repository** (`RepoState`, `ctrlgit-core/src/repo.rs`): made by `refresh_repo_state` on a thread and never
  edited by a view. It changes only in `logic()`: through the refresh answers (`app/messages.rs`, which replace it
  whole, `RefreshOutcome::Full`, or apply a working-tree snapshot, `RepoState::apply_working`), a page of history
  appended (`app/refresh.rs`, whose cursor is taken out of it while the page is read), and a cached state given back
  with its tab (`app/repo_tabs.rs`).
- **The settings** change through Settings and the actions that remember something (a recent repository, a hidden
  ref); each change saves (`config::save_config`, through `CtrlGitApp::save_settings`, which says a failure), and
  `on_exit` saves once more. A save rereads `config.json` under the lock of `config.json.lock` and writes a three-way
  merge of the settings as this process last read or wrote them (`AppConfig::file_base`), the file now and its own
  (`config_merge.rs`, D28); a file that could not be read is never written (`AppConfig::file_unread`, D29).
- **Inside `ctrlgit-core`, per process**: the Git Console's log (`exec`), the in-process reader's pooled handles
  and cache (`inproc`, `inproc_cache`), the status reader's timings (`status_choice`), the secrets (`secrets`), the
  session's credentials (`credential_cache`), the git executable chosen, the forge hosts known.
- **Persisted**: `config.json`, `commit-messages.json`, `window.ron`, the avatars, the keychain entries, the
  records CtrlGit leaves in a Git directory, and `ctrlgit_crash.log` in the temporary folder. Formats, versions and what happens to a damaged file:
  [stored data](spec/data.md).

## 13. Long work and cancellation

- **Cancel** in the action bar sets the cancel flag of the repository shown. The git running stops with what it
  started: on Unix its process group gets `SIGTERM` (git removes its lock files), then `SIGKILL` when
  some process of it is still there two seconds later (a git that may be running a hook gets `SIGINT` first, as
  `Ctrl+C` gives it, and ten seconds to end on it: twelve in all); on Windows the
  processes of the job object git was started in are stopped, then `taskkill /T /F` stops git's process tree. Every
  write queued after it
  fails at once (`exec::cancellable`).
- **What a cancel leaves**: a checkout or submodule update stopped halfway is said, with its files, and *Put Back* or
  *Finish Checking Out* is offered (`app/half_done.rs`); lock files a stopped git leaves are removed when they are its
  own (`git/left_locks.rs`), otherwise *Remove Git Lock File* is offered once nothing of CtrlGit's runs there. A `git
  diff` stopped while it refreshes the index can leave `index.lock` on Windows (measured in `bench_cancel_diff_lock`).
- **A clone** cancelled removes what it downloaded and returns at once even when the transport hangs; on exit a clone
  still running is cancelled and given 3 seconds: the two its processes may take to stop, and one for its files.
- **Reads that can be outrun** are never cancelled one by one: a `LatestReader` reads only the newest request, Compare's
  `DiffQueue` is rewritten every frame, and an answer whose epoch, request id or rows are no longer current is dropped.
- **Long reads come in parts**: history in pages (`repo::load_more_history`), Search Code streamed with a limit, line
  history streamed until cancelled, syntax colours published every 150 ms (`PUBLISH_EVERY`), a Markdown file parsed on a worker, Mermaid with a time limit on its layout.
- **Requests to services** (`curl`) can be stopped (`forge::curl_request_stoppable`, the AI requests); the background
  fetch runs with prompts forbidden, so it never waits for an answer.
- **On exit** (`on_exit`): the settings are saved, a passphrase and the secrets get up to 2 seconds each to reach the
  keychain, the askpass socket is removed, the no-hooks folder is removed.

## 14. Where things are

| You want to change | Look in |
| --- | --- |
| The git command an operation runs | `crates/ctrlgit-core/src/ops/<area>.rs` (`add-git-operation` skill) |
| How git is started: environment, `-c` flags, cancellation, the Git Console's log | `ctrlgit-core/src/git/exec.rs` |
| A read done in process instead of git | `git/inproc.rs`, `inproc_state.rs`, `inproc_walk.rs`, `inproc_push.rs`; compared in `tests/inproc_vs_cli.rs` and `tests/inproc_setting.rs` |
| How git's output is parsed | `git/parse.rs` |
| What a refresh reads, and when the history counts as changed | `repo.rs` (`refresh_repo_state`, `load_more_history`), `git/gitdir.rs` (`history_fingerprint`) |
| When refreshes happen | `ctrlgit-ui/src/app/refresh.rs`, `ctrlgit-core/src/watcher.rs` |
| What a button, a menu or a drag does | `app/actions.rs`, `branch_menu.rs`, the file of the area in `app/` |
| A command of the palette | `modals/command_palette.rs` (`PaletteCommand`, `unavailable`), `execute_palette_command` and `handle_palette_pick` in `app/actions.rs` (`feature-completeness` skill) |
| A keyboard shortcut | `keys.rs` (the one source), `app/shortcuts.rs` |
| A question or a confirmation | `app/prompt_modal.rs` (`PromptModal`, `DestructiveAction`), `app/open_dialog.rs`, `app/dialog_runs.rs` |
| What happens when a thread answers | `app/messages.rs` |
| Anything that deletes or rewrites working-tree files | `ops/working_tree_guard.rs`, and only there (`tests/working_tree_rewrites.rs`); the commands that write by another road (`reset --keep`, `apply --3way`, a prune) and the files CtrlGit deletes itself are counted, with what keeps the user's work, in `tests/other_ways_to_lose.rs` |
| Whether there is a commit yet | `git/head.rs`, and only there (`tests/head_reads.rs`) |
| What a refresh could not read | `unread.rs` in ctrlgit-core (`RepoState::unread`), said by `app/unread.rs` |
| Undo and Redo | `ops/undo.rs` (`git-semantics` skill) |
| A setting | `config.rs` (`AppConfig`), `settings/<section>.rs` (`add-setting` skill) |
| A file CtrlGit keeps between runs | `config.rs`, `commit_message.rs`, `window_state.rs`, `avatars.rs`, `remote_tags.rs` ([stored data](spec/data.md)) |
| Tokens, keys and credentials | `secrets.rs`, `credential_cache.rs`, `account_credentials.rs` |
| A question git or ssh asks | `askpass.rs`, `askpass_dialog.rs`, `apps/ctrlgit/src/main.rs` |
| A request to a hosting service | `hosting/`, `forge.rs`, `forge/create_pr.rs`, `ci_status.rs` |
| Which repositories must be trusted | `trust.rs`, `trust_keys.rs`, `trust_nested.rs`, `app/repo_tabs.rs` |
| The commands a stopped rebase may run, and the options of a stopped patch | `ops/commands_ahead.rs`, `app/commands_ahead.rs` |
| How a file git keeps in its folder is read | `git/gitdir.rs` (`state_text`, `regular_bytes`, `refuse_a_file_never_read`) |
| SSH modes, keys, `known_hosts` | `ssh/` |
| The AI assistant | `ai.rs`, `inspector/conflict_merge/ai.rs` |
| The graph's lanes, and their drawing | `graph/lanes.rs`, `graph/lane_store.rs`, `graph/full_layout.rs`; `graph/canvas.rs` |
| The diff viewer and the file view | `inspector/diff_view.rs`, `inspector/code_view.rs`, `inspector/code_editor.rs` |
| The merge tool | `inspector/conflict_merge/`, `app/conflicts.rs`, `app/conflict_opening.rs` |
| Compare | `app/compare_view.rs` |
| Colours, fonts, sizes | `theme.rs` (never a hard-coded `Color32`) |
| The window's place and size | `window_state.rs`, `apps/ctrlgit/src/windows_window.rs`, `placement.rs` |
| A number on a hot path | the `performance` skill, `crates/ctrlgit-core/tests/bench_*.rs`, `app/e2e_tests/bench.rs`, `perf_report.rs` ([quality](spec/quality.md)) |
| An end-to-end test | `crates/ctrlgit-ui/src/app/e2e_tests/` (`write-tests` skill) |
