# The product

CtrlGit is a desktop git client for people who use git every day on large repositories: a commit graph, the working
changes and their diffs, and every git operation a professional GUI offers, in one native window. It runs on Windows,
Linux and macOS, starts in under a second, and stays responsive on repositories of hundreds of thousands of commits and
on Windows machines whose antivirus makes each git process slow. It shells out to the installed `git` for everything
that changes a repository and reads most of what it shows in-process (gitoxide).

The behavior the user meets is described in [USER_GUIDE.md](../USER_GUIDE.md); this page names the parts of the window
so that the cards can say where a feature is, and the [catalog](features/README.md) has one card per feature.

## Who it is for

- **Developers on large repositories**, who need the graph, the diffs and the operations to stay fast where other
  clients stall (sparse and partial clones, very long histories, many refs).
- **Windows users with an antivirus**, where every process start and file open costs tens of milliseconds.
- **People who know git**: an action does what `git` and the established GUIs do (the `git-semantics` skill), shows
  the command it runs in the Git Console, and asks before it loses anything.

## The window

```text
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ File  Repository   repo › branch   [Graph] [Compare]  repo tabs …          ⚙  ◧ sidebar  ◨ insp │  top bar
│ ↶ Undo ↷ Redo │ Fetch▾ Pull Push │ Branch Stash Pop │ Terminal Editor Folder Search │ running…  │  action bar
├───────────────┬──────────────────────────────────────────────────┬──────────────────────────────┤
│ Refs | Files  │ banners (operation in progress, git check, solo)  │ commit info / working changes│
│ LOCAL         │ ● WIP (working changes)                           │ Unstaged · Staged · Conflicts│
│ REMOTE        │ ● commit  branch chips  author  date  SHA          │ commit box                   │
│ TAGS          │ ● commit                                           │ ──────────────────────────── │
│ STASHES       │ ● stash                                            │ diff / file / blame / history│
│ WORKTREES     │ …                                                  │ merge tool (conflicts)       │
│ SUBMODULES    │                                                    │                              │
│ PULL REQUESTS │                                                    │                              │
├───────────────┴──────────────────────────────────────────────────┴──────────────────────────────┤
│ Terminal / Git Console drawer (optional)                                                     │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ status message                                    − 100% +   Terminal   >_ Git Console ⚠n   │  status bar
└──────────────────────────────────────────────────────────────────────────────────────────────┘
```

- **Top bar**: the *File*, *Repository*, *View* and *Help* menus (gathered under *File* when the window is too narrow),
  the repository and branch names (the repository name shows the Repositories view), the *Graph*, *Compare* and
  *Reflog* tabs, the repository tabs, the Settings gear and the panel toggles.
- **Action bar**: Undo and Redo, Fetch (its arrow picks Fetch or a pull mode), Pull, Push (right-click for *Push To…*),
  Branch, Stash, Pop, Terminal, Editor, Folder and Search; while git runs, a spinner with the command's name and
  **Cancel**.
- **Sidebar** (left): the **Refs** tab, with the sections LOCAL, REMOTE, TAGS, STASHES, WORKTREES, SUBMODULES and
  PULL REQUESTS, each with its eye to hide refs from the graph; the **Files** tab, the tree of the repository.
- **Graph** (centre): the commit graph with the WIP row for the working changes on top, the branch, tag and stash
  chips, the Author, Date and SHA columns, and banners above it (an operation in progress, the git check, solo view,
  first-parent view, an out-of-date view of the working tree).
- **Inspector** (right): the commit selected (message, files, diff), or the working changes (Unstaged, Staged, Locally
  Ignored and Conflicts lists, the commit box); the diff viewer, the file view, blame and history; the merge tool for a
  conflicted file; the bisect view and the operation panel.
- **Compare** (tab): two revisions side by side, every changed file in one scrolling stream.
- **Reflog Explorer** (`Ctrl+H`): the reflog of `HEAD` or of a ref, and the lost commits.
- **Drawers** (bottom): the integrated **Terminal** and the **Git Console**, the log of every git command run.
- **Status bar**: the status message (a failure stays 15 seconds and opens the Git Console when clicked), the zoom,
  the Terminal and Git Console toggles.
- **Dialogs**: the Repositories window (Open, Clone, Init, hosting accounts), Create Pull Request, Add Worktree, Sparse
  Checkout, Range-Diff, Search Code, the prompts of each operation, and the confirmations of destructive ones.
- **Command palette** (`Ctrl+Shift+P`): every action by name, with why it cannot run now; `Ctrl+P` opens a file.
- **Settings** (`Ctrl+,`): a page that replaces the workbench, with the pages General (Large Repositories at its
  end), Appearance, Git & Identity, Cloud & Forge Integrations, SSH, Graph View, Submodules & Worktrees, Git LFS,
  Diff, Blame & Merge, Editor & Line Endings, External Tools, Confirmations, AI Assistant and Keyboard Shortcuts.

## Settings

The settings are one JSON file, `config.json`, in the platform's configuration folder (`~/.config/ctrlgit/` on Linux,
`~/Library/Application Support/ctrlgit/` on macOS, `%APPDATA%\ctrlgit\` on Windows), or in the folder named by
`CTRLGIT_CONFIG_DIR`. Every key starts with `ctrlgit.` and is camelCase; most are `ctrlgit.<area>.<name>`
(`ctrlgit.lfs.autoPrune`), some older ones have no area (`ctrlgit.sidebarWidth`, `ctrlgit.recentRepos`), and new keys
always name one (rule R7.2 of the [code rules](code-rules.md)). Every key is optional: a missing key takes its default, an unreadable value resets only that key and the file is kept as
`config.json.bak`. The file carries `ctrlgit.configVersion`; older versions are migrated when read. Secrets (tokens,
API keys, passphrases) are never in it: they are in the system's keychain. The declaration is the `AppConfig` struct
of `crates/ctrlgit-core/src/config.rs`; the [settings page](features/settings.md) lists every key with its default and
the cards it changes.

Some state is kept per repository inside the same file (hidden refs, first-parent view),
keyed by the repository's path. The commit messages written in each repository are in `commit-messages.json`, beside
it. See [stored data](data.md).

## What stays the same

The promises every change keeps, whatever it adds:

- **Git decides.** CtrlGit never reimplements what git does to a repository: it runs `git` with the same flags a user
  would type, and shows the command in the Git Console. In-process reads (gitoxide) only read, and fall back to git
  where they cannot answer exactly as git would.
- **Nothing lost without asking.** An action that throws work away (discard, hard reset, force push, drop, clear
  stashes, delete a branch not merged) says what it loses and asks first, unless the user turned that confirmation off;
  most can be undone (`Ctrl+Z`).
- **The window never waits for git.** No git process and no filesystem probe runs per frame; work that runs git or
  reads many files runs on a background thread, can be cancelled, and the window keeps drawing.
- **Big is normal.** Lists and diffs are virtualized; history is loaded in pages; caches are bounded.
- **Set up inside the app.** Whatever a feature needs (an account, a tool, a key, git itself) can be set up from the
  window, and a feature that cannot run says why before it fails.
- **Same on every platform.** Windows, Linux and macOS behave the same; where they cannot, the guide says so.
