# The catalog of features

Every feature, one card each, 338 in all. The template and the rules of the cards are in the
feature contract. This index is written by `catalog.py --index`: change a status here in the commit that
earns it, and run the script again after adding or renaming a card; the statuses are kept. A card with a
**Differs** line is *Differs*; when the line goes, it becomes *Documented*. The milestone is the roadmap's.

| File | Area | Cards |
| --- | --- | --- |
| [account.md](account.md) | Hosting accounts and credentials | 10 |
| [ai.md](ai.md) | AI assistant | 7 |
| [app.md](app.md) | The window and its tools | 18 |
| [bisect.md](bisect.md) | Bisect | 4 |
| [branch.md](branch.md) | Branches | 17 |
| [changes.md](changes.md) | Working changes | 14 |
| [ci.md](ci.md) | CI status | 4 |
| [commit.md](commit.md) | Writing a commit | 10 |
| [compare.md](compare.md) | Compare | 6 |
| [conflict.md](conflict.md) | Conflicts | 12 |
| [diff.md](diff.md) | Diff | 26 |
| [forge.md](forge.md) | A repository's hosting service | 5 |
| [graph.md](graph.md) | Commit graph | 17 |
| [history.md](history.md) | A file through time | 7 |
| [hooks.md](hooks.md) | Git hooks | 5 |
| [large-repo.md](large-repo.md) | Very large repositories | 12 |
| [lfs.md](lfs.md) | Git LFS | 12 |
| [merge.md](merge.md) | Merge | 2 |
| [operation.md](operation.md) | Operation in progress | 7 |
| [patch.md](patch.md) | Patches and archives | 5 |
| [pick.md](pick.md) | Cherry-pick and revert | 2 |
| [pr.md](pr.md) | Pull requests and merge requests | 6 |
| [rebase.md](rebase.md) | Rebase | 5 |
| [reflog.md](reflog.md) | Reflog and lost commits | 10 |
| [remote.md](remote.md) | Remotes | 7 |
| [repo.md](repo.md) | Repositories | 24 |
| [reset.md](reset.md) | Reset | 3 |
| [settings.md](settings.md) | Settings | 12 |
| [ssh.md](ssh.md) | SSH keys, connections, passphrases and known hosts | 8 |
| [stash.md](stash.md) | Stashes | 14 |
| [submodule.md](submodule.md) | Submodules | 17 |
| [sync.md](sync.md) | Fetch, pull and push | 12 |
| [tag.md](tag.md) | Tags | 8 |
| [undo.md](undo.md) | Undo and Redo | 2 |
| [worktree.md](worktree.md) | Worktrees | 8 |

## Hosting accounts and credentials

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`account.connect`](account.md#accountconnect--connect-a-hosting-account) | Connect a hosting account | Operation | — | Documented |
| [`account.sign-in-with-browser`](account.md#accountsign-in-with-browser--sign-in-with-git-credential-manager) | Sign in with Git Credential Manager | Operation | — | Documented |
| [`account.test-connection`](account.md#accounttest-connection--test-an-accounts-connection) | Test an account's connection | Read | — | Documented |
| [`account.self-hosted-server`](account.md#accountself-hosted-server--add-a-self-hosted-server) | Add a self-hosted server | Derivation | — | Documented |
| [`account.token-for-git`](account.md#accounttoken-for-git--the-accounts-token-for-git-over-https) | The account's token for git over HTTPS | Derivation | — | Documented |
| [`account.api-token`](account.md#accountapi-token--the-token-of-a-services-api) | The token of a service's API | Read | — | Documented |
| [`account.credential-prompt`](account.md#accountcredential-prompt--git-asks-a-user-name-or-a-password) | Git asks a user name or a password | View | — | Documented |
| [`account.saved-credentials`](account.md#accountsaved-credentials--saved-credentials-and-forget-saved-credentials) | Saved credentials and Forget Saved Credentials | Operation | M4 | Differs |
| [`account.secret-storage`](account.md#accountsecret-storage--where-the-secrets-are-kept) | Where the secrets are kept | Derivation | — | Documented |
| [`account.browse-repositories`](account.md#accountbrowse-repositories--repositories-of-an-account) | Repositories of an account | View | — | Documented |

## AI assistant

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`ai.toggle`](ai.md#aitoggle--turn-the-ai-on-or-off) | Turn the AI on or off | Operation | — | Documented |
| [`ai.provider`](ai.md#aiprovider--choose-the-ai-provider) | Choose the AI provider | Derivation | — | Documented |
| [`ai.models`](ai.md#aimodels--list-the-providers-models) | List the provider's models | Read | — | Documented |
| [`ai.commit-message`](ai.md#aicommit-message--generate-a-commit-message-with-ai) | Generate a commit message with AI | Operation | M3 | Documented |
| [`ai.confirm-send`](ai.md#aiconfirm-send--confirm-before-sending-to-the-ai) | Confirm before sending to the AI | View | — | Documented |
| [`ai.secret-check`](ai.md#aisecret-check--what-is-never-sent-to-the-ai) | What is never sent to the AI | Derivation | — | Documented |
| [`ai.test-connection`](ai.md#aitest-connection--test-the-ai-connection) | Test the AI connection | Read | — | Documented |

## The window and its tools

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`app.command-palette`](app.md#appcommand-palette--command-palette) | Command palette | View | — | Documented |
| [`app.palette-ranking`](app.md#apppalette-ranking--order-of-the-palettes-commands) | Order of the palette's commands | Derivation | — | Documented |
| [`app.quick-open`](app.md#appquick-open--quick-file-open) | Quick file open | View | — | Documented |
| [`app.menu-bar`](app.md#appmenu-bar--the-menus-of-the-title-bar) | The menus of the title bar | View | — | Documented |
| [`app.toggle-sidebar`](app.md#apptoggle-sidebar--show-or-hide-the-sidebar) | Show or hide the sidebar | Operation | M5 | Differs |
| [`app.toggle-inspector`](app.md#apptoggle-inspector--show-or-hide-the-inspector) | Show or hide the inspector | Operation | M5 | Differs |
| [`app.show-graph`](app.md#appshow-graph--show-the-graph) | Show the graph | Operation | — | Documented |
| [`app.show-working-changes`](app.md#appshow-working-changes--show-the-working-changes) | Show the working changes | Operation | M1 | Documented |
| [`app.zoom`](app.md#appzoom--zoom-the-interface) | Zoom the interface | Operation | — | Documented |
| [`app.git-console`](app.md#appgit-console--git-console) | Git Console | View | — | Documented |
| [`app.terminal-drawer`](app.md#appterminal-drawer--integrated-terminal) | Integrated terminal | View | M5 | Documented |
| [`app.status-message`](app.md#appstatus-message--status-message) | Status message | View | — | Documented |
| [`app.startup-animation`](app.md#appstartup-animation--startup-animation) | Startup animation | View | — | Documented |
| [`app.update-check`](app.md#appupdate-check--check-for-a-new-version) | Check for a new version | Read | — | Documented |
| [`app.material-file-icons`](app.md#appmaterial-file-icons--material-file-and-folder-icons) | Material file and folder icons | Derivation | — | Documented |
| [`app.window-state`](app.md#appwindow-state--window-size-position-and-panel-widths-kept) | Window size, position and panel widths kept | Operation | — | Documented |
| [`app.quit`](app.md#appquit--quit-ctrlgit) | Quit CtrlGit | Operation | — | Documented |
| [`app.context-menus`](app.md#appcontext-menus--right-click-menus-that-name-what-they-act-on) | Right-click menus that name what they act on | View | — | Documented |

## Bisect

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`bisect.start`](bisect.md#bisectstart--start-a-bisect) | Start a bisect | Operation | — | Documented |
| [`bisect.mark`](bisect.md#bisectmark--mark-a-commit-good-bad-or-skipped) | Mark a commit good, bad or skipped | Operation | — | Documented |
| [`bisect.stop`](bisect.md#bisectstop--stop-the-bisect) | Stop the bisect | Operation | — | Documented |
| [`bisect.view`](bisect.md#bisectview--the-bisect-view) | The Bisect view | View | M5 | Differs |

## Branches

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`branch.checkout`](branch.md#branchcheckout--check-out-a-local-branch) | Check out a local branch | Operation | — | Documented |
| [`branch.checkout-with-changes`](branch.md#branchcheckout-with-changes--check-out-or-create-a-branch-with-uncommitted-changes) | Check out or create a branch with uncommitted changes | Operation | — | Documented |
| [`branch.track-remote`](branch.md#branchtrack-remote--check-out-a-remote-branch-as-its-local-branch) | Check out a remote branch as its local branch | Operation | — | Documented |
| [`branch.reset-local-to-remote`](branch.md#branchreset-local-to-remote--reset-the-local-branch-to-its-remote-branch) | Reset the local branch to its remote branch | Operation | — | Documented |
| [`branch.file-in-use`](branch.md#branchfile-in-use--a-file-in-use-during-a-checkout) | A file in use during a checkout | View | — | Documented |
| [`branch.cancelled-checkout`](branch.md#branchcancelled-checkout--a-checkout-stopped-halfway) | A checkout stopped halfway | Operation | — | Documented |
| [`branch.create`](branch.md#branchcreate--create-a-branch) | Create a branch | Operation | — | Documented |
| [`branch.rename`](branch.md#branchrename--rename-a-branch) | Rename a branch | Operation | — | Documented |
| [`branch.delete`](branch.md#branchdelete--delete-a-local-branch) | Delete a local branch | Operation | — | Documented |
| [`branch.delete-several`](branch.md#branchdelete-several--delete-several-local-branches-together) | Delete several local branches together | Operation | — | Documented |
| [`branch.delete-remote`](branch.md#branchdelete-remote--delete-a-branch-on-its-remote) | Delete a branch on its remote | Operation | M1 | Documented |
| [`branch.set-upstream`](branch.md#branchset-upstream--set-the-upstream-of-a-branch-without-pushing) | Set the upstream of a branch without pushing | Operation | — | Documented |
| [`branch.unset-upstream`](branch.md#branchunset-upstream--stop-a-branch-tracking-its-upstream) | Stop a branch tracking its upstream | Operation | — | Documented |
| [`branch.fast-forward`](branch.md#branchfast-forward--fast-forward-a-branch) | Fast-forward a branch | Operation | — | Documented |
| [`branch.clean-up`](branch.md#branchclean-up--clean-up-merged-and-gone-branches) | Clean up merged and gone branches | Operation | — | Documented |
| [`branch.tracking-status`](branch.md#branchtracking-status--ahead-and-behind-of-each-branch) | Ahead and behind of each branch | View | — | Documented |
| [`branch.drag-and-drop`](branch.md#branchdrag-and-drop--drag-a-branch-onto-another) | Drag a branch onto another | View | — | Documented |

## Working changes

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`changes.show`](changes.md#changesshow--working-changes-lists) | Working changes lists | View | — | Documented |
| [`changes.stage`](changes.md#changesstage--stage-files-folders-or-everything) | Stage files, folders or everything | Operation | — | Documented |
| [`changes.unstage`](changes.md#changesunstage--unstage-files-folders-or-everything) | Unstage files, folders or everything | Operation | — | Documented |
| [`changes.discard`](changes.md#changesdiscard--discard-unstaged-changes-of-files-folders-or-the-whole-list) | Discard unstaged changes of files, folders or the whole list | Operation | — | Documented |
| [`changes.discard-all`](changes.md#changesdiscard-all--discard-all-changes-back-to-the-last-commit) | Discard all changes back to the last commit | Operation | — | Documented |
| [`changes.stage-lines`](changes.md#changesstage-lines--stage-or-unstage-selected-lines-and-hunks) | Stage or unstage selected lines and hunks | Operation | — | Documented |
| [`changes.discard-lines`](changes.md#changesdiscard-lines--discard-selected-lines-or-a-hunk) | Discard selected lines or a hunk | Operation | — | Documented |
| [`changes.selected-patch`](changes.md#changesselected-patch--patch-of-selected-lines) | Patch of selected lines | Derivation | — | Documented |
| [`changes.restore-file`](changes.md#changesrestore-file--restore-a-file-as-a-commit-or-a-branch-has-it) | Restore a file as a commit or a branch has it | Operation | — | Documented |
| [`changes.mark-locally-ignored`](changes.md#changesmark-locally-ignored--mark-a-file-assume-unchanged-or-skip-worktree) | Mark a file assume-unchanged or skip-worktree | Operation | — | Documented |
| [`changes.manage-locally-ignored`](changes.md#changesmanage-locally-ignored--locally-ignored-files-dialog) | Locally Ignored Files dialog | View | — | Documented |
| [`changes.clear-locally-ignored`](changes.md#changesclear-locally-ignored--clear-every-assume-unchanged-or-skip-worktree-mark) | Clear every assume-unchanged or skip-worktree mark | Operation | M5 | Differs |
| [`changes.add-to-gitignore`](changes.md#changesadd-to-gitignore--add-a-file-extension-or-folder-to-gitignore) | Add a file, extension or folder to .gitignore | Operation | — | Documented |
| [`changes.refresh-git-view`](changes.md#changesrefresh-git-view--repair-gits-file-status) | Repair Git's file status | Operation | — | Documented |

## CI status

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`ci.status`](ci.md#cistatus--read-the-ci-status-of-commits) | Read the CI status of commits | Read | — | Documented |
| [`ci.marks`](ci.md#cimarks--ci-marks) | CI marks | View | — | Documented |
| [`ci.refresh`](ci.md#cirefresh--refresh-the-ci-status) | Refresh the CI status | Operation | — | Documented |
| [`ci.toggle`](ci.md#citoggle--show-or-hide-the-ci-status) | Show or hide the CI status | Operation | — | Documented |

## Writing a commit

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`commit.create`](commit.md#commitcreate--commit-the-staged-changes) | Commit the staged changes | Operation | — | Documented |
| [`commit.commit-and-push`](commit.md#commitcommit-and-push--commit-and-push) | Commit and push | Operation | — | Documented |
| [`commit.amend`](commit.md#commitamend--amend-the-last-commit) | Amend the last commit | Operation | — | Documented |
| [`commit.template`](commit.md#committemplate--commit-template) | Commit template | Read | — | Documented |
| [`commit.previous-messages`](commit.md#commitprevious-messages--previous-commit-messages) | Previous commit messages | View | — | Documented |
| [`commit.co-authors`](commit.md#commitco-authors--add-a-co-author) | Add a co-author | View | — | Documented |
| [`commit.sign`](commit.md#commitsign--sign-off-and-signing-of-the-commit) | Sign-off and signing of the commit | View | — | Documented |
| [`commit.setup-note`](commit.md#commitsetup-note--what-is-missing-before-git-refuses-the-commit) | What is missing before git refuses the commit | View | — | Documented |
| [`commit.reword`](commit.md#commitreword--edit-any-commit-message) | Edit any commit message | Operation | M4 | Differs |
| [`commit.operation-message`](commit.md#commitoperation-message--message-of-a-commit-an-operation-stopped-at) | Message of a commit an operation stopped at | View | — | Documented |

## Compare

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`compare.show`](compare.md#compareshow--the-compare-tab) | The Compare tab | View | — | Documented |
| [`compare.pick-revisions`](compare.md#comparepick-revisions--choose-the-two-revisions) | Choose the two revisions | Read | — | Documented |
| [`compare.read-diffs`](compare.md#compareread-diffs--read-the-diffs-of-the-stream-as-they-scroll) | Read the diffs of the stream as they scroll | Read | — | Documented |
| [`compare.two-commits`](compare.md#comparetwo-commits--compare-two-commits-from-the-graph) | Compare two commits from the graph | View | — | Documented |
| [`compare.edit-file`](compare.md#compareedit-file--edit-a-file-from-compare) | Edit a file from Compare | Operation | M6 | Documented |
| [`compare.range-diff`](compare.md#comparerange-diff--range-diff-two-versions-of-a-branch) | Range-diff: two versions of a branch | View | — | Documented |

## Conflicts

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`conflict.list`](conflict.md#conflictlist--the-conflicted-files) | The conflicted files | View | — | Documented |
| [`conflict.resolve`](conflict.md#conflictresolve--the-3-way-merge-tool) | The 3-way merge tool | View | M6 | Documented |
| [`conflict.save`](conflict.md#conflictsave--save-the-output-and-mark-the-file-resolved) | Save the Output and mark the file resolved | Operation | M3 | Documented |
| [`conflict.mark-resolved`](conflict.md#conflictmark-resolved--mark-files-resolved-as-they-are-on-disk) | Mark files resolved as they are on disk | Operation | M3 | Documented |
| [`conflict.use-side`](conflict.md#conflictuse-side--use-the-current-or-the-incoming-version) | Use the current or the incoming version | Operation | — | Documented |
| [`conflict.keep-base`](conflict.md#conflictkeep-base--keep-the-base-version) | Keep the base version | Operation | — | Documented |
| [`conflict.restart`](conflict.md#conflictrestart--put-the-conflicts-back) | Put the conflicts back | Operation | — | Documented |
| [`conflict.open-in-merge-tool`](conflict.md#conflictopen-in-merge-tool--open-a-conflict-in-the-external-merge-tool) | Open a conflict in the external merge tool | Operation | M3 | Documented |
| [`conflict.rerere-run`](conflict.md#conflictrerere-run--apply-the-recorded-resolutions) | Apply the recorded resolutions | Operation | M3 | Documented |
| [`conflict.rerere-toggle`](conflict.md#conflictrerere-toggle--turn-the-reuse-of-recorded-resolutions-on-or-off) | Turn the reuse of recorded resolutions on or off | Operation | M5 | Differs |
| [`conflict.resolve-with-ai`](conflict.md#conflictresolve-with-ai--resolve-the-conflicts-with-the-ai) | Resolve the conflicts with the AI | Operation | M4 | Differs |
| [`conflict.whole-sides`](conflict.md#conflictwhole-sides--conflicts-with-each-side-whole) | Conflicts with each side whole | Derivation | — | Documented |

## Diff

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`diff.show`](diff.md#diffshow--show-the-diff-of-a-changed-file) | Show the diff of a changed file | View | M4 | Differs |
| [`diff.read-file-diff`](diff.md#diffread-file-diff--read-the-diff-of-a-file) | Read the diff of a file | Read | — | Documented |
| [`diff.text-diff`](diff.md#difftext-diff--line-diffs-and-whitespace-only-changes) | Line diffs and whitespace-only changes | Derivation | — | Documented |
| [`diff.changed-words`](diff.md#diffchanged-words--changed-words-inside-replaced-lines) | Changed words inside replaced lines | Derivation | — | Documented |
| [`diff.syntax-highlighting`](diff.md#diffsyntax-highlighting--syntax-colours-of-diffs-and-files) | Syntax colours of diffs and files | Derivation | — | Documented |
| [`diff.overview-ruler`](diff.md#diffoverview-ruler--overview-ruler) | Overview ruler | View | — | Documented |
| [`diff.word-wrap`](diff.md#diffword-wrap--word-wrap) | Word wrap | Operation | — | Documented |
| [`diff.encoding`](diff.md#diffencoding--read-a-diff-or-file-in-another-encoding) | Read a diff or file in another encoding | Read | — | Documented |
| [`diff.guess-encoding`](diff.md#diffguess-encoding--guess-the-encoding-of-a-text) | Guess the encoding of a text | Derivation | — | Documented |
| [`diff.find`](diff.md#difffind--find-in-the-file-shown) | Find in the file shown | View | — | Documented |
| [`diff.step-change`](diff.md#diffstep-change--previous-and-next-change) | Previous and next change | View | — | Documented |
| [`diff.select-text`](diff.md#diffselect-text--select-and-copy-text) | Select and copy text | View | — | Documented |
| [`diff.step-file`](diff.md#diffstep-file--previous-and-next-file) | Previous and next file | View | — | Documented |
| [`diff.file-view`](diff.md#difffile-view--show-a-file) | Show a file | View | M3 | Documented |
| [`diff.markdown-preview`](diff.md#diffmarkdown-preview--markdown-preview) | Markdown preview | View | — | Documented |
| [`diff.markdown-link`](diff.md#diffmarkdown-link--follow-a-link-of-the-markdown-preview) | Follow a link of the Markdown preview | View | — | Documented |
| [`diff.mermaid-diagrams`](diff.md#diffmermaid-diagrams--mermaid-diagrams-in-the-markdown-preview) | Mermaid diagrams in the Markdown preview | View | not planned | Differs |
| [`diff.image-diff`](diff.md#diffimage-diff--image-diff) | Image diff | View | — | Documented |
| [`diff.hex-diff`](diff.md#diffhex-diff--hex-diff) | Hex diff | View | M5 | Documented |
| [`diff.hex-compare`](diff.md#diffhex-compare--compare-two-binaries-byte-by-byte) | Compare two binaries byte by byte | Derivation | — | Documented |
| [`diff.lfs-from-cache`](diff.md#difflfs-from-cache--read-a-git-lfs-file-from-the-local-cache) | Read a Git LFS file from the local cache | Read | — | Documented |
| [`diff.edit-file`](diff.md#diffedit-file--edit-a-file-in-ctrlgit) | Edit a file in CtrlGit | Operation | M6 | Documented |
| [`diff.save-version-as`](diff.md#diffsave-version-as--save-the-version-shown-as-a-file) | Save the version shown as a file | Operation | — | Documented |
| [`diff.open-in-diff-tool`](diff.md#diffopen-in-diff-tool--open-a-file-in-the-external-diff-tool) | Open a file in the external diff tool | Operation | — | Documented |
| [`diff.open-folders-in-diff-tool`](diff.md#diffopen-folders-in-diff-tool--open-a-commit-or-a-comparison-in-the-diff-tool-as-folders) | Open a commit or a comparison in the diff tool as folders | Operation | — | Documented |
| [`diff.open-in-editor`](diff.md#diffopen-in-editor--open-a-file-in-the-external-editor) | Open a file in the external editor | Operation | — | Documented |

## A repository's hosting service

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`forge.open-commit`](forge.md#forgeopen-commit--open-a-commit-on-its-service) | Open a commit on its service | Operation | — | Documented |
| [`forge.copy-commit-link`](forge.md#forgecopy-commit-link--copy-the-link-of-a-commit) | Copy the link of a commit | Operation | — | Documented |
| [`forge.message-links`](forge.md#forgemessage-links--links-in-commit-messages) | Links in commit messages | Derivation | — | Documented |
| [`forge.avatars`](forge.md#forgeavatars--author-avatars) | Author avatars | Read | — | Documented |
| [`forge.service-of-remote`](forge.md#forgeservice-of-remote--the-service-of-a-repository) | The service of a repository | Derivation | — | Documented |

## Commit graph

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`graph.show`](graph.md#graphshow--the-commit-graph) | The commit graph | View | — | Documented |
| [`graph.lanes`](graph.md#graphlanes--lane-routing) | Lane routing | Derivation | — | Documented |
| [`graph.ref-labels`](graph.md#graphref-labels--branch--tag-column-and-its-chips) | Branch / Tag column and its chips | View | — | Documented |
| [`graph.select-commit`](graph.md#graphselect-commit--select-commits) | Select commits | View | — | Documented |
| [`graph.columns`](graph.md#graphcolumns--columns-and-splitters) | Columns and splitters | View | — | Documented |
| [`graph.lane-scroll`](graph.md#graphlane-scroll--scroll-the-lanes-sideways) | Scroll the lanes sideways | View | — | Documented |
| [`graph.avatars`](graph.md#graphavatars--author-avatars-in-the-graph) | Author avatars in the graph | View | — | Documented |
| [`graph.load-more`](graph.md#graphload-more--load-more-history) | Load more history | Read | M7 | Documented |
| [`graph.find`](graph.md#graphfind--find-commits-in-the-graph) | Find commits in the graph | View | — | Documented |
| [`graph.filter-search`](graph.md#graphfilter-search--show-only-the-matching-commits) | Show only the matching commits | Read | — | Documented |
| [`graph.path-filter`](graph.md#graphpath-filter--filter-the-graph-by-a-path) | Filter the graph by a path | View | — | Documented |
| [`graph.from-commit`](graph.md#graphfrom-commit--show-the-graph-from-a-commit) | Show the graph from a commit | View | — | Documented |
| [`graph.first-parent`](graph.md#graphfirst-parent--first-parent-history) | First-parent history | Operation | — | Documented |
| [`graph.solo`](graph.md#graphsolo--solo-a-branch) | Solo a branch | View | M4 | Differs |
| [`graph.hide-ref`](graph.md#graphhide-ref--hide-a-branch-tag-or-stash) | Hide a branch, tag or stash | Operation | — | Documented |
| [`graph.show-all-hidden`](graph.md#graphshow-all-hidden--show-all-hidden-branches-tags-and-stashes) | Show all hidden branches, tags and stashes | Operation | — | Documented |
| [`graph.commit-menu`](graph.md#graphcommit-menu--a-commits-right-click-menu) | A commit's right-click menu | View | — | Documented |

## A file through time

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`history.file-history`](history.md#historyfile-history--file-history) | File history | View | M4 | Differs |
| [`history.line-history`](history.md#historyline-history--history-of-selected-lines) | History of selected lines | View | M6 | Documented |
| [`history.blame`](history.md#historyblame--blame) | Blame | View | M3 | Documented |
| [`history.blame-age`](history.md#historyblame-age--blame-age-colours) | Blame age colours | Derivation | — | Documented |
| [`history.file-as-committed`](history.md#historyfile-as-committed--the-file-as-a-commit-has-it) | The file as a commit has it | View | M4 | Differs |
| [`history.files-tab`](history.md#historyfiles-tab--the-files-tab) | The Files tab | View | M6 | Documented |
| [`history.search-code`](history.md#historysearch-code--search-code-at-a-commit) | Search code at a commit | View | M7 | Documented |

## Git hooks

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`hooks.stop-note`](hooks.md#hooksstop-note--note-of-a-hook-that-stopped-an-action) | Note of a hook that stopped an action | View | — | Documented |
| [`hooks.which-hook`](hooks.md#hookswhich-hook--which-hook-stopped-an-action) | Which hook stopped an action | Derivation | — | Documented |
| [`hooks.retry-without-hooks`](hooks.md#hooksretry-without-hooks--run-again-without-hooks) | Run again without hooks | Operation | — | Documented |
| [`hooks.commit-without-hooks`](hooks.md#hookscommit-without-hooks--commit-without-hooks) | Commit without hooks | Operation | M4 | Differs |
| [`hooks.open-folder`](hooks.md#hooksopen-folder--open-the-hooks-folder) | Open the hooks folder | Operation | — | Documented |

## Very large repositories

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`large-repo.clone-options`](large-repo.md#large-repoclone-options--clone-part-of-a-repository) | Clone part of a repository | Operation | — | Documented |
| [`large-repo.sparse-folders`](large-repo.md#large-reposparse-folders--choose-the-folders-of-a-sparse-checkout) | Choose the folders of a sparse checkout | Operation | — | Documented |
| [`large-repo.disable-sparse`](large-repo.md#large-repodisable-sparse--turn-off-the-sparse-checkout) | Turn off the sparse checkout | Operation | — | Documented |
| [`large-repo.fetch-full-history`](large-repo.md#large-repofetch-full-history--fetch-the-full-history-of-a-shallow-clone) | Fetch the full history of a shallow clone | Operation | — | Documented |
| [`large-repo.health`](large-repo.md#large-repohealth--what-a-large-repository-has) | What a large repository has | Read | — | Documented |
| [`large-repo.speedup-note`](large-repo.md#large-repospeedup-note--speed-up-a-large-repository) | Speed up a large repository | Operation | — | Documented |
| [`large-repo.write-commit-graph`](large-repo.md#large-repowrite-commit-graph--write-the-commit-graph) | Write the commit-graph | Operation | M5 | Differs |
| [`large-repo.maintenance`](large-repo.md#large-repomaintenance--start-or-stop-background-maintenance) | Start or stop background maintenance | Operation | — | Documented |
| [`large-repo.fsmonitor`](large-repo.md#large-repofsmonitor--turn-the-file-system-monitor-on-or-off) | Turn the file system monitor on or off | Operation | — | Documented |
| [`large-repo.untracked-cache`](large-repo.md#large-repountracked-cache--turn-the-untracked-cache-on-or-off) | Turn the untracked cache on or off | Operation | — | Documented |
| [`large-repo.settings`](large-repo.md#large-reposettings--the-large-repositories-section-of-settings) | The Large Repositories section of Settings | View | — | Documented |
| [`large-repo.performance-report`](large-repo.md#large-repoperformance-report--performance-report) | Performance Report | Operation | — | Documented |

## Git LFS

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`lfs.status`](lfs.md#lfsstatus--git-lfs-state-of-the-repository) | Git LFS state of the repository | View | — | Documented |
| [`lfs.install`](lfs.md#lfsinstall--initialize-git-lfs-in-the-repository) | Initialize Git LFS in the repository | Operation | — | Documented |
| [`lfs.pull`](lfs.md#lfspull--pull-the-lfs-files-of-the-checked-out-commit) | Pull the LFS files of the checked-out commit | Operation | M5 | Documented |
| [`lfs.fetch-all`](lfs.md#lfsfetch-all--fetch-all-lfs-objects) | Fetch all LFS objects | Operation | — | Documented |
| [`lfs.prune`](lfs.md#lfsprune--prune-the-local-lfs-cache) | Prune the local LFS cache | Operation | — | Documented |
| [`lfs.auto-prune`](lfs.md#lfsauto-prune--prune-the-lfs-cache-after-a-fetch) | Prune the LFS cache after a fetch | Operation | — | Documented |
| [`lfs.track`](lfs.md#lfstrack--track-or-untrack-a-pattern-with-git-lfs) | Track or untrack a pattern with Git LFS | Operation | — | Documented |
| [`lfs.locks`](lfs.md#lfslocks--locked-files-on-the-git-lfs-server) | Locked files on the Git LFS server | View | — | Documented |
| [`lfs.lock`](lfs.md#lfslock--lock-or-unlock-a-file-on-the-git-lfs-server) | Lock or unlock a file on the Git LFS server | Operation | — | Documented |
| [`lfs.force-unlock`](lfs.md#lfsforce-unlock--force-unlock-another-persons-lock) | Force-unlock another person's lock | Operation | — | Documented |
| [`lfs.push-refused-by-lock`](lfs.md#lfspush-refused-by-lock--a-push-refused-by-lfs-locks) | A push refused by LFS locks | Derivation | — | Documented |
| [`lfs.diff`](lfs.md#lfsdiff--diff-of-a-file-stored-in-lfs) | Diff of a file stored in LFS | View | — | Documented |

## Merge

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`merge.into-current`](merge.md#mergeinto-current--merge-a-branch-into-the-current-one) | Merge a branch into the current one | Operation | — | Documented |
| [`merge.preview-conflicts`](merge.md#mergepreview-conflicts--preview-the-conflicts-of-a-merge-or-a-rebase) | Preview the conflicts of a merge or a rebase | Read | — | Documented |

## Operation in progress

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`operation.banner`](operation.md#operationbanner--operation-in-progress-banner) | Operation in progress banner | View | — | Documented |
| [`operation.panel`](operation.md#operationpanel--operation-panel) | Operation panel | View | M3 | Documented |
| [`operation.continue-operation`](operation.md#operationcontinue-operation--continue-the-operation) | Continue the operation | Operation | — | Documented |
| [`operation.continue-without-hooks`](operation.md#operationcontinue-without-hooks--continue-without-hooks) | Continue without hooks | Operation | — | Documented |
| [`operation.skip`](operation.md#operationskip--skip-the-commit-the-operation-stopped-at) | Skip the commit the operation stopped at | Operation | — | Documented |
| [`operation.abort`](operation.md#operationabort--abort-the-operation) | Abort the operation | Operation | — | Documented |
| [`operation.stale-lock-file`](operation.md#operationstale-lock-file--remove-a-stale-git-lock-file) | Remove a stale Git lock file | Operation | — | Documented |

## Patches and archives

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`patch.apply`](patch.md#patchapply--apply-a-patch-from-a-file) | Apply a patch from a file | Operation | M6 | Documented |
| [`patch.check`](patch.md#patchcheck--test-whether-a-patch-applies) | Test whether a patch applies | Read | — | Documented |
| [`patch.export`](patch.md#patchexport--export-a-commit-as-a-patch) | Export a commit as a patch | Operation | M4 | Differs |
| [`patch.export-working`](patch.md#patchexport-working--export-the-working-changes-as-a-patch) | Export the working changes as a patch | Operation | M6 | Documented |
| [`patch.export-archive`](patch.md#patchexport-archive--export-a-commit-as-an-archive) | Export a commit as an archive | Operation | M1 | Documented |

## Cherry-pick and revert

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`pick.cherry-pick`](pick.md#pickcherry-pick--cherry-pick-commits-onto-the-current-branch) | Cherry-pick commits onto the current branch | Operation | M1 | Documented |
| [`pick.revert`](pick.md#pickrevert--revert-commits) | Revert commits | Operation | — | Documented |

## Pull requests and merge requests

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`pr.list`](pr.md#prlist--pull-requests-in-the-sidebar) | Pull requests in the sidebar | View | M5 | Differs |
| [`pr.toggle`](pr.md#prtoggle--turn-pull-requests-on-or-off) | Turn pull requests on or off | Operation | — | Documented |
| [`pr.auto-load`](pr.md#prauto-load--load-pull-requests-automatically) | Load pull requests automatically | Operation | — | Documented |
| [`pr.create`](pr.md#prcreate--create-a-pull-request) | Create a pull request | Operation | — | Documented |
| [`pr.proposal`](pr.md#prproposal--title-and-description-of-a-new-pull-request) | Title and description of a new pull request | Derivation | — | Documented |
| [`pr.checkout`](pr.md#prcheckout--check-out-a-pull-request) | Check out a pull request | Operation | M5 | Differs |

## Rebase

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`rebase.onto`](rebase.md#rebaseonto--rebase-the-current-branch-onto-another) | Rebase the current branch onto another | Operation | — | Documented |
| [`rebase.interactive`](rebase.md#rebaseinteractive--interactive-rebase) | Interactive rebase | Operation | — | Documented |
| [`rebase.drop-commits`](rebase.md#rebasedrop-commits--drop-commits-from-the-branch) | Drop commits from the branch | Operation | — | Documented |
| [`rebase.squash-commits`](rebase.md#rebasesquash-commits--squash-a-commit-into-another-by-dragging-it) | Squash a commit into another by dragging it | Operation | — | Documented |
| [`rebase.update-refs`](rebase.md#rebaseupdate-refs--choose-whether-a-rebase-moves-the-stacked-branches) | Choose whether a rebase moves the stacked branches | Operation | M3 | Documented |

## Reflog and lost commits

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`reflog.show`](reflog.md#reflogshow--reflog-explorer) | Reflog Explorer | View | — | Documented |
| [`reflog.ref-picker`](reflog.md#reflogref-picker--choose-the-reflog-shown) | Choose the reflog shown | View | — | Documented |
| [`reflog.view-in-graph`](reflog.md#reflogview-in-graph--show-a-reflog-entry-in-the-graph) | Show a reflog entry in the graph | View | — | Documented |
| [`reflog.checkout`](reflog.md#reflogcheckout--check-out-a-reflog-entry) | Check out a reflog entry | Operation | — | Documented |
| [`reflog.create-branch`](reflog.md#reflogcreate-branch--create-a-branch-at-a-reflog-entry) | Create a branch at a reflog entry | Operation | — | Documented |
| [`reflog.reset`](reflog.md#reflogreset--reset-the-current-branch-to-a-reflog-entry) | Reset the current branch to a reflog entry | Operation | — | Documented |
| [`reflog.export`](reflog.md#reflogexport--export-a-reflog-entry-as-a-patch-or-an-archive) | Export a reflog entry as a patch or an archive | Operation | — | Documented |
| [`reflog.copy`](reflog.md#reflogcopy--copy-a-reflog-entrys-hash-or-selector) | Copy a reflog entry's hash or selector | View | — | Documented |
| [`reflog.lost-commits`](reflog.md#refloglost-commits--lost-commits-and-dropped-stashes) | Lost commits and dropped stashes | Read | M1 | Documented |
| [`reflog.restore-stash`](reflog.md#reflogrestore-stash--restore-a-dropped-stash-to-the-stash-list) | Restore a dropped stash to the stash list | Operation | — | Documented |

## Remotes

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`remote.add`](remote.md#remoteadd--add-a-remote) | Add a remote | Operation | — | Documented |
| [`remote.rename`](remote.md#remoterename--rename-a-remote) | Rename a remote | Operation | M4 | Differs |
| [`remote.remove`](remote.md#remoteremove--remove-a-remote) | Remove a remote | Operation | M4 | Differs |
| [`remote.edit-url`](remote.md#remoteedit-url--change-a-remotes-urls) | Change a remote's URLs | Operation | M1 | Documented |
| [`remote.copy-url`](remote.md#remotecopy-url--copy-a-remotes-url) | Copy a remote's URL | Operation | — | Documented |
| [`remote.fetch`](remote.md#remotefetch--fetch-one-remote) | Fetch one remote | Operation | — | Documented |
| [`remote.prune`](remote.md#remoteprune--prune-stale-remote-branches) | Prune stale remote branches | Operation | — | Documented |

## Repositories

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`repo.open`](repo.md#repoopen--open-a-repository) | Open a repository | Operation | M3 | Documented |
| [`repo.open-recent`](repo.md#repoopen-recent--open-a-recent-repository) | Open a recent repository | Operation | — | Documented |
| [`repo.open-in-background-tab`](repo.md#repoopen-in-background-tab--open-a-recent-repository-in-a-background-tab) | Open a recent repository in a background tab | Operation | — | Documented |
| [`repo.drop-folders`](repo.md#repodrop-folders--open-folders-dropped-on-the-window) | Open folders dropped on the window | Operation | — | Documented |
| [`repo.clone`](repo.md#repoclone--clone-a-repository) | Clone a repository | Operation | — | Documented |
| [`repo.init`](repo.md#repoinit--create-a-new-repository) | Create a new repository | Operation | — | Documented |
| [`repo.tab-bar`](repo.md#repotab-bar--repository-tabs) | Repository tabs | View | — | Documented |
| [`repo.switch-tab`](repo.md#reposwitch-tab--show-another-repository-tab) | Show another repository tab | Operation | — | Documented |
| [`repo.close-tab`](repo.md#repoclose-tab--close-a-repository-tab) | Close a repository tab | Operation | — | Documented |
| [`repo.new-tab`](repo.md#reponew-tab--new-tab) | New tab | Operation | — | Documented |
| [`repo.reopen-tabs`](repo.md#reporeopen-tabs--tabs-reopened-at-startup) | Tabs reopened at startup | Derivation | — | Documented |
| [`repo.repositories-view`](repo.md#reporepositories-view--repositories-view) | Repositories view | View | — | Documented |
| [`repo.move-to-category`](repo.md#repomove-to-category--move-a-repository-to-a-category) | Move a repository to a category | Operation | — | Documented |
| [`repo.categories`](repo.md#repocategories--add-rename-and-delete-categories) | Add, rename and delete categories | Operation | — | Documented |
| [`repo.remove-from-list`](repo.md#reporemove-from-list--remove-a-repository-from-ctrlgit) | Remove a repository from CtrlGit | Operation | — | Documented |
| [`repo.refresh`](repo.md#reporefresh--refresh-the-repository) | Refresh the repository | Read | — | Documented |
| [`repo.unread-part`](repo.md#repounread-part--what-could-not-be-read) | What could not be read | View | — | Documented |
| [`repo.auto-refresh`](repo.md#repoauto-refresh--refresh-by-itself-and-the-watcher) | Refresh by itself and the watcher | Read | not planned | Differs |
| [`repo.reveal-in-file-manager`](repo.md#reporeveal-in-file-manager--reveal-the-repository-in-the-file-manager) | Reveal the repository in the file manager | Operation | M5 | Differs |
| [`repo.open-in-terminal`](repo.md#repoopen-in-terminal--open-the-repository-in-a-system-terminal) | Open the repository in a system terminal | Operation | M5 | Differs |
| [`repo.open-in-editor`](repo.md#repoopen-in-editor--open-the-repository-in-the-external-editor) | Open the repository in the external editor | Operation | — | Documented |
| [`repo.first-screen`](repo.md#repofirst-screen--first-screen) | First screen | View | — | Documented |
| [`repo.git-check`](repo.md#repogit-check--git-check) | Git check | Read | — | Documented |
| [`repo.trust`](repo.md#repotrust--trust-a-repository-that-runs-commands-of-its-own) | Trust a repository that runs commands of its own | Operation | — | Documented |

## Reset

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`reset.to-commit`](reset.md#resetto-commit--reset-the-branch-to-a-commit-soft-or-mixed) | Reset the branch to a commit (soft or mixed) | Operation | — | Documented |
| [`reset.hard`](reset.md#resethard--hard-reset-the-branch-to-a-commit) | Hard reset the branch to a commit | Operation | — | Documented |
| [`reset.checkout-commit`](reset.md#resetcheckout-commit--check-out-a-commit-detached-head) | Check out a commit (detached HEAD) | Operation | — | Documented |

## Settings

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`settings.read`](settings.md#settingsread--read-the-settings) | Read the settings | Read | M2 | Documented |
| [`settings.save`](settings.md#settingssave--save-the-settings) | Save the settings | Operation | M2 | Documented |
| [`settings.open`](settings.md#settingsopen--the-settings-page) | The Settings page | View | M3 | Documented |
| [`settings.shortcuts`](settings.md#settingsshortcuts--keyboard-shortcuts-cheat-sheet) | Keyboard shortcuts cheat sheet | View | — | Documented |
| [`settings.export`](settings.md#settingsexport--export-the-settings-to-a-file) | Export the settings to a file | Operation | M5 | Differs |
| [`settings.import`](settings.md#settingsimport--import-the-settings-from-a-file) | Import the settings from a file | Operation | M2 | Documented |
| [`settings.reset`](settings.md#settingsreset--reset-preferences) | Reset preferences | Operation | M5 | Differs |
| [`settings.clear-recent`](settings.md#settingsclear-recent--clear-the-recent-repositories) | Clear the recent repositories | Operation | M5 | Differs |
| [`settings.theme`](settings.md#settingstheme--color-theme) | Color theme | Operation | M1 | Documented |
| [`settings.interface-text`](settings.md#settingsinterface-text--interface-font-size-and-scroll-speed) | Interface font size and scroll speed | Operation | — | Documented |
| [`settings.identity`](settings.md#settingsidentity--set-the-git-identity) | Set the git identity | Operation | — | Documented |
| [`settings.autocrlf`](settings.md#settingsautocrlf--gits-line-ending-conversion) | Git's line ending conversion | Operation | M3 | Documented |

## SSH keys, connections, passphrases and known hosts

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`ssh.connection-mode`](ssh.md#sshconnection-mode--choose-how-git-connects-with-ssh) | Choose how git connects with SSH | Operation | — | Documented |
| [`ssh.key`](ssh.md#sshkey--ctrlgits-ssh-key) | CtrlGit's SSH key | View | — | Documented |
| [`ssh.generate-key`](ssh.md#sshgenerate-key--generate-an-ssh-key) | Generate an SSH key | Operation | — | Documented |
| [`ssh.add-key-to-account`](ssh.md#sshadd-key-to-account--add-the-key-to-an-account) | Add the key to an account | Operation | — | Documented |
| [`ssh.passphrase-prompt`](ssh.md#sshpassphrase-prompt--ssh-asks-a-keys-passphrase) | ssh asks a key's passphrase | View | — | Documented |
| [`ssh.remember-passphrase`](ssh.md#sshremember-passphrase--remember-passphrases) | Remember passphrases | Operation | — | Documented |
| [`ssh.known-host-prompt`](ssh.md#sshknown-host-prompt--trust-an-unknown-ssh-host) | Trust an unknown SSH host | View | — | Documented |
| [`ssh.known-hosts`](ssh.md#sshknown-hosts--known-hosts) | Known hosts | Operation | — | Documented |

## Stashes

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`stash.autostash-left`](stash.md#stashautostash-left--changes-a-stopped-pull-or-merge-left-aside) | Changes a stopped pull or merge left aside | Operation | — | Documented |
| [`stash.list`](stash.md#stashlist--stash-rows-and-the-stashes-section) | Stash rows and the STASHES section | View | — | Documented |
| [`stash.show`](stash.md#stashshow--the-stash-in-the-inspector) | The stash in the inspector | View | — | Documented |
| [`stash.save`](stash.md#stashsave--stash-the-working-changes) | Stash the working changes | Operation | M5 | Differs |
| [`stash.save-staged`](stash.md#stashsave-staged--stash-the-staged-changes-only) | Stash the staged changes only | Operation | M5 | Differs |
| [`stash.save-files`](stash.md#stashsave-files--stash-chosen-files) | Stash chosen files | Operation | — | Documented |
| [`stash.apply`](stash.md#stashapply--apply-a-stash-and-keep-it) | Apply a stash and keep it | Operation | M1 | Documented |
| [`stash.pop`](stash.md#stashpop--pop-a-stash) | Pop a stash | Operation | M1 | Documented |
| [`stash.apply-file`](stash.md#stashapply-file--apply-one-file-from-a-stash) | Apply one file from a stash | Operation | — | Documented |
| [`stash.drop`](stash.md#stashdrop--drop-one-or-several-stashes) | Drop one or several stashes | Operation | M4 | Documented |
| [`stash.clear`](stash.md#stashclear--clear-all-stashes) | Clear all stashes | Operation | — | Documented |
| [`stash.branch`](stash.md#stashbranch--create-a-branch-from-a-stash) | Create a branch from a stash | Operation | M4 | Differs |
| [`stash.export-patch`](stash.md#stashexport-patch--export-a-stash-as-a-patch) | Export a stash as a patch | Operation | M6 | Documented |
| [`stash.undo-apply`](stash.md#stashundo-apply--undo-a-stash-apply-left-in-conflict) | Undo a stash apply left in conflict | Operation | — | Documented |

## Submodules

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`submodule.status`](submodule.md#submodulestatus--submodule-status-in-the-sidebar) | Submodule status in the sidebar | View | — | Documented |
| [`submodule.url-drift`](submodule.md#submoduleurl-drift--a-submodule-url-that-differs-from-gitmodules) | A submodule URL that differs from .gitmodules | View | — | Documented |
| [`submodule.add`](submodule.md#submoduleadd--add-a-submodule) | Add a submodule | Operation | — | Documented |
| [`submodule.update`](submodule.md#submoduleupdate--update-or-initialize-submodules) | Update or initialize submodules | Operation | — | Documented |
| [`submodule.update-from-remote`](submodule.md#submoduleupdate-from-remote--update-a-submodule-from-its-remote-branch) | Update a submodule from its remote branch | Operation | M4 | Differs |
| [`submodule.sync`](submodule.md#submodulesync--sync-submodule-urls-with-gitmodules) | Sync submodule URLs with .gitmodules | Operation | — | Documented |
| [`submodule.edit`](submodule.md#submoduleedit--edit-a-submodule) | Edit a submodule | Operation | — | Documented |
| [`submodule.open`](submodule.md#submoduleopen--open-a-submodule) | Open a submodule | Operation | — | Documented |
| [`submodule.return-to-parent`](submodule.md#submodulereturn-to-parent--return-to-the-parent-repository) | Return to the parent repository | View | M4 | Differs |
| [`submodule.discard`](submodule.md#submodulediscard--discard-submodule-changes) | Discard submodule changes | Operation | — | Documented |
| [`submodule.deinit`](submodule.md#submoduledeinit--deinitialize-a-submodule) | Deinitialize a submodule | Operation | — | Documented |
| [`submodule.delete`](submodule.md#submoduledelete--delete-a-submodule) | Delete a submodule | Operation | — | Documented |
| [`submodule.push-first`](submodule.md#submodulepush-first--push-the-submodule-commits-a-push-records) | Push the submodule commits a push records | Operation | M3 | Documented |
| [`submodule.recurse-on-clone`](submodule.md#submodulerecurse-on-clone--clone-the-submodules-with-the-repository) | Clone the submodules with the repository | Operation | — | Documented |
| [`submodule.nested-repository`](submodule.md#submodulenested-repository--a-repository-inside-the-repository) | A repository inside the repository | View | — | Documented |
| [`submodule.open-nested`](submodule.md#submoduleopen-nested--open-a-nested-repository) | Open a nested repository | Operation | — | Documented |
| [`submodule.add-nested`](submodule.md#submoduleadd-nested--add-a-nested-repository-as-a-submodule) | Add a nested repository as a submodule | Operation | — | Documented |

## Fetch, pull and push

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`sync.fetch`](sync.md#syncfetch--fetch-all-remotes) | Fetch all remotes | Operation | — | Documented |
| [`sync.background-fetch`](sync.md#syncbackground-fetch--background-fetch) | Background fetch | Operation | — | Documented |
| [`sync.fetch-button`](sync.md#syncfetch-button--the-fetch-button-and-its-arrow) | The Fetch button and its arrow | View | — | Documented |
| [`sync.pull`](sync.md#syncpull--pull) | Pull | Operation | — | Documented |
| [`sync.pull-from`](sync.md#syncpull-from--pull-from-another-branch) | Pull from another branch | Operation | — | Documented |
| [`sync.push`](sync.md#syncpush--push) | Push | Operation | — | Documented |
| [`sync.push-to`](sync.md#syncpush-to--push-to-another-branch) | Push to another branch | Operation | — | Documented |
| [`sync.where-to-push`](sync.md#syncwhere-to-push--where-to-push-a-branch-whose-upstream-has-another-name) | Where to push a branch whose upstream has another name | Operation | — | Documented |
| [`sync.push-refused`](sync.md#syncpush-refused--a-refused-push-push-rejected-and-force-push) | A refused push: Push Rejected and Force Push | Operation | — | Documented |
| [`sync.integrate-and-replace`](sync.md#syncintegrate-and-replace--integrate-a-colleagues-commits-then-replace) | Integrate a colleague's commits, then replace | Operation | — | Documented |
| [`sync.force-push`](sync.md#syncforce-push--force-push-with-lease) | Force push with lease | Operation | — | Documented |
| [`sync.cancel`](sync.md#synccancel--cancel-what-runs-in-the-repository) | Cancel what runs in the repository | Operation | M4 | Differs |

## Tags

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`tag.create`](tag.md#tagcreate--create-a-tag) | Create a tag | Operation | — | Documented |
| [`tag.delete`](tag.md#tagdelete--delete-a-tag-here) | Delete a tag here | Operation | M4 | Documented |
| [`tag.delete-remote`](tag.md#tagdelete-remote--delete-a-tag-on-the-remote) | Delete a tag on the remote | Operation | M1 | Documented |
| [`tag.push`](tag.md#tagpush--push-tags) | Push tags | Operation | M4 | Differs |
| [`tag.checkout`](tag.md#tagcheckout--check-out-a-tag) | Check out a tag | Operation | — | Documented |
| [`tag.remote-tags`](tag.md#tagremote-tags--remote-tags) | Remote tags | View | — | Documented |
| [`tag.restore`](tag.md#tagrestore--restore-a-remote-tag) | Restore a remote tag | Operation | — | Documented |
| [`tag.details`](tag.md#tagdetails--tag-details) | Tag details | View | — | Documented |

## Undo and Redo

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`undo.undo`](undo.md#undoundo--undo-the-last-git-action) | Undo the last git action | Operation | M1 | Documented |
| [`undo.redo`](undo.md#undoredo--redo-what-the-last-undo-took-back) | Redo what the last Undo took back | Operation | — | Documented |

## Worktrees

| Feature | Title | Kind | Milestone | Status |
| --- | --- | --- | --- | --- |
| [`worktree.list`](worktree.md#worktreelist--worktrees-in-the-sidebar) | Worktrees in the sidebar | View | — | Documented |
| [`worktree.add`](worktree.md#worktreeadd--add-a-worktree) | Add a worktree | Operation | — | Documented |
| [`worktree.open`](worktree.md#worktreeopen--open-a-worktree) | Open a worktree | Operation | M4 | Differs |
| [`worktree.remove`](worktree.md#worktreeremove--remove-a-worktree) | Remove a worktree | Operation | — | Documented |
| [`worktree.lock`](worktree.md#worktreelock--lock-or-unlock-a-worktree) | Lock or unlock a worktree | Operation | M4 | Differs |
| [`worktree.prune`](worktree.md#worktreeprune--prune-worktrees) | Prune worktrees | Operation | M5 | Differs |
| [`worktree.graph-badge`](worktree.md#worktreegraph-badge--worktree-badge-on-a-commit) | Worktree badge on a commit | View | — | Documented |
| [`worktree.branch-held`](worktree.md#worktreebranch-held--a-branch-held-by-another-worktree) | A branch held by another worktree | Derivation | — | Documented |
