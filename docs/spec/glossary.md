# Glossary

The words of CtrlGit, as the window shows them and as the code names them. One meaning per word. A word that is not
here means what git's documentation or a dictionary says. The **Avoid** column lists only words that are always wrong
in these documents; `catalog.py` reports them.

| Term | Means | Not to be confused with | Avoid | In code |
| --- | --- | --- | --- | --- |
| repository | A git repository open in CtrlGit, by the folder of its working tree (or of a bare repository). | worktree (a second checkout of the same repository) | repo folder | `repo_root`, `RepoInfo` |
| repository tab | One repository open in the window; several tabs can be open, one shown. | the Graph and Compare tabs of the top bar | | `RepoTab` (`app/repo_tabs.rs`) |
| Repositories window | The dialog to open, clone or create a repository, with the hosting accounts (`Ctrl+Shift+O`). | Settings; the Repositories view | repository manager, Repository Management | `app/open_dialog.rs`, `clone_repo.rs`, `init_repo.rs` |
| Repositories view | The list of the repositories opened before, grouped in categories. | recent repositories (the same list in a menu) | | `ToggleRepositoriesView` |
| category | A named group of the Repositories view. | folder of branches in the sidebar | | `category` |
| working tree | The files checked out, as they are on disk. | working changes (what differs from `HEAD`) | working copy, working directory | `WorkingState` |
| working changes | The changes of the working tree and the index against `HEAD`: the WIP row of the graph and the Unstaged, Staged and Conflicts lists. | a commit | | `WorkingState`, `FileChange` |
| WIP row | The row on top of the graph that stands for the working changes. | a commit | | `WIP` row of the graph |
| staged | In the index, ready to be committed. | committed | | `staged` |
| unstaged | Changed in the working tree, not in the index. Untracked files are listed with them. | untracked (a file git does not know yet) | | `unstaged` |
| discard | Throw away a change of the working tree or the index, back to `HEAD` (or to the index). | stash (keeps the change); revert (a commit that undoes a commit) | | `discard` |
| locally ignored | A tracked file git is told to leave alone on this machine: assume-unchanged or skip-worktree. | ignored (by `.gitignore`) | | `LocalIgnoredFile` |
| hunk | A run of changed lines with its context, as `git diff` shows it. | a selection of lines | | `Hunk` |
| commit graph | The list of commits drawn with lanes, in the middle of the window. | the history of one file | log view | `graph/` |
| chip | A branch, tag or stash name drawn on a commit's row of the graph. | the sidebar's rows | | `BranchLabel`, chips in `graph/canvas.rs` |
| inspector | The right panel: the commit selected or the working changes, the diff, the file, blame, history, the merge tool. | Compare | details panel | `inspector/` |
| sidebar | The left panel: the Refs and Files tabs. | the inspector | | `sidebar/` |
| solo | Show in the graph only one branch and what it is based on. | hide | | `solo` |
| hide | Leave a branch, tag or stash out of the graph, with its eye in the sidebar (*Hide Branch 'x' in Graph*). The code still says "muted"; the palette finds the commands by "mute" too. | delete | mute | `hidden_refs`, `Scope::Muted` |
| upstream | The remote branch a local branch tracks (`branch.<name>.merge`). | the remote | | `Upstream` |
| remote | A named URL to another copy of the repository (`origin`). | the hosting service | | `RemoteDetail` |
| hosting service | GitHub, GitLab, Bitbucket or Azure DevOps, where a remote lives; its API is reached with an account. | a remote | | `ForgeProvider`, `forge/`, `hosting/` |
| account | A sign-in to a hosting service, kept in Settings with its token in the keychain. | git's identity (name and email of commits) | | `account_credentials.rs` |
| identity | The name and email git writes in commits (`user.name`, `user.email`). | account | | `Identity` |
| pull request | A request to merge a branch, on GitHub, Bitbucket or Azure DevOps; on GitLab, a merge request. CtrlGit writes "pull request" for both. | a merge | | `PullRequestItem` |
| Preview (service) | A hosting service CtrlGit has not been tried with on a real account yet (Bitbucket and Azure DevOps): a mark beside it where the service is chosen, with a note. | the Markdown preview; *Preview Merge and Rebase Conflicts* | | `HostingKind::is_preview` |
| CI status | Whether the checks of a commit or a pull request passed, as the hosting service reports it. | hooks | | `ci_status/` |
| operation | A merge, rebase, cherry-pick, revert or patch (`am`) that git stopped in the middle of, to be continued, skipped or aborted. | an action (anything the user does) | | `OperationDetail`, `operation_panel.rs` |
| conflict | A file git could not merge, with conflict markers. | an operation (what produced it) | | `ConflictFile` |
| merge tool | CtrlGit's own window to resolve the conflicts of a file, in the inspector. | external merge tool (a program set in Settings) | conflict editor, merge editor | `inspector/conflict_merge/`, `ConflictEditorState` |
| external merge tool | A program configured in Settings, or `git mergetool`'s, that resolves a conflict outside CtrlGit. | merge tool | | `mergetool.rs` |
| diff tool | A program configured in Settings that shows a diff outside CtrlGit. | the diff viewer | | `difftool.rs` |
| diff viewer | CtrlGit's own view of a diff, split or unified, in the inspector and in Compare. | diff tool | | `inspector/diff_view.rs` |
| autostash | Setting the working changes aside before a checkout, pull, merge, rebase or drop, and putting them back after, as git's `--autostash` does. | a stash the user made | | `git_autostash.rs`, `AutostashSetting` |
| force push | A push that may remove commits from the remote branch; leased (`--force-with-lease`) unless the user chooses *Force*. | push | | `force_push` |
| background fetch | The fetch CtrlGit runs by itself every few minutes. | a fetch the user starts; `prefetch.rs`, which reads diffs ahead of a click | auto-fetch | `app/refresh.rs::maybe_start_auto_fetch`, `ops::fetch_in_background` |
| Git Console | The drawer that logs every git command run, with its output. | the terminal drawer | diagnostic console | `console.rs`, `ConsoleDrawerState` |
| terminal drawer | The integrated terminal at the bottom of the window. | the system terminal opened by *Terminal* | | `terminal.rs`, `TerminalDrawerState` |
| command palette | The list of every action by name (`Ctrl+Shift+P`). | quick file open (`Ctrl+P`) | | `CommandPaletteModal`, `PaletteCommand` |
| status message | The line in the middle of the status bar that says what happened. | the Git Console | toast | `StatusNote` |
| worktree | A second checkout of the same repository, in a folder of its own, on a branch of its own (linked worktree). | clone (a copy with its own history) | | `Worktree` |
| submodule | A repository recorded at a commit inside another, listed in `.gitmodules`. | nested repository | | `Submodule` |
| nested repository | A folder of the working tree that is a git repository of its own but not a submodule. | submodule | | `ops/nested.rs` |
| sparse checkout | Checking out only some folders of the repository (`git sparse-checkout`). | partial clone (downloads fewer objects) | | `ops/sparse.rs` |
| partial clone | A clone that leaves blobs on the server until they are needed (`--filter=blob:none`). | shallow clone (cuts the history) | | `ops/clone.rs` |
| shallow clone | A clone of only the latest commits (`--depth`). | partial clone | | `ops/clone.rs` |
| LFS | Git Large File Storage: large files kept on a server, with a pointer in the repository. | a submodule | | `ops/lfs.rs` |
| lock | An LFS lock on a file, held on the server by one user. | a git lock file (`index.lock`); a worktree lock | | `lfs` locks |
| lock file | A file such as `index.lock` git writes while it changes the repository. | an LFS lock | | `stale_lock_file` |
| reflog | git's record of where each ref pointed, and when. | the commit graph | | `ReflogEntry` |
| lost commit | A commit nothing points to any more: no branch, tag, stash or reflog. | a commit only a reflog holds | | `ops/lost.rs` |
| range-diff | A comparison of two versions of the same series of commits (`git range-diff`). | Compare | | `ops/range_diff.rs` |
| Compare | The tab that shows the differences between two revisions. | range-diff | | `app/compare_view.rs` |
| hook | A script git runs at a point of an action (`pre-commit`, `pre-push`). | CI status | | `hooks.rs` |
| trusted repository | A repository whose own configuration may make CtrlGit run its programs (hooks, filters, credential helpers, `core.fsmonitor`), after the user says so. | a repository opened | | `trust.rs` |
| AI provider | The service or local program that writes commit messages and resolves conflicts for CtrlGit: Claude, Gemini, OpenAI, Copilot, Ollama or a custom endpoint. | an account of a hosting service | | `ai.rs` |
| Performance Report | The measure of CtrlGit on the repository shown, for a bug report. | the benchmarks of the test suite | | `perf_report.rs` |
| action bar | The row of buttons under the top bar: Undo, Redo, Fetch, Pull, Push, Branch, Stash, Pop, Terminal, Editor, Folder, Search. | the top bar | | `toolbar.rs` |
| first screen | What the window shows with no repository open: open, clone, create, and the recent repositories. | the Repositories window | | `repo.first-screen` |
| git check | The check of the installed git and its version when CtrlGit starts, with its banner. | | | `app/git_check.rs` |
| drawer | A panel that slides up at the bottom of the window: the Git Console or the terminal drawer. | a dialog | | `console.rs`, `terminal.rs` |
| note above the graph | A message drawn above the graph with buttons (a hook that stopped an action, Git's view out of date). | status message | | `app/hooks.rs` |
| commit box | The summary and description fields under the staged list, with Commit, Amend, Sign-off, Sign and Push. | | | `inspector/mod.rs` |
| bin | The system's Recycle Bin (Windows) or Trash (Linux, macOS), where discarded files go first. | | | `trash.rs` |
| selected lines | Lines picked in a diff to stage, unstage or discard on their own. | a hunk | | `ops/partial.rs` |
| co-author | Someone who wrote a commit with you, written as a `Co-authored-by:` trailer. | the author | | `app/coauthors.rs` |
| sign-off | The `Signed-off-by:` trailer of `git commit --signoff`. | signing (a GPG or SSH signature) | | `signoff` |
| file view | A whole file shown in the inspector instead of a diff. | the diff viewer | | `inspector/code_view.rs` |
| CtrlGit's editor | The editor of *Edit in CtrlGit*, to change a file and save it with `Ctrl+S`. | external editor | | `inspector/code_editor.rs` |
| external editor | The program of `ctrlgit.editor.command` (VS Code, Cursor, Zed, …). | CtrlGit's editor | | `external_editor.rs` |
| find bar | The search field of a diff, a file or the merge tool (`Ctrl+F`). | the commit search of the graph | | `inspector/editor_find.rs` |
| changed words | The words that differ inside a replaced line, highlighted. | a line diff | | `inline_diff.rs` |
| overview ruler | The strip on the right of a diff marking where its changes are. | the scroll bar | | `inspector/diff_view.rs` |
| folder diff | The diff tool given two folders, for a commit or a comparison (`git difftool --dir-diff`). | a file diff | | `difftool.rs` |
| drop menu | The menu that opens when a branch is dropped on another. | a context menu | | `DropAction` |
| remote tag | A tag only a remote has, shown with a cloud icon. | a local tag | | `RemoteTag` |
| lease | The commit a force push with lease expects the remote branch to be at. | | | `--force-with-lease` |
| stacked branch | A local branch on a commit that a rebase replays, moved along by `--update-refs`. | | | `rebase.updateRefs` |
| detached HEAD | `HEAD` on a commit rather than on a branch. | | | |
| rebase editor | The list that replaces the graph to plan an interactive rebase (pick, reword, edit, squash, fixup, drop, exec). | the merge tool | | `rebase_editor.rs` |
| operation banner | The bar above the graph while an operation is in progress, with its buttons. | | | `operation.banner` |
| operation panel | The inspector's view of an operation in progress: what stopped it and what to do next. | | | `inspector/operation_panel.rs` |
| Bisect view | The view of a bisect in progress, with Good, Bad and Skip. | | | `bisect_panel.rs` |
| stash | Changes set aside with `git stash`, listed in STASHES and drawn in the graph. | autostash | | `Stash` |
| Output | The merge tool's result pane, the file as it will be saved. | the Git Console's output | | `conflict_merge/` |
| side | One version of a conflict: current (ours), incoming (theirs) or base. | | | `Side` |
| conflict marker | The `<<<<<<<`, `=======`, `>>>>>>>` lines git writes in a conflicted file. | | | `conflict_text.rs` |
| recorded resolution | A conflict resolution git remembered with rerere, to reuse on the same conflict. | | | `rerere` |
| patch | A file of changes, as `git diff` or `git format-patch` writes it. | | | `ops/patch.rs` |
| archive | A `.zip` or `.tar.gz` of the files of a commit (`git archive`). | a patch | | `patch.export-archive` |
| main worktree | The worktree of the repository's own folder; the others are linked worktrees. | | | `Worktree` |
| worktree lock | `git worktree lock`: keeps a linked worktree from being pruned. | an LFS lock | | `worktree.lock` |
| held branch | A branch checked out, rebased or bisected in another worktree, which git will not check out here. | | | `HeldBranch` |
| recorded commit | The commit a repository records for one of its submodules. | the submodule's checked-out commit | | `Submodule` |
| commit-graph | git's file that speeds up history walks (`git commit-graph write`). | the commit graph of the window | | `ops/speedups.rs` |
| background maintenance | `git maintenance start`: git's scheduled upkeep of a repository. | background fetch | | `ops/speedups.rs` |
| file system monitor | git's `core.fsmonitor`, which tells git what changed instead of scanning the working tree. | the watcher | | `ops/speedups.rs` |
| untracked cache | git's `core.untrackedCache`, which remembers folders with no new files. | | | `ops/speedups.rs` |
| cone mode | Sparse checkout by whole folders (`git sparse-checkout --cone`). | | | `ops/sparse.rs` |
| retention period | How many days of LFS objects a prune keeps (`ctrlgit.lfs.pruneOlderThanDays`). | | | `ops/lfs.rs` |
| token | A personal access token of a hosting service, kept in the keychain. | a password | | `account_credentials.rs` |
| keychain | The system's store of secrets (Windows Credential Manager, macOS Keychain, Secret Service). | `config.json` | | `secrets.rs` |
| Git Credential Manager | The credential helper that signs in with the browser (GCM). | an account | | `account_credentials.rs` |
| credential prompt | The dialog that asks a user name and password (or token) for an HTTPS remote. | | | `askpass_dialog.rs` |
| passphrase | The password of an SSH key. | a token | | `ssh/` |
| known hosts | The SSH hosts trusted, in `known_hosts`. | trusted repository | | `ssh/` |
| recipient | Who an AI request goes to: the provider's endpoint or a CLI. | | | `ai.rs` |
| reference link | A link CtrlGit draws in a commit message, for an issue or a URL. | | | `autolinks.rs` |
| avatar | The picture of a commit's author, from the hosting service or Gravatar. | | | `avatars.rs` |
| CI mark | The icon of a commit's CI status in the graph. | | | `ci_marks.rs` |
| lane | A vertical line of the graph that a branch's commits follow. | a branch | | `graph/lanes.rs` |
| path filter | Showing in the graph only the commits that change a path. | the find of the graph | | `graph.path-filter` |
| first-parent history | The graph walked by first parents only (`git log --first-parent`). | | | `graph.first-parent` |
| banner | A bar above the graph that says a state (operation in progress, solo, first-parent, git check) with its buttons. | note above the graph | | |
| Files tab | The sidebar's tab with the tree of the repository (the guide also calls it File Explorer). | the Refs tab | | `history.files-tab` |
| Reflog Explorer | The view of the reflog of `HEAD` or of a ref (`Ctrl+H`). | | | `reflog_view.rs` |
| ref picker | The list of refs a view can show (Reflog Explorer, Compare). | | | `app/ref_picker.rs` |
| Settings | The page of preferences (`Ctrl+,`). | `config.json` (where they are saved) | Preferences page | `settings/`, `AppConfig` |

## Action names

One action has one name, in every menu, button, dialog and palette entry that runs it (decision of phase 6c of the
0.33 plan). The names are constants of `crates/ctrlgit-ui/src/labels.rs`; the code uses them, never a literal.
`crates/ctrlgit-ui/tests/action_names.rs` fails when another name for one of these actions comes back (rule R10.12), and
when a name that deletes or rewrites is drawn without its color (rule R10.13).

Names are written in Title Case: every word capitalized but the short ones (*a*, *an*, *the*, *and*, *or*, *in*, *on*,
*to*, *as*, *of*, *for*, *from*, *with*, *by*, *at*, *into*, *onto*) inside the name. A name ends with "…" exactly when the action opens a
dialog that asks something before it runs, and never with three dots (rule R10.13).

| Name | Action | In a branch's or commit's menu | Palette | Avoid |
| --- | --- | --- | --- | --- |
| Check Out Branch | check out a branch | Check Out 'x'; Check Out 'origin/x' as 'x' | Git: Check Out Branch… | Switch to Branch |
| Check Out Tag (Detached HEAD) | check out a tag | Check Out Tag 'v1' (Detached HEAD) |  |  |
| Check Out Commit (Detached HEAD) | check out a commit |  |  | Checkout Commit |
| Create & Check Out | create a branch and check it out |  |  |  |
| Force Push… | force push | Force Push 'x'…; Force Push 'x' to 'y'… | Git: Force Push… | Replace the Remote Branch |
| Force Push with Lease; Force Push (--force) | the force push dialog's buttons |  |  | Force with Lease |
| Apply Stash | apply a stash |  | Git: Apply Latest Stash |  |
| Pop Stash | pop a stash |  | Git: Pop Latest Stash | Pop (apply & drop) |
| Drop Stash… | drop a stash | Drop 3 Stashes… |  | Delete Stash |
| Stash Changes…; Quick Stash (Include Untracked) | stash the working changes |  |  | Stash with message, Quick stash all changes |
| Clear All Stashes… | clear the stashes |  |  |  |
| Soft Reset (Keep Changes Staged); Mixed Reset (Keep Changes Unstaged); Hard Reset (Discard Changes)… | reset a branch | Reset 'x' to Here; Reset 'x' to This Entry (Reflog Explorer) |  | Reset current branch to this |
| Reveal in File Manager | show a folder in the system's file manager |  |  | Open in Folder, Show in Explorer |
| Open in Merge Tool; Reopen in Merge Tool | resolve a conflict in CtrlGit |  |  | Merge Editor, conflict editor |
| Open in External Merge Tool | resolve a conflict in the external merge tool |  |  |  |
| Lock LFS File; Unlock LFS File; Manage LFS Locks… | LFS locks | Lock 3 LFS Files | Git LFS: Manage Locks… | Lock (Git LFS), View Locked Files |
| Copy Commit Link | copy the address of a commit's page on its service | Copy Commit Link | Git: Copy Commit Link (Its Page on the Service) | Copy Link |
| Hide Branch 'x' in Graph; Show Branch 'x' in Graph (tags and stashes alike) | hide a ref in the graph |  | View: Show All Hidden Branches, Tags and Stashes (found by "unmute" too) | (Mute), Unmute |
