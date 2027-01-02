# Tags

Creating lightweight, annotated and signed tags, deleting them here and on the remote, pushing them, checking one out,
reading its details, and the remote tags: tags a remote has and this repository does not. The guide describes them in
[§3 Tags and Remote Tags](../../USER_GUIDE.md#tags-and-remote-tags). Every push or deletion on a remote goes to the
remote `git push` uses for the branch checked out (`ops::tag_remote`).

### `tag.create` — Create a tag

Creates a lightweight tag, an annotated one when a message is typed, or a signed one, at HEAD or at a commit.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::create_tag(root, name, at, message, sign) -> AppResult<()>`
- **Implemented in**: `PromptModal::CreateTag` (`crates/ctrlgit-ui/src/app/prompt_modal.rs`), opened by
  `SidebarAction::CreateTagPrompt` (`app/actions.rs`) and the graph's commit menu (`graph/canvas.rs`).
- **Entry points**: **Create Tag Here…** in a commit's menu (also on a detached HEAD chip, whose tooltip says
  *Right-click to create a branch or a tag here*); the **+** of the TAGS title in the sidebar (at the branch checked
  out); the palette.
- **Commands**: `PaletteCommand::CreateTag` (*Git: Create New Tag…*, at HEAD).
- **Asks**: **Create Tag**: **Tag name:**, **Message (optional, creates an annotated tag):**, *Sign tag with GPG / SSH
  key (-s)*; the button reads **Create Tag**, **Create Annotated Tag** or **Create Signed Tag**; *Cancel*. The name's
  problem is said under the field (*A tag named '<name>' already exists*, one taken in another case as `branch.create`,
  the rules of `ops::ref_name_problem`) and the
  button stays off.
- **Plan**: `git tag <name> <at>`; with a message `git tag -a -m <message> <name> <at>`; signed `git tag -s -m
  <message> <name> <at>` (an empty message when none is typed).
- **Thread**: background, queued (*Creating <kind> tag '<name>'*).
- **Danger**: None.
- **Undo**: not undone; `tag.delete`.
- **After**: *Created lightweight tag '<name>'*, *Created annotated tag '<name>'*, *Created signed tag '<name>'*; the
  badge shows on the commit.
- **Refuses**: palette: "Open a repository first", "The repository has no commit yet". git's refusal (no signing key,
  say): *Error: <message>*.
- **Uses**: `tag.push`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_graph_creates_a_tag_at_a_commit`,
  `branches.rs::e2e_annotated_and_signed_tag_creation_and_details`,
  `crates/ctrlgit-core/tests/test_repo.rs::test_tag_annotated_and_signed_crud`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::branch_tag_remote_and_pull_workflows_use_local_remotes`,
  `crates/ctrlgit-core/tests/branch_ops.rs::tag_create__a_branch_beside_a_tag_of_its_name_tags_the_branch`.

Acceptance:

- [ ] *Create Tag Here…* on commit `abc1234`, name `v1`, no message, runs `git tag v1 abc1234` and the status says
      *Created lightweight tag 'v1'*.
- [ ] A message `Release 1` turns the button into **Create Annotated Tag** and creates a tag object (`git cat-file -t
      v1` says `tag`).
- [ ] Ticking *Sign tag with GPG / SSH key (-s)* turns the button into **Create Signed Tag** and runs `git tag -s`.
- [ ] Typing the name of an existing tag shows *A tag named 'v1' already exists* and the button stays off.
- [ ] Without any commit *Git: Create New Tag…* is dimmed with "The repository has no commit yet".
- [ ] *Create Tag* on branch `b` beside a tag `b` tags the branch's commit.

### `tag.delete` — Delete a tag here

Deletes one tag, the tags picked in the sidebar, or every tag on a commit, from this repository only.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::delete_tag(root, name) -> AppResult<String>` (the sentence of what it did); what
  only the tags have: `ctrlgit_core::ops::commits_only_in(root, going: &[String]) -> AppResult<CommitsLeft>`
- **Implemented in**: `DestructiveAction::DeleteTags` (`crates/ctrlgit-ui/src/app/prompt_modal.rs`, through
  `request_destructive`), `PromptModal::DeleteAllTagsConfirm`; `SidebarAction::DeleteTag` / `DeleteTags`
  (`app/actions.rs`), `GraphAction::DeleteTag` (`app/graph_tab.rs`).
- **Entry points**: **Delete Tag…** in a tag's sidebar menu; **Delete Tag '<t>'…** in its graph menu; **Delete <n>
  tags** for the tags picked in TAGS; a commit's menu, submenu **Tags on This Commit** (`graph.commit-menu`): **Delete
  Tag '<t>'…** for each tag and **Delete All <n> Tags…** with two or more; the command palette (*Git: Delete Tag…*,
  then the tag). Every entry is red and comes last in its menu, after *Hide Tag '<t>' in Graph* (interface review
  0.33, X3).
- **Commands**: `PaletteCommand::DeleteTag`
- **Asks**: *Delete tag '<t>' from this repository? Undo can't bring it back.* followed by what the remotes' last tag
  lists say (`tags_on_remotes_said`, from the refresh's state, nothing read): *<remote> has it* (or *<a> and <b> have
  it*)*: the next fetch brings it back (git fetches the tags of the commits it gets); until then it is listed as a
  remote tag.*, *<remote> has it on another commit: a fetch may bring back the remote's; until then it is listed as a
  remote tag.*; for several tags, *A remote has '<t>'* (or *Remotes have <t1>, <t2>*)*: a fetch brings it back…* and
  *No remote has '<t>'* (or *the others*)*, as of the last fetch.*, *No remote has it, as of the last fetch.*, *Whether
  <remote> has it is not known: its tags have not been read yet (a Fetch reads them).* or *No remote is configured: no
  copy is kept anywhere.*; for a commit: **Delete All Tags on Commit**, the same sentence, **Delete All (<n> tags)** or
  *Cancel (Esc)*. What only the tag has, read on a thread while the question is open: *1 commit is in no other branch
  or tag, the last <hash> <subject>. Nothing will name it: until git cleans up, the Reflog or Find Lost Commits has
  it.*, or *No commit is left without a name.* The buttons are on meanwhile, and stay where they are when the answer
  comes.
- **Plan**: `git tag -d <name>`, one per tag.
- **Thread**: background, queued.
- **Danger**: Confirm, always: Undo cannot bring a tag back.
- **Undo**: not undone (the question says so); a tag still on the remote shows as a remote tag and comes back with
  `tag.restore`.
- **After**: *Deleted tag '<t>' (git tag <t> <id> brings it back)*, the id of the tag itself, so with its message and
  its signature, or *Deleted tags: …*; failure *Failed to delete tag '<t>': <message>*.
- **Uses**: `tag.remote-tags`, `tag.restore`.
- **Tested by**:
  `crates/ctrlgit-ui/src/app/e2e_tests/names_left.rs::tag_delete__e2e_says_the_commits_only_it_has_and_they_are_found_after`,
  `names_left.rs::tag_delete__e2e_the_buttons_stay_where_they_are_when_the_read_comes`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_deleting_all_tags_on_a_commit_asks_first`,
  `branches.rs::e2e_sidebar_picked_branches_and_tags_are_deleted_after_confirmation`,
  `crates/ctrlgit-core/tests/test_repo.rs::test_tag_annotated_and_signed_crud`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remote_tags.rs::tag_delete__a_tag_deleted_from_the_graph_stays_as_the_remotes_after_a_failed_background_fetch`,
  `remote_tags.rs::tag_delete__the_question_says_when_the_remotes_tags_were_never_read`,
  `crates/ctrlgit-ui/src/app/prompt_modal.rs::tag_delete__the_question_about_several_tags_says_each_in_the_right_number`,
  `crates/ctrlgit-ui/src/app/e2e_tests/palette.rs::stash_drop__e2e_the_palette_drops_a_stash_and_deletes_a_tag_asking_first`,
  `remote_tags.rs::tag_delete__a_tag_only_a_remote_has_is_deleted_from_that_remote_whatever_its_name`.

Acceptance:

- [ ] *Delete Tag…* on `v1` asks first; confirming runs `git tag -d v1` and the status says *Deleted
      tag 'v1'* with the command that brings it back.
- [ ] A tag alone on a commit: the question names the commit, and *Find Lost Commits* lists it after; a tag on a commit
      of a branch: the question says nothing of commits.
- [ ] *Cancel* in the question leaves `v1`.
- [ ] *Git: Delete Tag…* lists the tags and asks the same question first; with no tag it says *The repository has no
      tag*.
- [ ] Deleting all tags on a commit with `a` and `b` asks once, naming 2 tags, and deletes both.
- [ ] A tag deleted here that the remote has is then listed as a remote tag.
- [ ] Deleted from the graph in a clone whose second remote cannot be reached, `v1` stays listed as `origin`'s after
      the background fetch: the failing remote does not stop the others' lists from being read.
- [ ] In a repository whose remotes' tags were never read, the question says it is not known whether the remote
      has the tag.
- [ ] A tag only a remote named `upstream` has offers *Delete Tag from 'upstream'…*, whose question names `upstream`
      (`tag.delete-remote`).

### `tag.delete-remote` — Delete a tag on the remote

Deletes a tag on the remote tags go to; the local tag stays.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::delete_remote_tag(root, remote, tag) -> AppResult<()>`, the remote from
  `ops::tag_remote`.
- **Implemented in**: `CtrlGitApp::confirm_delete_remote_tag` (`crates/ctrlgit-ui/src/app.rs`),
  `PromptModal::DeleteRemoteTagConfirm` (`app/prompt_modal.rs`).
- **Entry points**: **Delete Tag from Remote…** in a tag's sidebar menu; **Delete Tag '<t>' from Remote…** in its graph
  menu and in the submenu **Tags on This Commit** of a commit's menu; on a tag only remotes have (`tag.remote-tags`),
  in the sidebar and the graph, **Delete Tag from '<remote>'…** for each remote that has it, whatever its name
  (interface review 0.33, B8); **Delete <n> tags on the remote** for remote tags picked. All red, last in their menu.
- **Offered when**: always for a local tag (the remote is `ops::tag_remote`'s); for a remote tag, one entry per remote
  that has it.
- **Asks**: **Confirm Delete Remote Tag**: *Delete Remote Tag '<t>'?*, *Are you sure you want to delete tag '<t>' from
  the remote '<remote>'?*, **Delete Tag from Remote** or *Cancel (Esc)*.
- **Plan**: `git push <remote> --delete refs/tags/<t>` (in full: a branch of the same name stays), `<remote>` the one
  the entry names for a remote tag.
- **Thread**: background.
- **Danger**: Destructive, for everyone who fetches; always asked. The local tag stays.
- **Undo**: not undone; push the tag again (`tag.push`).
- **After**: *Deleted remote tag '<t>' from <remote>*.
- **Refuses**: *Cannot delete remote tag '<t>': <reason>* when no remote can be chosen: *No remote is configured; add a
  remote first.*, *There are several remotes (<a>, <b>) and none is set for this branch: set remote.pushDefault.*
- **Uses**: `account.credential-prompt`, `ssh.passphrase-prompt`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_remote_branches_and_tags_are_deleted_on_the_remote_after_confirmation`,
  `crates/ctrlgit-core/tests/branch_ops.rs::deleting_a_remote_branch_or_tag_never_deletes_the_other_of_its_name`,
  `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::tags_go_to_the_remote_the_branch_pushes_to`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remote_tags.rs::tag_delete__a_tag_only_a_remote_has_is_deleted_from_that_remote_whatever_its_name`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::tag_delete_remote__e2e_asks_then_deletes_only_the_tag_on_the_remote`.

Acceptance:

- [ ] **Delete Tag from Remote** on `v1` runs `git push origin --delete refs/tags/v1` and the local `v1` stays.
- [ ] *Cancel (Esc)* leaves `refs/tags/v1` on the remote.
- [ ] A branch `v1` on the remote survives the deletion of the tag `v1`.
- [ ] With two remotes and no `remote.pushDefault` the status says *Cannot delete remote tag 'v1': …* and no dialog
      opens.
- [ ] A tag only `upstream` has (no remote named `origin`) offers *Delete Tag from 'upstream'…*, and its question asks
      about `upstream`.

### `tag.push` — Push tags

Pushes one tag, or the tags picked in the sidebar, to the remote the branch checked out pushes to.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::push_tag(root, name) -> AppResult<String>` (returns the remote).
- **Implemented in**: `CtrlGitApp::push_tags` (`crates/ctrlgit-ui/src/app/hooks.rs`).
- **Entry points**: **Push Tag to Remote** in a tag's sidebar menu; **Push tag '<t>'** in its graph menu; **Push <n>
  tags** for the tags picked in TAGS.
- **Plan**: `git push <remote> refs/tags/<name>`, one per tag, the remote chosen as `branch.<b>.pushRemote`,
  `remote.pushDefault`, `branch.<b>.remote`, then `origin` or the only remote. After a `pre-push` refusal it can run
  again without hooks, Git LFS objects uploaded first.
- **Thread**: background, queued (*Pushing tag '<t>'*, *Pushing <n> tags*); cancellable.
- **Danger**: None: a tag the remote already has with another commit is refused by git.
- **Undo**: not undone; `tag.delete-remote`.
- **After**: *Pushed tag '<t>' to <remote>*; several: *Pushed tags: …* naming the ones that failed; the CI of their
  commits is read again.
- **Refuses**: *Failed to push tag '<t>': <message>*; the remote choice's *There are several remotes (<a>, <b>) and
  none is set for this branch: set remote.pushDefault.*
- **Uses**: `hooks.retry-without-hooks`, `account.credential-prompt`, `ssh.passphrase-prompt`, `ci.status`.
- **Tested by**: `crates/ctrlgit-core/tests/ops_workflows_e2e.rs::tags_go_to_the_remote_the_branch_pushes_to`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_remote_branches_and_tags_are_deleted_on_the_remote_after_confirmation`,
  `crates/ctrlgit-ui/src/app/e2e_tests/hooks.rs::e2e_a_force_push_a_push_to_and_a_tag_refused_by_pre_push_are_pushed_without_hooks`,
  `crates/ctrlgit-ui/src/app/e2e_tests/ci.rs::e2e_a_tag_pushed_reads_its_commit_again`.
- **Differs**: no palette command pushes a tag, and nothing pushes every tag at once (`git push --tags`): only the
  tags picked, one `git push` each (`crates/ctrlgit-ui/src/app/hooks.rs:985`).

Acceptance:

- [ ] *Push Tag to Remote* on `v1` runs `git push origin refs/tags/v1` and the status says *Pushed tag 'v1' to origin*.
- [ ] A branch whose `branch.<b>.pushRemote` is `fork` pushes its tags to `fork`.
- [ ] Picking `local1` and `local2` and *Push 2 tags* puts both on the remote; the status starts with *Pushed tags:*.
- [ ] With several remotes and none set the status says *set remote.pushDefault* and nothing is pushed.

### `tag.checkout` — Check out a tag

Checks out the commit a tag points to, on a detached HEAD.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::checkout(root, tag) -> AppResult<String>`
- **Implemented in**: `SidebarAction::CheckoutTag` (`crates/ctrlgit-ui/src/app/actions.rs`) through
  `CtrlGitApp::checkout_branch`.
- **Entry points**: **Check Out Tag (Detached HEAD)** in a tag's sidebar menu and in its graph menu; **Check Out Tag
  '<t>' (Detached HEAD)** in a commit's menu.
- **Plan**: `git checkout <tag>`, which detaches HEAD (`refs/tags/<tag>` when a branch or the stash has its name: git
  takes the branch first); with autostash as `branch.checkout-with-changes`.
- **Thread**: background, queued; cancellable.
- **Danger**: None.
- **Undo**: `undo.undo` checks the branch out again.
- **After**: *Checked out '<tag>'*; HEAD is detached, the palette's branch commands say "HEAD is not on a branch".
- **Refuses**: *Checkout failed: <git's message>*. A tag on no commit, before git runs (`RepoState::on_no_commit`): the
  sidebar menu's **Check Out Tag (Detached HEAD)** and **Create Branch Here…** are off with *The tag <t> is on no commit:
  it names a folder of files* (or *a file*: then **Compare with '<branch>'** and **Export Tag as Archive…** too, which git
  does for a folder); a double click or `Enter` says it with *Nothing was checked out.* Push, hide and delete stay.
- **Settings**: `ctrlgit.checkout.autostash`.
- **Uses**: `branch.checkout-with-changes`, `branch.create`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_sidebar_checks_out_a_tag`,
  `crates/ctrlgit-core/tests/branch_ops.rs::tag_checkout__a_tag_beside_a_branch_or_the_stash_of_its_name_detaches_at_the_tag`,
  `crates/ctrlgit-ui/src/branch_menu.rs::tag_checkout__a_tag_beside_a_branch_or_the_stash_of_its_name_is_named_in_full`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::tag_checkout__a_tag_beside_a_branch_of_its_name_detaches_at_the_tag`,
  `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::tag_checkout__a_tag_on_no_commit_is_refused_before_git_runs`.

Acceptance:

- [ ] *Check Out Tag (Detached HEAD)* on `v1` runs `git checkout v1` and `git symbolic-ref -q HEAD` then fails.
- [ ] Undo afterwards puts the branch checked out before back.
- [ ] After it *Git: Push to Remote* is dimmed with "HEAD is not on a branch".
- [ ] *Check Out Tag* `b` beside a branch `b` detaches HEAD at the tag's commit.
- [ ] On a tag made with `git tag t HEAD^{tree}` it is off, with the reason, and a double click runs no git.

### `tag.remote-tags` — Remote tags

Tags a remote has and this repository does not (deleted here, or never fetched) stay visible, apart from local tags;
a local tag says whether the remotes have it, on its commit or on another one.

- **Kind**: View
- **Function**: `ctrlgit_core::remote_tags::refresh_remote_tags(root)` (`git ls-remote --tags <remote>`, one per
  remote that *Fetch All* asks: one with `remote.<name>.skipFetchAll` or `skipDefaultUpdate` is left out, after a fetch, a clone and a background fetch, even when the fetch of another remote failed, then
  `refresh_remote_tags_except` without the remotes that failed; never after a cancelled one) and `refresh_remote_tags_of(root, Some(remote))` (the remote a pull fetched from, after a pull
  that fetched, and the remote of the sidebar's *Fetch* on one remote, `ops::fetch_remote_named`; targeted review of
  0.33, minor 5); `remote_tags::remote_tags_seen(root, local_tags)` at the refresh, from the
  cache `ctrlgit/remote-tags` (`docs/spec/data.md`): `RepoState::remote_only_tags`, `RepoState::tags_on_remotes`
  (per local tag, the remotes with it on the same commit and those with it on another), and
  `RepoState::remote_tag_lists_read` (the remotes whose list was read at least once).
- **Implemented in**: the TAGS rows of `crates/ctrlgit-ui/src/sidebar/mod.rs`; the badges of `graph/canvas.rs`
  (`tag_mark`, `tag_on_remotes_said`).
- **Reads**: the remote's tag list, on the fetch's thread; nothing per frame.
- **Entry points**: the TAGS section and the graph.
- **After**: in the graph a dashed, dimmed badge with a cloud icon on its commit (menu titled *Remote tag: <t>*, *Only on
  <remotes>*); in TAGS a row with a cloud icon and the remotes' names, tooltip *'<t>' exists only on <remotes> (deleted
  locally or never fetched).* and *Double-click to restore it, right-click for more*. The eye hides it in the graph.
  A local tag a remote has on the same commit has a cloud at the right of its badge and of its TAGS row, tooltip *Also
  on <remotes>*; one a remote has on another commit a warning icon instead, tooltip *On <remote> '<t>' points to
  <short>, not to this commit: pushing it is refused* (Matteo's choice, 14/12/2026). In the list of a commit's labels
  (the graph's *N more labels*), such a tag's row has the same tooltip (targeted review of 0.33, minor 3). The menu of a tag only remotes
  have ends, in red, with **Delete Tag from '<remote>'…** for each remote that has it, whatever its name
  (`tag.delete-remote`; interface review 0.33).
- **Uses**: `sync.fetch`, `sync.background-fetch`, `sync.pull`, `repo.clone`, `tag.restore`, `tag.delete-remote`,
  `graph.hide-ref`.
- **Tested by**: `crates/ctrlgit-core/tests/refresh_ops.rs::tags_deleted_locally_stay_visible_as_remote_tags_until_restored`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_tag_deleted_locally_is_listed_as_remote_tag_and_can_be_restored`,
  `refresh_ops.rs::tag_remote_tags__a_background_fetch_failing_for_one_remote_still_lists_the_others`,
  `refresh_ops.rs::tag_remote_tags__a_fetch_failing_for_one_remote_still_lists_the_others`,
  `refresh_ops.rs::tag_remote_tags__a_pull_lists_the_remotes_tags`,
  `refresh_ops.rs::tag_remote_tags__a_clone_lists_the_remotes_tags`,
  `refresh_ops.rs::tag_remote_tags__a_local_tag_says_which_remotes_have_it_and_where`,
  `refresh_ops.rs::tag_remote_tags__a_remote_without_tags_is_read_and_older_lines_still_read`,
  `refresh_ops.rs::tag_remote_tags__a_pushed_tag_does_not_count_as_the_remotes_list_read`,
  `refresh_ops.rs::tag_remote_tags__a_fetch_of_an_unreachable_only_remote_lists_nothing`,
  `refresh_ops.rs::tag_remote_tags__a_parallel_fetch_failing_for_one_remote_still_lists_the_others`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remote_tags.rs::tag_remote_tags__a_published_tag_has_a_cloud_and_a_moved_one_a_warning`,
  `refresh_ops.rs::tag_remote_tags__fetching_one_remote_lists_its_tags`,
  `remote_tags.rs::tag_remote_tags__a_marked_tag_among_a_commits_labels_says_what_the_remote_has`.

Acceptance:

- [ ] After `git tag -d v1` and a fetch, `v1` is listed under TAGS with the remote's name.
- [ ] Its graph badge is drawn on the commit `v1` points to.
- [ ] Once restored it is listed as a local tag only.
- [ ] After a clone, a pull that fetched, or a fetch or background fetch where one remote failed, the other remotes'
      tags are listed.
- [ ] *Fetch* on `origin` in the sidebar reads `origin`'s tag list, and no other remote's.
- [ ] A local tag pushed to `origin` has a cloud in the graph and in TAGS; one `origin` has on another commit has a
      warning icon and says the commit there.
- [ ] A remote with no tags counts as read; a cache written by an older version is still read.

### `tag.restore` — Restore a remote tag

Fetches back, as a local tag, a tag only a remote has.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::fetch_remote_tag(root, remote, tag) -> AppResult<NotEntered>`
- **Implemented in**: `CtrlGitApp::restore_remote_tag` (`crates/ctrlgit-ui/src/app.rs`).
- **Entry points**: double-click a remote tag's row; **Restore Tag from <remote>** in its sidebar menu; **Restore tag
  '<t>' from <remote>** in its graph menu (the first remote that has it).
- **Plan**: `git fetch --no-write-fetch-head <remote> refs/tags/<t>:refs/tags/<t>`; then the submodules, as `sync.fetch`.
- **Thread**: background, as a git action (*Restore tag*); cancellable.
- **Danger**: None.
- **Undo**: not undone; `tag.delete`.
- **After**: *Restore tag completed*; failure *Restore tag failed: <message>*.
- **Refuses**: "A Git operation is already running".
- **Uses**: `account.credential-prompt`, `ssh.passphrase-prompt`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_tag_deleted_locally_is_listed_as_remote_tag_and_can_be_restored`,
  `crates/ctrlgit-core/tests/refresh_ops.rs::tags_deleted_locally_stay_visible_as_remote_tags_until_restored`.

Acceptance:

- [ ] Double-clicking the remote tag `v1` runs `git fetch --no-write-fetch-head origin refs/tags/v1:refs/tags/v1`.
- [ ] Afterwards `refs/tags/v1` exists here and points to the remote's commit.
- [ ] `FETCH_HEAD` is not written.

### `tag.details` — Tag details

Shows what a tag is: its kind, its commit, and for an annotated or signed tag its tagger, message and signature.

- **Kind**: View
- **Function**: `ctrlgit_core::ops::read_tag_detail(root, tag) -> AppResult<TagDetail>`
- **Implemented in**: `CtrlGitApp::open_tag_detail` (`crates/ctrlgit-ui/src/app.rs`), `PromptModal::TagDetail`
  (`app/prompt_modal.rs`).
- **Entry points**: **View Tag Details...** in a tag's sidebar or graph menu.
- **Reads**: the tag with `git for-each-ref`, and `git verify-tag -v <t>` for a signed one, on a thread (gpg can be
  slow); the dialog opens once read. A tag of a tag, which `for-each-ref` peels only once before Git 2.44 (its peeled
  type is `tag`), is peeled to the end by `git rev-parse <t>^{}`: one process more, only for such a tag and only with
  a git older than 2.44 (a newer one gives its commit already).
- **After**: **Tag Details**: the name and *(Lightweight Tag)*, *(Annotated Tag)* or *(Signed Tag)*, *Target Commit:* (*Target (a folder of files, no commit):*, *Target (a file, no commit):*),
  for an annotated tag *Tagger:*, its date and message, for a signed one the signature's state and signer.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/branches.rs::e2e_annotated_and_signed_tag_creation_and_details`,
  `crates/ctrlgit-core/tests/test_repo.rs::test_tag_annotated_and_signed_crud`,
  `crates/ctrlgit-core/tests/refresh_ops.rs::tag_details__a_tag_of_a_tag_gives_the_commit_with_every_git`,
  `refresh_ops.rs::tag_details__a_tag_on_no_commit_says_what_it_names`.

Acceptance:

- [ ] For a lightweight tag the dialog says *(Lightweight Tag)* and the commit's first 8 characters.
- [ ] For a tag of a tag, *Target Commit:* is the commit both point to, with Git 2.39 as with the newest.
- [ ] For an annotated tag it shows *Tagger:* and the message.
- [ ] `git verify-tag` runs only for a signed tag, never on the window's thread.
