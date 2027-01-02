# Git hooks

What CtrlGit does when one of the repository's hooks stops an action: which hook it names and where it says it, how
the action is run again this once without hooks, and the repository's hooks folder. CtrlGit never removes or edits a
hook. The guide describes it in the **Git hooks.** paragraphs of
[Merge and Stash Conflict Resolution](../../USER_GUIDE.md#merge-and-stash-conflict-resolution). *Continue without
hooks*, for an operation left in progress, is `operation.continue-operation`; the commit box is `commit.create`.

### `hooks.stop-note` — Note of a hook that stopped an action

A note in the warning colour, never a dialog, that names the hook that stopped an action, with its last lines and the
way on, where the user is looking.

- **Kind**: View
- **Function**: `crate::inspector::hook_note::hook_note(ui, title, stop, detail, without, settings_link, dismiss) ->
  Option<HookNoteClick>` and `hook_note::hooks_run_here(ui, hooks, operation)`
  (`crates/ctrlgit-ui/src/inspector/hook_note.rs`); the stop comes from `hooks.which-hook`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/hooks.rs`: `show_hook_stop`, `hook_notice_of`, `render_hook_banner`,
  `note_post_checkout_failure`, `keep_hook_stop_unread`, `settle_hook_notes`; `app/messages.rs` (the job results);
  the commit box's note in `inspector/mod.rs`; the operation panel's in `inspector/operation_panel.rs`.
- **Entry points**: shown on its own when the action fails:
  - an operation left in progress (rebase, drop, cherry-pick, revert, merge, patch): in the operation panel, which is
    shown, with *Rebase Stopped by a Hook* (*Drop Stopped by a Hook*, …) and **Continue without hooks**;
  - a refused commit: above the commit button, *"<who> stopped the commit. Your message is back in the box."*, with
    **Commit without hooks** (`hooks.commit-without-hooks`);
  - anything else (a push, a tag push, a rebase, drop or pull refused by `pre-rebase`, the last commit's reword): above
    the graph, *"<who> stopped <what>"* (*the force push*, *the push to 'upstream/main'*, *the push of tag 'v1.2'*,
    *the rebase*, *the drop*, *the pull*, *the reword*), with the button of `hooks.retry-without-hooks`;
  - a checkout whose `post-checkout` hook failed: above the graph, *"<who> failed after the checkout"*, with nothing
    to run again.
- **Offered when**: `hooks.which-hook` names a hook, and the action was not already run without hooks.
- **Reads**: once, after the failure, `detect_operation` (whether something is left in progress) from the disk; the
  hooks of the repository come from the refresh (`RepoState::hooks`). Nothing per frame.
- **Thread**: *window*, drawing from memory.
- **After**: the status bar says *"<who> stopped <what>: skip the hooks this once, or change them in their folder"*.
  Each note has *"Hooks are scripts of this repository: CtrlGit never removes or changes them. Skip them this once, or
  change them in their folder."*, the hook's last 3 lines, **Open Hooks Folder**, **Show Output** (the Git Console)
  and **Dismiss**; in the operation panel, a link *Always skip hooks when replaying commits…* to Settings → Git &
  Identity. Each repository keeps its own note; one stopped while another repository is shown is said on the return.
  The note above the graph goes when the next action of the repository succeeds or fails otherwise, or when HEAD
  moves. Before anything fails, the operation panel, the *Drop Commits* question and the interactive rebase editor say
  *Hooks run here: pre-rebase, prepare-commit-msg* (the files in the tooltip).
- **Settings**: `ctrlgit.git.skipHooksWhenReplaying` (linked from the note; with it on, rebase, cherry-pick and revert
  run without hooks).
- **Uses**: `hooks.which-hook`, `hooks.retry-without-hooks`, `hooks.commit-without-hooks`, `hooks.open-folder`,
  `operation.continue-operation`, `app.git-console`, `app.status-message`, `settings.open`.
- **Tested by**: `app/e2e_tests/hooks.rs::e2e_a_hook_that_stops_continue_is_said_in_the_panel_with_the_way_on`,
  `app/e2e_tests/hooks.rs::e2e_each_repository_keeps_its_note_above_the_graph`,
  `app/e2e_tests/hooks.rs::e2e_the_hook_stop_survives_a_tab_switch`,
  `app/e2e_tests/hooks.rs::e2e_a_post_checkout_hook_that_fails_is_said_after_the_checkout`,
  `app/e2e_tests/hooks.rs::e2e_no_hook_warning_without_a_hook_or_at_a_conflict`,
  `tests/test_hooks.rs::a_checkout_whose_post_checkout_hook_failed_is_done_and_says_so`.

Acceptance:

- [ ] A `pre-push` hook that exits 1 on a push gives, above the graph, *The 'pre-push' hook stopped the push* with the
      hook's last lines and **Push without hooks**.
- [ ] A `commit-msg` hook that stops `git rebase --continue` shows the note in the operation panel, titled *Rebase
      Stopped by a Hook*, with **Continue without hooks**.
- [ ] A rebase stopped at a conflict, in a repository with a `prepare-commit-msg` hook, shows no hook note.
- [ ] A failing `post-checkout` hook gives *The 'post-checkout' hook failed after the checkout*, and the branch is
      checked out.
- [ ] A push refused in repository A while B is shown leaves B without a note; back on A, A's note is there.
- [ ] **Dismiss** hides the note; nothing in the hooks folder changes.

### `hooks.which-hook` — Which hook stopped an action

Decides from git's error whether a hook stopped the action, and which one, so a failure of git's own is never put on
a hook.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::hooks::hook_stop(operation, error, hooks, conflicts) -> Option<HookStop>`, with
  `hooks_run_by(operation)`, `HookStop::who`, `HookStop::needs_all_hooks_off` and `output_tail`
  (`crates/ctrlgit-core/src/hooks.rs`); the repository's hooks from `active_hooks_with(root, hooks_path)`.
- **Implemented in**: `CtrlGitApp::hook_stop_for` (`crates/ctrlgit-ui/src/app/hooks.rs`), the action's
  `HookedOperation` told by its label (`hooked_operation_of`).
- **Tested by**: `tests/test_hooks.rs::each_hook_of_the_table_stops_its_operation_and_is_named`,
  `tests/test_hooks.rs::a_conflict_is_never_put_on_a_hook`, `tests/test_hooks.rs::active_hooks_are_those_git_runs`,
  `src/hooks.rs::a_hook_is_named_only_when_it_exists_and_nothing_else_explains_the_failure`,
  `src/hooks.rs::an_error_of_gits_own_is_never_put_on_a_hook`,
  `src/hooks.rs::the_tail_leaves_out_the_line_older_gits_add_as_a_pick_gives_up`,
  `app/e2e_tests/hooks.rs::e2e_integrate_and_replace_stopped_by_prepare_commit_msg_is_said_in_the_panel`,
  `app/e2e_tests/hooks.rs::e2e_a_commit_cancelled_while_its_hook_runs_is_not_put_on_the_hook`.

Rules of the result:

- Inputs: the operation (one of 10: commit, merge, rebase start, rebase continue, cherry-pick or revert, their
  continue, `am`, push, checkout, pull), git's error text, the hooks git runs in the repository (`core.hooksPath`, or
  the common `hooks` folder; husky 9's `.husky/_` stubs are read as `.husky`), and whether files are in conflict.
- The hooks each operation runs: commit and a replay's continue: `pre-commit`, `prepare-commit-msg`, `commit-msg`;
  merge: `pre-merge-commit`, `prepare-commit-msg`, `commit-msg`; rebase start: `pre-rebase`, `prepare-commit-msg`;
  rebase continue and replay: `prepare-commit-msg`; `am`: `applypatch-msg`, `pre-applypatch`; push: `pre-push`;
  checkout: `post-checkout`; pull: `pre-merge-commit`, `pre-rebase`, `prepare-commit-msg`, `commit-msg`.
- `None` when files are in conflict, the repository has no hook, or the user cancelled.
- A hook git names (`error: 'prepare-commit-msg' hook failed`, `The pre-rebase hook refused to rebase.`) is the one,
  when it exists here.
- Otherwise `None` when the error has another known cause: a lock file, the identity, the signature, a conflict,
  nothing to commit, files in the way, a refused or rejected push, the network or authentication, unrelated
  histories, a submodule's own push, files locked with Git LFS, a ref that isn't there, the last commit moved before a
  reword.
- Otherwise the operation's hooks that git left a trace of: every one for a commit, a replay's continue and `am`;
  for a merge or pull only with *Not committing merge*; `pre-push` only with *failed to push some refs* and no ref
  refused (`! [`); `post-checkout` only once git said it switched. Of those, the one named as a word of its own in
  the output wins (`husky - commit-msg script failed`); else all are named.
- `who()`: one hook *The 'commit-msg' hook*, several *The 'pre-commit' or 'commit-msg' hook*, with the manager when
  its file says it: *(husky)*, *(lefthook)*, *(pre-commit framework)*, *(Git LFS)*.
- The tail is the last 3 lines the stopping hook printed, without colours, git's own `error:` and `hint:` lines, the
  *fatal: cherry-pick failed* / *fatal: revert failed* git before 2.56 adds as it gives up, or the steps of a rebase
  before the one stopped.
- `needs_all_hooks_off` is true when a named hook is not one `--no-verify` skips (`pre-commit`, `commit-msg`,
  `pre-push`).

Examples:

- Commit, error `error: 'commit-msg' hook failed`, hooks `pre-commit` and `commit-msg` → *The 'commit-msg' hook*,
  `needs_all_hooks_off` false.
- Commit, error `husky - pre-commit script failed (code 1)` with no hook named by git, hooks `.husky/pre-commit` and
  `.husky/commit-msg` → *The 'pre-commit' hook (husky)*.
- Rebase start, error `The pre-rebase hook refused to rebase.` → *The 'pre-rebase' hook*.
- Push, error with `! [rejected] main -> main (non-fast-forward)`, hook `pre-push` → `None`.
- Rebase continue, error with `CONFLICT (content): Merge conflict in a.txt` → `None`.
- Commit, error `Please tell me who you are`, hook `pre-commit` → `None`.

### `hooks.retry-without-hooks` — Run again without hooks

Runs again exactly the action the hook stopped, this once with hooks off, from the note above the graph or the
palette, only where it was refused.

- **Kind**: Operation
- **Function**: the action itself under `ctrlgit_core::git::exec::without_hooks(f)` (`-c core.hooksPath=<no-hooks
  folder>` and `-c hook.<event>.enabled=false` for each event) or `git::exec::without_pre_rebase(f)` (`git rebase
  --no-verify`); a push first `ops::upload_lfs_before_push`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/hooks.rs`: `without_hooks_offered`, `hook_retry_offered`,
  `retry_hook_stop_without_hooks`, `run_without_hooks`, `still_where_it_failed`, `push_tags`;
  `app/submodule_push.rs` (`hooks_as_asked`, `still_on_branch`).
- **Entry points**: the button of the note above the graph: **Push without hooks**, **Force push without hooks**,
  **Push tag without hooks** / **Push tags without hooks**, **Retry without pre-rebase**, **Retry without any
  hooks**; the command palette, titled as the button (*Git: Push Without Hooks*, *Git: Force Push Without Hooks*,
  *Git: Push Tag Without Hooks*, *Git: Push Tags Without Hooks*, *Git: Retry Without pre-rebase*, *Git: Retry Without
  Any Hooks*), else *Git: Retry Without Hooks*.
- **Commands**: `PaletteCommand::RetryWithoutHooks`.
- **Offered when**: the note above the graph of the repository shown offers something to run again, and no git action
  is running.
- **Reads**: on the action's thread, before it runs: the branch checked out and its tip, compared with those of the
  refusal.
- **Plan**:
  - a push (toolbar, *Commit and Push*, *Push To…*, a branch dropped on a remote one): `git lfs push <remote> <ref>`
    when the repository uses Git LFS, then the same `git push …` with every hook off;
  - a force push: the same flag as chosen (`--force-with-lease` keeps its lease); for *Integrate and Replace*, only
    the force push with its lease, the commits being already re-applied;
  - tags: `git lfs push` then the same tag push, hooks off;
  - a rebase, drop or interactive rebase refused by `pre-rebase` alone: the same `git rebase --no-verify …`, so the
    replayed commits' hooks still run;
  - a pull: the same pull with every hook off (`git pull --no-verify` would still run `pre-rebase`);
  - the last commit's reword: `git commit --amend --only --cleanup=whitespace -F -` with every hook off, with the
    message typed (shown in the note; over 4,096 bytes in a file, as in `commit.reword`).
- **Thread**: *background*: the push and the async actions as git actions, the reword on the job queue.
- **Danger**: None beyond the action's own: a force push was confirmed when first asked and runs again with the same
  flag; the hooks stay in the repository.
- **Undo**: as the action run again (`undo.undo` for a rebase, drop or reword of the last commit; a push is not
  undone).
- **After**: the note goes; the action's own messages. A failure of the retry is never put on a hook.
- **Refuses**: palette *"No action stopped by a hook to run again"*, *"A Git operation is already running"*; from the
  palette with a note that offers nothing, *"The note of the hook offers nothing to run again"*; another branch
  checked out since: *"Nothing was pushed: '<branch>' is no longer checked out. Check it out and push again."*,
  *"Nothing was rebased: 'topic' is no longer checked out. Check it out and rebase again."*; the branch moved:
  *"Nothing was rebased: 'topic' has moved since the hook stopped it. Rebase again."* (*HEAD has moved* when
  detached).
- **Uses**: `hooks.stop-note`, `sync.push`, `sync.force-push`, `tag.push`, `rebase.onto`, `rebase.drop-commits`,
  `rebase.interactive`, `sync.pull`, `commit.reword`.
- **Tested by**: `app/e2e_tests/hooks.rs::e2e_a_push_refused_by_pre_push_can_be_pushed_without_hooks`,
  `app/e2e_tests/hooks.rs::e2e_a_force_push_a_push_to_and_a_tag_refused_by_pre_push_are_pushed_without_hooks`,
  `app/e2e_tests/hooks.rs::e2e_a_rebase_refused_by_pre_rebase_is_retried_without_hooks`,
  `app/e2e_tests/hooks.rs::e2e_a_pull_refused_by_pre_rebase_is_retried_with_every_hook_off`,
  `app/e2e_tests/hooks.rs::e2e_a_rebase_retry_never_rebases_a_branch_checked_out_since`,
  `app/e2e_tests/hooks.rs::e2e_a_hooks_retry_is_in_the_palette`,
  `crates/ctrlgit-core/tests/lfs_ops.rs::hooks_retry_without_hooks__knows_the_lfs_patterns_of_a_folder`.

Acceptance:

- [ ] After `pre-push` refuses the push of `main`, **Push without hooks** pushes `main` and the hook did not run.
- [ ] A force push with lease refused by `pre-push` runs again with `--force-with-lease`; git still refuses if the
      remote branch moved.
- [ ] After `pre-rebase` refuses a rebase, *Git: Retry Without pre-rebase* runs `git rebase --no-verify` and a
      `prepare-commit-msg` hook still runs for the replayed commits.
- [ ] After `pre-rebase` refuses a pull, **Retry without any hooks** pulls with every hook off.
- [ ] With `other` checked out after the refusal, the retry says *Nothing was rebased: 'topic' is no longer checked
      out. Check it out and rebase again.* and nothing runs.
- [ ] With no note, the palette command is dimmed with *No action stopped by a hook to run again*.

### `hooks.commit-without-hooks` — Commit without hooks

Commits again the message a hook refused, this once with `git commit --no-verify`, or with every hook off when
`prepare-commit-msg` refused it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::commit_changes_without_hooks(root, message, amend, signoff, gpg_sign, all_hooks) ->
  AppResult<()>` (`crates/ctrlgit-core/src/ops/index.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/hooks.rs` `commit_without_hooks`; the note in
  `inspector/mod.rs` (`CommitErrorClick::WithoutHooks`).
- **Entry points**: **Commit without hooks** in the note above the commit button.
- **Commands**: none (see **Differs**).
- **Offered when**: the last commit of this repository was refused by a hook (`commit_hook_stop`).
- **Plan**: `git commit --cleanup=whitespace -m <message> --no-verify` (a message over 10,000 bytes in a file, as in
  `commit.create`) with the box's `--amend`, `--signoff`, `-S` /
  `--no-gpg-sign`; when a hook `--no-verify` leaves running refused it (`prepare-commit-msg`), with every hook off
  too.
- **Thread**: *background*, the repository's job queue.
- **Danger**: None.
- **Undo**: as `commit.create`: `undo.undo` runs `git reset --soft`.
- **After**: *Changes committed without hooks* (*Last commit amended without hooks*); the push follows when *Push* is
  ticked and can run (`commit.commit-and-push`).
- **Refuses**: *"Write the commit message first"*; the submodule refusal of `commit.create`; git's refusal as *Commit
  failed: …*.
- **Uses**: `commit.create`, `hooks.stop-note`, `hooks.which-hook`.
- **Tested by**: `app/e2e_tests/hooks.rs::e2e_a_commit_refused_by_a_hook_can_be_made_without_hooks`,
  `app/e2e_tests/hooks.rs::e2e_a_commit_refused_while_another_repository_is_shown_keeps_its_message`,
  `tests/test_hooks.rs::commit_without_hooks_skips_what_refused_it`,
  `tests/test_hooks.rs::every_hook_off_includes_the_hooks_set_in_the_settings`.
- **Differs**: no palette command runs it: *Git: Retry Without Hooks* reads only the note above the graph
  (`app/hooks.rs:880`, `modals/command_palette.rs:1071`), and a refused commit keeps its stop in the commit box
  (`app/messages.rs:414`), so after one the palette says *No action stopped by a hook to run again*; the
  feature-completeness skill wants the note's way on in the palette.

Acceptance:

- [ ] After a `commit-msg` hook refuses *Fix the parser*, **Commit without hooks** commits it with `--no-verify` and
      says *Changes committed without hooks*.
- [ ] When `prepare-commit-msg` refused it, the tooltip says it skips *every hook of the repository* and the commit is
      made with that hook not run.
- [ ] A hook set in the settings (`hook.<name>.command`) does not run either when every hook is off.
- [ ] A commit refused while another repository is shown keeps its message and note in its own repository.

### `hooks.open-folder` — Open the hooks folder

Opens, in the file manager, the folder where git finds this repository's hooks, to read or change them.

- **Kind**: Operation
- **Function**: `crate::external::open(repaint, path, error)` on `ctrlgit_core::hooks::hook_file(root, folder)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/hooks.rs` `open_hooks_folder`.
- **Entry points**: **Open Hooks Folder** in every hook note; the command palette.
- **Commands**: `PaletteCommand::OpenHooksFolder` (*Git: Open Hooks Folder*).
- **Offered when**: the repository runs hooks.
- **Reads**: the folder from the refresh (`core.hooksPath`; `.husky` for husky 9, whose `core.hooksPath` is
  `.husky/_`; else `.git/hooks`), and one `is_dir` check at the click.
- **Thread**: *window* for the check; the file manager is started by `external::open`.
- **Danger**: None.
- **Undo**: nothing changes.
- **After**: *Opened the hooks folder '<folder>'*.
- **Refuses**: palette *"This repository runs no hooks"*; *"The hooks folder '<folder>' does not exist"*; *"Could not
  open the hooks folder '<folder>': <error>"*.
- **Uses**: `hooks.stop-note`.
- **Tested by**: `app/e2e_tests/hooks.rs::e2e_continue_without_hooks_and_the_hooks_folder_are_in_the_palette`,
  `tests/test_hooks.rs::active_hooks_are_those_git_runs`.

Acceptance:

- [ ] With a `pre-commit` hook in `.git/hooks`, *Git: Open Hooks Folder* says *Opened the hooks folder '.git/hooks'*.
- [ ] With `core.hooksPath=.husky/_` and husky's stubs, the folder opened is `.husky`.
- [ ] In a repository with no hook, the palette command is dimmed with *This repository runs no hooks*.
