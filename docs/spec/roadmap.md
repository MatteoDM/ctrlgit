# Roadmap

The catalog describes what CtrlGit does today: the cards *Documented* need no milestone. This roadmap takes the gaps
the documentation found, so that each milestone ends with fewer of them: the cards that *Differ* (every one is in the
**Features** of exactly one milestone), the rules marked *Target*, and the risks of [risks.md](risks.md). It is not
the product roadmap: new features stay in [`docs/ROADMAP.md`](../ROADMAP.md) (in Italian), and a new feature gets its
card, here or in the catalog, when its work starts.

**One list of decisions** (Matteo, 2026-12-12): what to do next is decided from [`docs/ROADMAP.md`](../ROADMAP.md)
only, which has one item per milestone below (*Le milestone della specifica*) pointing here. Each defect lives in one
place: a defect on a card is its **Differs** line, and `docs/ROADMAP.md` has no item of its own for it; a defect with no
card (a risk's scenario, a limit measured on Windows) is an item of `docs/ROADMAP.md`, and [risks.md](risks.md) points
to it.

**Next**: none under way. [M0](#m0--the-workshop), [M1](#m1--nothing-lost-without-asking),
[M2](#m2--settings-that-are-never-lost), [M3](#m3--the-window-never-waits) and
[M6](#m6--the-guide-tells-the-truth) are done, the last four with the 0.34 plan
([`docs/reviews/PIANO_0_34.md`](../reviews/PIANO_0_34.md)), and what comes after is
decided from [`docs/ROADMAP.md`](../ROADMAP.md). How to take a milestone: read its section, then each card it lists, in order;
change the code until the card's **Differs** line can be removed (or change the card, when the decision is that the
code is right), with the tests of its acceptance lines; then set the card *Documented* in the
[index](features/README.md). The index shows each card's status and milestone.

## M0 — The workshop

**Goal**: the documents are checked on every change, so they stay true.
**Depends on**: nothing.
**Status**: done (the documents written on 2026-12-11; checked again and Q11–Q12 answered on 2026-12-13, phase 6 of
the 0.32 plan).

### Beyond the cards

- **Code rules checked from now**: R2.6 (palette ↔ cards), R8.6 (settings ↔ settings page) and R7.1 for the documents
  and, since phase 6c of the 0.33 plan, for the strings of the interface, through `docs/spec/catalog.py` in the
  `verify` skill (R2.7 from *Target* to *Enforced*).
- **Decisions**: D1 (the Outcome shape is the target for new and changed code).
- **Gaps closed**: R2.7 from *Target* to *Enforced* (done with the documents).

### Exit criteria

- [x] The `verify` skill runs `docs/spec/check.sh` (the options of R2.6 and R8.6), and it says *no problems*.
- [x] `AGENTS.md` says that a visible change updates its card, the user guide and the CHANGELOG in the same commit.
- [x] Matteo has read the open questions Q11–Q12, which M1 needs: they are D26 and D27 (Q13 is D25).

## M1 — Nothing lost without asking

**Goal**: no action loses work, or acts on another remote than the one it names, without saying so first; Undo does
exactly what it says.
**Depends on**: [M0](#m0--the-workshop) (done); D27 settles the cherry-pick (Q12), D25 the force push (Q13).
**Status**: done: `undo.undo`, `settings.theme` and `app.show-working-changes` are *Documented* and RS1 is removed
(phase 1 of the 0.34 plan, 2026-12-16); the other eight cards are *Documented*, `tag.delete-remote` has its test, RS9
is removed and RS2 keeps only `settings.import`, which moves with its card to M2 (phase 2, 2026-12-17).

### Features

1. [`undo.undo`](features/undo.md#undoundo--undo-the-last-git-action) — Undo the last git action.
2. [`settings.theme`](features/settings.md#settingstheme--color-theme) — Color theme.
3. [`app.show-working-changes`](features/app.md#appshow-working-changes--show-the-working-changes) — Show the working changes.
4. [`branch.delete-remote`](features/branch.md#branchdelete-remote--delete-a-branch-on-its-remote) — Delete a branch on its remote.
5. [`tag.delete-remote`](features/tag.md#tagdelete-remote--delete-a-tag-on-the-remote) — Delete a tag on the remote.
6. [`remote.edit-url`](features/remote.md#remoteedit-url--change-a-remotes-urls) — Change a remote's URLs.
7. [`patch.export-archive`](features/patch.md#patchexport-archive--export-a-commit-as-an-archive) — Export a commit as an archive.
8. [`stash.apply`](features/stash.md#stashapply--apply-a-stash-and-keep-it) — Apply a stash and keep it.
9. [`stash.pop`](features/stash.md#stashpop--pop-a-stash) — Pop a stash.
10. [`reflog.lost-commits`](features/reflog.md#refloglost-commits--lost-commits-and-dropped-stashes) — Lost commits and dropped stashes.
11. [`pick.cherry-pick`](features/pick.md#pickcherry-pick--cherry-pick-commits-onto-the-current-branch) — Cherry-pick commits onto the current branch.

### Beyond the cards

- **Risks**: RS1 (removed), RS2 (its M1 part: `branch.delete-remote`, `remote.edit-url`, `patch.export-archive`; the
  rest is `settings.import`'s, in M2), RS9 (removed).
- **Decisions**: D27 (the cherry-pick stays a rebase, and the window calls it a cherry-pick: done in phase 2 of the
  0.34 plan); D25 (a force push from
  the drop menu asks first) is done since phase 3 of the 0.32 plan.

### Exit criteria

- [x] Every card above has a test named after it (R11.1) that fails on the code of today and passes after
      (`tag.delete-remote` was already right: its test fixes what it does).
- [x] No card above has a **Differs** line; each is *Documented* in the index.
- [x] RS1 and RS9 are removed from [risks.md](risks.md); RS2 names no card of M1 any more, and leaves with
      `settings.import` (M2).

## M2 — Settings that are never lost

**Goal**: the user's settings, accounts list and message history survive a damaged file, a second instance and a
failed save.
**Depends on**: [M0](#m0--the-workshop); Q4, Q5 and Q6 answered (D28, D29, D30).
**Status**: done: `settings.read` and `settings.save` are *Documented*, the two exit criteria on `config.json` hold
with their tests, and the slider's save leaves RS4 (phase 3 of the 0.34 plan, 2026-12-18); `settings.import` asks and
keeps what belongs to the machine, `commit-messages.json` has a version, its copies and a merge, and the core tests
read no git configuration of the developer (phase 3b, 2026-12-18).

### Features

1. [`settings.read`](features/settings.md#settingsread--read-the-settings) — Read the settings.
2. [`settings.save`](features/settings.md#settingssave--save-the-settings) — Save the settings.
3. [`settings.import`](features/settings.md#settingsimport--import-the-settings-from-a-file) — Import the settings from a file.

### Beyond the cards

- **Stored data**: [data.md](data.md) — a backup before any overwrite, a lock or a merge between instances, the error
  of every save shown; `commit-messages.json` gets a version.
- **Risks**: RS2 (`settings.import`), RS3; RS13 (core tests isolated from the developer's git configuration).

### Exit criteria

- [x] A test reads a `config.json` that cannot be read and checks that the file is still there, unchanged, after a save
      (`settings_save__a_file_that_cannot_be_read_is_never_written`; the one on exit:
      `settings_read__a_file_that_cannot_be_read_is_said_kept_on_exit_and_read_by_retry`).
- [x] Two instances saving different settings keep both, or the second says why it cannot
      (`settings_save__two_instances_keep_each_others_changes_to_the_same_lists`,
      `settings_save__instances_saving_at_once_keep_every_change`).
- [x] RS2, RS3 and RS13 are removed from [risks.md](risks.md)
      (`settings_import__e2e_asks_first_keeps_a_copy_and_what_belongs_here`,
      `commit_previous_messages__two_instances_keep_each_others_messages`,
      `core_tests__ctrlgit_s_git_reads_no_configuration_of_whoever_runs_them`).

## M3 — The window never waits

**Goal**: no git process, no unbounded read and no whole-list layout runs on the window's thread, on the reference
machine (Windows with an antivirus, a very large repository).
**Depends on**: [M0](#m0--the-workshop).
**Status**: done: the 14 cards are *Documented* (phases 6a, 6b and 6c of the 0.34 plan, 2026-12-18 and 2026-12-19), each
with a test that counts no git process and no counted read on the window's thread; the budgets QA15–QA19 have a test of
their counts and a benchmark that fails over their time; RS4 and RS5 are removed, and RS14 no longer names the budgets.

### Features

1. [`repo.open`](features/repo.md#repoopen--open-a-repository) — Open a repository.
2. [`diff.file-view`](features/diff.md#difffile-view--show-a-file) — Show a file.
3. [`history.blame`](features/history.md#historyblame--blame) — Blame.
4. [`conflict.save`](features/conflict.md#conflictsave--save-the-output-and-mark-the-file-resolved) — Save the Output and mark the file resolved.
5. [`conflict.mark-resolved`](features/conflict.md#conflictmark-resolved--mark-files-resolved-as-they-are-on-disk) — Mark files resolved as they are on disk.
6. [`conflict.open-in-merge-tool`](features/conflict.md#conflictopen-in-merge-tool--open-a-conflict-in-the-external-merge-tool) — Open a conflict in the external merge tool.
7. [`operation.panel`](features/operation.md#operationpanel--operation-panel) — Operation panel.
8. [`conflict.rerere-run`](features/conflict.md#conflictrerere-run--apply-the-recorded-resolutions) — Apply the recorded resolutions.
9. [`rebase.update-refs`](features/rebase.md#rebaseupdate-refs--choose-whether-a-rebase-moves-the-stacked-branches) — Choose whether a rebase moves the stacked branches.
10. [`submodule.push-first`](features/submodule.md#submodulepush-first--push-the-submodule-commits-a-push-records) — Push the submodule commits a push records.
11. [`settings.autocrlf`](features/settings.md#settingsautocrlf--gits-line-ending-conversion) — Git's line ending conversion.
12. [`settings.open`](features/settings.md#settingsopen--the-settings-page) — The Settings page.
13. [`ai.commit-message`](features/ai.md#aicommit-message--generate-a-commit-message-with-ai) — Generate a commit message with AI.

### Beyond the cards

- `graph.load-more`, the fourteenth card, was done here too; it differed again, on another point, closed in
  [M7](#m7--the-graph-reaches-every-commit).
- **Quality**: QA15–QA19 of [quality.md](quality.md) get a test that fails above their budget.
- **Risks**: RS4, RS5, RS14 (the budgets).
- **Numbers**: each change reports before/after numbers, as the `performance` skill asks.

### Exit criteria

- [x] A test counts the git processes and file reads of each card's action on the window's thread: none
      (`app/e2e_tests/window_thread.rs`, `file_views.rs` and `budgets.rs`, with `git::exec::take_window_thread_work`).
- [x] The blame view of a 100,000-line file draws only the visible rows
      (`history_blame__e2e_a_long_file_draws_only_the_rows_on_screen`; the 100,000 lines: `bench_file_views`).
- [x] RS4 and RS5 are removed from [risks.md](risks.md).

## M4 — Every action in the palette

**Goal**: every action a user may want to run by name is a palette command, as the `feature-completeness` skill
requires.
**Depends on**: [M0](#m0--the-workshop).
**Status**: planned

### Features

1. [`commit.reword`](features/commit.md#commitreword--edit-any-commit-message) — Edit any commit message.
2. [`hooks.commit-without-hooks`](features/hooks.md#hookscommit-without-hooks--commit-without-hooks) — Commit without hooks.
3. [`remote.rename`](features/remote.md#remoterename--rename-a-remote) — Rename a remote.
4. [`remote.remove`](features/remote.md#remoteremove--remove-a-remote) — Remove a remote.
5. [`tag.delete`](features/tag.md#tagdelete--delete-a-tag-here) — Delete a tag here.
6. [`tag.push`](features/tag.md#tagpush--push-tags) — Push tags.
7. [`stash.drop`](features/stash.md#stashdrop--drop-one-or-several-stashes) — Drop one or several stashes.
8. [`stash.branch`](features/stash.md#stashbranch--create-a-branch-from-a-stash) — Create a branch from a stash.
9. [`patch.export`](features/patch.md#patchexport--export-a-commit-as-a-patch) — Export a commit as a patch.
10. [`worktree.open`](features/worktree.md#worktreeopen--open-a-worktree) — Open a worktree.
11. [`worktree.lock`](features/worktree.md#worktreelock--lock-or-unlock-a-worktree) — Lock or unlock a worktree.
12. [`submodule.update-from-remote`](features/submodule.md#submoduleupdate-from-remote--update-a-submodule-from-its-remote-branch) — Update a submodule from its remote branch.
13. [`submodule.return-to-parent`](features/submodule.md#submodulereturn-to-parent--return-to-the-parent-repository) — Return to the parent repository.
14. [`sync.cancel`](features/sync.md#synccancel--cancel-what-runs-in-the-repository) — Cancel what runs in the repository.
15. [`graph.solo`](features/graph.md#graphsolo--solo-a-branch) — Solo a branch.
16. [`history.file-history`](features/history.md#historyfile-history--file-history) — File history.
17. [`history.file-as-committed`](features/history.md#historyfile-as-committed--the-file-as-a-commit-has-it) — The file as a commit has it.
18. [`diff.show`](features/diff.md#diffshow--show-the-diff-of-a-changed-file) — Show the diff of a changed file.
19. [`conflict.resolve-with-ai`](features/conflict.md#conflictresolve-with-ai--resolve-the-conflicts-with-the-ai) — Resolve the conflicts with the AI.
20. [`account.saved-credentials`](features/account.md#accountsaved-credentials--saved-credentials-and-forget-saved-credentials) — Saved credentials and Forget Saved Credentials.

### Beyond the cards

- **Risks**: RS6.
- **Code rules**: R2.3 extended to these commands; `catalog.py --commands` keeps every new command on a card.

### Exit criteria

- [ ] Each new command is on its card's **Commands** line and has a reason it cannot run, tested.
- [ ] RS6 is removed from [risks.md](risks.md).

## M5 — The palette says why, and runs the button's code

**Goal**: the palette never offers a command that will fail for a reason it already knows, shows the state of every
toggle, and runs the same code as the button.
**Depends on**: [M4](#m4--every-action-in-the-palette).
**Status**: planned; card 10 is already *Documented* (phase 8 of the 0.34 plan, 2026-12-19).

### Features

1. [`settings.export`](features/settings.md#settingsexport--export-the-settings-to-a-file) — Export the settings to a file.
2. [`settings.reset`](features/settings.md#settingsreset--reset-preferences) — Reset preferences.
3. [`settings.clear-recent`](features/settings.md#settingsclear-recent--clear-the-recent-repositories) — Clear the recent repositories.
4. [`lfs.pull`](features/lfs.md#lfspull--pull-the-lfs-files-of-the-checked-out-commit) — Pull the LFS files of the checked-out commit.
5. [`stash.save`](features/stash.md#stashsave--stash-the-working-changes) — Stash the working changes.
6. [`stash.save-staged`](features/stash.md#stashsave-staged--stash-the-staged-changes-only) — Stash the staged changes only.
7. [`large-repo.write-commit-graph`](features/large-repo.md#large-repowrite-commit-graph--write-the-commit-graph) — Write the commit-graph.
8. [`changes.clear-locally-ignored`](features/changes.md#changesclear-locally-ignored--clear-every-assume-unchanged-or-skip-worktree-mark) — Clear every assume-unchanged or skip-worktree mark.
9. [`bisect.view`](features/bisect.md#bisectview--the-bisect-view) — The Bisect view.
10. [`diff.hex-diff`](features/diff.md#diffhex-diff--hex-diff) — Hex diff.
11. [`app.toggle-sidebar`](features/app.md#apptoggle-sidebar--show-or-hide-the-sidebar) — Show or hide the sidebar.
12. [`app.toggle-inspector`](features/app.md#apptoggle-inspector--show-or-hide-the-inspector) — Show or hide the inspector.
13. [`conflict.rerere-toggle`](features/conflict.md#conflictrerere-toggle--turn-the-reuse-of-recorded-resolutions-on-or-off) — Turn the reuse of recorded resolutions on or off.
14. [`app.terminal-drawer`](features/app.md#appterminal-drawer--integrated-terminal) — Integrated terminal.
15. [`repo.reveal-in-file-manager`](features/repo.md#reporeveal-in-file-manager--reveal-the-repository-in-the-file-manager) — Reveal the repository in the file manager.
16. [`repo.open-in-terminal`](features/repo.md#repoopen-in-terminal--open-the-repository-in-a-system-terminal) — Open the repository in a system terminal.
17. [`worktree.prune`](features/worktree.md#worktreeprune--prune-worktrees) — Prune worktrees.
18. [`pr.list`](features/pr.md#prlist--pull-requests-in-the-sidebar) — Pull requests in the sidebar.
19. [`pr.checkout`](features/pr.md#prcheckout--check-out-a-pull-request) — Check out a pull request.

### Beyond the cards

- **Risks**: RS7, RS8, RS10 (with Q2: the pull request commands reach the Git Console, or are replaced by REST).

### Exit criteria

- [ ] Each command above has a test of its unavailable reason, or of the same message as its button.
- [ ] RS7, RS8 and RS10 are removed from [risks.md](risks.md).

## M6 — The guide tells the truth

**Goal**: the user guide and the code agree; where they did not, the card says which side was changed and why.
**Depends on**: [M0](#m0--the-workshop).
**Status**: done (phase 5 of the 0.34 plan, 2026-12-18): the code changed where the guide promised the right thing
(`Esc` in Compare's edit mode, `Ctrl+S` in the merge tool, a line's history in a commit's file view, the Files tab
read again when the index changes); for `diff.edit-file` the Settings text changed instead, since the editor already
kept each file's line endings as the guide says. The three patch cards were done before (D26).

### Features

1. [`compare.edit-file`](features/compare.md#compareedit-file--edit-a-file-from-compare) — Edit a file from Compare.
2. [`conflict.resolve`](features/conflict.md#conflictresolve--the-3-way-merge-tool) — The 3-way merge tool.
3. [`diff.edit-file`](features/diff.md#diffedit-file--edit-a-file-in-ctrlgit) — Edit a file in CtrlGit.
4. [`history.line-history`](features/history.md#historyline-history--history-of-selected-lines) — History of selected lines.
5. [`history.files-tab`](features/history.md#historyfiles-tab--the-files-tab) — The Files tab.
6. [`patch.apply`](features/patch.md#patchapply--apply-a-patch-from-a-file) — Apply a patch from a file.
7. [`patch.export-working`](features/patch.md#patchexport-working--export-the-working-changes-as-a-patch) — Export the working changes as a patch.
8. [`stash.export-patch`](features/stash.md#stashexport-patch--export-a-stash-as-a-patch) — Export a stash as a patch.

### Beyond the cards

- **Risks**: RS11.
- **Documents**: the user guide and the README changed in the same commits as the code.
- **Decisions**: D26: the interface says *working tree*, never `"Working Copy"` (`patch.apply`, `patch.export-working`,
  `stash.export-patch`; the merge-commit note of `patch.export` in M4). Done in phase 6c of the 0.33 plan: no
  interface text says it, and `"working copy"` is in the **Avoid** column of the [glossary](glossary.md), checked on
  the strings of the code too.

### Exit criteria

- [x] No card above has a **Differs** line.
- [x] RS11 is removed from [risks.md](risks.md)
      (`compare_edit_file__esc_goes_back_to_the_line_the_editor_had_at_its_top`,
      `conflict_resolve__ctrl_s_saves_the_output_and_marks_it_resolved`,
      `diff_edit_file__a_save_keeps_the_file_s_line_endings_whatever_the_setting`,
      `history_line_history__lines_selected_in_a_commit_s_file_view_list_their_commits`,
      `history_files_tab__a_commit_or_checkout_that_adds_or_removes_files_is_listed`).

## M7 — The graph reaches every commit

**Goal**: a commit chosen anywhere is reached in the graph, and an action on it is on that commit, loaded or not.
**Depends on**: step 2 of *La storia lunga* in [`docs/ROADMAP.md`](../ROADMAP.md) (the graph from one commit down).
**Status**: done (step 2 of the long history, 0.37, 2026-12-30), with the card `graph.from-commit` new beside the two. Found by the
analysis of the long history (2026-12-23, defects D1 and D12).

### Features

1. [`graph.load-more`](features/graph.md#graphload-more--load-more-history) — Load more history.
2. [`history.search-code`](features/history.md#historysearch-code--search-code-at-a-commit) — Search code at a commit.

### Exit criteria

- [x] *Show in Graph* from a file's history and from *Range-Diff* brings the graph to a commit not loaded, each tested.
- [x] *Search Code* from the palette searches the commit selected when it is not loaded, tested.

## Not planned

- [`repo.auto-refresh`](features/repo.md#repoauto-refresh--refresh-by-itself-and-the-watcher) — the watcher's message
  does not wake a window that is still: found on 2026-12-22 with `notify` 9, there before it, and in no milestone yet.
  Done when the message asks for a frame, with no more frames while nothing changes, and a test checks it.
- [`diff.mermaid-diagrams`](features/diff.md#diffmermaid-diagrams--mermaid-diagrams-in-the-markdown-preview) — the
  pixels of a diagram drawn with no time limit, a kind not supported, too many edges and a formula refused with the
  library's words, and labels in scripts the interface's font does not have: found on 2026-12-23 with `merman` 0.13,
  there before it, and in no milestone yet. Done when the drawing stops at the limit with the reason, those reasons are
  CtrlGit's, and such labels are readable or the block shows its code, each with a test.
- RS15 — macOS run and tested: not before 1.0 (D19).
- R2.8 — moving existing features to the Outcome shape: only the code changed anyway (D1, Q8).
- R11.1 — a test named after every card: the cards of each milestone above get theirs; the others when their area is
  touched (`catalog.py --tests crates` lists them).

## Before a release

- [ ] `docs/spec/check.sh` says *no problems*.
- [ ] Every card changed since the last release matches the code; the index's statuses are up to date.
- [ ] [security.md](security.md) reviewed if a boundary, a secret or a service was added.
