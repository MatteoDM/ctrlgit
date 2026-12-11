# The feature contract

How a feature of CtrlGit is shaped, how it is named, and the template of its card. The catalog in
[features/](features/README.md) has one card per feature, written in this form.

## The four kinds

| Kind | What it is | In CtrlGit today |
| --- | --- | --- |
| **Read** | Asks git, the disk or a service something and returns data. Changes nothing. | A function of `ctrlgit-core` (`git/inproc*.rs` in-process, `ops::*` through git, `forge`/`hosting` over HTTPS), with its parser in `git/parse.rs` or beside it. |
| **Operation** | Something the user does that changes the repository, a file, a setting or a service. | A function of `ctrlgit_core::ops::<area>` that runs git, called by a handler of `CtrlGitApp` (`crates/ctrlgit-ui/src/app/`), usually on a background thread, after the prompts and confirmations of `PromptModal`. |
| **View** | How state is shown and what the user can do there. | A drawing function of `ctrlgit-ui` (sidebar, graph, inspector, a modal) that returns actions (`SidebarAction`, `BranchAction`, …) or sets flags the app reads. |
| **Derivation** | Turns data into other data: lanes of the graph, a diff, a patch, a fuzzy ranking. | A pure function, mostly in `ctrlgit-core` (`text_diff.rs`, `ops/patch.rs`, `fuzzy.rs`) and `ctrlgit-ui/src/graph/lanes.rs`. |

A feature the user sees is usually one Operation or View plus the Reads and Derivations it uses; its card names them in
**Uses**.

## The shape today, and the target

**Today** a feature is spread over three places:

1. **The core function**, `ctrlgit_core::ops::<area>::<verb>(root: &str, …) -> AppResult<T>`. It builds the git
   command line, runs it through `git/exec.rs` (which logs it to the Git Console) and parses the result. It is not
   pure: it runs the process itself.
2. **The UI handler**, a method of `CtrlGitApp` in `crates/ctrlgit-ui/src/app/` (`actions.rs` and the file of its
   area), reached from a button, a menu, a drag, a key or the command palette. It opens the questions (a
   `PromptModal` or a dialog of `modals/`), asks the confirmation of a destructive action, sends the work to a
   background thread, and on its answer shows the status message, records what Undo needs, and refreshes.
3. **The palette command**, a `PaletteCommand` variant with its title, the reason it cannot run now
   (`PaletteCommand::unavailable`) and the same handler as the button (the `feature-completeness` skill).

The **Function** line of a card names the core function as it is, and **Implemented in** names the handler and the
view. There is no `features::` module and no engine that runs plans.

**The target**, for new code and for code that is changed anyway (decision [D1](decisions.md)): an operation decides
without running anything and returns what it needs next, so that it can be tested without git and its plan shown,
logged and undone by one engine:

```rust
pub fn create(context: &Context, answers: &Answers) -> Outcome
pub enum Outcome { Ask(Question), Read(Query), Refuse(Refusal), Run(Plan) }
```

Moving existing features to this shape is not planned as a whole; the [roadmap](roadmap.md) takes it area by area,
only where it pays.

## Identifiers

`area.action`, lower case, words joined by `-`: `branch.create`, `sync.force-push`. The identifier heads the card,
is used to refer to it from other cards and documents, and starts the name of its tests from now on
(`branch_create__refuses_a_taken_name`, rule [R11.1](code-rules.md)). When the action is a Rust keyword, another word
is chosen (`operation.continue-operation`).

### The areas

Every identifier starts with one of these prefixes; each area is one file of `features/`.

| Prefix | File | Covers |
| --- | --- | --- |
| `app.` | [app.md](features/app.md) | The window and its tools: command palette, quick file open, panels, zoom, Git Console, terminal drawer, status messages, startup animation, update check, shortcuts sheet. |
| `repo.` | [repo.md](features/repo.md) | Repositories: open, recent, clone, init, repository tabs, categories and the Repositories view, refresh and the watcher, reveal, terminal and editor, the git check, repositories that run commands of their own. |
| `graph.` | [graph.md](features/graph.md) | The commit graph: lanes, rows and chips, selection, columns, avatars, loading more history, find, path filter, first-parent, solo, hide and show refs. |
| `history.` | [history.md](features/history.md) | A file through time: file history, line history (`git log -L`), blame, the file at a commit, search code at a commit. |
| `reflog.` | [reflog.md](features/reflog.md) | The Reflog Explorer and the lost commits and dropped stashes. |
| `compare.` | [compare.md](features/compare.md) | Compare two revisions, range-diff. |
| `changes.` | [changes.md](features/changes.md) | The working changes: stage, unstage, discard (files, folders, lines), restore a file from a revision, locally ignored files, `.gitignore`, Git's view of the working tree. |
| `commit.` | [commit.md](features/commit.md) | Writing a commit: commit, commit and push, amend, template, previous messages, co-authors, sign-off and signing, reword. |
| `hooks.` | [hooks.md](features/hooks.md) | Git hooks: what a hook said, retry or continue without hooks, the hooks folder. |
| `diff.` | [diff.md](features/diff.md) | Showing a change or a file: diff viewer modes, changed words, wrap, encoding, find, Markdown preview, image and hex diffs, editing a file, external diff tool and editor. |
| `branch.` | [branch.md](features/branch.md) | Branches: checkout, create, rename, delete, upstream, fast-forward, clean up, drag and drop between branches, checkout with uncommitted changes. |
| `tag.` | [tag.md](features/tag.md) | Tags, local and remote: create, delete, push, check out. |
| `remote.` | [remote.md](features/remote.md) | Remotes: add, rename, remove, edit URL, prune. |
| `sync.` | [sync.md](features/sync.md) | Fetch, background fetch, pull and its modes, push, push to, force push with lease, a refused push, cancel. |
| `merge.` | [merge.md](features/merge.md) | Merge a branch, preview the conflicts of a merge or a rebase. |
| `rebase.` | [rebase.md](features/rebase.md) | Rebase onto, interactive rebase, drop commits, update refs of stacked branches. |
| `pick.` | [pick.md](features/pick.md) | Cherry-pick and revert. |
| `reset.` | [reset.md](features/reset.md) | Reset a branch to a commit (soft, mixed, hard, keep), check out a commit. |
| `operation.` | [operation.md](features/operation.md) | An operation in progress: continue, skip, abort, the operation panel and banner, stale lock files. |
| `bisect.` | [bisect.md](features/bisect.md) | Bisect. |
| `undo.` | [undo.md](features/undo.md) | Undo and Redo of git actions. |
| `stash.` | [stash.md](features/stash.md) | Stashes: save, staged only, apply, pop, drop, clear, rename, branch from stash, undo stash apply, stash rows. |
| `conflict.` | [conflict.md](features/conflict.md) | Resolving conflicts: the merge tool, use current, incoming or base, restart, external merge tool, rerere, resolving with AI. |
| `patch.` | [patch.md](features/patch.md) | Patch files and archives: apply, export working changes, a commit or a stash, export an archive. |
| `submodule.` | [submodule.md](features/submodule.md) | Submodules and nested repositories. |
| `worktree.` | [worktree.md](features/worktree.md) | Linked worktrees. |
| `lfs.` | [lfs.md](features/lfs.md) | Git LFS: status, install, track, pull, fetch, prune, locks. |
| `large-repo.` | [large-repo.md](features/large-repo.md) | Very large repositories: partial, sparse and shallow clones, sparse checkout, commit-graph, maintenance, fsmonitor, the Performance Report. |
| `account.` | [account.md](features/account.md) | Hosting accounts and credentials: connect an account, tokens, the credential and password prompts. |
| `ssh.` | [ssh.md](features/ssh.md) | SSH keys, connections, passphrases, known hosts. |
| `forge.` | [forge.md](features/forge.md) | A repository's hosting service: open or copy a commit's link, links in messages, avatars. |
| `pr.` | [pr.md](features/pr.md) | Pull requests and merge requests: list, create, check out. |
| `ci.` | [ci.md](features/ci.md) | CI status of commits and pull requests. |
| `ai.` | [ai.md](features/ai.md) | The AI assistant: provider, commit messages, what is sent and the confirmation, test connection. |
| `settings.` | [settings.md](features/settings.md) | Reading and saving the settings, the Settings page, export, import and reset, and the table of every setting. |

## The card

Leave out a line that does not apply, except **Danger** and **Undo** on an operation, which are always said.

````markdown
### `area.action` — Title in sentence case

What it is for, in one or two sentences, from the user's side.

- **Kind**: Operation | Read | View | Derivation
- **Function**: `ctrlgit_core::ops::area::verb(root, …) -> AppResult<T>` (the core function as it is today; for a
  View, the drawing function).
- **Implemented in**: the handler and the view, as `path/to/file.rs` and the function.
- **Entry points**: where the user finds it, with the UI text in bold as the product shows it: the action bar, a menu
  (*Repository*, a branch's right-click menu), the command palette, a key (from `keys.rs`), a drag.
- **Commands**: the palette commands that start it, as `PaletteCommand::Name`.
- **Offered when**: the conditions under which the entry points show it or enable it.
- **Asks**: the questions, in order, with their defaults.
- **Reads**: what it reads before it decides, and why.
- **Plan**: the git commands it runs, in order, as the Git Console shows them.
- **Thread**: where the work runs: *background* (a worker thread, the window keeps drawing; say whether it can be
  cancelled) or *window* (in-process, with what bounds it).
- **Danger**: None | Confirm, because… | Destructive, because… (with the confirmation's setting, if it has one).
- **Undo**: how it is taken back (`undo.undo`), or why it cannot be.
- **After**: what is selected, said or offered once it has run.
- **Refuses**: when, and what it says, word for word (the palette's reason included).
- **Settings**: the settings that change what it does, as `ctrlgit.area.name`.
- **Uses**: other features, reads and derivations, by identifier.
- **Tested by**: the existing tests, as `path::test_name`, or *none*.
- **Differs**: only when the code does something else than this card or a promise of [product.md](product.md) says:
  what, and where (`file.rs:line`).

Acceptance:

- [ ] A sentence a test can check, from the user's side, with exact values: `git stash push --staged -m "msg"`,
      *Nothing to undo*, 300 files.
````

A Derivation card replaces the operation lines with the **rules of its result**: inputs, outputs, invariants, and
worked examples (input → output).

### What makes an acceptance line good

- It can fail. "Works correctly" cannot; "Dropping two commits of `main` runs `git rebase --onto`" can.
- It is about what the user sees or what the repository ends up as, not about internal calls.
- It has the exact numbers, texts and commands.
- It covers the refusals and the edge cases the card names, not only the happy path.

### The promises checked on every card

These are the promises of [product.md](product.md#what-stays-the-same) and of the project's skills. A card says how
the feature keeps each one that applies, and when it does not, says so under **Differs**:

- **Thread**: no git process and no filesystem probe per frame; work that runs git runs on a background thread
  (`performance` skill).
- **Danger** and **Undo**: what is lost is said and confirmed before; Undo takes it back where git can (`git-semantics`
  skill).
- **Commands** and **Refuses**: reachable from the palette where it makes sense, with the reason it cannot run now;
  its prerequisites said before it fails (`feature-completeness` skill).
- **Plan**: the git command is the one a user would type, with the same flags (`git-semantics` skill).

## The status of a card

The [index](features/README.md) gives each card a status: *Documented* when the card matches the code, *Differs* when
the card says what is wanted and the code does something else (said under **Differs**). A card added for a feature not
built yet is *Specified*, then *Built* once its tests pass.
