# Patches and archives

Moving changes in and out of a repository as files: applying a patch file (`git apply`, or `git am` for a commit
exported with `git format-patch`) after testing it, exporting a commit, a merge or a stash as a patch, exporting the
working changes as a patch, and exporting a commit, branch or tag as a `.zip` or `.tar.gz` archive (`git archive`). The
guide describes patches in [Patch Files](../../USER_GUIDE.md#patch-files); the export of a stash is `stash.export-patch`.
The guide never mentions the archive export: `patch.export-archive` describes it from the code only.

### `patch.apply` — Apply a patch from a file

Applies a patch file to the working tree (`git apply`), optionally staging it or with a 3-way merge as a fallback, or
commits it with its author and message (`git am`).

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::apply_patch(root, patch_path, three_way, index) -> AppResult<String>` and
  `ctrlgit_core::ops::am_patch(root, patch_path, three_way) -> AppResult<String>` (the message said).
- **Implemented in**: `CtrlGitApp::open_apply_patch_prompt` (`crates/ctrlgit-ui/src/app.rs`), `PromptModal::ApplyPatch`
  (`app/prompt_modal.rs`).
- **Entry points**: the WIP row's menu *Apply Patch from File...*; the command palette.
- **Commands**: `PaletteCommand::ApplyPatch`
- **Offered when**: a repository is open.
- **Asks**: **Apply Patch from File**: *Patch file path:* (empty, **Browse...**), *Application Mode:* with "Apply to
  the Working Tree (git apply)" (the default) or "Apply as Commit (git am)", *3-Way Merge fallback (--3way)* (on), *Stage
  changes into index (--index)* (off, for `git apply` only), **Test Patch Cleanliness (apply --check)**
  (`patch.check`); **Apply Patch**.
- **Reads**: for `git am`, the first 1 KB of the file (a plain diff is refused) and `git diff --cached --name-only
  --no-ext-diff --no-relative` (staged changes are refused); before the 3-way fallback, whether the patch applies in
  reverse (`git apply --reverse --check`).
- **Plan**:
  - to the working tree: `git apply [--index] <patch>`; when it does not apply and the patch applies in reverse,
    nothing; otherwise, with the fallback, `git apply --3way <patch>`, then, only when it applied (cleanly or with
    conflicts) and with no operation in progress and nothing unmerged before it, `git update-index
    --clear-resolve-undo`: a 3-way merge that refuses keeps the record of a resolution not committed yet. The files the
    patch names (read from it, no git process) are held first under a second name in the Git directory
    (`ops::held_files`, a hard link: no copy, no room), as git deletes them all before it writes the first one;
  - as a commit: `git am [--3way] <patch>`.
- **Thread**: background, a queued job (*Applying patch from <path>*).
- **Danger**: None: git refuses a patch that does not fit, and a 3-way merge leaves conflicts to resolve.
  As a commit, a patch that puts a file where a repository is refuses it, as `merge.into-current`: with `--3way` git
  would delete the repository.
- **Undo**: not by `undo.undo` for `git apply` (no `HEAD` move): discard the changes (`changes.discard`). A `git am`
  commit is refused by Undo with *Cannot undo "am": only a commit, an amend, a reset, a checkout or a drop of commits
  can be undone. …*: `reset.to-commit` takes it back. A `git am` stopped is skipped or aborted in the operation panel
  (`operation.skip`, `operation.abort`).
- **After**: the core's message: *Patch applied from <path>*, with *It is staged: the 3-way merge works in the index.*
  after a 3-way merge without *Stage changes into index*; with conflicts, git's message and *Resolve the conflicts,
  then stage the files.*; *Patch committed from <path>*; *Nothing was applied from <path>: the files already have its
  changes (it applies in reverse)*; *Nothing was committed from <path>: the patch's changes are already in this branch
  (git: No changes -- Patch already applied)*.
- **Refuses**: a file that is there and not tracked where the patch writes one (it renames another there, renamed by hand
  already or not), which the 3-way merge would write over; one it touches or writes with changes not staged, which git takes
  away where the patch renames another there (*The 3-way merge was not tried: …*, one `git diff-files`): *Nothing was applied: 'g.txt' is there and not tracked, and the patch writes a file in its
  place. Move it away, or commit it, then apply the patch again.* Also: when git fails once it has begun to write (a file another program holds open, a full disk, a filter that
  fails), every file goes back and the new ones git made go: *Nothing was applied, and every file is as it was. <git's
  error>*, and the 3-way merge is not tried. "Failed to apply patch: …", among them "This patch has no author or commit message: it is a plain diff
  (git diff, a stash or the working changes exported), not a commit exported with git format-patch. Apply it to the
  working tree instead."; "Staged changes stop git am (<files>): commit, unstage or stash them, then apply the patch as
  a commit."; as a commit, over a file with changes that the patch changes: *Nothing was applied: 'f.txt' has changes of
  yours that are not committed, and the patch changes it too. Commit, stash or discard it, then apply the patch as a
  commit.* (git applies nothing and leaves the am in progress, whose *Continue* commits whatever is staged as the patch);
  as a commit, while an operation is stopped (decision D32); a 3-way merge stopped by unstaged changes: "… The 3-way merge was not tried: it needs the files the patch
  changes without unstaged changes. Stage or stash them, then apply the patch again."
- **Uses**: `patch.check`, `conflict.list`, `conflict.restart`, `operation.skip`, `operation.abort`.
- **Tested by**: `crates/ctrlgit-core/tests/held_files.rs::patch_apply__stopped_midway_puts_every_file_back_and_takes_the_new_ones_away`,
  `held_files.rs::patch_apply__one_that_does_not_apply_says_only_why`,
  `held_files.rs::patch_apply__conflicts_stay_in_the_files`,
  `held_files.rs::every_git_apply_that_writes_files_holds_them_first`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::patch_apply__reads_the_patches_of_any_mailbox`,
  `crates/ctrlgit-core/tests/operations_over_a_gitlink.rs::patch_apply__refuses_a_patch_with_a_file_where_a_repository_is`,
  `ctrlgit-core/tests/patch_files.rs::a_plain_diff_applied_as_a_commit_is_refused_before_git_am_runs`,
  `ctrlgit-core/tests/patch_files.rs::a_commit_applied_with_changes_staged_is_refused_before_git_am_starts`,
  `ctrlgit-core/tests/patch_files.rs::a_3_way_merge_that_leaves_conflicts_is_applied_and_says_so`,
  `ctrlgit-core/tests/patch_files.rs::a_3_way_merge_stopped_by_unstaged_changes_says_what_to_do`,
  `ctrlgit-core/tests/patch_files.rs::a_patch_already_applied_is_said_to_commit_nothing`,
  `ctrlgit-core/tests/conflict_sides.rs::patch_apply__a_refused_three_way_apply_keeps_the_resolve_undo_records`,
  `ctrlgit-ui/src/app/e2e_tests/conflicts.rs::e2e_apply_patch_conflict_shows_patch_operation_and_aborts_cleanly`,
  `crates/ctrlgit-core/tests/operation_in_progress.rs::patch_apply__as_a_commit_is_refused_over_a_changed_file_it_touches`,
  `app/e2e_tests/stopped_operation.rs::patch_apply__e2e_a_patch_git_could_not_apply_is_never_said_resolved`,
  `crates/ctrlgit-core/tests/sparse_writes_over_nothing.rs::patch_apply__no_three_way_over_an_untracked_file`,
  `sparse_writes_over_nothing.rs::patch_apply__still_merges_over_a_tracked_file`,
  `sparse_writes_over_nothing.rs::patch_apply__no_three_way_over_a_file_renamed_by_hand`,
  `sparse_writes_over_nothing.rs::patch_apply__no_three_way_over_changes_not_staged`.

Acceptance:

- [ ] A patch made with `git diff` applied to the working tree runs `git apply <patch>`; its changes are unstaged and
      the status bar says *Patch applied from <path>*.
- [ ] The same patch as a commit is refused before `git am` runs with "This patch has no author or commit message: …".
- [ ] A commit exported with `git format-patch` and applied as a commit with nothing staged creates one commit with its
      author and message.
- [ ] With `a.txt` staged, *Apply as Commit* is refused with "Staged changes stop git am (a.txt): commit, unstage or
      stash them, then apply the patch as a commit."
- [ ] *Apply as Commit* of a patch that changes `f.txt`, changed here and not committed, is refused before `git am`
      starts; a change to a file the patch does not touch is no reason.
- [ ] A patch whose changes the files already have says *Nothing was applied from <path>: the files already have its
      changes (it applies in reverse)* and changes nothing.
- [ ] A 3-way merge that clashes leaves the file unmerged and says *Resolve the conflicts, then stage the files.*

### `patch.check` — Test whether a patch applies

Says what applying the patch would do, with the choices of the dialog, without changing anything.

- **Kind**: Read
- **Function**: `ctrlgit_core::ops::check_patch(root, patch_path, PatchApply { as_commit, three_way, index }) ->
  AppResult<String>`.
- **Implemented in**: **Test Patch Cleanliness (apply --check)** in `PromptModal::ApplyPatch`
  (`crates/ctrlgit-ui/src/app/prompt_modal.rs`), run as `DialogRun::CheckPatch`.
- **Entry points**: **Test Patch Cleanliness (apply --check)** in **Apply Patch from File**.
- **Offered when**: a patch path is typed.
- **Reads**: `git apply --check [--index] <patch>`; when it fails, `git apply --reverse --check`, then `git apply
  --check --3way --cached <patch>` with the fallback on, in the index alone (with the files, git puts back one deleted by
  hand), once `git diff-files` found none of the patch's files changed and not staged.
- **Thread**: background read; the dialog shows the answer when it comes.
- **Refuses**: "Patch test failed:\n<reason>".
- **Uses**: `patch.apply`.
- **Tested by**: `ctrlgit-core/tests/patch_files.rs::the_check_says_what_apply_would_do_with_the_same_choices`,
  `ctrlgit-core/tests/patch_files.rs::a_patch_already_applied_is_said_so_where_it_would_be_applied`,
  `ctrlgit-ui/src/app/e2e_tests/dialogs.rs::e2e_a_patch_test_answered_under_quit_is_not_lost`,
  `crates/ctrlgit-core/tests/sparse_writes_over_nothing.rs::patch_check__puts_back_no_file_deleted_by_hand`,
  `sparse_writes_over_nothing.rs::patch_check__says_what_stops_the_merge`,
  `sparse_writes_over_nothing.rs::patch_check__with_a_file_deleted_says_what_stops_the_others`.

Acceptance:

- [ ] A patch that applies as it is says *The patch applies cleanly.* and the working tree and index are unchanged.
- [ ] A patch that needs the fallback says *The patch applies with a 3-way merge.* (*…, which stages it: the merge works
      in the index.* without *Stage changes into index*).
- [ ] A patch already applied says *Nothing to apply: the files already have the patch's changes (it applies in
      reverse).*; as a commit, *Nothing to commit: the branch already has the patch's changes (it applies in reverse;
      git am skips it).*
- [ ] A patch that clashes says *The patch applies only with conflicts to resolve:* followed by git's lines.

### `patch.export` — Export a commit as a patch

Writes a commit as a patch file: a commit with one parent as `git format-patch -1` writes it (a mail that `git am`
commits again), a merge as its changes against its first parent, a stash as its changes with its untracked files.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::export_commit_patch(root, rev, output_path) -> AppResult<PathBuf>`, after
  `ops::commit_patch_kind(root, rev) -> AppResult<CommitPatchKind>`.
- **Implemented in**: `CtrlGitApp::open_export_commit_patch_prompt` (`crates/ctrlgit-ui/src/app.rs`),
  `PromptModal::ExportPatch` and its job (`app/prompt_modal.rs`).
- **Entry points**: a commit's menu in the graph *Export Commit* → *As Patch...*; a reflog entry's *Export Entry as
  Patch...*; a stash (`stash.export-patch`).
- **Asks**: **Export Patch**: *Target:* *Commit <7-char id> (<subject>)* (a merge: *Merge commit …* with a note that it
  is a plain diff against its first parent; a stash: `stash.export-patch`), *Patch destination file path:* (the
  repository's top folder; **Browse...**); **Export Patch**.
- **Reads**: `git rev-list --no-walk --parents <rev> --` (one parent, a merge or a stash).
- **Plan**:
  - a commit: `git format-patch -1 --no-cover-letter --no-attach -U3 --binary --no-color --no-ext-diff --no-textconv
    --src-prefix=a/ --dst-prefix=b/ --no-relative --submodule=short --stdout <id>`, written to the file;
  - a merge: `git diff <the same options> <first parent> <id> --`;
  - a stash: `git stash show --patch --include-untracked <the same options> <id>`.
- **Thread**: background, a queued job.
- **Danger**: None (a file of that name is overwritten); nothing changes in the repository.
- **Undo**: nothing to undo in the repository.
- **After**: *Exported patch to <path>*, and the files of which it has only the Git LFS pointer, as `patch.export-working`.
- **Refuses**: "Failed to export patch: …", among them "Commit revision cannot be empty", "The merge <id> changes
  nothing against its first parent: there is no patch to write" (no file is written).
- **Uses**: `patch.apply`, `stash.export-patch`, `reflog.show`.
- **Tested by**: `ctrlgit-core/tests/whole_files.rs::export_patch__in_a_folder_replaces_the_one_of_its_name`,
  `ctrlgit-core/tests/patch_files.rs::a_commit_round_trips_through_format_patch_and_am_the_root_commit_too`,
  `ctrlgit-core/tests/patch_files.rs::a_merge_is_exported_as_its_changes_against_its_first_parent`,
  `ctrlgit-core/tests/patch_files.rs::every_export_is_a_patch_git_applies_whatever_the_diff_configuration`,
  `ctrlgit-core/tests/patch_files.rs::a_relative_destination_is_in_the_repository_not_where_the_app_was_started`,
  `ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_export_import_patch_and_archive`,
  `changes.rs::patch_export_archive__e2e_the_palette_exports_the_commit_selected`.
- **Differs**: there is no palette command to export `HEAD` (or the selected commit) as a patch, a target that needs no
  mouse (`feature-completeness` rule 1); the patch group of `PaletteCommand::ALL`,
  `crates/ctrlgit-ui/src/modals/command_palette.rs:587-589`, has Apply, the working changes and the archive only.

Acceptance:

- [ ] Exporting a commit with one parent writes a file `git am` commits again with the same author, message and
      changes; the root commit too.
- [ ] A merge's patch is its changes against its first parent, and applies with `git apply`.
- [ ] With `diff.noprefix=true`, `color.ui=always` and `diff.external` set, the patch still has `a/` and `b/` and
      applies.
- [ ] A relative destination `out/x.patch` is written under the repository's top folder.

### `patch.export-working` — Export the working changes as a patch

Writes the staged and unstaged changes against `HEAD` as one plain diff, with the untracked files if chosen, without
staging or changing anything.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::export_working_patch(root, WorkingPatch::Tracked | WorkingPatch::WithUntracked,
  output_path) -> AppResult<PathBuf>` (`WorkingPatch::Staged` exists in the core but no entry point uses it).
- **Implemented in**: `CtrlGitApp::open_export_working_patch_prompt(false)` (`crates/ctrlgit-ui/src/app.rs`),
  `PromptModal::ExportPatch` (`app/prompt_modal.rs`).
- **Entry points**: the WIP row's menu *Export Working Changes as Patch...*; the command palette.
- **Commands**: `PaletteCommand::ExportWorkingPatch`
- **Offered when**: the working tree has staged or unstaged changes.
- **Asks**: **Export Patch**: *Target: Working Tree Changes* with "Staged and unstaged changes against HEAD, as a plain
  diff to apply to a working tree.", *Include untracked files (N)* (on), naming a nested repository left out, *Patch
  destination file path:* (`working.patch` in the repository's top folder); **Export Patch**.
- **Reads**: `git ls-files --others --exclude-standard -z` (the untracked files, to name and count them).
- **Plan**: a scratch index (`GIT_INDEX_FILE`, a copy of the index), `git add --intent-to-add -- . ':(exclude,literal)
  <nested repository or the patch file>'` in it when untracked files go, then `git diff -U3 --binary --no-color
  --no-ext-diff --no-textconv --src-prefix=a/ --dst-prefix=b/ --no-relative --submodule=short HEAD --` (the empty tree
  without a commit).
- **Thread**: background, a queued job.
- **Danger**: None: the real index is left as it was.
- **Undo**: nothing to undo in the repository.
- **After**: *Exported patch to <path>*; with files tracked by Git LFS, *. It has only the Git LFS pointer of '<path>', not
  the content: keep those files apart* (`ops::lfs_files_in_patch`; five names, then how many more).
- **Refuses**: palette: "The working tree is clean". "Failed to export patch: The working tree is clean: there is no
  change to export"; "No tracked file changed: there is no change to export (untracked files were left out)"; no file
  is written then.
- **Uses**: `patch.apply`, `changes.show`.
- **Tested by**: `ctrlgit-core/tests/patch_files.rs::the_working_tree_patch_has_the_untracked_files_and_leaves_the_index_alone`,
  `ctrlgit-core/tests/patch_files.rs::nothing_to_export_is_said_and_no_empty_file_is_written`,
  `ctrlgit-core/tests/patch_files.rs::a_nested_repository_is_left_out_of_the_working_tree_patch`,
  `ctrlgit-core/tests/patch_files.rs::patch_export__the_settings_of_git_diff_leave_a_patch_that_applies`,
  `ctrlgit-core/tests/patch_files.rs::patch_export__names_the_files_of_which_it_has_only_the_pointer`,
  `ctrlgit-ui/src/app/e2e_tests/stash.rs::e2e_the_working_changes_export_says_and_lets_untracked_files_out`.

Acceptance:

- [ ] With `a.txt` staged, `b.txt` changed and `n.txt` untracked, the patch has the three; `git diff --cached
      --name-only` is the same before and after.
- [ ] With *Include untracked files* off, `n.txt` is not in the patch.
- [ ] With only untracked files and the box off, the export is refused with "No tracked file changed: there is no
      change to export (untracked files were left out)" and no file is written.
- [ ] A folder that is a Git repository of its own is left out and named in the dialog.
- [ ] With `diff.context=0` set, the patch still has three lines around each change and *Apply Patch* applies it.
- [ ] With a changed file in Git LFS, the status bar names it as only a pointer in the patch.
- [ ] With a clean working tree, *Git: Export Working Changes as Patch…* is dimmed with "The working tree is clean".

### `patch.export-archive` — Export a commit as an archive

Writes the files of a commit, branch or tag as a `.zip`, `.tar.gz` or `.tar` archive, under a root folder of one's
choice.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::export_archive(root, tree_ish, output_path, prefix) -> AppResult<PathBuf>`.
- **Implemented in**: `CtrlGitApp::open_export_archive_prompt` (`crates/ctrlgit-ui/src/app.rs`),
  `PromptModal::ExportArchive` (`app/prompt_modal.rs`).
- **Entry points**: a commit's menu in the graph *Export Commit* → *As Archive (.zip / .tar.gz)...*; a branch's menu
  *Export Branch as Archive...*; a tag's menu in the sidebar *Export Tag as Archive...*; a reflog entry's *Export Entry
  as Archive...*; the command palette: *Git: Export Current Branch as Archive (.zip / .tar.gz)…* (the branch checked
  out, or `HEAD`), titled *Git: Export Selected Commit as Archive (.zip / .tar.gz)…* while one commit is selected in the
  graph, which it then exports.
- **Commands**: `PaletteCommand::ExportArchive`
- **Offered when**: the repository has a commit.
- **Asks**: **Export Archive**: *Revision / Tree-ish to archive:* (the target), *Archive Format:* "ZIP (.zip)" (the
  default) or "Tarball (.tar.gz)", *Archive root prefix (optional):* (`<repo>-<target>/`), *Output archive destination
  path:* (`<repo>-<target>.zip` in the repository's top folder, `/` of the target as `-`); **Export Archive**, enabled
  with a target and a path.
- **Plan**: `git archive --format=zip|tar.gz|tar --output=<a file beside path> [--prefix=<prefix>/] <target>`, then the
  file takes the place of `<path>`: refused, the archive already there stays as it was (rule R9.9) (the format from the
  path's extension: `.tar.gz` or `.tgz`, `.tar`, else zip). A relative path is under the repository's top folder, as
  for a patch; its folder is created there first.
- **Thread**: background, a queued job (*Exporting archive to '<path>'*).
- **Danger**: None (a file of that name is overwritten); nothing changes in the repository.
- **Undo**: nothing to undo in the repository.
- **After**: *Exported archive to <path>*.
- **Refuses**: palette: "The repository has no commit yet". "Failed to export archive: Tree-ish revision cannot be
  empty"; git's refusal of an unknown target.
- **Uses**: `graph.select-commit`, `reflog.show`.
- **Tested by**: `ctrlgit-core/tests/whole_files.rs::export_archive__refused_keeps_the_one_there`,
  `ctrlgit-core/tests/test_repo.rs::test_patch_and_archive_ops`,
  `ctrlgit-ui/src/app/e2e_tests/changes.rs::e2e_export_import_patch_and_archive`,
  `ctrlgit-core/tests/patch_files.rs::patch_export_archive__a_relative_destination_is_written_under_the_repository`,
  `crates/ctrlgit-core/tests/branch_ops.rs::patch_export_archive__a_branch_beside_a_tag_of_its_name_archives_the_branch`.

Acceptance:

- [ ] *Git: Export Current Branch as Archive (.zip / .tar.gz)…* on `main` opens **Export Archive** with `main`, the
      prefix `<repo>-main/` and the path `<repo>-main.zip` in the repository's top folder.
- [ ] **Export Archive** runs `git archive --format=zip --output=<path> --prefix=<repo>-main/ main`; the file exists and
      is not empty.
- [ ] A path ending in `.tar.gz` writes a gzip tarball (`--format=tar.gz`).
- [ ] With one commit selected in the graph, the palette's command is titled *Git: Export Selected Commit as Archive
      (.zip / .tar.gz)…* and opens **Export Archive** with that commit.
- [ ] In a repository with no commit, the command is dimmed with "The repository has no commit yet".
- [ ] A relative destination `out/x.zip` is written under the repository's top folder, `out` created there; no
      folder appears where CtrlGit was started.
- [ ] Exporting branch `b` beside a tag `b` archives the branch; tag `b` beside a branch `b` archives the tag, in a
      file named `b`.
