---
name: git-semantics
description: Check that a CtrlGit action does what git, and the established git GUIs professionals already use would do — undo/redo, discard, push/force push, pull, reword/rebase, hooks, keyboard shortcuts, commit messages, error handling. Use before adding or changing any action that runs git or rewrites history, a keyboard shortcut, a destructive confirmation, or the environment git runs in; and when reviewing such a change or asked whether CtrlGit "behaves like git".
---

# Git semantics: behave like git, never surprise the user

A git GUI is trusted with the user's work: a button that does something different from what its
label, git, or the other GUIs do is a data-loss bug even when the code "works". These rules come
from `docs/reviews/GIT_SEMANTICS_AUDIT.md`, where each one was a real bug reproduced against real git.
Every rule has a regression test; keep it passing and add one for every new case.

## 1. Start from the canonical behaviour

Before writing the command, write down in one sentence what `git` does for this action and what
the established git GUIs do (the reference clients are listed in the private notes, outside the
repository: never name them in the code or the docs). If CtrlGit has to differ, the UI must say so in the label or the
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
is text undo. Test: `e2e_ctrl_z_while_typing_does_not_undo_a_commit`. Nor behind a dialog, a
window, the palette or a menu (`something_on_top`): Undo, Redo, `Ctrl+H`, `Ctrl+,` and `Ctrl+F` wait for it
as `Ctrl+P` does (`e2e_undo_reflog_and_settings_keys_wait_for_a_dialog`). Only a key that types
nothing and belongs to that field's view may pass: `F7` in the merge tool's Output and find bar
(`e2e_f7_goes_through_the_conflicts_from_the_output_and_the_find_bar`). A key a dialog or field
uses itself is not taken by a panel behind it: Ctrl+Enter commits only from the commit message or
when nothing else has the keys (`InspectorState::keys_free`), and Alt+← (a word back in a field)
goes back only outside text. Tests: `e2e_ctrl_enter_in_a_dialog_does_not_commit_the_message_being_written`,
`e2e_alt_left_while_editing_a_file_moves_the_caret_and_keeps_it_open`.

**Undo/Redo** (`ops::undo`, `ops::redo`). Undo only what CtrlGit can invert exactly — a commit
(`reset --soft`, the staging area is kept), an amend, a branch checkout, a drop of commits
(`reset --keep` to the branch's tip before it, known by its `ctrlgit-drop` reflog entry), a reset —
and refuses everything else (merge, pull, rebase, an operation in progress) with a sentence saying why.
A reset's entry (`reset: moving to …`, the same from CtrlGit or a terminal, as `git reset HEAD@{1}`
undoes either) does not say the mode, so Undo reads it from the files the move changes
(`HeadMove::of_reset`): the index has them as before (a soft reset) → `reset --soft`; else the working tree
has them so (a mixed reset, files untouched) → their index entries back, then `reset --soft`, the files and the
rest of the staging area kept; else → `reset --keep`, and when git refuses, Undo refuses: never `--mixed` after
it, which left a hard reset's files and said *Undid the reset* (RS1; Matteo, 2026-12-16). A mixed reset followed
by changes to its files is refused too: it cannot be told from a hard one. Files in conflict with no operation in
progress (a stash applied in conflict) refuse it before anything moves (`git ls-files -u`); the mixed way's index
entries go back in one command (`--literal-pathspecs reset --pathspec-from-file=- --pathspec-file-nul`, the names as
bytes). The move is recorded in the reflog (`ctrlgit-undo reset soft|mixed|hard`), and Redo does the same one.
A `reset: moving to HEAD` that left HEAD on the same commit (a stash, Unstage All, Discard All)
is passed over (`last_head_action` returns the entry and its `HEAD@{n}`), never "undone".
Tests in `tests/ops_workflows_e2e.rs`: `undo_refuses_*`, `undo_of_a_commit_keeps_*`; `tests/undo_reset.rs`.

**A stopped operation** (decision D32). git's `reset`, `stash` and a rebase with an autostash forget a stopped merge,
cherry-pick or revert and say nothing. What would end an operation, start another one or put its files aside is refused
before git runs with the way out: `ops::refuse_during_an_operation(root, "stash")` at the top of the core function,
`branch_menu::off_during_an_operation` for its entry in a menu, `OPERATION_FIRST` in the palette. Two exceptions: a
bisect stops nothing, and at a stop of a rebase whose commit is in the branch (`ops::step_applied`: an `edit`, a
`break`, a failed `exec`) a reset, an amend, a commit and a stash run (`refuse_but_at_an_applied_step`), while *Skip*, which would
keep the commit and throw the changes away, is off. *Unstage All* names the staged files then, never a bare `git reset`.
`tests/history_moves.rs` reads the sources and fails for a new command without the check; GIT_SEMANTICS_AUDIT.md, 67.
Tests: `tests/operation_in_progress.rs`, `app/e2e_tests/stopped_operation.rs`.

**Discard.** Discard from the *Unstaged* list restores the working tree **from the index**
(`git restore --worktree`): what is staged stays staged. Only an explicit "discard staged too"
goes back to `HEAD`. Test: `discard_unstaged_keeps_the_staged_part`. That includes *Discard
all* in the list's header (`ops::discard_unstaged_changes`, whole-tree commands: `restore
--worktree --ignore-unmerged`, and `clean -fd` only when the list shows untracked files): a file
added with `git add -N` leaves the index through `git rm --cached` without `--force`, which
refuses one with staged content; the full discard is the graph's *Discard all changes...*.
Tests: `discard_all_of_the_unstaged_list_keeps_what_is_staged` and its neighbours in
`tests/ops_workflows_e2e.rs`.

**No commit yet, or not read.** `git rev-parse HEAD` fails before the first commit and with a branch git can't read (its
file empty after a power cut, held by another program), and before the first commit a discard deletes every file of the
index. Ask `git::head::commit_checked_out(root, "Nothing was …")`: `Ok(None)` only when the branch is in no file, has no log
and git finds none, a refusal
with the file and the way out when it can't be read; `tests/head_reads.rs` fails for a point that asks by itself.
GIT_SEMANTICS_AUDIT.md, 73. Tests: `tests/read_before_discarding.rs`.

**A part that can't be read.** git answers with an empty list, exit 0, for a damaged `refs/stash`, leaves a damaged branch
out of `for-each-ref` with a warning, and says every file is staged when the branch checked out is the one. A read that
feeds the window gives what it read or why it could not (`ctrlgit_core::unread`), never `unwrap_or_default()`: the part is
named (`RepoState::unread`), stays as it was shown, and a new action says which parts it goes by (`app/unread.rs`, `of_*`).
Where references are in a reftable, `HEAD` always names `.invalid` and `CHERRY_PICK_HEAD` is no file: `git::reftable`.
GIT_SEMANTICS_AUDIT.md, 78. Tests: `tests/unread_parts.rs`, `tests/reftable.rs`, `tests/unread_reads.rs`.

**Discard to the bin.** With `ctrlgit.discard.moveToTrash` (on by default) every discard of files first moves to the system's bin exactly what git is about to
throw away, and nothing else: the files that differ from what they go back to (`git diff
--name-only --diff-filter=d --ignore-submodules=all`, against `HEAD` or the index) and the
untracked files `git clean -fd` deletes (`ls-files --others --exclude-standard`, no ignored file,
no nested repository). In one call, in process (`ctrlgit_core::trash`), never a process
per file; if the bin refuses, git does not run. On Windows a file of them another program holds open without
sharing its deletion refuses the discard before the bin takes anything, naming it (`refuse_held_open`: one open per
file asking only `DELETE`, sharing all, `ERROR_SHARING_VIOLATION`; never inside a folder holding a `.git`; ~34 µs a file on the node; 0.34 plan, phase 1c;
test `changes_discard__a_file_held_open_refuses_before_the_bin_takes_anything`); a program that opens it after
that look, or a running `.exe`, still stops the bin halfway, which the message says. The same for a stash's reset: *Stash Anyway* with the
untracked files bins, of a folder standing where the last commit has a file, only its ignored files, a folder
all ignored as one (`ignored_files_in`: `--directory`, file by file when git lists nothing there), never the folder: `git stash -u` saves its untracked files (review of the 0.33, minor 18; test
`stash_save__stash_anyway_bins_only_the_ignored_files_of_a_folder_where_the_commit_has_a_file`). Partial discards (lines, hunks) are not binned. Tests never reach the user's bin (a stand-in folder):
`tests/discard_to_trash.rs`, `e2e_a_discarded_file_goes_to_the_bin_and_the_question_says_so`.

**A discard does what its question read, or nothing.** Every action of the working tree's guard
reads first and acts after: `Guard::plan_discarding` / `plan_a_restore` read what it keeps, what
goes and what the bin takes without changing anything, and `ops::working_tree_preview` is that
read (every discard, *Discard All*, the autostash, *Put Back*, *Undo Stash Apply*, a restore,
*Discard Submodule Changes*, `deinit`). A discard's confirmation opens with the list on screen,
reads it on a thread and turns its button on only once it is there (off on a refusal); the
`*_asked` discards read again before their first command and refuse, with nothing touched, a
path the question did not name (*changed since the question*). Never move anything to the bin
while reading. Tests: `tests/working_tree_preview.rs`, `tests/discard_invariants.rs`,
`e2e_discard_confirmation_waits_for_the_guard_and_names_what_the_list_does_not_show`.

**Hard Reset.** `git reset --hard <commit>` (the graph's and the reflog's *Hard (discard all
changes)*) goes through the guard, `ops::hard_reset` / `hard_reset_asked` (`plan_hard_reset`,
`Guard::plan_a_hard_reset`); `ops::reset` refuses `hard`, and the source test sees `reset --hard`,
a mode made with `format!("--…")` and any `"--hard"` written outside the guard. git takes no paths there, so the guard keeps nothing out:
it bins what goes, or refuses. What goes, as Git 2.56 does it: the work no commit holds (staged
and unstaged changes, files staged as new or with `add -N`, files in conflict, the local changes
of a file marked *Assume Unchanged* when the commit has the index's version: git writes over
them) and what stands where the commit writes its files (an untracked or ignored file where it
has a file, a folder where it has a file with all it holds, a file where it has a folder or a
submodule); a file whose content is `HEAD`'s is not binned (`ORIG_HEAD` keeps it; before the first commit,
one with the commit's content). Refused before
anything: a repository (a `.git`, sound or broken, a submodule's, or bare) in a folder git deletes,
writes the commit's files into or deletes files of the index from (not one where it only puts
back a file as the index has it), and a file marked *Skip Worktree* or *Assume Unchanged* with local changes
that the commit changes or lacks (git: "not uptodate"); one only touched is git's own refusal too
(it reads the stat data), so `read-tree -n --reset -u` runs before the bin when such a file is
there. On Windows a file the reset moves to the bin, writes or deletes that another program holds open refuses
it before the bin and git, bin on or off (QA8, decision D-E; `HardResetPlan`'s `written_by_git`; test
`reset_hard__a_file_held_open_refuses_before_anything_is_touched`). A *Skip Worktree* file the commit leaves stays, named kept; in a sparse checkout git applies
the patterns again, as a checkout does (an untracked file outside them where the commit has a
file, which git leaves, is binned all the same: the patterns are not read). Names are read
literally (`--literal-pathspecs`): a top-level `:x` is pathspec magic otherwise. Always `-c submodule.recurse=false`. The question of
both entries (graph and reflog) reads the guard as a discard's does (`guarded_action`:
`WorkingTreeAction::HardReset`): it opens with its text, names what goes (eight files, then how
many more; `check_still` counts all of `lost` as named) and whether the bin takes it, a staged
version no commit and no file on disk holds apart (`lost_staged`, lost whatever the bin: its file gone from the disk, back to `HEAD`'s
content, which no diff against `HEAD` sees, or with a third content, which the bin takes instead; not an entry of `git add -N`,
nor when the commit has that version), or the refusal, and turns *Hard reset* on only once read; its answer runs
`hard_reset_asked` with what it showed (*changed since the question* otherwise) in the dialog's
repository. It says Undo puts the commits back, not the changes. With the question turned off the
app runs `hard_reset_unasked` (an empty preview): refused, naming what would go and how to go on,
whenever anything would go, `lost_staged` included. Tests: `tests/hard_reset.rs`, the generator's `HardReset`,
`e2e_hard_reset_confirmation_*`, `e2e_hard_reset_without_its_confirmation_refuses_to_throw_work_away`.

**A repository where a checkout writes a file.** Where `HEAD` has a gitlink and the commit checked out has a file or
a link (at that path or a folder above it), `git checkout`, `git switch` (`--recurse-submodules` too) and `git reset
--keep` delete the gitlink's folder with the repository in it, `.git` and uncommitted work, and say only *Switched
to* (Git 2.56; a submodule keeps its history in the Git directory). Every `checkout_step` of `checkout <target>`,
`checkout -b <name> <start>` and `reset --keep <target>`, the fast-forward of a remote branch's checkout and the
`reset --keep` of *Reset Local to Here* first run `working_tree_guard::refuse_repositories_a_move_deletes` (one `git
diff-tree HEAD <target>`; for `git checkout <name>` the branch `refs/heads/<name>` first, as git takes it before a tag
of that name): a repository at
any depth there is refused before git runs, naming it, as the Hard Reset refuses it, also for a clean submodule
(*Deinitialize* it first; Matteo, 2026-12-16). A folder or nothing at that path: git leaves the repository, and the
checkout runs. *Check Out Pull Request* asks `gh`, `glab` or `az` for the commit before they check it out
(`forge::look_before_the_cli`), and every `git submodule update` looks inside the submodules that move, at any depth,
fetching the commit first if need be (`submodule::before_an_update`); with `submodule.recurse` on a checkout looks there
too, and a pull leaves those submodules' update to CtrlGit. Every merge, rebase, cherry-pick, revert, `stash apply`/`pop`
and `bisect` CtrlGit starts, and their `--continue`, `--skip` and `--abort`, comes through `over_repositories::before`
(called by `git::exec`), which follows what git does to those folders commit by commit; a pull with a submodule checked
out runs in steps, so that what it fetched is looked at. A new way to run one of these commands is covered by itself; a
new option that takes a value goes in its list. Tests:
`tests/checkout_over_a_gitlink.rs`, `tests/submodule_over_a_gitlink.rs`, `tests/pull_request_over_a_gitlink.rs`, and
`tests/operations_over_a_gitlink.rs`, which compares each operation with git itself on random histories
(`CTRLGIT_SEED=1 CTRLGIT_ROUNDS=100 … -- --ignored`). The discards to `HEAD` (*Discard all changes*, `discard_files`) refuse in the
same way a repository in a folder holding files of `HEAD` the index no longer has there
(`refuse_repositories_written_from_head`, `git diff --cached --diff-filter=DT`: a clone staged as a gitlink where
`HEAD` has a folder, whose files `git restore --source=HEAD` writes over the clone's; not a staged change of a file the
index still tracks there, which is this repository's), and *Discard all changes* that takes the staged files of a
repository it keeps out of the index says *Unstaged the files of …*, never *Nothing was discarded*, also before the
first commit. Tests:
`changes_discard_all__refuses_to_write_head_s_files_into_a_clone_staged_where_a_folder_was`,
`changes_discard_all__says_it_unstaged_the_files_of_a_repository_it_kept`.

**A repository extension CtrlGit does not know.** The guard copies rules of git; an
`extensions.*` changes how git stores or reads the repository. git reads them from the common
Git directory's `config` (no `include`): at `core.repositoryFormatVersion` 1 one git does not
know refuses every command, at 0 git ignores it (a new extension is read only at 1 since git
2.28). So an extension CtrlGit does not know (`git::extensions::KNOWN_EXTENSIONS`, the ten of git
2.56) at version 1 adds a line to every question that lists what goes
(`WorkingTreePreview::unknown_extensions`, `extensions_note`, read in process once per
question): the list may be incomplete. Never a refusal (Matteo, 06/12/2026). A new git's
extension joins the list once the guard handles it and `scripts/test-guard-with-git.sh` passes
with that git. Tests: `tests/unknown_extensions.rs`,
`every_guard_question_says_an_unknown_extension_may_leave_its_list_incomplete`;
GIT_SEMANTICS_AUDIT.md, 57.

**Discard of a submodule.** `git restore` and `git checkout -- <path>` leave a submodule at
another commit and exit 0; every discard of files (one, *Discard all* of the list, the graph's
*Discard all changes*) then puts it back at the commit the index records, `git submodule update
--checkout -- <paths>` in one command (`ops::put_back_discarded_submodules`), as other git clients do. Never at the cost of its work,
and never `--force` (which throws its changes away): a submodule with uncommitted changes, commits no branch, tag or
remote branch has, or an operation in progress stays, the rest is discarded, and the error
(`AppError::PartlyDone`, or `Refused` when nothing else went) says why and names *Discard
Submodule Changes*; git guards its untracked files. Without a `.gitmodules` it costs nothing;
otherwise one `git diff` of the submodules under the paths, following `submodule.<name>.ignore`.
The confirmation says it first from the sidebar (`submodules_note`), and that a submodule does
not go to the bin. Tests: `every_discard_puts_a_submodule_at_another_commit_back_at_the_recorded_one`
and its neighbours in `tests/submodule_management.rs`,
`e2e_discard_and_discard_all_put_a_submodule_at_another_commit_back`,
`e2e_a_discard_git_leaves_undone_says_so_instead_of_discarded`.
Every submodule command names its path as `:(literal)<path>` (`lib[1]` as a pattern also matches
`lib1`), and those with a pathspec per submodule go in `command_line_batches`. *Discard Submodule
Changes* does what its dialog showed or nothing: the job carries the preview shown and
`discard_submodule_changes` refuses when a read at the click differs ("has changed since"); with
*Also delete* it cleans the untracked files listed, `:(literal)`, never a `git clean -fd` of the
tree (a folder git lists as untracked as a whole goes as one when everything git finds in it is
listed and it holds no `.git`: `ops::untracked_pathspecs`); a file the index adds goes too
(`clean -f -x`, `-N` and `-f` ones included). Going back to the recorded commit never costs what no commit holds
and the question can't name or bin (`read_going_back`, one rule for every discard that puts a
submodule back): a folder holding a repository where that commit has a file, or a repository of
the user's holding a file where it has one (git deletes or writes over an ignored one), refuses
*Discard Submodule Changes* before anything is touched, and so does a recorded commit not fetched
yet (Matteo, 2026-12-02: never fetched behind the question; it says to fetch); a discard of files
leaves such a submodule at its commit, and one whose going back writes over an ignored file too,
with why (`why_a_submodule_stays`). Going back runs with `-c submodule.recurse=false`
(`put_submodules_back`): with it on, git also moved the nested submodules and wrote over their
ignored files. A gitlink the index adds (a submodule moved with `git mv`; every one before the
first commit) whose folder has a `.git` git does not open is kept out of *Discard all changes*'
clean and named (`Guard::keep_gitlinks_git_would_delete`); one with no `.git` that holds files is
in the way, as a folder where an added file was (to the bin first, or kept with it off). Tests:
`discard_submodule_changes_refuses_to_go_back_over_an_ignored_repository`,
`a_submodule_discard_waits_for_the_recorded_commit_to_be_fetched`,
`a_discard_of_files_leaves_a_submodule_whose_going_back_writes_over_an_ignored_file`,
`discard_all_keeps_a_moved_submodule_whose_git_is_broken`,
`going_back_refuses_to_replace_a_file_of_an_ignored_repository_with_a_folder`,
`going_back_does_not_move_a_nested_submodule_with_submodule_recurse`,
`discard_all_names_a_moved_submodule_folder_with_no_git`,
`discard_all_before_the_first_commit_keeps_a_submodule_whose_git_is_broken`. *Deinitialize* and *Delete Submodule*
also name the repositories no status lists in a folder the submodule tracks (sound or broken) or at a gitlink it does
not declare (`repositories_in_tracked_folders`), and the bin takes the `.git` of the first, the second whole, before
`deinit` (`submodule_deinit__names_and_bins_a_repository_in_a_folder_the_submodule_tracks`). *Delete Submodule* and that preview list untracked files whatever the submodule's
`status.showUntrackedFiles` hides (`deinit -f` and `clean` delete them all the same). Tests:
`deleting_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches`,
`discarding_untracked_files_deletes_only_the_ones_listed`,
`a_discard_refuses_what_its_confirmation_did_not_show`,
`e2e_discard_submodule_does_only_what_its_dialog_said`.

**A submodule with work inside.** `git status` lists a submodule whose checked-out commit is the
recorded one but which has changed or untracked files inside (its own or a nested submodule's,
at any depth) as ` M <path>`, "modified content" / "untracked content"; CtrlGit's status is read
with `--ignore-submodules=dirty` for speed, so the work read in process for the sidebar is added
to the unstaged list (`repo::list_work_inside_submodules`, `WorkingState::work_inside_submodules`).
`git add` stages nothing for it: Stage leaves it out and says to commit inside the submodule,
Discard on its row opens *Discard Submodule Changes*, a discard of files says it stays
(`work_inside_note`), and `action_check` never takes it for an action git skipped. It follows
`submodule.<name>.ignore`, then `diff.ignoreSubmodules`, and no untracked files with
`status.showUntrackedFiles=no`, as git; a nested submodule counts only when its path is inside
and a gitlink of the index (`parse::declared_submodules`). `ignore = all` also takes a submodule at
another commit out of the unstaged list (`repo::hide_ignored_submodules`: the status flag
`--ignore-submodules=dirty` overrides the configuration), not its staged commit, and Stage leaves it
out with `:(exclude,literal)` pathspecs (`ops::stage_all_keeping`): `git add -A` would stage the
commit nothing showed. `all` is compared exactly, as git does. Tests:
`a_submodule_with_work_inside_is_listed_among_the_unstaged_changes_as_git_status_does`,
`work_inside_a_nested_submodule_lists_the_submodule_holding_it`,
`e2e_a_submodule_with_work_inside_is_in_the_changes_and_says_what_to_do`.

**A repository of its own that is not a submodule** (`?? nested/`): git lists it as one
untracked folder, never looks inside, records only its commit on `git add` (an embedded
repository, with a warning) and refuses one with no commit, failing the whole `git add -A`. The
refresh marks it (`WorkingState::nested_repositories`, a `.git` probe per untracked folder,
only when the status changed); its row and panel say what it is, its state inside is read for
the panel only (`ops::read_nested_repository`, the one selected). Any Stage covering one asks
first (`PromptModal::StageNestedRepositories`): leave them out or embed them as git does, with
`:(exclude,literal)` pathspecs for those left out and always for one with no commit
(`ops::stage_with_nested_repositories`). *Add as Submodule…* is `git submodule add <its remote>
<folder>`, git's own advice. In the parent's changes other git clients list it as a plain
untracked folder (some open it as a repository of their own from a scan of the subfolders); none
offers to add it as a submodule. Tests: `staging_leaves_the_repositories_out_or_embeds_them_without_failing_on_one_with_no_commit`,
`e2e_a_nested_repository_is_listed_as_one_and_opened_staged_or_added_as_a_submodule`. Once
embedded (a gitlink with no `.gitmodules` entry) and at another commit, git lists it (` M emb`):
the in-process status compares every gitlink, declared or not, with its repository's HEAD
(`inproc::gitlinks_moved`; gitoxide alone looks only at declared submodules), Stage
and *Stage all* record its commit as `git add` does, and every discard says it stays, with the
commit to check out in it (`nested::embedded_left`): `git restore` leaves it and exits 0, and `git
submodule update` refuses it. Tests: `an_embedded_repository_at_another_commit_is_listed_as_git_status_lists_it`,
`a_discard_says_an_embedded_repository_at_another_commit_stays_where_it_is`,
`e2e_an_embedded_repository_at_another_commit_is_listed_staged_and_never_said_discarded`
(case 50).

**A repository where a file of the index was** (a clone made where a committed file `f` stood):
git lists ` T f`, a type change, when that repository's HEAD names a commit (`check_removed`,
which looks at no ignore rule: an ignored `f/` counts too), else ` D f`; and it never lists the
folder `f/` as untracked while the index has the name `f` (`index_name_is_other`: the index
only, so after `git rm f` it lists `D  f` and `?? f/`). The in-process status does the same
(`inproc::status_porcelain`, one look per deleted file, once per missing folder). Likewise `git
ls-files --others --ignored --directory` lists nothing for a folder whose name is in the index:
a read of the ignored files in such a folder lists them file by file
(`what_the_stash_would_delete`), or a `.gitignore` naming the folder itself (`gen/`) hides them
from the question while the stash's reset deletes them. Tests:
`working_tree_status_matches_git`, `status_follows_show_untracked_files_in_process_and_with_git`,
`stash_save__an_ignored_folder_its_gitignore_names_where_the_commit_has_a_file_is_asked_about`.

**A repository git cannot open** (a `.git` with no valid `HEAD`, `objects` or `refs`: a
half-copied clone) is no repository for git, and `git clean -fd` deletes it with its history.
Every discard keeps it out of the clean (`git clean -e /<folder>/`, `ops::index::broken_repositories`,
git's `is_nonbare_repository_dir` ported) and names it, as it names a repository it kept (Matteo,
2026-11-26). Tests: `a_broken_repository_in_an_untracked_folder_is_kept_and_named`,
`a_broken_repository_stays_with_its_objects_without_the_bin`.

**A submodule's URL.** git copies `.gitmodules`' URL into `submodule.<name>.url` and the
clone's remote only at `init`, and never again until `git submodule sync` (not `init`, not
`pull --recurse-submodules`). CtrlGit compares them on every read of the submodules
(`git::submodule_url::url_drift`, a port of git's `relative_url`, `get_up_path` and
`repo_default_remote`) and says the difference, with *Sync URL*; it never syncs on its own: a
different URL may be a mirror or fork set on purpose. Tests: `a_relative_url_is_resolved_as_git_submodule_sync_resolves_it`
(what CtrlGit says is what git then writes, for every kind of parent remote),
`a_url_a_pull_changes_in_gitmodules_is_said_until_sync_copies_it`,
`e2e_a_pulled_submodule_url_is_said_and_synced_in_one_click`.

**Exit 0 is not "done".** git exits 0 and changes nothing more often than it seems: `git clean
-fd` skips a nested repository, `git restore` leaves a submodule at its commit, a cache of git
can hide a change. Stage, Unstage and Discard (of files, a list, everything) leave what they
expect in their follow-up (`JobFollowUp::Expect`), and the state read by the refresh after the
queue of jobs is compared with it (`app/action_check.rs`): no git command of its own, one pass
over the lists, only after an action. A file still listed turns the message into a warning that
names it (`Not staged: …`); a submodule still at another commit or a nested repository a
discard left is said for what it is. Never a false alarm: a filter that makes the file equal to the index (it leaves the list,
as with git) and an unstage of nothing pass, and another job or git action in between drops the
check. A refusal CtrlGit can know before git runs is said then instead: a nested repository is
never discarded (`refuse_nested_repositories`; no `-ff`, as other git clients), the
confirmation names it from the list (`destructive_note`), and CtrlGit's own refusal is an
`AppError::Refused`, shown without "Git error:". Tests:
`e2e_actions_git_did_keep_their_message`,
`e2e_staging_a_file_a_filter_makes_equal_to_the_index_is_no_alarm`,
`e2e_a_discard_git_leaves_undone_says_so_instead_of_discarded`,
`e2e_a_nested_repository_is_never_said_discarded`,
`a_discard_of_a_nested_repository_is_refused_and_says_why`.

**Force push.** Never force automatically, and never offer a pull that undoes what the user
just did. A rejected push of the current branch is explained first (`ops::explain_push_refusal`,
on the push's thread, on the branch `git push` really updates — `push_target`: git's
`%(push:remotename)` / `%(push:remoteref)`, then `push.default`; that branch is fetched first): when every commit only the remote
has is the user's (`user.email`) AND was in the branch here (tip or reflog: it was rewritten here
— amend, reword, rebase, reset, undo), **Replace the Remote Branch** (`PromptModal::ReplaceRemote`)
lists them and offers *Force Push (with lease)* first (`ops::push_replacing`, leased on the commit
listed, refused if another branch is checked out), *Pull* last: a pull would bring the old version
back. Being in the reflog alone is not enough: a colleague's commit pulled and then reset away is
in it too, and `--force-if-includes` would let it be deleted. When some were never in the branch
and all are the user's — another computer of theirs, or a branch deleted and created again — the
same dialog offers *Pull* first and replacing goes through *Confirm Force Push*. Someone else's
commits keep **Push Rejected**: *Pull* first, force a second, explicit choice, those commits named
with their authors. A merge of the user's undone by a reset stays *Others*: its commits being on another
remote-tracking branch proves nothing (a `git pull` merge puts commits pushed onto this branch
off its first-parent line too; the other branch may be deleted on the server). Before any push, the refresh
finds the same rewrite in process (`ops::rewritten_here`, only while the branch is behind its
upstream and pushes there, and only when the upstream's tip itself is in the branch's reflog): the toolbar says *Force Push ↑N* and Push opens *Replace the Remote
Branch* directly, the dialog being the confirmation; a stale lease
fetches the remote branch so the next push sees what is new. Rewritten here with a colleague's
commits on top of the old version: *Push Rejected* offers **Integrate and Replace** first
(`ops::integrate_and_replace`: `cherry-pick -x` of the commits never had, oldest first, then
`push_replacing`), never when a commit pulled and dropped would be deleted or one to re-apply is a
merge; a conflict is resolved as any cherry-pick, and the `-x` lines make the next explanation
know them as `reapplied` (so does `git cherry`'s patch id for a commit picked by hand), never
re-applied twice; with more commits than listed it is not offered. A commit of theirs that is
empty, or that the branch already makes, is kept as an empty commit with its `-x` line
(`--allow-empty --keep-redundant-commits`), never skipped: skipped, it was offered again at every
push; a pick of theirs resolved to nothing at a conflict is kept the same way when continued
(`ops::INTEGRATE_MARKER` in the Git directory lists Integrate's picks; any other cherry-pick
continues as git's). A colleague's commit pulled and then rewritten under a new id (a reword below
it) is `reapplied` too, by its patch id, but never an empty commit: `git cherry` gives them all one
patch id (`changing_something`). The explicit refspec of a force push also means that with
`push.default=matching` or a wildcard `remote.<name>.push` only the branch named is forced, never
every matching branch as a plain `git push --force` would. Every choice of these dialogs acts only on the branch it was
asked for: *Force Push…* goes through `ops::push_checked_out` (refused, "Nothing was pushed: '<b>' is no longer
checked out. Check it out and push again.", the one sentence of every such refusal, when
another branch is checked out; the branch named in
the refspec wherever git's own `%(push)` goes there), the dialogs' *Pull* through
`push_refusal::pull_into`, and *Push Anyway* / *Push Submodules First* carry the branch the
question was asked on; *Confirm Force Push* names `ops::push_destination`, never the upstream
alone. Tests: `e2e_a_force_push_or_pull_asked_for_a_branch_never_acts_on_one_checked_out_since`,
`e2e_the_submodule_question_pushes_only_the_branch_it_asked_about`,
`e2e_a_forks_force_push_confirmation_names_the_fork_it_replaces`,
`integrate_and_replace_keeps_a_colleagues_empty_commit`,
`a_colleagues_commit_rewritten_by_a_reword_below_it_is_a_rewrite`. Tests:
`a_push_refused_after_a_rewrite_here_is_explained_and_replaces_the_old_version`,
`the_refresh_knows_a_branch_rewritten_here_as_the_refused_push_explains_it`,
`the_refresh_never_takes_someone_elses_commits_for_a_rewrite`,
`integrate_and_replace_stops_on_a_conflict_and_the_next_push_offers_to_replace`,
`integrate_is_not_offered_when_it_would_delete_a_commit_pulled_and_dropped`,
`a_merge_of_the_users_undone_with_a_reset_still_names_the_commits_it_brought`,
`e2e_a_colleagues_commit_on_the_old_version_is_integrated_before_replacing_it`,
`a_colleagues_commit_pulled_and_then_reset_away_is_never_taken_for_a_rewrite`,
`a_fork_branch_is_explained_and_replaced_where_git_pushes_it`,
`a_push_refspec_is_explained_and_replaced_on_the_branch_it_names_never_the_shared_one` and their neighbours in
`tests/test_push_ops.rs`, `e2e_a_push_refused_after_a_rewrite_offers_to_replace_the_remote_branch`,
`e2e_own_commits_from_another_computer_are_pulled_first_and_replaced_only_when_confirmed`. "Force with lease" never relies on a bare
`--force-with-lease`: the background fetch updates `origin/*`, which makes it always pass.
`ops::push` checks that the remote's known tip was contained by the branch (its tip or reflog,
what `--force-if-includes` checks) and passes an explicit `--force-with-lease=<ref>:<sha>` — for a branch without an upstream too
(against `refs/remotes/<remote>/<branch>`; with no such ref, `<ref>:`, "must not exist").
Tests: `force_with_lease_refuses_after_a_background_fetch`,
`force_with_lease_protects_a_branch_without_an_upstream` and their neighbours in
`tests/test_push_ops.rs`, `e2e_a_rejected_push_offers_pull_before_force`.

**Rewriting messages.** Changing a message never changes a tree: rewrite with `commit-tree`
reusing each commit's tree, not with `rebase` (which re-merges); the last commit with
`commit --amend --only`, which leaves what is staged out. Several commits replayed at once go
in the graph's order (`in_graph_order`), never by date alone. With an operation in progress the last
commit is reworded only at a rebase's `edit` stop of it (`rebase-merge/amend` is `HEAD`, git's "You
can amend the commit now", or a commit with its parents: an amend at the stop leaves that file as it
was, and git amends again; a split's `reset HEAD^` is refused), the dialog saying an abort drops it; anywhere else it is refused before
the dialog (`ops::last_commit_reword`; 0.34 plan, D-B): at a rebase stopped on a conflict git would
reword the commit before the step (one of the branch rebased onto, at the first), during a revert it
would end the revert. The commits an older commit's reword writes again are in UTF-8, as `git rebase`
writes them (`ops::in_utf8`, `ops::fix_invalid_utf8`: an `encoding ISO-8859-1` commit converted
whole and its header dropped, bytes git does not take as UTF-8 read as ISO-8859-1 as `verify_utf8`
does); another encoding, or `i18n.commitEncoding` not UTF-8, is refused before anything is written.
Tests: `reword_keeps_every_tree_across_an_ours_merge`, `reword_of_the_last_commit_changes_only_its_message`,
`commits_with_the_same_date_are_reverted_in_the_graph_order_whatever_the_selection`,
`tests/reword_during_operation.rs`, `tests/reword_encodings.rs` (byte for byte as `git rebase -i`); GIT_SEMANTICS_AUDIT.md, 60.

**Hooks.** Repository hooks run as they would with git. When CtrlGit points `core.hooksPath`
somewhere, the directory is private to the user (`git::exec::no_hooks_dir`), never a shared
`/tmp` path. Test: `the_empty_hooks_directory_is_private`. Rebase, cherry-pick and revert run
hooks too (git runs `prepare-commit-msg` on replayed commits, `commit-msg` on a continued
cherry-pick); skipping them is the user's choice — the opt-in
`ctrlgit.git.skipHooksWhenReplaying`, or **Continue without hooks**
(`ops::continue_operation_without_hooks`) once a hook stopped a replay. The setting is read from git's subcommand, after any `-c`
(`git_subcommand`), and covers the `git commit` of a step continued with a typed message (test
`a_continue_with_a_typed_message_skips_the_hooks_when_the_setting_says_so`). Tests:
`replaying_commits_runs_the_hooks_as_git_does_and_can_skip_them`,
`e2e_a_rebase_stopped_by_a_hook_continues_without_hooks`.

Which hooks each operation runs is one table, `hooks::hooks_run_by` (githooks(5), every row
checked against git 2.56 with a hook that exits 1: `each_hook_of_the_table_stops_its_operation_and_is_named`).
What git does that surprises: a rebase's `--continue` runs `prepare-commit-msg` only (`pre-commit`
and `commit-msg` only for a commit git rewords itself; CtrlGit's rewords skip them, see below); a continued cherry-pick, revert or merge commits with
`git commit` (`pre-commit`, `prepare-commit-msg`, `commit-msg`); a merge refused by
`pre-merge-commit` or `commit-msg` leaves `MERGE_HEAD` and nothing in conflict; `pre-rebase`
refuses before anything is in progress; a single revert stopped by `prepare-commit-msg` leaves its
changes staged and no `REVERT_HEAD`; `post-checkout`'s exit code becomes the checkout's after
HEAD moved (`checkout_step` then says *Switched to 'x', but the post-checkout hook failed*,
`ops::POST_CHECKOUT_FAILED`, a done-in-part result; test
`a_checkout_whose_post_checkout_hook_failed_is_done_and_says_so`); `post-commit`, `post-merge`,
`post-rewrite` stop nothing; `rebase --continue` runs no `pre-commit` nor `commit-msg`, and a
pull none of `pre-commit`. A hook that stopped something is named (`hooks::hook_stop`) only when
it exists here (`RepoState::hooks`, read in the refresh), nothing is in conflict, git or the
hook left a positive trace (`leaves_a_trace`: git names it, `Not committing merge`, `failed to
push some refs` with no refused ref, the hook's own name in its output; a commit's hooks leave
only their output), and the error has no other known cause; never on a bare `fatal:` (a hook
running git prints git's errors), and never after a run with the hooks off (`hooks_off`). Test:
`e2e_an_error_of_gits_own_is_not_put_on_a_hook`. The ways on run only on an explicit click: *Continue without hooks* (every hook off,
`prepare-commit-msg` included), *Commit without hooks* (`--no-verify`; every hook off when
`prepare-commit-msg` refused it), *Push / Force push / Push tag without hooks* (the same `PushRequest`
or tags again, `start_push` with `push_without_hooks_next`, hooks off on its thread, after `git lfs
push <remote> <refs>` to where it goes when the repository uses Git LFS,
`ops::upload_lfs_before_push`: never pointers without their files; a force push keeps its flag
and lease; a push of HEAD runs again only while the branch refused is checked out,
`HooklessPush::on_branch`, never pushing a branch checked out since), *Retry without pre-rebase*
(`git::exec::without_pre_rebase`: `git rebase --no-verify`, which skips that hook alone, for a
rebase, drop or interactive rebase `pre-rebase` refused) and *Retry without any hooks*
(`git::exec::without_hooks`: a pull, whose `--no-verify` still runs `pre-rebase`, and the last
commit's reword), the same action on the same thread, only while the branch and commit it failed
on are checked out (`Retryable::ran_on`, HEAD read on its thread as it starts and at the
failure; HEAD moved while the hook ran leaves nothing to retry;
`still_where_it_failed`: "Nothing was rebased: '<b>' is no longer checked out. Check it out and
rebase again.", or that it moved; the note goes at the first refresh that sees HEAD elsewhere,
`settle_hook_notes`); a drop runs as such a job too, `DialogRun::RetryableJob`, re-checked against
the branch. Every hook off is `git::exec::no_hooks_config`: the empty `core.hooksPath` and
`hook.<event>.enabled=false` for each event, or the hooks set in the settings
(`hook.<name>.command`) still run (checked with git 2.56; an older git ignores the keys). Tests:
`e2e_a_rebase_retry_never_rebases_a_branch_checked_out_since`,
`a_retry_without_pre_rebase_runs_every_other_hook_as_git_rebase_no_verify`,
`every_hook_off_includes_the_hooks_set_in_the_settings`. A job the user cancelled while a hook ran
is never the hook's refusal (`hooks::hook_stop` on `is_cancelled`). What a hook stopped belongs to
its repository (`RepoView`): the panel's `hook_stop` (whose *Dismiss* hides the note only), the
note above the graph, a refused commit's message and note, kept for the return to the tab. The note above the graph is always
the last hooked action's: any end of one takes an earlier note away. A reword of the rebase
editor is `exec git commit --amend --no-verify -F <file>` (`interactive_rebase::REWORD_EXEC`):
`prepare-commit-msg` still runs, git only says *execution failed*, and continue would go on past
the `exec` with the old message — so the panel shows the file's message
(`failed_reword`), a message typed there is written to that file, and continuing puts the
line back on the todo (`reschedule_failed_reword`, as `--reschedule-failed-exec`) — only while
HEAD is still the commit the `pick` made (its message, author and date): a commit or amend the
user made at the stop is never renamed. A drop's marker lives in git's `rebase-merge` folder
(`DROP_MARKER`), so it goes with the rebase however it ends. A drop continued or skipped keeps `GIT_REFLOG_ACTION=ctrlgit-drop`
(`drop_reflog_action`), so its `(finish)` entry is still a drop for Undo. Tests:
`a_reword_refused_by_prepare_commit_msg_keeps_its_message`,
`a_drop_continued_or_skipped_to_its_end_is_undone_as_a_drop`. CtrlGit never deletes, renames
or edits a hook. Tests: `crates/ctrlgit-core/tests/test_hooks.rs`, `app/e2e_tests/hooks.rs`.

**Commit messages.** A message typed in the GUI is never lost to a refused commit: the commit
job carries it (`JobFollowUp::Commit`) and puts it back when git fails (a hook, no identity).
Amend starts from the last commit's message and warns when that commit is pushed. A message
typed in a box is recorded as typed: `--cleanup=whitespace` (never `strip`, which cuts `## Summary`
and `#123`), `-c commit.cleanup=scissors` for a continued rebase, and for a continued cherry-pick
or revert a `git commit --no-edit --cleanup=whitespace` before `--continue` (git's own continue
forces `--cleanup=strip`). From git's prepared message only the trailing `# Conflicts:` block is
removed (`ops::without_conflicts_comment`, with `core.commentChar`). An empty box starts from
`commit.template` as git's editor does (`commit_message::read_template`: relative to the working
tree's top, `~/`, `:(optional)`, comment lines dropped), and the unedited template is refused
as git refuses it (`CommitBlocked::TemplateUntouched`). Tests:
`e2e_a_refused_commit_keeps_its_message`,
`e2e_amend_starts_from_the_last_message_and_warns_when_pushed`,
`e2e_the_commit_box_starts_from_the_commit_template`,
`messages_typed_in_the_app_keep_their_lines_starting_with_hash`,
`lines_starting_with_hash_stay_in_the_messages_written_in_the_app`.
What the user wrote leaves its field (the commit box, a stopped operation's panel) only through
`inspector/message_box.rs`, which puts it among the previous messages first, never with a question (Matteo,
02/01/2027); what they did not write (template, *Amend*'s, the AI's, git's) is not kept until changed. An operation's
message belongs to its step, never to the names of its branches, and stays when git refuses to go on.
`tests/written_texts.rs` fails for another file that writes those fields and for a text field that does not say what
becomes of its text. Tests: `app/e2e_tests/written_messages.rs`.

**Commit and Push.** The push after a commit (*Push* beside the commit button, *Commit Staged
Changes and Push*) runs only once the commit succeeded, through the same "Push" path, so a
refusal is explained; an amend of a pushed commit is pushed this way too, never forced: git
refuses it and *Replace the Remote Branch* asks (the button says *Amend Last Commit and Push…*).
Tests: `e2e_commit_and_push_pushes_once_the_commit_is_made`,
`e2e_an_amended_pushed_commit_asks_to_replace_the_remote_after_the_commit`.

**Signing.** *Sign* in the commit box follows `commit.gpgSign` until ticked by hand, and only
then passes `-S` / `--no-gpg-sign`. Settings write `gpg.format`, `user.signingKey` and
`commit.gpgSign` (`ops::set_signing_settings`), refusing an unknown format and SSH without a
key before writing anything; the *Sign every commit* switch writes `commit.gpgSign` alone when
switched (`ops::set_sign_commits`), in the repository open, globally with none. Tests: `tests/commit_signing.rs`,
`e2e_commit_signing_is_set_up_in_settings_and_followed_by_the_commit_box`.

**Merge commits.** `git revert` and `git cherry-pick` of a merge need `-m <parent>`: the UI asks
which parent's side to keep (`PromptModal::ReplayMerge`, default 1) and calls
`ops::revert_with_mainline` / `ops::cherry_pick_with_mainline`; without a parent a merge is refused
with a sentence. A menu entry ends with "..." only when a window opens before git runs. Tests:
`a_merge_commit_is_reverted_or_cherry_picked_against_the_chosen_parent`,
`e2e_reverting_a_merge_asks_which_parent_to_keep`.

**Conflict markers.** A conflict marker is a line starting at column 0 with exactly
`conflict-marker-size` (default 7) `<` or `>` followed by a space or the end of the line, as
`git diff --check` reads them (`mergetool::has_conflict_markers_of_size`); `=======` alone is a
heading underline. A file that still has one is staged only after **Mark resolved anyway**.
Tests: `a_heading_underline_or_an_indented_marker_is_not_a_conflict`,
`leftover_markers_block_mark_resolved_until_confirmed`,
`e2e_files_with_leftover_markers_are_marked_resolved_only_when_confirmed`.

**Keeping the base.** The base of a conflict is written with `git checkout-index --stage=1
--force`, then `git add` (`ops::resolve_conflict_with_base`), never from the blob's bytes: a
checkout applies the filters, the line endings and the mode. A conflict without a stage 1 is
refused with a sentence. The external merge tool gets its BASE, LOCAL and REMOTE the same way
(`git checkout-index --stage=N --prefix=`, as `git mergetool`), never raw blobs: test
`the_merge_tool_gets_the_versions_through_the_filters_and_sees_markers_in_any_encoding`. Tests: `keeping_the_base_goes_through_the_filters_and_keeps_the_mode`,
`a_conflict_without_a_base_refuses_to_keep_it`, `e2e_a_file_one_side_deleted_keeps_its_base_version`.

**Keeping a side, the base, or starting over.** *Use current/incoming version*, *Keep base
version*, the side that deletes the file and *Restart Conflict Resolution* go through the
working tree's guard (`working_tree_guard::keep_a_conflict_version`, `restart_conflicts`); the
source test sees `checkout-index` (but with `--prefix`), `rm` (but `--cached` or a dry run) and
`submodule update`, and lets none of them outside it. git writes over the file as it is, a
resolution half done by hand too: with the bin on it goes there first when its content (`git
hash-object`, through the filters, then without them: bytes that are a version as it is have
nothing to lose; a link's target apart) is not the version kept, for
*Restart* not any version of the conflict (stages or resolve-undo); never compared by its
markers, which labels, `merge.conflictStyle`, rerere, `-X` and filters make unreliable. No
question (Matteo, 2026-12-05): the status bar says what the bin took
(`ops::conflict_bin_note`, kept past the refresh with `status_after_refresh`). What git deletes
to write the file (a folder there with all it holds, a file where one of its folders goes) is
binned too; a repository there refuses it, bin or not, and with the bin off anything else there
refuses it; a link where one of its folders goes refuses it, bin or not (git writes or deletes
through it). With the bin off the side is written over the file, as git does. A submodule's side
is `keep_a_conflict_commit` (checked, recorded, `git submodule update`): nothing binned, and a
checkout git stops is `PartlyDone`, the commit recorded; the side that deletes a submodule
(`remove_a_conflict_submodule`) reads its folder first and refuses a `.git` folder, files without
a checkout, or a checkout whose `git status --untracked-files=all --ignored` is not empty, then
`git rm` without `-f`, never `rm -f`: `git rm` checks the submodule's work only when the current
side (stage 2) is the submodule, and deletes the folder whole when the current side deleted it.
*Restart* is offered (banner and palette alike, `conflicts_restartable`) only with something
staged or edited. A file one side deleted is restarted
with `checkout-index --stage=N --force` (`git checkout` has no `--stage=`). A file gone from the
disk is marked resolved with `git rm --cached`. Tests: `tests/conflict_sides.rs`,
`e2e_a_side_kept_over_a_changed_file_says_the_file_is_in_the_bin`,
`e2e_restart_conflicts_says_where_the_resolution_goes_and_bins_it`.

**A resolution waiting in the queue.** A Save, a version kept or a *Mark resolved* queued behind a skip or a continue
may find another step's conflict of the same file: the job compares the index entries the conflict was opened with
(`ops::check_same_conflict`) or the operation's step (`ops::operation_step`) and writes nothing when they changed.
Tests: `conflict_save__e2e_a_save_behind_a_skip_leaves_the_next_step_in_conflict`,
`conflict_mark_resolved__e2e_behind_a_skip_nothing_is_marked`; GIT_SEMANTICS_AUDIT.md, 63.

**AI on conflicts.** The content of a conflicted file leaves the machine only after a confirmation
for that file, every time (`PromptModal::ResolveWithAi`), never on a thread of the UI, and with
only the conflicts still open. `ai::prepare_conflicts` decides everything before asking: one
recipient (`AiRecipient`, no falling back to another vendor after a failure; Antigravity, which keeps web
search and subagents, only when chosen and with `AiRecipient::caution` in the dialog) and the exact text, which the dialog can show and which
is what goes. What cannot go is said then, not after the user agreed: more than 100 KB, a file of
credentials, a conflict with a secret (it stays, the others go); lockfiles and generated files are
refused for any model. A model of Ollama's cloud is not local, whatever its address. A CLI gets
the prompt on stdin, never as an argument (but Antigravity on Windows), runs with its tools off in an empty folder of its own
(`ai::cli_command`), and has a timeout. The tags of the prompt are random for each request, so a
file cannot fake its structure. The user's rules go in the system prompt and come from the
settings, never from the repository, which any branch can change. Long files go in several
requests (`AiBatch`); an answer that cannot be read is asked for again in halves, always to the
same recipient and with text the user saw, and what came back stays whatever happens to the rest. An answer is a proposal: it goes in the Output as if typed, an
answer with conflict markers is dropped, one to an output that changed is left out, one to a
request cancelled or replaced is ignored, a low confidence answer nobody reviewed asks before the
save (`PromptModal::SaveLowConfidence`), and only the user saves. The model's confidence is only
its word: `ai::check_resolution` reads every answer locally and `ai::checked_confidence` lowers what
is shown, never raises it. Keep the checks measured against real merges: a check that fires on
correct hand resolutions teaches people to ignore all of them. Tests:
`e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal`,
`e2e_what_cannot_go_to_the_ai_is_said_before_any_confirmation`,
`the_recipient_is_the_one_named_and_never_another_vendor`,
`every_cli_is_started_with_no_tools_and_without_the_prompt_on_its_command_line`,
`a_file_cannot_fake_the_structure_of_the_prompt`,
`a_conflict_with_a_secret_stays_here_and_the_others_go`,
`an_answer_is_read_through_fences_and_keeps_only_what_was_asked`,
`an_answer_to_an_output_that_changed_is_left_out`.

**AI on commit messages and Test Connection.** One route with the conflicts, and no other:
`ai::ai_recipient` names one recipient before anything goes, `ask_recipient` sends to it, and the
status and Settings (`AiConfig::recipient_note`) name it. No API key means the provider's own CLI
(`query_cli`, as for conflicts), never another vendor's, and a failure stays a failure: nothing
falls through. Antigravity is never the default (`detect_best_default_provider`), and `sanitize`
leaves a saved choice alone. When chosen it gets the prompt as an argument, in an empty folder. Unlike conflicts, this click has no confirmation and the diff is not checked
for secrets. Tests: `every_provider_has_one_recipient_with_and_without_a_key`,
`antigravity_is_never_the_default_and_a_saved_choice_stays_as_it_is`,
`a_diff_reaches_one_recipient_on_its_standard_input_and_nobody_after_a_failure`
(`tests/ai_recipient.rs`), `e2e_a_commit_message_names_who_gets_the_diff`,
`e2e_antigravity_is_named_with_its_tools_on_before_anything_goes`.

**Stacked branches.** Every rebase moves the local branches stacked on the commits it replays
(`--update-refs`) through `ops::StackedBranches`: `rebase.updateRefs` wins when set (`false`
keeps them), not set CtrlGit passes `--update-refs`, and a git older than 2.38 rebases as
before. The interactive todo, which replaces git's, writes the `update-ref` lines itself, after
a commit and what is melded into it (`build_todo`); never for commits picked onto HEAD, the
branch checked out or one checked out in another worktree. Tests: `tests/stacked_branches.rs`,
`stacked_branches_get_an_update_ref_after_their_commit_and_its_fixups`,
`e2e_a_rebase_moves_the_stacked_branches_unless_settings_say_no`.

**Branch clean-up.** Deleting branches together lists them first, with why, and goes through
`git branch -d` (`ops::delete_branches`), which keeps a branch with commits found nowhere else;
`-D` only for the branches ticked after an explicit *Also delete the … not merged*. Never the
branch checked out nor one checked out in another worktree; the main line (`main`, `master`,
`develop`, `trunk`, a remote HEAD's branch) is listed unticked. Tests:
`the_clean_up_lists_merged_and_gone_branches_and_keeps_the_rest` (`tests/branch_ops.rs`),
`e2e_merged_and_gone_branches_are_cleaned_up_after_a_confirmation`.

**Force deleting one branch.** `git branch -D` says nothing of what goes, so the question does
(`ops::commits_of_a_branch`, read on a thread): only the name when another branch, remote branch or
tag has the commits, else how many nothing else names (`HEAD` counts as a name, the reflog does not)
and the `git branch <name> <id>` that brings it back. Never *permanently*: git keeps the commits until it
cleans up. Tests: `branch_delete__the_commits_nothing_else_names_are_counted`,
`branch_delete__e2e_the_forced_question_says_which_commits_nothing_else_names`.

**Commits left with no name are said.** A checkout, a bisect's step or end, a submodule's update, a rebase of another
branch or a pull may leave commits no reference has. git warns only of a plain `checkout` (`CommitsLeft::warned_by_git`, no process
more); elsewhere the reflog of `HEAD` tells the commits **made here** that a checkout left (`ops::left_behind`), and git runs only when
there is one. Said in the status bar with the Reflog as the way back, never asked; nothing of somebody else's commits nor of one
amended. What deletes for good asks: *Remove Worktree*, *Prune Worktrees* and a submodule's clone read what goes on a thread
(`ops::worktree_loss`, `forgotten_worktrees`, `submodule_clone_loss`), a failed read being an item of the list, and the job reads again and
refuses what the question did not show. Such an inventory starts from **all** that only it keeps (every commit of the reflog, `ops::head_moves`)
and takes away what is known to be safe, replaced or thrown away by its author: a form nobody thought of is then named, not silent. A
command given "to keep them" keeps every one (`CommitsLeft::to_keep`), run by its test. What git itself chooses to forget (`worktree prune`) is asked
of git first (`--dry-run`). A new command that takes a name from commits goes in the list of `tests/other_ways_to_lose.rs`.
GIT_SEMANTICS_AUDIT.md, 79. Tests: `tests/left_behind.rs`, `tests/worktree_loss.rs`, `app/e2e_tests/names_left.rs`, and
`tests/worktree_loss_generated.rs`, which compares the inventory with `git fsck` on random histories (`CTRLGIT_SEED=7 CTRLGIT_ROUNDS=500`).

**A stash's commit is not a commit of the history.** It is a merge with the index: its row in the
graph offers no fast-forward, merge, rebase, reset, cherry-pick or revert, and a selection with one greys
the last two; `git stash apply` is the way. Test:
`graph_commit_menu__a_stash_row_offers_nothing_that_takes_its_commit_for_one_of_the_history`;
GIT_SEMANTICS_AUDIT.md, 65.

**Remotes.** Never hard-code `origin`: use `ops::push_remote` (what `git push` picks for the
branch) or `ops::tag_remote`, and say so when several remotes leave it ambiguous. Test:
`tags_go_to_the_remote_the_branch_pushes_to`.

**Interactive rebase.** The plan is a `git rebase -i` todo list (pick, reword, edit, squash,
fixup, drop, exec): a fixup or squash melds into the line right before it, as in git.
Autosquash finds a `fixup!`/`squash!` target as git does: equal subject, then id, then start of a
subject (`autosquash_finds_the_target_as_git_does`). `edit`
makes git exit 0 with the rebase still in progress — check `detect_operation` after a
successful run (`RebaseOutcome::StoppedToEdit`) and keep the work files the remaining `exec`
lines read. Test: `interactive_rebase_fixes_up_stops_to_edit_and_runs_commands`. At an `edit` stop with nothing staged, git's
continue reads no message: a message changed in the panel is amended first (`amend_message_at_an_edit_stop`, `commit
--amend --only -n`, only while HEAD is `rebase-merge/amend` and nothing is changed; tests in
`tests/rebase_edit_stop_message.rs`). The editor stays
open while the branch can move: a plan whose commits are no longer exactly `base..HEAD` is refused
(`plan_out_of_date`), since git drops what the todo leaves out. Tests:
`a_rebase_plan_made_before_the_branch_changed_is_refused`,
`e2e_a_plan_made_before_the_branch_changed_is_not_applied`. *Interactive Rebase 'a' onto 'b'*
is `git rebase -i <b's commit>` with `a` checked out (`RebaseTarget::Onto`, `b` the branch even
when a tag has its name): the plan is what git's todo lists (`onto_commits`): `--cherry-mark
--right-only --no-merges b...a`, a commit `b` already has skipped as git skips it but an empty
one kept (all empty commits share a patch id; git keeps them), a merge that brings only what `b`
has (`b` merged into `a`) left out as git leaves it, one bringing commits `b` lacks
refused (flattened, a hand-resolved merge is lost); the force-push warning looks at the oldest
commit taken off `a`, listed or not; `a` checked out in another
worktree refused as git refuses it (and not offered by the menus, which say why), `a` not
checked out checked out at Start, as `git rebase -i b a`, only after the plan is checked; a `b`
moved or gone since the plan, `a` changed, or an operation started refuses it with nothing
checked out or changed
(`onto_plan_out_of_date`). Tests: `tests/interactive_rebase_onto.rs`,
`e2e_a_branch_dropped_on_another_is_rebased_interactively_onto_it`. The plain *Rebase 'a' onto
'b'* (`ops::rebase`) names `b` the same way, `refs/heads/b` else `refs/remotes/b`
when a tag or `refs/b` has its name, `b` otherwise so hooks and reflog read what git gives them
(`ops::branch_revision`; a commit, a tag with no branch of its name or `refs/tags/b` passes as it
is), since `git rebase b` takes a tag `b` first with only a warning, and so does its conflict
preview (`ops::preview_rebase`). *Merge* (`ops::merge`, `ops::preview_merge`) and
*Fast-forward* (`ops::fast_forward`, `ops::fast_forward_branch`) name the branch the same way:
`git merge b` and `git merge --ff-only b` take the tag too; the merge commit then reads *Merge
branch 'refs/heads/b'*, as git writes it for that name. Every other action that takes a revision
a user picked as a branch names it at execution with `ops::named_revision` (`refs/heads/<n>` when
a tag, the stash or another `refs/<n>` has its name; a full name, an id or a revision with
`^ ~ : @{` as it is: `refs/heads/b@{u}` fails, `refs/heads/stash@{0}` is a branch's tip): *Create Branch Here*, *Create Tag*, *Export Archive*,
*Take File from…*, *Range-Diff*, *Add Worktree*, a checkout that is not of a branch; *Pull From…*
fetches `refs/heads/<b>` (git's merge message still reads *Merge branch 'b'*). A tag beside a
branch or the stash of its name is named `refs/tags/<t>` by the UI (`branch_menu::tag_revision`),
since `git checkout t` takes the branch. Tests: `*__a_branch_beside_a_tag_*` in
`tests/branch_ops.rs`, `branch_create__a_revision_with_a_reflog_or_upstream_suffix_is_passed_as_it_is`,
`sync_pull_from__takes_the_branch_not_a_tag_of_its_name`,
`tag_checkout__a_tag_beside_a_branch_of_its_name_detaches_at_the_tag`. Checking out remote branch `origin/b`
(`ops::checkout`) counts and fast-forwards `refs/heads/b` against the remote branch named the
same way, not against a tag `b`. The drop menu leaves out every action on a
branch checked out in another worktree (rebase it, merge into it: git refuses the checkout;
fast-forward it: git refuses the fetch into it) and says it once per branch, naming what it left
out (`branch_menu::leave_out_branches_checked_out_elsewhere`). Tests:
`the_base_named_as_a_branch_is_the_branch_not_a_tag_of_its_name`,
`the_branch_rewritten_is_the_branch_not_a_tag_of_its_name`,
`the_conflict_preview_reads_the_branch_and_an_unambiguous_name_is_kept`,
`merge_and_fast_forward_take_the_branch_not_a_tag_of_its_name`,
`a_merge_preview_reads_the_branch_not_a_tag_of_its_name`,
`a_branch_checked_out_in_another_worktree_is_not_offered_to_rebase_and_the_menu_says_why`,
`a_branch_checked_out_in_another_worktree_is_not_offered_to_merge_into_or_fast_forward`.

**Deleting on the remote.** Every push that deletes names the ref in full: *Delete branch
'origin/b' on its remote* (`ops::delete_remote_branch`) pushes `--delete refs/heads/b`, the
remote tag `refs/tags/t` (`ops::delete_remote_tag`), the branch of a worktree removed with it
`:refs/heads/b` with a lease (`ops::remove_worktree_and_branch`). `git push origin --delete b`
with the branch gone from the remote takes its tag `b` and deletes it. Test:
`deleting_a_remote_branch_or_tag_never_deletes_the_other_of_its_name`.

**A remote branch beside a local branch of its name.** git takes a local branch `origin/b` for
`origin/b` before the remote branch (only a warning for `merge`, `rebase`, `rev-parse`, `diff`;
`checkout -b b --track origin/b` and `branch --set-upstream-to=origin/b` fail: "ambiguous object
name"). Every action that means the remote branch names it `refs/remotes/origin/b` then, and
`origin/b` otherwise: in the UI from the loaded state (`branch_menu::branch_revision`, used by
the remote branch's menu, its double click, the drop menu, whose target carries `remote` like its
source, the palette's branch lists, Compare's picker, *Add Worktree*), in the core where the
action can only mean a remote branch (`ops::remote_branch_revision`: `ops::reset_branch_to_remote`,
`ops::set_upstream`, the remote side of `ops::checkout`). `ops::checkout` takes
`refs/remotes/origin/b` as the remote branch and checks out `b` from it; `origin/b` alone is the
local branch, as for git. Compare names a local branch `refs/heads/b` beside a tag `b` (a read;
never a checkout, where `refs/heads/b` detaches HEAD). Tests:
`checking_out_a_remote_branch_named_in_full_takes_it_not_a_local_branch_of_its_name`,
`resetting_a_branch_to_its_remote_branch_takes_it_not_a_local_branch_of_its_name`,
`a_remote_branch_beside_a_local_branch_of_its_name_is_named_in_full`,
`e2e_a_remote_branch_beside_a_local_branch_of_its_name_is_the_one_acted_on`.

**A branch held by a rebase or a bisect in another worktree.** `git worktree list` and
`%(worktreepath)` say that worktree is detached, but git refuses to check the branch out
elsewhere, move it (`branch -f`, a fetch into it), rename it or delete it. The refresh reads which
branches each worktree holds, a set (`Worktree::held_branches`: `head-name` of `rebase-merge/` or
`rebase-apply/`, not for `git am`; `BISECT_START` while `BISECT_LOG` is there; a detached start
holds nothing; the branches of `rebase-merge/update-refs`; a worktree whose folder is gone too),
a probe per worktree; the core reads it from the Git directories at the action
(`gitdir::held_branches`, never `git worktree list`). Everything that treats a branch checked out
elsewhere does the same with it, saying *being rebased* / *being bisected*: the drop menu, *Add
Worktree*, the interactive rebase's plan, *Clean Up Branches…*, the stacked branches a drop or its
Undo moves (`update-ref`, which git does not refuse). The worktree's row names the branch held
instead of *detached*. A branch a rebase there moves at its end (`--update-refs`, *being moved by a
rebase*, `HeldBy::UpdateRefs`) git refuses only to move or delete (`branch -f`, `-D`, a fetch into
it), not to check out, rename or rebase (Git 2.56): only the fast-forward is left out of the drop
menu, the clean-up keeps it, a drop or its Undo leave it, the interactive todo writes no
`update-ref` for it (`HeldBy::refuses_checkout`). Tests: `a_branch_being_rebased_or_bisected_in_another_worktree_is_held_there`,
`worktree_branch_held__a_rebase_with_update_refs_and_a_prunable_worktree_hold_their_branches`,
`rebase_drop_commits__a_stacked_branch_a_rebase_moves_in_another_worktree_stays`,
`a_drop_leaves_a_stacked_branch_being_bisected_in_another_worktree_where_it_is`,
`a_branch_being_rebased_or_bisected_in_another_worktree_is_left_out_as_checked_out_there`.

**Untracked files a rebase tracks only on its way.** The rebase stays `git rebase` (its commits,
hooks, stops and signing are git's). Before it starts, `ops::with_files_set_aside` moves into
`.git/ctrlgit-set-aside/<n>/` the untracked files, ignored or not, at the paths whose *last*
change among the replayed commits is a deletion, after a commit added or changed it or with the
base tracking it, the commits git fast-forwards over (`skip_unnecessary_picks`) left out and
the base moved past them (`tracked_on_the_way`, `--root`, `--no-show-signature`: one `git log
--name-status`: `onto...branch` with `--cherry-pick --right-only`, the commits git replays, or
the plan's commits without its drops): the result does not track them, git
only stops on them or overwrites and deletes them on the way. Never a path the result tracks
(git's refusal, or its overwrite of an ignored file, stands as at a checkout), a folder, a file
in a nested repository or below a symbolic link, a name whose case differs on disk, nor anything
while another operation is in progress. `restore_set_aside` puts them back once no rebase is in
progress (the job that ended it, continue/skip/abort, or `settle_put_back` once nothing of
CtrlGit's runs there), never over a file (a hard link, which fails on an existing name); one
it cannot put back stays and is named (`PartlyDone`), a failed restore too. One lock per Git
directory. Other git clients get through such a rebase and leave them; not for a pull with rebase.
Tests: `tests/rebase_untracked_in_the_way.rs`; GIT_SEMANTICS_AUDIT.md, 53.

**Where a shallow clone stops.** To git the commits listed in `shallow` have no parents: an amend or a `--root` rebase of one
cuts the history there, a revert deletes every file that came before, with exit code 0. What rewrites, reverts or applies
a commit calls `ops::refuse_where_history_stops` first (not a pull with rebase yet: roadmap); "no parent" read from git is never "the first commit" by itself.
GIT_SEMANTICS_AUDIT.md, 76. Tests: `tests/shallow_cut.rs`.

**Dropping commits** (`interactive_rebase::drop_commits`, the graph's *Drop Commit…*, `Delete`,
the palette). One `git rebase -i --autostash` with `drop` on the chosen lines, `pick` on the rest
from the oldest chosen to HEAD; nothing to replay (the tip, or every commit up to it) is `git
reset --keep` to the base, which refuses rather than lose local changes. A merge among the
commits or after the oldest is refused with the reason, never flattened (a flat rebase drops the
merge and replays its side; `--rebase-merges` merges again and changes a `-s ours` or hand-fixed
merge): Revert is the way. The question is read on a thread (`drop_plan`: a handful of git
commands whatever the selection) and names what gets new ids and a force push to come. Its reflog
entries are `ctrlgit-drop` (`DROP_REFLOG_ACTION`), so Undo puts the branch back (`reset --keep`
only), with the stacked branches the drop moved (`ops::undo::branches_moved_along`: last reflog
entry exactly `ctrlgit-drop` or git's `rewritten during rebase` — a branch checked out then has
`…: updating HEAD` —, written within a minute of the branch's own entry, still there, moved from a
commit the old tip has; `update-ref` with the old value, one it cannot move said, never failing
the Undo), and Redo drops again, moving them again; files in
conflict refuse the drop before the question; a drop continued after a conflict is a plain rebase to Undo. The
confirmed drop runs only on the branch and tip the question named (`drop_planned`); stacked
branches move on both paths (the reset path with `update-ref` to the base); arguments per
commit go in pieces (`COMMITS_PER_COMMAND`, Windows' command line). A rebase that exits 0 with
its autostash conflicting is `AppError::PartlyDone`, never "completed". Tests:
`tests/drop_commits.rs`, `e2e_commits_dropped_from_the_commit_menu_ask_first_and_undo_puts_them_back`
and the other `e2e_*drop*` tests of `app/e2e_tests/rewrite.rs`; the case in
`docs/reviews/GIT_SEMANTICS_AUDIT.md`, 49.

**Push destinations.** Leave `push.default` to git. When git refuses a plain push because the
upstream's name differs (`ops::is_upstream_name_mismatch`), ask where to push (**Where to
Push?**) with git's two suggestions instead of showing the error; *Push To…* / *Pull From…*
(`ops::push_to`, `ops::pull_from`) name the remote branch explicitly
(`refs/heads/<b>:refs/heads/<target>`). Tests:
`a_branch_whose_upstream_has_another_name_is_pushed_where_the_user_says`,
`e2e_a_push_git_refuses_for_the_upstream_name_asks_where_to_push`.

**Submodule commits on push.** A push never sends, without asking, commits that record a
submodule commit none of the submodule's remote-tracking branches has (whoever clones or pulls
could not check it out; other git clients warn, git's `--recurse-submodules=check` refuses).
Every push of the parent goes through `CtrlGitApp::start_push` (`app/submodule_push.rs`), whose job
runs `ops::unpushed_submodules` first, as git's check decides (gitlinks changed in
`<tip> --not --remotes=<remote>` whatever `ignore` says, a merge's only where they differ from every
parent; a commit the submodule lacks, only its reflog reaches, or a submodule without remote
branches passes), but commit by commit where git passes a whole submodule, and asks
**Submodule Commits Not Pushed**: *Push Submodules First* (`ops::push_submodules`: the checked-out
branch holding the commits, else the only one; none, nothing is pushed; an upstream on another
remote is kept; a refusal there is the submodule's, `is_submodule_push_failure`, never the parent's
*Push Rejected*), *Push Anyway*, *Cancel*; an answer for a repository no longer shown pushes nothing.
`push.recurseSubmodules` or `submodule.recurse` set, to any value, leaves it to git. Every
gitlink those commits change is looked at, as git does, whatever the pushed tip still has (added and removed again
within them, moved, or with no `.gitmodules`: `inproc_push::gitlinks_changed`, `pushed_gitlinks_cli`), named by the
`.gitmodules` of the commit that changes it and checked in the folder the working tree's `.gitmodules` gives that name,
else its path, else the folder of its name (`folder_of`); past `MAX_WALKED` commits only the paths some `.gitmodules`
of them declares, and in a partial clone with no trace of submodules nothing: git would download the trees a commit at
a time. GIT_SEMANTICS_AUDIT.md, 62. Tests:
`submodule_push_first__a_branch_not_checked_out_that_records_a_submodule_is_checked`,
`submodule_push_first__a_submodule_moved_since_the_pushed_commit_is_checked_in_its_folder`,
`submodule_push_first__a_submodule_added_and_removed_in_the_pushed_commits_is_checked`,
`submodule_push_first__a_repository_added_without_a_gitmodules_is_checked`. Tests in
`tests/submodule_push.rs`, `e2e_a_push_whose_submodule_commit_is_on_no_remote_asks_first` and its
neighbours.

**Patches.** Paths in `---`/`+++` lines are written as git writes them (`ops::patch_path`: C
quotes for tabs, newlines, control characters, `"` and `\`), and so is a path starting with `"`
fed to `--stdin-paths`. Test:
`lines_of_a_file_with_a_tab_in_its_name_are_staged`. `git apply` deletes every file of the patch before it writes the first one: each one that writes the working tree has them
held first (`ops::held_files`, hard links), back when git fails halfway, the new ones taken away; GIT_SEMANTICS_AUDIT.md, 70,
`tests/held_files.rs`. `git restore` and `git checkout -- <file>` run `post-checkout` too and exit
with its code, the files written: whether a restore is done is read from the files (`Guard::put_files_back`; 71, `tests/halfway.rs`). `git apply --3way` stages what it applies
(the merge works in the index): with *Stage changes* off the message says so; it prints "with
conflicts" while checking and may still apply nothing (a file "does not match index"), so it is
"applied with conflicts" only when the index has unmerged entries on the patch's paths
(`applied_with_conflicts`). The resolve-undo records (`update-index --clear-resolve-undo`, as `git stash apply`
clears them) are cleared only after a `--3way` of CtrlGit's that applied, cleanly or with conflicts, with nothing
unmerged and no operation read before it: one that refuses keeps the record of a resolution not committed yet, for
*Restart* (0.30.1 review, minor 5; `*__a_refused_three_way_apply_keeps_the_resolve_undo_records`). *Export Working
Changes* leaves nested repositories out (`:(exclude,literal)`), as `git stash -u` does. Tests in
`tests/patch_files.rs`.

**User configuration wins.** Don't pass flags that override what the user configured in git
(`pull.rebase`, `pull.ff`, `push.default`, `submodule.recurse`, `status.showUntrackedFiles=no`,
followed by both status reads: `repo::working_status_with_git` and `inproc::status_porcelain`) unless the user chose so in
CtrlGit and the label says it. Every pull goes through `ops::pull_args` / `PullMode` (default:
what git is configured to do); its label comes from `PullMode::label`. Submodules are left to
git's `submodule.recurse` unless *Update submodules after checkout* is on, and even then never
`--init`. The speed-ups of large repositories (`ops::RepoHealth::suggestions`) never propose a
key the user set, to any value (`core.commitGraph=false`), and never the file system monitor
nor the untracked cache (below). Tests:
`pull_follows_the_git_configuration_unless_a_mode_is_chosen` (`tests/pull_config.rs`), `clone_and_selected_submodule_updates_use_local_repositories`,
`what_the_user_configured_is_never_proposed` (`tests/speedups.rs`).

**Autostash.** git's own (`merge.autoStash`, `rebase.autoStash`, `--autostash` in `branch.<name>.mergeOptions`) is
read as git reads it where git runs (`AutostashConfig::read`, `inproc::unpooled_config`): `includeIf "onbranch:…"`
with the branch checked out there (a rebase of another branch, `git rebase <onto> <branch>`, reads the one checked out
before it, as git 2.56 does), `includeIf "gitdir:…"` with the worktree's own Git directory in a linked worktree
(`<main>/.git/worktrees/<name>`), never the common one gix passes (0.31 review, minor 8; tests in
`tests/git_autostash.rs`). CtrlGit's own, for a checkout git refuses (`checkout_with_autostash`), never stashes what
it cannot bring back: refused before the stash, git's refusal standing, for a broken or bare repository in an
untracked folder, a file marked *Assume Unchanged* with local changes, and a file marked *Skip Worktree* with local changes the target changes, whether git's refusal names it or not
(git names one kind of refusal: a checkout the untracked files first, `reset --keep` the first "Entry '<file>' not
uptodate"; the stash leaves its change, git would refuse again; seed `0xaf7fdfebb54bcfb3`, test
`branch_checkout_with_changes__a_skip_worktree_change_the_branch_changes_is_refused_before_the_stash`). A checkout that
fails after the stash and cannot put the changes back is `AppError::PartlyDone`, the stash named.

**git's autostash after a failure.** A merge or a rebase stopped before it began leaves the changes in `MERGE_AUTOSTASH`
or `rebase-merge/autostash`, which no list shows. Every merge, pull and rebase CtrlGit runs goes through
`ops::hidden_autostash` (`with_the_changes_back`, `after_a_rebase`; `keeping_the_autostash` for *Abort*): `--quit`, then
the stash back in the files when those tracked are as `HEAD` has them, else left in the list, and the message says which
(`note_of`). `tests/history_moves.rs` fails for one that does not; GIT_SEMANTICS_AUDIT.md, 68. Tests:
`tests/hidden_autostash.rs`.

**A rebase git was stopped in.** git writes a step in `rebase-merge/done` before it does it: killed in the middle (*Cancel*,
CtrlGit closed), its `--continue` leaves the commit out, or a merge with all its side, and says it succeeded.
`ops::cut_at` tells it from a stop of git's own by its files; `continue_operation` puts a `pick` back on the todo list,
and refuses inside a `squash`, `fixup`, `merge` or `reset`, before the base is reached and with a step in neither list (*Skip*
too). A step already made (`is_made`), one the user dropped at a stop (`REBASE_HEAD`) and a branch made at a stop are no cut. GIT_SEMANTICS_AUDIT.md,
69. Tests: `tests/rebase_cut.rs`.

**An operation git had done.** Killed as it puts the autostash back, git leaves `MERGE_HEAD` beside the merge commit, or
`rebase-merge/` with the branch moved: `git commit` makes a second merge commit, `rebase --continue` fails for good.
`ops/ended.rs` tells it (`is_done`) and does the rest; *Continue*, *Skip* and an action of CtrlGit's stopped there go through it.
GIT_SEMANTICS_AUDIT.md, 72. Tests: `tests/ended.rs`.

**The file system monitor.** `core.fsmonitor` is a cache: with it on, git only looks at the files
its monitor reports changed, and a change the monitor missed (seen with Git for Windows' daemon,
in a submodule) is invisible to `git add` (exits 0, stages nothing), `git restore`, `git stash`,
`git diff` (so a discard puts nothing in the bin), the clean check of `git worktree remove` and
`git submodule deinit`, and to the checkout of `git checkout <branch>`, `git bisect` and `git
submodule update`, which overwrite it. **CtrlGit never trusts it**: every git `git_command`
starts gets `-c core.fsmonitor=false` first (`git::exec::ignore_fsmonitor`), `status` and
`commit` included, and so does the clone; the `-c` reaches the git processes a command starts.
The one exception is `git config`, which never asks the monitor and would read the `-c` back as
the user's value. Never a list of the commands that look at the files: a list misses each new
one (the review of 2026-11-20 found five, D1–D5, that lost data). The user's setting is not
touched and git in a terminal keeps using the monitor; the refresh never times `git status`
for the monitor (`status_choice` is for the sparse index only). A git started outside
`git_command` that touches a working tree gets `ignore_fsmonitor` too, and a program that runs
git (`gh pr checkout`) gets it in `GIT_CONFIG_*` (`ignore_fsmonitor_in_environment`); one that only talks to a
credential helper or prints a version needs nothing. Tests: `tests/fsmonitor_missed_change.rs`
(the lying hook: stage, discard with and without the bin, stash, checkout, worktree remove,
submodule update and deinit, bisect, the refresh's status),
`every_git_ctrlgit_starts_ignores_the_fsmonitor`,
`e2e_a_commit_in_an_opened_submodule_is_made_there`.
CtrlGit never **proposes** the monitor either (not in `RepoHealth::suggestions`, not in the
palette) and never changes a `core.fsmonitor` by itself: *Settings → Large Repositories* shows it
with where it is set (`ops::config_origins`, `git config --show-origin --show-scope`, read when
the page opens), turns it off without a question and on only after a warning, and only when the
git that runs says it has the daemon (`ops::builtin_fsmonitor`, `git version --build-options`):
ask that git, never guess from the platform or the version. The system
configuration is the git installation's (Git for Windows' installer turns the monitor on there):
never written; `false` goes in the repository or the global configuration, and the message says
so. Tests: `neither_the_file_system_monitor_nor_the_untracked_cache_is_proposed`,
`where_the_file_system_monitor_is_set_is_read_for_each_scope`,
`e2e_turning_the_file_system_monitor_on_asks_first`.

**git's untracked cache.** `core.untrackedCache` is a cache too, used by `git status` only (`add
-A`, `clean`, `stash -u` look at the files): a folder whose mtime was put back (robocopy
`/DCOPY:T`, an archive, `cp -a`) keeps an old list of untracked files, and `git status` lists a
file that is gone. CtrlGit never shows git's status unchecked: with a sparse index, where the
refresh times `git status` (`git::status_choice`), every read that times git is a sandwich, in
process → git → in process, git is never used before one found it right, and one that finds it
wrong stops it in that repository until two in a row agree. A disagreement is said (a note with
**Refresh Git's View**, `ops::refresh_git_view`: `status` with `core.untrackedCache=false` *and*
the optional locks, which CtrlGit's reads never take). Never read `git status` for the refresh
without the sandwich, never repair git's view on the user's behalf without saying so, and never
change `core.untrackedCache` to repair it. Never **propose** it either (decision of 2026-11-21,
GIT_SEMANTICS_AUDIT 47: no gain measured on Windows, where `core.fscache` makes `git status`
fast): the *Untracked Cache* card of Settings turns it on or off by hand and says why. A
confirmation that lists what an action deletes (Discard all, *Delete Submodule*, *Discard
Submodule Changes*) is built from the files as the list of changes reads them
(`repo::working_status`), never from a `git status` of its own nor from what
`submodule.<name>.ignore` let the refresh read. Tests:
`a_stale_untracked_cache_never_shows_even_with_git_timed_as_the_faster_reader`,
`tests/refresh_git_view.rs`, `e2e_a_file_the_untracked_cache_missed_stays_listed`,
`e2e_repository_health_refreshes_gits_view`.

**Errors.** Never `let _ =` the result of a step the user believes happened (a fast-forward, a
submodule update): report it — `ops::checkout` returns the status line, saying when the local
branch was not moved and why. Don't recognise git errors by their English text without forcing
the messages to English, since git is localised: every git CtrlGit starts goes through
`git::exec::english_messages` (`LC_MESSAGES=C`, `LANGUAGE` removed, a `LC_ALL` moved to `LANG`),
so a new `Command::new(git)` must call it too. A `git diff` that fails is an error shown in the
diff panel, never an empty diff. Tests: `checkout_of_a_remote_branch_*`,
`git_speaks_english_to_ctrlgit_in_an_italian_session` (`tests/git_messages_locale.rs`),
`a_diff_git_cannot_give_is_an_error_not_an_empty_diff`.

**A file git cannot replace.** On Windows a file another program holds open cannot be replaced,
and git without a terminal to ask "try again?" goes on: `git checkout`, `git switch` and every
`git bisect` step exit **0** with HEAD moved and the file as it was, naming it on stderr
(`unable to unlink old '…'`, `unable to unlink '…'`, `unable to create file …`, `unable to write
file …`, `failed to remove …`). The changes list then shows a "modification" that undoes the
branch. Every git command that checks out a commit goes through `ops::checkout_step`, which reads
stderr on success and makes it an `AppError::PartlyDone` naming the files and saying to close
them and Discard; what comes after such a checkout (a `reset --keep`, a fast-forward, a retry
without `--track`) does not run. A new checkout added anywhere goes through it too. A `git stash
push` that failed but left a new `stash@{0}` says the stash was saved (`stash_saved_but_not_cleaned`),
so retrying does not stash twice. The UI shows a `PartlyDone` message as it is, as a failure
(`app::failed`, `ops::is_partly_done`), never as "Checked out". `git submodule update` exits 0 the
same way, with the files relative to the submodule and no word of whose they are: every one
goes through `ops::submodule_update_step`, which names the submodule when it updated one only
(`Submodule path '…': checked out` on stdout). A checkout with `submodule.recurse` names
`Submodule '…' could not be updated.`: that submodule stands for the files before it. After a
checkout done in part the submodule update still runs (HEAD moved), and its message adds to the
checkout's; that submodule is said as one, put back by *Discard Submodule Changes*, not by
Discard (`submodules_git_could_not_update`). Never force such a file: say it. Tests: `tests/file_in_use.rs` (a read-only folder on
Linux and macOS, a file opened with read sharing only on Windows),
`e2e_a_checkout_with_a_file_in_use_says_so_and_does_not_report_success`,
`e2e_the_submodules_follow_a_checkout_with_a_file_in_use_and_its_message_stays`.

Before that, Git for Windows asks: every git that may ask (`askpass::let_git_ask`) gets CtrlGit as
`GIT_ASK_YESNO` and a name for the command (`CTRLGIT_ASKPASS_COMMAND`); "Unlink of file '…'
failed. Should I try again?", "Deletion of directory '…' failed. …" and "Rename from '…' to
'<…/.git/index>' failed. …" (an antivirus holding the index) become `PromptKind::Retry` and the
*File in Use* dialog: Retry (exit code 0), Skip, Skip All for the rest of that command (git asks
once per file). The client prints nothing for these: what it prints goes to git's stdout, which
CtrlGit may be parsing. `forbid_prompts` removes the variable, so a background git still answers
no by itself and the rule above is the safety net. A question whose command ends (*Cancel* stops
git with the client) is withdrawn as its client hangs up (`AskpassRequest::withdrawn`): the dialog
closes and says so, one waiting behind it is never shown (GIT_SEMANTICS_AUDIT.md, 52; W5). Tests:
`a_question_is_withdrawn_when_its_git_is_cancelled`,
`e2e_a_question_of_git_closes_when_its_command_ends`, `a_retry_on_a_file_in_use_is_asked_in_ctrlgit_and_answered_by_the_exit_code`,
`a_checkout_with_a_file_in_use_is_finished_once_the_file_is_closed_and_retried` (Windows, the real
executable; `apps/ctrlgit/tests/askpass.rs`), `e2e_a_file_in_use_asks_to_retry_and_skip_all_answers_the_rest_of_its_command`.

**Cancel.** *Cancel* kills the git running in the repository (`git::exec::cancellable`): on
Windows git cannot clean up, and a checkout stopped halfway leaves HEAD where it was (git moves
it last), the files it had written, and its `index.lock`. A git CtrlGit stopped that writes the
index or HEAD (`left_locks::writes_index`: checkout, reset, stash, pull, merge, submodule…) has
its `index.lock` and `HEAD.lock` removed at once, and, for a command that updates submodules,
those of the submodules' Git directories written since it started. Not being there before is not
enough (code review 2026-11-21, 2): a pull fetches for minutes without the lock, and a git in a
terminal may take it then. So: on Unix git removes its locks on `SIGTERM` (after a `SIGINT` and 10 s
where a hook may be running, `HOOK_GRACE`; the stop waits for the
whole process group, up to 2 s, before `SIGKILL`: `git submodule update`'s `git checkout` holds the
submodule's lock and may end after its parent; GIT_SEMANTICS_AUDIT.md, 66; test
`sync_cancel__what_git_started_gets_the_time_to_remove_its_lock`), and nothing is removed there, neither after
a git that ended by itself nor after one that took `SIGKILL` (code review 2026-11-25, B25: a
terminal's git may hold the lock; it is left to the offer 30 s later); on
Windows a lock some process holds open is never removed (an open with no sharing is refused).
A lock that was there before the command, or one found after stopping a command that never
takes it (a fetch), is someone else's: never touched. Its error says it was stopped while
updating the files (`stopped_while_writing`), and the UI compares the state read once nothing
runs there with what the working tree held when the run of jobs started (`BeforeWrites`, paths
already in memory, no git): HEAD unmoved and files listed that were not, or a stash added, are
said instead of "cancelled"; after a checkout the *Checkout Cancelled* dialog puts back only those
files (`ops::put_back_half_done`: `restore --worktree` from the index git did not rewrite, `clean -fd`
for the ones it created) or does that and checks out again. "Before" is the list on screen, which
may not have seen a file saved a moment earlier (code review 2026-11-21, 1): only a file whose
content is the target's blob (`hash-object --stdin-paths` against `cat-file --batch-check`), or a
tracked file git removed, is put back; any other is kept and named. After a checkout with
autostash every listed file counts as written, the user's too (their changes are in the stash):
*Put Back* then pops that autostash, *Finish* pops it after the checkout, found by its commit
id (`ops::autostash_id`, `ops::pop_autostash_id`), never another stash with the same message;
a refusal or a conflict keeps it and says so (code review 2026-11-25, A8). Never `checkout -f`: it would throw
away the user's own changes too. Tests: `tests/cancelled_checkout.rs` (a `smudge` filter that sleeps, so the cancel
arrives halfway), `e2e_a_checkout_cancelled_halfway_says_what_git_had_already_changed`.

**Restoring a file.** *Restore This Version*, *Restore Version Before This Commit* and *Take
File from Branch…* do what `git checkout <rev> -- <path>` does: `git restore --source=<rev>
--staged --worktree` with a `:(literal)` pathspec (`ops::restore_file_from`), so filters, line
endings and the mode are git's and the file is staged. Checked first with one `git ls-tree`: a
path `rev` lacks is refused (never a silent deletion), unless removing it is what was asked (the
version before the commit that added it); a folder, a submodule and a file in conflict are
refused. Asked only when the file has uncommitted changes, or is marked *Skip Worktree* or *Assume
Unchanged* (`ops::marked_paths`): no status shows a change of it, git writes over it all the same
(and takes the mark off when the version differs from the index's), so the question names the
file and its mark (GIT_SEMANTICS_AUDIT.md, 52). A folder discarded to `HEAD` writes over a *Skip
Worktree* file with a staged change: named and binned as any changed file, never "kept".
*Save This Version As…* goes through
`git cat-file --filters`, never the raw blob. Tests: `tests/restore_file.rs`,
`e2e_restoring_a_file_with_uncommitted_changes_asks_first`,
`e2e_restoring_a_file_marked_skip_worktree_or_assume_unchanged_asks_first` and their neighbours in
`app/e2e_tests/restore.rs`.

**Undo Stash Apply.** A stash applied in conflict has nothing for git to abort; CtrlGit's undo
(`ops::undo_stash_apply`) takes back only what the apply did. The apply's record keeps, for each
file git applied without conflict, its index entry and its bytes' blob right after the apply
(`file_states`: one `git hash-object --no-filters --stdin-paths` for all); a file changed or
staged since is the user's and stays as it is, named in the question (read on a thread,
`ops::stash_apply_undo_plan`) and after. The rest goes back with `git restore
--no-recurse-submodules --source=HEAD --staged --worktree`: a submodule's commit in the index
only, never its work. With the bin on, what goes back goes there first. A record without the
states (an earlier CtrlGit) is not offered. Tests: `undo_stash_apply_keeps_work_done_after_the_apply`,
`undo_stash_apply_keeps_the_work_inside_a_submodule_with_submodule_recurse`,
`undo_stash_apply_bins_what_it_takes_back`, `e2e_undo_stash_apply_names_and_keeps_the_files_changed_since`.

**Searching and comparing.** A query typed by the user is text (`--fixed-strings`), not a
pattern, unless the UI says *regex*. The graph's search is not `git log --grep`: every word in any order,
the author's date, `.mailmap`'s names and the commit's, letters folded whatever the locale, a
filter not understood said (`commit_search.rs`; audit, 77). Two commits compared go from the older to the newer, as
`git diff old new`. Tests: `searching_commits_matches_the_text_not_a_pattern`,
`two_compared_commits_go_from_the_older_to_the_newer`.

**A commit's text.** The text of a commit (author, committer, message) is what `git log
--encoding=UTF-8` gives, whatever `i18n.logOutputEncoding` says: every read of commit text with git
passes `--encoding=UTF-8` (not one that writes it back to git, compares it with text read the same
way, or reads an internal ASCII subject). In process (`git::commit_text::CommitText`): the
`encoding` header is looked for among all the headers, as git's `get_header` does (gix sees it only
right after `committer`); ISO-8859-1 and its names (`ISO-8859-1`, `ISO8859-1`, `ISO_8859-1`,
`LATIN1`, `LATIN-1`, any case) are decoded a byte per character, as iconv does (0x80–0x9F are the
C1 controls; never `encoding_rs`, which reads windows-1252), on the fields gix already split; any
other encoding, an empty name, or a NUL in a Latin-1 commit is converted by git, those commits
alone (`texts_from_git`: `git log --no-walk --stdin -z --encoding=UTF-8`), and the history walk
goes on in process, never a full re-read (Matteo, 18/12/2026). Tests:
`graph_show__a_latin1_commit_reads_in_process_as_git_log_reencodes_it`,
`graph_show__a_commit_in_an_encoding_not_decoded_here_is_left_to_git` (`tests/inproc_vs_cli.rs`),
`graph_load_more__a_commit_in_another_encoding_is_read_by_git_alone_and_the_walk_goes_on`,
`graph_show__rows_are_utf8_whatever_i18n_log_output_encoding_says` (`tests/history_pages.rs`),
`sync_push_refused__a_rewritten_latin1_commit_is_named_as_git_names_it`; GIT_SEMANTICS_AUDIT.md, 61.

**Prompts.** git and ssh ask what a terminal would ask them (HTTPS credentials, key
passphrases, unknown host keys) in CtrlGit's dialog, never on a terminal: commands the user
started go through `git_exec` (or call `askpass::let_git_ask` on their own `Command`, as the
clone does). What runs without the user asking — the background fetch, reads after a fetch —
goes through `git_exec_without_prompts` and asks nothing; a background fetch stopped only by a
question (`ops::background_fetch_needs_an_answer`) is said as a remote skipped, not a failure
(tests `a_background_fetch_stopped_by_a_question_is_told_apart_from_a_failure`,
`e2e_a_background_fetch_that_needs_a_passphrase_is_skipped_not_failed`). The one answer it may
get is an SSH key's passphrase remembered with `ctrlgit.ssh.passphraseStorage` (or the
dialog's *Remember it*; `ssh::passphrase`, in memory or also in the keychain, any key in any
mode): remembered only once it opened the key, checked again when read back from the keychain,
given only for that key, through a token that answers nothing else (tests
`a_kept_passphrase_answers_ssh_for_its_key_only_and_the_background_fetch_too`,
`a_passphrase_in_the_keychain_is_checked_before_it_is_saved_and_when_it_is_read_back`). Never log a
question's answer. Tests:
`an_https_remote_asks_the_user_name_and_password_in_ctrlgit`,
`the_background_fetch_and_the_answering_thread_never_ask`,
`ssh_asks_the_passphrase_of_a_key_in_ctrlgit` (`apps/ctrlgit/tests/askpass.rs`),
`e2e_git_and_ssh_questions_are_answered_in_a_dialog`.

**Credentials.** A credential the remote accepted is not asked again while CtrlGit is open:
CtrlGit is the *last* `credential.helper` of every git it starts (`GIT_CONFIG_COUNT`, inherited
by submodule clones), after the user's own helpers, and keeps what git `store`s in memory and,
with `ctrlgit.git.saveCredentials` (on by default), in the system's keychain; an `erase` (the
remote refused it) forgets it in both. Never put it before the user's helpers, never write a
secret to CtrlGit's own files or logs, and never let a test touch the real keychain unless it is
`#[ignore]`d. Tests: `submodules_on_the_same_host_ask_the_password_once`,
`a_credential_the_remote_accepted_is_not_asked_again_until_it_is_refused`
(`apps/ctrlgit/tests/askpass.rs`), `a_saved_credential_answers_after_a_restart_until_it_is_refused`
(`credential_cache.rs`). The forge tokens and AI keys of Settings follow the same rule through
`crate::secrets` (keychain entries `forge:<host>`, `ai:<provider>`; `skip_serializing` in the
config): tests `tokens_and_keys_are_saved_in_the_keychain_and_never_in_the_config_file`,
`old_config_files_move_their_secrets_to_the_keychain` (`secrets.rs`),
`e2e_settings_cloud_and_forge_integrations`. A cloud account signed in with Git Credential Manager
(`hosting::gcm`) asks GCM alone (`-c credential.helper=` first), keeps the token in memory only,
`approve`s it once the service accepted it and `reject`s it after a 401 before asking once more
— only a token of the API: a password saved in GCM, which git still uses, is never erased;
reads that run on their own never let GCM open a window, and a cancelled sign-in stops git and
GCM, never the browser. Tests: `a_refused_token_is_rejected_and_asked_for_again_once` and its
neighbours in `hosting/gcm/tests.rs`, `e2e_cloud_accounts_sign_in_with_git_credential_manager`.
The token of an account typed in Settings answers git too, through CtrlGit's helper
(`account_credentials`): after the user's helpers and the credentials typed in CtrlGit, only to
that exact server over the account's protocol, with a user name the service takes with a token
(`hosting::git_username`; never Bitbucket's email); refused, it is not given again until it
changes, so the next command asks instead of failing on the same token. Tests:
`each_service_gets_its_token_with_a_user_name_it_takes`,
`a_token_goes_only_to_its_own_server_and_protocol`,
`a_clone_from_an_accounts_server_uses_its_token_and_asks_once_it_is_refused`
(`apps/ctrlgit/tests/askpass.rs`).

**SSH.** The SSH mode of Settings (`ssh::set_ssh`) reaches git only through `ssh::apply`, which
`git_command` and the clone call: a new `Command::new(git)` that may talk to a remote must call it
too. *System* sets nothing, so `core.sshCommand`, `~/.ssh/config` and the user's own
`GIT_SSH_COMMAND` stay in charge; the other modes set `GIT_SSH_COMMAND` (winning over
`core.sshCommand`, as the guide says) with `StrictHostKeyChecking` as chosen and `BatchMode=yes` for
what runs without the user asking. A key is never written over an existing file, never with
`ssh-keygen` and its passphrase on a command line, and its private half is readable by the user
alone. Tests: `every_mode_reaches_the_commands_the_user_runs_and_the_background_ones`,
`the_system_mode_leaves_core_ssh_command_in_charge_and_the_others_replace_it`,
`an_ssh_clone_goes_through_the_mode_of_settings` (`tests/ssh_mode.rs`),
`ssh_keygen_reads_a_generated_key_with_its_passphrase_only` (`tests/ssh_keys_interop.rs`),
`a_key_is_never_replaced`.

**Worktrees.** *Add Worktree* works as git GUIs usually offer it: a reference to start
from, an optional new branch, a folder defaulting to `<repo>.worktrees/<branch>` next to the
main worktree (`ops::default_worktree_path`), and the new worktree's submodules cloned with
`--init --recursive` when the dialog's option is on (a linked worktree has its own submodule
clones). Tests: `tests/test_worktree_ops.rs`, `tests/worktree_submodules.rs`,
`e2e_a_worktree_is_added_next_to_the_repository_from_a_branch`.

**Cancel.** A Cancel stops the git command and what it started for itself (ssh, git-lfs, a
hook's programs, even after their parent ended), never what git leaves running on purpose for
the commands after (`git::exec::GIT_DAEMONS`: the fsmonitor daemon, the credential cache). On
Windows the job's processes are stopped one by one, sparing those; on Unix the fsmonitor daemon
has left the process group by itself (`setsid`).
Tests: `a_cancelled_command_stops_what_outlived_its_parent`,
`a_cancelled_command_leaves_the_fsmonitor_daemon_running`.

**Environment.** Anything CtrlGit writes outside the repository (temporary files, helper
directories) goes in a per-user location and is checked to belong to the user before use.
`main` removes the variables that move the repository (`GIT_DIR`, `GIT_WORK_TREE`,
`GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_COMMON_DIR`,
`GIT_NAMESPACE`, `GIT_CONFIG` and the rest of `git rev-parse --local-env-vars`: `launch_env::REPOSITORY_VARIABLES`), never the user's `GIT_CONFIG_PARAMETERS` or `GIT_CONFIG_COUNT`. A git that needs a repository
is refused in a folder with no `.git` (`exec::refuse_without_a_repository`: git would act on the repository above; GIT_SEMANTICS_AUDIT.md,
74; `tests/repository_gone.rs`), and what runs there otherwise gets `safe.bareRepository=explicit` (`git_command`), and a reader of a
folder that may hide a broken repository wraps its reads in `exec::refusing_bare_repositories`;
never everywhere, which would reach the user's hooks. A folder whose `.git` git skips also gets
`GIT_CEILING_DIRECTORIES`, `git config` included (only the variable: it would list the `-c` as a
setting, and the diff tool CtrlGit runs is read with it), of the user's settings too: a
security check never depends on parsing git's options. A bare repository given at start or
picked to open is said, never opened (`discover::is_bare_repository`), a folder in a working
tree's `.git` opens that working tree (`discover::find_repo_root`, also for the folder CtrlGit
was started in), and a `.git` that leads to no
Git folder asks to be trusted (`trust::trust_key`), as does one that goes through `/proc` on Linux
(`gitdir::leads_through_proc`: `/proc/self/cwd` is another folder for git than for CtrlGit; each file and folder of
the Git folder git runs something from is looked at, one hook and one submodule included, also when nothing is there
for CtrlGit, a `core.worktree` too, and `trust::check_key` gives no name to keep an answer under; what a checkout in
one of the repository's working trees can change counts whatever it is now (`gitdir::CheckedOut`): a link to one of them
or to nothing in place of `hooks`, one hook, the settings, a submodule's Git folder or `.git` itself, a link of the tree
on the way a `.git` file names, a Git folder kept in the tree under another name than `.git`; and any `include.path` of
its own, as git itself writes files in the Git folder (`MERGE_MSG`: a commit's message) (tests
`repo_trust__a_link_a_checkout_can_change_is_asked_about`,
`repo_trust__a_dot_git_a_checkout_can_lead_elsewhere_is_asked_about`,
`repo_trust__a_link_is_asked_about_only_by_the_trees_a_checkout_writes`);
`repo_trust__a_dot_git_that_goes_through_proc_is_asked_about`). A folder given, picked or started in with no
`.git` in it or above it is in no repository: it is said (or the first screen shows) and git is
not asked there, where it could only fail (`discover::repository_to_open`,
`may_be_in_a_repository`; `e2e_a_first_start_outside_a_repository_shows_the_first_screen_and_runs_no_git`). Tests: `tests/repository_environment.rs`,
`tests/hidden_bare_repository.rs`, `tests/repo_trust_what_git_takes.rs`,
`e2e_a_bare_repository_given_at_startup_is_said_and_not_opened`.

**Settings that run commands.** Whether a repository opens without *Trust This Repository?* is
the table `trust_keys.rs`: every key of git, Git LFS and Git Credential Manager with its class.
The submodules' settings are read many with one git (`trust_batch.rs`): what is read together must be what each gives
alone (`repo_trust__submodules_asked_together_give_what_each_gives_alone`), so a setting that changes how git reads
the file it is in sends its submodule to a git of its own (`depends_on_the_repository`), a file that may include others
(`may_include`) never goes in the common read, and nothing is taken from a git that failed: `[include] path =
/dev/stdout` took back what that git had written and hid a command
(`repo_trust__a_submodule_cannot_take_back_what_git_lists_of_it`);
GIT_SEMANTICS_AUDIT.md, 64. A key whose documentation does not say clearly whether it runs something counts as running;
`tests/trust_keys_cover_git.rs` fails on a key the installed git prints and the table lacks.

## 3. Tests

- Reproduce the canonical behaviour with plain `git` first (a short script in the test or the
  audit doc), then assert CtrlGit matches it on a real throwaway repository
  (`write-tests` skill).
- Assert on the repository afterwards: `git status --porcelain`, `git show :<path>` (index),
  file contents, `rev-parse HEAD^{tree}`, the remote's log — not only on `Ok(())`.
- For refusals, assert both the error and that nothing changed.
- A shortcut or destructive flow also gets a headless e2e test in
  `crates/ctrlgit-ui/src/app/e2e_tests/` (the topic's file).

## 4. Docs

Record a new canonical rule here, the case and its fix in `docs/reviews/GIT_SEMANTICS_AUDIT.md`, the
behaviour in `docs/USER_GUIDE.md`, and a line under `## [Unreleased]` in `CHANGELOG.md`.
