# Writing a commit

The commit box under the Staged list: writing a message (from the commit template, from a message written before,
with co-authors), committing, committing and pushing, amending, sign-off and signing, what is said before git would
refuse the commit, rewording any commit of the branch, and the message of a commit an operation stopped at. The guide
describes them in the *Committing*, *Push after the commit*, *Before git refuses the commit*, *Commit template*,
*Previous messages* and *Co-authors* paragraphs after [Whole Folders](../../USER_GUIDE.md#whole-folders), in
[Editing any commit message](../../USER_GUIDE.md#editing-any-commit-message) and in
[Messages while a rebase, cherry-pick or revert is stopped](../../USER_GUIDE.md#messages-while-a-rebase-cherry-pick-or-revert-is-stopped).
What a hook that refuses a commit leads to is `hooks.`; the push after the commit is `sync.push`.

### `commit.create` — Commit the staged changes

Makes a commit of what is staged, with the message typed in the box, recorded as typed.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::commit_changes_ext(root, message, amend, signoff, gpg_sign) -> AppResult<()>`
  (`crates/ctrlgit-core/src/ops/index.rs`, `commit_with`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/graph_tab.rs` `commit_staged`; `app/actions.rs`
  `commit_from_palette`; `app/messages.rs` (a refused commit's message put back, `InspectorState::put_back_refused` in
  `inspector/message_box.rs`); `app.rs` `JobFollowUp::Commit`; the box in `inspector/mod.rs` (`commit_blocked`, `CommitBlocked`,
  `panel_kit::message_editor`).
- **Entry points**: the commit button (**Commit changes to N files**); `Ctrl+Enter` (`Shortcut::Commit`) from the
  message, or with no other text field or dialog taking the keys; the command palette.
- **Commands**: `PaletteCommand::Commit` (*Git: Commit Staged Changes*).
- **Offered when**: something is staged (or *Amend* is ticked) and the summary is not empty; the button names the
  missing step otherwise: *Nothing to commit*, *Stage files to commit*, *Write a summary to commit*, *Edit the template
  to commit*.
- **Reads**: nothing at the click: the lists and the message are in memory. The message is recorded in the history
  (`commit.previous-messages`) before git runs.
- **Plan**: `git commit --cleanup=whitespace -m <message>`, with `--amend`, `--signoff`, and `-S` or `--no-gpg-sign`
  only when *Sign* was ticked or unticked by hand. A message over 10,000 bytes is first written, whole, to a file of the
  Git directory (`ctrlgit-message-<pid>-<n>`, read by its user alone, deleted after) and given as `-F <file>`: Windows
  cuts a command line, and git reads the message only once `pre-commit` has ended.
- **Thread**: *background*, the repository's job queue, behind any staging still running, so it commits what was
  staged before the click.
- **Danger**: None.
- **Undo**: `undo.undo` runs `git reset --soft` to the commit before: *Undid the last commit; its changes are staged*;
  the first commit of a repository cannot be undone.
- **After**: the box empties once the commit is on its way (a refusal of CtrlGit's own leaves the message in it);
  *Changes committed* and the subject on a line of its own; the box starts again from the
  commit template; when every change was committed the new commit is selected. If git refuses the commit, the message
  comes back (after anything typed meanwhile) and the reason is shown above the button with *Show Output* and
  *Dismiss*.
- **While an operation is stopped**: the palette's command commits with the message of the operation's panel, the one
  on screen, and leaves the draft in the box alone; a merge is finished as *Commit and Merge* does, a patch as *Continue
  Patch*, which keeps its author (with the push: *Nothing was committed: a patch is being applied. Continue Patch commits
  it, then push*). An *Amend* ticked before, in the box the panel hides, does not count there; *Git: Amend Last
  Commit…* asked at the stop does (`commit.amend`).
- **Refuses**: palette *"Nothing is staged"*; from the palette with the box not ready, the inspector opens with the
  keyboard in the summary and the status says the step: *"Nothing is staged: stage the files that belong in this
  commit (+ on a row, or Stage all)."*, *"The commit needs a summary: write one in the first line."*, *"Nothing to
  commit: the working tree is clean. Tick Amend to change the last commit."*, *"The message is still the commit
  template (commit.template): git refuses a commit whose template was not edited."*; a submodule staged in the middle
  of an operation: *"Submodule '<path>' is in the middle of a <operation>: finish or abort it there, or unstage it,
  before committing"*; a branch that can't be read, where git would make a first commit with no parent: *Nothing was
  committed: branch 'main' can't be read, …* (`changes.discard-all`); git's refusal as *Commit failed: …*, with a hint for a missing identity (*Git doesn't know who
  you are yet: set your name and email in Settings → Git & Identity.*).
- **Uses**: `commit.setup-note`, `commit.template`, `commit.previous-messages`, `commit.sign`, `hooks.stop-note`,
  `undo.undo`.
- **Tested by**: `crates/ctrlgit-core/tests/read_before_discarding.rs::changes_discard_all__a_branch_lost_from_the_files_is_not_one_with_no_commit`,
  `app/e2e_tests/changes.rs::e2e_changes_commit_staged_file`,
  `app/e2e_tests/changes.rs::e2e_committing_everything_selects_the_new_commit`,
  `app/e2e_tests/changes.rs::commit_create__a_refresh_in_the_middle_still_selects_the_new_commit`,
  `app/e2e_tests/changes.rs::commit_create__a_complete_read_in_the_middle_still_selects_the_new_commit`,
  `app/e2e_tests/changes.rs::e2e_a_refused_commit_keeps_its_message`,
  `app/e2e_tests/changes.rs::e2e_the_commit_button_says_which_step_is_missing`,
  `app/e2e_tests/changes.rs::e2e_ctrl_enter_in_a_dialog_does_not_commit_the_message_being_written`,
  `app/e2e_tests/palette.rs::e2e_the_palette_commits_and_pushes_or_says_what_is_missing`,
  `app/e2e_tests/written_messages.rs::commit_commit__refused_for_a_submodule_keeps_the_message`,
  `app/e2e_tests/written_messages.rs::commit_palette__during_a_merge_uses_the_message_on_screen`,
  `app/e2e_tests/written_messages.rs::commit_palette__at_a_stopped_patch_keeps_its_author`,
  `app/e2e_tests/written_messages.rs::commit_palette__an_amend_ticked_before_the_stop_rewrites_nothing`,
  `app/e2e_tests/written_messages.rs::commit_amend__asked_at_a_stop_uses_the_panel`,
  `app/e2e_tests/written_messages.rs::commit_amend__asked_at_a_stop_never_rewrites_another_commit`,
  `tests/ops_workflows_e2e.rs::messages_typed_in_the_app_keep_their_lines_starting_with_hash`,
  `tests/ops_workflows_e2e.rs::commit_create__a_message_longer_than_a_command_line_is_committed_whole`,
  `tests/test_hooks.rs::commit_create__a_long_message_is_whole_in_a_file_while_the_hooks_run`.

Acceptance:

- [ ] With `a.txt` staged and the summary *Add the parser*, `Ctrl+Enter` runs `git commit --cleanup=whitespace -m
      "Add the parser"` and the status says *Changes committed* then *Add the parser*.
- [ ] A message with a line `## Summary` keeps that line in the commit.
- [ ] A message of 200 KB is committed whole, on Windows too, also when CtrlGit is closed while `pre-commit` runs.
- [ ] With nothing staged, the button reads *Stage files to commit* and the palette command is dimmed with *Nothing
      is staged*.
- [ ] `Ctrl+Enter` typed in a dialog's field does not commit.
- [ ] When a `pre-commit` hook refuses the commit, the summary and description come back in the box.
- [ ] When CtrlGit refuses it for a submodule in the middle of a merge, they never leave the box.
- [ ] At a stopped merge, *Git: Commit Staged Changes* commits with the panel's message, not with a draft in the box.
- [ ] `Ctrl+Z` outside a text field after the commit runs `git reset --soft` and the files are staged again.
- [ ] With the file of the branch gone and its log there, a commit is refused and nothing changes.

### `commit.commit-and-push` — Commit and push

Pushes the branch once the commit is made, as the toolbar's Push does, so a refusal is explained and nothing is
forced without asking.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::commit_changes_ext` (as `commit.create`), then the push of `sync.push`
  (`CtrlGitApp::start_push(PushRequest::Current, SubmodulesFirst::Check)`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/graph_tab.rs` `commit_staged` (`push`), `app.rs`
  (`JobFollowUp::Commit { push }`), `app/actions.rs` `commit_from_palette(true)`; *Push* in `inspector/mod.rs`.
- **Entry points**: tick **Push** beside *Sign-off* and *Sign*: the button reads **Commit and push changes to N
  files**, or **Amend Last Commit and Push** / **Amend Last Commit and Push…** for an amend of a pushed commit; the
  command palette.
- **Commands**: `PaletteCommand::CommitAndPush` (*Git: Commit Staged Changes and Push*).
- **Offered when**: as `commit.create`, with a remote and a branch checked out (*Push* is disabled otherwise: *Push
  needs a remote and a branch checked out*).
- **Plan**: `git commit --cleanup=whitespace -m <message> …`, then, only once it succeeded, the push of `sync.push`,
  of the branch checked out at the click.
- **Thread**: *background*: the commit on the job queue, the push as a git action.
- **Danger**: None for the push itself; an amended commit already on the remote is refused by git and **Replace the
  Remote Branch** asks before any force push (`sync.force-push`).
- **Undo**: the commit as `commit.create`; the push is not undone.
- **After**: as `commit.create`, then the push's own messages.
- **Refuses**: palette *"This repository has no remote"*, *"HEAD is not on a branch"*, *"Nothing is staged"*; a commit
  git refuses runs no push. Another branch checked out before the push starts: *Nothing was pushed: '<branch>' is no
  longer checked out. …*; the commit stays, and neither branch is pushed.
- **Settings**: `ctrlgit.commit.pushAfterCommit` (the *Push* tick, kept when changed).
- **Uses**: `commit.create`, `sync.push`, `sync.force-push`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/commit_box.rs::commit_commit_and_push__e2e_a_branch_checked_out_since_is_not_pushed`,
  `commit_box.rs::commit_commit_and_push__e2e_the_branch_of_the_click_is_pushed`,
  `app/e2e_tests/palette.rs::e2e_commit_and_push_pushes_once_the_commit_is_made`,
  `app/e2e_tests/palette.rs::e2e_an_amended_pushed_commit_asks_to_replace_the_remote_after_the_commit`,
  `app/e2e_tests/palette.rs::e2e_the_palette_commits_and_pushes_or_says_what_is_missing`.

Acceptance:

- [ ] A commit and push on `main`, then a checkout of `topic` before the push starts: `topic` is not pushed, and the
      status bar says that `main` is no longer checked out.
- [ ] With *Push* ticked and one file staged, the button reads *Commit and push changes to 1 file*, and after the
      click the remote branch has the new commit.
- [ ] An amend of a pushed commit with *Push* ticked reads *Amend Last Commit and Push…*; after the amend the push is
      refused and the **Force Push** dialog of `sync.push-refused` opens; nothing is forced until it is chosen.
- [ ] Without a remote the palette command is dimmed with *This repository has no remote*.
- [ ] Ticking *Push* writes `ctrlgit.commit.pushAfterCommit: true` and the next start has it ticked.

### `commit.amend` — Amend the last commit

Replaces the last commit with one that has what is staged and the message in the box.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::commit_changes_ext(root, message, true, signoff, gpg_sign)`; the box is filled by
  `ops::commit_message` and the warning by `ops::reword_impact` (`ops/reword.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` `amend_toggled`; `app/actions.rs`
  (`PaletteCommand::AmendLastCommit`); `commit_staged` as `commit.create`.
- **Entry points**: **Amend** in the commit box's header; the command palette.
- **Commands**: `PaletteCommand::AmendLastCommit` (*Git: Amend Last Commit…*).
- **Offered when**: the repository has a commit.
- **Reads**: on a thread when ticked: `git log -1 --format=%B <head>` and `git branch -r --contains <head>`.
- **Plan**: `git commit --cleanup=whitespace -m <message> --amend` (with the flags of `commit.create`).
- **Thread**: *background*: the read through `read_then`, the amend on the job queue.
- **Danger**: Confirm, because a pushed commit will need a force push: said in the box, *"The last commit is already
  pushed: amending it will need a force push."* (*"… the push will ask to replace it on the remote (force push with
  lease)."* with *Push* ticked).
- **Undo**: `undo.undo` (`git reset --soft HEAD@{1}`): the amended changes come back staged.
- **After**: *Last commit amended* and the subject; *Amend* is unticked. Ticking fills an empty box with the last
  commit's message; unticking takes it back out if it was not edited. The palette command ticks it, puts the keyboard
  in the summary and says *Amend: edit the last commit's message, then commit*.
- **At a stop of a rebase** whose commit is in the branch, the palette command puts the last commit's message in the
  operation's panel, the one on screen (what was written there goes to `commit.previous-messages`), and *Git: Commit
  Staged Changes* amends with it: once, at that step and in that repository, and only the commit that was the last one
  then (*Nothing was committed: the last commit is another one now. …*). The panel reads *Message of the last commit, to
  amend*. The panel's *Commit staged changes, stay
  here* makes a new commit, and an *Amend* ticked in the box before the rebase does not count there.
- **Refuses**: palette *"The repository has no commit yet"*, *Finish or abort the operation in progress first*: while an
  operation is stopped, but at a stop of a rebase whose commit is in the branch (an `edit`), an amend would take a
  revert's changes, or a rebase's step, into the commit before (decision D32); *Could not read the last commit message: …*;
  the commit where a shallow clone's history stops (`--depth 1`: the last one), which git would write again as the first of
  the repository: *Nothing was amended: commit abc1234 is where the history of this shallow clone stops: the commits before
  it are not here, and git would take it for the first one. Fetch the rest first (Git: Fetch Full History), then try
  again.*
- **Uses**: `commit.create`, `commit.commit-and-push`, `undo.undo`.
- **Tested by**: `app/e2e_tests/rewrite.rs::e2e_amend_starts_from_the_last_message_and_warns_when_pushed`,
  `app/e2e_tests/written_messages.rs::commit_amend__asked_at_a_stop_uses_the_panel`,
  `app/e2e_tests/written_messages.rs::commit_amend__asked_at_a_stop_never_rewrites_another_commit`,
  `crates/ctrlgit-core/tests/shallow_cut.rs::commit_amend__the_commit_a_shallow_clone_stops_at_is_refused`,
  `tests/ops_workflows_e2e.rs::undo_of_an_amend_brings_back_the_amended_changes_staged`,
  `app/e2e_tests/palette.rs::e2e_an_amended_pushed_commit_asks_to_replace_the_remote_after_the_commit`.

Acceptance:

- [ ] Ticking *Amend* with an empty box fills it with the last commit's summary and description.
- [ ] Unticking it without editing empties the box again (or puts the template back).
- [ ] With the last commit on `origin/main`, the box says *The last commit is already pushed: amending it will need a
      force push.*
- [ ] Amending with nothing staged and a new summary runs `git commit --cleanup=whitespace -m <new> --amend` and says
      *Last commit amended*.
- [ ] `Ctrl+Z` after an amend brings the amended changes back staged.

### `commit.template` — Commit template

Starts the box from `commit.template`, as `git commit` starts its editor, and treats the untouched template as an
empty message.

- **Kind**: Read
- **Function**: `ctrlgit_core::commit_message::read_template(root, configured, comment) -> Option<CommitTemplate>`
  (`crates/ctrlgit-core/src/commit_message.rs`), set by `commit_message::set_commit_template(root, global, path)`.
- **Implemented in**: read in the refresh (`crates/ctrlgit-core/src/repo.rs`, `Identity::commit_template`);
  `InspectorState::offer_template`, `fill_from_template`, `template_untouched` (`inspector/mod.rs`); Settings → Git &
  Identity → Commit Template.
- **Entry points**: the box itself: when the repository opens, after each commit, when *Amend* is unticked.
- **Reads**: `commit.template` resolved as git does (relative to the top of the working tree, `~/`, `:(optional)`), at
  most 64 KB; lines starting with `core.commentChar` (`#`) are left out.
- **Thread**: *background*, with the refresh.
- **After**: until edited, the template counts as an empty box: *Amend* replaces it, a refused commit's message goes
  in its place, and the button reads *Edit the template to commit*.
- **Refuses**: a template that can't be read is said above the button: *Commit template (commit.template): '<path>'
  can't be read: …* (*is not a file*), with **Commit Template Settings…**; a missing `:(optional)` template is no
  error.
- **Uses**: `commit.setup-note`, `settings.save`.
- **Tested by**: `tests/commit_template.rs::the_template_is_read_as_git_commit_reads_it`,
  `tests/commit_template.rs::settings_write_the_template_where_asked_and_refuse_a_missing_file`,
  `app/e2e_tests/commit_box.rs::e2e_the_commit_box_starts_from_the_commit_template`,
  `app/e2e_tests/commit_box.rs::e2e_the_commit_template_is_set_up_in_settings`,
  `src/commit_message.rs::a_template_loses_its_comment_lines_and_the_blank_lines_around_them`,
  `src/commit_message.rs::a_template_path_is_resolved_as_git_resolves_it`.

Acceptance:

- [ ] With `commit.template = .gitmessage` holding `feat: \n# explain why`, the box opens with `feat: ` and no comment
      line.
- [ ] The untouched template leaves the button on *Edit the template to commit*.
- [ ] After a commit the box starts from the template again.
- [ ] A template path that does not exist shows *Commit template (commit.template): '<path>' can't be read* with
      *Commit Template Settings…*.

### `commit.previous-messages` — Previous commit messages

Brings back a message written before in this repository: with `↑` / `↓` in the summary, the clock button's list, or
the palette.

- **Kind**: View
- **Function**: `ctrlgit_core::commit_message::MessageHistory` (`record`, `messages`, `clear`, `load`, `save`),
  `crates/ctrlgit-core/src/commit_message/history.rs`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/message_box.rs`, the one file that empties or replaces a commit
  message (`keep_in_history`, `step_history`, `recall_message`); `app/message_history.rs`: `commit_asked`,
  `leave_messages_of`, `keep_every_message`, `open_previous_messages_pick`, `use_previous_message`,
  `clear_message_history`; `previous_messages_menu` (`inspector/mod.rs`).
- **Entry points**: `↑` / `↓` in the summary; the clock button beside *Amend* (hover shows the whole message; **Clear
  History**); the command palette (a second step lists them).
- **Commands**: `PaletteCommand::UsePreviousCommitMessage` (*Git: Use a Previous Commit Message…*).
- **Offered when**: a message was written in this repository.
- **Reads**: `commit-messages.json` beside `config.json` (version 2, `docs/spec/data.md`), read once at start. A
  file that cannot be read is copied aside (`commit-messages.<YYYYMMDD-HHMMSS>.json.bak`, the 10 latest kept) and the
  history starts empty; one over 4 MB or over its limits is copied aside, then trimmed; one over 64 MB is moved aside
  unread: the status bar says these three, with the copy's path, once the repository being opened is read (joined
  with any other warning of the start, so *Repository refreshed* does not cover it). One of a newer CtrlGit is copied
  aside, then read,
  without a word; one that is there but cannot be read (permissions, a lock) starts empty, is logged, and is not
  written over.
- **Thread**: *window* in memory; the file is written on a thread of its own (`commit-message-history`), the newest
  copy only, under a lock (`commit-messages.json.lock`) and merged per repository with what another CtrlGit saved
  meanwhile: what either added is kept, a message either removed stays removed, and *Clear History* forgets the
  repository's messages in the file, another window's included (`MessageHistory::save_clearing`).
- **After**: the chosen message replaces the box's; `↓` past the newest gives back what was being written, also after
  a visit to another tab. A message is kept as soon as a commit is asked for, so a refused or cancelled one is there
  too. *Clear History* says *Forgot the commit messages of this repository*, and a message put aside with `↑` is
  back in the box. While an operation is stopped, the
  palette's command puts the message in the operation's panel (`commit.operation-message`).
- **What is being written goes there too**, with no question (decision of Matteo of 02/01/2027), when something takes
  its place or its field goes: CtrlGit closed (`app.quit`, every repository's), a tab closed (`repo.close-tab`), the AI's
  answer (`ai.commit-message`), a previous message chosen, a message `↑` put aside and then left behind, the message of a
  stopped operation at its next step. The status bar says it when a tab closes and when the AI or a previous
  message takes its place. What the user did not write is not kept
  until it is changed: the template, the last commit's message of *Amend*, the AI's, git's own message of an operation.
- **A write that fails** is said once (*Could not save the previous commit messages, kept only while CtrlGit is open: …*);
  closing CtrlGit tries again, waits for the disk up to 4 seconds, and asks if a message being written could not be saved.
- **Refuses**: palette *"No commit message written in this repository yet"*.
- **Settings**: none; the limits are 64 KB per repository and 1 MB in all, the oldest going first. A message over 64 KB
  by itself is not kept and leaves the others; one being written is not replaced (*Nothing was replaced: …*), one put
  aside with `↑` stays aside until `↓` or the next commit gives it back, and closing its tab or CtrlGit asks. So it does
  for two that don't fit together.
- **Tested by**: `app/e2e_tests/commit_box.rs::e2e_previous_commit_messages_come_back_with_the_arrows_the_menu_and_the_palette`,
  `app/e2e_tests/commit_box.rs::commit_previous_messages__e2e_a_damaged_file_is_said_with_its_copy`,
  `src/commit_message/history.rs::messages_are_kept_per_repository_newest_first_within_their_limits`,
  `src/commit_message/history.rs::commit_previous_messages__the_history_is_saved_and_read_back`,
  `src/commit_message/history.rs::commit_previous_messages__a_file_of_0_33_is_read_and_written_with_its_version`,
  `src/commit_message/history.rs::commit_previous_messages__a_damaged_file_is_kept_aside_and_said`,
  `src/commit_message/history.rs::commit_previous_messages__a_file_over_4_mb_loses_nothing`,
  `src/commit_message/history.rs::commit_previous_messages__a_file_too_large_to_read_is_moved_aside`,
  `src/commit_message/history.rs::commit_previous_messages__a_newer_versions_file_is_kept_aside_then_read`,
  `src/commit_message/history.rs::commit_previous_messages__two_instances_keep_each_others_messages`,
  `src/commit_message/history.rs::commit_previous_messages__a_message_over_the_limit_leaves_the_others`,
  `app/e2e_tests/written_messages.rs::commit_previous_messages__the_draft_comes_back_after_another_tab`,
  `app/e2e_tests/written_messages.rs::commit_previous_messages__a_draft_left_behind_goes_to_the_history`,
  `app/e2e_tests/written_messages.rs::commit_previous_messages__at_a_stopped_merge_go_in_its_panel`,
  `app/e2e_tests/written_messages.rs::commit_previous_messages__a_draft_too_long_to_keep_is_never_dropped`,
  `app/e2e_tests/written_messages.rs::commit_previous_messages__clearing_them_gives_the_draft_back`,
  `app/e2e_tests/written_messages.rs::commit_previous_messages__clearing_them_keeps_what_is_being_written`,
  `app/e2e_tests/written_messages.rs::commit_previous_messages__two_that_do_not_fit_together_push_nothing_out`,
  `crates/ctrlgit-ui/tests/written_texts.rs` (one file empties or replaces a commit message; every text field says what
  becomes of its text),
  `crates/ctrlgit-ui/src/app/e2e_tests/commit_box.rs::commit_previous_messages__e2e_the_warning_of_a_damaged_file_outlasts_the_first_read`.

Acceptance:

- [ ] After committing *First* then *Second*, `↑` in an empty summary gives *Second*, `↑` again *First*, `↓` twice the
      empty box.
- [ ] A message whose commit a hook refused is offered by `↑`.
- [ ] Recording the same message again moves it to the top without a duplicate.
- [ ] With no message in this repository the palette command is dimmed with *No commit message written in this
      repository yet*.
- [ ] The messages of one repository never show in another.
- [ ] A `commit-messages.json` that cannot be read leaves a dated copy beside it, and the status bar names it; the
      warning is still on the bar once the repository opened at start is read, also when it was not trusted yet.
- [ ] A file over 4 MB is copied aside before its oldest messages are left out.
- [ ] Two CtrlGit windows that each commit keep both messages in the file.
- [ ] With *draft* typed, `↑`, another tab and back, `↓` gives *draft*.
- [ ] A commit message of 65,537 bytes leaves the repository's previous messages as they were.

### `commit.co-authors` — Add a co-author

Adds a `Co-authored-by: Name <email>` trailer for someone who wrote the commit too, picked from the repository's
authors or typed.

- **Kind**: View
- **Function**: `ctrlgit_core::commit_message::repository_authors(root, AUTHORS_COMMITS_READ) ->
  AppResult<Vec<Author>>`, `matching_authors`, `typed_ident`, `with_trailer` (`commit_message.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/coauthors.rs`: `load_coauthors`, `open_coauthors_pick`,
  `add_coauthor`; `coauthors_menu` and `InspectorState::add_coauthor` (`inspector/mod.rs`).
- **Entry points**: the person button beside *Amend* (*Add a Co-Author (Co-authored-by)*), type part of a name or an
  email, click one or press Enter for the first, or type `Name <email>`; the command palette (a second step).
- **Commands**: `PaletteCommand::AddCoAuthor` (*Git: Add Co-Author (Co-authored-by)…*).
- **Offered when**: the repository has a commit.
- **Reads**: once per repository, the first time the list opens: `git log --branches --remotes --max-count=5000
  --no-show-signature --format=%aN%x09%aE` (names as `.mailmap` gives them), most commits first, the user's own email
  left out.
- **Thread**: *background* (`read_then`); the palette says *Reading the repository's authors…* meanwhile and opens the
  list once read.
- **After**: the trailer goes at the end of the description, in its trailer block, once; the status says
  *Co-authored-by: Name <email>*.
- **Refuses**: palette *"The repository has no commit yet"*; *Could not read the repository's authors: …*.
- **Tested by**: `app/e2e_tests/commit_box.rs::e2e_co_authors_are_found_as_typed_and_added_as_trailers`,
  `tests/commit_template.rs::the_co_authors_offered_are_the_repository_s_authors_as_mailmap_names_them`,
  `src/commit_message.rs::a_co_author_goes_in_the_trailer_block_once`,
  `src/commit_message.rs::authors_are_counted_once_by_email_most_commits_first`.

Acceptance:

- [ ] Typing `ada` lists *Ada Lovelace* with her email; Enter adds `Co-authored-by: Ada Lovelace <ada@example.com>`
      at the end of the description.
- [ ] Adding the same person twice leaves one trailer.
- [ ] Typing `Bob <bob@x.org>` for someone who never committed here adds that trailer.
- [ ] The user's own email is not offered.

### `commit.sign` — Sign-off and signing of the commit

Two ticks of the commit box: *Sign-off* adds `Signed-off-by:`; *Sign* signs the commit with GPG, SSH or X.509 as
git is set up.

- **Kind**: View
- **Function**: the commit box's options row (`inspector/mod.rs`: `signing_hint`, `signing_needs_a_key`); they become
  `--signoff` and `-S` / `--no-gpg-sign` in `ops::commit_changes_ext`. Set up by `ops::set_signing_settings` and
  `ops::set_sign_commits` (Settings → Git & Identity → Commit Signing).
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs` (`PaletteCommand::ToggleCommitSignoff`,
  `ToggleCommitGpgSign`); `InspectorState::signoff`, `gpg_sign`, `gpg_sign_toggled`.
- **Entry points**: **Sign-off** and **Sign** under the message; the command palette (each shows *On* / *Off*).
- **Commands**: `PaletteCommand::ToggleCommitSignoff` (*Git: Toggle Commit Sign-off (--signoff)*),
  `PaletteCommand::ToggleCommitGpgSign` (*Git: Toggle Commit Signing (GPG / SSH)*).
- **Offered when**: a repository is open.
- **Reads**: `commit.gpgSign`, `gpg.format` and `user.signingKey`, read with the identity in the refresh: *Sign*
  follows `commit.gpgSign` until ticked by hand.
- **Thread**: *window*, in memory.
- **After**: palette: *Commit sign-off enabled* / *disabled*, *Commit signing enabled* / *disabled*, or *Commit
  signing enabled, but SSH signing has no key: choose one in Settings → Git & Identity → Commit Signing*.
- **Uses**: `commit.create`, `commit.setup-note`, `settings.save`.
- **Tested by**: `app/e2e_tests/changes.rs::e2e_commit_box_controls_signoff_and_gpg_toggles`,
  `app/e2e_tests/palette.rs::e2e_commit_signing_is_set_up_in_settings_and_followed_by_the_commit_box`,
  `tests/commit_signing.rs::signing_settings_are_written_where_asked_and_read_back_with_the_identity`,
  `tests/commit_signing.rs::signing_settings_git_would_refuse_are_refused_before_anything_is_written`.

Acceptance:

- [ ] With *Sign-off* ticked the commit runs with `--signoff` and its message ends with `Signed-off-by: <name>
      <email>`.
- [ ] With `commit.gpgSign=true` *Sign* is ticked on its own and the commit passes neither `-S` nor `--no-gpg-sign`.
- [ ] Unticking *Sign* by hand there passes `--no-gpg-sign`.
- [ ] *Git: Toggle Commit Signing (GPG / SSH)* with `gpg.format=ssh` and no key says *Commit signing enabled, but SSH
      signing has no key: …*.

### `commit.setup-note` — What is missing before git refuses the commit

A line above the commit button that says what git needs and lacks, with the button that sets it up, before the user
tries to commit.

- **Kind**: View
- **Function**: `setup_note(repo, state) -> Option<(String, &'static str)>` (`crates/ctrlgit-ui/src/inspector/mod.rs`).
- **Implemented in**: the commit box (`render_inspector`), `InspectorAction::OpenIdentitySettings` →
  Settings → Git & Identity (`app/graph_tab.rs`).
- **Entry points**: shown in the commit box; its button.
- **Offered when**, in this order: no `user.name` or `user.email`: *"Git doesn't know your name and email yet: commits
  will be refused."* with **Set Name and Email…**; *Sign* ticked, `gpg.format=ssh` and no `user.signingKey`:
  *"Signing with SSH needs a key: none is set."* with **Choose a Signing Key…**; a template that can't be read:
  *"Commit template (commit.template): <error>"* with **Commit Template Settings…**.
- **Reads**: the identity read by the refresh; nothing per frame.
- **Thread**: *window*, drawing from memory; room is kept so the commit button stays in the window.
- **Uses**: `commit.template`, `commit.sign`, `settings.open`.
- **Tested by**: `app/e2e_tests/palette.rs::e2e_the_commit_box_asks_for_a_name_before_git_refuses_the_commit`,
  `app/e2e_tests/commit_box.rs::e2e_the_commit_button_is_whole_at_the_window_s_first_size`,
  `app/e2e_tests/palette.rs::e2e_commit_signing_is_set_up_in_settings_and_followed_by_the_commit_box`.

Acceptance:

- [ ] With `user.email` unset, the box says *Git doesn't know your name and email yet: commits will be refused.* and
      **Set Name and Email…** opens Settings → Git & Identity.
- [ ] With SSH signing, no key and *Sign* ticked, it says *Signing with SSH needs a key: none is set.*
- [ ] The commit button stays inside the window with the note shown at the smallest window size.

### `commit.reword` — Edit any commit message

Changes the message of a commit of the branch checked out: the last commit is amended; an older one and every commit
after it are written again with the same files, author and date.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::reword_commit(root, hash, message) -> AppResult<()>`, with `ops::commit_message`
  and `ops::reword_impact` (`crates/ctrlgit-core/src/ops/reword.rs`).
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` `open_reword_prompt`, `show_reword_prompt`;
  `app/prompt_modal.rs` (`PromptModal::RewordCommit`); `graph/canvas.rs` (`GraphAction::RewordCommit`);
  `inspector/mod.rs` (`InspectorAction::RewordCommitPrompt`).
- **Entry points**: a commit's right-click menu **Edit commit message...**; **Reword** in the inspector's commit (an icon
  when narrow); several commits selected: *Edit messages of N commits...*, which opens the interactive rebase editor
  (`rebase.interactive`).
- **Offered when**: the commit is on the branch checked out (the entry is disabled while that is being checked).
- **Asks**: *Reword Commit* with the full message: *Edit the message of the last commit (abc1234)* or *Edit the message
  of commit abc1234*, at a rebase's `edit` stop of the last commit *Edit the message of the commit the rebase stopped
  at (abc1234)* with *"The rebase stopped at this commit to edit it: the new message is part of the rebase, and Abort
  drops it with the rest."*; for an older commit *"This rewrites the commit and the N commits after it with new ids; their
  files do not change, and neither do your uncommitted changes."* and, when pushed, *"Already pushed: the branch will
  need a force push afterwards."* The button (*Save Message* / *Rewrite Commit*) waits for that read.
- **Reads**: `git log -1 --format=%B <hash>` (as every git CtrlGit starts, with `-c log.showSignature=false`: a
  signed commit gives its message only, whatever the user's `log.showSignature`), and with an operation in progress
  whether the commit is the last one and the rebase stopped at its `edit` (`ops::last_commit_reword`:
  `rebase-merge/amend` against `git rev-parse HEAD`, and when they differ, after an amend at the stop, `git show -s
  --format='p %P' HEAD <amend>`: the same parents), on the thread of the click; for an older commit, on a thread, `git rev-list --count <hash>..HEAD` and
  `git branch -r --contains <hash>`.
- **Plan**: last commit: `git commit --amend --only --cleanup=whitespace -F -` (the message on standard input, one
  over 4,096 bytes, more than the smallest pipe holds, in a file as in `commit.create`; what
  is staged stays staged). Older: `git rev-list --topo-order --reverse --ancestry-path <hash>..HEAD`, `git cat-file
  --batch`, `git hash-object -w -t commit --no-filters --stdin-paths`, `git update-ref -m "reword: <subject>"
  refs/heads/<branch> <new> <old>`; signatures of the rewritten commits are dropped. `git config --get
  i18n.commitEncoding` first. Every commit written again is in UTF-8, as `git rebase` writes it
  (`repo_logmsg_reencode`, `verify_utf8`): an `encoding ISO-8859-1` commit (or `ISO8859-1`, `ISO_8859-1`, `LATIN1`,
  `LATIN-1`) converted byte by byte, its header dropped; an `encoding UTF-8` header dropped; bytes git does not take as
  UTF-8 read as ISO-8859-1 (`ops::in_utf8`, `ops::fix_invalid_utf8`).
- **Thread**: *background*: the last commit's as a retryable job, an older one's on the job queue.
- **Danger**: Confirm, because the commits get new ids and a pushed branch then needs a force push; said in the
  dialog.
- **Undo**: the last commit's reword is an amend, undone by `undo.undo`; an older commit's (`reword:` in the reflog) is
  refused by Undo (*Cannot undo "reword": only a commit, an amend, a reset, a checkout or a drop of commits can be
  undone. …*).
- **After**: *Reworded commit message*, or *Reworded abc1234 and rewrote the N commit(s) after it* (*; force push to
  update the remote* when pushed).
- **Refuses**: *"The commit message cannot be empty."*; *"Check out a branch to reword one of its older commits."*;
  *"Commit abc1234 is not part of '<branch>', so it cannot be reworded from here."*; *"A merge is in progress: finish
  or abort it before rewording a commit."*; the commit where a shallow clone's history stops, said before the dialog
  (`commit.amend`'s sentence, *Nothing was reworded: …*); the last commit during an operation, anywhere but at a rebase's `edit` stop
  of it, in the status bar before any dialog (decision D-B of the 0.34 plan): *"A rebase is in progress and is not
  stopped at an 'edit' of the last commit: …"*, *"A merge is in progress: git cannot amend the last commit during a
  merge. …"*, the same for a cherry-pick, a revert (*"amending the last commit would end the revert"*), a bisect and
  `git am`, each ending *"; nothing was reworded."*; an older commit when a commit to write again is in an encoding
  other than UTF-8 and ISO-8859-1 (*"Commit abc1234 is written in ISO-8859-2, which CtrlGit's reword does not convert:
  reword it from the interactive rebase editor, where git converts it; nothing was reworded."*), or with
  `i18n.commitEncoding` not UTF-8; the last commit moved since the dialog opened: *Reword failed: the last
  commit changed since the dialog opened (a commit or a checkout elsewhere), and nothing was reworded: open it again.*
  A hook that refuses the last commit's reword is said with *Retry without any hooks* (`hooks.retry-without-hooks`).
- **Uses**: `rebase.interactive`, `sync.force-push`, `hooks.retry-without-hooks`, `undo.undo`.
- **Tested by**: `tests/ops_workflows_e2e.rs::reword_of_the_last_commit_changes_only_its_message`,
  `tests/shallow_cut.rs::commit_reword__the_commit_a_shallow_clone_stops_at_is_refused`,
  `tests/shallow_cut.rs::commit_reword__a_first_commit_is_reworded_in_a_shallow_clone_too`,
  `app/e2e_tests/rewrite.rs::commit_reword__e2e_where_a_shallow_clone_stops_it_is_said_before_the_dialog`,
  `tests/ops_workflows_e2e.rs::reword_keeps_every_tree_across_an_ours_merge`,
  `tests/ops_workflows_e2e.rs::reword_rewrites_an_older_commit_keeping_content_author_and_merges`,
  `tests/reword_long_history.rs::rewording_a_commit_with_thousands_after_it_finishes`,
  `app/e2e_tests/rewrite.rs::e2e_graph_rewords_an_older_commit_through_a_rebase`,
  `app/e2e_tests/hooks.rs::e2e_the_last_commits_reword_refused_by_a_hook_is_retried_without_hooks`,
  `tests/reword_during_operation.rs::commit_reword__the_last_commit_at_a_rebase_s_edit_stop_is_reworded_and_kept_by_continue`,
  `tests/reword_during_operation.rs::commit_reword__the_last_commit_is_refused_at_every_other_stop_and_nothing_moves`,
  `app/e2e_tests/rewrite.rs::commit_reword__e2e_the_last_commit_is_named_at_an_edit_stop_and_refused_during_a_merge`,
  `tests/reword_encodings.rs::commit_reword__latin1_commits_are_written_again_in_utf8_as_git_rebase_writes_them`,
  `tests/reword_encodings.rs::commit_reword__a_commit_in_another_encoding_or_another_commit_encoding_is_refused`,
  `src/ops/tests.rs::commit_reword__a_commit_is_written_again_in_utf8_as_git_writes_it`,
  `crates/ctrlgit-core/tests/log_show_signature.rs::commit_reword__a_signed_commit_with_log_show_signature_reads_its_own_message`.
- **Differs**: no palette command edits the last commit's message, though it has a target without the mouse
  (`HEAD`): the feature-completeness skill (section 1) wants one; the entries are only the graph's menu
  (`graph/canvas.rs:3563`) and the inspector's commit (`inspector/mod.rs:1066`). *Git: Amend Last Commit…* also commits
  what is staged.

Acceptance:

- [ ] Rewording the last commit with a file staged changes only the message; the file stays staged.
- [ ] In a clone made with `--depth 3`, the third commit is refused naming *Fetch Full History*, and the two after it are
      reworded.
- [ ] Rewording a commit 3 commits back gives 4 new ids with the same trees, authors and dates, and the dialog said
      *the 3 commits after it*.
- [ ] A merge made with `-s ours` between them keeps its tree.
- [ ] With the commit on `origin/main` the dialog says *Already pushed: the branch will need a force push afterwards.*
- [ ] An empty message keeps *Save Message* / *Rewrite Commit* disabled.
- [ ] During a merge, rewording an older commit is refused with *A merge is in progress: finish or abort it before
      rewording a commit.*
- [ ] At a rebase's `edit` stop the last commit's dialog names the stop and saves the message there, again after the
      commit was amended at the stop; after a `reset HEAD^` there, and at a rebase stopped on a conflict, resolved and
      staged, the status bar refuses it and HEAD does not move.
- [ ] Rewording the oldest of three ISO-8859-1 commits writes the three as `git rebase -i` does, byte for byte but the
      committer: UTF-8, no `encoding` header.
- [ ] With `log.showSignature=true` in the repository and signed commits, the message read for the dialog is the
      commit's own (`third`), with no line of the signature's check; a drop of a signed commit there finishes.

### `commit.operation-message` — Message of a commit an operation stopped at

When a rebase, cherry-pick or revert stops, the operation panel shows the message of the commit being replayed, to
edit before continuing; for a merge, the merge commit's message.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::operation_detail(root, kind) -> Option<OperationDetail>` (the message from
  `rebase-merge/message`, `rebase-apply/final-commit` or `rebase-apply/msg`, or `MERGE_MSG`, through
  `ops::without_conflicts_comment`), drawn by `crate::inspector::operation_panel::render_operation_panel`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/message_box.rs` (`follow_the_operation`) with the step it belongs
  to, `OperationMessageKey` (`inspector/operation_panel.rs`); the message of a repository left in
  `CtrlGitApp::operation_messages`; continuing is `operation.continue-operation`.
- **Entry points**: the operation panel's **Message of commit abc1234** (*Commit Message* for a merge, *Patch Commit
  Message* for `am`), Summary and Description.
- **Offered when**: an operation is in progress.
- **Reads**: the message file, once per stop, with the refresh's operation detail.
- **Thread**: *background* read; *window* drawing.
- **After**: only git's trailing `# Conflicts:` block is left out (with `core.commentChar`); lines like `## Summary` or
  `#123` stay. For a *Squash* or *Fixup* the boxes show git's combined message with its comment lines, which
  **Continue** cuts. An edited message stays for as long as the operation is at the same step: when git or a hook
  refuses to go on (**Continue without hooks** uses it, with what was typed while the first try ran), after *Restart Conflicts*, while a fetch, a rename or a push
  changes the names of the branches, after a visit to another repository. At the next stop the next commit's message is
  loaded. One edited and not used goes to the previous messages (`commit.previous-messages`) when its step ends, its tab
  closes or CtrlGit does.
- **Uses**: `operation.continue-operation`, `rebase.interactive`, `pick.cherry-pick`, `pick.revert`,
  `hooks.stop-note`.
- **Tested by**: `app/e2e_tests/rewrite.rs::e2e_rebase_stop_lets_the_replayed_commit_message_be_edited`,
  `app/e2e_tests/changes.rs::e2e_an_edited_operation_message_survives_a_visit_to_another_repository`,
  `app/e2e_tests/written_messages.rs::operation_continue__a_merge_refused_by_a_hook_keeps_the_typed_message`,
  `app/e2e_tests/written_messages.rs::operation_continue__a_merge_refused_by_git_keeps_the_typed_message`,
  `app/e2e_tests/written_messages.rs::operation_continue__the_next_step_starts_from_gits_message`,
  `app/e2e_tests/written_messages.rs::operation_continue__what_is_typed_while_it_runs_stays`,
  `app/e2e_tests/written_messages.rs::operation_continue__a_refused_message_too_long_to_keep_stays`,
  `app/e2e_tests/written_messages.rs::operation_message__stays_when_the_step_is_not_read_once`,
  `app/e2e_tests/written_messages.rs::operation_message__a_fetch_a_rename_or_a_deleted_branch_keep_what_is_typed`,
  `app/e2e_tests/written_messages.rs::operation_message__of_a_step_that_ends_goes_to_the_history`,
  `tests/test_conflict_ops.rs::lines_starting_with_hash_stay_in_the_messages_written_in_the_app`,
  `tests/interactive_rebase_onto.rs::lines_starting_with_hash_stay_in_a_stopped_picks_message`.

Acceptance:

- [ ] A rebase stopped at a conflict on `abc1234` shows *Message of commit abc1234* with that commit's message.
- [ ] Editing it and continuing gives the replayed commit the edited message.
- [ ] A message line `#123 fixed` is shown and kept; git's `# Conflicts:` block is not shown.
- [ ] Leaving for another repository tab and coming back keeps the edited message.
- [ ] A merge whose `pre-commit` hook refuses *Commit and Merge* keeps the message typed, and **Continue without hooks**
      commits with it.
- [ ] The background fetch that moves `origin/main` while its merge is stopped leaves the message being typed.
