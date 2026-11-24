---
name: add-git-operation
description: Add or change a Git operation in CtrlGit end to end — the ctrlgit-core function that shells out to git, any parser/type it needs, the UI entry point (toolbar, context menu, prompt modal, destructive confirmation, background thread) and the tests. Use when asked to support a new git command or flag, add a button/menu action that runs git, or change how an existing operation (push, pull, stash, rebase, worktree, conflict, ...) behaves. Also use when replacing a git read with an in-process gix/gitoxide one, or changing one.
---

# Add a Git operation

CtrlGit never links libgit2: every operation runs the system `git` binary through
`ctrlgit_core::git::exec::git_exec` / `git_exec_stdin`. Some reads also run in process with
gitoxide (`gix`), always as a stand-in for a `git` command that stays in place (section 1a). A
new feature therefore has up to four layers. Do them in this order and keep each layer free of
the one above it.

Before choosing the command, check what git and the other GUIs do for the same action and the
edge states (operation in progress, staged + unstaged file, already pushed, merges in the range):
the `git-semantics` skill lists the rules and their regression tests.

## 1. Core function (`crates/ctrlgit-core/src/ops/`)

`ops/` has one module per subject (`remote.rs`, `branch.rs`, `stash.rs`, `conflict.rs`,
`patch.rs`, `worktree.rs`, `lfs.rs`, ...), each re-exported by `ops/mod.rs`, so callers write
`ops::stash_drop` whatever the file. Put a new operation in the module of its subject; a helper
another module needs is `pub(super)`.

Match the existing style exactly:

```rust
pub fn stash_drop(root: &str, ref_name: &str) -> AppResult<()> {
    git_exec(root, &["stash", "drop", ref_name])?;
    Ok(())
}
```

Rules:
- Signature: `root: &str` first, returns `AppResult<T>` (`crate::error::AppError`). Never panic,
  never `unwrap()` git output.
- Build args as a `Vec<&str>`/slice; never go through a shell and never interpolate user input into
  one string. Put `--` before user-supplied paths, and use `:(literal){path}` pathspecs when the
  path must not be glob-expanded (see `discard_files`).
- Patches go through `git_exec_stdin(root, &["apply", "--cached", ...], patch)`.
- A git process costs up to a second on Windows: an operation on a selection runs one command
  for all its paths (`git_exec_paths`, split to fit the command line), never one per path, and
  the checks around it (ref exists, latest stash, conflicts) read in process. See the
  `performance` skill.
- `git_exec` already: sets `GIT_TERMINAL_PROMPT=0`, logs every call to the diagnostic console ring
  buffer, prints `[git] <root> $ git ...` to stdout, and treats `git diff` exit 1 with output as
  success. If the command is read-only, add its subcommand to `is_read_only` in
  `git/exec.rs` so it runs with `GIT_OPTIONAL_LOCKS=0`.
- Return a domain error with a clear sentence when a precondition fails (see `push` on detached
  HEAD or `reword_commit` on non-HEAD) instead of letting git's stderr be the only message.
- `ops::*`, `repo::*` and `types::*` are glob re-exported from `lib.rs`, so a new `pub fn` is
  immediately visible as `ctrlgit_core::name`.

If git output must be parsed, add a `pub fn parse_xxx(output: &str) -> ...` to
`crates/ctrlgit-core/src/git/parse.rs` (prefer `-z` / `%x00` delimited formats and
`--porcelain`), and any new DTO to `types.rs` with
`#[derive(Debug, Clone, Serialize, Deserialize)]` like its neighbours. If it is part of the
repository snapshot, wire it into `assemble_repo_state` in `repo.rs` (runs on a background thread
on every refresh, so keep it cheap).

## 1a. A read in process with gix instead of `git`

Only reads, never writes. The `git` command is the reference and stays: the two paths must be
interchangeable, with no difference the user could see.

- **No observable difference.** The gix read gives the same as the `git` command in
  everything the app shows or uses: what its parser keeps, the text the UI draws, what an
  operation builds from it, and the same empty and failing cases (unborn HEAD, missing ref,
  detached HEAD). Whatever it can't reproduce there (a config option, an attribute, a
  repository layout) it detects and returns `Err`, and the caller runs `git`. "Close enough",
  "valid but aligned differently" or "the fallback prints it slightly differently" are bugs. If
  the common case can't be made identical, don't add the gix read: leave `git`.
- **Name what is not observable, and why.** Output the app provably drops needs no exact copy,
  and reproducing it is a cost (code, time, extra fallbacks to `git`) with no benefit. Say which
  part and where it is dropped. For a diff: the lines before the first hunk (`diff --git`,
  modes, `index`, `---`/`+++` paths), skipped by `parse_diff` in `inspector/diff_view.rs` and by
  `build_selected_patch` in `ops/patch.rs`, which only reads `--- /dev/null` / `+++ /dev/null` there;
  everything from the first `@@` on, and that marker, must be git's. Inside a hunk `--- x` is
  the removed line `-- x`, not a header: a parser of diffs treats header lines as such only
  before a file's first `@@` (a `diff ` line starts the next file). If a new use starts reading a dropped part, it
  becomes observable: reproduce it or decline.
- **The setting always wins.** With `ctrlgit.git.inProcessReads` off or `CTRLGIT_NO_INPROC=1`,
  nothing gix produced reaches the user. The caller checks `inproc::enabled()` first; every gix
  read starts with `open(root)?`, or `require_enabled()?` when it opens no repository, so a
  forgotten check still declines; a cached result is filed under `inproc_cache::read_mode()`.
- The caller, like the existing ones in `ops/` / `repo.rs` (or `read_or_git` in `repo.rs`):

```rust
if crate::git::inproc::enabled() {
    match crate::git::inproc::unmerged_paths(root) {
        Ok(paths) => return Ok(paths),
        Err(e) => log::debug!("in-process ls-files --unmerged fell back to git: {e}"),
    }
}
let output = git_exec(root, &["ls-files", "--unmerged", "-z"])?;
```

- **One look at the configuration per request.** Each `open(root)` checks the configuration
  files (5–8 probes, each an antivirus-inspected open on Windows). A public function that makes
  several reads for one answer, or looks up the cache, reads and fills it, wraps its body in
  `inproc::config_checked_once` (see `get_merge_side_labels`, `get_change_diff`), and asserts it
  in `a_request_checks_the_configuration_files_once`. Only around reads: never around a write
  of git configuration or a settings change, which the later reads would then miss.
- **Every configuration git reads counts.** gitoxide opens repositories leniently: a value it
  doesn't support quietly becomes a default (`diff.algorithm=patience` ran histogram). Check the
  options that change the observable output yourself and decline the ones not reproduced; a
  diff goes through `reproducible_diff_config`. Tests compare the observable part (`observable`
  in `tests/inproc_vs_cli.rs`), all of it, not a looser "close enough".
- **Two tests, both required.** In `tests/inproc_vs_cli.rs`, the gix result equals the `git`
  command's on fixtures that cover its edge cases and the config options that change it, and
  each case it leaves to `git` returns `Err`. In `tests/inproc_setting.rs`, with the setting off
  the `git` command runs (`get_git_command_log`) and the result equals the in-process one.
- **Then a real history.** `CTRLGIT_COMPARE_REPO=<repo> cargo test -p ctrlgit-core --test
  inproc_vs_cli existing_repository_matches_git -- --ignored --nocapture` on a few large
  repositories: it must print 0 different. A difference there is a bug to fix or a case to leave
  to `git`, never a tolerance to add to the test.
- List what falls back in `docs/ARCHITECTURE.md` 3.2.

## 2. Core test (`crates/ctrlgit-core/tests/`)

Every operation gets an integration test against a real throwaway repository — see the
`write-tests` skill for the fixture pattern. Put it in the file that owns the topic
(`test_stash_ops.rs`, `test_push_ops.rs`, `test_conflict_ops.rs`, `ops_workflows_e2e.rs` for
multi-step workflows). Assert on the real repository afterwards (`git status`, `git rev-parse`,
file contents), not only on `Ok(())`. Add a pure unit test in `ops/tests.rs` only for
pure string logic such as `build_selected_patch`.

## 3. UI wiring (`crates/ctrlgit-ui/src/app.rs` and panels)

Pick the entry point that matches the existing ones:

| Situation | Pattern |
|---|---|
| Network or slow (fetch/pull/push/clone/stash/merge) | `self.run_git_action_async("Label", move \|root\| op(&root, ...).map_err(\|e\| e.to_string()))` — runs on a `ctrlgit-git-action` thread; the result arrives via `git_action_rx` in `logic()`, which sets the status and refreshes. Only one runs at a time. |
| Fast local op from a click | call the op directly, `self.set_status(...)` with success/error text, then `self.refresh_after_git_action()` |
| Needs user input (name, message, path) | add a variant to `PromptModal`, a title arm in `render_prompt_modal` (both in `app/prompt_modal.rs`), and a body arm that runs the op on Enter / the primary button and returns a status string |
| Loses uncommitted work or history | add a `DestructiveAction` variant, map it in `request_destructive` to a `confirm_*` config flag, describe it in `destructive_question` (`app/prompt_modal.rs`), execute it in `run_destructive`, and add the toggle to `render_confirmations_section` in `settings/general.rs` (see the `add-setting` skill). Call `self.request_destructive(...)`, never the op directly. |

Other conventions:
- Never force a push automatically. A rejected push (`is_push_rejection`) of the current branch
  is explained on its thread (`app/push_refusal.rs`, `ops::explain_push_refusal`): a branch
  rewritten here opens `PromptModal::ReplaceRemote` (force with a lease on the commit listed
  first), someone else's commits `PromptModal::PushRejected` (*Pull* first, force as an explicit
  second choice). See the `git-semantics` skill.
- Panels do not run git themselves: `render_sidebar` returns `SidebarAction`
  (`sidebar/mod.rs`), `render_graph_canvas` returns `GraphAction` (`graph/canvas.rs`) and
  `render_inspector` returns `InspectorAction` (`inspector/mod.rs`). Add a variant to the right
  enum, emit it from the menu item, and handle it in the matching `match`: `SidebarAction` in
  `dispatch_sidebar_action`, `BranchAction` / `DropAction` and the command palette's
  `PaletteCommand` beside it (`app/actions.rs`), `GraphAction` in `render_graph_center` and
  `InspectorAction` in `render_inspector_panel` (`app/graph_tab.rs`). The git action bar is
  `render_git_action_toolbar` in `app.rs`.
- Status messages are short sentences: `"Created tag 'v1'"`, `"Error: {e}"`, `"Pop stash completed"`.
- Use the palette functions and fonts from `theme.rs` (`text_muted()`, `danger()`, `font_small()`),
  the buttons from `buttons.rs` (`solid_button`, `tinted_button`) and icons from `icons.rs`
  (`Codicon`, `paint_codicon`, `paint_file_status`) — no ad-hoc RGB values.
- If the action gets a keyboard shortcut, add it to `CtrlGitApp::handle_shortcuts`
  (`app/shortcuts.rs`) and to `SHORTCUTS` in `settings/shortcuts.rs` (the in-app cheat sheet), then
  update the shortcut table in `README.md`.

Then the bar of the `feature-completeness` skill, which every user-facing action meets: a
`PaletteCommand` with when it can run (`unavailable`) and the same code path as the button,
shortcut names from `crate::keys`, its setup in Settings, its prerequisites said before it
fails, and a menu entry where its object is.

## 4. UI test

Add a headless end-to-end test in the topic's file of `crates/ctrlgit-ui/src/app/e2e_tests/` that clicks the real
widget by its visible label and checks the repository afterwards (`write-tests` skill). Destructive
actions need both the "cancel keeps the data" and the "confirm runs it" paths.

## 5. Finish

Run the `verify` skill. Update `docs/USER_GUIDE.md` (user-visible behaviour) and, if you added a
module or a new architectural pattern, `docs/ARCHITECTURE.md`.
