---
name: add-git-operation
description: Add or change a Git operation in CtrlGit end to end — the ctrlgit-core function that shells out to git, any parser/type it needs, the UI entry point (toolbar, context menu, prompt modal, destructive confirmation, background thread) and the tests. Use when asked to support a new git command or flag, add a button/menu action that runs git, or change how an existing operation (push, pull, stash, rebase, worktree, conflict, ...) behaves.
---

# Add a Git operation

CtrlGit never links libgit2: every operation runs the system `git` binary through
`ctrlgit_core::git::exec::git_exec` / `git_exec_stdin`. A new feature therefore has up to four
layers. Do them in this order and keep each layer free of the one above it.

## 1. Core function (`crates/ctrlgit-core/src/ops.rs`)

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

## 2. Core test (`crates/ctrlgit-core/tests/`)

Every operation gets an integration test against a real throwaway repository — see the
`write-tests` skill for the fixture pattern. Put it in the file that owns the topic
(`test_stash_ops.rs`, `test_push_ops.rs`, `test_conflict_ops.rs`, `ops_workflows_e2e.rs` for
multi-step workflows). Assert on the real repository afterwards (`git status`, `git rev-parse`,
file contents), not only on `Ok(())`. Add a pure unit test in `ops.rs`'s `mod tests` only for
pure string logic such as `build_selected_patch`.

## 3. UI wiring (`crates/ctrlgit-ui/src/app.rs` and panels)

Pick the entry point that matches the existing ones:

| Situation | Pattern |
|---|---|
| Network or slow (fetch/pull/push/clone/stash/merge) | `self.run_git_action_async("Label", move \|root\| op(&root, ...).map_err(\|e\| e.to_string()))` — runs on a `ctrlgit-git-action` thread; the result arrives via `git_action_rx` in `logic()`, which sets the status and refreshes. Only one runs at a time. |
| Fast local op from a click | call the op directly, `self.set_status(...)` with success/error text, then `self.refresh_after_git_action()` |
| Needs user input (name, message, path) | add a variant to `PromptModal`, a title arm in `render_prompt_modal`, and a body arm that runs the op on Enter / the primary button and returns a status string |
| Loses uncommitted work or history | add a `DestructiveAction` variant, map it in `request_destructive` to a `confirm_*` config flag, describe it in `destructive_question`, execute it in `run_destructive`, and add the toggle to `render_confirmations_section` in `settings.rs` (see the `add-setting` skill). Call `self.request_destructive(...)`, never the op directly. |

Other conventions:
- Push rejections must open `PromptModal::ForcePushConfirm` (`is_push_rejection`); never force
  automatically.
- Panels do not run git themselves: `render_sidebar` returns `SidebarAction`
  (`sidebar/mod.rs`), `render_graph_canvas` returns `GraphAction` (`graph/canvas.rs`) and
  `render_inspector` returns `InspectorAction` (`inspector/mod.rs`). Add a variant to the right
  enum, emit it from the menu item, and handle it in the matching `match` in `app.rs`. The git
  action bar is `render_git_action_toolbar` in `app.rs`.
- Status messages are short sentences: `"Created tag 'v1'"`, `"Error: {e}"`, `"Pop stash completed"`.
- Use the palette functions and fonts from `theme.rs` (`text_muted()`, `danger()`, `font_small()`),
  the buttons from `buttons.rs` (`solid_button`, `tinted_button`) and icons from `icons.rs`
  (`Codicon`, `paint_codicon`, `paint_file_status`) — no ad-hoc RGB values.
- If the action gets a keyboard shortcut, add it to the shortcut handling at the top of
  `CtrlGitApp::ui` and to `SHORTCUTS` in `settings.rs` (the in-app cheat sheet), then update the
  shortcut table in `README.md`.

## 4. UI test

Add a headless end-to-end test in `crates/ctrlgit-ui/src/app/e2e_tests.rs` that clicks the real
widget by its visible label and checks the repository afterwards (`write-tests` skill). Destructive
actions need both the "cancel keeps the data" and the "confirm runs it" paths.

## 5. Finish

Run the `verify` skill. Update `docs/USER_GUIDE.md` (user-visible behaviour) and, if you added a
module or a new architectural pattern, `docs/ARCHITECTURE.md`.
