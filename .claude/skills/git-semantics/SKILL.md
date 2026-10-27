---
name: git-semantics
description: Check that a CtrlGit action does what git, and the git GUIs professionals already use (VS Code, GitKraken, Fork, Sublime Merge, GitHub Desktop), would do — undo/redo, discard, push/force push, pull, reword/rebase, hooks, keyboard shortcuts, commit messages, error handling. Use before adding or changing any action that runs git or rewrites history, a keyboard shortcut, a destructive confirmation, or the environment git runs in; and when reviewing such a change or asked whether CtrlGit "behaves like git".
---

# Git semantics: behave like git, never surprise the user

A git GUI is trusted with the user's work: a button that does something different from what its
label, git, or the other GUIs do is a data-loss bug even when the code "works". These rules come
from `docs/GIT_SEMANTICS_AUDIT.md`, where each one was a real bug reproduced against real git.
Every rule has a regression test; keep it passing and add one for every new case.

## 1. Start from the canonical behaviour

Before writing the command, write down in one sentence what `git` does for this action and what
VS Code / GitKraken / Fork do. If CtrlGit has to differ, the UI must say so in the label or the
confirmation. Then check the edge states, which is where the bugs were:

- an operation in progress (merge, rebase, cherry-pick, revert, bisect) —
  `crate::git::gitdir::detect_operation`;
- a file that is both staged and unstaged;
- detached HEAD, unborn branch, no upstream, several remotes, no `origin`;
- the branch already pushed (`git branch -r --contains <commit>`);
- merges in the range being rewritten (`-s ours`, conflicts resolved by hand, "evil" merges);
- the action started while a background fetch or refresh runs.

## 2. Rules

**Keyboard shortcuts.** A global shortcut never fires while a text field has the keyboard
(`ui.ctx().egui_wants_keyboard_input()`): Ctrl+Z in the commit message or in the conflict editor
is text undo. Test: `e2e_ctrl_z_while_typing_does_not_undo_a_commit`.

**Undo/Redo** (`ops::undo`, `ops::redo`). Undo only what CtrlGit can invert exactly — a commit
(`reset --soft`, the staging area is kept), an amend, a branch checkout — and refuses everything
else (merge, pull, rebase, reset by hand, an operation in progress) with a sentence saying why.
Tests in `tests/ops_workflows_e2e.rs`: `undo_refuses_*`, `undo_of_a_commit_keeps_*`.

**Discard.** Discard from the *Unstaged* list restores the working tree **from the index**
(`git restore --worktree`): what is staged stays staged. Only an explicit "discard staged too"
goes back to `HEAD`. Test: `discard_unstaged_keeps_the_staged_part`.

**Force push.** Never force automatically. A rejected push first offers *Pull*; force is a
second, explicit choice (`PromptModal::PushRejected`). "Force with lease" never relies on a bare
`--force-with-lease`: the background fetch updates `origin/*`, which makes it always pass.
`ops::push` checks that the remote's known tip was contained by the branch (its tip or reflog,
what `--force-if-includes` checks) and passes an explicit `--force-with-lease=<ref>:<sha>`.
Tests: `force_with_lease_refuses_after_a_background_fetch` and its neighbours in
`tests/test_push_ops.rs`, `e2e_a_rejected_push_offers_pull_before_force`.

**Rewriting messages.** Changing a message never changes a tree: rewrite with `commit-tree`
reusing each commit's tree, not with `rebase` (which re-merges). Test:
`reword_keeps_every_tree_across_an_ours_merge`.

**Hooks.** Repository hooks run as they would with git. When CtrlGit points `core.hooksPath`
somewhere, the directory is private to the user (`git::exec::no_hooks_dir`), never a shared
`/tmp` path. Test: `the_empty_hooks_directory_is_private`. Rebase, cherry-pick and revert run
hooks too (git runs `prepare-commit-msg` on replayed commits, `commit-msg` on a continued
cherry-pick); skipping them is the user's choice — the opt-in
`ctrlgit.git.skipHooksWhenReplaying`, or **Continue without hooks**
(`ops::continue_operation_without_hooks`) once a hook stopped a replay. Tests:
`replaying_commits_runs_the_hooks_as_git_does_and_can_skip_them`,
`e2e_a_rebase_stopped_by_a_hook_continues_without_hooks`.

**Commit messages.** A message typed in the GUI is never lost to a refused commit: the commit
job carries it (`JobFollowUp::Commit`) and puts it back when git fails (a hook, no identity).
Amend starts from the last commit's message and warns when that commit is pushed. Tests:
`e2e_a_refused_commit_keeps_its_message`,
`e2e_amend_starts_from_the_last_message_and_warns_when_pushed`.

**User configuration wins.** Don't pass flags that override what the user configured in git
(`pull.rebase`, `pull.ff`, `push.default`, `submodule.recurse`) unless the user chose so in
CtrlGit and the label says it. Every pull goes through `ops::pull_args` / `PullMode` (default:
what git is configured to do); its label comes from `PullMode::label`. Submodules are left to
git's `submodule.recurse` unless *Update submodules after checkout* is on, and even then never
`--init`. Tests: `pull_follows_the_git_configuration_unless_a_mode_is_chosen`
(`tests/pull_config.rs`), `clone_and_selected_submodule_updates_use_local_repositories`.

**Errors.** Never `let _ =` the result of a step the user believes happened (a fast-forward, a
submodule update): report it — `ops::checkout` returns the status line, saying when the local
branch was not moved and why. Don't recognise git errors by their English text without forcing
the messages to English (`LC_ALL=C`, as `ops::push` does), since git is localised.
*(Open elsewhere: audit item 14.)* Tests: `checkout_of_a_remote_branch_*`.

**Searching and comparing.** A query typed by the user is text (`--fixed-strings`), not a
pattern, unless the UI says *regex*. Two commits compared go from the older to the newer, as
`git diff old new`. Tests: `searching_commits_matches_the_text_not_a_pattern`,
`two_compared_commits_go_from_the_older_to_the_newer`.

**Environment.** Anything CtrlGit writes outside the repository (temporary files, helper
directories) goes in a per-user location and is checked to belong to the user before use.

## 3. Tests

- Reproduce the canonical behaviour with plain `git` first (a short script in the test or the
  audit doc), then assert CtrlGit matches it on a real throwaway repository
  (`write-tests` skill).
- Assert on the repository afterwards: `git status --porcelain`, `git show :<path>` (index),
  file contents, `rev-parse HEAD^{tree}`, the remote's log — not only on `Ok(())`.
- For refusals, assert both the error and that nothing changed.
- A shortcut or destructive flow also gets a headless e2e test in
  `crates/ctrlgit-ui/src/app/e2e_tests.rs`.

## 4. Docs

Record a new canonical rule here, the case and its fix in `docs/GIT_SEMANTICS_AUDIT.md`, the
behaviour in `docs/USER_GUIDE.md`, and a line under `## [Unreleased]` in `CHANGELOG.md`.
