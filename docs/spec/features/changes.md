# Working changes

The working changes of the repository shown: the Unstaged, Staged, Locally Ignored and Conflicts lists of the
inspector, staging and unstaging files, folders and selected lines, discarding them (to the system's bin by default),
bringing a file back as a commit or a branch has it, files marked assume-unchanged or skip-worktree, `.gitignore`, and
the repair of git's own view of the working tree. The guide describes them in
[the workbench](../../USER_GUIDE.md#1-workbench-overview),
[Selecting Lines to Stage](../../USER_GUIDE.md#selecting-lines-to-stage),
[Partial Staging and Discarding](../../USER_GUIDE.md#partial-staging-and-discarding),
[Discarding Whole Files](../../USER_GUIDE.md#discarding-whole-files),
[Restoring a File as a Commit or a Branch Has It](../../USER_GUIDE.md#restoring-a-file-as-a-commit-or-a-branch-has-it),
[Whole Folders](../../USER_GUIDE.md#whole-folders) and
[Making git faster on a large repository](../../USER_GUIDE.md#making-git-faster-on-a-large-repository) (*Git's view of
the working tree*). Resolving the files of the Conflicts list is `conflict.`; the commit box under the lists is
`commit.`.

### `changes.show` — Working changes lists

The inspector's view of the working changes when the WIP row is selected: what is unstaged, staged, marked locally
ignored or in conflict, each list with its own buttons, so the user sees what the next commit will hold.

- **Kind**: View
- **Function**: `crate::inspector::render_inspector` (the working-changes branch,
  `crates/ctrlgit-ui/src/inspector/mod.rs`), with `inspector/file_tree.rs` for the tree layout; it returns
  `InspectorAction`s.
- **Implemented in**: `crates/ctrlgit-ui/src/app/graph_tab.rs` (the `InspectorAction` dispatch),
  `crates/ctrlgit-ui/src/app/working_changes.rs` (`select_working_file`, `stage_selection_and_move_on`,
  `move_working_files`), `crates/ctrlgit-ui/src/app/shortcuts.rs` (`Space`, `↑` / `↓`).
- **Entry points**: the **WIP** row of the graph, or *Changes*; the lists **Unstaged (N)**, **Staged (N)**,
  **Locally Ignored Files (N)** and **Conflicts (N)**, each opened and closed by its arrow or title (open at first;
  each repository keeps its own while CtrlGit runs, as it does the tree's folders, all open at first); **Tree View** /
  flat list in the lists' header; per row ↺ and + in Unstaged, − in Staged, ✕ in Locally Ignored Files; a row's
  right-click menu (*Discard Changes...*, *Local Ignore (update-index)*, *Add to .gitignore*, *Take File from Branch…*);
  a folder's right-click menu in the tree (*Stage Folder*, *Unstage Folder*, *Discard Changes in Folder...*);
  `Space` stages or unstages the file shown and moves on; `↑` / `↓` step through the files; a double click stages.
- **Offered when**: a repository is open; the header buttons only when their list has files; the selection's buttons
  (*Stage (N)*, *Discard (N)*, *Unstage (N)*) when more than one row is selected; Locally Ignored Files only when files
  are marked.
- **Reads**: nothing of its own: the lists are `RepoState::working` (`WorkingState`: `unstaged`, `staged`,
  `conflicts`, `assume_unchanged`, `skip_worktree`), read by the refresh (`repo.refresh`) on its thread.
- **Thread**: *window*, drawing only: rows are virtualized (`panel_kit::rows_in_view`), the header's buttons are the
  widest set that fits (`HeaderButtons::first_fitting`); no git call and no filesystem probe per frame. The files
  under a folder are collected only while its menu is open.
- **After**: selecting a file opens its diff against the index (Unstaged) or of the index against `HEAD` (Staged);
  one list holds the selection at a time.
- **Refuses**: with a status that can't be read, *Can't read the changes* above the lists, which stay as last read with
  every button of theirs off, the rows' own signs included, and the reason on hover (`repo.unread-part`).
- **Uses**: `repo.unread-part`, `changes.stage`, `changes.unstage`, `changes.discard`, `changes.stage-lines`, `changes.restore-file`,
  `changes.mark-locally-ignored`, `changes.add-to-gitignore`, `diff.show`, `conflict.resolve`, `commit.create`.
- **Tested by**: `app/e2e_tests/unread.rs::changes_show__e2e_every_button_of_the_lists_is_off_while_they_cannot_be_read`,
  `app/e2e_tests/changes.rs::e2e_thousands_of_changed_files_draw_only_the_rows_in_view`,
  `app/e2e_tests/sections.rs::e2e_the_changes_sections_open_and_close_from_their_arrow_and_title`,
  `app/e2e_tests/changes.rs::e2e_changes_selection_belongs_to_one_section`,
  `app/e2e_tests/changes.rs::e2e_space_stages_the_file_shown_and_moves_on`,
  `app/e2e_tests/changes.rs::e2e_locally_ignored_files_fit_the_inspector_and_draw_only_the_rows_in_view`,
  `app/e2e_tests/changes.rs::e2e_the_buttons_of_a_changed_files_row_are_named`.

Acceptance:

- [ ] With 3 unstaged and 2 staged files, the inspector shows **Unstaged (3)** with *Stage all* and *Discard all*, and
      **Staged (2)** with *Unstage all*.
- [ ] With thousands of changed files, only the rows in view are drawn.
- [ ] Selecting a staged file clears the selection of the unstaged list, and the other way round.
- [ ] `Space` on the file shown in Unstaged stages it and shows the next file of the list; `Space` in the commit
      message types a space.
- [ ] A list closed by its title stays closed until `↑` / `↓` or `Space` steps to one of its files.
- [ ] With files marked assume-unchanged, **Locally Ignored Files (N)** lists them with the badge *assumed* and a ✕
      per row; skip-worktree files carry *skipped*.

### `changes.stage` — Stage files, folders or everything

Puts changes into the index so the next commit holds them: one file, the selected files, a folder of the tree, or
every change of the Unstaged list.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::stage_files_keeping(root, paths, kept) -> AppResult<Vec<String>>` and
  `ctrlgit_core::ops::stage_all_keeping(root, kept) -> AppResult<Vec<String>>` (`crates/ctrlgit-core/src/ops/index.rs`);
  `ops::stage_with_nested_repositories` after the nested-repository question.
- **Implemented in**: `crates/ctrlgit-ui/src/app/working_changes.rs`: `stage_paths`, `stage_all_changes`,
  `ask_stage_nested`, `stage_nested`, `move_working_files`.
- **Entry points**: + at the end of an Unstaged row; a double click on it; **Stage (N)** for a selection; **Stage all**
  (*All* with its icon in a narrow panel) in the Unstaged header; **Stage Folder** in a folder's menu (tree view);
  `Space` on the file shown; the diff header's whole-file button; the command palette.
- **Commands**: `PaletteCommand::StageAll` (*Git: Stage All Changes*).
- **Offered when**: the Unstaged list has files.
- **Asks**: only when the paths cover a folder that is a Git repository of its own (`?? nested/`), or a repository
  cloned where a committed file was (` T f`, `WorkingState::repositories_staged_as_commits`):
  `PromptModal::StageNestedRepositories`, leave them out or embed them as git does (one with no commit is never
  offered for embedding); for the second kind the question adds *'f' stands where a committed file was: its commit
  replaces that file.* and *Left out, it stays listed as the file it replaced, which the last commit still has.*,
  without the `.gitignore` advice nor *Add as Submodule…* (`git submodule add` refuses a name the index has), and
  *Stage the Rest* says it was left out, *not staged*. A link (to a checkout) where the file was is not asked about:
  git records the link.
- **Reads**: the list in memory: a submodule listed only for the work inside it is left out (git would stage
  nothing), the submodules `ignore = all` hides are kept out (`WorkingState::hidden_submodules`).
- **Plan**: `git add -- :(literal)<path>…` (split over several commands past about 24,000 characters of paths);
  Stage All `git add -A`; with paths to keep out, one command with `:(exclude,literal)<path>` pathspecs
  (`--pathspec-from-file=- --pathspec-file-nul` when they do not fit). A nested repository with no commit that git
  refuses is left out and the `add` runs again.
- **Thread**: *background*, the repository's job queue (`queue_local_job`), behind any staging still running.
- **Danger**: None.
- **Undo**: not by `undo.undo` (no `HEAD` move); `changes.unstage` takes it back.
- **After**: the status bar says *Staged N file(s)* or *Staged all changes*; the list read after it is compared with
  what should have moved (`action_check`), and a file still listed is named in red: *Not staged: git reported no
  error, but 'b.txt' still has unstaged changes (another program may have changed it again)*. `Space` and + select the
  file after the ones staged.
- **Refuses**: palette *"Every change is staged"*; a submodule with only work inside: *"Nothing staged: '<path>' has
  its changes inside the submodule: commit them there (Open Submodule), then stage its new commit here"*; a name that
  is not UTF-8: *"'<path>' has a name that is not valid UTF-8, which CtrlGit can't hand back to Git. Rename the file,
  or use Stage All."*; git's own error as *Stage failed: …* / *Stage all failed: …*.
- **Uses**: `changes.show`, `submodule.update`.
- **Tested by**: `app/e2e_tests/changes.rs::e2e_changes_stage_all_then_unstage_all`,
  `app/e2e_tests/changes.rs::e2e_a_folder_stages_unstages_and_discards_everything_under_it`,
  `app/e2e_tests/changes.rs::e2e_a_double_click_on_a_changed_file_stages_it`,
  `tests/ops_workflows_e2e.rs::stage_and_unstage_take_paths_literally`,
  `app/action_check.rs::what_went_says_nothing_and_what_stayed_is_named`,
  `app/e2e_tests/submodules.rs::e2e_a_submodule_with_work_inside_is_in_the_changes_and_says_what_to_do`,
  `crates/ctrlgit-core/tests/submodule_management.rs::changes_stage__a_clone_where_a_committed_file_was_is_asked_about_as_a_nested_repository`,
  `app/e2e_tests/changes.rs::changes_stage__a_clone_where_a_committed_file_was_asks_before_staging`.

Acceptance:

- [ ] Staging `[id].tsx` runs `git add -- ":(literal)[id].tsx"` and stages that file alone.
- [ ] *Git: Stage All Changes* runs `git add -A` and says *Staged all changes*; with nothing unstaged it is dimmed with
      *Every change is staged*.
- [ ] **Stage Folder** on `src/` stages every change under `src/`, subfolders and untracked files included, in one
      `git add` for up to thousands of paths.
- [ ] Staging a folder that holds an untracked Git repository asks before anything runs.
- [ ] Staging a clone made where a committed file `f` was (listed ` T f`) asks the same question first, which says its
      commit would replace that file.
- [ ] A file another program changes again right after the stage is named: *Not staged: git reported no error, but
      'b.txt' still has unstaged changes (another program may have changed it again)*.

### `changes.unstage` — Unstage files, folders or everything

Takes changes out of the index, leaving the files as they are.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::unstage_files(root, paths) -> AppResult<()>`,
  `ctrlgit_core::ops::unstage_all(root) -> AppResult<()>` (`ops/index.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/working_changes.rs`: `unstage_paths` (a staged rename with its old
  name, `with_renamed_from`), `unstage_all_changes`.
- **Entry points**: − at the end of a Staged row; **Unstage (N)** for a selection; **Unstage all** in the Staged header;
  **Unstage Folder** in a folder's menu; `Space` on a staged file shown; the command palette.
- **Commands**: `PaletteCommand::UnstageAll` (*Git: Unstage All Changes*).
- **Offered when**: the Staged list has files.
- **Plan**: `git reset HEAD -- :(literal)<path>…` (batched like `changes.stage`); Unstage All `git reset` (without
  `HEAD`, which fails before the first commit). While a merge, rebase, cherry-pick, revert or patch is stopped, Unstage
  All names the staged files instead (`git diff-index --cached --name-only`, then `git reset HEAD -- <paths>`): a bare
  `git reset` forgets the operation and its conflicts (decision D32).
- **Thread**: *background*, the repository's job queue.
- **Danger**: None.
- **Undo**: not by `undo.undo`: the `reset: moving to HEAD` entry it leaves is passed over; `changes.stage` takes it
  back.
- **After**: *Unstaged N file(s)* / *Unstaged all changes*; a file still staged afterwards is named: *Not unstaged:
  git reported no error, but 'a.txt' is still staged*.
- **Refuses**: palette *"Nothing is staged"*; the branch checked out can't be read (as `changes.discard-all`: git
  would empty the index); git's error as *Unstage failed: …* / *Unstage all failed: …*.
- **Tested by**: `app/e2e_tests/changes.rs::e2e_changes_stage_all_then_unstage_all`,
  `app/e2e_tests/changes.rs::e2e_unstaging_a_rename_unstages_both_names`,
  `tests/ops_workflows_e2e.rs::a_staged_rename_is_unstaged_and_discarded_with_both_names`,
  `tests/ops_workflows_e2e.rs::undo_passes_over_a_stash_an_unstage_or_a_discard_that_left_head_where_it_was`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::changes_unstage_all__keeps_the_operation_and_its_conflicts`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::changes_unstage_all__works_for_a_patch_on_a_branch_with_no_commit`.

Acceptance:

- [ ] Unstaging a staged rename `old.txt → new.txt` runs `git reset HEAD -- :(literal)new.txt :(literal)old.txt`
      and both names leave the Staged list.
- [ ] *Git: Unstage All Changes* runs `git reset`, also before the first commit.
- [ ] During a merge, *Git: Unstage All Changes* takes the files out of the index and the merge, its message and the
      files still in conflict stay.
- [ ] With nothing staged the command is dimmed with *Nothing is staged*.
- [ ] After Unstage All, `Ctrl+Z` does not undo it and undoes the commit before it, if any.

### `changes.discard` — Discard unstaged changes of files, folders or the whole list

Throws away what is not staged: a tracked file goes back to its staged version, an untracked file is deleted; what is
staged stays staged.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::discard_unstaged_files_asked(root, paths, shown) -> AppResult<Discarded>` (a row, a
  selection, a folder) and `ctrlgit_core::ops::discard_unstaged_changes_asked(root, unstaged, shown) ->
  AppResult<Discarded>` (*Discard all* of the list); `discard_unstaged_files` / `discard_unstaged_changes` when the
  confirmation is off (`ops/index.rs`, through `ops/working_tree_guard.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs`: `request_destructive`, `confirm_destructive`, `ask_destructive`,
  `queue_destructive_in`; `crates/ctrlgit-ui/src/app/prompt_modal.rs`: `destructive_question_counting`,
  `run_destructive` (`DestructiveAction::DiscardFiles`, `DestructiveAction::DiscardUnstaged`).
- **Entry points**: ↺ at the end of an Unstaged row; *Discard Changes...* in its right-click menu; **Discard (N)** for
  a selection; **Discard all** in the Unstaged header (*Discard*, or *All* with its icon, when narrower); **Discard
  Changes in Folder...** in a folder's menu; the diff header's whole-file discard.
- **Offered when**: the Unstaged list has files.
- **Asks**: `PromptModal::DestructiveConfirm`, *Discard Changes* / *Discard All Unstaged Changes*: *"Discard the
  unstaged changes in N file(s)? Their staged changes are kept; untracked files among them will be removed. The files
  as they are now go to the Recycle Bin, where you can restore them."* (the first 5 paths, then *… and N more*), or
  *"Discard all the unstaged changes (N file(s))? What is staged is kept; untracked files will be removed. …"*; with
  the bin off *"… will be deleted. This cannot be undone."*. It opens at once, reads the working tree on a thread
  (`ops::working_tree_preview`) with *Checking what else the discard reaches…*, and turns its button (*Discard
  changes* / *Discard unstaged changes*) on only once read. A discard the read finds refused says *"This discard can't
  run as things are, and nothing is changed."* in place of the question (above the paths), the reason below it in the
  present (`prompt_modal::refusal_before_the_click`: *"'f/' stays: it is a folder where git has a file, …"*), and its
  button stays off.
- **Reads**: the guard's preview: what goes to the bin, repositories kept (nested, broken, bare), files marked
  Assume Unchanged or Skip Worktree, what stands in git's way, submodules put back or kept.
- **Plan**, with the bin off the cleans last, as a restore that fails must not have cost the files they delete, but
  first when a `.gitignore` goes with the discard, so that the ignore rules are still those the question read; with it
  on no clean: the bin takes the untracked files listed, and only folders left empty go after it; files:
  `git restore --no-recurse-submodules --worktree -- :(literal)<path>…`, `git clean -fd -- <untracked>…`; *Discard
  all*: `git rm --cached -q -- <files added with -N>`,
  `git restore --no-recurse-submodules --worktree --ignore-unmerged -- .`, `git clean -fd` only when the list shows
  untracked files, `git clean -f` of the `-N` files; then `git submodule update --checkout -- <paths>` for submodules
  at another commit. With the bin on, the files git throws away are moved to the system's bin first, in one call. A
  folder whose files of the index are all marked Skip Worktree, where git writes nothing (none of them with a staged
  change but one the index adds, no file deleted from the index), is left out of `git restore`, its files named kept
  by the question (git refuses a pathspec its marked files leave empty). So with a file that stands where such a folder
  was, or one a sparse checkout leaves out, which goes to the bin (one `git ls-files -t`, only for such a row).
  With the bin on, once it took the files and just before git writes, what was saved meanwhile is looked for: a `stat` of
  each tracked file the bin took and, when a folder or the whole list is discarded, one `git diff --name-status`
  (`Guard::look_for_saves`); such a file is left as saved. A file added with `git add -N` given by its row or its folder
  leaves the index first (`git rm --cached -q`), then goes as the untracked ones do.
- **Thread**: *background*, the repository's job queue; the preview on a read thread. Once the bin has taken files,
  *Cancel* lets the discard finish.
- **Danger**: Destructive, because changes not staged are lost; asked unless turned off
  (`ctrlgit.confirm.discardFiles` for files and folders, `ctrlgit.confirm.discardAll` for the whole list); the bin
  keeps the files with `ctrlgit.discard.moveToTrash`.
- **Undo**: none (`Ctrl+Z` does not undo a discard); the files are taken back from the Recycle Bin / Trash.
- **After**: *Discarded N file(s)* or *Discarded the unstaged changes of N file(s)*, with *(in the Trash)* only when
  the bin took something; a file still listed is named in red (*Not discarded: git reported no error, but …*); the diff
  shown closes. A `post-checkout` hook that fails, which git runs for a restore too, does not undo it: *The files were put
  back, but the post-checkout hook failed. The hook said: …*. A restore that stops part way names what it had put back:
  *'a.txt' was already put back, not 'b.bin': <git's error>*. A file saved while it ran: *Discarded the other changes (in
  the Trash), but 'b.txt' was saved while the discard ran, so it is left as saved.*
- **Refuses**: the confirmation re-reads before the first command: *"Nothing was discarded: the working tree changed
  since the question. …"*; a folder that is a Git repository of its own is refused before git runs (the question says
  *"… CtrlGit does not delete repositories, so this discard can't run…"*); a file in conflict or a name not valid
  UTF-8 stops it before any file is touched; so does a branch that can't be read, when files go back to the last commit
  (`changes.discard-all`); on Windows, a file the bin would take that another program holds open
  without sharing its deletion: *"Nothing was discarded: '<file>' is open in another program, which keeps Windows
  from moving, deleting or replacing it, and the <bin> would take the files before it and stop there. Close it (or
  the program), then try again."*, before the bin takes anything; on Windows a name that ends with a dot
  or a space, which Windows reads as another file's: *Nothing was discarded: 'odd.' ends with a dot or a space, which
  Windows drops: git would delete 'odd' instead. …*; a bin that refuses stops git from running (on Windows
  a file named as a device, `aux.txt`, before any file goes; on Linux a symbolic link when the Trash is on another
  file system, before any file goes too; one on another disk that stops inside a folder names the files it had taken, and
  where their copies are); a list holding only
  submodules with work inside: *"Nothing was discarded: the changes listed are inside submodules. Discard Submodule
  Changes (a submodule's row, or its menu in the sidebar) shows and discards them"*.
- **Settings**: `ctrlgit.confirm.discardFiles`, `ctrlgit.confirm.discardAll`, `ctrlgit.discard.moveToTrash`.
- **Uses**: `changes.show`, `submodule.update`, `worktree.remove`.
- **Tested by**: `crates/ctrlgit-core/tests/discard_keeps_ignored.rs::changes_discard_all__keeps_what_a_new_folder_ignores_by_itself`,
  `tests/odd_names.rs::changes_discard__a_name_holding_the_replacement_character_is_discarded_as_any_other`,
  `tests/ops_workflows_e2e.rs::discard_unstaged_keeps_the_staged_part`,
  `tests/ops_workflows_e2e.rs::discard_all_of_the_unstaged_list_keeps_what_is_staged`,
  `tests/discard_to_trash.rs::discarded_files_go_to_the_bin_and_git_restores_the_tracked_ones`,
  `app/e2e_tests/changes.rs::e2e_discard_confirmation_waits_for_the_guard_and_names_what_the_list_does_not_show`,
  `app/e2e_tests/changes.rs::e2e_a_discarded_file_goes_to_the_bin_and_the_question_says_so`,
  `app/e2e_tests/changes.rs::changes_discard__e2e_a_refusal_known_before_the_click_is_said_in_the_present`,
  `app/e2e_tests/changes.rs::changes_discard__untracked_files_are_not_said_deleted_beside_the_bin`,
  `tests/working_tree_preview.rs::a_discard_stops_when_it_would_lose_what_the_question_did_not_name`,
  `tests/discard_invariants.rs::changes_discard__a_folder_of_skip_worktree_files_is_left_as_the_question_said`,
  `tests/discard_invariants.rs::changes_discard__a_folder_of_skip_worktree_files_where_git_writes_stays_in_the_restore`,
  `tests/discard_invariants_generated.rs::the_seeds_of_the_classes_fixed_stay_fixed`,
  `tests/discard_to_trash.rs::changes_discard__a_file_held_open_refuses_before_the_bin_takes_anything` (Windows),
  `ctrlgit-core/src/trash.rs::changes_discard__a_name_the_shell_could_mistake_moves_nothing` (Windows),
  `ctrlgit-core/src/trash.rs::changes_discard__links_go_to_the_trash_before_the_files` (Linux),
  `tests/halfway.rs::changes_discard__a_failed_post_checkout_is_still_a_discard`,
  `tests/halfway.rs::changes_discard__a_failure_of_gits_is_not_put_on_the_hook`,
  `ops/working_tree_guard.rs::changes_discard_all__a_bin_that_stops_inside_a_folder_names_what_it_took`,
  `crates/ctrlgit-core/tests/saved_meanwhile.rs::changes_discard__a_file_added_with_no_content_goes_whole`,
  `crates/ctrlgit-core/tests/names_alike.rs::changes_discard__two_files_told_apart_by_case_stay_two`,
  `names_alike.rs::changes_discard__a_name_windows_reads_as_another_is_refused`,
  `crates/ctrlgit-core/tests/saved_meanwhile.rs::changes_discard__keeps_a_deleted_or_clean_file_saved_meanwhile`,
  `crates/ctrlgit-core/tests/saved_meanwhile.rs::changes_discard__a_file_in_place_of_a_folder_goes_to_the_bin`,
  `crates/ctrlgit-core/tests/saved_meanwhile.rs::changes_discard__a_file_in_place_of_a_skipped_folder_stops_nothing`.

Acceptance:

- [ ] A new folder with its own `.gitignore` and a file it ignores, discarded: the folder's other files go, the
      ignored file stays, bin on or off.
- [ ] A file staged, edited again and discarded from Unstaged keeps its staged version; `git diff --cached` is
      unchanged.
- [ ] *Discard all* deletes the untracked files listed and runs `git clean -fd` only when the list shows untracked
      files (none with `status.showUntrackedFiles=no`).
- [ ] With the bin on, the confirmation says the files go to the Recycle Bin (Trash on macOS and Linux), and the
      status says *Discarded 1 file(s) (in the Trash)*; with it off it says *This cannot be undone.*
- [ ] The discard button stays off while *Checking what else the discard reaches…* is shown; `Esc` cancels at once.
- [ ] A file saved after the question in a folder being deleted stops the discard with *Nothing was discarded: the
      working tree changed since the question*, nothing moved to the bin.
- [ ] Discarding `nested/`, a repository of its own, is refused before git runs, also with the confirmation off.
- [ ] Discarding `f`, a committed file replaced by a clone, shows *This discard can't run as things are, and nothing is
      changed.* and *'f/' stays: …*, no promise of the bin, the button off.
- [ ] With `ctrlgit.confirm.discardFiles` off, ↺ discards at once.

### `changes.discard-all` — Discard all changes back to the last commit

Takes the whole working tree and the index back to `HEAD`: staged and unstaged changes are thrown away, untracked
files deleted; the files git ignores stay, also those only a `.gitignore` not committed ignores. During a merge,
cherry-pick or revert it also ends that operation.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::discard_all_asked(root, shown) -> AppResult<Discarded>` (`discard_all` with the
  confirmation off), `ops/index.rs` through `working_tree_guard::plan_changes_in`.
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs`: `discard_all_action`, `request_destructive`,
  `confirm_destructive`; `app/prompt_modal.rs`: `run_destructive` (`DestructiveAction::DiscardAll`).
- **Entry points**: *Discard all changes...* in the WIP row's right-click menu of the graph; the command palette.
- **Commands**: `PaletteCommand::DiscardAll` (*Git: Discard All Changes…*).
- **Offered when**: something is staged or unstaged.
- **Asks**: *Discard All Changes*: *"Discard all uncommitted changes? Staged and unstaged edits will be reverted, and
  untracked files will be removed. …"* (*deleted* with the bin off), button *Discard all changes*; refused by the read,
  *"This discard can't run as things are, and nothing is changed."* with the reason, as `changes.discard`; during a merge, cherry-pick or revert *"Discard
  all uncommitted changes and end the merge in progress? …"* with *Discard all and end the merge* (always asked); during
  a rebase or drop it says the operation stays in progress. The guard's read turns the button on. With the bin off it
  names what the last commit's `.gitignore` files ignore and those on disk, taken back by the discard, no longer do:
  *Lost for good too, with the <bin> off: '.env', 'node_modules/', which the last commit's .gitignore ignores and the
  changed one does not. To keep them, take the .gitignore back first.* (`WorkingTreePreview::no_longer_ignored`, for the
  other discards of files too; read in process, so not with `ctrlgit.git.inProcessReads` off).
- **Plan**, the clean last, first or not at all as `changes.discard`:
  `git -c core.quotePath=false reset --no-quiet HEAD --`, `git checkout --no-recurse-submodules -- .`, `git clean -fd`
  (repositories kept out), then `git submodule update --checkout -- <paths>`; before the first commit
  `git read-tree --empty`. With the bin on, what is thrown away goes there first; what is saved meanwhile is looked for
  between the `reset` and the `checkout`, and left as saved (`changes.discard`).
- **Thread**: *background*, the repository's job queue.
- **Danger**: Destructive, because staged and unstaged work is lost; a file renamed only by case, on a
  disk that ignores it, is one file, by the name it has there; `ctrlgit.confirm.discardAll`, except that ending
  a merge, cherry-pick or revert is always asked; the bin with `ctrlgit.discard.moveToTrash`.
- **Undo**: none; the bin keeps the files.
- **After**: *Discarded all working tree changes*, with *(in the Trash)* when the bin took something. The staged
  files of a repository it keeps (a broken one's, added with `git add -A`) leave the index and stay on disk with it:
  *Unstaged the files of 'tools/broken/', but 'tools/broken/' stayed: …*, or *Discarded the other changes and unstaged
  the files of 'tools/broken/', but …*, never *Nothing was discarded* once the index changed.
  It ends a cherry-pick or a revert of several commits too (`git cherry-pick --quit`, `git revert --quit`): the reset
  alone leaves git's list of the commits to go, and an *Abort* later would throw away what was staged since. A discard that is refused ends nothing.
- **Refuses**: palette *"The working tree is clean"*; the branch checked out can't be read, in the question too and
  with nothing touched: *Nothing was discarded: branch 'main' can't be read, so CtrlGit does not know what is
  committed: its file '<path>' is empty, damaged or gone, as a power cut can leave it. git's log of the branch ends at
  commit <id>: write that id in the file, then try again.*, or, for a file another program holds or this user may not
  read, *… '<path>' (<the system's reason>). Close the program that holds it open, if any, and try again.* So too with a
  `HEAD` cut in the branch's name, and with a `packed-refs` empty or damaged, which the message names: write the id in
  the branch's file, move it away, and make or fetch again the other branches and tags only it had; "no commit yet" is said only when the branch is in none of
  the files, has no log (git deletes it with the branch), and git finds none either. Git takes
  such a branch for one with no commit yet, and every committed file for a new one. Changes only inside submodules: *"Nothing was discarded: the
  changes listed are inside submodules. …"*; *Discard all failed: …* with git's or the guard's reason. A repository
  holding files of the last commit that the index no longer has there (a committed folder `d/` replaced by a clone
  staged as a gitlink, `D  d/x.txt`): *Nothing was discarded: 'd/' is a Git repository where the last commit has files
  that this discard writes back: git would write them into it, over its own work, and CtrlGit does not do that. Move
  it out of this repository's folder, then discard again.*, said by the confirmation when it opens (its button off),
  as `reset.hard` refuses it; not a staged change of a file the index still tracks there, which is this repository's
  and is discarded as its unstaged change is.
- **Settings**: `ctrlgit.confirm.discardAll`, `ctrlgit.discard.moveToTrash`.
- **Uses**: `changes.discard`, `operation.abort`.
- **Tested by**: `crates/ctrlgit-core/tests/named_like_head.rs::changes_discard_all__goes_to_the_end_with_a_file_named_head`,
  `crates/ctrlgit-core/tests/discard_keeps_ignored.rs::changes_discard_all__keeps_the_files_a_gitignore_not_committed_ignores`,
  `discard_keeps_ignored.rs::changes_discard_all__names_what_the_changed_gitignore_no_longer_ignores`,
  `discard_keeps_ignored.rs::changes_discard_all__keeps_what_a_new_folder_ignores_by_itself`,
  `discard_keeps_ignored.rs::changes_discard_all__takes_what_leaves_the_index_with_the_reset`,
  `discard_keeps_ignored.rs::changes_discard_all__before_the_first_commit_keeps_the_ignored_files`,
  `discard_keeps_ignored.rs::changes_discard_all__with_the_bin_off_a_restore_that_fails_deletes_nothing`,
  `tests/discard_to_trash.rs::discard_all_bins_every_change_and_a_deleted_file_is_just_restored`,
  `app/e2e_tests/conflicts.rs::e2e_discard_all_during_a_merge_says_it_ends_the_merge`,
  `app/e2e_tests/changes.rs::e2e_discard_all_is_cancelled_by_default_and_keeps_changes`,
  `app/e2e_tests/changes.rs::e2e_discard_all_deletes_untracked_files_after_confirmation`,
  `tests/working_tree_preview.rs::the_question_of_discard_all_says_the_staged_change_of_an_assume_unchanged_file_goes`,
  `tests/discard_nested_repositories.rs::changes_discard_all__refuses_to_write_head_s_files_into_a_clone_staged_where_a_folder_was`,
  `tests/discard_nested_repositories.rs::changes_discard_all__says_it_unstaged_the_files_of_a_repository_it_kept`,
  `tests/discard_nested_repositories.rs::changes_discard_all__says_it_unstaged_the_files_of_a_repository_kept_before_the_first_commit`,
  `tests/discard_nested_repositories.rs::changes_discard_all__says_it_unstaged_when_the_rest_was_refused`,
  `tests/discard_nested_repositories.rs::changes_discard_all__discards_a_staged_change_of_a_file_tracked_beside_a_repository`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::changes_discard_all__ends_a_revert_of_several_commits`,
  `tests/read_before_discarding.rs::changes_discard_all__a_broken_branch_ref_is_refused_and_nothing_changes`,
  `tests/read_before_discarding.rs::changes_discard_all__a_branch_ref_that_cannot_be_read_is_refused_until_it_can`,
  `tests/read_before_discarding.rs::changes_discard_all__a_branch_lost_from_the_files_is_not_one_with_no_commit`,
  `tests/read_before_discarding.rs::changes_discard_all__a_branch_only_git_finds_is_read`,
  `tests/read_before_discarding.rs::changes_discard__a_worktree_whose_shared_folder_cannot_be_read_is_refused`,
  `tests/odd_names.rs::changes_discard_all__two_names_that_read_the_same_are_refused`,
  `tests/read_before_discarding.rs::changes_discard_all__before_the_first_commit_still_works`,
  `tests/read_before_discarding.rs::changes_discard_all__every_way_a_branch_is_kept_is_read`,
  `tests/head_reads.rs::whether_there_is_a_commit_is_asked_in_one_place`,
  `crates/ctrlgit-core/tests/saved_meanwhile.rs::changes_discard_all__keeps_a_file_saved_meanwhile`,
  `saved_meanwhile.rs::changes_discard_all__says_nothing_of_a_save_when_there_is_none`,
  `saved_meanwhile.rs::changes_discard_all__runs_no_clean_after_the_bin`,
  `crates/ctrlgit-core/tests/names_alike.rs::changes_discard_all__a_case_only_rename_is_one_file`,
  `crates/ctrlgit-core/tests/saved_meanwhile.rs::changes_discard_all__keeps_what_came_where_a_deleted_file_goes`.

Acceptance:

- [ ] `*.secret` added to `.gitignore` and not committed, with `keys.secret` on disk: *Discard all changes* takes the
      `.gitignore` back and leaves `keys.secret`, bin on or off.
- [ ] `.env` taken out of a committed `.gitignore`, with `.env` on disk and the bin off: the confirmation names it.
- [ ] After *Discard all changes...* and the confirmation, `git status --porcelain` is empty except for ignored files
      and repositories kept.
- [ ] During a merge the question names it and the button reads *Discard all and end the merge*; afterwards
      `MERGE_HEAD` is gone.
- [ ] With `ctrlgit.confirm.discardAll` off, the question is still asked during a cherry-pick.
- [ ] With a clean working tree the palette command is dimmed with *The working tree is clean*.
- [ ] With `d/` committed and replaced by a clone staged as a gitlink whose `x.txt` has a change, the confirmation
      says *This discard can't run as things are* naming `'d/'`, its button off; the clone's change stays.
- [ ] With the files of a broken repository staged and nothing else changed, the status says *Unstaged the files of
      '<folder>/'*, not *Nothing was discarded*, and they are no longer staged.
- [ ] A revert of two commits stopped on a conflict: *Discard all and end the revert* leaves no operation in progress.
- [ ] With `.git/refs/heads/main` empty, *Discard all changes* is refused naming the file and the commit to write in it,
      no file, index entry or bin changed; once written, it works. Before the first commit, on an orphan branch, with
      `HEAD` detached, with refs only in `packed-refs`, with reftable and in a linked worktree it runs.
- [ ] With a file named `HEAD` at the top of the repository, or a folder `head` on Windows, it goes to the end.

### `changes.stage-lines` — Stage or unstage selected lines and hunks

Stages (from an unstaged diff) or unstages (from a staged diff) only the lines selected, or one hunk, leaving the
rest where it is.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::apply_picked_lines(root, picked) -> AppResult<()>`, `picked` made by
  `PickedLines::of_lines(action, file, diff, lines)` or `PickedLines::of_hunk(action, file, diff, hunk)` with
  `LineAction::Stage` or `Unstage` (`crates/ctrlgit-core/src/ops/picked_lines.rs`); the diff comes from
  `ctrlgit_core::ops::read_shown_diff(root, source, file, encoding) -> AppResult<ShownDiff>` (`ops/diff.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/diffs.rs` (`change_picked_lines`, `picked_lines`), from
  `app/graph_tab.rs` (`DiffAction::StageSelectedLines`, `UnstageSelectedLines`, `StageHunk`, `UnstageHunk`); the
  selection in `inspector/diff_view.rs` (`DiffSelectionState`, `selection_menu`).
- **Entry points**: in the diff of an uncommitted file, select lines (drag, `Shift` + arrows, line numbers,
  `Ctrl + Click` for single lines); the diff header's **Stage (N)** / **Unstage (N)**; the selection's right-click
  menu **Stage Selected Lines (N)** / **Unstage Selected Lines (N)**; a hunk's stage and unstage buttons.
- **Offered when**: a working-tree diff is shown and lines are selected (N, the added and removed lines selected, is
  above 0).
- **Reads**: on the job's thread, the change of the file again in its own bytes (in process; `git diff --no-textconv`
  where the diff on screen is git's too). The lines picked are found in it: the same bytes at the same place of the
  version the action leaves alone (the file for a stage, `HEAD` for an unstage), which must be the blob the diff was read
  from; or, when only that one changed (a log that grows), at the same places of both versions. When the version the
  action changes is another, the changes there now must be those shown, in their order, less those done already; or all of
  them, and lines added since at the end of the file. So a second click of the same action on another block of changes,
  before the diff is read again, finds its own; where git then pairs equal lines in another way it is refused, and nothing
  is touched. So is a pick in the last block when a line added at the end is equal to one of it, and any pick to unstage
  or discard when the file that grew had no line break at its end.
- **Plan**: `git -c core.trustctime=false apply --whitespace=nowarn --no-ignore-whitespace --cached -`, the patch of
  `changes.selected-patch` on standard input.
- **Thread**: *background*, the repository's job queue.
- **Danger**: None.
- **Undo**: not by `undo.undo`; the opposite action takes it back.
- **After**: *Staged selected changes in <path>* / *Unstaged selected changes in <path>* (*Staged hunk in <path>*);
  the same diff is read again without those lines and closes when nothing is left.
- **Refuses**: with nothing changed and the diff read again, lines that are not there any more or that moved, and
  before the diff is read again a second click on the same block of changes, or a discard and then a stage: *Nothing was
  staged: '<path>' changed since its changes were read. They are shown again: choose the lines again.*; one of the two
  lines of a symbolic link: *Nothing was staged: '<path>' is a symbolic link, which leads to one place: choose the whole hunk.*
  An unstage with a branch that can't be read is refused as `changes.unstage`.
  The buttons and the menu entries of the whole diff are off, with the reason, when it shows what the file's `textconv`
  program makes of it, when the encoding picked for it moves the lines (UTF-16), and for a file that became a link or a
  link that became a file. *"No valid changes selected to stage"* / *"… to unstage"*; git's error as *Stage selected
  failed: …*.
- **Uses**: `changes.selected-patch`, `diff.show`.
- **Tested by**: `crates/ctrlgit-core/tests/read_before_discarding.rs::changes_unstage__lines_with_a_broken_branch_ref_are_refused`,
  `crates/ctrlgit-core/tests/lines_like_git.rs::changes_stage_lines__generated_choices_give_what_git_gives`
  (generated files, choices, names and settings against `git add -p`, `reset -p` and `checkout -p`),
  `crates/ctrlgit-core/tests/lines_keep_their_bytes.rs::changes_stage_lines__a_file_not_utf8_keeps_its_bytes`,
  `lines_keep_their_bytes.rs::changes_stage_lines__a_last_line_without_newline_is_not_joined`,
  `lines_keep_their_bytes.rs::changes_stage_lines__a_new_script_keeps_its_permission`,
  `lines_keep_their_bytes.rs::changes_stage_lines__a_name_like_a_pattern_names_one_file`,
  `lines_keep_their_bytes.rs::changes_stage_lines__a_file_changed_since_the_diff_was_drawn_is_refused`,
  `lines_keep_their_bytes.rs::changes_stage_lines__two_quick_clicks_both_work`,
  `lines_keep_their_bytes.rs::changes_stage_lines__the_lines_of_a_copy_are_its_own`,
  `crates/ctrlgit-core/tests/patches_keep_their_bytes.rs::a_patch_is_made_in_one_place`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::changes_stage_lines__e2e_a_file_not_utf8_keeps_its_bytes`,
  `app/e2e_tests/diffs.rs::changes_stage_lines__e2e_off_with_the_reason_when_the_diff_is_converted`,
  `app/e2e_tests/diffs.rs::changes_stage_lines__e2e_side_by_side_a_line_goes_in_its_row`,
  `tests/ops_workflows_e2e.rs::a_selected_row_of_a_modification_is_staged_unstaged_or_discarded_in_its_place`,
  `tests/ops_workflows_e2e.rs::some_lines_of_new_and_deleted_files_are_staged_unstaged_and_discarded`,
  `tests/ops_workflows_e2e.rs::stage_and_unstage_individual_hunk_workflow`,
  `app/e2e_tests/diffs.rs::e2e_diff_view_selects_text_searches_it_and_stages_the_selected_lines`,
  `app/e2e_tests/diffs.rs::e2e_diff_banner_stage_and_unstage_hunk_buttons`,
  `src/ops/tests.rs::test_live_selected_patch_operations_crlf`.

Acceptance:

- [ ] In a Latin-1 file with two changes, staging the hunk with `é` gives an index with the byte `E9`, whether the diff
      is read as UTF-8 or as `windows-1252`.
- [ ] Selecting the first of two modified lines and staging gives an index with the new first line followed by the
      old second one.
- [ ] Side by side, with a line added above two modified ones, staging the row of the first gives an index with the new
      first line followed by the old second one.
- [ ] Staging one line of a new untracked file stages the file with that line only; of a script, with mode `100755`.
- [ ] Of a file that ended in `requests` with no line break, `+pandas` staged alone gives `requests` and `pandas` on two
      lines.
- [ ] A CRLF file keeps `\r\n` and trailing whitespace on the lines staged, with `apply.whitespace=fix` too.
- [ ] With `x[1].txt` and `x1.txt` both changed, *Stage Hunk* on the first stages nothing of the second.
- [ ] Unstaging selected lines from a staged diff runs `git apply --cached` with the patch that takes them back.
- [ ] A file saved by an editor after its diff was drawn, with another line where the one picked was: nothing is staged,
      and the diff shows the file as it is.
- [ ] With no change line selected, the menu entries are disabled.

### `changes.discard-lines` — Discard selected lines or a hunk

Throws away only the selected lines (or one hunk) of the working-tree file.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::apply_picked_lines(root, picked) -> AppResult<()>` with `LineAction::Discard`
  (`ops/picked_lines.rs`), as `changes.stage-lines`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/diffs.rs` (`change_picked_lines`), from `app/graph_tab.rs`
  (`DiffAction::DiscardSelectedLines`, `DiscardHunk`), `app.rs` `request_destructive`, `app/prompt_modal.rs`
  `run_destructive` (`DestructiveAction::DiscardSelectedLines`, `DiscardHunk`).
- **Entry points**: the diff header's **Discard (N)**; the selection's menu **Discard Selected Lines (N)...**; a hunk's
  discard button.
- **Offered when**: an unstaged diff is shown with lines selected.
- **Asks**: *Discard Selected Lines*: *"Discard the selected lines in <path>? These changes will be lost. This cannot
  be undone."*, button *Discard selected lines*; *Discard Hunk*: *"Discard this change block in <path>? …"*.
- **Reads**: once confirmed, the change again, as `changes.stage-lines`: the lines are looked for at their place in the
  index.
- **Plan**: `git -c core.trustctime=false apply --whitespace=nowarn --no-ignore-whitespace -`, with the patch that takes
  the lines back. In a file of `\n` with `core.autocrlf=true` git writes the whole file with `\r\n`, as `git checkout -p`.
- **Thread**: *background*, the repository's job queue.
- **Danger**: Destructive, because the lines are lost and not moved to the bin; `ctrlgit.confirm.discardSelectedLines`.
- **Undo**: none.
- **After**: *Discarded selected changes in <path>* / *Discarded hunk in <path>*; the diff is read again.
- **Refuses**: as `changes.stage-lines` (*Nothing was discarded: '<path>' changed since its changes were read. …*); when
  git fails once it has begun to write the file (a filter that fails, a full disk): *Nothing was discarded, and every
  file is as it was. <git's error>* (`ops::held_files`); *"No valid changes selected to discard"*; a submodule's or
  embedded repository's commit line: *"Nothing was discarded: '<path>' is a repository recorded at a commit (a
  submodule, or an embedded repository), and its change is the commit it is at, not lines. …"*; git's error as *Discard
  selected failed: …*.
- **Settings**: `ctrlgit.confirm.discardSelectedLines`.
- **Uses**: `changes.selected-patch`.
- **Tested by**: `ctrlgit-core/tests/held_files.rs::changes_discard_hunk__a_failed_filter_keeps_the_file`,
  `tests/lines_keep_their_bytes.rs::changes_discard_lines__takes_the_one_clicked_of_the_equal_ones`,
  `tests/lines_keep_their_bytes.rs::changes_discard_lines__what_was_not_shown_is_never_discarded`,
  `tests/lines_keep_their_bytes.rs::changes_discard_lines__another_action_since_is_refused`,
  `tests/lines_keep_their_bytes.rs::changes_discard_lines__a_block_taken_away_above_is_refused`,
  `tests/lines_keep_their_bytes.rs::changes_discard_lines__a_section_in_the_place_of_another_is_refused`,
  `tests/lines_keep_their_bytes.rs::changes_discard_lines__a_new_file_staged_since_is_not_deleted`,
  `tests/lines_keep_their_bytes.rs::changes_discard_lines__a_line_does_not_go_past_a_row_shown_unchanged`,
  `tests/permissions_kept.rs::changes_discard_lines__the_file_keeps_its_permissions`,
  `ctrlgit-ui/src/app/e2e_tests/diffs.rs::changes_discard_lines__e2e_a_file_changed_since_is_refused_and_shown_again`,
  `tests/ops_workflows_e2e.rs::a_selected_row_of_a_modification_is_staged_unstaged_or_discarded_in_its_place`,
  `tests/ops_workflows_e2e.rs::lines_that_look_like_file_headers_are_staged_and_discarded_like_the_others`,
  `src/ops/tests.rs::test_build_selected_patch_discard_partial`,
  `src/ops/tests.rs::test_live_selected_patch_operations`.

Acceptance:

- [ ] Discarding one added line of three removes that line from the file and leaves the two others.
- [ ] Of four equal blocks changed alike, below lines added above them, the hunk clicked is the one discarded.
- [ ] The file saved with another line while the question is open: nothing goes, and the diff shows that line.
- [ ] A file with permissions `0600` still has them after a discard of one of its lines.
- [ ] The question says *This cannot be undone.* whatever `ctrlgit.discard.moveToTrash` says.
- [ ] With `ctrlgit.confirm.discardSelectedLines` off, the lines go at once.
- [ ] A discard of a gitlink's `Subproject commit` lines is refused with *Nothing was discarded: '<path>' is a
      repository recorded at a commit*.

### `changes.selected-patch` — Patch of selected lines

The patch `git apply` takes to stage, unstage or discard exactly the lines selected in a diff.

- **Kind**: Derivation
- **Function**: private to `ctrlgit_core::ops::apply_picked_lines`: `patch_of(diff, path, lines, orders, action, mode_of_new)
  -> Option<Vec<u8>>` (`crates/ctrlgit-core/src/ops/picked_lines.rs`), from the change read again in the file's bytes,
  never from the text shown.
- **Implemented in**: `crates/ctrlgit-core/src/ops/picked_lines.rs`; every `git apply` of a patch CtrlGit makes has the
  options of its `own_apply`.
- **Tested by**: `src/ops/tests.rs::test_build_selected_patch_stage_partial`,
  `src/ops/tests.rs::test_build_selected_patch_crlf_preserves_line_endings`,
  `src/ops/tests.rs::test_build_selected_patch_empty_or_context_only`,
  `src/ops/tests.rs::test_build_selected_patch_new_file`,
  `src/ops/tests.rs::paths_git_would_quote_are_quoted_in_patch_headers`,
  `tests/patches_keep_their_bytes.rs::every_git_apply_of_ctrlgit_has_the_common_options`,
  `tests/lines_keep_their_bytes.rs::changes_stage_lines__a_line_goes_in_the_row_it_is_seen_in`,
  `tests/lines_keep_their_bytes.rs::changes_stage_lines__a_hidden_change_keeps_its_row`,
  `tests/ops_workflows_e2e.rs::lines_of_a_file_with_a_tab_in_its_name_are_staged`.

Rules of the result:

- Inputs: the change of one file as git writes it, the selected lines as `(hunk index, line index)` pairs (a `\ No
  newline at end of file` line takes no index), and the action `Stage`, `Unstage` or `Discard`.
- No selection, or a selection of context lines only, gives `None`.
- The patch is always applied forward: for an unstage or a discard it is the one that takes the change back (an added
  line of the diff is a removed one of the patch).
- What is picked of a run of removed lines and the added lines after it lands where its row is. Side by side, the rows
  are the ones on screen (`PickedLines::shown_side_by_side`), a change of whitespace hidden included; in the unified view
  each changed line pairs with the one that looks like it (`inline_diff::inline_block_diff`, in order past 20,000
  characters), between the lines shown unchanged (`PickedLines::shown_unified`).
- An unselected line that is in the version changed (a removed one when staging, an added one otherwise) stays as
  context; the other unselected ones are left out.
- The header is git's: `diff --git`, and the mode of a file the patch creates or deletes. A file is created or deleted
  only when every line of it is selected on the side that goes; otherwise the patch changes it. A mode changed along with
  the lines is not in the patch: it is staged with the whole file.
- Each hunk starts where the lines are in the version changed, after the hunks before it: git looks there first, and
  takes no block that looks like it. Hunks with no selected change are left out.
- Lines keep their bytes: a `\r` before `\n`, trailing whitespace, bytes that are not UTF-8. A last line with no line
  break that is not the last any more takes one, `\r\n` where the lines around it end so. Paths with a tab, newline,
  control character, `"` or `\` are written C-quoted (`"a/a\tb.txt"`), and a tab ends each path.

Examples:

- Hunk `@@ -1,2 +1,2 @@` with `-old1`, `-old2`, `+new1`, `+new2`; `-old1` and `+new1` selected (the first row of the
  side-by-side view), Stage → `@@ -1,2 +1,2 @@`, `-old1`, `+new1`, ` old2`: the index gets `new1` then `old2`.
- Same hunk, only `+new1` selected, Stage → `@@ -1,2 +1,3 @@`, ` old1`, `+new1`, ` old2`.
- Same hunk, `-old1` and `+new1` selected, Discard → `@@ -1,2 +1,2 @@`, `+old1`, `-new1`, ` new2`: the file becomes
  `old1`, `new2`.
- `-one`, `-two`, `+a comment`, `+one more`, `+two more`; `-one` and `+one more` selected (one row), Stage → `one more`
  then `two`, not `two` then `one more`.
- Nothing but context selected → `None`, and the status says *No valid changes selected to stage*.

Acceptance:

- [ ] For the diff `@@ -1,2 +1,2 @@ / -a / -b / +A / +B`, selecting `+A` and `-a` in Stage mode gives
      `@@ -1,2 +1,2 @@ / -a / +A /  b`.
- [ ] Selecting only context lines returns `None`.
- [ ] A selected line ending in `\r` keeps it in the patch.
- [ ] A file named `a\tb.txt` gets `--- "a/a\tb.txt"` and `+++ "b/a\tb.txt"`.

### `changes.restore-file` — Restore a file as a commit or a branch has it

Brings one file back as a commit, its parent, a branch or a tag has it, staged and ready to commit, as
`git checkout <rev> -- <file>` does; the rest of the working tree is not touched.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::restore_file_known(root, rev, path, remove_if_absent, known) ->
  AppResult<FileRestored>` (`restore_file_reporting`, `restore_file_from`), with `ops::uncommitted_paths` and `ops::marked_paths` for the
  question (`crates/ctrlgit-core/src/ops/restore.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/restore_file.rs`: `restore_file_version`, `restore_commit_file`,
  `take_file_from_branch`, `take_file_pick_items`, `shown_file_version`, `shown_file_path`; the pick answered in
  `handle_palette_pick` (`PickKind::TakeFileFrom`); `app/prompt_modal.rs` `run_destructive`
  (`DestructiveAction::RestoreFile`).
- **Entry points**: a commit's file: **Restore This Version**, **Restore Version Before This Commit** (*Remove File, as
  Before This Commit* for a file it added); a commit of a file's History: **Restore This Version** (*Restore This
  Version as 'old.txt'* before a rename); a file of Changes or of the Files explorer: **Take File from Branch…**; the
  command palette. (Compare's *Restore as in '<side>'* and *Restore Folder as in '<side>' (N files)* use
  `ops::restore_files_from`, always asked: `compare.show`.)
- **Commands**: `PaletteCommand::TakeFileFromBranch` (*File: Take File Shown from Branch…*),
  `PaletteCommand::RestoreShownVersion` (*File: Restore Version Shown…*).
- **Offered when**: Take File: a file is shown and another branch or tag exists; Restore Version Shown: a file of a
  commit (not of a stash, not deleted by it) or a commit of a file's history is shown.
- **Asks**: Take File: the branch or tag, a second step of the palette (*Take '<path>' from*: local and remote branches
  but the one checked out, then tags). Then *Restore File*, only when the file has work no commit holds (changed,
  staged, untracked or ignored, or a folder or file in its way) or is marked Skip Worktree / Assume Unchanged:
  *"Bring '<path>' back as <rev> has it? Its uncommitted changes, staged and unstaged, are replaced. …"*, button
  *Restore file*. What else goes is named (*It also replaces 'dir/a.txt/notes.md', which no commit holds.*): what is in a
  folder that stands where the file goes, its files marked Skip Worktree or Assume Unchanged too, or a file where a folder
  goes, marked so or not; so also in the question of Compare's restores of several files.
- **Reads**: on a thread, before deciding: `uncommitted_paths` (git is asked at the click) and `marked_paths`, which on a
  disk that ignores case look at the file under its other names too, the disk's and the index's (`Readme.txt` of an old
  commit is `readme.txt` now); then
  `git ls-tree` for the path at `rev` and the guard's plan.
- **Plan**: `git restore --no-recurse-submodules --source=<rev> --staged --worktree -- :(literal)<path>`; with the bin
  on, what it replaces goes to the bin first.
- **Thread**: *background*: the read through `read_then`, the restore on the repository's job queue.
- **Danger**: Confirm, because uncommitted work of that file is replaced; `ctrlgit.confirm.discardFiles`; a file
  without such work is restored at once (what it was is in the history).
- **Undo**: none by `undo.undo`; the replaced version is in the bin with `ctrlgit.discard.moveToTrash`.
- **After**: *Restored '<path>' as <short> has it* (*Removed '<path>', as <short> has no such file*), with *(what was
  replaced is in the Recycle Bin)* when the bin took it; the file is staged.
- **Refuses**: palette *"Open a file first"*, *"No other branch or tag"*, *"Open a file of a commit, or a commit of a
  file's history, first"*; *"There is no other branch or tag to take the file from"*; *"'<path>' is in conflict:
  resolve it, or abort the operation in progress, before restoring it."*; *"'<path>' is a folder in '<rev>', not a
  file."*; *"'<path>' is a submodule in '<rev>': update the submodule instead."*; *"'<rev>' has no file '<path>'."*;
  a Skip Worktree file git would leave, and a folder holding a repository where the file goes, refused before anything
  is touched (*Nothing was restored…*); work no commit holds that neither the read nor the question knew of, a file saved
  while the restore waited behind another action: *Nothing was restored: 'a.txt' has uncommitted changes now, made since
  you asked. Look at it, then restore again.* (one saved while the bin takes the file is left as saved, and said); *Remove
  File* where a folder has that name now: *'config' is a folder now, not the file '<rev>' lacks: nothing was removed.*;
  *Restore of '<path>' failed: …*. With the bin on, where it may refuse (Windows' Recycle Bin; the Trash of macOS and Linux never does), the question first reads what the bin would take (the guard's read, `ops::working_tree_preview`, from `prompt_modal::guarded_action`; a read that fails keeps the button off too, *Could not check what the restore would do*) and, when the bin would not keep it (a drive without a bin, *Remove files immediately*, *NoRecycleFiles*, or the bin's size), says why and turns *Restore file* off (Compare's restores too).
- **Settings**: `ctrlgit.confirm.discardFiles`, `ctrlgit.discard.moveToTrash`.
- **Uses**: `history.file-history`, `compare.show`, `app.command-palette`.
- **Tested by**: `tests/restore_file.rs::a_restored_file_is_staged_and_written_as_git_checkout_leaves_it`,
  `tests/restore_file.rs::a_path_the_revision_lacks_is_refused_unless_removing_it_is_asked`,
  `tests/odd_names.rs::changes_restore_file__a_name_holding_the_replacement_character_comes_back_once_deleted`,
  `tests/restore_file.rs::a_file_in_conflict_is_refused_and_left_as_it_is`,
  `app/e2e_tests/restore.rs::e2e_a_file_of_changes_is_taken_from_another_branch`,
  `app/e2e_tests/restore.rs::e2e_restoring_a_file_with_uncommitted_changes_asks_first`,
  `app/e2e_tests/restore.rs::e2e_restoring_a_file_marked_skip_worktree_or_assume_unchanged_asks_first`,
  `tests/bin_read.rs::changes_restore_file__the_bin_read_says_its_refusal_before_the_restore`,
  `app/e2e_tests/bin_refusals.rs::changes_restore_file__e2e_a_bin_that_would_not_keep_the_file_is_said_before_the_click`,
  `crates/ctrlgit-core/tests/branch_ops.rs::changes_restore_file__take_file_from_a_branch_beside_a_tag_of_its_name_takes_the_branchs`,
  `tests/halfway.rs::changes_restore_file__one_that_stops_names_the_files_already_replaced`,
  `crates/ctrlgit-core/tests/saved_meanwhile.rs::changes_restore_file__refuses_over_a_save_nobody_asked_about`,
  `saved_meanwhile.rs::changes_restore_file__names_a_marked_file_in_the_folder_it_replaces`,
  `saved_meanwhile.rs::changes_restore_file__remove_leaves_a_folder_that_has_its_name_now`,
  `app/e2e_tests/restore.rs::changes_restore_file__e2e_a_folder_restored_names_what_stands_where_a_file_goes`,
  `app/e2e_tests/restore.rs::changes_restore_file__e2e_a_file_saved_while_the_restore_waits_is_kept`,
  `crates/ctrlgit-core/tests/names_alike.rs::changes_restore_file__a_name_of_another_case_asks_about_the_file_it_replaces`,
  `names_alike.rs::changes_restore_file__both_names_of_a_case_only_rename_leave_the_file`,
  `names_alike.rs::changes_restore_file__a_file_of_another_case_where_the_folder_goes_is_asked_about`,
  `saved_meanwhile.rs::changes_restore_file__keeps_what_came_where_a_deleted_file_goes`.

Acceptance:

- [ ] *Restore This Version* of a clean `a.txt` at `1a2b3c4` runs `git restore --no-recurse-submodules
      --source=1a2b3c4… --staged --worktree -- :(literal)a.txt` without a question and leaves `a.txt` staged.
- [ ] Restoring a file with unstaged changes asks first; Cancel leaves it as it was.
- [ ] *Take File from Branch…* lists every branch but the one checked out, then the tags; a branch without the file
      is refused with *'feature' has no file 'a.txt'.*
- [ ] *Remove File, as Before This Commit* on a file the commit added removes it and says *Removed 'a.txt', as
      <short> has no such file*.
- [ ] A file in conflict is refused with *'a.txt' is in conflict: resolve it, or abort the operation in progress,
      before restoring it.*
- [ ] With nothing shown, *File: Take File Shown from Branch…* is dimmed with *Open a file first*.
- [ ] *Take File from Branch…* `b`, beside a tag `b`, writes the branch's version.

### `changes.mark-locally-ignored` — Mark a file assume-unchanged or skip-worktree

Tells git to leave a tracked file's local changes alone on this machine, or to look at them again.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::set_assume_unchanged(root, paths, assume) -> AppResult<()>`,
  `ctrlgit_core::ops::set_skip_worktree(root, paths, skip) -> AppResult<()>` (`ops/index.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/mod.rs` `render_local_ignore_menu`;
  `crates/ctrlgit-ui/src/app/graph_tab.rs` (`InspectorAction::SetAssumeUnchanged`, `SetSkipWorktree`); ✕ on a row of
  Locally Ignored Files (*Restore normal tracking*).
- **Entry points**: a file's right-click menu, *Local Ignore (update-index)* → *Assume Unchanged (--assume-unchanged)*,
  *Stop Assuming Unchanged (--no-assume-unchanged)*, *Skip Worktree (--skip-worktree)*, *Stop Skipping Worktree
  (--no-skip-worktree)*; with several files selected and the click on one of them, the submenu is *Local Ignore: N
  Files* and acts on the whole selection (interface review 0.33, B6); ✕ in **Locally Ignored Files**.
- **Offered when**: the entry matching the files' current mark: *Stop …* when every one of them has it. Only the files
  of the index count: an untracked file (Unstaged `?`) or a deletion staged (Staged `D`) is left out of the selection
  and of its count (git refuses the whole `update-index` for one, marking none; targeted review of 0.33, minor 28);
  on such a file alone the submenu is not shown.
- **Plan**: `git update-index --assume-unchanged -- <path>` (`--no-assume-unchanged`, `--skip-worktree`,
  `--no-skip-worktree`).
- **Thread**: *background*, the repository's job queue.
- **Danger**: None: no content changes.
- **Undo**: the opposite entry.
- **After**: *Assumed unchanged N file(s)*, *Skipped worktree on N file(s)*, *Restored tracking for N file(s)*;
  *Failed to update index: …* on an error.
- **Uses**: `changes.show`, `changes.manage-locally-ignored`.
- **Tested by**: `tests/discard_invariants.rs::the_apps_list_of_files_marked_assume_unchanged_is_gits`,
  `tests/sparse_locally_ignored.rs::a_sparse_checkout_s_files_are_not_locally_ignored`,
  `app/e2e_tests/changes.rs::e2e_locally_ignored_files_fit_the_inspector_and_draw_only_the_rows_in_view`,
  `changes.rs::changes_mark_locally_ignored__local_ignore_acts_on_the_whole_selection`,
  `changes.rs::changes_mark_locally_ignored__a_new_file_in_the_selection_is_left_out`.

Acceptance:

- [ ] With `f1.txt` and `f2.txt` selected, *Local Ignore: 2 Files* → *Assume Unchanged (--assume-unchanged)* marks both
      and leaves `f3.txt` alone.
- [ ] With `f1.txt`, `f2.txt` and the new `new.txt` selected, the submenu is *Local Ignore: 2 Files* and marks the two;
      on `new.txt` alone there is no *Local Ignore*.
- [ ] *Assume Unchanged (--assume-unchanged)* on `config.json` runs `git update-index --assume-unchanged --
      config.json`, and the file leaves Unstaged and appears in **Locally Ignored Files** with *assumed*.
- [ ] ✕ on that row runs `git update-index --no-assume-unchanged -- config.json`.
- [ ] A file marked skip-worktree shows *skipped*.

### `changes.manage-locally-ignored` — Locally Ignored Files dialog

Lists every file marked assume-unchanged or skip-worktree, with a filter and a way to track each one again.

- **Kind**: View
- **Function**: `PromptModal::LocallyIgnoredFiles` (`crates/ctrlgit-ui/src/app/prompt_modal.rs`), filled by
  `ctrlgit_core::ops::list_locally_ignored_files(root) -> AppResult<Vec<LocalIgnoredFile>>`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs` (`PaletteCommand::ManageLocallyIgnored`, `read_then`).
- **Entry points**: the command palette.
- **Commands**: `PaletteCommand::ManageLocallyIgnored` (*Git: Manage Locally Ignored Files (Assume-Unchanged /
  Skip-Worktree)…*).
- **Offered when**: a repository is open.
- **Reads**: the index in process, or `git ls-files -v -z` (`h` assume-unchanged, `S` skip-worktree, `s` both); in a
  sparse checkout the skip-worktree files git manages are left out.
- **Thread**: *background* read (`read_then`); the dialog opens when it arrives.
- **Danger**: None.
- **Undo**: not applicable.
- **After**: rows with *[ASSUMED]* or *[SKIPPED]* and **Track File**; **Restore All Files** clears both kinds (as
  `changes.clear-locally-ignored`); *"No files are currently marked as assume-unchanged or skip-worktree."* when empty.
- **Uses**: `changes.mark-locally-ignored`, `changes.clear-locally-ignored`.
- **Tested by**: `app/e2e_tests/branches.rs::e2e_locally_ignored_files_stay_inside_the_inspector`,
  `app/e2e_tests/layout.rs::e2e_the_sidebar_and_the_ignored_files_dialog_keep_their_buttons_clear_of_the_scroll_bar`.

Acceptance:

- [ ] With `a.txt` assumed and `b.txt` skipped, the dialog lists `[ASSUMED] a.txt` and `[SKIPPED] b.txt`.
- [ ] Typing `b` in *Filter* leaves only `b.txt`.
- [ ] **Track File** on `a.txt` runs `git update-index --no-assume-unchanged -- a.txt` and closes the dialog.
- [ ] With nothing marked the dialog says *No files are currently marked as assume-unchanged or skip-worktree.*

### `changes.clear-locally-ignored` — Clear every assume-unchanged or skip-worktree mark

Takes the mark off every file at once, so git looks at their local changes again.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::clear_all_assume_unchanged(root) -> AppResult<usize>`,
  `ctrlgit_core::ops::clear_all_skip_worktree(root) -> AppResult<usize>` (`ops/index.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs` (`PaletteCommand::ClearAssumeUnchanged`,
  `ClearSkipWorktree`); `app/graph_tab.rs` (`InspectorAction::ClearAllLocallyIgnored`); the dialog's **Restore All
  Files**.
- **Entry points**: **Restore all** in the Locally Ignored Files header (both kinds); **Restore All Files** in the
  dialog; the command palette (one kind each).
- **Commands**: `PaletteCommand::ClearAssumeUnchanged` (*Git: Clear All Assume-Unchanged Files*),
  `PaletteCommand::ClearSkipWorktree` (*Git: Clear All Skip-Worktree Files*).
- **Offered when**: a repository is open.
- **Reads**: `list_locally_ignored_files`, as `changes.manage-locally-ignored`.
- **Plan**: `git update-index --no-assume-unchanged -- <path>…` / `git update-index --no-skip-worktree -- <path>…`,
  batched; nothing when no file is marked.
- **Thread**: *background*, the repository's job queue.
- **Danger**: None: no content changes.
- **Undo**: none; each file can be marked again.
- **After**: *Cleared N assume-unchanged file(s)*, *Cleared N skip-worktree file(s)*, or *Restored tracking for N
  assume-unchanged and M skip-worktree file(s)*; *Failed to clear assume-unchanged files: …*.
- **Uses**: `changes.manage-locally-ignored`, `large-repo.sparse-folders`.
- **Tested by**: *none* for the palette commands;
  `tests/sparse_locally_ignored.rs::a_sparse_checkout_s_files_are_not_locally_ignored` covers the list they read.
- **Differs**: the two palette commands have no `unavailable` rule (`PaletteCommand::unavailable`,
  `modals/command_palette.rs:923`, has no arm for them, and `PaletteContext` holds no count of marked files): with no
  file marked they are listed as runnable and run a job that says *Cleared 0 assume-unchanged file(s)*
  (feature-completeness, section 1).

Acceptance:

- [ ] With 2 files assumed, *Git: Clear All Assume-Unchanged Files* says *Cleared 2 assume-unchanged file(s)* and
      both are back in Unstaged if changed.
- [ ] **Restore all** clears both kinds and says *Restored tracking for 2 assume-unchanged and 1 skip-worktree
      file(s)*.
- [ ] In a sparse checkout the skip-worktree entries git set for the folders left out are not cleared.

### `changes.add-to-gitignore` — Add a file, extension or folder to .gitignore

Keeps a file, every file of its extension, or a folder out of the repository's changes by appending a pattern to the
`.gitignore` at the top of the working tree.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::add_to_gitignore(root, pattern) -> AppResult<()>`,
  `ctrlgit_core::ops::add_patterns_to_gitignore(root, patterns) -> AppResult<()>`, patterns from
  `GitignoreOptions::for_path` and `gitignore_path_pattern` (`crates/ctrlgit-core/src/ops/gitignore.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/mod.rs` `render_gitignore_menu`, `inspector/file_tree.rs` (a
  folder), `app/graph_tab.rs` (`InspectorAction::AddToGitignore`, `AddToGitignoreMultiple`), `app/nested_repos.rs`.
- **Entry points**: a file's right-click menu, *Add to .gitignore* → *File '/src/a.log'*, *All '*.log' Files*,
  *Directory '/src/'*, *Top Directory '/target/'*; *Add N Selected Files* for a selection; a folder's menu in the tree;
  a nested repository's row.
- **Plan**: no git: reads `.gitignore`, appends each pattern not already on a line, writes it back (created if
  missing; CRLF kept when the file uses it). One the sparse checkout left out of the disk (`git ls-files -v`, only when it
  is not there) is started from its version in the index. One that is a link is refused, with nothing written: git does
  not follow it.
- **Thread**: *background*, the repository's job queue.
- **Danger**: None.
- **Undo**: none; edit `.gitignore`.
- **After**: *Added '<pattern>' to .gitignore* / *Added N pattern(s) to .gitignore*; the refresh drops the matching
  untracked files from Unstaged; *Failed to update .gitignore: …*.
- **Tested by**: `app/e2e_tests/changes.rs::e2e_add_untracked_file_to_gitignore_from_context_menu`,
  `app/e2e_tests/changes.rs::e2e_add_extension_and_directory_to_gitignore`,
  `src/ops/tests.rs::gitignore_patterns_name_one_file_literally`,
  `src/ops/tests.rs::test_add_to_gitignore_creates_and_appends`,
  `src/ops/tests.rs::test_gitignore_options_for_various_paths`,
  `crates/ctrlgit-core/tests/small_losses.rs::changes_add_to_gitignore__keeps_the_lines_of_one_the_sparse_checkout_left_out`,
  `crates/ctrlgit-core/tests/state_files.rs::changes_add_to_gitignore__a_gitignore_that_is_a_link_is_refused`.

Acceptance:

- [ ] *File* on `pages/[id].tsx` appends `/pages/\[id\].tsx`, which matches that file only.
- [ ] Adding a pattern already present leaves `.gitignore` unchanged.
- [ ] A `.gitignore` with CRLF line endings gets the new line with `\r\n`.
- [ ] *All '*.log' Files* hides every untracked `.log` file from Unstaged after the refresh.
- [ ] With a `.gitignore` that is a link, the file it leads to stays as it is, and the status bar says why.

### `changes.refresh-git-view` — Repair Git's file status

Rewrites the index from the files, without git's untracked cache and file system monitor, when `git status` lists
files that are gone or misses new ones; for CtrlGit and for git in a terminal.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::refresh_git_view(root) -> AppResult<String>`
  (`crates/ctrlgit-core/src/ops/git_view.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/git_view.rs`: `refresh_git_view`, `render_git_view_note`; the
  *Repository* menu (`app/top_bar.rs`).
- **Entry points**: the note above the graph **Git's view of the working tree is out of date** with **Repair Git's File
  Status** and **Dismiss**; **Repair Git's File Status** in the *Repository* menu, in the maintenance group beside
  *Large Repository Settings…* (it was *Refresh Git's View*, beside F5's *Refresh*: interface review 0.33, A6); the
  command palette.
- **Commands**: `PaletteCommand::RefreshGitView` (*Git: Repair Git's File Status (git status without its caches)*).
- **Offered when**: always with a repository open; the note when the refresh found `git status` out of date
  (`WorkingState::git_view_out_of_date`, with a sparse index).
- **Plan**: `git -c core.fsmonitor=false -c core.untrackedCache=false status --porcelain` with
  `GIT_OPTIONAL_LOCKS=1`, so the index is written; then, with in-process reads on, the status read in process, by git
  and in process again to judge.
- **Thread**: *background*, the repository's job queue.
- **Danger**: None; the configuration is not changed.
- **Undo**: not applicable.
- **After**: *Git's view of the working tree is up to date: git status sees the files as they are*; the note goes.
- **Refuses**: *"Could not refresh Git's View of the working tree: git status still disagrees with the files: another
  git may be writing the index (.git/index.lock). Try again once it is done."*
- **Uses**: `repo.refresh`, `large-repo.performance-report`.
- **Tested by**: `tests/refresh_git_view.rs::refresh_git_view_repairs_a_stale_untracked_cache`,
  `tests/refresh_git_view.rs::refresh_git_view_repairs_a_change_the_monitor_missed_for_git_in_a_terminal`,
  `tests/refresh_git_view.rs::refresh_git_view_clears_the_verdict_on_gits_view`,
  `app/e2e_tests/palette.rs::e2e_the_palette_refreshes_gits_view_for_git_in_a_terminal`,
  `app/e2e_tests/changes.rs::e2e_repository_health_refreshes_gits_view`,
  `app/e2e_tests/palette.rs::e2e_the_palette_turns_on_neither_the_untracked_cache_nor_the_monitor`.

Acceptance:

- [ ] After a folder's mtime is put back over a deleted untracked file, *Git: Repair Git's File Status (git status
      without its caches)* makes `git status --porcelain` stop listing it.
- [ ] It runs `git -c core.fsmonitor=false -c core.untrackedCache=false status --porcelain` and leaves
      `core.untrackedCache` and `core.fsmonitor` as they were.
- [ ] The status says *Git's view of the working tree is up to date: git status sees the files as they are*.
- [ ] **Dismiss** hides the note until the refresh finds git out of date again.
