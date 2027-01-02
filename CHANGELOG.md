# Changelog

All notable changes to CtrlGit are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Add every user-facing change under `[Unreleased]` in the same commit that makes it, in one of
*Added*, *Changed*, *Deprecated*, *Removed*, *Fixed* or *Security*. When releasing, rename that
section to `## [X.Y.Z] - YYYY-MM-DD` and update the links at the bottom: the release workflow
publishes the section matching the tag, followed by `packaging/release-notes.md`, as the GitHub release notes
and stops if the section is missing.

## [Unreleased]

### Changed
- **Remove Worktree** names what goes with the worktree before you click: commits left there on no branch, with the commands that keep
  every one of them, a rebase or a merge stopped
  in it with the changes it set aside, its uncommitted, untracked and ignored files (a `.env`), a Git repository in an ignored folder, and the commits and stashes of its
  submodules that are on none of their remotes. It said only that the folder is deleted. When nothing goes it says nothing more.
  **Force** is off until this is read, and if something comes up after that, nothing is removed.
- A worktree whose submodules have commits sent nowhere, as those of a branch squashed on the server and deleted there, can be removed once
  you have seen them named: it was refused for good.
- **Prune Worktrees…** asks first, lists the worktrees it forgets and what goes with each, and ticks only those that lose nothing. One
  click forgot a worktree whose folder was only renamed, with its commits on no branch. It gives the command that keeps it. Nothing else is
  forgotten with them: git takes one of two records of a same folder for a duplicate, and deleted that of a worktree in use.
- **Remove Worktree and Delete '<branch>' (Local & Remote)…** is offered only when the branch on the remote has the same name: one made from
  `origin/develop` follows it, and *Delete* was ticked for everyone's branch.

- **A commit message left half written is not lost.** When you close its tab or CtrlGit, or remove the repository from the list, it goes to the
  *previous messages* of that repository, with no question, from every open tab: the box starts empty when you open it again, and `↑` gives the
  message back. It was gone without a word. So does what you had typed when *AI Generate*, or a previous message you choose, takes its
  place, and the status bar says so. If the messages can't be saved CtrlGit says why, and asks before it closes over one you are writing.
- The message you edit for a stopped merge or rebase no longer makes CtrlGit ask before it quits: it goes to the previous messages too.

### Fixed
- **The message typed for a stopped merge or rebase stays in its panel** when git or a hook refuses *Commit and Merge* or *Continue*, and
  *Continue without hooks* uses it: git's own message took its place, and was committed. It stays too after *Restart Conflicts*, and when the
  background fetch, a rename, a deleted branch or a first push changes the branches the operation names.
- **Quit when finished** stays open, with the error, when the commit or the push it waited for is refused, or an operation stops at a conflict: CtrlGit
  closed, and you believed it done. A *Commit and Push* whose tab you left meanwhile says that it was not pushed. Before it closes it asks about what you began to do meanwhile.
- A commit refused because a submodule is in the middle of a merge or a rebase emptied the commit box.
- *Git: Commit Staged Changes* in the command palette, while a merge or a rebase is stopped, commits with the message in its panel. It
  took an old draft of the commit box, or said that the summary was missing. An *Amend* ticked before the rebase no longer
  rewrites the commit before the stop; *Git: Amend Last Commit…* asked there shows that commit's message in the panel. *Git: Use a Previous Commit Message…* fills that panel too.
- A message put aside with `↑` comes back with `↓` also after a visit to another tab.
- A commit message over 64 KB emptied the previous messages of its repository.
- A commit message over about 32,000 characters on Windows (128 KB on Linux) was refused: *The filename or extension is too long*.
- A message over 64 KB that concludes a merge, or rewords the last commit, was committed cut short if CtrlGit was closed while the
  `pre-commit` hook ran.
- `Ctrl+Q` closed CtrlGit while you were typing in a field, or under a dialog.
- *Use current version* and *Use incoming version* could stage the file as it was, the other side, if *Move discarded files to the Trash* was
  turned on in the same instant.
- **Commits left on no branch are said.** When a checkout, *Undo*, a step or the end of a bisect, *Update Submodule* or a pull leaves
  commits that no branch, tag or stash has, the status bar says how many, which is the last, and that the Reflog has them. They were gone
  from the graph with no word. Nothing is said of commits somebody else made.
- *Undo* and *Redo* of a checkout on no branch write in the Reflog the whole id of the commit they leave, as git does, and not the short one that had
  been typed.
- *Remove Worktree* without *Force* deleted new files that `status.showUntrackedFiles=no`, or git's untracked cache when it is out of
  date, hide from git. Git now sees them and refuses.
- *Could not remove worktree* when git had deleted the files but one that another program had open, and had forgotten the worktree: the
  status bar says it is removed, and what is still in the folder.
- On a detached `HEAD`, *Delete Branch* and *Clean Up Branches* took for merged a branch whose commits only that `HEAD` had.
- *Delete Branch* says where the branch was, and when only its branch on the remote has its commits. *Force Delete* says that the command it
  gives brings the branch back without its upstream, its description and its reflog.
- *Delete Tag* and *Remove Remote* say the commits that are in no other branch or tag. *Find Lost Commits* finds those of an annotated tag
  deleted, and gives the command that brings the tag back: it said that no commit was lost.
- *Delete Submodule* with *Also delete its clone* names the commits and stashes only the clone has, and refuses while a worktree is linked to
  it, which would lose its repository. It no longer offers the clone another submodule of that name left. The ignored files that go are named, and
  apart a Git repository among them.
- The Git Console counts as a warning what git starts with *Warning:*, as the one of a checkout that leaves commits.

### Security
- **On Linux, `zbus` and `zvariant` are updated for their RustSec advisories** (RUSTSEC-2026-0740, RUSTSEC-2026-0741
  and RUSTSEC-2026-0752). CtrlGit reaches the system's keyring and the screen readers through them: one invalid message
  from another program could cut it off from either, and, while the desktop's accessibility is on (as a screen reader
  turns it on), one large message could make CtrlGit use up the memory. The third, a deadlock, needs a program whose
  answer to a call adds, removes or looks up objects: none of CtrlGit's does.

## [0.37.0] - 2027-01-01

What you will notice most:

- With much of a long history loaded, a stage, a commit and the first change of a file no longer stop the window or read everything again.
- The search of the whole history shows what it finds as it goes and counts all of it, and **Show Graph From Here** opens the graph at any commit.
- What can't be read is said, and what was on screen stays: *Working tree clean* is no longer shown over changes that are there.
- A click is on what you pressed, also when a commit or a file comes in that moment.

What is left of each is in *Known issues*.

### Added
- **Show Graph From Here**: the graph of one commit and what comes before it, wherever it is in the history, as `git log <commit>`
  lists it. In the menu of a commit, of a branch and of a reflog entry (a lost commit too), and in the palette. A bar above the
  graph says so, and from the first commit that nothing comes before it; **Show the Whole Graph** or `Esc` goes back where the
  graph was.
- **Show in Graph** in the menu of a commit found by the search of the whole history.

### Changed
- **The search of the whole history shows what it finds as it goes, and counts all of it** (*1 of 37 so far*, then *1 of 90338*). It
  stopped counting at 2 000. 500 are listed, and more as you scroll, without searching again.
- **It runs beside everything else.** The list of changes waited for it. A stage, a commit or a fetch no longer starts it again:
  only the new commits are looked at. With a path filter on, a commit or a fetch still does, and nothing waits for it.
- **The commits found are in the order of the graph**, by the commit's date; they were by the author's.
- **A commit looked for by its hash, 7 characters or more, is the first found, at once**, however far down it is; it came when the search got there.
- **An action no longer reads again the commits the graph has.** With much of a long history loaded, the graph and the list of
  changes came back after every stage once all of it was read and laid out again. A stage now leaves the graph as it is; a commit, a
  fetch or a checkout reads only what came, and the commits are no longer in memory twice meanwhile. `F5` still reads everything. So
  does a commit, a fetch or a checkout where Git reads the history: a shallow clone, a path filter, replaced commits, SHA-256, a
  *reftable*, *Read backend: Git only*.
- **Commits that arrive no longer push down the ones you are looking at.** Scrolled down, the graph stays on the same commits; at the
  top it shows the new ones.
- **Choosing a commit more than 50 000 commits down no longer loads the graph down to it.** On very large histories that took
  minutes and gigabytes of memory, with nothing said, and every action was slow after. The graph stays where it is, and a line
  above it says so, with **Show in Graph** beside it: the graph from that commit down, without the commits after it. The line also
  says why when the graph does not show a commit (its branch is hidden). *Show in Graph* reaches any commit: near, by loading the
  graph up to it; far, or not in the graph, with the graph from it down; where there is no commit to show, it says why.
- **A commit missing from the repository** (a damaged disk) no longer empties the graph: the commits after it are shown, and a note
  names it. The search goes on with the other branches.
- **What CtrlGit can't read is said, in place of an empty list.** When Git can't read the changes, the branches, the history, the
  stashes or another part of the repository (a damaged file, Git LFS taken away, a file another program holds), a note above the
  graph names the part and gives Git's words, and what was on screen stays, marked as last read. It was shown as a fact:
  *Working tree clean* over changes that were there, no branch, no stash, *No commits to show*. What acts on that part is off, or
  says why: *Not now: the changes can't be read (…)*. CtrlGit reads again by itself; **Try Again** or `F5` does it at once.
- **One damaged branch no longer empties the graph.** It is named, with what to write in its file when Git's log says it, and the
  other branches are shown with their history.
- **Merge and Pull are refused before they start when the file of the branch checked out is damaged**, as *Discard* already was.
  They wrote the files, then failed to move the branch, and the files stayed as changes.
- In a repository with a folder CtrlGit may go through but not list, a merge, a pull, a rebase or a cherry-pick no longer
  follows a folder that one side renamed, unless you trust the repository. On Linux and macOS a folder it may not even enter
  (another user's, a container's data) changes nothing.
- A rebase begun in CtrlGit lists each commit by its subject, whatever `rebase.instructionFormat` says: `git status` and `git
  rebase --edit-todo` in a terminal, while it is stopped, show it so.
- **The refs filter says how many it leaves in each section of the sidebar**, on its header: *TAGS (90/958)*. With the section closed
  nothing told that there were any.

### Fixed
- **A click could land on the commit, the branch or the file beside the one under the pointer**, and in a menu on the entry beside it, when what
  was read meanwhile moved them before the button was released: as with the click that brings CtrlGit back after a file is saved, or a commit made,
  elsewhere. *Create Branch Here…* could check out the commit. What is read now waits for the button: in a long drag the window stays as it was.
- **Pop of the action bar could take every stash off the list** when the list couldn't be opened just then (held by another program): it popped the
  last one, and Git forgot the others. It is refused, as from a stash's own menu.
- **With the list of stashes damaged or lost (`.git/logs/refs/stash`), CtrlGit showed fewer stashes or none, unsaid**, and forgot which were hidden. A note says it
  with the way out, and the ones last read stay. *Stash* and a checkout that puts your changes aside are refused when a new stash would be in no list: the
  changes had left the files, and did not come back.
- **With the repository out of reach (a network folder, a disk taken away) and the graph scrolled to its last commits, all of it was read again at every
  frame**, and tens of thousands of commits were loaded once it was back.
- **The window could go on saying *detached HEAD*** after a `git checkout` of a commit and back, until `F5`, when they ran while it was reading.
- **With a path filter and First-Parent History together, *Show in Graph* could miss a merge the graph has**, and showed the graph from
  it down instead.
- **The window stood still at the first change of a file**, and when the last one was saved or discarded, with much of a long history
  loaded: over a second with 300 000 commits. The files are listed at once and the window stays free; the row of the
  uncommitted changes comes to the graph, or goes, as late as before, once its lines are laid out again. The same when scrolling
  down brought the commit checked out.
- The menu of a commit looked through every commit loaded while it was open.
- *Continue* of a rebase Git was stopped in no longer leaves a commit out when another one's subject is not in UTF-8, and a *Reword*
  a hook refused there gets its new message. A commit applied again there keeps its accents in an encoding other than UTF-8.
- **Choosing a tag on no commit did nothing and said nothing** (Git lets a tag name a folder of files, as the Linux kernel's
  `v2.6.11`). What it names is said at once above the graph, and what needs a commit (*Check Out Tag*, *Create Branch Here…*, a
  new worktree) is off with the reason, in place of Git's error once started.
- **The menu of an old commit offered to fast-forward the branch to it** when the branch already had it and the graph had not loaded
  that far (a commit found by the search): it did nothing. There Git is asked, and the entry is off until it
  answers, and where the branch is not behind the commit.
- **After `git replace -d` in a terminal the graph could miss commits**, and a branch say a wrong distance from its upstream, also after a
  `git replace`, until the repository was opened again. In a clone cut by hand (`info/grafts`, or a `shallow` file over commits
  that are there) the distance is Git's too.
- **With one branch shown alone, a stash made on a commit in the graph could be missing**, also with the whole history loaded, where
  commits are dated before their parents (a computer's clock behind).
- **A commit could appear twice in the graph, or be missing**, where Git reads the history (a shallow clone, a path filter, in-process
  reads off): when another commit was made during the read, and when more rows were loaded after `git fetch --unshallow` in a
  terminal. A clone completed in a terminal now shows its whole history without `F5`.
- **Loading more commits could take rows away**, when a refresh crossed it or when commits are dated long before their parents.
- **The name of another worktree stayed beside the commit it had left** (a detached one that moved in a terminal, one added or removed), until
  `F5` or a commit here. It follows by itself, without reading the history again, as do its lock and the badge of an
  operation in progress there.
- **A commit dated before 1970 is at the top of the graph**, where `git log` puts it; it was under all the others.
- **With a branch or a tag hidden, commits made in the same second** came in another order with a path filter or in a shallow clone.
- **The graph could be empty, with nothing said, when a branch was deleted while it was being read**, with one branch shown alone or
  some hidden. A branch whose file could not be opened just then was left out, unsaid too.
- **The graph was blank for a moment** when it became shorter than where it was scrolled to (a search, one branch alone).
- **Show in Graph from a file's history and from Range-Diff, and the parent clicked in a commit's details, did not move the graph**
  to a commit not loaded yet; nor did *Finish and Show in Graph* when the graph was scrolled elsewhere.
- **Choosing a commit could load the whole history for nothing**: with one branch shown alone, with branches hidden, or for a lost
  commit of the reflog.
- **The graph could jump to a commit chosen long before**, when a page loaded later brought it.
- **Holding an arrow in the Reflog started a Git process for each entry.**
- **Search Code from the palette searched `HEAD`** when the commit selected was not loaded in the graph.
- **Closing the search with branches that can't be read left the graph empty**: it shows the history it had.
- **With First-Parent History, commits chosen among those found could lose the selection** when the search closed.
- **First-Parent History turned on or off just before going to another tab** could leave the graph of before on the way back, with
  commits missing when it was turned off.
- **Two commits found by the search were compared the wrong way round** when the older by date was the later in the history.
- **The sides picked in the merge tool were lost, unasked, when `git status` failed during a merge**: the conflict was taken for
  solved and the tool closed.
- **A branch checked out whose file is damaged was shown as a detached `HEAD` with every file staged.**
- **Repositories with their branches in a *reftable*** (`git init --ref-format=reftable`): the graph and the stash list were empty;
  *Stash* said it had failed when it had not; a double click on a remote branch detached `HEAD`; a push did not name the submodule
  commits no remote had; a cherry-pick or a revert that was stopped was not seen, and *Undo* went over it; a discard left behind
  commits made in such a submodule on no branch, saying the branch `.invalid` kept them.
- **A damaged index** (cut by a power cut or a full disk) is named with the way out. Git does not check it, and could list files
  that never were as staged.
- **An index put back from a backup, or written twice in the same instant, showed the staged files of before.**
- **In a linked worktree a file could be missing from the untracked ones** with an `includeIf "gitdir:<repository>/.git"` meant for
  the main one.

### Security
- **Continue and Skip show the commands a rebase has still to run, and ask before they run**, when it was begun in a terminal
  (`git rebase --exec`): **Run them and continue**, once for each rebase. A plan made in CtrlGit with **+ exec**, a *Reword*
  and a repository you trusted go on without a question, also after CtrlGit was closed. A plan with **+ exec** begun in 0.36 and
  still stopped at the update is asked about once.
- **Trust This Repository?** also lists, when the repository's own settings have them, the aliases Git runs for a merge strategy of
  another name than its own, merge options of a branch that do more than say how to merge, and a comment text (`core.commentChar`,
  `core.commentString`) that starts with a letter or a digit, or has a blank.
- *Continue* and *Skip* of a stopped patch, or of a rebase that applies patches, are refused when the options kept for it in the Git
  folder are not ones Git writes there, unless you trust the repository; **Abort** ends it.
- On Linux and macOS, opening and refreshing a repository no longer wait forever for a settings, index, reference or state file that
  is not a regular one, of the repository, its worktrees or the submodules in its Git folder: CtrlGit says which file it is, or, for one of a stopped operation, goes on without it.

### Known issues
- **On very large histories the row of the uncommitted changes comes late.** With hundreds of thousands of commits loaded it follows the
  files by a second or more, by about 15 seconds with the 1.5 million of the Linux kernel; a commit or a fetch takes about as long to show in
  the graph. The window stays free meanwhile.
- **Where Git reads the history** (a shallow clone, a path filter, replaced commits, SHA-256, a *reftable*, *Read backend: Git only*) a
  commit, a fetch or a checkout still reads every commit loaded again.
- **Some things that can't be read still look empty**: a submodule whose state can't be read has no mark, as a clean one, and a commit whose
  files can't be read is shown without files.
- **A commit damaged on the disk after the graph has read it** is told only by `F5`.
- **A branch whose file is gone in a repository that keeps no log of it** (`core.logAllRefUpdates=false`, or `.git/logs` deleted) can't be told from
  one with no commit yet, by Git either: *Discard all changes* then takes the committed files away too.
- **On macOS, `⌘Q` quits without asking about work that is not saved** (picks in the merge tool, a rebase plan, the edited
  message of a merge). Close the window instead: that asks.
- **A commit message being written is lost, without a question, when its tab or CtrlGit is closed**, on every system.
- **With a clone that has hooks or commands of its own in one of the folders** (`tools/`, `vendor/`), or a folder CtrlGit may go through but not
  list, in a repository you have not trusted, a merge, a pull, a rebase or a cherry-pick does not follow a folder that one side renamed. With
  such a clone and `submodule.recurse` on, a checkout also leaves the submodules where they were. Keep it out of the repository's folder.
- **While a button of the mouse is down the window shows nothing new**: dragging the graph's scroll bar for long, more commits can come only once it is let go.
- **A rebase begun in a terminal with a `reword` still to come** keeps that commit's old message when it goes on with *Continue*. Go on in the terminal, or
  reword it after.
- **A pull request that comes on top of the list as you click one** can have the one beside it opened.
- **A repository made with `git init` in a folder of tracked files can be deleted** by a merge, a pull, a rebase or a
  cherry-pick that has a file in place of that folder, as Git does. Only a checkout refuses. Move it elsewhere first.
- **In a sparse checkout, a file you have not added can still be written over** by a pull request that `gh`, `glab` or `az`
  checks out, and by a rebase or a series of commits that renames its folder, past 50 commits or with Git before 2.45.
- **When the Git LFS server, or the server of a partial clone, can't be reached**, *Restore*, *Discard* and *Hard Reset* can
  leave files empty or missing. Try again once it answers.
- **With `fetch.prune` on in your Git settings**, and `fetch.pruneTags` too or a remote that also fetches tags, notes or branches of
  yours, *Fetch* and *Pull* delete those you never pushed, as Git does. The background fetch does not.
- **With `fetch.pruneTags` on, the tags of commits on no branch** do not arrive while *Auto-Prune* is on. `git fetch --tags` brings them.
- **On Linux and macOS, a file only you can read (`0600`) becomes readable by the other users** after a *Stash* and its *Pop*, a
  pull, a merge or a rebase that sets your changes aside, or a *Discard* or a *Restore* of the whole file, as with Git.
- **With Git 2.39, a merge that Git refuses** can take a file marked *Assume Unchanged* back to the last commit, with its changes.
  A newer Git does not.
- **With `core.autocrlf=true`, discarding a hunk or some lines** gives a file with `\n` line endings back with `\r\n`, as Git does.
- **In a shallow clone, *Pull (Rebase)* onto another branch** can bring back files that branch deleted. Fetch the full history first.

## [0.36.0] - 2026-12-29

What you will notice most:

- With a merge, a rebase or a cherry-pick stopped, what would end it unsaid (*Stash*, *Reset*, *Pull*…) is off and says how to go on.
- The search finds more, looks through the whole history, and says when a question is wrong.
- Work that an action took away without a word (a file saved meanwhile, a tag only here, a submodule's changes) is now kept, or the
  action is refused and names it. What is left is in *Known issues*.

### Changed
- **A merge, a rebase, a cherry-pick, a revert or a patch that is stopped is no longer ended by something else.**
  *Stash*, *Reset* (soft, mixed and hard), *Pull*, *Merge*, *Rebase*, *Fast-forward*, *Cherry-Pick*, *Revert*, *Apply as
  Commit*, *Amend* and *Create fixup!* or *squash! Commit* are off while one is stopped, and say how to get out: *A merge
  is in progress: Continue or Abort it first, then stash*. Git runs most of them, forgets the merge and says nothing: the
  commit made after had one parent, or the wrong author. A bisect stops none of them. At a rebase's *Edit* stop *Reset*,
  *Amend* and *Stash* still run, to change or split the commit, or to put aside what is not for it.
- **Update a submodule** is refused too while a merge or a rebase is stopped inside it: it was forgotten, and *Continue* in the
  submodule then took commits off its branch.
- **Pruning the Git LFS cache needs Git LFS 3.5 or newer and a server.** It asks the server for each file before it deletes the copy
  here, and is refused, saying why, with an older Git LFS or a remote in a folder.
- **The funnel of the graph's search finds more**: every word in any order, as *Find* does. `usb fix` was looked for as that
  phrase; for the phrase, write it in quotes: `"usb fix"`. A hash counts only from its start and from 4 characters, so
  `add` or `123` no longer light up commits with those letters inside their hash.
- **`Enter` with the funnel on goes to the next commit found.** It searched again. The search starts when you pause typing,
  and a new letter, `Esc` or another tab stops the one running.

### Added
- **Search the whole history**, beside a *Find* that found nothing, and *View: Search the Whole History* in the palette.
- **A note above the graph when a pull or a merge that was stopped left your uncommitted changes aside**, in no list: one of
  a terminal's, or CtrlGit closed during one. **Put Them in the Stash List** brings them where you can apply them.
- **Commit staged changes, stay here**, in the panel of a rebase stopped at an *Edit*: the way to split a commit without a
  terminal. *Continue Rebase* said it would commit those changes, then Git refused.

### Fixed
- **The search of the graph no longer gives a wrong answer without a word.**
  - *Find* said *No results* for a commit further down. It now says *None in 1000 loaded*, and offers to search the rest.
  - The funnel with `author:`, `since:` or `regex:` looked only at the newest 2 050 commits. It now goes through the whole
    history, and in the rest of the message too.
  - `since:` and `until:` took the commit's date, and missed commits after one with a wrong clock. They take the author's,
    the one in the column.
  - `since:20260101`, `since:yesterday`, `regex:[` or `author:` just typed found every commit, or none. What is wrong is now
    said, and nothing moves.
  - `regex:\S` meant `\s` in *Find*; `/fix bug/` was cut at the space; a phrase in quotes found nothing in the funnel.
  - With a `.mailmap`, `author:` lost the commits of the other name. Both names are found.
  - The funnel found the tips of hidden branches by name, and depended on the system's language for accents.
  - When Git fails halfway, what it found stays and the failure is said. It showed *0*.
- **With the funnel on, a stage or a refresh no longer closes the diff you have open**, or goes back to the first commit
  found. Closing the search stays on the commit you chose and scrolls to it; it could end on another one.
- **With *Initial Commits to Load* at about 300 or less**, the repository opened at the start could load 500 commits more:
  the first frame was laid out for a window much larger than yours.
- **A branch that can't be read no longer counts as one with no commit.** With the file of the branch (or `packed-refs`)
  left empty or damaged by a power cut, or held by another program, *Discard all changes* deleted every committed file. *Discard*, *Unstage*, *Hard
  Reset* and *Amend* are now refused before anything is touched, and say which file it is and the commit to write in it. So is
  *Commit*, which made a first commit of everything, with no parent.
- **The tab of a repository whose `.git` is gone no longer acts on the one above it.** After `git submodule deinit` in a
  terminal, the submodule's tab showed the parent repository (and its pull requests), and *Hard Reset* threw the parent's changes away saying
  that nothing would go. The status bar now says that the repository is gone, and every action there is refused.
- **Hard Reset no longer passes over a file whose name is not UTF-8** (Linux, names from old archives). It threw its changes
  away and said that nothing uncommitted went. It is now refused, naming the file.
- **Discard and Restore work on a file with `�` in its name**, as a broken archive leaves it. With the bin on they stopped
  halfway, with the files in the bin; once deleted, the file could not be restored.
- **A rebase does not start when the files in its way can't be set aside**: a `.git/ctrlgit-set-aside` folder that can't be
  written, a file name that is not UTF-8. Git deleted them, and nothing said so.
- **The oldest commit of a shallow clone is no longer taken for the first of the repository.** *Drop* cut the branch there,
  with every file that came before; *Edit commit message* left a branch no Git command could read; *Amend* cut the
  history; *Revert* deleted every file that commit has; a *Rebase* that replayed it brought back files deleted since. They are refused, and say to use *Fetch Full History* first.
- **The token of a self-hosted server stays when `config.json` is damaged, deleted or put back from an older copy.** The next
  save took it away from the system's keychain, and putting the file back did not bring it. A token goes only when you
  clear it, or remove its server, in *Settings*.
- **A value of the wrong type written by hand in `config.json` while CtrlGit runs** no longer takes that whole setting back to
  its default at the next save, all the categories for one: it stays as it was, and the file goes to a dated copy.
- **Continue Rebase after Cancel no longer leaves a commit out.** When Git was stopped as it applied a commit, *Continue* went
  on with the next one, said *completed*, and the commit was only in the Reflog. It now applies that commit again. Where
  that is not safe (inside a squash, a fixup or a merge the rebase makes again) *Continue* and *Skip* are off, and *Abort*
  goes back. *Continue* also said *completed* for a rebase stopped before its first commit, which had moved nothing.
- **Staging, unstaging and discarding lines and hunks changes only what you picked, byte for byte.** The patch was made from
  the text on screen. Now the change is read again from the file, and if the lines are not there any more nothing is
  touched and the diff is shown again. With `core.autocrlf=true` a discard still gives a file with `\n` line endings back with
  `\r\n`, as Git does. What went wrong, without a word:
  - a last line with no line break was joined to the line staged after it (`requestspandas`);
  - in a file with equal blocks, *Unstage Hunk* and *Discard Hunk* could change another one;
  - side by side, with a line added above two changed ones, the line staged could land below the next one;
  - a new script lost its executable permission;
  - with `apply.whitespace=fix` spaces at the end of the lines went away, *Apply This File from Stash* included;
  - with `x[1].txt` and `x1.txt` both changed, the change of the second could be staged for the first;
  - a file shown through a `textconv` program got the program's text in the commit: there lines and hunks are now off, with
    the reason.
- **Apply This File from Stash and Stash Staged Changes Only no longer take the first block that looks right.** In a file of
  equal blocks (YAML, JSON, tests) the change could go in another one, and nothing said so. A stashed change is now merged as
  `git stash apply` merges it, with Git 2.38 or newer, and is no longer staged. A staged one is taken out of the file line by
  line; where your other changes touch the same lines, or are in a file Git takes back only whole (a new, a renamed or a binary
  one), nothing is stashed and the status bar names the file. Git saved the stash, and left every file as it was.
- **The merge tool keeps the bytes, the permission and the line breaks of the side you take.** *Take all of B* of a side that is
  not UTF-8 (UTF-16, Latin-1) saved `�` for its letters: such a file now offers *Use current version* and *Use incoming
  version*, which Git writes. *Overwrite* took the executable permission off a script. On Windows, a script the other branch
  had made executable lost that in the commit.
- **A checkout, Discard Hunk, Apply Patch and Apply This File from Stash keep a file's permissions** (Linux and macOS): a checkout that sets your changes aside, *Discard Hunk*, *Apply Patch*
  and *Apply This File from Stash* gave a file of permissions `0600` back as `0644`, readable by everyone.
- **A patch exported with `diff.context=0` in the Git configuration can be applied**: it had no line around its changes.
- **A patch says which files of Git LFS it has only the pointer of**, and *Save This Version As…* no longer saves a pointer in
  place of the file.
- **A new empty line in a file with mixed line endings** no longer changes the line endings of the lines below it, in the
  editor.
- **Lines and hunks work again in files that are not UTF-8** (Latin-1, Shift-JIS…), and in a diff read in another
  encoding. They were off since 0.35.
- **Lines of a file whose name ends like a date** (`backup 2026-12-24`) can be staged: Git took the end of the name for the
  time of the change.
- **Discard Hunk, Apply Patch and Apply This File from Stash put every file back when Git fails halfway.** Git deletes the files
  of a patch before it writes them: one it could not write, held open by another program or for want of room, took the
  uncommitted changes of the ones after it with it.
- **Put Back and Finish work after any checkout stopped halfway**: *Create & Check Out*, *Reset Local to Here* and a branch
  from a stash too, where they did nothing or left Git's files. A checkout that fails on its own, not only by **Cancel**, asks
  as well: tried again, it put Git's own files in a second stash.
- **A checkout cancelled once Git had switched says so**, and names the stash your changes are in. It said only *Checkout
  cancelled*. A stash left by a CtrlGit closed during a checkout is named when the repository opens.
- **A discard whose `post-checkout` hook fails** says that the files are back. It said that Git had failed, and stopped
  there with several files.
- **A discard, a restore or a Hard Reset that stops part way** says which files were already put back, or that the branch has
  not moved. A Trash on another disk that stopped inside a folder was said to have taken nothing.
- **Delete Submodule and Sparse Checkout** are refused while another Git is at work, before they begin: the first emptied the folder, then
  failed; the second left the sparse checkout on with no folder.
- **A Hard Reset to a commit Git refuses to write here** is refused before your changes go to the bin.
- **Cancel** gives a hook set in Git's settings the time to put your changes back, as one of the hooks folder; and on Windows
  a cancelled pull no longer takes away the lock of a commit whose editor waits in a terminal.
- **Undo Stash Apply** on Windows, with the bin off, looks for files another program holds open before it begins.
- **A `CHERRY_PICK_HEAD.lock` left by a cancelled cherry-pick**, over which Git refused every checkout, is offered for removal.
- **Continue of a merge or a rebase Git had already done** only ends it. Git stopped as it put your changes back left it looking
  in progress: *Continue* made a second merge commit, now and then with your uncommitted changes in it, or failed for good.
- **A save or an export that fails leaves the file as it was**: with the disk full, the editor, the merge tool, *Add to
  .gitignore*, *Export Patch* and *Save This Version As* cut the file already there, and the next save laid it to another program.
  *Export Archive* with a mistyped revision emptied the archive it was to replace.
- **A pull, a merge or a rebase that fails before it begins gives your uncommitted changes back**: a file another program
  holds open, a filter that fails, **Cancel**. They go back in the files, or in the list of stashes when Git had already
  changed some, and the message says which. Git had set them aside where no list shows them, and nothing said so.
- **Abort Merge refused by Git** no longer makes the next one forget the changes the pull had set aside.
- **A pull cancelled while its `post-merge` hook ran** says that it pulled. It said *cancelled*.
- **Find dropped stashes** works again after the server renamed its default branch, and in a repository with a damaged
  reference: it lists what Git found and says that some may be missing. It listed nothing.
- **Pruning the Git LFS cache**, by hand or automatically, does not run while a merge, a pull or a rebase that stopped has your
  uncommitted changes set aside. It deleted the changed LFS files, and nothing else had them.
- **Unstage All during a merge, a cherry-pick or a revert** takes the files out of the staging area and leaves the
  operation, its message and its conflicts as they were. It ended the operation without a word.
- **A command of a rebase's plan (*+ exec*) that failed no longer asks for a commit message**, which was then ignored, nor speaks of
  conflicts: *Continue Rebase* goes on at once, at a `break` too. With changed files there it says to commit, stash or discard them first: so it does
  at an *Edit* stop, in place of Git's *You must edit all merge conflicts*.
- **Abort of a rebase stopped before it had set your changes aside** no longer says that they are in the stash: they are in the files.
- **Skip at a rebase's *Edit* stop** is off and says why. It kept the commit, threw your uncommitted changes away and said
  *Skipped commit*.
- **Abort Rebase names the commits made during the rebase beside those it replayed**, such as yours at an *Edit* stop, which
  go off the branch with it, and says that the Reflog keeps them.
- **Continue Rebase with nothing staged for the commit it stopped at** (after *Discard all changes*, say) asks first: the
  commit left the branch without a word.
- **Continue of several cherry-picks or reverts** no longer leaves out, without a word, a commit that a changed file kept from
  starting: it names it and asks to skip it or abort.
- **Skipping a commit set to *Reword*** no longer gives its new message to the commit before it.
- **Discard all and end the revert** (or the cherry-pick) of several commits really ends it: *Abort Revert* was still
  there, and later threw away what you had staged since.
- **A stopped patch is no longer said to have its conflicts resolved** when Git had applied nothing of it, and *Apply as Commit* is refused beforehand over a file
  with changes that the patch changes too. *Continue Patch* committed your own work with the patch's author.
- **Abort of a patch begun during a rebase** says that the patch is aborted, not the rebase.
- **A stash that could not put the files back** (a file open in another program, or *Cancel*) no longer says that your
  changes are also in the files: what was saved is whole only in the stash.
- **Abort is no longer stuck** when a filter of the repository fails on a file: the question says that what would be lost is
  not known, and leaves the choice.
- **A fetch no longer deletes a tag, a note or a branch that is only here.** With *Auto-Prune* on, as it is from the start, and
  `fetch.pruneTags` in your Git settings, or a remote that also fetches tags, notes or branches of yours, every fetch, the one
  every few minutes too, deleted those never pushed and said nothing. CtrlGit now asks Git to forget only the remote branches the
  remote no longer has, in the submodules too; *Prune Stale Branches* and *Prune All Remotes* do the same. With `fetch.prune`
  on in your Git settings, and `fetch.pruneTags` too or a remote that also fetches tags, notes or branches of yours, *Fetch* and
  *Pull* still delete those you never pushed, as Git does; the background fetch does not.
- **Work in a submodule no longer goes away with an action on the repository around it.** With `submodule.recurse=true` in the
  Git settings, a merge or a pull Git refused, *Abort* and *Skip* took every submodule back to its last commit, with the
  uncommitted changes in it, and said nothing: they now leave the submodules alone. A checkout, *Reset Local to Here*, *Undo* or
  a bisect that would move a submodule over such changes is refused, and names the files; so is one that brings a submodule back
  over changes left in its folder.
- **Files put by hand in the folder of a submodule that is not checked out are kept.** Where the branch has a file there Git deletes
  the folder, and no list ever showed them: a checkout, a merge, a pull, a rebase, a cherry-pick or a *Pop* is now refused, and
  names them. So is a checkout over a repository made with `git init` in a folder of tracked files, over a submodule whose name is
  not UTF-8 (Linux), and an *Update Submodule* that rebases over a repository inside it.
- **Deleting a submodule in conflict looks in the submodules inside it too**: files they ignore, or marked *Assume Unchanged*,
  went with it.
- **A file saved while a discard or a Hard Reset runs is no longer lost.** While the bin takes many files, for seconds on Windows,
  what an editor saved in the meantime was written over and in no bin. *Discard* now leaves such a file as saved, and names it; *Hard
  Reset* sends it to the bin with the others. A *Restore* that waited behind another action no longer writes over a file saved
  since: it is refused, and says so.
- **A file in place of a folder you deleted by hand** (`d`, where the commit has `d/x`) goes to the bin with a *Hard Reset*, and its
  question names it, also where the folder had a new file staged, a file marked *Assume Unchanged* or a submodule: Git deletes it
  to make the folder again. So with *Discard* of its row, and with *Restore This Version* where the file itself is marked, whose changes
  Git does not list. Where the folder's files are marked *Skip Worktree*, or left out by a sparse checkout, the discard no longer stops
  halfway, with the other files in the bin and not put back.
- **Restoring a file names all it replaces.** Where the file goes there may be a folder now: the files in it marked *Assume
  Unchanged* or *Skip Worktree* went with no question and in no bin, and *Restore Folder* did not name what was in such a folder.
  *Remove File, as Before This Commit* took a whole folder out when one has that name now: it is refused.
- **Discarding a file added with `git add -N`** takes it away, as *Discard All* does. It emptied the file, and the status bar said
  *Not discarded*.
- **In a sparse checkout, a file you have not added is no longer written over.** Git refuses that everywhere else, and there it
  writes over the file and says nothing. CtrlGit refused it for a checkout, *Undo* and *Redo*; it now does for a merge, a
  fast-forward, a pull, a rebase, a cherry-pick, a revert, a bisect, *Reset Local to Here*, a stash put back and *Apply as Commit*
  too, in Git's own words.
- **Turning a sparse checkout on** no longer deletes the changes of a file marked *Skip Worktree* in a folder left out: it is
  refused, and names the file. A sparse checkout whose patterns were written by hand is no longer taken for one of folders, which
  *Apply* wrote over: the window says that applying switches it.
- **Apply Patch** no longer writes over a file that is not tracked, or that has changes you have not staged, where the patch renames
  another one: it is refused. *Test Patch Cleanliness* says the same, and no longer puts back on disk a file you deleted or renamed
  by hand.
- **A file whose name changed only by case, on Windows and macOS.** Restoring the version from before the rename (`Readme.txt`, now
  `readme.txt`) replaced the changes of today's file without a question and without the bin: it asks and bins now. *Discard All*,
  *Hard Reset* and a discard of the two rows count it as one file, where the bin took it and then stopped on its other name.
- **A branch or a tag whose name differs only by case from one that is there** is refused, on Windows and macOS: Git takes it when
  the first is packed, as after a clone, and deleting one of the two could then delete both. Renaming `feat` to `Feat` still works.
- **Stash** names the files Git keeps in no stash for their name (`aux.h`, `com1.log` on Windows; `git~1` everywhere) before it
  deletes them; a stash of chosen files and a checkout that would stash your changes are refused over one.
- **Discard** of a file such as `odd.`, which Windows reads as `odd`, is refused: with the bin off Git deleted `odd` instead.
- **Pruning the Git LFS cache no longer deletes the only copy of a file**: one in a commit no branch reaches, such as the one *Undo*
  would bring back, or those of a worktree on no branch. What the server does not have stays, and without an answer nothing goes.
- **Push without hooks** uploads the Git LFS files first also when only a folder's `.gitattributes` names them.
- **Quick Stash File** and **Stash File…** on a renamed file put the old file back as committed: it stayed deleted and staged, so
  neither file was on disk and the next commit deleted it. The stash brings the rename back.
- **Cancel** of a clone takes away only what Git wrote: a file you put in the folder meanwhile stays, and the message names it.
- **Add to .gitignore** and **Track with Git LFS** keep the other lines of the file when a sparse checkout left it out of the disk.
- **A double click that opens a repository or a submodule, closes a menu or moves the rows of a list no longer checks out the branch
  whose row is then under the pointer.** The second click counted as a double click on that row; now both are to be on the same
  branch, tag, pull request, worktree or file. One on a branch right after a click on a tab checks it out, too.
- **A file named `HEAD` at the top of a repository, or on Windows and macOS a folder named `head`,** no longer stops *Discard all
  changes*, *Hard Reset*, *Undo*, *Redo*, *Drop Commit*, *Stash Staged Changes Only* and a comparison with `HEAD`: Git asked which of
  the two was meant.
- **Add to .gitignore** and **Track with Git LFS** refuse a `.gitignore` or a `.gitattributes` that is a link, which Git does not
  follow: the line went into the file it leads to, and changed nothing here.
- **What CtrlGit reads in a repository's Git directory is checked before it is used**: a value that neither Git nor CtrlGit writes
  there counts as missing.
- **Import Settings** refuses a JSON file with no setting of CtrlGit in it, such as a `package.json`, which set every preference
  back to its default.

### Security
- **On Linux, `zbus` is updated for its RustSec advisory** (RUSTSEC-2026-0724). CtrlGit reaches the system's keyring and the screen
  readers through it: one unusual message from another program could cut it off from them.

### Known issues
- **On macOS, `⌘Q` quits without asking about work that is not saved** (picks in the merge tool, a rebase plan, the edited
  message of a merge). Close the window instead: that asks.
- **A commit message being written is lost, without a question, when its tab or CtrlGit is closed**, on every system.
- **With a clone that has hooks or commands of its own in one of the folders** (`tools/`, `vendor/`), in a repository you have
  not trusted, a merge, a pull, a rebase or a cherry-pick does not follow a folder that one side renamed, and with
  `submodule.recurse` on a checkout leaves the submodules where they were. Keep such a clone out of the repository's folder.
- **A repository made with `git init` in a folder of tracked files can be deleted** by a merge, a pull, a rebase or a
  cherry-pick that has a file in place of that folder, as Git does. Only a checkout refuses. Move it elsewhere first.
- **In a sparse checkout, a file you have not added can still be written over** by a pull request that `gh`, `glab` or `az`
  checks out, and by a rebase or a series of commits that renames its folder, past 50 commits or with Git before 2.45.
- **When the Git LFS server, or the server of a partial clone, can't be reached**, *Restore*, *Discard* and *Hard Reset* can
  leave files empty or missing. Try again once it answers.
- **With `fetch.prune` on in your Git settings**, and `fetch.pruneTags` too or a remote that also fetches tags, notes or branches of
  yours, *Fetch* and *Pull* delete those you never pushed, as Git does. The background fetch does not.
- **With `fetch.pruneTags` on, the tags of commits on no branch** do not arrive while *Auto-Prune* is on. `git fetch --tags` brings them.
- **On Linux and macOS, a file only you can read (`0600`) becomes readable by the other users** after a *Stash* and its *Pop*, a
  pull, a merge or a rebase that sets your changes aside, or a *Discard* or a *Restore* of the whole file, as with Git.
- **With Git 2.39, a merge that Git refuses** can take a file marked *Assume Unchanged* back to the last commit, with its changes.
  A newer Git does not.
- **With `core.autocrlf=true`, discarding a hunk or some lines** gives a file with `\n` line endings back with `\r\n`, as Git does.
- **In a shallow clone, *Pull (Rebase)* onto another branch** can bring back files that branch deleted. Fetch the full history first.

## [0.35.0] - 2026-12-25

### Changed
- **The built-in reader is gitoxide 0.91, and no longer leaves to git the files with a `working-tree-encoding`** in
  `.gitattributes`, as 0.34.1 did: it now converts `UTF-16` with a byte-order mark (big-endian, as Git for Windows
  writes it on checkout, or little-endian) and `ISO-8859-1` (its bytes 0x80–0x9F too) as git does, and on Linux also
  `windows-1252`, `windows-1250`, `ISO-8859-15`, `Shift_JIS` and `GBK`, so a repository that names one of these is no
  longer refreshed with `git`. On Windows and macOS those last ones are still read with `git`, whose conversion of
  some bytes differs from Linux's there, and so is, everywhere, a file the built-in reader cannot convert as git does
  (`UTF-16` without a byte-order mark, an encoding name it does not know).
- **A folder you cannot read among the untracked files no longer sends the refresh to `git`**: the built-in reader
  passes over it as git does, and lists the same files.
- **The library that watches the Git folder is `notify` 9.** When a burst of changes is so long that the system drops
  some of its notifications, that now counts as a change of the repository, as the notifications that arrive do.
- **A discard to the Recycle Bin on Windows takes less time**: 6.2 s instead of 8.0 for 1,000 changed files and 200 new
  ones, 28 s instead of 33 for 5,000 and 1,000 (without git's own commands, measured with the antivirus off). A discard
  that holds a file named as a Windows device (`aux.txt`) is now refused before any file is moved, with the file's
  name; the files stay.
- **On Linux, a discard whose Trash is on another file system no longer puts there a copy of the file a symbolic link
  points to**, in place of the link: the discard is refused before any file is moved, with the link's name. It happens,
  for example, on a drive where you cannot create the drive's own Trash.
- **SSH keys made in Settings are harder to guess the passphrase of**: the passphrase is stretched with 32 rounds
  instead of 16. Keys made before open as they did.
- **Syntax colours** come from newer grammars: `async` and `await` are coloured in Rust, Kotlin's types, functions and
  variables are, quoted values in CSV files take the colour of their column, and Caddyfile, CUE and COBOL files have
  colours.
- **The Mermaid diagrams of the Markdown preview are drawn by `merman` 0.13**, and look as they did but for small
  details, such as the circle of *zero* in an ER diagram, now hollow. A few sources with a syntax error that were drawn
  all the same (a subgraph's title with parentheses and no quotes, `::` in the text of a state's transition,
  `&lt;&lt;interface&gt;&gt;` for `<<interface>>` in a class diagram), and that Mermaid itself refuses, now show their
  code with the reason.

### Fixed
- **No checkout while a merge, a rebase, a cherry-pick, a revert or a patch is stopped**: Git did it without a word, and
  the merge was forgotten, or the rebase went on at *Continue* on the branch just checked out. The menus say why the entry
  is off and how to go on. *Create Branch* then makes the branch without checking it out. A bisect does not stop a
  checkout. During one, *Good*, *Bad*, *Skip* and *Stop Bisect* wait in the same way for an operation begun meanwhile: a
  cherry-pick aborted after *Stop Bisect* took the branch back to the commit under test.
- **Undo and Redo of a checkout no longer throw away the changes of a folder or a file** with the name of a branch deleted
  since: they say that the branch is gone, and nothing changes. So does every checkout of a name that is no longer there.
- **Commit and Push, Push, Push To…, Pull and a branch menu's Merge never act on another branch**: when one was checked out
  before they started (a checkout still running, or a switch in a terminal), that one was pushed, pulled or merged into.
  They now act on the branch that was on screen at the click, or do nothing and say so in the status bar.
- **Staging, unstaging or discarding single lines or hunks no longer changes the other bytes of a file that is not
  UTF-8**: it is off for the hunks that show such bytes, with the reason. The other hunks and the whole file are staged
  and discarded as before.
- **An untracked file whose name starts with a dash shows its content.**
- **In a sparse checkout, a checkout, Undo and Redo no longer write over a file you had not added** where the commit has
  one: Git did it without a word. It is now kept as in any other repository: in a stash that the message names, or
  refused. When you check out a remote branch and your local one is behind it, the branch is checked out and, with such a
  file in the way, not brought up to date: the message says so and names the file. The other actions that write files
  are not looked at yet: see *Known issues*.
- **The merge tool with picks not saved stays on screen** when you click *Graph* or a commit, or answer a question about
  something else: it went away, and the next click on a commit dropped the picks. The status bar says how to keep them or
  drop them.
- **The merge tool no longer replaces a file you resolved in another editor when one conflict marker was left in it**:
  the Output shows your text, says at which line the marker is, and saves once it is gone.
- **Open in the external merge tool no longer drops the picks you had not saved**: it asks first, and a tool closed
  without saving leaves the picks, and the file in conflict. Before, a file with no marker left was marked as resolved
  even when the tool had saved nothing.
- **Revert of several commits is refused before it starts when something is staged**, and so is Cherry-Pick when a merge
  commit is among them: Git stopped at the first one, and *Abort* threw the staged work away.
- **The Sparse Checkout window says that what Git ignores in the folders left out is deleted with them**, and is not in
  the bin. A repository, or a linked worktree, that would go with them is no longer deleted: the change is refused and
  names it.
- **Cancel of a commit gives a hook the time to put your changes back** on Linux and macOS: a hook such as the pre-commit
  framework takes the unstaged changes out of the files while it runs, and was stopped before it could restore them. It is
  now interrupted as `Ctrl+C` does, and has ten seconds. The same holds for a merge, a pull, a rebase, a checkout or a push
  that runs a hook. On every system what the hook had written is kept, and the message names the line that says where
  the changes are.
- **A merge or a pull that Git refuses no longer loses files that it does not save**: with something staged, or a changed
  file in the way, Git 2.38 and later resets the working tree as it refuses, and with it went the changes of a file marked
  *Assume Unchanged*, a folder made where a tracked file was, and changes outside a sparse checkout's folders. CtrlGit now
  refuses such a merge before Git starts, saying what is in the way. The merges Git makes run as before, with no question.
  The changes in submodules are another matter: see *Known issues*.
- **Remove Worktree and Prune Worktrees no longer delete commits of a submodule that were never sent**: a worktree has its
  own clones of its submodules, and they went with it. The removal is refused and names the commits and the stashes, and
  the folder to push them from, with the command when the worktree's own folder is gone; *Prune Worktrees* still prunes
  the other worktrees. A commit made on no branch that the submodule has since left, for another one, is not
  found: push it, or give it a branch, before you remove the worktree.
- **Abort and Skip name the staged work that goes with them, and move it to the bin first**: Git throws away every staged
  change, also of files the merge had nothing to do with, and for a rebase the unstaged ones too. The question lists them.
- **Discard no longer deletes ignored files**: when it took back or deleted the `.gitignore` that ignored them (a rule not
  committed yet, a new folder with its own), Git's clean deleted a `.env` with the rest, in no bin and named nowhere.
  A file that a changed `.gitignore` no longer ignores is a new file, and is discarded: with the bin off, the question
  now names it.
- **A rebase stopped before it began no longer blocks the repository** (*Cancel* at its start, or CtrlGit
  closed): *Continue*, *Skip* and *Abort* all failed, and the uncommitted changes were nowhere to be seen; with
  `rebase.backend` set to `apply`, *Abort* deleted them. It now ends such a rebase, and says that the changes Git had set
  aside are in the stash.
- **Check Out Pull Request and Update Submodule no longer delete the folder of a submodule that is checked out where the
  incoming commit has a file**: git deleted the folder, with the work in it, and said only that it had checked out. Both are now refused before
  anything moves, naming the repository, as a checkout has been since 0.34: a pull request whether `gh`, `glab`, `az` or
  git checks it out, a submodule at any depth, from the sidebar, after a checkout, from its remote branch, and with
  `submodule.recurse` on, where a pull brings the commits and leaves the submodules. In a repository with a submodule
  checked out, CtrlGit asks `gh`, `glab` or `az` for the pull request's commit before they check it out.
- **A merge, a pull, a rebase, a cherry-pick, a revert, a stash put back, a patch or a bisect no longer deletes the folder
  of a submodule that is checked out where a commit on the way has a file**: git deleted it with the work in it, without a word, also where a later commit
  had the submodule again. They are refused before anything moves, naming the repository and the commit, and so are
  *Continue*, *Skip* and *Abort* of one that stopped; a pull says that it fetched and pulled nothing into the branch.
  Submodules that move to another commit, arrive or go away are merged as before.
- **A setting edited by hand twice in the same instant is read as it is on disk**: when the new value was as long as the
  old one, Git's configuration file kept its size and its time, and the old value was used until the next change.
- **A JavaScript, HTML or Svelte file with a comment right after an expression (`a /* note */`) no longer stops the
  syntax colours**: opening one kept a processor core busy and left every file opened afterwards without colours,
  until CtrlGit was restarted.
- **A discard of a new folder with paths longer than 260 characters goes to the Recycle Bin on Windows**: the
  discard got no answer from Windows.
- **On Linux, a discard of a link to a folder no longer fills the Trash without end** when the Trash is on another
  file system.
- **Cancel on Linux and macOS waits for every git it stops, not only the first**: an *Update Submodule* cancelled
  while git wrote the submodule's files could leave that submodule's `index.lock`, because the git that held it was
  stopped by force before it could remove it. What was started now has the whole two seconds to end by itself, so a
  Cancel takes up to two seconds when a program git started (a credential helper) ignores the request, and up to twelve
  when a hook does.
- **The lock file a stopped git left in a submodule is offered for removal from the repository that has the
  submodule** (**Remove Git Lock File**), and so is one that stops a discard before it starts, as its message said:
  before, only a lock of the repository itself was found, and only after git had failed on it.
- **A submodule whose folder was replaced by a file** is listed once, as a type change, as git lists it: the file was
  also listed as untracked.
- **An executable file replaced by a symbolic link** is listed as a type change (`T`), as git lists it, not as
  modified.
- **Flowcharts whose names hold `/`, `:` or `*`** (`api/server --> core`, `app:build --> test`) are drawn in the
  Markdown preview instead of showing a syntax error; the cylinders and the framed boxes of a diagram with
  `look: handDrawn` are no longer white blocks, and a class with nested generics (`List~List~Person~~`) shows its whole
  name.

### Security
- **The check before *Trust This Repository?* reads a repository's submodules as Git does, in every case**, sparse
  checkouts and partial clones included, where it downloads nothing. Ordinary repositories are asked nothing more.
- **A Git repository inside yours is looked at before Git enters it as a submodule**: when it runs commands of its own
  and a commit has its folder as a submodule, a checkout, a merge or a pull moves nothing and *Trust This Repository?* is
  asked again. *Don't Open* closes the repository and leaves its branch as it is. The check is made each time a
  repository opens.
- ***Fetch*, *Pull* and every other action that fetches leave such a submodule out**, and the status bar names it. The
  commits of your other submodules arrive as before. Once you trust the repository, Git does it all by itself.

### Known issues
- **On macOS, `⌘Q` quits without asking about work that is not saved** (picks in the merge tool, a rebase plan, the edited
  message of a merge). Close the window instead: that asks.
- **A commit message being written is lost, without a question, when its tab or CtrlGit is closed**, on every system.
- **With `submodule.recurse` on, Git also resets the submodules** when it refuses a merge and on *Abort*: the changes in
  them that are not committed go, in no bin. Commit them first.
- **With a clone that has hooks or commands of its own in one of the folders, also an ignored one** (`tools/`,
  `vendor/`), in a repository you have not trusted, a merge, a pull, a rebase or a cherry-pick does not follow a folder
  that one side renamed: a file the other side added there stays in the old folder, where Git alone stops to ask or moves
  it. With `submodule.recurse` on, a checkout leaves the submodules at the commit they were at: use *Update Submodule*
  before you stage them. Keep such a clone out of the repository's folder, or run that merge in a terminal.
- **In a sparse checkout, a merge, a pull, a rebase, a cherry-pick, a stash put back and a pull request that `gh`, `glab`
  or `az` checks out still write over a file you had not added** where the commit has one, as Git does.

## [0.34.1] - 2026-12-22

### Fixed
- **A file with a `working-tree-encoding` in `.gitattributes` no longer shows as changed when it is not**: the
  built-in reader converted `UTF-16` written big-endian with a byte-order mark (as Git for Windows writes it on
  checkout) and the bytes 0x80–0x9F of `ISO-8859-1` unlike git, so such a file could be listed as changed, or with
  another diff than git's. Where `.gitattributes` name the attribute, the status and the diffs of those files are now
  read with git.
- **Dropping several selected stashes together selects the row in the place of the first one**, also when a refresh
  reads the repository between one drop and the next (an antivirus or a loaded machine makes it likely): the
  selection could land a row or more lower.

### Security
- **Dependencies updated for the RustSec advisories** of `serde_json` and `curve25519-dalek`, and away from versions
  withdrawn from crates.io (`serde`, `owned_ttf_parser`, `pin-project-lite`). CtrlGit does not use the code the
  advisories are about.

## [0.34.0] - 2026-12-21

### Added
- **A security policy**: `SECURITY.md` says how to report a vulnerability privately (GitHub's private vulnerability
  reporting, never a public issue) and that the latest release gets the fixes; the README links it.
- ***Git: Edit Remote URL…* in the command palette**: it asks which remote, then opens the same **Edit Remote URL**
  dialog as the remote's menu in the sidebar.
- ***Preferences: Import Settings…* in the command palette**: it opens Settings and the file picker, as **Import…**
  does.
- ***View: Toggle Git Blame* in the command palette**: it shows and hides the blame of the file or the diff on screen,
  and says why when there is none to show.

### Changed
- **The background fetch no longer fetches inside submodules**: it runs with `-c fetch.recurseSubmodules=false`, over
  `submodule.recurse` and `fetch.recurseSubmodules`, because a fetch inside a submodule runs with that submodule's own
  settings and hooks, which nobody asked for in the background. Its commits come with *Update Submodule*, or with your
  own Fetch or Pull when that one brings the commits that record them (a fetch that brings nothing new does not go
  inside).
- **Importing settings asks first and keeps what belongs to this machine**: after the file is chosen, Settings asks
  before anything changes; the import then takes the file's preferences and themes, keeps your repositories,
  categories, trusted repositories, what each repository hides and your forge accounts with their tokens (adding the
  repositories, categories and self-hosted servers only the file has), and copies `config.json` to a dated
  `config.<date>-<time>.json.bak` first, named in the status bar. It used to replace everything without a question.
- **With `CTRLGIT_CONFIG_DIR`, tokens and passwords are kept apart in the keychain**, under *CtrlGit (<the folder>)*,
  so a CtrlGit started on scratch settings never reads or changes the tokens of your real ones. If you used the
  variable before, type your tokens, AI keys and saved passphrases again once.
- **The README and the user guide say what CtrlGit does, and nothing more**: every sentence of the README, the user
  guide, the architecture and development guides and the release notes was checked against the code, and about 200
  that were wrong, out of date or unmeasured were corrected or removed. Among them: a branch or tag label checks out
  on a double-click, not a click; *Merge Tool Fills the
  Window* was described backwards; there are no macOS
  builds; and no speed or memory figure is given that a measure does not back (the old "60 FPS" is gone).
- ***Enable inline file blame* in Settings is now *Show the blame button***: there never was an inline blame; the
  setting (the same one in `config.json`) shows or hides **Toggle Git Blame**.
- **A file over 50 MB opens only when asked**: the file view and the blame say *This file is too large to show (N MB).*
  with **Show Anyway**, as a diff does, and remember the answer for that file until CtrlGit closes.
- **Undo of a reset puts back exactly what the reset changed, or refuses**: it reads from the index and the files
  whether the reset was soft, mixed or hard, and undoes it the same way (a soft reset moves the branch only; a mixed
  one the branch and the staging of its files, keeping what you staged since; a hard one writes its files back). A
  hard or mixed reset whose files you changed since is refused with git's reason, and nothing moves, where Undo used to
  move the branch, leave the files and say *Undid the reset*. A reset run in a terminal is undone by the same rule. Redo does
  the undone reset again the same way: a mixed reset redone no longer writes over the files.

### Fixed
- **The merge tool keeps picks not saved**: with sides ticked and not saved, ↓ or ↑, a click on another file, on the
  same one, on a commit or a branch, dropped them and read the file again. CtrlGit now stays on the merge tool and the
  status bar says *Your picks for '<file>' are not saved: save them, or close the merge tool to drop
  them*, as the header's arrows already did. What CtrlGit selects by itself (the first commit found by the graph's
  filter after a refresh, a bisect step) waits and says nothing; *Edit File* opens no editor behind the merge tool.
- **A conflicted file already resolved on disk opens as it is**: resolved in another editor, or by rerere, it opened
  with side A ticked and **Save** on, and `Ctrl+S` wrote side A over the resolution. The Output now shows the file as
  it is on disk, with no side ticked and a line that says so (*… was changed after git wrote its conflict*); **Save**
  keeps it, a tick on A or B replaces it, **Reset** brings it back. A file git left as side A (a `-merge` attribute)
  still opens with A ticked, and so does a file whose markers are of its own `conflict-marker-size`: still in
  conflict.
- **Save in the merge tool no longer writes over a file another program changed**: if the file changed on disk since
  the merge tool opened it, nothing is written and **File Changed on Disk** asks: *Cancel*, *Overwrite* (the change
  goes to the bin first when the bin is on) or *Reload from Disk*. A Save after one whose `git add` git refused
  finds the merge tool's own text on disk and writes, without asking.
- **The status bar keeps its room during a merge, a rebase or `git am`**: it kept 210 px for a button it no longer has,
  and a message was cut short with that room empty beside it.
- **Opening the repository already shown keeps unsaved work**: its row in Repositories, or its folder dropped on the
  window, read it again and dropped the merge tool's picks, an editor's text and a rebase plan not saved. CtrlGit now
  says *Already open: <name>; nothing was reloaded, to keep your unsaved work*.
- **Work begun while a repository is looked at before it opens is asked about**: text typed in an editor while the
  check before *Trust This Repository?* ran was dropped when the repository opened; CtrlGit now asks first, as it does
  for a click on another repository, also after *Trust and Open*.
- ***Drop Stash*, *Apply*, *Pop* and *Branch from Stash* act on the stash you picked**: a stash pushed or dropped in a
  terminal moves every `stash@{N}`, and CtrlGit could drop or pop the stash that had taken its place. The stash is now
  found again by its commit; one no longer listed is refused (*The stash '…' is no longer in the list: nothing was
  dropped.*). Stashes picked together, and the stash picked in the palette's *Drop Stash*, stay picked after such a
  change.
- **Coming back to a file being edited, `Ctrl+S` saves it and Space no longer stages it**: back on the file by a click
  or with Alt+↓ / Alt+↑, the keyboard was in no editor, so `Ctrl+S` did nothing and Space staged the file as it was on
  disk.
- ***Branch from Stash* no longer deletes a repository where the stash's commit has a file**: it is refused before git
  runs, naming the repository, as every checkout is.
- **The AI model is kept after an update from 0.32**: a model typed in *Settings → AI Assistant* was cleared at each
  start.
- **Undo of a mixed reset over a commit that added a link or a submodule** works: the reset was taken for a hard one
  and Undo was refused, saying changes were in the way, also in a repository of SHA-256. A link changed since is
  refused, as a file changed since is.
- **A checkout with local changes in a large sparse checkout starts a few git processes**: the files outside the cone
  were read a few hundred names per `git diff`, hundreds of processes on a large repository; they are now read in one.
- **After a cherry-pick of several commits the panel compares the commits made**: it showed the files of the commits
  picked, or of the first one made.
- **With `log.showSignature` set, reword, *Amend*, drops and rebases read the commit's message only**: the signature's
  check went into the message, and a drop or a rebase was refused.
- **A rebase stopped at `edit` with the message unchanged keeps the commit**: with `i18n.logOutputEncoding` or
  `log.showSignature` set, *Continue Rebase* wrote the commit again with a new id, and a signed commit lost its
  signature.
- ***Copy N Commit Hashes* with a stash selected copies the stash's id too**, as the stash row's own menu does; with
  only the working tree row selected it is off and says why.
- **A job of a repository no longer shown says how it ended**: the status bar stayed on *Staging… (in <name>)*; it now
  says the outcome, named (*… (in <name>)*).
- ***Confirm Force Delete Branch* no longer waits minutes before its button turns on**: to name another branch that
  holds the commits, it looked through the tags too, which on a very large history without a commit-graph took
  minutes. It now looks through the local and remote branches only; commits held by a tag alone are said as *also in
  other branches or tags*.
- **An image clicked after a file's pencil shows as an image**: it said *This file is not UTF-8 text.*, with no pencil
  to leave it by.
- ***Retry* on a settings file that could not be read gives back its graph columns and sidebar sections**: the window
  kept the defaults it started with and wrote them over the file's.
- **The warning of a damaged `config.json` or `commit-messages.json` stays on screen**: *Repository refreshed* covered
  it within a second; it is now said once the repository is read (after the check of a repository not trusted yet),
  joined with any other warning of the start.
- **A git command that fails without a message is named in the error**: the background fetch's read *git -c exited
  with status 1*; it now names `fetch`.
- **A repository with hundreds of submodules opens without the wait**: opening started three git processes for each
  submodule (the check before *Trust This Repository?*, then where it is and how far ahead or behind): about 1,800 with
  600 submodules, and *Loading* for about 29 seconds on our Windows machine. It now starts the same few whatever the
  submodules, and the graph is there in about 2 seconds, or about 3 where the files inside the submodules are looked
  at too (`docs/spec/quality.md`, QA66). A refresh no longer goes over the whole list of changes once for each submodule.
- **No git at every refresh with submodules in deep folders on Windows**: where the path to a submodule's Git folder
  passed 260 characters, each refresh ran `git status`.
- **A submodule's folder that a checkout removed no longer asks for trust**: after switching to a branch without a
  submodule, its Git folder stays in `.git/modules`, and *Trust This Repository?* listed it as *(could not be read)*;
  its settings are now read, and the question comes only if they run something or its folder was outside the repository.
- **The check before *Trust This Repository?* no longer waits for good** on a submodule whose `.gitmodules` is a link to
  Git's own output: Git is stopped there after 10 seconds, the submodule is said not read, and the question comes.
- **The blame of a long file scrolls**: every frame laid out every line of the file, so the blame of a file of many
  thousand lines hardly moved and held a great deal of memory; it now lays out only the rows on screen.
- **The blame is of the file on screen**: changing *Ignore whitespace and moves in blame (-w -M)* over a commit's file showed the
  working tree's blame; stepping to another file could leave *Loading Git Blame annotations...* for ever; a file
  changed on disk, or a new commit, left the old blame. The blame is now read again for what is shown, also after a
  refresh, and only when the file or `HEAD` changed. A file with no blame says why in its place (*This file is not
  committed yet: it has no blame*) and the blame stays on for the next one.
- **Opening a file no longer stops the window**: the file view read the whole file, and ran `git show` for one missing
  from the disk, in the frame of the click; it is now read in the background, the window saying *Reading the file…*
  when it takes more than a moment. The same goes for what the menus of files read of the Git LFS attributes, for the
  patterns in *Settings → Git LFS*, for the AI programs that *Settings → AI Assistant* and **Auto-resolve with AI**
  look for, and for the git shown in *Settings → General*.
- **The window no longer waits for git on conflicts**: **Save and mark resolved**, *Mark resolved*, **Mark all
  resolved** and the staging after the external merge tool closes ran `git add` in the frame of the click, which
  stopped the window; they now run in the repository's queue, in the order of the clicks. While a file is saved it
  stays on screen, read-only, and the next conflict opens once it is staged; if git refuses, the file stays open with
  your picks and the status bar says why. Opening a conflict reads its versions in the background too: what is on
  screen stays until the file is read, the last one clicked opens, and it does not come back over a view you went to
  meanwhile. The panel's *rerere* line no longer reads the recorded resolutions on the window's thread.
- **The conflicts panel says which patch a `git am` stopped at** (*Patch 2 of 5*), as it does for the commits of a
  rebase; with two patches that stop on the same file, the merge tool opens the second one's conflict instead of
  keeping the first's.
- **A push checks every submodule commit it records**: a submodule added and removed again within the pushed commits,
  with its folder still there, and a repository added without a `.gitmodules` were not checked, and their commits could
  be published without being on any remote of theirs. **Submodule Commits Not Pushed** now names them, as
  `git push --recurse-submodules=check` refuses them.
- **The user guide describes rerere**: what *Git: Toggle Reuse of Recorded Resolutions (rerere.enabled)* and *Git:
  Apply Recorded Conflict Resolutions (rerere)* do and what the panel's line means.
- **The Linux kernel's graph scrolls to its last commit**: a commit written in ISO-8859-1 (an `encoding` header, as
  191 of the kernel's from 2011) stopped the history read in the background, which then read every later page with
  `git log --skip`, slower and slower, never reaching the end. Such commits are now decoded as `git log` decodes them
  (a byte per character), in the graph, a commit's details, a pull request's proposal and *Force Push*;
  a commit in any other encoding (the kernel's 21 in ISO-8859-2) is converted by git, that commit alone, and the
  history goes on loading. The `encoding` header is found wherever it is among the headers, as git finds it.
- **Commits read with git are UTF-8 whatever `i18n.logOutputEncoding` says**: with it set to another encoding, the
  graph's search, a commit's details, a file's history, the rebase plans, bisect, lost commits and the authors offered
  in the commit box showed U+FFFD for every accented letter. They now ask git for UTF-8, as the in-process reads give.
- **The window no longer waits for git in Settings, at a tab switch, on a commit not loaded or on AI Generate**:
  drawing the *Git & Identity*, *Submodules & Worktrees* and *Editor & Line Endings* pages (or the first search of
  Settings) started six `git config` processes in one frame, and each choice of `core.autocrlf`,
  `rebase.updateRefs` or `push.recurseSubmodules` wrote it in the frame of the click; they are now read together in
  the background (*Reading git's configuration…*) and written as a job. Opening a repository or switching tabs no
  longer reads `commit.gpgSign` on the window's thread (the commit box's *Sign* follows the refresh's read), selecting
  a commit not loaded yet counts the commits before it in the background, and *AI Generate* looks for the provider's
  CLI there too (*Preparing a commit message with AI...*).
- **The graph's rows take less memory**: each row kept an unused copy of its lanes, and every row its own copy of the
  author's name and email; the lanes are gone and the names are shared between the rows. On the Linux kernel, a
  million rows hold 1 286 MB instead of 1 379 MB, and the whole history, 1 510 633 rows, loads to its last row in
  279 s (`docs/spec/quality.md`, QA12).
- **`Ctrl+S` saves in the merge tool**, as the Keyboard Shortcuts page said: it is **Save and mark resolved**, from
  the Output and the find bar too, with the same question about AI answers not reviewed. While a conflict is still
  open it writes nothing and the status bar says why. Nothing took the key before.
- **`Esc` in Compare's edit mode goes back to the line the editor had at its top**, as *Back to the Comparison* does;
  it left the stream where it was before the file was edited.
- **A commit's file in the file view offers the history of lines**: *Show History of Selected Lines* in its menu, and
  *Show History of Line N* in its blame, with the lines as that commit has them. The file view opened from a Markdown
  link or with *Previous/Next File* never offered it, and its blame's entry was always off. That blame is now the
  commit's: reached with the blame on it said *Loading* for good, and a change of the blame's settings showed the
  working tree's copy.
- **The Files tab follows the files of the repository**: a commit, checkout, pull or `git rm` that adds or removes
  files shows in the tree at the next refresh, with the tree left on screen meanwhile; it used to wait for **Reload
  Files** or a repository switch. The list is read again only when the index changed, on a thread.
- ***Line Endings of Saved Files* says what it applies to**: the merge tool's Output when it is saved. The file editor
  keeps each file's own line endings, as it always did and as other editors do; the setting's text said it applied to
  every file CtrlGit writes.
- **The crash log has the backtrace**: `ctrlgit_crash.log` now holds where the panic happened whatever the
  environment says; started from a menu, a dock or a file manager it said only *disabled backtrace*.
- **Worktrees whose folder name starts or ends with a space**, or holds a line break, are listed with their real
  folder: with Git 2.36 or newer the list is read with `git worktree list --porcelain -z`. Before, the spaces at the
  end were cut, so the worktree could not be opened, removed or locked from the sidebar.
- **An internal error while Compare reads its files, the graph reads its next page or the image viewer decodes an
  image is said** (*CtrlGit hit an internal error …*) instead of a spinner that never stopped; the graph then reads
  its history again whole, as it does when a page cannot be appended.
- **BMP, ICO and TIFF images open in the image viewer** on every system, in the diff, in Files and in Compare's
  previews. They said *Image decode error*, but for a BMP on Windows and a TIFF on macOS.
- **Rewording the last commit while an operation is stopped** is done only where git says *You can amend the commit
  now*: at an `edit` stop of a rebase (also after the commit was amended there), where the dialog says it is the
  commit the rebase stopped at and that **Abort** drops the new message with the rest. At any other stop (a conflict, a `break`, a merge, a cherry-pick, a revert, a
  bisect, `git am`) the status bar says why and no dialog opens. CtrlGit used to amend whatever commit HEAD was: at a
  rebase stopped on a conflict, the commit before the step, which can be one of the branch rebased onto.
- **Rewording an older commit in a repository with commits in ISO-8859-1** writes the reworded commit and the ones
  after it in UTF-8, as `git rebase` does: authors, committers and messages converted, the `encoding` header gone,
  and bytes that are not UTF-8 in a commit without that header read as ISO-8859-1, as git reads them. The reworded
  commit used to keep its author's name in Latin-1 bytes, unreadable as UTF-8, and the commits after it said
  ISO-8859-1 over a committer written in UTF-8. A commit in another encoding (ISO-8859-2, Shift_JIS…), or a
  repository whose `i18n.commitEncoding` is not UTF-8, is refused with the reason before anything is written: the
  interactive rebase editor, where git converts them, rewords it.
- **Settings are no longer lost when CtrlGit runs in several windows, or when `config.json` cannot be read**: each
  save reads the file again and writes only what that window changed, under a lock between the windows, so a
  repository opened, trusted or hidden in one window is kept when another saves (the open tabs and the layout are
  those of the window that saved last). A `config.json` that cannot be read when CtrlGit starts is tried again a few
  times; then CtrlGit starts with the default settings and never writes over the file, on exit neither, and a banner
  above the graph says so with **Retry** (also *Preferences: Retry Reading the Settings File*) and **Show in Folder**.
  Before, the next save wrote the defaults over every preference, recent repository and trusted folder. A damaged file
  is copied to a dated `config.<date>-<time>.json.bak` (the ten latest are kept) instead of the single
  `config.json.bak` a later repair overwrote; a setting a newer version wrote in a form this one cannot read is kept
  as it is; a file that cannot be replaced (held open on Windows) is no longer written in place; and a save that fails
  outside Settings says so in the status bar instead of the change being gone at the next start.
- **A slider of Settings writes `config.json` once, when you let it go**, not in every frame it moves.
- **Previous commit messages are no longer lost**: several windows that commit keep each other's messages, where the
  last to commit replaced the file (*Clear History* still forgets the repository's messages, the other window's too); a `commit-messages.json` CtrlGit cannot read is copied to a dated
  `commit-messages.<date>-<time>.json.bak` instead of being replaced at the next commit, and one over 4 MB or over its
  limits is copied before its oldest messages are left out; the status bar says where the copy is. The file now has a
  version; one of 0.33 is read as it is.
- **A token saved in one window is no longer deleted from the keychain by another**: a save rewrote the keychain's
  list of CtrlGit's entries from its own memory, dropping one another window had just added.
- **An AI section of `config.json` with one unreadable field keeps the others**: the provider, model and endpoint
  were all reset together; now only that field is, it is named, and an unreadable *Enabled*, provider or endpoint
  (one of a newer version) keeps the AI off, so no diff goes to a provider you never chose.
- **Unticking *Use separate Push URL* takes the old push URL away**: *Edit Remote URL* left the remote's
  `pushurl` in place when the box was unticked or the fetch URL typed there, so pushes kept going to the old address.
  Now every push URL of the remote goes and `git push` uses the fetch URL, as git does for a remote with none; a push
  URL kept as it was leaves several in place, where saving used to fail with git's *multiple values*.
- **A stash applied in conflict says what is true**: the status bar said *…then continue, or abort*, with nothing in
  progress to continue or abort. It now says the stash was applied with N conflicted files and stays in the list (a
  pop: kept, as git does, to drop once they are resolved).
- **A cherry-pick stopped on a conflict is called a cherry-pick**: one started from the graph's editor showed
  *Rebase in progress*, **Rebase Conflicts**, **Continue Rebase** and *Abort Rebase*. It now shows the cherry-pick's
  bar, panel (*Picking commit abc1234 onto main*), buttons, questions and palette commands; git still runs it as a
  rebase, which the guide says, so a terminal goes on with `git rebase --continue`.
- **A cancelled or failed search for lost commits no longer says nothing is lost**: after **Cancel**, or an error of
  `git fsck`, the Reflog's *Lost Commits* said *No lost commits* and *0 lost* though the search never finished; it now
  says *stopped* and to reload.
  Showing another repository stops the search too, instead of letting `git fsck` walk the whole history.
- **An archive exported to a relative path goes into the repository**: its folder was created where CtrlGit was
  started, and the export failed when the repository had no such folder; the path is now taken from the repository's
  top folder, as for a patch. The user guide describes the archive export.
- **Replacing a custom theme's colors asks first**: *Customize*, *Save to Custom 2 / 3*, *Copy →* and *Start from*
  wrote over a custom slot's colors without a word; over a slot with colors of its own they now ask, *Replace the
  colors of '<slot>'?*, with **Cancel** and **Replace**.
- ***View: Show Working Changes* keeps the merge tool's picks**: with picks not saved, it (and the *Changes* tab)
  closed the merge tool and dropped them; it now leaves the merge tool open and says to save the picks or close it,
  as the mouse's back button does, with the graph and the merge tool on screen.
- ***Stash Anyway* no longer bins files the stash saves**: with *Include untracked*, a folder standing where the last
  commit has a file went to the bin whole, so its untracked files never reached the stash; now only its ignored
  files, which the stash deletes without saving, go to the bin (a folder of them all ignored as one), and the question
  names only them.
- **A message changed at an `edit` stop of a rebase is kept**: with nothing staged, *Continue Rebase* went on and
  the commit kept its old message; it now amends the message first (not while changes are left unstaged, which git
  refuses to continue with).
- **A checkout no longer deletes a submodule's folder where the branch has a file**: where the branch checked out has a
  file and the current one a submodule or a repository added inside it (at that path or in a folder above), git
  deleted the repository, its `.git` and its uncommitted work, and CtrlGit said only *Checked out*. The checkout is
  now refused before git runs, naming the repository (*Deinitialize it first if it is a submodule, or move it out*),
  as a Hard Reset is; so are *Create Branch Here…* with a checkout, Undo and Redo of a checkout or a reset, a drop of
  commits, *Reset Local to Here*, the fast-forward after checking out a remote branch and *Branch from Stash*. Not yet
  *Check Out Pull Request* (its checkout is the forge's command line) nor *Update Submodule* inside a submodule: git
  still deletes such a repository there.
- ***Deinitialize Submodule…* and *Delete This Submodule…* name a repository in a folder the submodule tracks**: a
  repository there (a clone added with `git add -A`, a `git init` with commits of its own, sound or with a broken
  `.git`) or recorded with no `.gitmodules` entry went with the folder, history and all, unnamed and not in the bin.
  The dialog now names it by its folder, and with the bin on its `.git` (an embedded repository whole) goes there
  first.
- ***Discard all changes* no longer writes into a clone staged where a folder was**: with a committed folder replaced
  by a clone staged in its place, it wrote the last commit's files into the clone over its own changes, while the
  confirmation said the folder stayed. It is now refused, and the confirmation says so when it opens, as a Hard Reset
  is.
- ***Discard all changes* says it unstaged the files of a repository it kept**: with only the staged files of a broken
  repository to discard, it took them out of the index and said *Nothing was discarded*; it now says *Unstaged the
  files of '<folder>/'*.
- **A file held open on Windows no longer stops a Hard Reset or a discard halfway**: with a file open in another
  program that does not let it be deleted (Excel, an editor), the Recycle Bin took the files before it and stopped
  there, and git left the working folder half the commit's. A Hard Reset (bin on or off), a discard with the bin
  (*Discard*, *Discard all*, *Undo Stash Apply*, the other actions that bin files first) now refuse before anything is
  touched, naming the file: *Nothing was reset: 'report.xlsx' is open in another program…*.
- **A discard of a folder whose files are all marked Skip Worktree discards the rest**: given beside other files, it
  failed with git's *pathspec … did not match any file(s) known to git*, sometimes after discarding the other files;
  the folder is now left as the question said, its marked files kept, and the rest discarded.
- **A checkout (or *Reset Local to Here*) with changes to a file marked Skip Worktree is refused before the stash**:
  the autostash stashed the other changes, git refused the checkout again, and putting them back could fail, leaving
  them in the stash behind an error. When a file marked Skip Worktree has local changes the branch changes, nothing is stashed and the message says to turn the mark
  off (*Locally Ignored Files*).
- **git's autostash in a linked worktree is read as git reads it**: an `includeIf "gitdir:…"` naming the worktree's
  own Git directory (or the main one's) was matched against the main repository's, so the question before a merge, a
  pull or a checkout with `merge.autoStash` was asked where git would not stash, or not asked where it would.
- ***Apply This File from Stash* and *Apply Patch* keep a resolution not committed yet when the 3-way merge refuses**:
  before the 3-way merge they cleared the records *Restart Conflict Resolution* needs, also when the merge then
  refused and applied nothing; they are now cleared only after a merge that applied.
- **A long list of repositories kept is never cut to "and 1 more"**: five names are now said in full; from six on,
  four and how many more.
- **On macOS the trust question says where a very long `core.worktree` leads**: a value longer than 1024 characters
  (padded with `./`, for instance) was shown as written and cut before the folder, while Git still followed it there;
  CtrlGit now follows it as Git does and names the folder.
- **Showing another repository no longer acts there on what was chosen in the first one**:
  - the sidebar's keyboard cursor stayed on a row of the repository left, and `Enter` checked out the branch of that
    name in the new one; it now starts from nothing;
  - with both repositories in a bisect, the panel showed the other one's candidates until its own were read, and
    *Good* or *Bad* then marked one of those commits here;
  - a *Save* of the merge tool waiting for a version being kept saved the file of the same path in the new
    repository, with the picks made there; it is dropped with the merge tool, whose picks the switch already said
    were not saved;
  - a double-click on a commit opened the first file of whichever commit's details came next;
  - an action's last word (*Push completed*, *Resolved …*) waited for the repository's read and was said by the next
    repository's, as if about it; it is now said at once, naming the repository: *Push completed (in alpha)*; so is
    the line a Settings action left on the page of another repository;
  - the status bar's last sentence (*Staged 3 files*, *Push failed: …*) stayed under the next repository for up to 15
    seconds, as if about it; it is said again naming the repository it was about;
  - the background fetch of the repository left made the one shown busy: its bar said *Background fetch…*, its
    **Cancel** stopped its own work and not the fetch, and the palette's git commands and *Run without hooks* waited
    for a fetch of another repository; the fetch now keeps only its own repository busy (the Performance Report still
    does not start while it runs, wherever it runs, so its processes stay out of the times measured);
  - with the blame on in a diff, the file of the same path in the next repository opened with *Loading Git Blame
    annotations…* for ever; it gets its own blame;
  - a job still queued or running in the repository left kept the next one's merge tool open on a file resolved in a
    terminal; only the repository's own jobs hold it now;
  - a cherry-pick that ended while another repository was shown selected its commits later, when the next job of its
    repository ended, over the commit clicked since; they are now selected on the return, and only if the selection is
    still the one the cherry-pick started from, as when it ends in the repository shown (a commit clicked while it ran
    stays selected).
- ***Cancel* stops a conflict's side or *Restart Conflict Resolution* waiting in the queue**: the bar said
  *Cancelled* and the job ran all the same once its turn came; one cancelled while it waits now does nothing.
- **A branch, never a tag or the stash of its name**: where a branch and a tag (or the stash) share a name, git takes
  the tag first, and these took the tag: *Pull From…* (which merged the tag and said it had pulled the branch),
  *Create Branch Here* and *Create Tag* on a branch, *Export Archive*, *Take File from Branch…*, *Range-Diff* and
  *Add Worktree* from a branch. They now take the branch, and *Check Out Tag (Detached HEAD)*, *Export Archive* and *Compare* on a tag
  take the tag beside a branch of its name.
- **A branch a rebase in another worktree will move stays where it is**: a rebase started with `--update-refs` in
  another worktree moves the branches stacked on it when it ends, and git refuses to move or delete them meanwhile.
  A drop here moved them all the same, *Clean Up Branches…* offered to delete them, and dragging a branch offered to
  fast-forward them. They are now left out, with *being moved by a rebase* in the worktree named; the worktree's row
  in the sidebar names the branch its rebase or bisect holds instead of *detached*, and its tooltip the branches its
  rebase moves. A worktree whose folder is gone still holds its branch until it is pruned, and is read so too.
- **The check of submodule commits before a push reads the branch pushed**: it read `.gitmodules` from the working
  tree, so *Push To…* of a branch not checked out, or a branch dragged onto a remote one, that records a submodule
  commit no remote has went out without the question; and a submodule moved since its last commit was not checked.
  It now reads the pushed commit's `.gitmodules`, as git does, and finds each submodule in the folder it has now.
- **The selection after dropping commits, or after a commit, is the one meant**: on a busy computer a refresh could
  land in the middle of the rebase, and the graph then selected another commit than the one that took the place of
  those dropped, or none after a commit of every change.
- **Git LFS is found also in a folder's `.gitattributes`**: a repository that tracks files only from there, or from
  `.git/info/attributes`, was said not to use Git LFS, and the palette's LFS commands and Auto-Prune were off. Looking
  for them downloads nothing in a partial clone. **Untrack** also takes out a pattern Git LFS leaves where it
  is and says nothing, as one written in quotes. With *Read backend* on *Git only* a file's menu now reads every
  `.gitattributes` too, through `git check-attr`.
- **A remote that *Fetch All* skips is not asked for its tags**: with `remote.<name>.skipFetchAll`, git leaves the
  remote out and CtrlGit still ran `git ls-remote` on it after every fetch.
- **A model the AI settings of 0.32 chose by itself is forgotten also after a step back**: a `config.json` opened by
  0.33, then saved by 0.32, kept 0.32's old default; and a keychain that is locked, or that did not answer, is told
  apart from an empty one by the keychain's own answer and not by a word of its message.
- **The lists of AI models**: Codex's is read also when the program prints something around it; a page of Antigravity
  that asks to sign in is no longer listed as models; a provider that repeats a page is not asked 20 times.
- **A dialog's buttons no longer jump as its answer arrives**: for a frame they stood 45 points from their place, and a
  click on **Force Delete (-D)** right then did nothing.
- ***Restart Conflicts* never waits for good**: if what the Recycle Bin would keep cannot be read, the question says
  so.
- **The menu of a branch dropped on another one stops its read of git when it closes**, and reads only whether one
  contains the other instead of counting every commit between them.
- **The *Preview* mark of Bitbucket and Azure DevOps** is also beside their account in the *Init* tab's **Create on a
  service** and in *Settings → SSH*.
- **The command palette finds *Create Pull Request…* by `new pull request` and `new merge request`**, and the CI
  status by `merge requests`.
- **Tooltips and descriptions that said something else than what CtrlGit does**: *Quick Stash* names the message it
  gives the stash, *Put Back* runs `git clean -fd`, lines are staged also with whitespace differences hidden, and the
  diff tool's *git's own* names `diff.guitool` and `merge.guitool`, which come first.
- **A repository whose `.git` goes through `/proc` asks to be trusted** (Linux): that path is another folder for each
  program, so CtrlGit looked at one while git ran the commands and hooks of another. So does one whose Git folder has a
  link to the working tree, or to nothing, in place of its hooks, one hook or its settings, and one whose settings
  include any other file: harmless now, what it leads to can be a program after the next checkout.
- ***Confirm Force Delete Branch* says what goes**: only the branch's name when another branch or tag has its commits,
  otherwise how many commits nothing else names, and the `git branch <name> <commit>` that brings the branch back. It
  said the commits were discarded for good in either case.
- ***Push Rejected* and *Force Push* say what the same push did send**: *The tag 'v1' was sent: only the branch was
  refused.*
- **A cherry-pick that stopped on a conflict ends as one that did not**: after **Continue Cherry-pick** or *Skip* the
  graph selects the commits made and the status bar counts them.
- **A repository given on the command line enters the recent repositories.**
- **The commit of a stash in the graph** no longer offers *Cherry-Pick* and *Revert*, which take it for a commit of the
  history: *Apply Stash* is there for it.
- **A branch dropped on the remote branch it is published as** no longer offers a pull request of the branch towards
  itself.
- **The palette's hex view over an image** is off and says why; it said *Hex diff viewer enabled* and changed nothing.
- **With no token or key set, Settings no longer says *Saved in the system keychain***: it says where what you type is
  saved.
- **Copying a path, a name, a hash, a link, a message or a log says so in the status bar**, in the same words (*Copied
  the commit hash: …*): some copied in silence.
- **Colors that warn and colors that follow the theme**: *Git: Force Push…* is in the warning's color in the palette and
  *Deinitialize Submodule…* is red; the Reflog's badges, the *ASSUMED* and *SKIPPED* labels, the matches of a search and
  the hex view and the merge tool's notes are drawn in the theme's colors, a light or a custom one too.

### Known issues
- **Check Out Pull Request through `gh`, `glab` or `az`, and Update Submodule, do not check for a submodule's folder
  that the incoming commit replaces with a file**: Git deletes the folder, with the work in it.
- **In a sparse checkout, Undo of a mixed reset can be refused although there are no changes.** Stash, then Undo.
- **Open a repository that came as an archive or a copy only if you trust where it comes from**: the question before
  opening does not find every command that a Fetch or a Pull can run in a nested repository.

## [0.33.0] - 2026-12-16

### Added
- **Installing on Windows and checking a download, explained**: the user guide (*Installing and First
  Launch*), the README and every release page say what Microsoft Defender SmartScreen shows for the
  unsigned installer (*Windows protected your PC*) and how to go on (**More info → Run anyway**), and how to
  check the downloaded file against the release's `SHA256SUMS.txt`: `Get-FileHash` or `certutil -hashfile` on
  Windows, `sha256sum -c --ignore-missing SHA256SUMS.txt` on Linux, `shasum -a 256 -c --ignore-missing
  SHA256SUMS.txt` on macOS.
- **Bitbucket and Azure DevOps say *Preview***: Bitbucket (Cloud and Data Center) and Azure DevOps (and
  Azure DevOps Server), not yet tried with a real account, are marked *Preview* where the service is
  chosen: the Clone window's list (with a note in their connect form), their tabs in *Settings → Cloud &
  Forge Integrations* (with a note on their page) and their kinds under *Self-hosted servers*. The mark's
  tooltip says what it means. GitHub and GitLab.com were tried with real accounts.
- **Reset Output in the merge tool**: beside *Clear Selections*, it puts the whole Output back as it was
  when the file was opened (with what *Auto-resolve trivial conflicts* picked then), after asking, since
  picks have no undo; the file on disk is not touched. Also *Git: Reset the Merge Tool's Output…* in the
  palette. It is enabled once something was picked or typed.
- **A file added on one side only** (git's *added by us* / *added by them*, as when both sides renamed a
  file differently) says so in the merge tool, with *Keep the file* and *Delete the file*, instead of
  calling the other side's missing file a deletion.
- **A tag says whether the remotes have it**: a local tag a remote has on the same commit shows a small
  cloud at the right of its badge in the graph and of its row in TAGS, its tooltip naming the remotes; one
  a remote has on another commit shows a warning icon, whose tooltip says where the remote's points
  (pushing it would be refused). The tooltip shows in the list of a commit's labels too. Read from the remotes' tag lists CtrlGit already keeps: nothing more runs.
- **Git: Fast-forward Branch to Its Upstream…** in the palette lists the branches behind their upstream
  with no commit of their own and brings the one picked up to date without checking it out; the menu of
  such a branch not checked out offers *Fast-forward '<b>' to '<origin/b>'*.
- **With `merge.ff=false`** (or `--no-ff` in the branch's `mergeOptions`), dropping a branch on one behind
  it offers *Merge … into …* beside the fast-forward, for the merge commit `git merge` would make there.
- **New Tab** (`Ctrl+T`, the tab bar's **+**, *File → New Tab*, *Tabs: New Tab*): a tab with the first
  screen; the repository opened, cloned or created from it takes its place, and switching to another tab
  leaves it. `Ctrl+T` opened the folder dialog, as `Ctrl+O` does.
- **File → Quit** has its key, `Ctrl+Q` (`⌘Q` on macOS), and asks about work that would be lost first.
- **In the palette**: *Git: Drop Stash…* and *Git: Delete Tag…* (pick one, then the usual question),
  *Preferences: General*, *Preferences: Graph View* and *Preferences: Editor & Line Endings*.
- **Several commits selected** offer *Squash N Commits…* (consecutive commits of the branch checked out,
  in the rebase editor) and *Copy N Commit Hashes*.
- **More entries where they are looked for**: *Copy Commit Message* (the whole message) beside *Copy
  Subject* in a commit's menu; *Open This Version* in a commit's file menu; *Reset Columns* in the graph's
  header menu; *Quick Stash (Include Untracked)*; *Open First Changed File* of a commit or a stash; *Copy
  Path* in a submodule's menu.
- **A *Delete branch* confirmation** in *Settings → Confirmations*, on at first.
- **The Fetch button's choice in Settings**: *Settings → General → Remote Updates → Fetch button* picks what
  it runs, as the arrow beside it does, and both offer *Pull (merge)* too (also *Git: Pull (Merge)* in the
  palette).
- **Copy Relative Path and Copy Full Path** in every menu of a file or a folder, and every copy (a remote's
  URL included) says in the status bar what it copied.
- **Every setting says where it is kept**: the tooltip of its title names its key (`ctrlgit.… in
  config.json`, or `git config …`).

### Changed
- **The Markdown preview's text takes the whole column, as on GitHub**: paragraphs, lists and headings
  run as wide as code blocks and tables, centered in a wide window. They stopped at about 80 characters on
  the left of the column, short and off center with a wide empty band on the right. The column is now as
  wide as GitHub's for the text's size (about 56 times it: 960 points at the default text size, about 120
  characters); it was about 66 times it, so code blocks and tables are a little narrower.
- **Back to a tab at the same stop, the merge tool is as you left it**: closed, it stays closed; open, it
  comes back on the file it showed, not on the first conflict, or on the next conflict when that file was
  resolved meanwhile (in a terminal, say). Closing the tab forgets it.
- **A repository whose tab is closed starts afresh when opened again**, whether the tab was shown or not:
  its branch folders, the changes panel's lists and the Files tree are as at first (they came back as left
  when the tab closed was not the one shown, and in part when it was).
- **A branch dropped on a remote's row acts on the remote branch it tracks there**, whatever its name,
  instead of offering to publish it under its own name; one whose upstream there is gone is offered
  *Push* to it, without *… and set upstream*.
- **The question of *Delete Tag* says what the remotes have**: that a remote has the tag (the next fetch
  brings it back, as git fetches the tags of the commits it gets), that none has it, or that it is not known because a
  remote's tags were never read.
- **A force push refused by its lease says what matters first, in red**: *Nothing pushed: 'origin/b' has N
  commit(s) 'b' never had…*, readable in the status bar of a window 1280 pixels
  wide; it read "Git error:" first, as if git had failed.
- **Pane B of a stash CtrlGit applied in conflict is named *Stash '<message>'***, not *Incoming (theirs)*.
- **A binary file one side deleted** gets the same buttons as a text file (who deleted it, *Keep
  modified version*, *Delete the file*), saying why it is not shown.
- **Skipping a patch of `git am` speaks of a patch**: *Skip Patch*, *Keep patch*, *Skip patch*,
  *Skipped this patch*, and the palette's *Git: Skip Patch…*.
- **After a file is resolved, the next one is the one after it** in git's order, then from the top,
  instead of the first one left.
- **The AI's models come from the provider, not from CtrlGit**: the button beside *Model Identifier* and
  *Model for Conflicts* in *Settings → AI Assistant* lists the models the provider offers you, asked of
  it the first time the list is opened (opening Settings asks nobody) and kept until CtrlGit closes;
  *Refresh Models* asks again. It reads OpenAI's and compatible servers' `/models` (without the models of
  images, voice and embeddings), Anthropic's and Gemini's lists, Ollama's pulled models, `agy models`
  for Antigravity and `codex debug models` for Codex; the CLIs of Claude, Gemini and Copilot cannot list
  theirs, and the page says so. The *Quick Presets* with names written in CtrlGit are gone.
- **An empty model is the provider's own**: new settings have no model. A CLI then uses its own default,
  Gemini's API `gemini-flash-latest`, a custom endpoint its server's model; OpenAI, Anthropic and Ollama
  need a name, and until one is chosen *AI Generate* is dimmed and says so, and the palette too. Codex and
  Copilot now take a model as the other CLIs do. *Model for Conflicts* left empty is the model of commit
  messages: conflicts no longer switch to a stronger model chosen by CtrlGit. A model named `default`
  counts as empty, as Copilot's saved one did.
- **Settings of 0.32 and before forget the AI models CtrlGit chose for them**: once, the model of
  Copilot and Antigravity, and of OpenAI without a key (Codex or Copilot answered), is emptied, so that
  each CLI keeps using its own; any other model stays as it was. For OpenAI this waits for the keychain:
  with a key the model was the API's, and stays; with no keychain at all (a Linux without a Secret
  Service) there is no key to wait for, while a keychain locked or too slow to answer keeps the model
  until a later start. The old file is kept beside the new one
  (`config.v<N>.json.bak`).
- **The menus**: *File*, *Repository*, *View* and *Help* stay on the title bar while they fit (they
  folded under 1550 pixels); *View* starts with *Graph*, *Compare* and *Reflog Explorer* (`Ctrl+H`) and
  ticks what is on (*Left Sidebar*, *Inspector Panel*, *Git Console*, *Terminal Drawer*, *Word Wrap*);
  *Keyboard Shortcuts* is in *Help* only. The Reflog is called *Reflog Explorer* everywhere, and the tabs
  say what they are on hover.
- **Keys**: `Ctrl+W` closes the file shown, then the tab, and so does the palette's *Tabs: Close Tab*,
  which shows its key; a repository's only tab stays, and says why.
  ``Ctrl+` `` opens the terminal drawer and `Ctrl+J` the Git Console (``Ctrl+` `` opened the console);
  from the terminal, `Ctrl+Shift+P` and ``Ctrl+` `` reach the window. ``Ctrl+` `` is `Ctrl` with the key
  left of `1` on any keyboard layout (on an Italian one it is `\`), so that key with `Ctrl` no longer
  reaches the shell. Under a dialog, the palette or a
  menu, `Ctrl+B`, `Ctrl+Shift+B`, `Ctrl+J`, ``Ctrl+` ``, `F5`, the zoom, `Alt+Z` and `Ctrl+Shift+V` wait,
  as `Ctrl+H` and Undo did. Every key shown in a tooltip, a menu or the Shortcuts page comes from one
  list, with `⌘` on macOS.
- **The command palette**: with nothing typed, the commands that can't run now are listed too, dimmed at
  the end with their reason; a long reason no longer cuts the title, the footer counts in the singular
  (*1 command*), says how many can't run and gives the reason of the row selected. The groups follow the
  menus: *Repository: Reveal in File Manager*, *Open in System Terminal* and *Open in External Editor*;
  *Preferences: Toggle Settings*, *Preferences: Git LFS*; *Discard to the Trash* outside Windows.
- **The Repository menu says why before failing**: *Fetch*, *Pull* and *Push* are off with the reason
  without a remote, *Pull* without an upstream; *Push* reads *Publish* for a branch with no upstream, as the
  action bar does; *Force Push…* stands apart, in the warning's color. Entries that are off in the menus
  say why on hover.
- **Repair Git's File Status** is the name of *Refresh Git's View*, in the palette and above the graph.
- **The repository's name in the title bar** shows the Repositories view, with the sidebar if hidden, and
  hides it again.
- **Undo says what it undoes** (a commit, an amend, a reset, a checkout, a drop of commits), the same on
  the button, the menu and the Shortcuts page.
- **Deleting one branch asks first**, in red, as deleting several did; destructive entries of the menus
  are red, *Delete Tag*, *Remove Worktree…* and *Discard Changes in Folder…* among them. *Delete Category…* of a category with repositories asks and says where they go; *Clear Token…*
  and a server's *Remove…* ask; *Prune Stale Branches* says how many branches it took, and which.
- **Several commits selected** offer only what acts on them all: *Check Out*, *Merge*, *Rebase*, *Reset*
  and the copies of one commit are gone from that menu.
- **After a cherry-pick of several commits** the new commits are selected, and the status says *Cherry-picked
  N commits onto <branch>*.
- **A submodule's menu** starts with *Open*, *Update* and *Edit*; *Discard* and *Delete* come last, in red.
- **The bar of what the graph hides** fits a window 700 pixels wide: its sentence is cut with "…" and whole
  on hover, with one eye, and the button reads *Show All*.
- **One action, one name**, in the menus, the buttons, the palette and the guide: *Check Out Branch* / *Tag* /
  *Commit* (two words), *Force Push…*, *Apply Stash*, *Pop Stash*, *Drop Stash…*, *Stash Changes…*, *Quick
  Stash (Include Untracked)*, *Soft*, *Mixed* and *Hard Reset* under *Reset 'main' to Here*, *Reveal in File
  Manager*, *Open in Merge Tool*, *Lock LFS File*, *Unlock LFS File*, *Manage LFS Locks…*, *Hide … in Graph*
  without "(Mute)" and naming what it hides (*Hide Branch 'main' in Graph*, *Solo Branch 'main' in
  Graph*), *Copy Commit Link*. The palette still finds the old words ("switch", "mute", "view
  locked files"). These entries are in Title Case, with "…" only when they ask something first; the others
  follow in a later release.
- **The menu of a commit starts with what is done every day**; renaming and deleting the branches and tags
  on it are last, in the submenus *Branches on This Commit* and *Tags on This Commit*. *Stashes* is on the
  row of the uncommitted changes only, *Reset* is off with HEAD detached (and says why), unless a rebase or another operation is stopped there, *Hide … in Graph*
  comes after the other entries of a tag or a stash, the pull requests' list actions are on the PULL
  REQUESTS header and *Prune Worktrees* on the WORKTREES header.
- **Local Ignore and Git LFS act on every file selected**, as the menu counts them: *Local Ignore* on the
  files git tracks (a new file, or a deletion staged, is left out and not counted; on such a file alone it
  is not offered), since git refused the whole command for one and marked none. *Lock LFS File* shows only
  for a file git's attributes send through Git LFS, as `git check-attr` says: a `.gitattributes` in a
  folder counts too, and `.git/info/attributes` (with *Read backend* on *Git only*, the top-level
  `.gitattributes` alone). A linked worktree finds its repository's LFS files.
- **A tag only a remote has is deleted from each remote that has it**, whatever its name: the menu offered
  it only when a remote was called `origin`.
- **Settings in their place**: *Diff & Blame* is *Diff, Blame & Merge*, whose description names the merge
  tool and the Markdown preview, with a *Merge Tool* card (its rows
  were on Appearance too); *Move discarded files to the Trash* is on *General* (*Discarded Files*), with
  *Large Repositories*; the SSH key is added to accounts on the *SSH* page alone (each account has a link
  there), made with *Generate SSH Key…*; the Git LFS page has one *Pull LFS Files*; Export and Import are in
  the footer only. *Shortcuts (Cheat Sheet)* is *Keyboard Shortcuts*, as in *Help*.
- **The Settings column shows every page's name whole**, and its search finds the rows of every page
  (Cloud & Forge Integrations, SSH, Git LFS and Keyboard Shortcuts were left out).
- **Settings descriptions say what the code does**, and every "Settings → Page → Card" a text names
  exists: the date column is not relative, the zoom applies at once, the autostash serves merge as well,
  *Ask before sending* shows the diff sent.
- **The words of the glossary**: the *Refs* tab, the *Git Console*, the *Repositories* window (`Ctrl+Shift+O`),
  the *working tree*, *View: Toggle Pull Requests*.
- **The trust question says why a remote's address is listed**: a path or an unknown scheme, or one that
  reads as an option, can make git run a program.
- **The Git LFS commands of the palette say why they can't run** (git-lfs missing, or a repository that does
  not use it) instead of failing with git's "'lfs' is not a git command".
- **One message per action**: "Opened in the file manager: …" and "Could not open the terminal: …",
  whichever entry runs it.

### Fixed
- **A stash no longer deletes ignored files unasked** when your `.gitignore` names a folder (`gen/`, `build/`)
  that you made where the last commit has a file: the stash of the whole working tree (and the checkout with
  autostash) now asks with *Stash Would Delete Files*, and *Stash Anyway* puts those files in the bin first.
  Before, they were lost for good, as with `git stash` itself; a pattern such as `*.log` was already asked about.
- **A discard that can't run says so in one sentence**: when the guard finds before the click that the
  files can't be discarded as they are (a repository where git puts a file back, a Recycle Bin that would
  not keep them), the question says *This discard can't run as things are, and nothing is changed.* in
  place of what the discard would do, and the reason below it in the present (*'f/' stays: …*). It promised
  the bin above *Nothing was discarded: 'f/' stayed…*, the button off. A repository of its own named in the
  files says *so this discard can't run* too, not *will be refused*. With the bin on, the untracked files a
  discard reaches are said to be removed, as they go to the bin with the rest, not deleted.
- **A repository cloned where a committed file was** is listed as git lists it, ` T f` (a type change), with no
  untracked `f/` beside it: the Discard question counted it twice (*3 file(s), 2 of them in repositories that
  stay*).
- **A Recycle Bin that would not keep the files is said before the click** also by a restore (*Restore This
  Version*, *Restore Version Before This Commit*, Compare's *Restore … as in*), *Undo Stash Apply*, *Restart
  Conflicts* and the *Discard Submodule Changes…*, *Deinitialize Submodule…* and *Delete This Submodule…*
  dialogs, their button off, as the discard already did; before, they said it after the click. On macOS and Linux, whose Trash never refuses,
  nothing more is read. The bin's size refusal now says "throw fewer
  files away at a time".
- **The palette finds the pull request commands by GitLab's name**: on GitLab, where the sidebar says
  *Merge Requests*, typing *create merge request*, *check out merge request*, *refresh merge requests* or
  *toggle merge requests* found nothing; it now finds *Create Pull Request…*, *Browse & Check Out Pull
  Requests…*, *Refresh Pull Requests* and *Toggle Pull Requests*.
- **The file manager opened twice** from the button of a file shown whole (blame and history views).
- **The Performance Report's window fits the screen**: its table takes the height the screen leaves (on a
  1080p screen a small repository's report is read whole, it stopped at 440 points), shows a scroll bar
  whenever it is cut off, and in a small window at a high zoom no longer goes past the top of the screen.
  A value just under 90 % of its limit is written with the decimal that shows it (*89.96 ms … pass*, not
  *90 ms … pass*), and a path an error quotes with doubled backslashes is no longer left in the text.
- **The details of a tag of a tag show the commit** with every git: before Git 2.44 they showed the
  inner tag's id as the target commit.
- **A refresh starts no extra threads for a small repository or submodule**: the search for untracked
  files runs on several threads only when the index has a folder big enough to share; with 60 small
  submodules each refresh started a thread per processor for each of them. When that search cannot read
  a folder, the log of the fallback to `git status` names it.
- **A tag deleted here stays listed as the remote's after a clone, a pull, or a background fetch where one
  remote failed**: the remotes' tag lists were read only after a fetch that fully succeeded, so a tag
  deleted in a fresh clone, or in a repository with one remote offline, vanished as if no remote had it.
  Now a clone and every fetch read them (a remote that does not answer keeps its last list), and a pull
  that fetched, or the *Fetch* of one remote in the sidebar, reads the list of its remote.
- **The drop menu of branches past the commits loaded asks git** how they stand (`git rev-list
  --left-right --count`, on a thread, "Reading how … stand in the history…" meanwhile) instead of
  offering every action, both fast-forwards included (*Known issues* of 0.32.0).
- **A push from the drop menu that the remote refuses** because it moved says *Nothing pushed: … Fetch,
  then merge or rebase … and push again* instead of git's message alone (*Known issues* of 0.32.0). When
  git sent a tag in the same push (`push.followTags`), it says so instead (*Pushed tag 'v1'; not done:
  …*), and the tag shows as on the remote.
- **With a merge, rebase, cherry-pick or revert in progress the drop menu offers no merge, rebase or
  checkout**, which git refused, and says why.
- **A merge from the drop menu into a branch not checked out, refused by git after the checkout**, says
  which branch is checked out now.
- **The tooltip of the row a branch is dropped on** no longer comes up over the drop menu.
- **The drop menu keeps to the width of the other menus**: as wide as its longest entry up to 420 points,
  a long branch name cut with "…" and whole on hover. It went past the edge of a narrow window.
- **A click on a branch folder while the refs filter has text** closes it for that filter; it changed
  unseen what the folder showed once the filter was cleared.
- **After the *Force Push* question, *Force Push (--force)* pushes in the repository asked about only**, as
  *Force Push with Lease* does.
- **The merge tool's buttons for a file one side deleted run fewer git processes**: *Delete the file* one,
  *Keep modified version* at most two on a file as git left it (there were up to three), which counts on
  Windows with an antivirus.
- **A `git rebase --continue` in a terminal that a hook refused** now shows the operation panel, as any
  other stop does.
- **The bar's *Continue* with no summary typed** keeps the file open in the centre instead of closing it
  to show the panel.
- **A drag from the line numbers of A or B** no longer selects hidden text.
- **The Output's line numbers and its text, scrolled sideways, are parted by a line**: the text cut at
  the gutter read as part of the number.
- **At 1000x700 the Output's header left an empty band** above the text; it now takes two rows at most
  there, *Output* with the conflict navigator, then the buttons.
- **A model typed in Settings reaches the provider as it is**: Antigravity turned every name into one of
  13 it knew, none of which `agy` still offers, so no model worked, typed or chosen; the Claude CLI got
  `haiku`, `sonnet` or `opus` instead of the version written, the Gemini CLI and API dropped or rewrote
  some names, and settings with a retired Claude 3 model were rewritten at start. Now every name goes
  unchanged (`--model` or `-m` for a CLI), a saved one is never rewritten, and a name the provider refuses
  is said in its words, with where to choose another. Settings of old versions are no longer moved to
  another provider on their own.
- **A cut branch label no longer flickers while a commit's menu is open**: with the menu open, the
  pointer on a label shortened with "…" in the Branch / Tag column opened its list, and moving on to
  another shortened label made that one open and close on every frame, too fast to see: the row only
  looked darker, and the window redrew without pause. Only one list is open now, the one under the
  pointer, kept while the pointer is on it or the menu of one of its labels is open; it opens under
  an open menu, and a name too long for it is shortened there and whole on hover.
- **Right-click menus that name a branch, a tag, a stash or a file are at most about 420 points wide**: the
  menu of a remote branch, or a file's *Filter Graph by '…'* with a long path, was as wide as the
  window. The menus of a commit and of its labels in the graph, of the sidebar's branches, tags,
  stashes, remotes, submodules and worktrees (and their "…" buttons), of every file and folder, and the
  *Pop* button's, and the commit's submenus *Branches on This Commit* and *Tags on This Commit*, are
  now as wide as their longest entry up to 420 points (wider with a larger
  interface font, narrower on a narrow window); a longer
  entry is shortened with "…" and shown whole in a tooltip on hover, and a menu taller than the
  window scrolls. A commit's menu with many branches on it ran past the bottom of the window,
  its last entries out of reach.
- **The graph's *Delete remote branch*** named `origin` whatever the remote; it now asks the sidebar's
  question, with the remote's name.
- **Compare, the Reflog and the terminal with no repository** started git and showed its errors on the
  first screen.
- **The palette opened again after a pick** put what was typed before its `> `, so it searched files; so
  did ↑ (or Page Up) pressed before typing. ↑, ↓, Page Up and Page Down now move only the selection.
- **The menu of a stash's row in the graph** offered to fast-forward, merge, rebase or reset the branch to
  the stash's commit, a commit whose parent is the index; it no longer does.
- **Staging a clone put where a committed file was** asks first, as for any repository of its own, and the
  question says its commit would replace that file, and that left out it stays listed as that file (no
  *.gitignore* advice nor *Add as Submodule…*, which git refuses for a name the index has); *Stage the
  Rest* says it was left out, not staged. A link to a checkout put there is staged as the link git
  records.
- ***Git: Fast-forward Branch to Its Upstream…*** in a repository with no remote says so; it said *Fetch
  first*, with *Fetch* dimmed too.
- ***Settings → AI Assistant* says why nothing can go** without the words of a refused request
  (*nothing was sent*) and without sending you to the page you are on (*choose one below*). The tooltip
  of *Model for Conflicts* names its own key, `ctrlgit.ai.conflict_model`.
- ***Git: Range-Diff Current Branch with Its Upstream…*** with the upstream gone did nothing; it is dimmed
  with the reason. The reason of *Continue Without Hooks* named *Git: Retry Without Hooks*, which the palette
  listed under another title.

## [0.32.0] - 2026-12-13

### Changed
- **CtrlGit is tested with Git 2.39 and later**, the git of Debian 12 and of macOS, down from 2.45:
  every test of the core passes with 2.39.5, 2.43.7 (Ubuntu 24.04), 2.45.4 and 2.56.1. The banner
  above the graph shows only for a git older than 2.39, and no longer says that what CtrlGit says
  about a push may be wrong. Still a warning, never a block.
- **The working tree's status is read faster, most of all on Windows**: CtrlGit's own reader looks for
  untracked files on several threads (it read one folder at a time), as `git status` does. On 100,000
  files on the Windows test machine the status read again went from 1.6–1.7 times as long as
  `git status` to 1.0–1.2 times (*Help → Performance Report*, whose target is 1.2 ×); on Linux it is a
  little faster than before. What the list of changes shows is unchanged.
- **The Performance Report reads as a report**: its window shows a table, in the order of the measures,
  with the measure, its value, its limit and its result on each line (*pass*, *near* when it passes at
  90 % of the limit or more, or *FAIL*, in the theme's colours, light or dark), then the context
  it was measured in (CtrlGit, git, system, processor, antivirus, repository, settings) in a block of its
  own, how it was measured and the notes. The text copied to the clipboard is plain text with the same
  columns aligned. The measures are unchanged.
- **Dragging a branch onto another offers what moves which branch, both ways**: the branch behind is
  fast-forwarded whichever of the two you drag, so `main` dropped on `origin/main` after a fetch offers
  *Fast-forward 'main' to 'origin/main'* (it offered a rebase, a merge and a force push), and `main` dropped on
  a local branch ahead of it is fast-forwarded too. The menu leaves out what would do nothing (a merge or a
  rebase that is the same fast-forward, *Push … and set upstream* to the branch already tracked, a pull request
  with no commits) and the plain push of diverged branches git would refuse, saying to merge or rebase first. A
  branch dropped on a remote's row acts as on the remote branch of its name, and is published there when there
  is none.
- **A force push from the drop menu asks first**: *Force Push (with lease)* opens **Confirm Force Push**, which
  says which remote branch it replaces, as every other force push does.

- **The trees and sections open and close as other apps do, and each repository keeps its own**: the
  sidebar's Files tree starts with every folder closed (its first level was open); everything else, the
  folders of branches, the changes panel's lists and their folders, starts open as before. What is opened or
  closed is kept for each repository while CtrlGit runs: the folders of branches, the Unstaged, Staged and
  Conflicts lists and the folders of the changes were one choice for every repository. The sidebar's
  sections (LOCAL, REMOTE, TAGS…) stay one choice for every repository, kept across restarts.

- **An operation that stops shows where to go on, from any view**: a merge, rebase, interactive rebase,
  cherry-pick or revert that stops on conflicts brings back the graph with the working changes selected and
  opens the first conflicted file in the merge tool, from *Compare*, *Reflog* or a selected commit too. An
  interactive rebase stopped at an **Edit** (or a rebase a terminal stopped at an `edit` or a `break`) shows
  the operation panel with **Continue Rebase** (nothing opened), titled *Rebase Stopped at <commit>*, with no
  word about conflicts (it read *Rebase Conflicts* and *Conflicted Files (0)*). A stop in a repository other than the one shown
  is said in the status bar (*'api' stopped on 1 conflicted file: switch to it…*), not as a failure, and its
  merge tool opens when you show it again.
- **The merge tool fills the window**: opening a conflicted file hides the left sidebar and the inspector,
  so A, B and the Output get the whole width. The operation's bar above it keeps **Abort** and **Resolve
  Conflicts (N)**; ✕ or `Esc`, the last file resolved and **Abort** bring both panels back, and their buttons
  (`Ctrl+Shift+B`, `Ctrl+B`) or **Resolve Conflicts (N)** bring them back for that time. *Settings →
  Appearance → Merge Tool Fills the Window* (`ctrlgit.conflicts.fillWindow`, on) replaces *Hide Left Sidebar in
  Conflict View*, and keeps the choice made there.
- **A file deleted on one side and changed on the other asks with buttons**: the merge tool says which side
  deleted it and which changed it, and offers **Keep modified version**, **Delete the file** and **Keep base
  version**, with the modified version shown below, and the status bar says *Kept the modified version of …*
  or *Deleted …*, from the buttons and the palette's *Use Current/Incoming Version of Conflict* alike. Deleting
  it meant ticking a pane with no lines.

### Fixed
- **With a Git older than 2.43, a force push with lease works and a refused push is explained
  right**: CtrlGit gave git the commits to leave out after a `--not` line, which Git 2.39 refused
  (the force push failed) and Git 2.42 read otherwise (a push refused, a rewrite taken for someone
  else's commits). They are now written `^<commit>`, which every git reads.
- **With a Git from 2.38 to 2.44, a folder in a submodule's Git folder (`.git/modules/<name>`)
  opens the submodule**, as with newer gits, instead of the repository above it.
- **A drop of commits stopped by a hook and continued without hooks ends with a Git older than
  2.43** too: such a git put the stopped commit back on the list as well, and continuing picked it
  a second time and stopped on it as empty. With a Git from 2.39 to 2.55, a rebase step a hook or a failed
  signature refused is finished by *Continue* also after a `git rebase --continue` typed in a terminal, or with a
  fix staged on a file the step adds (with 2.39, not both together), and **Skip commit** goes on with the next
  commit instead of picking the refused one again and stopping on it forever.
- **Fast-forwarding a branch that is not checked out no longer fetches every submodule**: with
  `submodule.recurse` or `fetch.recurseSubmodules` set, the local `git fetch` behind it went to each submodule's
  remote, and said it failed when one did not answer, although the branch had moved.
- **Edit Submodule writes a moved submodule's URL and branch into its own section with Git 2.39–2.42**:
  `git submodule set-url` and `set-branch` of those gits took the path for the name, and added a second section to
  `.gitmodules` that nothing used. CtrlGit now writes `submodule.<name>.url` and `.branch` itself, then syncs the
  URL as `set-url` does.
- **Restoring a lost stash refuses a commit that is not a stash with a Git older than 2.43**, as
  newer gits do: it was stored, and every apply of it failed.
- **Range-Diff's *Show in Graph* finds the commit with Git 2.39**: that git gave short ids
  whatever CtrlGit asked; the comparison now asks for the whole ids in a way every git
  follows.
- **The conflict preview of a rebase works with Git 2.44**: it replays the commits one by one from
  Git 2.45, where `git merge-tree` takes a tree as the base; with 2.44 it failed, and now shows
  the merge as a guide, as with 2.38 to 2.43.
- **A tag of a tag points at its commit with a Git older than 2.44 when the refs are read with
  git** (in-process reads off): such a git gave the inner tag.
- **The merge tool's title no longer draws the conflict count over its buttons**: when the file's name, its
  place (*file 1 of 4*) and *(N conflicts)* do not fit beside the buttons, the buttons go to a line of their
  own; the name was squeezed to "…" and the count drawn over *Open in External Merge Tool*.
- **The merge tool no longer shows a conflict that is over**: open on a stash applied in conflict, it kept
  showing the stash's lines when a merge or a patch started since (in a terminal) stopped on the same file,
  and saving would have written them over it. It reads the file again.
- **Scrolling the merge tool sideways keeps it in place**: the Output moves with A and B to the same column
  (it went back towards the left for a frame, or stopped, when its own lines were shorter); the line
  numbers, the conflicts' accent bars and ticks stay at the left of each pane, and the caret moved to a
  line's start is never hidden under them; the bands of the conflicts reach the right edge however far the
  text is scrolled.
- **Coming back to a repository finds its Files tree as it was left**: it opened its first level again,
  whatever had been opened or closed. A filter no longer leaves open every folder it matched once it is
  cleared, and **Reload Files** keeps the folders open that are still there. Coming back from a repository
  shown with the sidebar hidden, or with its merge tool filling the window, no longer finds "No files found".
- **Dropping a remote branch on a local branch ahead of it offers to push the local one there**: the push was
  offered when the local branch was behind, where it had nothing to send.
- **A local branch named `LOCAL`, or like a remote, is a branch when another is dropped on it**: it was taken for
  the LOCAL header or the remote's row.
- **Rebasing a branch that is not checked out, from the drop menu, no longer checks it out first**: *Rebase
  'topic' onto 'other'* runs `git rebase other topic` as git does, so with changes in the working tree it is
  refused and the branch you were on stays checked out (it was left on `topic`); with `rebase.autoStash` it goes
  on, as git does. A rebase that would overwrite an untracked file the branch adds is refused before it starts,
  as the checkout was.
- **With a Git older than 2.56, a hook that stops a cherry-pick or a revert shows its own words only**: git's
  extra line `fatal: cherry-pick failed` is left out of the panel's tail of the hook's output.
- **The Performance Report never writes a value over its limit as the limit**: 100.4 ms against 100 ms
  was written "100 ms" with *FAIL*; it is now "100.4 ms".
- **The Performance Report names no folder of a linked worktree**: an error about a linked worktree's
  index named the main working tree's folder; it is said as `<repository's git folder>`.
- **With a sparse index, the Performance Report says what its status result compares**: the refresh
  uses the faster of the two readers there, and the result is CtrlGit's own reader against `git status`.
- **Leaving the repository while the Performance Report runs says so in a sentence of its own**: "Performance
  Report stopped: its repository is no longer shown", read whole in the status bar, instead of "Closed the
  Performance Report unanswered".

### Known issues
- **Dragging a branch onto another on a long history can still offer what git refuses.** When the
  commits loaded (*Settings → Graph View → Initial Commits to Load*, 1 000 by default) can't tell how two
  branches relate (one's last commit, or their common base, is beyond them, or one merged history from beyond
  them, or the graph is filtered by a path), the drop menu offers every entry, among them a *Fast-forward* and a plain *Push* that fail on diverged
  branches. Branches that diverged within the commits loaded get the diverged menu. Loading more commits, or
  *Fetch* then the toolbar's *Pull*/*Push*, avoids it.
- **A plain push from the drop menu that the remote refuses shows only git's message** (`! [rejected] main ->
  main (fetch first)`), not the explanation and *Pull* the toolbar's *Push* offers. Fetch, then drop again.

## [0.31.0] - 2026-12-12

### Added
- **Performance Report** (*Help → Performance Report*, *Help: Performance Report* in the palette):
  measures CtrlGit on the repository open, on your machine and with its antivirus, and copies a
  short text to paste in a chat. It times the open until the graph is drawn, the status read by
  CtrlGit and by `git status`, the longest frame while the graph and the lists scroll, and how
  long the window stops on opening a diff, a stage, a discard of a file and the refresh after
  them, each with the threshold of CtrlGit 1.0 and *pass* or *FAIL*; it adds the tracked files,
  the versions of CtrlGit and git, the build, the system, and on Windows the antivirus. It
  changes nothing in the repository: the stage and the discard are timed up to the job queue and
  not run, and the background fetch waits for the report to end. It shows what it is measuring,
  with *Cancel*. A new *Help* menu holds it, with *Keyboard Shortcuts*.
- `scripts/bench_repos.py files`: a repository of 100 000 tracked files, all checked out, the
  size the Performance Report's thresholds are set for.
- **Scroll Speed** (*Settings → Appearance → Scrolling*, `ctrlgit.ui.scrollSpeed`, 50–300%,
  default 100%): how far a mouse-wheel notch and a trackpad swipe scroll, in every view (the
  graph, the lists, diffs, the editor, the terminal, the dialogs). The palette's *Preferences:
  Color Theme and Appearance (Zoom, Scroll Speed)* opens the page.

### Changed
- **The File menu opens a repository with one entry**, *Open Repository…* (`Ctrl+O`, `⌘O` on
  macOS): *New Repository Tab…* did the same with another key and is gone, as is *Tabs: New
  Repository Tab…* in the palette. `Ctrl+T` and the tab bar's `+` still open a repository in a
  new tab. **Check for Updates** moved from *File* to *Help* (*Help: Check for Updates* in the
  palette).
- **A repository extension CtrlGit does not know is said in the confirmations.** In a
  repository at format version 1 with an `extensions.*` CtrlGit does not know, the questions
  that list what an action throws away (a discard, *Discard All*, the Hard Reset, the
  autostash's and the stash's) add that the list may be incomplete: a git that knows the
  extension may throw away files the list does not name. Nothing is refused; the extensions git
  2.56 knows (`worktreeConfig`, `refStorage`, `objectFormat`, `partialClone`,
  `relativeWorktrees`, `submodulePathConfig`…) go as before. Read in process, no git command.
- **CtrlGit is tested with Git 2.45 and later**, up from 2.35: every test of the core passes
  with 2.45.4 and 2.56.1, not with older gits. The banner above the graph now shows for a git
  older than 2.45, and says what may then be wrong: some readings (the conflicts a rebase would
  stop on), with a git older than 2.43 also what CtrlGit says about a refused or forced push, and
  with one older than 2.37 what a confirmation lists as thrown away. Still a warning, never a
  block: older gits run as before. The tests run with both gits through
  `scripts/test-guard-with-git.sh` (`docs/DEVELOPMENT.md`).

### Fixed
- **Scrolling went too short with a trackpad, and the shorter the larger the interface zoom.**
  A trackpad (macOS, Wayland), a Magic Mouse and the in-between steps of a high-resolution wheel
  on Wayland report pixels, which scrolled less than one point each and were divided by the
  interface zoom: they now scroll as far at every zoom, three points per pixel (one on macOS,
  as its own apps do). A wheel notch still scrolls 100 points, as a browser does, and on Windows
  it now follows *Mouse → Roll the mouse wheel to scroll* (lines per notch, or one screen) as
  Windows' own apps and the browsers do.
- **A rebase onto a branch that already has 800 or more of its commits failed on Windows**
  (*The filename or extension is too long*): the commits to replay and those already there were
  listed on git's command line, past Windows' 32 767 characters. They now go on git's standard
  input, as do the commits of an interactive cherry-pick or revert of many commits, the files of a
  stash of many selected files, the branches and tags of a search or of a graph with many hidden
  branches, and the submodules staged in a repository with hundreds of them. A stash of more
  chosen files than git's own commands can carry (about 260 files whose paths have 100
  characters on Windows, about 12,000 on Linux, about 6,000 on macOS) is refused before anything
  is done: git saved it and then could not put the files back, leaving the changes in both.
  *AI Generate* with Antigravity, which takes the prompt on its command line, cuts the list of
  changed files of a commit of hundreds of files to what fits there.
- **The autostash question reads the git configuration as git does.** `merge.autoStash` in a file
  your configuration includes (`include.path`, `includeIf`, `onbranch:`) was not seen, and
  `branch.<name>.mergeOptions` was read word by word: now with git's quotes, an option shortened
  to a prefix only it has (`--autost`), and `--allow-unrelated-histories`; words git can't split
  make it refuse the merge, so nothing is asked.
- **Checking out a remote branch asked nothing when the sidebar's branches were not up to date**
  (a branch made to track it in a terminal a moment before): whether its local branch is
  fast-forwarded is decided from the repository, when the checkout starts. *Finish Checking Out*
  after a checkout that stopped asks too before it fast-forwards.
- **The autostash question says what it is about**: `--autostash` and the setting's key in the
  monospace font (in the app's font it read as a dash and a word), *After the checkout, before
  'feature' is fast-forwarded to 'origin/feature'* for a remote branch, and for a pull without
  *Pull with autostash* the setting of your git configuration that turned it on.
- **A click on a GitLab merge request in the sidebar showed "No Merge Requests match the active
  filter"**: the dialog was given `#3095` and numbers them `!3095`. Every number now takes its
  sign from the service, `!` on GitLab and Azure DevOps and `#` elsewhere, the filters of the
  sidebar and of the dialog find `!3095`, `#3095` and `3095`, and the dialog's hint writes the
  service's sign.
- **The *Checkout*, *Copy* and *Web* buttons of the *Pull Requests* dialog covered a long title**:
  the title is cut with "…" in the room they leave, whole on hover. So are the paths of the
  *Locally Ignored Files* dialog beside *Track File*, and of *Recent Repositories* in *Settings →
  General* beside their remove button.

## [0.30.1] - 2026-12-07

### Fixed
- **A merge, rebase or fast-forward that git's configuration autostashes asks first.** With
  `merge.autoStash` or `rebase.autoStash` set in the git configuration (or `--autostash` in a
  branch's `mergeOptions`, as git reads them), *Merge* (*Merge into
  Current*, the sidebar's, the graph's menu, dragging a branch), *Rebase onto* (the same ways
  in), the fast-forwards (the branch menus, the graph's menu, dragging), the checkout of a
  remote branch whose local branch is behind it (which CtrlGit fast-forwards) and the checkout
  of a pull request now ask before git's autostash deletes what it does not save, as a pull
  does: *Autostash Would Delete Files* names the files and the setting, and *Stash Anyway* puts
  them in the bin first. Without those settings nothing changes: no question and no extra git
  command (the settings are read in process). A merge with nothing to merge asks nothing, as git
  then stashes nothing; a rebase asks even when the branch is up to date, as git stashes then
  too. A pull request is asked about before its fetch, so it may ask when no fast-forward
  follows. This was a known issue of 0.30.0.
- ***Restart Conflict Resolution* leaves a merge already committed alone.** After *Apply file
  from stash* or *Apply Patch* left a conflict, restarting also put back in conflict, and in the
  bin, a file of an earlier merge whose resolution was committed: git keeps the record of a
  resolution after the commit, and `git apply --3way` keeps it too. CtrlGit now clears those old
  records before its own 3-way apply, when no merge, rebase, cherry-pick or revert is in
  progress and no file is in conflict, as `git stash apply` does itself: restarting then
  restarts that apply's conflicts alone.
- **A pull reads `pull.autoStash`, and a pull that merges the branch's `mergeOptions`.** With
  *Pull with autostash* off, a pull asks before git's autostash deletes what it does not save
  also when `pull.autoStash` is on (Git 2.51 and later, where it decides alone, over
  `merge.autoStash` and `rebase.autoStash`), and, for a pull that merges, when the branch's
  `mergeOptions` say `--autostash`. It used to pull with no question, and the files were gone;
  with `pull.autoStash` off over `merge.autoStash` it asked although git did not autostash. No
  extra git command with the built-in reader (the default): the settings are read in process and
  the git's version is the one CtrlGit already read.
- **The message after *Stash Anyway* no longer reads "push.;".** A rebase's message ended with a
  period before the note on what the bin took (*…may need a force push.; 'x/' is in the
  Trash*); the note now follows its last word, as after an error.

## [0.30.0] - 2026-12-07

### Added
- **The sides of the conflict open in the merge tool are in the command palette**: *Git: Use
  Current Version of the Open Conflict*, *Git: Use Incoming Version of the Open Conflict* and
  *Git: Keep Base Version of the Open Conflict*, offered when the merge tool shows those buttons
  (a binary file, a link or a submodule; a file one side deleted), dimmed with the reason
  otherwise.

### Changed
- **Keeping one side of a conflict puts the file as it was in the bin first.** *Use current
  version*, *Use incoming version*, *Keep base version* and the side that deletes the file wrote
  over (or deleted) the file as it was, a resolution half done by hand included, as git does.
  With *Move discarded files to the bin* on, a file that is not already the version kept now
  goes to the bin first, and the status bar says so (*Used incoming version for 'logo.png';
  'logo.png' as it was is in the Trash*), with more room on the bar to say it whole (its tooltip
  has it all on a narrow window). The file is compared by its content, as git stores it, never by
  its conflict markers. A folder where the file goes, which git deletes with all it
  holds, goes to the bin too; a Git repository there is refused, and with the bin off so is
  anything else there. With the bin off the side is written over the file as before.
- ***Restart Conflict Resolution* puts what was written to resolve the conflicts in the bin
  first**, and its question says so; with the bin off it still says the work is lost. A file
  that holds exactly one side's version or the base stays out of the bin: the sides are there to
  pick again. It is also in the command palette: *Git: Restart Conflict Resolution…*.
- **Keeping a side of a conflict or restarting conflicts no longer stops the window.** *Use
  current/incoming version*, *Keep base version*, the side that deletes the file and *Restart
  Conflict Resolution* run their git commands in the repository's queue, as staging does: the
  window goes on while git compares, bins and writes (2 to 5 processes, each slow under an
  antivirus), the buttons wait meanwhile, and a second click says to wait instead of running
  again. The next conflict opens once it is done, as before, and only in the repository it was
  clicked in; the tab you went to meanwhile stays shown, and a restart of one file leaves another
  file you opened in the merge tool meanwhile as it is, with the picks not saved yet.
- **Queued git commands answer as soon as git ends.** Every command that can be cancelled (the
  queued actions such as staging and committing, pull, push, fetch) was checked every 20 ms, so
  each one took at least that long even when git needed 2 ms; it is now checked after 1 ms, then
  less and less often up to every 20 ms. Cancel still stops it within 20 ms.
- **A pull, the interactive editor's rebase, a drop, a squash or a fixup with git's autostash
  asks before it deletes what the autostash does not save.** git's `--autostash` saves only the
  changes to tracked files, then resets the working tree: a folder made where the last commit
  has a file, with the ignored or untracked files in it, and an untracked or ignored file where
  it has a folder, were deleted with no word. A pull with *Pull with autostash* on (or off, with
  `rebase.autoStash` or `merge.autoStash` in the git configuration), the interactive editor's
  rebase, a drop that replays commits, a squash and a fixup now name those files first
  (*Autostash Would Delete Files*): **Stash Anyway** puts them in the bin, then runs, and its
  message names what the bin took; **Cancel** changes nothing. A folder that holds a Git
  repository is refused, saying why. What could be in the way is read from the list of changes
  on screen while it is fresh (the window focused, the list read a moment ago): nothing deleted,
  no question and no extra git command. When the list may be older than the disk (the window
  without the focus, the click that brings it back from a terminal, a refresh on its way, a list
  read more than a few seconds ago), one `git diff` reads the working tree first. The merges,
  rebases and fast-forwards that git's configuration autostashes are not asked about yet (see
  *Known issues*).
- **A stash of the whole working tree asks before its reset deletes what it does not save.** The
  toolbar's *Stash*, *Quick stash all changes*, the graph's *Stash Changes* and *Stash Changes…*
  (whole tree) name the ignored files (without *Include untracked*, the untracked ones too) where
  the last commit has a file or a folder and the changes of a file marked *Assume Unchanged*,
  which git's stash threw away, and put them in the bin on **Stash Anyway** (*Stash Would Delete
  Files*); a Git repository the stash would delete is refused. The look takes two git commands on
  a thread, about 15% of the stash's own time on a 5,000-file repository under Windows and 9% on
  a 50,000-file one. A second click on *Stash* or *Pull* while the first one is read asks once.
- **A discard's question names an ignored file where git puts back a folder as an ignored
  file.** A committed folder replaced by a file the repository ignores shows in the list only
  as its files deleted; with the bin on, discarding them puts that file in the bin first so the
  folder can come back. The question said only that the file stood in git's way; it now says it
  is an ignored file no list of changes shows (*'build' is an ignored file where git puts back a
  folder, and no list of changes shows it: it goes to the Trash first.*).

### Fixed
- ***Restart Conflict Resolution* of a file one side deleted brings the file back.** After a
  modify/delete conflict was resolved by deleting the file, restarting it put the conflict back
  in git but left the file deleted; it is now written as git's merge left it, with the side that
  has it, and no failed git command shows in the Git Console on the way.
- **The status bar keeps saying how a conflict was resolved.** *Used incoming version for '…'*,
  *Resolved '…'* and *Restarted conflict resolution…* were replaced by *Repository refreshed*
  a moment later.
- **A submodule side of a conflict that git could not check out says the conflict is
  resolved.** When changes inside the submodule stopped its checkout, the status bar showed only
  git's error, though the commit was recorded and the conflict resolved; it now says both.
- **The side that deletes a submodule in conflict no longer deletes the work inside it.** It ran
  `git rm -f`, which took the submodule's folder with its changes, untracked and ignored files
  for good. Its folder is now read first: the side is refused while the submodule holds changes
  (a file marked *Assume Unchanged* or *Skip Worktree* with local changes included), untracked or
  ignored files, or a Git repository of its own, and the status bar says what to do; a clean
  submodule goes, its history kept.
- ***Restart Conflict Resolution* is offered in the command palette only where the banner's
  button is** (something staged or edited), and says *Nothing to restart* instead of restarting
  "1 file" when there was nothing.
- ***Mark all resolved* keeps its outcome in the status bar** instead of *Repository refreshed*.
- **A squash after a conflict no longer keeps git's comments in the commit message.** In an
  interactive rebase stopped on a conflict, with a commit set to *Squash* further down the plan,
  *Continue Rebase* wrote the combined commit with git's comment lines as its message
  (`# This is a combination of 2 commits.`, …). The message is now the one `git rebase
  --continue` gives; a message changed in the panel is the stopped commit's, and the squash
  combines it as git does. A squash that is itself the commit stopped on a conflict loses git's
  comment lines too. Lines starting with `#` typed in the panel (`#123`) are still kept in the
  stopped commit, as in every message typed in CtrlGit.
- **The question of *Discard all changes* says that the staged change of a file marked *Assume
  Unchanged* goes.** It said the file "stays as it is"; the file on disk does, but its staged
  change is discarded with everything else. The question now says both. A file staged as new
  and marked *Assume Unchanged*, which *Discard all changes* deletes, is no longer said to stay;
  and the discard of its folder no longer ends with *Unable to mark file* once it has run (the
  file is left untracked, as its question says).
- **A discard in which everything stays says *Nothing was discarded*.** Discarding a file
  replaced by a folder (kept with the bin off, or because it holds a Git repository) together
  with an embedded repository at another commit, a folder holding only such a file, or a folder
  holding a submodule whose only other change is a file in git's way kept with the bin off, said
  *Discarded the other changes, but …* though nothing had changed; it now says *Nothing was
  discarded: …*, with the same reasons. A staged change that the discard takes back counts as
  discarded, also when the file on disk holds the committed version again.
- **A Git repository put where a committed file was is no longer deleted with its history.** A
  committed file (or link) replaced by a repository at its very path (the file deleted, then a
  clone made with its name; git lists it as ` T a`) was deleted, history and all, by *Discard*
  of its row with the bin on, *Discard All Unstaged*, *Discard all changes*, a *Hard Reset*, a
  stash of the whole working tree and the checkout's autostash, which put the file back over it;
  once staged (`git add` of the clone), by the discard of its staged row with the bin off, whose
  confirmation said it stayed as a submodule. Every discard now keeps it and names it once, in
  the confirmation and after (*'a/' stayed: it is a folder where git has a file, and it holds a
  Git repository…*), as any folder holding a repository where git has a file; the *Hard Reset*,
  the stash and the autostashes are refused over it, saying why.
- **The command palette finds the repository's files once its `>` is taken away.** Opened with
  Ctrl+Shift+P, then with the `>` deleted, it searched the file list of the last Ctrl+P, which
  missed the files added since, or none in a repository where Ctrl+P was never used (*No matching
  results*). It now lists the files then, as Ctrl+P does, also when the list arrives while the
  `>` is typed back.

### Known issues
- **A merge, rebase or fast-forward that git's configuration autostashes does not ask first.**
  With `merge.autoStash` or `rebase.autoStash` set in the git configuration, *Merge*, *Rebase
  onto*, the fast-forwards (the branch menus, the graph's menu, dragging a branch), the update of
  a pull request's branch and the checkout of a remote branch followed by its fast-forward run
  git's autostash without the question a pull asks: what the autostash does not save (an ignored
  file in a folder made where the last commit has a file, say) is deleted for good, as `git
  merge` or `git rebase` does on the command line. Until it is fixed, commit or stash such files
  yourself before these actions, or leave those two settings off.

## [0.29.1] - 2026-12-06

### Changed
- The documentation and the *Show leading/trailing whitespace differences* tooltip describe
  CtrlGit's behaviour on its own, without comparing it with other git clients.

### Fixed
- **The Windows setup and portable zip ship every license notice**: their
  `THIRD_PARTY_LICENSES.txt` had only the crates' notices; it now also has those of the
  components the Markdown preview's diagrams carry, the file and folder icons, and the code
  ported from Visual Studio Code (MIT), as the Linux and macOS packages do. That last notice
  is new in every package.

## [0.29.0] - 2026-12-06

### Added
- **Interactive Rebase 'a' onto 'b'…**: `git rebase -i b` with `a` checked out, planned in the
  interactive rebase editor. It is in the menu of a branch dropped on another one (next to
  *Rebase 'a' onto 'b'*), in a branch's menu (*Interactive Rebase 'current' onto 'x'…*, local
  and remote branches) and in the command palette (*Git: Interactive Rebase Current Branch
  onto…*). The editor lists the commits `b` lacks, oldest at the bottom, as git's todo lists
  them (those whose change `b` already has left out, empty commits kept, a merge of `b` into
  `a` left out); a branch not checked out is checked out when the rebase starts, as git does. It
  is offered also when `b` is behind `a`, to rewrite `a`'s own commits. What cannot run is said
  before the editor opens: nothing to rebase, a merge bringing commits `b` lacks, a branch
  checked out in another worktree (said in the menu in place of the entry), an operation in
  progress. A plan is refused, with nothing checked out or changed, when `b` or `a` moved or an
  operation started while the editor was open.

### Changed
- **A Hard Reset moves what it throws away to the bin first, and refuses what it would destroy
  for good.** *Hard (discard all changes)* of *Reset current branch to this...* in the graph and
  of the reflog goes through the same guard as the discards: with *Move discarded files to the
  Recycle Bin* on (the default) the work no commit holds goes to the bin before `git reset
  --hard` runs — staged and unstaged changes, files staged as new or added with `git add -N`,
  files in conflict, the local changes of a file marked Assume Unchanged that git writes over —
  and so do the untracked and ignored files and folders that stand where the commit has its
  files (and, in a sparse checkout, one outside its folders that git would leave); the status bar ends with *(in the Trash)*. What a commit holds is not binned. The reset
  is refused, with nothing touched and the reason in the status bar, when a Git repository
  (sound, with a broken `.git`, bare, or a submodule's) is in a folder it would delete or write
  the commit's files into, which git did with the repository's history, and when a file marked Skip Worktree or
  Assume Unchanged with local changes is one the commit changes (git refused that one too, with
  *not uptodate*). It runs with `submodule.recurse` off: that setting no longer makes it throw
  away the work inside submodules. **Its confirmation now says what goes**: it opens at once,
  reads the working tree in the background and then names the files the reset throws away (the
  first eight, and how many more) and whether they go to the bin or are lost for good (the bin
  off, or a staged version that no commit and no file on disk holds: its file deleted, edited
  back to what `HEAD` has, or edited again since), or why the reset is refused;
  *Hard reset* turns on only once that is read, and stays off on a refusal. It says that *Undo*
  puts the commits back but not the changes thrown away. A file changed after the question that
  it did not name stops the reset with nothing touched (*changed since the question*). With the
  confirmation turned off (*Settings → Confirmations → Hard reset*), a reset that would throw
  away uncommitted work is refused, the status bar naming the files and how to go on; one that
  loses nothing runs without a question, as before.
- **On Windows, CtrlGit draws with DirectX 12 instead of Vulkan**, on every GPU (OpenGL if the GPU
  has no DirectX 12 driver). The `WGPU_BACKEND` environment variable still picks another one
  (`vulkan`, `gl`).

### Fixed
- **Two questions of Settings no longer outlive their repository.** Settings stays open when
  another repository is shown, and so did *Turn it on anyway?* after *Turn On for This
  Repository…* of the file system monitor (*Turn On* then wrote `core.fsmonitor` into the
  repository shown next) and *Take …'s lock away?* after *Force Unlock…* on the Git LFS page (it
  was then asked, unasked, about a lock of the same path in the repository shown next). Both
  close with their repository, and the status bar names them with the other questions left
  unanswered.
  *Turn On Globally…* is about no repository and stays.
- **Rebase onto, merge and fast-forward to a branch `b` take the branch when a tag is also named
  `b`.** git takes the tag first (`git rebase b`, `git merge b` and `git merge --ff-only b` only
  warn "refname 'b' is ambiguous"), so the branch went onto the tag's commit, merged it, or was
  said to be up to date. The rebase, the merge and the fast-forward from the branch menus, the
  graph, a branch dropped on another one and the command palette, and *Preview Merge and Rebase
  Conflicts*, now name the branch in full when a tag has its name (`refs/heads/b`, or
  `refs/remotes/…` for a remote branch), as the interactive rebase already did; the merge commit
  then reads *Merge branch 'refs/heads/b'*, as `git merge refs/heads/b` writes it. The commits a
  rebase of a branch not checked out sets aside are read from the branch too, not from a tag of
  its name, and checking out a remote branch fast-forwards its local branch as it should.
- **Push, reword and the interactive rebase onto a branch work on a branch checked out that a tag
  shares its name with.** git then calls the branch `heads/b` (`git symbolic-ref --short HEAD`),
  and CtrlGit took that for its name: *Interactive Rebase 'b' onto 'a'* checked `b` out and then
  refused, saying it was no longer checked out (and left it checked out); a push to a branch of
  another name sent `refs/heads/heads/b` and failed; *Force Push* and *Integrate and Replace*
  said the branch was no longer checked out; rewording an older commit failed; and the branch's
  own settings (`branch.b.pushRemote`, its upstream) were not found. The branch checked out is
  read by its own name everywhere now, and named in full where git takes the name: the first push
  of the branch (`git push --set-upstream origin b` refused it as matching more than one name),
  and the Git LFS upload before a push without hooks, *Force Push* and a branch dropped on a remote branch included, which
  uploaded the tag's objects instead of the branch's.
- **Rebase, Merge into and Fast-forward of a branch checked out in another worktree are no longer
  offered** in the menu of a branch dropped on another one, where git refuses to check it out (or,
  for the fast-forward, to move it with a fetch): the menu says *'a' is checked out in the
  worktree at '…': merge into it or rebase it there.*, naming what it left out, as it
  already did for the interactive rebase.
- **A remote branch is the one acted on when a local branch has its name.** With a local branch
  `origin/feat` beside the remote branch `origin/feat`, git takes the local one for
  `origin/feat` (only a warning, "refname 'origin/feat' is ambiguous"), so checking out the
  remote branch switched to the local branch (or failed: `git checkout -b feat --track
  origin/feat` refuses the name), and merging it, rebasing onto it, fast-forwarding to it,
  comparing with it or previewing its conflicts used the local branch. The remote branch's menu
  (sidebar and graph, and the commit's own menu in the graph), its double click, the drop menu, the command palette, the Compare tab's
  picker and *Add Worktree* now name it `refs/remotes/origin/feat` in that case, and its short
  name otherwise; *Reset Local to Here* resets to the remote branch, and *Set Upstream…* sets
  it (git refused the short name: "ambiguous object name"). A local branch dropped on a
  remote branch of the same name, or the other way round, opens the drop menu. Compare also
  names a local branch `refs/heads/b` when a tag has its name.
- ***Create Branch Here…* and *Create Tag Here…* on a branch name it whole** in their dialog
  (*Create new branch starting at origin/main*): it was cut to seven characters, as for a commit's
  hash (*origin/*).
- **A branch being rebased or bisected in another worktree counts as checked out there.** `git
  worktree list` says that worktree is detached, so CtrlGit did not see that the branch was in
  use, and the drop menu offered *Merge into*, *Fast-forward* and the rebases that git then
  refuses. The refresh reads which branch a rebase or a bisect holds in each worktree (`head-name`
  of `rebase-merge/` or `rebase-apply/`, `BISECT_START`), and the drop menu leaves those actions
  out and says *'a' is being rebased in the worktree at '…': finish the rebase there to merge into
  it or rebase it.* The interactive rebase of that branch, *Add Worktree* on it and *Clean Up
  Branches…* say it too, and a drop of commits or its Undo no longer moves it as a stacked branch
  under the operation (git does not refuse that move).
- **The graph keeps its room in a narrow window.** With the sidebar and the inspector at their
  default widths, a window about 650 points wide (a full HD laptop at Windows' 150 % scale with
  CtrlGit's zoom at 180 %) left the graph no room at all, and the toolbar stood as a column. In a
  window narrower than 800 points the side panels (the sidebar, and the inspector or Compare's
  file list) are drawn narrower now, in proportion, so the middle keeps 220 points, what it has at
  800; they stop at 140 points for the sidebar and 200 for the inspector (220 for Compare's file
  list), and the middle then gets what is left. The widths you chose are kept and come back in a
  wider window; dragging a panel's edge moves it with the pointer.
- **The note in the menu of a branch dropped on another one is no longer letter-spaced.** Its first
  row, broken before a worktree's path, was spread across the menu letter by letter.
- **The interactive rebase editor is readable in a small window.** With the sidebar and the
  inspector open in a window 860 points wide, a commit's hash, subject and *+ exec* were drawn
  over each other and the buttons ran past the editor's edge. A row too narrow for its subject
  now takes two lines (the action and *+ exec*, then the commit), the buttons wrap, the
  shortcuts are listed on hover, and *Checks out '…' first.* shortens a long branch name on one
  line instead of wrapping it. Down to about 130 points for the editor (a window 470 points
  wide, with the sidebar and the inspector at their narrowest): a row takes three lines, the
  title and the force push warning take one each, *Reset* and *Autosquash* (and the shortcuts) go
  in a menu beside *Cancel*, and when the window is too low for the header, the footer and a
  commit, the header scrolls with the commits so the buttons stay in the window.
- **A rebase gets through untracked files its commits track only on the way, and leaves them on
  disk.** When the branch's first commits tracked a folder that a later commit ignored (build
  output still on disk), the rebase stopped at the first of them ("untracked working tree files
  would be overwritten") and only deleting the folder let it go on; when the base ignored the
  folder too, git overwrote its files and deleted them without a word. CtrlGit now sets those
  files aside in the Git directory while the rebase runs and puts them back when it ends,
  finished or aborted (in CtrlGit or a terminal). Only files whose
  path the rebased branch no longer tracks are set aside: anything else is left to git, as git
  does it. Removing a linked worktree puts them back first, and removing or pruning one is
  refused while some still wait in its Git directory. On Windows, when one of those files is
  open in another program and cannot be set aside, the rebase does not start and says which
  file to close: git would stop on it and, for an ignored file, delete it once continued.
- **CtrlGit opens on PCs whose Intel Vulkan driver crashed it.** On Windows, with Intel graphics
  such as the UHD 630 (driver 31.0.101.2141), the app closed before its window appeared, without
  a message: Intel's Vulkan driver crashed. CtrlGit no longer loads the Vulkan driver unless
  `WGPU_BACKEND` asks for it; other older Intel graphics may have been affected too.
- **Worktrees stay listed when one is locked or unlocked during a refresh.** When an unlock
  removed a worktree's lock while the refresh was reading the list, git stopped with "failed to
  read '.git/worktrees/…/locked'". The sidebar then showed "(No worktrees)", and the worktrees
  could not be removed or locked from it until the next full refresh. CtrlGit now reads the list
  again after such a failure. Undo and Redo of a drop, which leave a branch checked out in
  another worktree where it is, no longer read that list at all: the same race can neither stop
  them nor make them move that branch under the other worktree.
- **The sidebar says when the worktree list can't be read, instead of "(No worktrees)".** When
  `git worktree list` fails every time (an unreadable `locked` file in `.git/worktrees/…`, for
  instance), the WORKTREES section now shows *Can't read the worktree list*,
  with git's error in its tooltip, and no count; the next refresh (`F5`) reads it again.
- **A reword stopped by a `prepare-commit-msg` hook keeps the new message in the panel.** When
  the repository was read again while the rebase was running, at the moment git had picked the
  commit but not yet given it its new message, the operation panel could show the commit's old
  message (or none) once the hook stopped the rebase, and keep it: *Continue* then committed the
  old message instead of the one typed. The panel now takes the message git prepared whenever it
  changes, and still keeps what you type while it stays the same.
- ***Discard all changes* works in a repository whose last commit has no files.** After a first
  commit made with `git commit --allow-empty`, it stopped halfway with git's "pathspec '.' did
  not match any file(s) known to git": the staged files had left the staging area but stayed in
  the folder, and the untracked files were all still there. The same happened in a sparse
  checkout whose folders hold none of the last commit's files. Everything is discarded now, as
  `git reset --hard` and `git clean -fd` would do.
- ***Deinitialize Submodule…* and *Delete This Submodule…* name a broken repository inside the
  submodule.** A folder in the submodule whose `.git` git cannot open (a half-copied clone) is
  shown by no list, and `git submodule deinit` deleted it with the submodule's folder, its history
  included, while the dialog said nothing was lost and the bin did not take it. Both dialogs now
  name it, with a bare repository in the submodule, as they name a repository of its own in it,
  and with *Move discarded files to the Recycle Bin* on it goes to the bin first.
- **A value with a line break can no longer pass for another line of *Trust This Repository?*.**
  The question drew a value of the repository's settings as it is, so a command with a line break
  in it showed its second half as one more line of the list. A line break or another control
  character in a value, or in the repository's folder name or path, is now shown as its escape
  (`\n`, `\u{7}`), and so is a character drawn as nothing (a bidi override such as `\u{202e}`, a
  zero-width space `\u{200b}`, any format character, a variation selector), with which a command
  could read as another. The list also shows every command first and then the first 50 aliases and
  how many more, instead of drawing thousands of lines for a repository with thousands of aliases.
  Only a setting of the `alias` section is counted as an alias: a hook or a diff driver whose name
  only looks like one (`hook.x: alias.y`) is always listed with the commands.
- **The pull requests of a private repository say to sign in to `gh` or `glab` when no token is
  set.** GitHub and GitLab answer *Not Found* (HTTP 404), not *Unauthorized*, to a request
  without a token for a private repository, and the PULL REQUESTS section then said only
  *Endpoint not found (HTTP 404)… verify the server domain*. With no token in CtrlGit and the CLI
  not signed in, a 404 now says to run `gh auth login` (or `glab auth login`), as a 401 did.
- **`Ctrl+Z`, `Ctrl+Y`, `Ctrl+H`, `Ctrl+,` and `Ctrl+F` wait for an open dialog.** With a
  question or a window open, they still acted behind it: `Ctrl+Z` undid the last commit under the
  question, and `Ctrl+H`, `Ctrl+,` and `Ctrl+F` changed the view it was about. They now wait until the dialog is closed,
  as `Ctrl+P` already did.
- **Branches, tags and stashes picked in the sidebar are dropped when another repository is
  shown.** Rows picked with `Ctrl+Click` or `Shift+Click` stayed picked in the next repository
  when it had rows of the same names (`main`, `stash@{0}`), and `Delete` there offered to delete
  them.
- **The README no longer offers macOS packages.** The releases since v0.25.0 have no `.dmg`; the
  installation table listed them all the same. It now says there are no official builds for macOS
  for now, and how to build CtrlGit from the source there.
- **Deleting a remote branch that is already gone there no longer deletes the remote's tag of its
  name.** *Delete branch 'origin/b' on its remote* pushed the deletion of `b`, and when a colleague
  had already deleted the branch (while `origin/b` was still listed here) git took the remote's tag
  `b` for it and deleted the tag, a release tag named like a branch included, while the status bar
  said the branch was deleted. The deletion now names the branch in full (`refs/heads/b`): the tag
  stays, and `origin/b` is only forgotten here.

### Known issues
- **A squash after a conflict keeps git's comments in the commit message.** In an interactive
  rebase stopped on a conflict, with a commit set to *Squash* further down the plan, *Continue
  Rebase* writes the combined commit with git's comment lines in its message
  (`# This is a combination of 2 commits.`, `# Conflicts:`, …). Until it is fixed, use *Edit commit
  message...* on that commit before pushing. Earlier versions did the same; *Interactive Rebase 'a'
  onto 'b'…* makes it more likely to happen.

## [0.28.0] - 2026-12-03

### Added
- **A fifth startup animation, *Golden Bloom*.** A circle with a twelve-pointed star engraved in
  it; fifty-five commits bloom from its center at the golden angle, along eight spirals in the
  branch colors; pulses of light run out along the spirals, and the commits spiral out to take
  their orbit on the circle, which tilts into the logo's ring. It takes its turn after *Flamel
  Convergence*.
- **The window opens as you left it.** CtrlGit remembers the window's size, its position (on
  the monitor it was on) and whether it was maximized, and opens it that way the next time, at
  any interface zoom; restoring down a window that was maximized gives back the size and place
  it had before. On Windows and macOS a window left on a monitor that is no longer connected
  comes back onto the screens there are (on Wayland the compositor places windows). The first
  time, it opens maximized (on Windows, restoring it down gives a window centered on the
  screen). It is kept in `window.ron`, beside `config.json`.

### Changed
- **Every startup animation ends with motes of light around the logo**, as *Flamel Convergence*
  did alone.

### Fixed
- **The planet's ring is whole at its two ends, in the app icons and at the end of the startup
  animation.** The icons' ring had a notch and a seam where it turns at each end (the band that
  sets its front apart from the planet ran on past the planet and bit its back). In the animation
  the ring's glow lit its back half but not its front half, so the two halves were different
  shades and met there with a thin dark line; the gap around the planet is now the background, as
  in the logo.

## [0.27.0] - 2026-12-02

### Added
- ***Git: Open Submodule…* and *Git: Deinitialize Submodule…* in the command palette**, as the
  submodule's menu has them: the second step lists the submodules (*Deinitialize* only those
  checked out, and says so when none is); one not checked out is initialized first, as *Initialize
  and Open This Submodule* does.

### Changed
- **A discard's confirmation says what the list does not show, and the discard does only what
  it said.** *Discard Changes…*, *Discard* of a selection or a folder, *Discard all* of the
  unstaged list and *Discard all changes* open their question at once with the files listed, and
  read the working tree in the background: the question then names the broken or bare
  repositories the discard keeps (which `git clean` would delete), the repositories of their own
  it leaves, the files marked *Assume Unchanged* or *Skip Worktree* that stay, the ignored files
  that keep their folder, and what in git's way goes to the bin. Until that read is there a line
  says *Checking what else the discard reaches…* and the discard button stays off. It also names
  what the discard would delete that the list does not show (a file saved after the list was
  read, untracked files the list's settings hide). Confirmed,
  the discard reads again before it touches anything and stops, with nothing changed, when it
  would now delete something the question did not name (*the working tree changed since the
  question*). *Discard Submodule Changes…* no longer lists the files of a broken or bare
  repository among the submodule's untracked files, which it keeps: it names the repository.
- **The first screen has a button for each way in, and a clone or a new repository is proposed a
  folder of yours.** **Open a Repository…**, **Clone a Repository…** and **Create a New
  Repository…** (which had been one button, *Clone or Create One…*), above the recent
  repositories. *File > Create New Repository…* opens the repository window on its *Init* tab, as
  the palette's *File: Create New Repository…* does. With no default folder in *Settings* and no
  repository open, a clone or a new repository goes in the folder CtrlGit was started in when
  that is in the home folder and is not CtrlGit's own, else in the home folder: started from a
  launcher it proposed `/`, and on Windows the folder CtrlGit is installed in.
- **A new installation shows the time of each commit in the graph**, after its day, in 24 hours
  (*Settings → Graph View → Time*, `ctrlgit.graph.timeFormat`): the column showed the day alone.
  Settings saved before keep what they had. Where the window leaves the column too narrow for
  both (the window a new installation opens with, for one), a commit of this year shows its day
  and time without the year (its day alone where even that does not fit), an older one its day
  with the year, instead of the time cut off
  behind "…".

### Fixed
- ***Deinitialize Submodule…* and *Delete This Submodule…* name the files they take.** They
  counted them (*1 changed and 1 untracked file(s)*); the changed and untracked files are now
  listed by name under it, the first six and how many more, as *Discard Submodule Changes…*
  lists them.
- **The Git Console no longer counts *Deinitialize*'s check as a failed command.** Opening the
  dialog asks Git, with a dry run of `git rm`, whether the submodule needs *Force*; Git's "no"
  showed as an error and raised the console's warning count.
- **A discard to the Recycle Bin of Windows never loses what the question said you can restore.**
  Past the bin's *Custom size*, Windows made room by deleting for good the files just moved: 300
  changed files discarded with a small bin were gone, and the discard said it was done. With the
  bin set to *Remove files immediately when deleted* (or turned off by a group policy), or on a removable drive, which has none, the
  files went for good the same way. In those cases a discard stops before it touches anything,
  as it already did on a network drive, and the confirmation of *Discard*, *Discard all* and
  *Discard all changes* says so before you click, with why and its button off (the other actions
  that use the bin, a restore, *Undo Stash Apply* and the submodule dialogs, stop at the click,
  with why). From 500 files on, the confirmation
  says how long the bin will take (10–25 ms a file on Windows), and once the bin has taken the
  files *Cancel* no longer stops the discard (before, it left them deleted from the working tree, with
  the committed versions not put back).
- ***Trust This Repository?* says in full where a `core.worktree` takes Git.** Each line of its
  list was cut at 200 characters, mid-word and with no "…": with the long paths of Windows the
  sentence lost its end, *not in the folder opened*, and a long value could hide it on purpose.
  The line now says first which folder Git works in and ends with the value the repository set
  (*set to …*); a line longer than 1 000 characters is shortened at its end, with "…".
- **Restoring a file marked *Skip Worktree* or *Assume Unchanged* asks first.** Git shows no change
  of such a file, so *Restore This Version*, *Restore Version Before This Commit*, *Take File from
  Branch…* and the palette's *File:* commands replaced its local version without a question (into
  the bin with *Move discarded files to the bin* on, for good with it off). The question now comes,
  and names the file and its mark.
- **What a restore or a discard writes over goes to the bin in three more cases.** A link marked
  *Assume Unchanged* that you pointed elsewhere, and, in a sparse checkout with
  `sparse.expectFilesOutsideOfPatterns=true`, a file outside the patterns marked *Skip Worktree*:
  both were named as lost but replaced for good, with the bin on. And a file marked *Skip
  Worktree* with a staged change, in a folder you discard: the question said it was kept, but git
  writes the committed version over it; it is now named, and goes to the bin first.
- **A question of Git closes when the command that asked it ends.** After *Cancel* of a checkout
  stopped on a file in use, the *File in Use* dialog stayed open over *Checkout cancelled*, waiting
  for a Git that was gone; so did any question (a password, a passphrase, an SSH host) whose
  command ended. It now closes (*Closed File in Use: the Git command that asked has ended*), and a
  question waiting behind another one whose command ended is never shown.
- **Putting a submodule back at its recorded commit never deletes or writes over a repository of
  yours.** Where that commit has a file and the submodule has an ignored folder holding a Git
  repository, `git submodule update --checkout` deleted the folder with the repository's history
  (git takes an ignored folder for expendable), and a file inside an ignored repository of yours
  was written over; neither was named. *Discard Submodule Changes…* now names the folder and
  refuses before it touches anything, saying to move it out of the way; so it does, instead of
  putting the ignored files in the bin and then stopping on git's refusal, for a repository that
  is not ignored. With `submodule.recurse` set in git, putting a submodule back no longer moves the
  submodules nested in it as well, writing over their ignored files: a nested one at another
  commit stays, and is named, as without the setting.
- ***Discard Submodule Changes…* waits for the recorded commit to be fetched.** When the commit
  this repository records was not in the submodule yet, its checkout fetched it and wrote over the
  ignored files of yours where that commit has files, with nothing in the bin and only the
  submodule's folder named. The dialog now says the commit is not there yet and to open the
  submodule and fetch first, and discards nothing until it is.
- **A discard of files no longer writes over a submodule's ignored files.** *Discard*, *Discard
  all* of the unstaged list and *Discard all changes* put a submodule at another commit back at
  the one recorded, and an ignored file of yours where that commit has one (a local `cfg`) was
  written over, not named and not in the bin. Such a submodule now stays at its commit, as one
  with uncommitted changes does, and the status bar says why and to use *Discard Submodule
  Changes…*, which names the file and puts it in the bin; so does one whose recorded commit is not
  fetched yet, or with a repository of yours in the way.
- ***Discard all changes* keeps a moved submodule whose `.git` is broken.** A submodule moved with
  `git mv` whose `.git` names a Git folder that is gone (or a submodule added before the first
  commit): taking the move back left its new folder untracked, and `git clean` deleted it with
  every file in it, none named. It is now kept and named, as every discard keeps a folder whose
  `.git` git cannot open; a moved folder with no `.git` but files of yours goes to the bin first,
  named, or stays and is named with the bin off.
- **In a sparse checkout, a discard with the bin on no longer leaves a tracked file missing.** A
  file marked *Skip Worktree* but on disk and changed (marked by hand, or one of a folder the
  sparse checkout leaves out that you wrote) is an ordinary file to git, which lists and discards
  it. With *Move discarded files to the bin* on, the bin took it and git then left it out: *Discard
  all changes* said it was done with the file gone from the folder and from every list, and
  discarding its row failed (*did not match any file(s) known to git*). CtrlGit now clears its
  mark before the bin takes it, so every discard writes the committed version back, as with the
  bin off.
- **A submodule marked *Assume Unchanged* keeps its mark through *Discard all changes*.** With a
  new commit of it staged, the discard took the staged commit back and the mark with it; it now
  marks it again, as it already did for files.
- **Opening a repository from a folder in it never waits on its settings, and runs no Git.** The
  repository a folder is in (a subfolder given at start or CtrlGit started in, *File > Open
  Repository*, a folder dropped on the window) is found on disk, from the nearest `.git`: it was
  asked of `git rev-parse` on the window's thread, with no time limit, and a FIFO the
  repository's settings include froze CtrlGit for good, before its window or after the pick. A
  repository's `.git`, or a folder in it, no longer runs a Git command that fails first.
- ***Don't Open* forgets the repository CtrlGit started with, and `Esc` is *Don't Open*.** Refused
  at start, the repository stayed among the tabs and as the last repository, so every start
  asked again, even when it was the only tab: it now leaves both. `Esc` on *Trust This
  Repository?* closed it saying nothing; it now does what *Don't Open* does. The status bar says
  *Not opened: <name> (<folder>)*, the name first, which a long path pushed out of the bar.
- **A folder dropped on the window follows the rules of *File > Open Repository*.** A folder in no
  repository is said with no Git run (a `git rev-parse` failed first), a bare repository is said
  as one, and a folder whose `.git` is a link that leads nowhere asks *Trust This Repository?*, as
  at start: the drop, and *File > Open Repository*, refused it as no repository.
- **A `.git` you may not read is said as such.** *Trust This Repository?* said *its .git is not a
  Git folder Git uses* for a `.git` whose permissions keep you out (an archive can leave it so);
  it now says *permission denied on its .git*.
- **The first screen shows its three buttons at the window's smallest size.** At 800 × 500 the
  empty sidebar and the empty inspector kept their widths: the middle of the window was about
  160 pixels wide, the toolbar went over five rows and *Open a Repository…*, *Clone a
  Repository…* and *Create a New Repository…* were below the window. With no repository open the
  first screen now has the window to itself (the sidebar and the inspector come back with a
  repository, as their buttons in the title bar say), and in a short window the list of recent
  repositories scrolls under the buttons.
- **The buttons of the merge conflicts panel's lists are never under the scroll bar.** With
  lists long enough to scroll, the right end of *Mark all resolved*, *Restart conflicts* and
  *Stage all* was the scroll bar's, which comes up over it when the pointer nears the edge and
  took the click. A strip is kept for the bar there, as in the changes panel, and in the other
  lists with buttons at their right edge: the sidebar's sections and rows (the `+` and eye of a
  section, a row's eye and `⋮`), the Git Console's *Copy STDOUT* / *Copy STDERR*, the bisect
  panel's rows, the interactive rebase editor's *+ exec*, and the *Locally Ignored Files* and
  *Pull Requests* dialogs. In the sidebar's *Pull Requests* section, *Add Account…* (or
  *Accounts…*) goes on the line under the note it answers, where it could land on the note's last
  line, over its words.
- **`Tab` goes through a list's header from left to right.** In *Unstaged Files*, *Staged
  Files*, *Locally Ignored Files* and the merge conflicts panel's lists, `Tab` reached the
  buttons first, from the rightmost (*Stage all*, *Discard all*), and the title last: it now
  goes from the title to the buttons in the order they are read. Nothing moved on screen.
- **The count on the *Changes* tab fits its pill.** From four digits the number came out of the
  pill and touched the label (*Changes1600*): the pill now takes the number's width, and the tab
  keeps room for it. Past 9 999 it reads *9999+*; the list's title says the count whole.
- ***Open This Submodule* on a submodule not checked out says that it initializes it first**
  (*Initialize and Open This Submodule*, in its menu and in *Edit Submodule*). With no clone of
  it yet and files of yours in its folder it runs nothing and the status bar names them: it ran
  `git submodule update --init` unsaid, and git refused with *destination path … already exists
  and is not an empty directory … Failed to clone a second time*.
- ***Initialize* and *Update* never write over files of yours in the folder of a submodule not
  checked out.** With its clone still in the Git directory (a submodule deinitialized), `git
  submodule update` checks it out there with `checkout -f`: a file of yours with the name of one
  of the submodule's was written over, with no word and nothing in the bin. *Initialize*,
  *Initialize and Open This Submodule*, *Update All Submodules*, *Update from Its Remote Branch*,
  the update after a checkout and the keeping of a submodule's side in a conflict now run nothing
  while such a folder holds anything, and name what it holds, to move elsewhere first.
- **Every arrow that opens and closes something does it the way the sidebar's sections do.** The
  ▼ before *Unstaged Files*, *Staged Files*, *Locally Ignored Files* and *Conflicts* in the
  changes panel, and before *Conflicted Files*, *Resolved Files*, *Staged Files* and *Unstaged
  Files* in the merge conflicts panel, was only drawn: a click did nothing and the list could not
  be closed. Each is now an arrow that turns, and a click on it or on the title closes or opens
  the list, with the hand over them and the arrow lit; the list's buttons (*Stage all*, *Discard
  all*, *Unstage all*, *Restore all*, *Mark all resolved*) still act without closing it, and what
  is left to do (*All conflicts resolved*) stays said. A list stays as you left it for the
  session; in the changes panel it opens again when `↑` / `↓` or `Space` step to one of its
  files. In the tree of the changes and of a commit's files, a click on a folder's arrow closed
  the folder for one frame and opened it again (only its name worked): the arrow now opens and
  closes it too, and the arrow of a folder of the sidebar's branches lights up like the others. The hand now shows over the arrows of the sidebar's sections, of the sparse
  checkout's folders, over a category of the Repositories view and over a file's header in
  *Compare*, all of which open and close with a click; the AI's answers in the merge tool open and
  close from an arrow and a title like the others, no longer from a button.
- **A first start outside a repository shows the first screen, with no error and no git.** Started
  without a folder from a launcher (the current folder `/`) or a terminal in a folder that holds
  no repository (the home folder), CtrlGit opened that folder as a repository: a graph of
  *HEAD* over *Working tree clean*, and fifteen git commands failing with *not a git repository*
  at every refresh, 25 errors in the Git Console after fifteen seconds. It now opens the
  repository the current folder is in, if any, and otherwise shows the first screen, where it
  runs no git command. The top bar no longer shows a *HEAD* branch with no repository open. A
  folder given to open (`ctrlgit <folder>`, *Open in CtrlGit*) that is in no repository is not
  opened either: the status bar says *Not opened: <name> is not a Git repository (<folder>)*, as
  *File > Open Repository* says of a folder picked there, which no longer runs a git that could
  only fail to find out.
- **The + and − at the end of a row of the changes lists are no longer under the scroll bar.** In
  a list long enough to scroll, the bar came up over the end of the rows when the pointer neared
  it and took the click meant for + (*Stage*) or − (*Unstage*): the list jumped instead. A strip
  is now kept on the right for the bar in the *Unstaged*, *Staged* and *Locally Ignored Files*
  lists, so their row buttons and the lists' own (*Stage all*, *Discard*, *Unstage all*) are left
  of it, in the same place with few files or many. The lists' titles and their buttons' labels
  are chosen by measuring them, not guessed from their length: *Unstaged Files (40)* is no
  longer cut to *Unstaged (…* beside its buttons, and the buttons of a selection of several files
  (*Stage (3)*, *Discard (3)*) no longer grow past the left edge of a narrow inspector and push
  its rows under the graph; when even their shortest labels do not fit they give way, and the
  selection's right-click menu and `Space` still act on it. The ✕ of a locally ignored file says
  what it does on hover (*Restore normal tracking*).
- **The merge tool's conflict arrows stay in one place.** *Combine*, shown only for a conflict
  whose sides have lines alike, sat between the arrows and the other buttons, so stepping to a
  conflict without it moved the arrows under the pointer, sideways and, on a narrower window,
  from the toolbar's second line to its first. *Combine* is now on the left of *conflict N of M*,
  its place is kept when it is not shown, and *Auto-resolve with AI* keeps its width while it
  reads *Asking the AI…*.
- **A submodule left in `.gitmodules` after its gitlink was removed is no longer listed, and
  *Update* no longer fails on it.** A commit that took the gitlink out (`git rm --cached`) and
  left its section in `.gitmodules` made the sidebar show it as not initialized, and *Update*
  stopped with *pathspec ':(literal)…' did not match any file(s) known to git*. As in git,
  an entry of `.gitmodules` is a submodule only with a gitlink in the index (one added
  and not committed yet too) or in conflict: one taken out of the index only (`git rm --cached`,
  not committed yet) leaves the list as well, and comes back once staged again.
- **A file marked *Assume Unchanged* or *Skip Worktree* with a staged change is no longer lost by
  *Discard all changes* with the bin on.** The bin took it, then the discard left it out of what
  it put back, so it was gone from the folder (in the bin). It now stays as it is, as the
  question says, and keeps its mark: the staged change goes, as everything else does. The
  discard's `git reset` took the *Assume Unchanged* mark off, so the file came back in the list
  as changed and the status bar said *Not discarded: … still has changes*.
- **A file whose deletion is staged but that is still in the folder goes to the bin before a
  discard writes the committed version over it** (*Discard all changes*, a discard of its
  folder or of its row): an ignored `.env` taken out of the index with `git rm --cached`, say. The question
  names it, as written over: it goes to the bin first, or, with the bin off, what it holds now is
  lost.
- **A restore says when the bin took what it replaced** (*Restored 'a.txt' as 1a2b3c4 has it
  (what was replaced is in the Trash)*): the status bar said nothing of it, also for a file
  marked *Skip Worktree*, whose local version no list shows.
- **The list of changes shows a file whose deletion is staged but that is still in the folder as
  untracked too** (`git rm --cached`), as `git status` does: it showed only the deletion.
- **The list of changes shows the untracked files of a folder whose tracked files are all marked
  *Skip Worktree*** (two or more of them), in it, under it and in the folder above it, and those
  of a folder a sparse checkout leaves out: the built-in reader showed none of them, `git status`
  lists them.
- ***Discard Submodule Changes* names the ignored files of yours that going back to the recorded
  commit writes over or deletes** (a `cfg` where that commit has a file, or the ignored files of
  a folder where it has a file), and with the bin on puts them there first: they were gone for
  good, and its question never named them. The question now names them, as going to the bin when
  it is on and as deleted when it is off, and the status bar says they went to the bin.
- ***Discard Submodule Changes* says what it did when the submodule holds a broken repository**
  among its untracked files: its HEAD went back and a file went to the bin, but the status bar
  said only *Discard in submodule '…' failed: '…/broken/' stayed*. A repository the discard never
  reaches (its untracked files kept) no longer turns the result into a failure, and one it keeps
  is said after what was done.
- ***Deinitialize Submodule…* says what it deletes, and puts it in the bin first.** Its dialog was a
  fixed text, and with *Force* the submodule's changed and untracked files were deleted for good,
  also with *Move discarded files to the bin* on. It now reads the submodule when it opens and
  counts what no commit holds (changed, untracked and ignored files, those marked *Assume
  Unchanged* or *Skip Worktree* with changes, in the submodules nested in it too), saying where it
  goes: to the bin first when discards go there (git deletes the ignored ones even without
  *Force*), deleted otherwise. Without *Force*, a submodule git refuses (uncommitted work, or
  another commit checked out or staged than the one recorded) is said to be refused, before
  anything goes to the bin, and its button stays off. *Delete This Submodule…* of a submodule checked out puts the same work in
  the bin first too, and its dialog says so.
- **Deleting a submodule that is not checked out names the files you put in its folder**, which
  no list shows: *Delete This Submodule…* said only that the folder goes, and `git rm -f` deleted
  them, never to the bin. The dialog now names them, as going to the bin when discards go there
  (they go there first) and as deleted otherwise, and the status bar says they are in the bin.
- **A *Discard Submodule Changes* dialog opened again no longer shows the read of the one closed
  before it** (the discard refused it, saying the submodule changed): each dialog waits for its
  own read, and so does *Delete This Submodule…*.
- **The list of changes shows the untracked files in a folder where a file marked *Assume
  Unchanged* was**, as `git status` does: the built-in reader showed none of them. **On Windows
  and macOS it no longer lists, as untracked files of the repository, the files behind a link put
  where the folder of such a file was**, possibly a folder outside the repository: it shows the
  link, as `git status` does.
- **A restore with the bin on puts a file or a link marked *Skip Worktree* in the bin before
  writing over it**, as it does with a file marked *Assume Unchanged*: its local changes were gone
  for good.
- **A restore that git refuses for a file marked *Skip Worktree* is refused before anything is
  touched.** When the revision has no other version of the file than the index's (or none), git
  leaves the file and refuses the restore: with the bin on, the bin had already taken it, so it
  was missing from the folder and no list showed it. The status bar now says why, and to turn
  *Skip Worktree* off for it first.
- **A discard of the unstaged list (a row, a selection, *Discard all*) whose files are all in a
  bare or broken repository it keeps says so in its question, with the button off.** The list
  shows such a repository's files
  (`remote.git/hooks/…`): the question said the repository stays, the button was on, and the
  click ended in *Nothing was discarded*.
- **A discard of the unstaged list counts apart the files in repositories that stay**
  (*Discard all the unstaged changes (24 file(s), 18 of them in repositories that stay)?*): it
  counted the files of a bare repository it keeps as files it discards. A discard of a selection
  counts them the same way.
- **A discard confirmed after a question that said *to the Trash* uses the Trash even if the
  setting is turned off before it runs**: every discard of files of the unstaged list (a row, a
  selection, a folder, *Discard all*), *Discard all changes*, *Discard Submodule Changes…*,
  *Delete This Submodule…* and *Deinitialize Submodule…*. Turned off
  while the discard waited behind another job, the setting had the files deleted for good.
- **On Linux and macOS, a repository inside the working tree whose `.git/objects` or `.git/refs`
  git may not enter is kept out of a discard** (an archive extracted without the search
  permission), as other repositories git would delete with the folder are: git does not take it
  for a repository, and `git clean` deleted what it could of its `.git` (its `HEAD`, settings and
  hooks) for good.
- **With the bin off, a discard that would delete an untracked file or folder whose name is not
  valid UTF-8 is refused** (Linux), as it is with the bin on: two such names can read the same,
  and the discard deleted one saved after the question that the question never named. With the
  bin on, its refusal no longer says to turn the bin off, which would not help; it still does
  for a tracked file so named, which a discard with the bin off puts back.

### Security
- **A repository that turns on `http.allowNTLMAuth` asks to be trusted.** With Git for Windows
  it lets Git answer the repository's server with your Windows logon (NTLM), on the background
  fetch too; it opened with no question. It is now listed in *Trust This Repository?*, as
  `http.sslVerify=false` is.
- **A folder with no `.git` of its own never opens without *Trust This Repository?*.** Given at
  start or the folder CtrlGit started in, a folder that Git takes for a working tree through the
  settings of another repository opened with no question, and Git ran that repository's
  commands: a folder named by the `core.worktree` of the repository above it (its clean filter
  ran on the first refresh), and a subfolder of a working tree whose settings say
  `core.bare = true` (its `gpg.program` ran for a signed commit in the graph). CtrlGit now opens
  the repository whose `.git` Git reads, with the question that repository asks, and never opens
  a folder with no `.git` of its own as one with nothing to ask. A folder whose `.git` file names
  the Git folder of a repository already found to run nothing in this session is looked at
  itself: its own submodules were never read.
- **The settings that run commands are one complete list.** Whether a repository opens without
  *Trust This Repository?* depended on a list of settings written by hand, where reviews kept
  finding one missing. CtrlGit now has a table of every setting Git, Git LFS and Git Credential
  Manager read, those that run nothing too, and a test that fails when the Git installed knows a
  setting the table does not (`git help --config`, checked with Git 2.35 and 2.56). It found
  settings that run a command and opened a repository without the question: the `ext::`
  transport allowed with `protocol.ext.allow=user` or `protocol.allow=user` (Git ran a remote's
  `ext::` URL on any fetch, the background one too), `pager.<command>`, `remote.<name>.vcs` with a
  path, `submodule.<name>.gitdir` outside `.git/modules`, `init.templateDir`,
  `gc.recentObjectsHook`, `tar.<format>.command`, the commands of `git send-email`, `imap-send`,
  `instaweb`, `help --web` and `git gui`, Git LFS custom transfer arguments the shell would run,
  and Git Credential Manager's store folders and cache options. Also counted now: the
  repository's `help.autoCorrect` set to run its guess (a fetch of a remote whose helper is
  missing ran the repository's closest alias), an `include.path` outside the Git folder and any
  `includeIf` (their file can change, or be left out of the listing, after the question),
  `http.sslVerify=false` and a certificate authority the repository chose (`http.sslCAInfo`,
  `sslCAPath`: your credentials to whoever answers), a cookie file the repository chose
  (`http.cookieFile`, which Git rewrites), Git Credential Manager's `credential.traceSecrets` and
  log file, and a remote that is a repository which came with this one (a relative path, or one
  inside the working tree, also named by a push destination that is no remote's name, by a file
  of `.git/remotes` or `.git/branches`, or reached through an empty `url.<base>` rewrite): a push
  there ran that repository's hooks. A template folder set by the repository itself no longer makes its
  hooks count as yours.
- **`GIT_DIR` and its kind are left out.** Started from a shell or a tool that set `GIT_DIR`,
  `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`,
  `GIT_COMMON_DIR`, `GIT_NAMESPACE`, `GIT_CONFIG` or the others Git lists as the repository's
  own (`git rev-parse --local-env-vars`), CtrlGit sent every Git it starts to that repository while
  showing another (with `GIT_CONFIG`, every repository was asked about as unreadable); it now
  removes them from its environment before it opens its window. `GIT_CONFIG_PARAMETERS` and
  `GIT_CONFIG_COUNT` stay.
- **A bare repository hidden in a folder is refused.** Where Git runs in a folder with no `.git`
  of its own (an untracked folder, a folder given at start), CtrlGit passes
  `safe.bareRepository=explicit`: a bare repository's files committed into another repository no
  longer have their settings run by Git, and a submodule whose `.git` is broken is no longer
  read as one, by the list of submodules, by *Discard Submodule Changes* and by the dialog that
  deletes a submodule, nor is a nested repository whose `.git` is broken, by its panel and by
  *Stage*. A folder that is itself a bare repository, given at start, is no longer opened
  half-read (its graph over *Working tree clean*, Git's refusals only in the Git Console):
  CtrlGit says it is a bare repository, with no working tree to show, and to clone it to work on
  it, and shows the last repository or the first screen. *File > Open Repository* says the same
  instead of *is not a Git repository*.
- **The trust check reads what Git really uses.** A repository opened without *Trust This
  Repository?* while Git ran a command it chose: a folder whose `.git` Git skips (an empty
  folder, a link that leads nowhere, a FIFO, a `HEAD` Git refuses, or on Linux and macOS an
  `objects` or `refs` folder Git may not enter) and that is a bare repository itself, or that sits
  in another repository (Git used the bare repository's settings, or the ones above; once
  the folder was trusted, the `git config` that reads the diff tool read the ones above too); a
  repository embedded with `git add` and no `.gitmodules` entry, and the Git folder of a
  submodule not checked out (`.git/modules/…`), both of which a fetch goes into; your own
  `help.autoCorrect` running an alias of the repository; your own relative `core.hooksPath`
  running the hooks the repository tracks; a FIFO in the Git folder, which kept the
  repository from opening or asking; and a repository's `.git`, or a folder in it, given at
  start, or a subfolder of a repository or its `.git` that CtrlGit was started in with nothing
  else to open, which opened as a repository of its own. Each of these now asks the question,
  for a repository that otherwise looks ordinary: such a `.git` is said not read, and so is a
  `.git` file that names no Git folder, and Git refuses the bare repository and does not look
  above that folder (nor does `git config`); a `.git` or a subfolder opens its working tree,
  which is asked about as usual; the submodules, aliases and hooks are listed in the question; a
  file that cannot be read safely is listed as not read. On Windows and macOS a hook named in
  other capitals (`POST-INDEX-CHANGE`), which Git runs there, is listed too.

## [0.26.0] - 2026-11-28

### Added
- **Drag an image at 1:1 to move it.** An image larger than the view, in the Image Diff Viewer
  (2-Up, Swipe, Onion Skin) or opened from **Files**, could only be seen in its middle: now
  dragging it with the left or middle button moves it, before and after together, until its edge
  reaches the view's: in 2-Up each image stops at its own edge, in Swipe and Onion Skin the two
  move as one, as far as the larger goes. In Swipe a drag on the divider still moves the divider.
  **Fit**, or another file, puts it back in the center. In 2-Up an image wider than its half no
  longer covers the other.

### Fixed
- **Swipe and Onion Skin no longer stretch an image.** With a before and an after of different
  sizes, both were drawn in one box as large as the larger of the two, so the smaller one came
  out enlarged and out of shape. Now each keeps its own shape, both at the same scale and on
  the same center, fitted or at 1:1.

## [0.25.1] - 2026-11-28

### Fixed
- **The operation panel always shows its message and buttons.** The room they had could only
  shrink (0.25.0): after a moment with no room (the window minimized or made very short), a
  rebase, cherry-pick, revert, merge or patch in progress showed only its files on the right,
  without the commit message, *Continue*, *Abort*, *Skip commit* or, for a step a hook stopped,
  *Continue without hooks*, until CtrlGit was restarted; and a hook's note that appeared on a
  panel already shown pushed the buttons out of sight. In a short window, or with the Git
  Console open, the message and the progress were drawn over the list of files: now the files
  keep a few rows, the message, the hook's note and the links scroll, and *Continue* and
  *Abort* stay at the bottom, always in sight.

## [0.25.0] - 2026-11-27

### Added
- **Undo Stash Apply… for a stash that git left in conflict.** Applying or popping a stash (or
  the changes put back after a checkout with autostash) that conflicts leaves no operation to
  abort, so the bar above the graph had only *Resolve Conflicts*. It now also offers *Undo Stash
  Apply…* (and the stash's menu in the sidebar, and *Git: Undo Stash Apply…* in the palette).
  Its question lists the files that go back as in `HEAD`, those removed, those left untracked
  and those kept: every file you changed or staged since the apply is kept as it is, and named
  when done, and the stash stays in the list. A submodule's commit the stash changed goes back
  in the index only, as git's apply had changed it, also with `submodule.recurse=true`: nothing
  inside the submodule is touched. With *Move discarded files to the bin* on, the files it takes
  back (the stash's changes, what you resolved of its conflicts) go to the bin first, as a
  discard's; when the bin refuses them, it says that nothing was undone and why (and which files
  the bin took before it refused, if any); a file in conflict you replaced with a folder makes it
  refuse instead of deleting the folder. A file the stash added that you deleted since leaves
  the index too (it is not in `HEAD` either), and the folders the stash created go once they are
  empty, as `git reset --merge` leaves them. Offered while those conflicts are there and `HEAD`
  has not moved, and only when none of the stash's files had changes of yours before the apply.
  Clicked twice, it asks once.
- **Drop commits from the graph, one or several at once.** *Drop Commit…* / *Drop N Commits…*
  in a commit's menu, `Delete` (`⌫` on macOS) with commits selected in the graph, or the
  palette's *Git: Drop Selected Commits…* removes them from the branch checked out, even when
  they are not next to each other, as `git rebase -i` with `drop` on their lines does: the commits
  after them are replayed (uncommitted changes put aside and back), a conflict stops it like any
  rebase (the panel says *Drop Conflicts*, the bar *Drop in progress*, the buttons *Continue Drop*
  and *Abort Drop*, the palette *Git: Continue Drop*), and when nothing comes after them the branch is reset
  to before them with `git reset --keep`. It asks first, listing the commits, how many get new
  ids, whether a force push will be needed and what happens to uncommitted changes, with *Review
  in Rebase Editor…* to open the editor with them already set to *Drop*. A merge among them or
  after them is refused with the reason (a flat rebase would flatten it and could change its
  files): revert them instead. **Undo** puts the dropped commits back, and the branches stacked
  on them that the drop moved (the drop of the root commit's too), and Redo drops them again,
  also after a drop stopped and then continued or skipped to its end. Nothing is dropped if the
  branch moved or another one was checked out while the question was open; while files are in
  conflict (a stash applied in conflict, with no operation in progress) it is refused before the
  question, and the palette doesn't offer it. Its hooks are said as
  for any rebase: `pre-rebase` refusing it gets **Retry without pre-rebase**, `prepare-commit-msg`
  stopping it on a replayed commit the operation panel's note at once; uncommitted changes that
  conflict on the way back keep git's words in the status bar. `Delete` waits while a dialog
  (*File in Use* of a checkout too) or a menu is open, and after the drop the row now where the
  first dropped commit was is selected, alone.
- **Several rows at once in the interactive rebase editor.** `Ctrl`/`⌘`+click, `Shift`+click and
  `Shift`+`↑`/`↓` select several rows; the action keys (`P R E S F C D`), the action menu of a
  selected row and `Delete`/`Backspace` (Drop) set all of them, and the header says how many
  commits will be dropped. `Delete` there never reaches the branches, tags or stashes picked in
  the sidebar before the editor opened.
- **A hook that stops an operation is said where you look, with the way on.** When a repository
  hook (husky, lefthook, commitlint, a JIRA `commit-msg`...) stops a Continue, a commit, a push
  or a rebase, a warning-coloured note in line (never a dialog) names it — *The 'commit-msg'
  hook (husky) stopped the rebase* (the panel's title then reads *Rebase Stopped by a Hook*,
  not *Rebase Conflicts*) — with the last lines it printed (never those of a hook that ran
  before it, such as a `post-checkout` that failed as a drop checked out its base), *Open Hooks
  Folder* and *Show Output*. A step it stopped that was never in conflict lists its changes as
  *Staged Files*, without *Conflicted Files*, *Restart conflicts* or *all conflicts resolved*,
  and the bar under the toolbar says *stopped by a hook*; the resolutions of a step whose
  conflicts were resolved before the hook stopped its Continue stay *Resolved Files*, with
  *Restart conflicts*, as git's records of them say (in CtrlGit or in a terminal; a patch of
  `git am` always keeps them). The operation panel's **Continue without hooks** is a real
  button there (it was a small grey link nobody saw), with a link to *Skip hooks when replaying
  commits*; a refused commit gets **Commit without hooks** (`git commit --no-verify`), any push refused by `pre-push`
  — the toolbar's, *Force Push…* (the flag chosen, a `--force-with-lease` with its lease),
  *Push To…*, *Integrate and Replace* (only its force push again; a `prepare-commit-msg` that
  stops its cherry-pick is said in the panel), a branch dropped on a remote one, tags — the same
  push again with **Push / Force
  push / Push tag without hooks**, only from the branch refused (Git LFS files uploaded first, to
  where it goes), a rebase or drop refused by `pre-rebase` **Retry without pre-rebase** (`git
  rebase --no-verify`: the hooks of the commits replayed still run), a pull **Retry without any
  hooks** (git cannot skip `pre-rebase` alone for a pull), and so does the last commit's message
  changed from its dialog when a commit hook refuses it (the message kept). A retry runs only on
  the branch and commit refused: after a checkout or a commit since (in a terminal too, or while
  the hook ran) nothing runs and the status bar says why (*Nothing was rebased: 'topic' is no
  longer checked out. Check it out and rebase again.*), and the note goes as soon as CtrlGit sees
  HEAD move. The retries and *Commit without hooks* also turn off the hooks set in the settings
  (`hook.<name>.command` of Git 2.54 and later). A reword of the
  rebase editor that `prepare-commit-msg` refuses (`--no-verify` still runs it) is said at once,
  its new message in the operation panel to keep or correct, and continuing gives the commit that
  message: git alone would go on with the old one. A hook is named only when it exists, nothing
  is in conflict, git or the hook left a trace of it, and git's message has no other known
  cause: git's own refusals (unstaged changes, a pull that can't fast-forward) keep their words.
  Before anything runs, the operation panel, the *Drop Commits* question and the rebase editor
  say discreetly which hooks run there; a checkout whose `post-checkout` hook failed gets a note
  saying the checkout is done. The palette has **Git: Continue Rebase Without Hooks**, named for
  the operation in progress (*Drop*, *Cherry-pick*, …; a merge is *Git: Commit and Merge Without
  Hooks*, as its panel's button), **Git: Open Hooks Folder** (`.husky` for husky), and the
  note's retry named as its button (**Git: Retry Without pre-rebase**, *Git: Retry Without Any
  Hooks*, *Git: Push Without Hooks*, …), to which *Continue Without Hooks* points when nothing
  is in progress. What a
  hook stopped stays with its repository: after another repository's tab, the panel still says
  *Stopped by a Hook* (*Dismiss* hides only the note), each repository keeps its own note above
  the graph, and a commit refused while another repository is shown keeps its message, its note
  and *Commit without hooks* for the return; a rebase, pull or push a hook stopped there gets its
  note on the return too (with *Retry without pre-rebase* or *Push without hooks* while it can
  still run again). A commit you cancel while its hook runs is not said
  as the hook's refusal, and offers no *Commit without hooks*. CtrlGit never removes or changes a hook.
- **A new logo and app icon: a planet with a ring.** The planet is a commit (HEAD, a ring with
  its dot), the ring a lane with commits in orbit, in the blue and green of the Classic graph
  lanes (fixed, whatever lanes the theme uses); no text. It replaces the branch icon on Windows, macOS and Linux.
- **An animation as the window opens.** The window opens playing, in its middle, one of four
  geometric seals (*Resonance Wave*, *Control Astrolabe*, *Portal Engraving*, *Flamel
  Convergence*), one per start in turn, on the theme's background and in its graph's lane colors.
  Each ends with its outer circle tilting into the logo's ring around the planet, then fades into
  the window. It covers the start without delaying it: the repository loads underneath. Any key,
  click or wheel turn skips it and reaches nothing under it (that key runs no shortcut). **Settings → Appearance → Startup Animation** chooses
  *Cinematic* (2.4 s, the default), *Quick* (1.3 s) or *Off* (`ctrlgit.ui.startupAnimation`);
  *Play*, *View → Play Startup Animation* and the palette's *View: Play Startup Animation* play
  it now.
- **A push asks first when it would record submodule commits no remote has.** Whoever cloned or
  pulled such a push could not check the submodule out; CtrlGit used to push without a word.
  Every push of the parent (the toolbar's *Push*, its menu and the branch's, the palette,
  *Commit and Push*, *Push To…*, *Force Push…*, a branch dropped on a remote branch, *Publish
  and Create* of a pull request) now looks first, as `git push --recurse-submodules=check`
  does — the gitlinks the commits the remote lacks change, each submodule's commit checked
  against its remote-tracking branches, read in process, commit by commit — and when one is missing
  **Submodule Commits Not Pushed** names the submodule, the commit and where its branch pushes:
  **Push Submodules First** (the submodule's branch, then the parent; if the submodule's remote
  refuses it, the parent is not pushed and the status bar says so), **Push Anyway** or *Cancel*.
  Each submodule to push is checked the same way against its own submodules, down to the last
  level: the question names those too (`lib/inner`, recorded by `lib`, so pushed before it), and
  *Push Submodules First* pushes the deepest first, never a submodule commit that records one no
  remote has (`git push --recurse-submodules=on-demand` looks below a submodule only when that
  submodule's own `push.recurseSubmodules` says so; where it is set, CtrlGit too leaves that level
  to the `git push` it runs there);
  both push only the branch the question was about, never one checked out before the answer. A
  commit made on a detached HEAD in the submodule is named, with what to do: put it
  on a branch there. When you set `push.recurseSubmodules` or `submodule.recurse` in git, git
  decides, as in a terminal; **Settings → Submodules & Worktrees → Submodules on Push**, which
  the question links to, sets `push.recurseSubmodules` for the repository or for all of them.
  A submodule that can't be read (its clone is gone) is passed, as git's check passes it, and
  named *not checked* in the question when another submodule's commit asks it, at any level (one
  below `lib` no longer stops *Push Submodules First* before `lib`); it no longer makes
  the whole check fail and the push go on unchecked. A check that can't run at all asks too,
  saying why, instead of pushing as if there were no check.
  Without a `.gitmodules` the push costs nothing more.
- **A folder that is a Git repository of its own (not a submodule) is shown as one** in the list
  of changes, where git lists it as one untracked folder (`?? nested/`) and never looks inside:
  its row has the repository icon and says *Git repository* (in the tree it is one row, no
  longer a folder holding a file with no name), and its panel says what git does with it and
  its state inside (branch, commit, how many uncommitted changes, remote), read for the panel
  only, on a thread, for the one selected. **Open Repository** opens it in a tab, **Add as
  Submodule…** opens *Add Submodule* filled in with its folder and its remote's URL (git adds the
  repository already there, as its own hint suggests), and *Add to .gitignore* keeps it out;
  its right-click menu offers these instead of the file actions, and the palette has *Git: Open
  Nested Repository…* and *Git: Add Nested Repository as Submodule…*. One with no commit yet
  says so before git would refuse it: its panel, its row's menu and the question of a Stage show
  *Add as Submodule…* and *Stage as Embedded Repository* off, with why (the menu from the first
  frame it opens: the refresh finds it has no commit from its files, and its panel's read says when
  one was made since); so does the question of a Stage for one whose own settings run commands
  and that you have not trusted, which the Stage would leave out. Its state is read only once it is known to run nothing of its own: one whose
  read would run commands of its settings (filters, `core.fsmonitor`, a `post-index-change` hook;
  other hooks, which a read never runs, do not count), checked on a thread once per repository, and
  not trusted, shows its branch, commit and remote, names the commands and offers *Open Repository*,
  which asks *Trust This Repository?*; its changes are read once you trust it.
- **A submodule whose URL git still takes from before `.gitmodules` changed is said, and synced
  in one click.** git copies a submodule's URL out of `.gitmodules` only when it is initialized:
  after a pull that changes it, `git submodule update` still clones from the old one
  (`submodule.<name>.url` here) and a fetch inside the submodule still uses its old remote,
  until `git submodule sync`, and git says nothing. The submodule's row now gets a ⚠ and a
  `URL ≠` badge, its tooltip and *Edit Submodule* say which URL `.gitmodules` gives and which
  each place still has, with **Sync URL** beside them, and the status bar says it after the pull
  or checkout that brought the new URL. *Git: Sync Submodule URL with .gitmodules…* in the palette
  lists only the submodules that differ. Nothing is synced on its own (a different URL can be a
  mirror on purpose); a submodule remote alone set elsewhere, usually a fork to push to, is said
  in the tooltip and *Edit Submodule* without a warning, and an inactive submodule, which git
  doesn't sync, is not compared. A relative URL is resolved as git resolves it, against the
  branch's remote, the only remote, `origin` or the repository's folder; the URLs are read with
  the submodules' other settings, in process, with no git process of their own. A path goes to
  git literally: syncing `lib[1]` never syncs `lib1` too.

### Changed
- **Submodules are checked for changes every 5 seconds by default**, as the repository itself
  (*Settings → Submodules & Worktrees → Check submodules for changes every*,
  `ctrlgit.submodules.statusIntervalSeconds`), was 30: a change made in a submodule by another
  program shows as soon as the repository's own. A value already saved in the settings stays; with
  very large submodules, or an antivirus that makes reading files slow, raise it.
- **A bigger app icon on Windows and Linux.** The planet and its ring fill the icon's tile, and the
  tile fills its square, as the other icons on the taskbar and in a dock do: on a dark taskbar,
  where the dark tile disappears, the old one read as a small planet. On Windows the title bar and
  the taskbar take their icon from `ctrlgit.exe` at the size Windows asks (drawn for 100%, 125% and
  150% scaling), instead of a 256-pixel picture scaled down. The macOS icon, on Apple's grid, is
  unchanged.
- **A push refused after you rewrote the branch offers to replace the remote one.** After an
  amend, a reword of an older commit, an interactive rebase, a rebase onto another branch, a
  reset or *Undo* of a pushed commit, the refused push used to say *probably pushed by someone
  else* and offer *Pull* first, which brought the old version back (merged next to the new one,
  or replacing it). CtrlGit now looks at the commits only the remote has — fetching that branch
  first, the one the push really updates (a fork's `pushRemote`, a `remote.<name>.push` refspec
  included), from where the push goes (a remote's `pushurl`, given to git as it is and never read as
  an option: read from a mirror behind it, the same commits were offered again and again, the
  lease refused each time) — and when all of them are yours and were part of your branch here (its
  reflog), **Replace the Remote Branch** lists them and offers **Force Push (with lease)** first,
  leased on the commit it lists, **Compare…** (range-diff of the two versions) and *Pull* last.
  Commits never in your branch but all with your email (another computer of yours, a branch
  created again) get the same dialog with *Pull* first, and replacing them asks for confirmation.
  Someone else's commits — including one you pulled and then reset away — keep **Push Rejected**,
  which now names them with their authors, and its force push confirmation says which of them it
  would delete; the old versions of your own amended or rebased commits are never counted among
  them. A colleague's commit you pulled that a reword or a rebase of an older commit below
  it rewrote is known as re-applied, not as one you dropped. *Force with Lease* of a branch pushed
  to a fork leases on the fork's branch. **Force Push…** is also in the *Repository* menu and the
  command palette (*Git: Force Push Current Branch…*), and its confirmation names the remote
  branch the push really replaces (a fork's, for a branch that pushes to the fork).
- **A branch you rewrote here shows *Force Push ↑N* on the toolbar**.
  When every commit only its upstream has (as last fetched) is yours and was part of the branch
  here, the Push button turns into *Force Push* in the warning colour, and its click — like
  *Push* in the menus and the palette — opens **Replace the Remote Branch** at once, the
  dialog being the confirmation; nothing runs before you choose. The refresh reads the branch's
  reflog in process, and only while the branch is behind its upstream: nothing per frame, no git
  process. If someone pushed since the last fetch, the lease refuses, the remote branch is
  fetched, and the next push shows what is new there.
- **Integrate and Replace.** When you rewrote a branch and a colleague pushed on top of its old
  version, **Push Rejected** now offers, first, to re-apply their commits on top of your new
  version (`git cherry-pick -x`) and then replace the remote branch with a lease — the dialog
  says what happens before it runs. A conflict stops it like any cherry-pick; once resolved and
  continued, the next push knows their commits as re-applied and offers to replace the remote
  branch. A commit of theirs that is empty, or whose change your branch already makes, is
  re-applied as an empty commit that says where it comes from, and so is one whose conflict you
  resolve by keeping your version, when you continue: it counts as re-applied, never offered
  again (an empty commit counts only by that line, never because the branch has another empty
  one). Files someone else locked in Git LFS are named as for any push. It is not offered when it would delete a colleague's commit you
  pulled and then reset away, or for a merge commit.
- **Commit and Push after amending a pushed commit asks to replace the remote one** (the
  button says *Amend Last Commit and Push…*) instead of stopping with "needs a force push":
  the amend is made, and *Replace the Remote Branch* asks before anything is forced.
- The commits only the remote has that a refused push's explanation keeps in memory are
  bounded, even for a remote branch with a huge history foreign to yours. A colleague's commit you
  already cherry-picked by hand counts as re-applied.
- **The Markdown preview is easier to read**, set as GitHub sets Markdown: lines 1.6
  times the text's size apart (they were about 1.25, crowded), the text's size (1em) of space
  between paragraphs, lists, code blocks, quotes and tables, more room above a heading than
  below it, items a quarter of it apart, code blocks with 16 px around the code and their own
  line spacing, quotes a step quieter than the text (alerts keep the text's colour), table
  cells with GitHub's padding and every second row shaded, and a thicker rule. Running text is
  at most about 80 characters wide (it was about 115), as typography and WCAG advise; code
  blocks, tables, images and diagrams keep the whole column, and a table's columns share it out
  without spilling over when they can. Inline `code` keeps its background around its letters,
  on a row of its own too. All of it follows the interface's text size and zoom.
- **One eye turns the Markdown preview on and off.** The eye in the header of a Markdown file's
  diff now sits beside the close button, where the preview's header has it: it lights up while
  the preview is shown, and a second click closes the preview back to the diff it came from (or,
  for a file opened from **Files**, after following a link or stepping to another file, or with
  another commit selected since, to the file's source). From the *Staged* list it goes back to
  the staged diff, and a file staged meanwhile shows the diff its row now shows. `Alt+←` and the
  mouse's back button go back to that diff too, after the links followed (and back along them
  first), one step a click. While the preview is shown, the row of the file it came from stays
  marked in its list. The diff of a Markdown file deleted in the working tree has the eye too: it
  shows the file as the last commit has it. The separate *Source* (`</>`) button is gone;
  `Ctrl+Shift+V`, *View: Toggle Markdown Preview* and the *View* menu (ticked while the preview
  is shown) do the same as the eye.

### Security
- **Trust This Repository? lists a credential helper that runs a command, a working tree set
  elsewhere and a URL that reads as an option.** A repository's own settings could, with no
  question when it opened: run a shell command through a `credential.helper` written as a name
  with something after it (`x; touch file`: git runs a helper's line with the shell, as soon as a
  server asks for a password, the background fetch included); send git's working tree out of the
  folder opened with `core.worktree` (a checkout then wrote the branch's files there, a login
  script into your home folder, and *Discard all* deleted files there); or give a remote URL or a
  URL rewrite (`remote.<name>.url`, `pushurl`, `url.<base>.insteadOf`, `pushInsteadOf`) that
  starts, once its spaces are gone, with `-`. Each is now listed, with its key and value (and for
  `core.worktree` the folder it leads to). Only a helper that is a plain name (`manager`,
  `osxkeychain`, `store`, `cache --timeout=<seconds>`) is not: `store --file=…` and
  `cache --socket=…` keep your credentials in a file the repository chose; the repository's own
  `alias.credential-<name>` (and `alias.remote-<name>`, `alias.lfs`) is listed too, since git
  runs it when the program of that name is missing. The `core.worktree` git writes for a
  submodule, which leads back to the submodule's folder, is not counted, nor the one a linked
  worktree leaves out; the question says what such a setting does (git works on the files of
  another folder) instead of calling it a command. A repository whose `commondir` CtrlGit does not
  read (larger than 1 MB, not UTF-8, a FIFO) is asked about too, its settings and hooks counted as
  not read, and no git is started for it (one would wait on a FIFO for good); a `.git` file or a
  `commondir` whose path ends in a space is read as git reads it, keeping the space (the hooks and
  settings of another folder were looked at).
- **A repository inside the repository runs none of its own commands until you trust it.** A
  folder with its own `.git` that is not a submodule (from an archive or a copied folder), once
  added as a submodule (*Add Submodule…* given its path, `nosuch/../nested` too) or staged as an
  embedded repository, had its status read by every later refresh (or `git status`), which runs
  the filters, `core.fsmonitor` and `post-index-change` hook of its own settings with no *Trust
  This Repository?*. Both now leave such a folder out until you trust it, and say why; a hook of
  yours it turns back on (`hook.<name>.enabled=true`) counts too.
- **A worktree with settings of its own is asked about on its own.** The answer to *Trust This
  Repository?* (or a repository found to run nothing) covered all its worktrees, also when one of
  them had its own `config.worktree`, which the question never listed: opening the other ran
  those commands without asking. Each linked worktree is now asked about on its own once the
  worktrees have such settings (so, once the main worktree or a linked one is sparse, a linked
  worktree of a trusted repository that runs commands asks once more).
  Hooks set in the settings (`hook.<name>.command`, Git 2.54 and later) are listed too, and so is
  a repository's own `hook.<name>.event` that sets off a command of your global settings, or its
  `hook.<name>.enabled=true` (with Git 2.56 also `hook.<event>.enabled=true`) that turns back on
  a hook your global or system settings turn off. A
  repository git skips (its folders not readable, owned by another user, an unknown extension) is
  read as it is, or said not read, instead of being taken as running nothing.
- **Resolving a conflict never reads through a symbolic link.** A conflicted file replaced by a
  symbolic link is marked resolved as the link, as `git add` stages it, without reading what it
  leads to: one linked to a device such as `/dev/zero` no longer reads until memory runs out, one
  linked to a file outside the repository is no longer read (nor refused for the conflict markers in
  it), and one linked to nothing is no longer staged as deleted. A FIFO in its place is refused
  instead of waiting forever. The check for conflict markers reads a file in pieces, never whole,
  once instead of twice; it finds the markers in a file that is not in UTF-8 too, as the check after
  the merge tool did, and skips a binary file or one over 1 GB, which git never merges line by line.
  A conflict of symbolic links is no longer opened in the external merge tool, which wrote its text
  through the link: keep the current or the incoming version, as `git mergetool` asks. The merge
  editor does not read a working file over 50 MB (it says so and offers the sides).
- **The Markdown preview reads only the repository's own files.** An image, a link to a Markdown
  file or the Markdown file itself that is a symbolic link is followed only while it stays inside
  the repository:
  one to a file outside it is not shown (*… leads out of the repository*), one to a device such as
  `/dev/zero` no longer reads until memory runs out, and one to a network share is never opened.
  No image is read past 20 MB, whatever its size says.
- **A file of the working tree that is a symbolic link is shown only while it leads inside the
  repository.** The *File* view of a diff (the editor), a file opened from **Files**, the image
  diff and the hex view read it only when it leads to a file of the repository: one linked to a
  device such as `/dev/zero` (its size is 0) no longer reads until memory runs out, freezing the
  window, and one linked to a file outside the repository is not shown (*… leads out of the
  repository*). Save never writes through a link that leads out of the repository since the file
  was opened, and the blame of a link shows its target path, as `git blame` does. A link or a
  FIFO another program puts in the place of the file while it is being opened or saved (on Linux
  and macOS, of a folder on its path too) is neither followed nor waited on. On macOS a link that names the repository's
  folder with other capitals, or an accented letter written the other way (NFC or NFD), leads
  inside it, as the file system reads it, instead of being refused as *out of the repository*.
- **Delete Submodule… deletes only that submodule's own clone.** With *Also delete its clone*,
  it deleted `.git/modules` joined with the name in `.gitmodules`: from a linked worktree that was
  the main checkout's clone (with its unpushed commits), not the worktree's, and a name with a
  drive (`C:\Users\Public`, on Windows) or a link inside `.git/modules` reached a folder outside
  the repository. The clone is now the one git uses for that working tree, named so in the
  dialog, and a name that is not a plain folder name or a clone reached through a link is
  refused before anything is deleted. With `extensions.submodulePathConfig` (Git 2.52 and later)
  the clone is the folder `submodule.<name>.gitdir` names (`.git/modules/lib%2fa`), where git
  keeps it, instead of "no clone", and only one inside the `modules` folder of the Git directory
  is deleted. A clone is now one only if it is a Git directory of its own: with submodules named
  `a` and `a/b`, *Also delete its clone* of `a` deleted `.git/modules/a`, which only held the
  clone of `a/b` with its commits; a clone inside another one, or holding another submodule's,
  is refused, as git refuses such names. With `extensions.submodulePathConfig` a submodule
  deinitialized (no `submodule.<name>.gitdir` any more) has no false warning, and the clone git
  takes again (`.git/modules/lib%2fa`) can be deleted. A submodule whose `.git` is a folder inside
  it said "no clone", but `git submodule deinit -f` moves that folder to `.git/modules/<name>`
  with its history: the dialog says so and offers to delete it. `.gitmodules` with changes not
  staged, which makes git refuse, is said in the dialog before the click, with *Stage
  .gitmodules*. In a linked worktree, the settings of a submodule another worktree has checked
  out are kept by its name, also when this branch moved it to another path (they were taken out
  of the shared `.git/config`).

### Fixed
- **A discard or a restore never deletes a folder where git has a file, nor a file where git has
  a folder.** A committed file you replaced with a folder is listed only as deleted (` D a`), and
  putting the file back (*Discard*, *Discard all*, *Discard All Unstaged*, the graph's *Discard all
  changes*, *Restore*, *Discard Submodule Changes…*, the checkout's autostash) deleted the folder
  with everything in it — a Git repository's history too — even with the bin on, and said it went
  well; a file you put where git has a folder (`?? d`, ` D d/x`), or where a submodule's folder
  was (` T sub`), went the same way. Now a folder
  holding a repository always stays, and the discard says why (*Restore* and the autostash are
  refused, with the reason). Anything else goes to the bin first and is named in the message
  ("(in the Trash), 'a/' with them"); with the bin off it stays and is named, since no list of
  changes showed what is in it. *Restore*'s question names a file where the folder goes, and
  *Undo Stash Apply* checks the same way. The autostash is refused, with why, over such a folder
  that holds a repository or ignored files, an ignored file where git has a folder, and a file
  where a submodule goes: the stash would delete them without saving them.
- **A discard checks what would stop it before the bin takes anything.** Another git at work in
  the repository (its `index.lock`) made git fail once the bin had taken the files, and the
  message was only git's: the discard is now refused first, saying so. When git still fails after
  the bin took files, the message says they are in the bin. A file in conflict discarded from the
  unstaged list, which git does not restore from the index, and a file whose name is not UTF-8
  (Linux), which CtrlGit can't hand to git or to the bin, are refused before any file is touched,
  instead of after the other files were discarded.
- **A dialog acts only on the repository it was opened in.** The folder picked with *Open
  Repository* (`Ctrl+O`, the system's dialog, which leaves the window usable) opened under a
  dialog of CtrlGit when the repository was known, and the dialog then acted on it: *Delete
  Submodule…* read in one clone deleted the submodule of the other one, with the work inside.
  The folder now waits for the dialog to be answered or cancelled, as does a repository a job
  opens (a submodule cloned to open it) and the answer of *Trust This Repository?*; a dialog
  still open when another repository is shown closes, whatever its kind (four kinds did), and the
  status bar names it, and those waiting behind it, and its buttons never run on another
  repository. A file or folder picked with a dialog's **Browse…** goes to that dialog only, on
  screen or waiting under *Quit CtrlGit?*: the file picked for *Apply Patch* in one repository
  became the destination of *Export Patch* opened meanwhile in another (which would have written
  over it), and one picked for a dialog closed since is said not used. Closing the active tab
  while the next repository is still being checked names the questions it closes, which went
  without a word.
- **The menu of a branch dropped on another one acts only on the repository it was opened in.**
  `Ctrl+Tab`, `Ctrl+O`, `Alt+←` and the palette passed under it, and its *Fast-forward*, *Merge*,
  *Rebase* or *Push* then ran on the repository shown, with the branch names of the one left: a
  menu opened in one repository moved the `main` of another. The keys, the folder picked and the
  other questions now wait for the menu, as for a dialog, `Esc` closes it alone, and another
  repository shown closes it and names it in the status bar. So do the app's other menus and
  windows: the command palette (a pick listed for the repository left, its branches, ran on the
  one shown after a click on another tab), *Create Pull Request*, *Search Code*, *Range-Diff*,
  *Sparse Checkout* and the right-click menus; a place chosen for *Save This Version As…* once
  another repository is shown saves nothing, and says so. On the Settings page, a commit template
  or signing key being picked for the repository left is dropped (it filled the next one's field,
  and *Apply Template to Current Repository* wrote it there), and the *Apply … to Current
  Repository* buttons wait until the values of the repository just opened are read.
- **A question read in the background is asked once.** `Delete` pressed twice on a commit (or
  held), or *Undo Stash Apply…* double-clicked, asked again after the first question was
  answered, for what was already done or cancelled: the check "answer the dialog open first"
  never saw the dialog. A second read waits for the first, the same question is not asked twice,
  and a discard read before runs only when no dialog opened meanwhile. Each dialog has its safe
  button focused when it opens, also the same question asked again. A read still running in a
  repository left does not hold back the same click in the next one, which said *Still
  reading…* and then asked nothing.
- ***Stay* on *Quit CtrlGit?* gives back the dialog that was open**, as it was (with what was typed
  or ticked, and the answer of a *Test Patch* or a folder picked meanwhile); so do *Stay* on
  *Close Repository Tab?* and *Leave This Repository?*.
- **`Enter` cancels *Discard Submodule Changes…* and *Delete Submodule…* once they are read**: the
  focus stayed on the Cancel of their "Reading…" line, which goes, and `Enter` and `Space` did
  nothing.
- **The question of a discard fits a small window.** With every note (a repository inside, a
  submodule at another commit, one with work inside, many files) it went past the window's top
  and bottom; its text now scrolls, its buttons in view.
- **The questions of a discard promise only what it does.** One that will be refused (it names a
  repository of its own) says only that, not also that a submodule goes back; a submodule set to
  `ignore = dirty`, whose work inside is not read, goes back *unless it has uncommitted changes*,
  as the question now says (it stayed, with its work, after a promise that it would go back).
- **The back keys close a submodule's merge tool first.** In a submodule, the mouse's back button
  and `Alt+←` went to the parent repository with the merge tool open; they now close the merge
  tool, as they close a diff, and with picks not saved they close nothing and the status bar says
  how to keep or drop them.
- **A row clicked while a link's file is read keeps its diff.** A link followed in a commit's
  Markdown preview, then another file of the commit clicked before the linked file was read:
  the file view opened over the diff clicked.
- **The menu of a gitlink's row offers no file actions.** An embedded repository or a submodule
  at another commit offered *Quick Stash File* (which failed: "did not create a stash"), *Edit in
  CtrlGit*, *Edit File* and the others of a file, which did nothing; they are off, and the menu
  opens it as the repository it is.
- **An embedded repository at another commit is listed among the changes.** A repository recorded
  in this one with no `.gitmodules` entry (`git add <folder>`, or *Stage as Embedded
  Repository*) whose own HEAD moved to another commit was missing from the unstaged list, while
  `git status` lists it (` M emb`) and *Stage all* staged its new commit without it ever being
  shown. It is now listed, with the diff of its commit; *Stage* on its row and *Stage all* record
  the new commit, as `git add` does, and a discard (one row, *Discard all* of the list, or
  *Discard all changes*) says it stays where it is, with the commit to check out in it, instead
  of saying it was discarded: git does not move such a repository. One whose `.git` is neither a
  folder nor a regular file (a FIFO) is unchanged, as for git, and the status no longer waits on
  it forever.
- **A submodule whose `.git` is a FIFO no longer stops the refresh.** The refresh reads the
  `.git`, `commondir` and `HEAD` of every submodule and nested repository, and one that was a
  FIFO kept it waiting for good (the window showed nothing new from then on). They are now read
  only when they are regular files, at most 1 MB, as git reads a `.git` file; a `.git` that is
  something else is no repository, as for git.
- **A discard says which Git repositories it kept deeper inside a folder.** `git clean -fd`
  keeps a repository of its own at any depth (`tools/vendor/` in a new `tools/` folder) and exits
  without an error, so Discard of the folder, *Discard All Unstaged* and the graph's *Discard all*
  said they were done while the repository stayed, unnamed when the list hides untracked files
  (`status.showUntrackedFiles=no`). They now discard the rest and name each repository kept, with
  why: CtrlGit does not delete repositories (a linked worktree is named as one, with *Remove
  Worktree…* to remove it); when nothing else was there to discard they say *Nothing
  was discarded*. Nothing of a repository goes to the bin.
- **A file view closed while a commit's file is still being read stays closed.** Esc, or the close
  button, right after following a link of the Markdown preview at a commit (or *Previous / Next
  File*) closed the view, which then opened again by itself when the file arrived.
- **`Alt+←` leaves Settings first**, as the mouse's back button does: in a submodule opened in
  CtrlGit it opened the parent repository with Settings still shown.
- **The mouse's back button goes back one step a click**: it counted twice, so between the
  preview's links it skipped a page, in a submodule it went past its parent, and out of Settings
  it also closed the diff open behind.
  With a diff or a file open in a submodule, the back button and `Alt+←` close that before going
  back to the parent repository.
- **Previous / Next File from a commit's file in the file view shows that commit's version**
  ("at" the commit), not the working tree's, with its row marked in the commit's list; onto a
  submodule's row it shows the submodule's diff, as a click on the row does.
- **A README with many HTML tags left open reads quickly**, and the tags past the 256 kept open
  do nothing: 650 KB of unclosed `<a href>` took minutes ("Reading the Markdown…"), and a
  257th `<b>` made the rest of the document bold.
- **An SVG declaring an enormous size no longer breaks the Markdown preview**: its size is kept
  within 16 384 points a side, its proportions kept (`height="3e38"` made the page's positions
  infinite), and it is drawn no larger than the graphics card takes.
- **An image's alt text is cut like a long paragraph** (at 64 KB) in the Markdown preview: a
  2 MB `alt` was laid out whole on every frame that showed it.
- **Submodule actions act on the submodule named, and the discard deletes only what it lists.**
  A submodule whose path has `[`, `*` or `?` (`lib[1]`) was handed to git as a pattern, which also
  matched others (`lib1`): *Delete Submodule…* deinitialized and removed both, deleting the other's
  uncommitted work, and a discard checked the other out at its recorded commit without the check
  that keeps commits on no branch. Every submodule command now names its path literally
  (`:(literal)`): delete, deinitialize, update, update from remote and
  the discards. *Delete Submodule…* and *Discard Submodule Changes…* now count the untracked files a
  submodule's `status.showUntrackedFiles=no` hides (`git submodule deinit -f` deleted them with the
  folder while the dialog said nothing was lost), and *Also delete its N untracked file(s) and
  folder(s)* deletes
  the files the dialog listed and no other, instead of a `git clean -fd` of every repository in the
  submodule. *Discard Submodule Changes* does what its dialog showed or nothing: when the
  submodule changed after the dialog read it (a commit made in a terminal, a file changed), it is
  refused with *Open Discard Submodule Changes again*, instead of moving its HEAD off a commit the
  dialog never mentioned. A nested submodule whose folder was deleted is no longer called "at
  another commit": the discard brings its folder back, not checked out, as git restores a deleted
  submodule. A file newly added to the submodule's index is deleted by the discard whether or not
  the untracked files are, as a discard of files does. A repository of its own inside the
  submodule, untracked or newly added to its index, is no longer counted among the untracked
  files the discard deletes: `git clean -fd` keeps it, and the dialog and the end of the discard
  say it stays (*Delete Submodule…* still counts it, its folder goes). *Delete Submodule…* takes the
  submodule's settings out of `.gitmodules` (staged) and `.git/config` also when its name has `]`
  (`lib[1]`: git's `--remove-section` finds no such section and left them) and when it was never
  checked out (`git submodule init` writes them; they went only with *Also delete its clone*). The
  discards that put many submodules back now split their paths over several git commands, so a
  repository with hundreds of them stays within Windows' command line.
- **Discard Submodule Changes… no longer stops halfway on an untracked file in the way.** When
  the commit recorded has a file where the submodule has an untracked one, the changed files were
  discarded, then `git submodule update` refused to overwrite it and the status said only
  *failed*, not that the files had gone. The dialog now names those files and can't be confirmed,
  saying why, until *Also delete its N untracked file(s) and folder(s)* is ticked (it never ticks
  itself); an error after files were
  discarded says what was already done. A `submodule update` cancelled halfway is put right by
  the *Discard Submodule Changes* the status bar points to.
- **Edit Submodule's Path checks what is typed before Save.** `/abs/lib` was saved as `abs/lib`
  (its `/` trimmed before the check), a path where a file or folder already is was refused only
  after the dialog closed, and the status of a move named the new path twice: an absolute path is
  refused, an occupied one is said in the dialog, and the status says *Submodule 'deps/lib' moved
  to 'third/lib'*. A move with `.gitmodules` changes not staged (`git mv` refuses then) says so
  before the click, with *Stage .gitmodules*.
- **Changing a submodule's *Path* (*Edit Submodule…*) leaves no empty folders behind when git
  refuses the move.** The folders made above the new path stayed, empty; they go again, each only while empty.
- **Cancel in a linked worktree removes its own submodules' leftover locks**, not those of the
  main checkout's submodules, which a git there may be holding.
- **A force push or a pull asked for one branch never acts on another one checked out since.**
  When a push of `main` was slow (a `pre-push` hook, the network) and `feature` was checked out
  meanwhile, *Push Rejected* opened about `main`, but its *Force Push…* forced `feature` over its
  remote branch, deleting what others had pushed there, and said it had force-pushed `main`; its
  *Pull* pulled into `feature`. A force push now
  goes only while the branch it names is checked out, and names that branch in the push itself;
  otherwise nothing is pushed, or pulled, and the status says why.
- **Commits dated before their parents no longer count as unpushed.** With a remote whose
  commits were made with a clock behind (a board without a clock battery, a virtual machine
  resumed), the ↑ count of a branch counted commits the remote has. The in-process reads now walk
  the history as git does.
- **A commit skipped at a conflict, or continued without hooks, leaves a clean conflicts
  panel.** When the next commit stopped on the same file in conflict, the merge tool kept the
  conflict of the commit before (and its picks); it now shows the new one. When it stopped on a
  conflict after *Continue without hooks* (or a Continue with the message edited), the
  Description showed git's cut line, *Do not modify or remove the line above*, which is not
  part of the message.
- **The window opens in the middle of the screen on Windows**, and the startup animation with it:
  Windows put it at a cascading spot near the top left corner. It is centered on the work area of
  its monitor (the screen without the taskbar), and on a screen too small for it, it fits the
  screen instead of going under the taskbar. Its size is fitted to the primary monitor, where
  Windows opens a new window: started from a taskbar on a larger second monitor, it opens no
  larger than the primary one allows.
- **The diff of a submodule no longer has hunk buttons.** Its change is the commit it records:
  *Discard Hunk* ran `git apply --reverse` of that line, which changes nothing in the working
  tree, and said *Discarded hunk*; the selected lines did the same. The diff of a submodule, or
  of an embedded repository, now has no hunk buttons, no lines to pick, no file view and no
  blame (*File History* stays): the row's *Stage* and *Discard* act on it, and a discard of such
  a patch is refused.
- **A rebase whose uncommitted changes clash when they are put back is no longer reported as
  completed.** git finishes the rebase, leaves the clashing files in conflict and keeps the
  changes in the stash, saying so only in its output; the interactive rebase editor said
  *Interactive rebase completed*. It now says which files are in conflict and that the changes
  are also in the stash's *autostash* entry.
- **A checkout whose `post-checkout` hook failed is no longer reported as failed.** Git switches,
  then exits with the hook's code: the status bar now says *Switched to 'x', but the
  post-checkout hook failed* with the hook's words, as a warning (yellow, with the warning icon;
  a click opens the Git Console) rather than a red failure, and the submodules follow the commit
  checked out as after any checkout. It stays red, naming what, when something else was not
  done with it: a branch not reset, a local branch not fast-forwarded to the remote branch it
  tracks (said only when it was behind and had not diverged), files left behind (now said even
  when the hook failed too), changes kept in the stash, a submodule update that failed; a merge
  or rebase dropped on a branch then stops after its checkout, saying it was not started.
  *Finish bisect* is the exception: git checks the branch out and ends the bisect after, so when
  the hook fails the bisect is still running, and the status bar says so in red.
- **The lanes past the Graph column's width can be scrolled to.** In a history with many
  branches open at once, as the Linux kernel's, the commits whose lane was right of the column
  showed no dot and their lines were cut off past the width the window allows the column. The
  lanes now scroll sideways inside the column: `Shift` and the wheel over the list, a trackpad's
  sideways swipe, or the scroll bar at the bottom of the column. It reaches as far as the rows in
  view need, a commit selected with the keyboard or jumped to brings its lane into view, and
  each open repository keeps its own position.
- **The title bar of a few dialogs covers them whole again.** *Push Rejected*, *Remove Git Lock
  File* and the dialog asked before leaving a repository
  or quitting were wider than their window: their title bar stopped short of the right edge,
  off-centre above the text. The window is now made as wide as their lines need.
- **Every page of Settings fits a narrow window, at any interface font size.** In a window
  near its 800 px minimum, or with a large font, a row could be wider than the page: the whole
  page then grew past the window, and text, values and buttons were cut at its right edge
  (*Panel Sizing & Dimensions*, the *Apply … Globally* buttons, the SSH key paths), or choices
  ran over their description (*Cloud & Forge Integrations*). A setting's control now goes
  below its text when there is no room beside it, rows of buttons and choices wrap, and the
  *Shortcuts* cheat sheet is a list whose descriptions wrap instead of a table that never did.
- **Dialogs with a long branch name fit their window.** In *Conflict Preview*, *Push To* and
  *Pull From* a branch named like a fork's (`feature/JIRA-1234-refactor-authentication-flow`)
  pushed the buttons past the dialog's left edge: *Cancel* or *Close* cut, the title bar
  off-centre above the text. *Push To* and *Pull From* (and *Remove Remote*, for a long remote name) now shorten
  the name in their button with "…", and *Conflict Preview*'s buttons read *Merge* and *Rebase* (the headings above name both
  branches), the full label on hover. The heading of *Delete Remote Branch* and *Delete Remote
  Tag* wraps instead of widening the dialog. In a small window at a large font, where the
  wrapped names made *Conflict Preview* and *Delete Remote Branch* or *Tag* taller than the
  window (title bar and buttons off screen), their text now scrolls inside the dialog and the
  buttons stay in view.
- **Settings → Appearance: the custom theme's colors read whole.** The hex fields cut the last
  digit (`#cca70`), the colors' names ran under the next column's swatch and widened the page,
  cutting the values of the sliders below at the right, and a theme card's name could run under
  its color dots. The fields fit their value at every interface font size, the names are
  shortened with "…" (the full name on hover), and in a narrow window or with a large font the
  three groups of colors are shown one below the other.
- **A discard no longer throws away the work inside submodules when `submodule.recurse` is
  on.** With `submodule.recurse=true` (often advised), the `git restore` and `git checkout --
  .` behind *Discard*, *Discard All*, the graph's *Discard all changes*, *Discard Submodule
  Changes…* and *Restore This Version* forced every submodule back to its recorded commit and
  reset its uncommitted files, with nothing in the bin, while the confirmation said they stay.
  Every discard and restore now passes `--no-recurse-submodules`; a submodule at another commit
  is put back as before, only when that costs none of its work.
- **A submodule whose name has a space is no longer missing.** `git submodule add <url>
  "Third Party/x"` names it after its path, and `.gitmodules` was read up to the first space of
  that name: the submodule was left out of the sidebar, of the list of changes, of *Discard* and
  *Delete Submodule*, and of the check before a push of submodule commits no remote has (which
  `git push --recurse-submodules=check` would then refuse). `.gitmodules` is now read with each
  name whole (`git config -z`, and the same in process).
- **Staging a folder that is a Git repository of its own asks first**: `git add` records only
  its checked-out commit (an *embedded repository*, as git warns), not its files, and clones get
  an empty folder. *Stage*, *Stage all* and staging a folder holding one now say so and offer
  **Stage the Rest** (the repositories stay untracked), **Stage as Embedded Repository** (what
  git does) or *Add as Submodule…*. A nested repository with no commit no longer makes *Stage
  all* fail for every file (`git add -A` refuses it whole): it is left out and named, also when
  `status.showUntrackedFiles=no` hides it from the list. A remote given as a relative path is
  made absolute for *Add as Submodule…* (`.gitmodules` would read it from this repository's
  remote).
- **A submodule with uncommitted work inside is in the list of changes**, as `git status` lists
  it (` M deps/lib`), not only when it is at another commit: one with changed or untracked files
  inside it, or inside a submodule nested in it at any depth, shows among the unstaged changes
  with the submodule's icon and git's words after its name, *modified content* or *untracked
  content*, and counts in the changes. Its panel says what is there and where it is committed,
  with **Open Submodule** and **Discard Submodule Changes…**: Stage stages nothing for it and
  says why (git's `add` would do nothing, its commit is the one recorded), Discard on its row
  opens *Discard Submodule Changes…*, and a discard of other files says it leaves the work inside
  the submodule. The sidebar's orange arrows now also show for a submodule whose nested
  submodule has uncommitted work, and *Discard Submodule Changes…* and *Delete Submodule…* name
  and handle the files of the nested submodules too (a nested submodule at another commit is
  named and left, for a discard inside its submodule). Its row's menu offers what applies to it
  (*Open Submodule*, *Discard Submodule Changes…*, the folder), and Stash, *Discard all* and
  *Export Working Changes as Patch* don't count it; the graph's WIP row and the header of the
  changes count it apart from the files (*1 file modified, 1 submodule with changes inside*),
  and its panel has none of the diff's tools. It follows `submodule.<name>.ignore`, then
  `diff.ignoreSubmodules`, and leaves untracked files out with `status.showUntrackedFiles=no`, as
  git does (a submodule's own setting leaves out those of its nested submodules too), and *Show
  submodule status*; the reading stays in process, at the same intervals. A nested submodule is
  looked into only when it is a submodule of the index inside its parent: a `.gitmodules` naming a
  path outside (`../..`) is never followed. One also at another commit shows that work above the
  diff of its commit, also when the file view or blame was on for the row before (which hid the
  panel and tried to open the folder on every frame), and Discard on its row opens *Discard
  Submodule Changes…* instead of asking, then failing, also when what a checkout would cost is not
  in the list (commits on no branch, or work inside a submodule set to `ignore = dirty`: read first,
  on a thread); *Discard all* of the unstaged list does not count a submodule as one of its files.
- **A submodule whose `ignore` is `all` is no longer listed for being at another commit**, as
  `git status` leaves it out (`submodule.<name>.ignore = all` in `.gitmodules` or the
  repository's configuration, else `diff.ignoreSubmodules = all`, in a nested submodule's own
  repository too); a new commit staged for it still shows, as in git, *Stage all* and staging a
  folder holding it leave its new commit unstaged (`git add -A` would stage it unseen), and
  *Discard all changes* leaves it where it is. Its sidebar tooltip names the setting it comes
  from.
- **Put Back and Finish Checking Out after a cancelled checkout with the autostash bring your
  changes back.** When a checkout had stashed your changes and was cancelled, *Put Back* left the
  files git had rewritten over yours with the other branch's version, kept your changes in the
  stash and said the branch was as it was; *Finish Checking Out* stashed that wrong copy again and
  said your changes were applied. Both now put back every file git wrote, yours included, and
  apply the autostash again (*Put Back* once the files are back, *Finish* once the checkout is
  done), saying so, or saying why it stays in the stash. The autostash is named with the id git
  gave it (`'CtrlGit autostash before checking out …' (1a2b3c4)`) and found by it: an older stash
  with the same message is never applied in its place, and two stashes named by *Finish* are told
  apart. When the stash conflicts, what they say stays as it is (the checkout done, the stash kept
  with its id), never *Stopped on 1 conflicted file … then continue, or abort*; and when only its
  untracked files are refused (a file of that name is on the branch), they say your changes to
  tracked files came back, also on a branch that changed the same file.
- **Apply Patch with the 3-way fallback no longer says "applied with conflicts" when git applied
  nothing.** git prints "Applied patch to '…' with conflicts" while it checks each file, then
  gives up when another file has unstaged changes: CtrlGit now says it was not applied (and what
  to do) unless conflicts were really left. The conflicts message no longer starts with "Git
  error:", and a 3-way merge with *Stage changes* off says that it staged the patch (the merge
  works in the index), in the check too.
- **Export Working Changes as Patch works next to a repository inside the repository.** With the
  untracked files included (the default), a nested repository with no commit stopped the export,
  and one with a commit went into the patch as a gitlink no `git apply` uses. Such folders are now
  left out, as `git stash -u` leaves them out, and the dialog names them.
- **Create Pull Request closes when pull requests are turned off.** Turning them off (Settings or
  the palette) closed the *Pull Requests* dialog but left the *Create Pull Request* window open,
  and its *Create* still sent the request. It now closes too and the status bar says so; what you
  typed in it comes back when you open it again with pull requests on.
- **Put Back works with a file whose name starts with a double quote** (possible on Linux and
  macOS), which git read as a quoted name and made the whole Put Back fail.
- **Checking out a pull request with `gh`, `glab` or `az` no longer trusts the file system
  monitor**, like every other git CtrlGit runs: a change the monitor missed could be overwritten.
- **Cancel on Linux and macOS never removes a lock another git may hold.** When git had to be
  stopped by force (it had not ended two seconds after being asked to), CtrlGit removed any
  `index.lock` that appeared while it ran, a terminal's git's too; such a lock is now left to the
  offer to remove it 30 s later, which says another program may be using it.
- ***Continue without hooks* and *Skip hooks when replaying commits* turn off every hook**: the
  hooks set in the settings (`hook.<name>.command` of Git 2.54 and later) ran anyway, as only the
  hooks folder was moved aside. With Git 2.54, which reads `hook.<x>.enabled` only as the switch
  of the hook named `x` (2.55 made it the event's too), each hook named in the settings is turned
  off by its name (checked with Git 2.54, 2.55 and 2.56), passed in the environment so that a
  name holding `=` (`[hook "a=b"]`) is taken whole, and with the names set in the submodules
  checked out too, for a command that goes into them (a push with `push.recurseSubmodules`, a
  `submodule update`, a fetch or pull, any command with `submodule.recurse` on).
- **A key pressed in a dialog or a menu reaches nothing behind it.** *Stay (Esc)* of *Leave This
  Repository?* also closed the interactive rebase editor behind it, and its plan was lost; so
  did Esc on a row's open action list, and the editor's letters, arrows and `Delete` acted
  behind any dialog. With *File in Use* (or another question of a running git command) open,
  the graph's arrows moved the selection behind it. The Esc that closes a dialog, the palette
  or Settings now closes only that, and the mouse's back button and `Alt+←` do nothing behind a
  dialog, the palette or a menu: they closed the diff under it, and in a submodule went to the
  parent repository with the submodule's dialog still open.
- **The menu of the repository tabs left out of the bar scrolls, and stays open.** With many
  repositories open in a small window, or at a large font, its last rows were below the bottom
  of the window; and it closed by itself when a refresh made a tab wider or narrower.
- **The Settings gear in the title bar is whole in a narrow window.** Up to about 900 px wide
  it was cut in half; the room of the gear and the panel toggles is now what they take.
- **The zoom of the status bar reads whole at a large interface font.** The percentage ran over
  its − and + buttons.
- **A branch's menu fits the window with a long branch name.** Its entries, which name the
  branch, are cut with "…" at the window's edge instead of without a mark, and at a large font
  the menu scrolls, so *Delete Branch* and the entries after it can be reached.
- **A discard never deletes a repository git cannot open, nor a bare one.** A folder with a `.git`
  but no valid `HEAD` (a half-copied clone, a damaged repository, a worktree whose record was
  pruned) deeper in an untracked folder is no repository for git, and `git clean -fd` deleted it
  with all its history (with the bin on, only its files outside `.git` went there); so it did a
  bare repository (`git init --bare`, a local remote such as `remotes/origin.git/`). Every discard
  now keeps both out of the clean and the bin, as git keeps a repository, and names them, as it
  names the repositories it keeps, also when the list shows a bare repository's files one by one
  (`status.showUntrackedFiles=all`) and they are discarded as rows, and when the files of a broken
  repository's folder were staged (`git add -A`) and their folder is discarded. *Put Back* of a
  cancelled checkout kept neither: it does now, and says so. A folder whose name is not UTF-8
  holding such a repository, which CtrlGit can't hand to git to keep out, stops the discard before
  anything is deleted. A folder whose `.git` file git does not read (larger than 1 MB) or that is
  a FIFO, whose `.git` folder can't be read, or whose `HEAD` git does not take is kept too: git
  takes it for a plain folder and `git clean` deletes it. A repository whose `HEAD` or `commondir`
  is a FIFO stops the discard before git runs, saying which file: git would wait on it for good. The search for
  them no longer goes into ignored folders (a `node_modules/`
  of 10 000 folders was read at every discard, and a repository in it, which git never touches,
  was named). A bare repository damaged as a copy or a crash leaves one (its `HEAD` lost, its empty
  `refs/` dropped once `git gc` packed the refs) is kept too, as a damaged non-bare one is; a bare
  repository committed as files (a test fixture such as `testrepo.git/`) is files of the
  repository, and a discard of one of them restores it instead of saying it stayed. A folder that
  holds more such repositories than one git command can keep out (hundreds, on Windows) is refused
  before anything is deleted.
- **The bin never takes the wrong file when git works on another folder.** With a `core.worktree`
  setting, git restores and deletes the files of that other folder, while *Move discarded files to
  the Trash* took the file of the same name in the folder opened (or nothing), leaving git's
  change without a copy. Such a discard is now refused before anything is moved, saying which
  folder git works on.
- ***Delete Submodule…* counts everything it deletes.** `git submodule deinit -f` deletes the
  submodule's ignored files and its files marked *Assume Unchanged* with their changes, which no
  list shows; the dialog now counts them with the changed and untracked files, in nested
  submodules too. *Deinitialize Submodule* says that it deletes them even without *Force*. A
  submodule nested in it whose `.git` is a folder (added from a repository already there) lost
  its history with the folder, since git moves only the submodule's own: it is now moved into the
  Git directory first (`git submodule absorbgitdirs`), where git keeps it.
- **The checkout's autostash never deletes a repository or the changes of an *Assume Unchanged*
  file.** `git stash push --include-untracked` cleans the untracked folders, deleting a broken or
  bare repository in one, and resets the files, overwriting a file marked *Assume Unchanged* whose
  changes it never saved: after the checkout both were gone. The autostash is now not made in
  those cases, and the checkout stays refused with the reason and what to do.
- **A file marked *Assume Unchanged* keeps its local changes through *Discard all* and *Discard all
  changes*.** `git restore -- .` and `git checkout -- .` overwrote it, while no list showed it nor
  did the bin take it. Every discard of a folder or of everything now leaves such a file out, one
  with a staged change too, also in a tracked folder where `git init` was run by mistake. One whose
  name is not UTF-8 (Linux), which CtrlGit can't hand to git to leave it out, refuses the discard
  of a folder that holds it before anything is touched.
- ***Discard all changes* deletes a file added with `git add -f` that `.gitignore` ignores**, as
  `git reset --hard` does: with the bin off it stayed, and the discard said everything went.
- **A discard says *(in the Trash)* only when the bin took something** (a deleted file put back
  went nowhere), in *Discarded N file(s)*, *Discarded all working tree changes* and *Discarded the
  other changes* alike. *Discard Submodule Changes…* names a broken or bare repository it kept
  among the submodule's untracked files, instead of saying the discard went through, and says
  when its changes went to the bin. When the bin refuses
  halfway the discard names the files it already took (they are in the bin), instead of saying
  that every file is as it was. The bin never takes a file reached through a link that replaced
  one of its folders (the file of another place).
- **A discard says *Nothing was discarded* only when nothing was, and *Discarded the other
  changes* only when something was.** A submodule with changes only inside it (at its recorded
  commit) counted as a file discarded next to a submodule kept for its work or an embedded
  repository; a tracked folder holding a kept submodule and a changed file said nothing was
  discarded without the bin; and the graph's *Discard all changes* with nothing but such ones
  said the other changes were discarded, from the gitlinks `git reset` lists. What went is now
  counted, with no git command more in the common case (an in-process read of the index's
  gitlinks; one `git status` only for a folder that holds a submodule).
- **The error of a discard is never taken for a stop on conflicts.** A discard refused for a
  folder named `conflict-dir/` while a merge had a file in conflict said *Stopped on 1 conflicted
  file* and opened the conflict; Stage, Unstage and Discard say their own words.
- ***Apply Patch* and *Test Patch Cleanliness* of a patch the files already have say there is
  nothing to apply.** With the 3-way fallback (on by default) git exits 0 and writes "Applied
  patch to '…' cleanly." while it changes nothing, and the status bar said the patch was applied
  and staged; the check said it applies with a 3-way merge. When a patch does not apply as it is
  but applies in reverse where it would be applied (`git apply --reverse --check`, with `--index`
  for *Stage changes into index* and `--cached` for *Apply as Commit*), both say its changes are
  already there.
- **A checkout with autostash says your changes to tracked files came back** when only an
  untracked file of the stash is refused (the branch checked out has a file of that name): it
  said they could not be applied again and were kept in the stash, while they were back in the
  files, so applying the stash as told failed on them.
- **Two stashes with the same message are told apart in the sidebar** (an autostash left in the
  list and a new one): each row shows the short id of its commit, which the status bar names it
  by, and every stash's tooltip shows it.
- ***Apply as Commit* of a patch the branch already has says nothing was committed.** git's 3-way
  fallback skips it and exits 0 (*No changes -- Patch already applied.*); the status bar said
  *Applying: …* as if it had been committed. A mailbox of several patches says how many were
  committed and how many were already there.
- **A submodule update cancelled halfway names what it left.** The files git had already written
  in the submodule are changes inside it, which the parent's list does not show and which the
  next update refuses to overwrite: the status bar said only *cancelled*, and now names the
  submodule and *Discard Submodule Changes*, which puts them back and checks out the recorded
  commit.

## [0.24.1] - 2026-11-22

### Fixed
- **A deeply nested SVG no longer closes CtrlGit**: selecting an SVG of a few thousand nested
  groups, of about a thousand `<svg>` nested in one another, of thousands of nested `<tspan>`,
  or of thousands of clip paths or masks that use one another in a chain (in the image diff, a
  comparison or a Markdown preview), overflowed the stack of the thread drawing it and the whole
  app closed at once, without a crash log. An SVG whose elements are nested deeper than 1024
  levels, text included, is now refused with the reason in its place (*SVG decode failed: …* in
  the image diff and a comparison, *… could not be drawn: …* in a Markdown preview), an SVG
  inside it nested that deep is left out, and the rest is drawn on a thread with room for chains
  of references a hundred thousand long. SVG drawing moves to resvg 0.50, which also refuses
  SVGs whose clip paths, masks, patterns or markers refer back to themselves, and draws more SVGs as
  browsers do: filters and shadows in `currentColor` (black before), displacement maps, the
  focal radius of radial gradients, patterns with fractional tiles (without seams) and `href`
  taking precedence over `xlink:href`. Text in SVGs and Mermaid diagrams is drawn as before.
- **A failed job run again on the same commit shows its new CI status**: a finished status was
  never read again, so a ✗ stayed until CtrlGit restarted after *Re-run jobs* on GitHub, *Retry*
  on GitLab or *Rerun* on Azure DevOps and Bitbucket, or after a workflow added checks later.
  *Git: Refresh CI Status* now reads again every commit on screen (branch tips and HEAD in the
  graph, pushed branches and pull requests in the sidebar), passed and failed too, and not every
  commit read before; so does adding or changing an account. With a token, a failed commit on
  screen is also read again by itself after 5 minutes, then 10, 20, 40 and every hour while it
  stays failed; without one it is not, so the 60 requests an hour GitHub and Bitbucket Cloud
  allow without a token go to the commits not read yet. Passed and skipped commits are read
  again only by *Refresh CI Status*. When nothing on screen is due, CtrlGit no longer wakes up
  every 15 seconds to check.
- **A CI in stages no longer looks finished between stages**: a commit seen running and then
  finished is read once more 3 minutes later, on every service, with or without a token, for
  the checks a later stage adds on the same commit (a GitHub workflow started when another
  ends, an Azure pipeline started by another, a second CI that reports later).
- **A tag pushed from CtrlGit shows its CI**: the workflow a tag starts (a release) runs on the
  commit the tag points at, which already had its mark; that commit is now read again a minute
  after the push and followed while it runs, so a failed release shows ✗.
  Pushing several tags from the sidebar where none could be pushed now says so as a failure.
- **GitLab child pipelines count**: the pipelines a trigger job starts (a child pipeline,
  another project's) were not read, so a commit showed ✓ while one still ran or had failed. Each
  of the commit's newest pipelines (at most 3) now has its trigger jobs read, one request more
  each, and the pipeline each started is a check of its own in the tooltip (a trigger job run
  again counts by its latest run; one held behind a manual job counts as skipped).

## [0.24.0] - 2026-11-21

### Added
- **Repository tabs that don't fit go to a menu**: with more repositories open than the window
  holds, the bar shows only whole tabs and an arrow left of the `+` lists the others (name, `*`
  for changes, branch); choosing one shows it. The tab shown always stays on the bar, and the `+`
  and the arrow keep their place at its right end. *Tabs: Switch to Repository Tab…* in the
  palette lists every open tab, to find one by typing. A middle click on a tab closes it.
- **Submodule status in the sidebar**: orange circling arrows before a submodule
  with uncommitted changes inside (changed or untracked files, read in process on every refresh,
  following `submodule.<name>.ignore`), a green check when it is clean at the recorded commit, a ⚠
  when it is not checked out or the recorded commit is not fetched; `1↑`, `2↓` or `1↑ 2↓` for its
  commits ahead of and behind the commit this repository records. The changes inside are read
  after every git action, when the window comes back, and otherwise every 30 seconds (*Check
  submodules for changes every*, `ctrlgit.submodules.statusIntervalSeconds`); *Show submodule
  status* in *Settings → Submodules & Worktrees* turns it off. *Preferences: Submodules &
  Worktrees* in the palette opens that page.
- **A `⋮` menu button on submodule and worktree rows**, with the right click's entries.
- **Discard Submodule Changes…**: the submodule back at the recorded commit, its changed files
  restored (to the Recycle Bin first, as other discards) and its untracked files deleted when
  ticked, after a dialog that lists what goes and names commits left on no branch.
- **Edit Submodule…**: its URL (`git submodule set-url`), the branch it follows
  (`git submodule set-branch`) and its path (`git mv`), with Initialize, Update, Update from
  Remote, Discard, Open and Delete. **Update from Its Remote Branch** (`git submodule update
  --remote`) and **Delete This Submodule…** (`deinit` and `git rm`, its clone kept unless asked)
  in its menu.
- **Remove Worktree and Delete Branch…** and **…(Local & Remote)…** in a worktree's menu, and
  *Open This Worktree* / *Open in New Tab* / *Open in Background Tab*. The local branch goes with
  `git branch -d` only, and the remote one only when its commits are on another branch too,
  those someone else pushed there included, and with a lease on the commit last fetched
  (`git push --force-with-lease`): a branch someone pushed to since is refused, not deleted.
- *Git: Edit Submodule…*, *Git: Discard Submodule Changes…*, *Git: Delete Submodule…* and
  *Git: Remove Worktree…* in the command palette.
- **Refresh Git's View** (*Repository* menu, the note below, and *Git: Refresh Git's View of
  the Working Tree* in the palette): rewrites the index from the files without git's untracked
  cache and file system monitor (`git -c core.fsmonitor=false -c core.untrackedCache=false
  status`, allowed to write the index), so that `git status`, CtrlGit's and in a terminal, sees
  the files again when its caches missed changes. Your configuration is not changed.
- **Export Stash as Patch...** in the stash's menu in the sidebar and in the graph, and
  *Git: Export Latest Stash as Patch…* in the command palette.
- **Include untracked files** in the export of the working changes, on by default: new files are
  in the patch, never the ignored ones.
- **File in Use** (Windows): when a file Git must replace or delete is open in another program
  (Excel, Visual Studio, an antivirus scanning it), Git for Windows' "Should I try again?" now
  comes to CtrlGit (`GIT_ASK_YESNO`) instead of being answered no: close the file, then
  **Retry** (`Enter`) and the checkout, stash, reset or submodule update finishes whole.
  **Skip** (`Escape`) leaves that file as it is, as before; **Skip All** does so for every other
  file the same Git command finds in use, without asking again. The same dialog comes when an
  antivirus holds Git's own index while it is being written. Commands that run in the
  background never ask.

- **Edit: Find in the File Shown** in the command palette: the search of the diff, file,
  editor or merge tool on screen, as `Ctrl+F` opens it, with `Ctrl+F` beside it; said unavailable
  when no file is shown.

### Changed
- **A Settings gear in the title bar**, left of the panel toggles: it opens Settings and, lit
  while there, goes back out, as `Ctrl+,` does. It stays in its place in Settings, where the
  toggles beside it are hidden.
- **The zoom (`− 100% +`) moved to the status bar**, left of *Terminal*, leaving its room in the
  title bar to the repository and branch names.
- Worktree rows show a house for the main worktree and a tree for linked ones, the branch and,
  dimmed, the folder; submodule rows show their path and a stack icon.
- *Update Submodule* of one submodule follows *Recursive submodule updates* instead of always
  recursing.
- With git's file system monitor on, the refresh no longer times `git status` against its own
  read of the status: CtrlGit's git does not ask the monitor, so the refresh reads the status
  itself, as without the monitor (a sparse index still times both). On 100 000 files on Linux
  with git's daemon the refresh's status takes 58 ms instead of 40 ms, and a commit 73 ms
  instead of 54 ms; staging is unchanged.
- **CtrlGit no longer proposes git's file system monitor nor its untracked cache.** The note of
  a large repository and *Speed Up* propose the commit-graph and background maintenance only.
  CtrlGit doesn't use the monitor, and with it on, a change its daemon misses is invisible to the
  git run outside CtrlGit. Only `git status` uses the untracked cache, CtrlGit's status reads the
  files, measured on Windows it made `git status` no faster on 600 000 files, and when it falls
  behind the files `git status` outside CtrlGit lists a file that is gone and misses a new one.
  The palette's *Git: Turn On File System Monitor and Untracked Cache* is gone; no command of
  the palette turns either on. The **Untracked Cache** card of *Settings → Git & Identity →
  Large Repositories* still turns it on or off by hand, and says all this; the tooltip of
  *Large Repository Settings…* no longer lists them among the speed-ups.
- **Settings → Git & Identity → Large Repositories → File System Monitor** says whether the
  repository has it, its value and **where it is set** (the system, global, repository or
  worktree configuration, with the file: `git config --show-origin --show-scope`, read when the
  page opens), explains the system configuration (Git for Windows' installer writes it there),
  and says that CtrlGit doesn't use it. **Turn Off for This Repository** (and **Turn Off
  Globally** when it comes from the global or the system configuration) asks nothing; when the
  system configuration turns it on, `false` is written in the repository or the global
  configuration and the status bar says so (CtrlGit never writes the installation's file).
  **Turn On for This Repository…** and **Turn On Globally…** ask first, with what can go wrong
  and *Turn it on anyway?*; they are offered when the Git CtrlGit runs has the builtin daemon
  (`git version --build-options`, asked when the page opens), so on Linux too with a recent Git,
  rather than on Windows and macOS only.
- **Long lists of repositories, organizations and groups load faster** in the Clone, Init and
  Repository Management windows (GitHub, GitLab, Azure DevOps projects): their pages are asked
  several at a time, each group by one `curl` process with four requests at once, instead of one
  `curl` per page in turn. A GitLab group of 5 000 projects starts 11 processes instead of 51,
  and takes 4.2 s instead of 12.5 s from a server that answers a page in 200 ms (1.0 s instead
  of 2.3 s from one that answers at once); on a corporate Windows, where the antivirus makes
  every process start slow, the saving grows with it. The path of `curl` is looked up once
  instead of on every request.

### Fixed
- The bar of repository tabs no longer cuts its last tab in half nor pushes the `+` out of the
  window when the tabs don't fit.
- **A keychain that does not answer no longer keeps the window black for 5 seconds at
  startup** (on Linux with no Secret Service). The window opens at once and gets the tokens and
  the AI key a moment later; a setting saved meanwhile leaves the ones saved in the keychain as
  they are, and a token cleared in *Settings* meanwhile stays cleared. The status bar's note that the keychain did not answer now comes after the
  repository's refresh, instead of being replaced by "Repository refreshed" in the same second.
- **Edit clicked as a diff appeared could leave the keyboard outside the editor.** The editor
  took the keyboard only when the diff gave it a line or a scroll position, which it has once it
  is drawn: on a busy machine what was typed next went nowhere. *Edit* (in the diff, in the file
  view and in Compare) now always puts the keyboard in the editor it opens.
- **Opening *Cloud & Forge Integrations* without Git Credential Manager flagged an error.** Its
  check (`git credential-manager --version`) failing is its answer: the console still lists it,
  but the ⚠ beside *Git Console* no longer counts it.
- **The question of *Reset Defaults* was still waiting when Settings opened again.** Leaving
  Settings, with `Esc` or any other way, now cancels it.
- **Restoring a folder of a comparison with a renamed file counted it twice.** The menu said 3
  files and the confirmation 4: the confirmation now counts the rename once and names it
  `old → new`, as both its names are still restored.
- **A match on the first line of a diff, a file's view or the merge tool's A and B stayed under
  the find bar** in a narrow view. While the bar is open the text starts below it.
- **Dozens of spaces in the middle of some texts**: the *Deinitialize submodule* confirmation,
  three tooltips of the clone and the log line of a `git status` that disagrees with the files.
- **Pull requests turned off while their list was being read came back.** The answer that
  arrived after the switch filled the PULL REQUESTS list (and the *Pull Requests* dialog) it had
  just emptied. An answer read before the switch, or in a repository since left, is now dropped;
  turning pull requests off also closes the *Pull Requests* dialog.
- **A system keychain that never answers no longer leaves the pull requests waiting forever.**
  On Linux with no Secret Service, *Create Pull Request* stayed on "Reading the commits and the
  account…" and PULL REQUESTS never answered, waiting for the password saved in the keychain.
  Every call to the keychain now waits at most 5 seconds; after one with no answer CtrlGit goes
  on without the keychain until it closes, the status bar says so once and *Settings* says the
  tokens are kept for the session only.
- **A token given as the user name of a URL** (`https://ghp_…@github.com/…`) is shown as `***` in
  the Git Console, as a password already was, in the command and in what git printed (`git
  remote -v`, `git config`, an error naming the URL). Names such as `git@` stay.
- **A diff tool git is set to that is a batch file is refused on Windows** instead of started by
  git's shell, which does not quote for `cmd.exe`: with `difftool.<name>.cmd` or `.path` (or
  `mergetool.<name>.…`) on a `.cmd` or `.bat`, opening a file named `x&evil&.txt` ran the
  repository's `evil.bat`. The message says to choose the tool in *Settings → External Tools*,
  where CtrlGit starts it with the names quoted.
- **The `ctrlgit-no-hooks-*` folders no longer pile up in `%TEMP%`** on Windows (one per session
  that skipped hooks in a rebase, cherry-pick or revert): CtrlGit removes its own when it closes,
  and the empty ones of CtrlGit processes that have ended when it makes its own; never one of a
  process still running.
- **Discard of a submodule checked out at another commit did nothing.** `git restore` and `git
  checkout -- .` leave a submodule's commit as it is and exit without an error. Discard,
  *Discard all* of the unstaged list and *Discard all changes* now put it back at the commit this
  repository records (`git submodule update --checkout`), as git GUIs usually
  do. Never at the cost of its own work: a submodule with uncommitted changes, with
  commits on no branch (which only its reflog would keep) or with a merge, rebase, cherry-pick
  or revert in progress stays where it is, and the status bar says why while the rest is
  discarded; *Discard Submodule Changes…* shows what it holds and puts it back. The confirmation
  says first which submodules go back, which stay, and that a submodule does not go to the
  Recycle Bin.
- **Cancel during a checkout left the repository locked and its files half switched, saying only
  "Checkout cancelled".** Stopping git on Windows left its `index.lock`, so every later command
  that writes the index failed until CtrlGit offered, 30 s later, to remove a lock "another
  program may be using"; and the files git had already written for the other branch showed as
  thousands of changes on the branch you were on, which *Stage all* and a commit would have
  recorded. CtrlGit now removes the lock its own stopped git left at once: never one that was
  there before the command, nor one another program holds open (Windows), nor any after a git
  that removed its own on being asked to stop (Linux, macOS), and a submodule's only after a
  command that updates submodules. After a checkout, reset, pull, stash or other command stopped
  while it was updating the files, the status bar says how many files git had already changed,
  that they show as changes on that branch and that Discard puts them back (your changes
  listed before are not among them), naming the stash that holds your changes after a checkout with autostash,
  and, after a stash, that the stash was saved while the files were not all put back yet. After
  a checkout a **Checkout Cancelled** dialog offers **Put Back 'main'** (only the files git had
  written, as they were: a file that is not the other branch's version, such as one you saved
  while the checkout ran, is left as it is and named) or **Finish Checking Out 'other'** (those files put back, then the
  checkout again, which carries your own changes as any checkout does), or **Leave As Is**;
  never a forced checkout, which would throw your own changes away too.
- **With `submodule.recurse`, a checkout that could not update a submodule said to "use Discard
  on that file"**: it now names the submodule as one and says to use *Discard Submodule
  Changes* in its sidebar menu, which puts it at the branch's commit.
- **Delete Submodule did not warn about uncommitted work in a submodule set to `ignore = dirty`
  or `all`**, which the sidebar does not read, though `git submodule deinit -f` deletes it: the
  dialog now reads what the submodule holds from the files when it opens. *Discard Submodule
  Changes…* reads what it lists from the files too, as the list of changes does, rather than
  from `git status`, whose untracked cache can miss a file the discard then deletes.
- **With a sparse index, a file git's untracked cache missed came and went in the list.** With
  `index.sparse` CtrlGit times its own read of the status against `git status` and uses the
  faster; when git's untracked cache was out of date (a program had put a folder's modification
  time back: robocopy `/DCOPY:T`, an archive, `cp -a`), `git status` listed a file that was
  gone and hid the one there, *Stage* of it failed with "pathspec did not match" and *Discard*
  did nothing. Now whenever `git status` is timed CtrlGit reads the status itself just before
  and just after it: when those agree and git does not, git is not used in that repository until
  it agrees twice in a row, the list shows the files as they are, and a note above the graph
  says *Git's view of the working tree is out of date*, with *Refresh Git's View*.
- **A change git's file system monitor missed could be lost.** With `core.fsmonitor` on, git
  only looks at the files its monitor reports changed; when the monitor missed an edit (seen in a
  submodule on Windows), CtrlGit showed the file modified, but *Stage* did nothing and said
  nothing, the commit left the file out, *Discard* and *Stash* found no change, a discard with
  *Move discarded files to the Trash* on threw the edit away without putting it in the bin,
  switching to a branch that changes the file, *Start Bisect* and *Update Submodules* (also after
  a checkout) replaced the edit, *Remove Worktree* removed the worktree holding it and *Delete
  Submodule* (`git submodule deinit`) cleared it. CtrlGit now runs every git command with the
  monitor off (`-c core.fsmonitor=false`), `git status` and commit included, and git looks at the
  files themselves: these actions see the change, or refuse as for any uncommitted change. Your
  configuration stays as it is and git in a terminal keeps using the monitor; after a CtrlGit
  action that writes the index, its first `git status` checks every file once.
- **Stage, Unstage and Discard said "Staged", "Unstaged" or "Discarded" whatever git did.**
  git can exit without an error and leave a file as it was. The list read right after the action
  is now compared with what it should have done, with no git command of its own, and a file still
  listed is named in the status bar instead (*Not discarded: …*, in red). A submodule still at
  another commit after a discard is said as such, with *Discard Submodule Changes…* to put it
  back. A folder that is a Git repository of its own (`nested/`)
  is never deleted: the confirmation says so first, Discard of it is refused before git runs,
  saying why, and *Discard all* discards the rest and names it; delete it from the file manager
  if you mean to.
- **Exporting a stash as a patch** wrote the commit the stash was made on instead: `git
  format-patch` skips merges, and a stash is one. A stash is now exported as its changes,
  untracked files included, and a merge commit as its changes against its first parent, the
  dialog saying both are plain diffs to apply to a working copy.
- **Applying a patch with the 3-way fallback** (the default) failed with "does not match index"
  on any file with unstaged changes, and staged what it applied. The patch is applied as it is
  first, the 3-way merge only when that fails: it then says to stage or stash the file, and a
  merge that leaves conflicts is reported applied with them to resolve. *Test Patch
  Cleanliness* checks with the dialog's choices (it ignored the 3-way fallback and *Apply as
  Commit*) and no longer runs git on the window's thread.
- **A patch exported with `diff.noprefix`, `diff.mnemonicPrefix`, `color.ui=always`,
  `diff.relative`, `diff.external`, `format.coverLetter` or `format.attach` set** did not apply:
  every patch is now written with git's own prefixes, without colors or external programs.
- **Exporting the working changes of a repository without commits** left out every staged file;
  with nothing to export, an empty file was written instead of saying so.
- **Apply as Commit with a plain diff** (a stash, the working changes) only said "Patch format
  detection failed": it is refused before git runs, saying to apply it to the working copy.
  With changes staged, `git am` died with "Dirty index" and left an am in progress to abort: it
  is refused before git starts, naming the staged files.
- A relative patch path was read from where CtrlGit was started instead of the repository, and
  a commit subject of hundreds of characters gave a file name too long to save.
- The file and folder icons by type were missing everywhere on a system with a Nerd Font
  installed (Omarchy and many Linux and terminal setups): the font's own icons took their place
  and the rows showed none.
- **A checkout with a file in use said "Checked out" when git had done only half of it.** On
  Windows a file another program holds open (Excel, Visual Studio, an antivirus) cannot be
  replaced, and git, when nobody answers its "try again?" (*Skip* in the new *File in Use*
  dialog, or Linux and macOS with a read-only folder), switches the branch and leaves that file
  as it was: the changes list then showed a modification that undoes the branch, which
  *Stage all* and a commit would have committed. Every checkout CtrlGit runs (a branch, a remote
  branch, a commit or tag, *Create Branch Here...*, *Reset Local to Here*, Undo and Redo of a
  checkout, a pull request, each step of a bisect) now says so as an error that names the files:
  "Switched to 'other', but 'dir/b.txt' could not be updated: another program may have it open.
  Close it, then use Discard on that file to bring the branch's version." *Reset Local to Here*
  stops before moving the branch, and the submodules still follow the commit checked out when
  *Update submodules after checkout* is on, the message staying. `git submodule update` does the
  same inside a submodule, and *Update Submodule*, *Update All Submodules*, the update after a
  checkout, *Update from Remote*, *Discard Submodule Changes* and *Use this version* on a
  submodule conflict now say "Checked out submodule 'lib', but 'dir/b.txt' in it could not be
  updated: ... Close it, then open submodule 'lib' and use Discard on that file" ("in one of
  them" when several submodules were updated). With `submodule.recurse` set, a checkout names
  the submodule it could not update instead of a file inside it.
- **A stash that git saved but could not clean the files of was reported as failed**, so trying
  again stashed the changes twice. It now says "The stash was saved, but git could not clean
  'dir/b.txt' (in use by another program): your changes are both in the stash and in the
  files." The same goes for the stash a checkout with autostash makes.

## [0.23.0] - 2026-11-19

### Added
- *Git: Open Comparison in Diff Tool (Folder Diff)*, *File: Edit File Shown in CtrlGit* and
  *File: Open File Shown in External Editor* in the command palette.
- **File and folder icons by type**, from Material Icon Theme: Rust,
  Python, TypeScript, `Cargo.toml`, `package.json`, `Dockerfile`, `README.md`, `.gitignore`…
  (195 file icons, picked by the file's exact name, then its longest extension) and folders by
  name (`src`, `tests`, `docs`, `.github`, `node_modules`, `target`, `build`, `assets`… 92 kinds),
  open and closed. They show in every tree and list of files: **Files**, the working changes,
  a commit's or a stash's files, Compare, blame, the conflicts of a merge or a rebase, and the
  palette's file search; the lists of paths now show the file's icon between its status and its
  path. A light theme gets the light variants. *Settings → Appearance → Material file and folder
  icons* (`ctrlgit.ui.materialFileIcons`, on by default) or *Preferences: Toggle Material File and
  Folder Icons* goes back to the single file icon colored by extension and the single folder.
- **Markdown preview.** A `.md` file opened from **Files**, from a commit's or the working
  changes' file menu (*Open Markdown Preview*), or from the eye in the header of its diff, reads
  as a page: the *Preview / Source* switch in its header, `Ctrl+Shift+V` and *View: Toggle
  Markdown Preview* flip it, and the choice is kept for the next Markdown file. Drawn by CtrlGit
  in the theme's colours (read with `pulldown-cmark`): headings, lists and task lists, tables,
  quotes and GitHub's alerts (`> [!NOTE]`), footnotes, code blocks in their syntax colours with
  *Copy*, the repository's images (at most 20 MB, shown at most 2048 pixels wide); raw HTML is
  shown as text and remote images as their alt text, never fetched. Its text can be selected
  and copied. A relative link (`docs/X.md`, `../README.md#section`, `#section`) opens the file
  at the same revision being read — a file of a commit opens as that commit has it, read-only,
  named *at abc1234* in the header — at its heading; `Alt+←` or the mouse's back button goes
  back along the links. `http`, `https` and `mailto` links open in the browser; any other
  scheme (`file:`, `javascript:`, `ms-msdt:`…) is not opened and the link's tooltip and the
  status bar say why; a link to a file the revision doesn't have says so. Long documents are
  read in the background and only what is on screen is laid out.
- **Mermaid diagrams in the Markdown preview**: a ```` ```mermaid ```` block (flowchart,
  sequence, class, state, ER, Gantt, pie, git graph, journey, timeline) is drawn in the theme's
  colours by `merman`, a Rust port of Mermaid (no browser, Node or `mmdc`), in the background
  with a time limit. One that can't be drawn stays its code, with the reason. *Settings → Diff &
  Blame → Draw Mermaid diagrams* (`ctrlgit.markdown.mermaidDiagrams`, on by default) is the
  default; the preview's header and *View: Toggle Mermaid Diagrams in the Markdown Preview*
  switch them for the session. *Preferences: Diff, Blame and Markdown Preview* opens the page.
- **Open in Diff Tool.** A changed file, a file of a commit, a stash, several commits or
  Compare opens in an external diff tool through `git difftool`, from its right-click menu or
  *Git: Open File in Diff Tool*; a whole commit opens as two folders (`--dir-diff`) from the
  commit's menu or *Git: Open Commit in Diff Tool (Folder Diff)*. The tool is git's own
  (`diff.tool`, else `merge.tool`, with `difftool.<name>.cmd`) unless one is chosen in Settings
  (`ctrlgit.diffTool.command`, with `$LOCAL` and `$REMOTE`); a terminal tool such as `vimdiff`
  is refused with the reason, and the entries say why when no tool is found.
- **Settings → External Tools**: the external editor, diff tool and merge tool on one page, each
  with its presets marked ✓ when installed, its command and what it will run. Moved from
  *General*; *Preferences: External Tools* opens it.
- **Pull requests can be turned off, or read only when asked** (*Settings → Cloud & Forge
  Integrations → Pull Requests, Merge Requests & CI*, for every repository): off, their section
  and commands are gone and no request is sent for them (`ctrlgit.forge.pullRequests`); *Load
  the list automatically* off, the section reads them only from its ↻, *Load Pull Requests* or
  the palette (`ctrlgit.forge.pullRequestsAutoLoad`). *View: Toggle Pull Requests and Merge
  Requests* and *View: Toggle Automatic Loading of Pull Requests* in the palette.
- **The AI can be turned off, as a whole or per feature**, at the top of *Settings → AI
  Assistant*: *Use AI*, *AI commit messages*, *Auto-resolve conflicts with AI* (off, its button
  is gone and its palette command says why), and *Ask before sending*. *Preferences: Toggle AI
  Features* and *Preferences: Toggle Ask Before Sending to AI* in the palette.
- **The Repositories view acts on each repository.** A click opens it in a new tab (a
  repository already in a tab opens there); a middle click adds its tab behind the current one
  and stays in the view. The row shows its `…` and ✕ only under the pointer. A right click on its row, or its `…`, opens its menu: *Open*,
  *Open in New Tab*, *Open in Background Tab*, *Move to Category* (with *New Category…*),
  *Reveal in File Manager*, *Open in Terminal*, *Open in <editor>* (greyed out with the reason
  when the editor isn't found), *Copy Path*, *Remove from CtrlGit*. A repository dragged onto
  another category, its header or any of its rows, moves there, and the status bar says so; a
  closed category stays closed. In the palette: *File: Open Recent Repository in This Tab…*,
  *Tabs: Open Recent Repository in Background Tab…*, *File: Move Repository to Category…*,
  *View: Toggle Repositories View*.
- **A `+` in the PULL REQUESTS header opens *Create Pull Request*** (*Merge Request* on GitLab)
  for the branch checked out; on a detached HEAD it is greyed out and says why.
- **HTML in the Markdown preview, as GitHub draws it.** The header most READMEs open with —
  `<p align="center"><img src="logo.png" width="200"></p>`, `<h1 align="center">`, `<a href>`,
  `<br>`, `<b>`, `<kbd>`, `<sub>`, `<picture>` — shows its images at the size it asks for, its
  titles, links and text, centered where it says; a `<div align="center">` also centers the
  Markdown inside it, and comments are left out. It was shown as its source. Any other HTML (a
  `<table>`, a `<details>`) is still shown as its text, and none is ever run.

### Changed
- **The ✕ of the repository open in the Repositories view closes its tab too**, asking first when
  it holds work not saved; the last one goes back to the first screen. Its tab stayed open but
  was no longer reopened at the next start.
- ***Sign every commit* in *Settings → Git & Identity* takes effect when switched**, as the other
  switches: it writes `commit.gpgSign` in the repository open (globally with none open). The
  *Apply Signing* buttons still write it with the format and the key.
- **The AI asks before every request, commit messages included.** With *Ask before sending* (on
  by default) *AI Generate* first shows what goes and to whom, as *Auto-resolve with AI* did;
  turned off, both send at once unless the text may hold a password or a key.
- **The external merge tool opens from a conflicted file's menu and the palette** (*Open in
  Meld*, …, and *Git: Open Conflict in External Merge Tool*), not only from the merge editor's
  toolbar. The menu entry that opened CtrlGit's own merge editor, *Open in merge tool*, is now
  *Open in Merge Editor*, and *Reopen conflict in merge tool* is *Reopen Conflict in Merge
  Editor*.
- **The PULL REQUESTS header refreshes with ↻**, no longer with a `+` that read as *Create*.
  While the list was not read (*Load the list automatically* off) it shows no count.
- **A commit's menu has *Open Commit in Diff Tool* under *View Diff in Stage***, and its two
  *Export Commit as …* entries in one *Export Commit* submenu (*As Patch…*, *As Archive…*), so
  the menu still fits a laptop's window.
- **Settings looks for the tools on a thread of its own**: the editor's page looked its program
  up on every frame it was drawn, and the merge tool's presets when Settings opened.
- **A file's menu names both editors.** *Open in Editor*, which opened CtrlGit's own editor, is
  now *Edit in CtrlGit*, and next to it *Open in VS Code* opens the file in the external editor
  of *Settings → External Tools*, named as its maker names it (VS Code, Cursor,
  Zed, Sublime Text, IntelliJ IDEA, or the program's name); greyed out, with the reason, when
  that editor isn't found. In the working changes, a commit's or a stash's files, **Files**,
  the conflicted files and Compare (whose *Edit File* is now *Edit in CtrlGit* too).
- **The repository opens in the external editor from *Repository → Open Repository in VS Code***
  (with the editor's name), the toolbar's *Editor* and the palette, no longer from a button of
  the status bar.
- **The Repositories view of the sidebar has its back arrow left of the title and no `+`**:
  *Add Repo*, under the title, adds a repository. The view of a repository keeps its `+`.
- **Switches and check boxes in the theme's colours.** The options of *Settings* (and of the
  *Preferences* window), which apply as soon as they are flipped, are now sliding switches.
  The options of what a button does next keep a check box, redrawn in the theme's colours with
  the keyboard focus shown: *Amend*, *Sign-off*, *Sign* and *Push* by the commit message, the
  options of the dialogs (clone, new repository, tag, stash, patch, delete branches, pull
  request, worktree), the columns of the graph, *First-Parent History* in *View* and the items
  ticked in a list. Both are named for screen readers and toggle with `Space` or `Enter`.
- **The edit mode looks like the file it replaces and keeps its place.** The editor of a file
  (its pencil, *Edit in CtrlGit*, the pencil of a diff, Compare's edit mode) opens scrolled as
  the view was (the same line at the top, as far sideways) and has the view's line numbers,
  margins, row height, overview ruler and slide bar; going back, the view shows the line the
  editor had at its top, and its caret. It opened at its own last place, or at the top of the
  file, with denser rows, a gutter that scrolled away sideways and scroll bars of its own.
- An image in the Markdown preview is shown at its own size, as a browser shows it, whatever the
  screen's scaling: on a 150 % screen a 512-pixel logo took two thirds of its room. An SVG is
  drawn at the screen's density, sharp. A tall image is no longer cut to 640 points high: it is
  as wide as the page allows, like a long graph on GitHub, so its text stays readable.

### Fixed
- **Azure DevOps' default pull request template stays offered beside the target branch's.** With
  `.azuredevops/pull_request_template/branches/main.md`, *Create Pull Request* into `main`
  starts from it, as Azure DevOps does, and `.azuredevops/pull_request_template.md` comes right
  after it in *Template*, where it had vanished. The template's tooltip says where it comes
  from (*For pull requests into main, from …*).
- **A dialog opened while a background read runs is no longer replaced by the read's own.**
  *Edit Commit Message…*, a merge's parent, a restore's question, Git LFS locks, a tag's details,
  a refused push and the rest of the dialogs opened by an answer wait for the dialog on screen
  and come once it is answered, one after the other, instead of taking its place with what was
  typed in it.
- **`Esc` in a dialog opened over Settings closes the dialog**, not Settings behind it.
- **Two categories can no longer have the same name.** Renaming or creating one with the name of
  another (whatever its case and spaces) is refused in the row, which says so and stays open;
  every action reached the first of the two.
- **The headers of the categories scrolled out of the Repositories list stay in it**: they were
  drawn, and clicked, over the filter field and the status bar.
- ***Create Pull Request* keeps its buttons on the screen with a long refusal of the server**, at
  the smallest window and a 125% zoom: the status under the description scrolls.
- **The errors of PULL REQUESTS say the right remedy.** *Run 'gh auth login'* only when CtrlGit
  has no token for the server and the server refused to answer without one; with a token, or on
  a server error, the server's own answer. The error, the hint and *Retry* are each on a row of
  their own: they were drawn over each other.
- **Find in the editor searches the text as it is written**: a space no longer finds the columns
  of a tab, and `\t` with *Regular expression* finds the tabs. A match is shown where it is
  drawn, as before.
- **The editor's find bar no longer covers the match it stops on** in a small window: while it
  is open the text gets room above its first line, and a match is shown below
  the bar. The diff, blame and merge views show a match below their bar too.
- **The editor's find bar never says "2 of 1"** after an edit made with it open: the count
  follows the text, and the caret stays where it is.
- **Turning the AI off stops a conflict resolution under way**: the requests not sent yet stay on
  the machine, and the one under way is let go. A confirmation answered after the AI was turned
  off sends nothing, for commit messages too.
- **The external merge tool closing on one file no longer frees the merge editor of another**,
  whose own tool still runs.
- ***Show History of Selected Lines* works in the diff of a file's history.** The entry was
  offered and did nothing, and *File: Show History of Selected Lines* in the palette asked to
  select lines; the lines are now those of the commit selected in the history.
- **A commit selected deep in the graph stays selected when new commits arrive on top.** A pull
  or a commit made in a terminal pushed it past the commits loaded, and the selection jumped to
  another commit; and a selected commit whose branch was deleted stayed selected instead of
  giving the selection to the row in its place.
- **The graph is faster deep in a long history**: a row painted every open branch line, also
  those past the right edge of the graph column (500–700 on the Linux kernel).
- ***Edit commit message...* and *Interactive rebase from here...* are offered only for commits
  of the checked-out branch**, also far down a long history, where they were offered for any
  commit and then refused.
- **Coming back to a repository keeps what was selected in its graph**, with its details, as
  it keeps where the graph was scrolled; the selection was lost at each switch.
- **Selecting a commit that changes thousands of files no longer stutters**: its files are laid
  out as a tree where they are read, not on the frame they arrive.
- **A repository's settings can no longer run a command through a push or the diff tool.** A
  remote a push goes to (`remote.pushDefault`, `branch.<name>.pushRemote`) named like an option
  (`--receive-pack=<command>`) is refused, and a `diff.tool` or `merge.tool` that names a path
  instead of a tool (git sources that file) too; both are listed in *Trust This Repository?*.
- **An SVG in a README or in a commit's files no longer reads other files.** An image it names
  in an `<image href>` is left out, as on GitHub; on Windows such a path could reach a network
  share with your credentials.
- **A token never goes to a server in clear text unless you set it up so.** A remote written
  `https://<server>:8080/…` is read on https (the port alone made it http), and the tokens of
  the environment and of the GitHub CLI go only to https servers.
- ***Open in <editor>* in a file's menu opens the file.** The editor was started in the file as
  if it were a folder, and never ran ("Not a directory").
- **A wide Mermaid diagram or SVG no longer closes CtrlGit.** A chain of 80 nodes, or an SVG
  that declares 20 000 pixels, became a texture wider than the GPU takes, which stops the app:
  both are now drawn within the GPU's limits (an SVG's declared size could also ask for gigabytes).
- **Saving in the editor no longer undoes what another program wrote.** The editor and the file's
  view never read the file again: a formatter's or a pull's change was shown old and written over
  by the next save. A clean editor and the view now follow the file at each refresh, and a save
  over a file changed since it was read asks first (*Overwrite*, *Reload from Disk*).
- **Ctrl+Z no longer brings back the text of another repository's file or commit message.** The
  editor of a path, and the commit message box, kept their undo history across repositories.
- **A file with mixed line endings keeps them when saved**, line by line, instead of becoming all
  `\r\n`, and a byte order mark stays at the start of the file when typing there.
- **A right-click menu no longer acts on another branch, commit or file when the list moves.** A
  menu open on a branch of the sidebar, a commit of the graph, a changed file or any other row
  stayed with the row's place: when a refresh or a fetch added a row above, *Checkout*, *Merge*,
  *Create Branch Here…*, *Stage File* or *Discard Changes…* acted on the row now there. Every
  menu now stays with what it was opened on, and closes when that is gone.
- **End, Page Down and ↓ near the end of the commits loaded select the commit they go to**, as
  elsewhere in the graph: they scrolled and left the selection where it was.
- **A restore no longer deletes work without asking.** *Restore This Version* of a file where
  the working tree has a folder of that name, with files in it, now asks and puts them in the
  bin first (they were deleted for good), and a file ignored through its folder (`secrets/`) is
  asked about like one ignored by its name.
- **Discard all with the bin on leaves the ignored files of a new folder**, as `git clean -fd`
  does: a `.env` or a `node_modules/` inside an untracked folder went to the bin with it.
- ***Discard All Changes* during a merge, a cherry-pick or a revert says that it ends it**, on
  its button too, and always asks: git forgets the operation with the reset.
- **A sparse checkout's files are no longer listed under *Locally Ignored Files***, where
  *Restore all* turned them into deleted files: git marks them `skip-worktree` itself.
- **The graph no longer covers the inspector when files are locally ignored.** The heading of
  *Locally Ignored Files* asked for more than the panel's width, which pushed the panel's edge
  under the graph and its *Restore all* button off the window. A long path in that list now
  stops before its button, shown whole on hover.
- **Thousands of locally ignored files no longer slow down every frame**: *Locally Ignored Files*
  in the inspector drew all its rows on each frame (a monorepo can mark 100 000 files
  skip-worktree); only the rows in view are drawn now.
- **Staging, discarding and the other actions that leave the history as it is refresh faster**:
  the refresh after them read the graph's first 1 000 commits again, and the 2 000 read past
  them to see where a page may be cut. It now keeps them while the branches, tags, stashes and
  HEAD stay the same: 36–42 ms instead of 53–56 ms on a history of 30 000 commits with 5 000
  changed files. File and folder icons are drawn with the text, which takes 0.1 ms off a frame of
  the conflicts' lists.
- **Back on a repository, the graph shows the commit that was at its top**, however far it had
  been scrolled: past the commits loaded at first it went back to the end of them. As many
  commits as were loaded are read again in the background, and the same commit comes back at
  the top even when new commits or the row of uncommitted changes arrived meanwhile.
- **The graph no longer moves when the selected commit or stash goes away.** Dropping a stash
  (or several), resetting a commit away or deleting the branch or tag that alone held it
  selects the row that took its place, as a file manager does after a deletion, or nothing when
  there is none; it jumped to the uncommitted changes or to `HEAD` at the top. A commit reworded,
  amended or rebased stays selected in its new version. Applying or popping a stash, and
  committing or stashing every change, still select the changes (or `HEAD`) but leave the graph
  where it is. The row of uncommitted changes coming or going keeps the commits in place on
  screen, unless the graph is at its top.
- **The code of Compare's diffs can be selected and copied**, as in the diff view: drag, double
  click (a word), triple click (a line), the line numbers (whole lines), `Shift` + click,
  `Ctrl+A` (the whole diff under the pointer, else the one with the selection), `Ctrl+C` and
  *Copy* in the right-click menu, without line numbers or `+`/`-` signs. A selection stays in
  one file's diff; `Esc` drops it.
- **Ctrl+F finds in a file being edited.** In the edit mode (the pencil of a diff, a file opened
  from **Files**, Compare's edit mode) Ctrl+F did nothing visible. It now shows the find bar of
  the views (*Match Case*, *Match Whole Word*, *Use Regular Expression*, previous and next,
  *Find in Selection*, `Esc` closes it): the match stepped to is selected in the text and
  scrolled into view, every match is highlighted on its line and marked in a ruler at the right
  of the text, and the other occurrences of the selected text are highlighted too. The matches
  are found again only when the query or the text changes.
- **The row that names a new category keeps its buttons in the sidebar.** Its ✕ ran past the
  sidebar's edge and was cut; the field now takes the width the two buttons leave (also when
  renaming a category).
- **A category's `…` opens its menu with a left click**, not only with a right one; a right
  click on the category's row opens it too.
- **A very tall Git Console no longer pushes the sidebar out of the window.** Made tall in a
  big window, it stayed as tall in a smaller one and left the sidebar less room than its header,
  buttons and filter: the Repositories view drew its list over them. The console now leaves the
  panels above it at least 260 px (above its own minimum of 140 px), and shrinks with the
  window.
- **A click on a remote's row in the sidebar (`origin`) opens and closes it**, as on a branch
  folder or a section header; only its arrow did. A click on its eye still only hides its
  branches.
- **The graph of a very long history no longer takes gigabytes of memory.** Each row's lanes
  were kept whole, one line per branch open at that point, and a history with hundreds of
  branches open at once (the Linux kernel) held about 10.8 GB for 300 000 commits. They are
  now kept compact and the rows on screen rebuilt from them, drawn exactly as before: 0.5 GB.
  Laying the lanes out is faster too: the slowest frame while loading 300 000 kernel commits
  went from 5.4 s to 4.0 s.
- **The window no longer freezes when a long history is read again.** After a commit, a fetch
  or a checkout, or when scrolling reaches a commit dated before a parent already shown, every
  row of the graph was laid out again on the UI thread: 4 s for 300 000 Linux kernel commits.
  The rows are now laid out where they are read, in the background, and the graph keeps
  showing the previous rows until the new ones are ready, drawn exactly as before: the slowest
  frame while loading 300 000 kernel commits went from 4.1 s to 0.3 s.
- **Scrolling to the end of a long history no longer stutters.** With a commit selected, each
  page of 500 commits loaded while scrolling had the details panel walk the whole loaded history
  again to tell whether that commit is on the checked-out branch: frames of 100-280 ms past
  120 000 Linux kernel commits. The answer is now kept when commits are only appended, and each
  page's lanes are laid out in the background with the commits, drawn exactly as before. Loading
  300 000 kernel commits went from 209 frames of 100 ms or more (28.6 s in all) to 5, the ones
  where the history is read again whole, and from 89 s to 44 s.
- **Reading a long history again no longer stutters either, and neither does the graph search
  while commits load.** When scrolling reaches a commit dated before a parent already shown,
  the history is read again whole; showing it froze the window for up to 270 ms on 285 000
  Linux kernel commits, to free the previous rows and to find again whether the selected
  commit is on the checked-out branch. Both now happen in the background, with the same
  result. With the graph search open, each page of commits loaded searched every loaded commit
  again (up to 100 ms a page); now only the new ones are searched, with the same matches.
- **Loading a long history no longer stutters when the selected commit is off the checked-out
  branch.** When it could not yet tell whether that commit is on the checked-out branch (a
  graph search's first hit often is not), the details panel walked the whole loaded history
  again for every page of 500 commits loaded: 85-155 ms a page past 190 000 Linux kernel
  commits. It now goes on from where the previous page left it, over the new commits only,
  with the same answer. Loading 300 000 kernel commits with the graph search open went from
  174-190 frames of 100 ms or more (about 25 s in all) to none, and from 90 s to 45 s.
- **Menus and the arrow keys no longer stutter deep in a long history.** A commit's context
  menu in the graph, the branch menus and the branch drop menu asked on every frame they were
  open whether commits are in each other's history, walking the whole loaded history each time:
  about 175 ms a frame with a commit's menu open 240 000 commits deep in the Linux kernel.
  Selecting a commit there walked it again for the details panel, about 55 ms a commit with
  the arrow keys. The graph now keeps these answers for the commits loaded, and finds the
  commits in the checked-out branch's history once, in the background with the history, so
  each is a lookup: the menu's frames take 6 ms and each arrow key 9 ms, with the same entries
  and details as before.
- **Scrolling to the end of a very long history no longer stops to read all of it again.** A
  commit dated before its parent (a wrong clock, a rebase; 396 pairs in the first 800 000 commits
  of the Linux kernel) that fell in the page after its parent's made the graph read the whole
  loaded history again: 13 times in the first 650 000 commits, from 1 s at 26 000 rows to 16 s at
  623 000, 104 s of the 135 s the loading took. A page now takes in the commit together with its
  parent, a few rows more than the 500 asked for (the walk reads 2 000 to 10 000 commits ahead to
  see it, more the more rows are loaded), with the same rows and order as before. Loading 700 000
  kernel commits went from 261-267 s to 54-55 s, with the same memory and no frame of 100 ms or
  more; opening the first 1 000 rows takes 263-282 ms (198-310 ms before). A commit further from
  its parent than that still reads the history again, 3 times in 800 000 commits.
- **A file's history in a partial clone keeps CtrlGit's credentials.** *File History* follows
  renames, which reads the files' contents, and a partial clone fetches them from the remote:
  the history passed one of its git settings in a way that replaced the credential helper
  CtrlGit gives git (and any `GIT_CONFIG_*` entries of your environment), so a remote that asks
  for a password got none. As *Search Code* and *Line History* already did, the setting now goes
  on git's command line.
- **An SVG's text is drawn.** An SVG in the Markdown preview, in **Files**, in Compare or in the
  Image Diff Viewer showed its shapes without any of its text: a Graphviz graph in a README had
  its nodes and no label. The text is drawn with the interface's fonts, which stand for any
  font the SVG names.
- A large image fitted to the Markdown preview or to the Image Diff Viewer is drawn smooth: its
  thin lines and small text came out jagged once shrunk to half its size or less.
- The graph filtered by a search (the funnel button of Ctrl+F) draws the commits it found as
  dots in one column, with no lines between them. It drew a line from each commit down to its
  parent, which is rarely among the commits found, so every row opened a lane of its own that
  stayed open to the bottom: a widening staircase of parallel branches that did not exist.

## [0.22.0] - 2026-11-16

### Added
- **`amend!` commits in the rebase**: *Autosquash* puts an `amend!` commit (`git commit
  --fixup=amend:`) after the commit it names as **Fixup -C**, as git does: its changes melded and
  its message taken without the `amend! ...` line. The rebase editor has *Fixup -C* for any
  commit too (key `C`).
- **Restore from Compare, a file or a whole folder**: in Compare's file list, *Restore as in
  '<side>'* brings a file back as either side of the comparison has it (removed if that side
  lacks it, a renamed file under that side's name), and *Restore Folder as in '<side>'* every
  file of the comparison in a folder, after a confirmation, in a few git commands whatever their
  number. The files end up staged.
- **Create pull requests in the app** (GitHub and GitHub Enterprise, GitLab and GitLab
  Self-Managed, Bitbucket Cloud and Data Center, Azure DevOps and Azure DevOps Server).
  *Create Pull Request…* in a branch's menu, on dropping a branch on another and in the command
  palette opens a window (*Create Merge Request* on GitLab) with the branch it goes into,
  searched by name, a title and a description proposed from the commits (one commit: its subject
  and body; several: the branch's name and their subjects) or from the repository's template
  (GitHub's, GitLab's with its variables, Azure DevOps', Bitbucket Cloud's), *Draft*, and the
  account of Settings through the service's REST API. A branch the server lacks, or whose
  commits it lacks, is pushed first (*Publish and Create*, `-u` when it has no upstream); a
  pull request already open for the same branches is shown instead of an error. What stops it
  is said when the window opens: no account (**Add Account…**), a GitLab token without `api`,
  a fork on Azure DevOps, nothing to propose. Once created: its link, **Open in Browser**, and
  the PULL REQUESTS section read again. **Open on Web** still opens the service's page.
- **Bitbucket pull requests** (Bitbucket Cloud and Bitbucket Data Center). A repository on
  bitbucket.org, or on a Data Center server (its `…/scm/<project>/<repo>` clone URLs, SSH on port
  7999), lists its pull requests in the sidebar and in the *Pull Requests* dialog, in every state
  (open, merged, declined), the most recently updated first, page by page up to 100, with the
  account of Settings (an API token with its email, Git Credential Manager, or a Data Center HTTP
  access token); a public repository without one. A double click checks one out: on Data Center
  from `refs/pull-requests/<n>/from` into `pr-<n>`, moved forward later, never reset; on Bitbucket
  Cloud, which keeps no ref for a pull request, its source branch tracking the remote one, or from
  the fork it comes from into `pr-<n>`. *Create Pull Request…* creates it in the app; its *Open on Web*
  opens Bitbucket's own page (`/pull-requests/new` on Cloud, the server's create page on Data
  Center). Without an account
  for the server, the PULL REQUESTS section says what is missing, with **Add Account…**.
- **CI status of Bitbucket** (Cloud and Data Center): the ✓ / ✗ / ● / ○ marks of the commits,
  branches and pull requests come from Bitbucket Cloud's commit statuses (Bitbucket Pipelines
  among them) and Data Center's build statuses (Bamboo, Jenkins and any CI that reports to the
  server), read with the account the pull requests use. A build stopped by hand (Cloud's
  *Stopped*, Data Center's *Cancelled*) counts as failed, as a cancelled run on GitHub or
  GitLab does; Data Center's *Unknown* as neutral. A click on a mark opens the failed pipeline on
  bitbucket.org, or the commit's page on the server for a build that ran elsewhere. Without a
  token, at most 50 commits an hour are read on Bitbucket Cloud (it allows 60 requests).
- **Company servers recognized from your accounts.** A remote on the host of a server in
  *Settings → Cloud & Forge Integrations → Self-hosted servers* is on that server's service,
  whatever its name says: a GitHub Enterprise, GitLab Self-Managed, Bitbucket Data Center or
  Azure DevOps Server at `git.example.com` now has its pull requests and CI status, over HTTPS
  and SSH, with the server's own address and path for its API.
  The account wins over the name (`github.example.com` set up as GitLab is GitLab); two services
  on one machine are told apart by the HTTPS port.
- **CI status on commits, branches and pull requests** (GitHub, GitLab, Bitbucket, Azure DevOps). A ✓ / ✗ /
  ● / ○ beside the commits of the graph a branch or HEAD points at, the pushed branches of the
  sidebar and every pull request (sidebar and dialog), read from GitHub's check runs and commit
  statuses, GitLab's pipelines and Azure DevOps' commit statuses with the tokens the pull
  requests use (and the GitHub CLI's). The tooltip lists the checks; a click opens the failed
  check's page on the server. Read off the window's thread, only for what is on screen, a few at
  a time; a finished status is kept, a running one read again after a growing pause, at most
  25 commits an hour on GitHub without a token, and a rate limit or a private repository
  without an account stops the reads and says so with **Add Account…**. *Git: Refresh CI
  Status*, *View: Toggle CI Status of Commits and Pull Requests*, and **CI Status**
  (`ctrlgit.forge.ciStatus`) in Settings → Cloud & Forge Integrations.
- **Very large repositories: partial, sparse and shallow clones, and the folders of a sparse
  checkout.** The Clone tab clones *Without file contents* (`--filter=blob:none`) or *Commits
  only* (`--filter=tree:0`), with a sparse checkout (`--sparse`) and a shallow history
  (`--depth`, *One branch*). The new **Sparse Checkout** window (*Repository → Sparse
  Checkout…*, the palette, the Files tab, Settings) chooses the folders from the tree of `HEAD`
  and applies them in cone mode (`git sparse-checkout set --cone`), or turns it off; it opens
  by itself after a sparse clone. *Fetch Full History* (`git fetch --unshallow`) completes a
  shallow clone. In a sparse checkout the Files tab and Quick Open list the files on disk, and
  status and diffs stay git's, with or without a sparse index.
- **Git's speed-ups for large repositories.** A large repository without a commit-graph,
  background maintenance, the file system monitor or the untracked cache gets one note above
  the graph, *Speed Up* or *Dismiss*; a new *Large Repositories* section of *Settings → Git & Identity* shows what it
  has and turns each on or off, naming the git keys (`git commit-graph write --reachable
  --changed-paths`, `git maintenance start` / `unregister`, `core.fsmonitor`,
  `core.untrackedCache`, for the repository or globally). What you configured is never
  proposed again. Palette: *Git: Write Commit-Graph*, *Git: Start Background Maintenance*, *Git:
  Turn On File System Monitor and Untracked Cache*, *Preferences: Large Repositories*.
- **Restore a file as a commit or a branch has it.** *Restore This Version* and *Restore Version
  Before This Commit* (*Remove File, as Before This Commit* for a file the commit added) in the
  menu of a commit's files, *Restore This Version* in a file's History, *Take File from
  Branch…* in the menus of Changes and of the Files explorer (the branch or tag in a second
  step), as `git checkout <rev> -- <file>` does: the file staged, its filters, line endings and
  mode applied. Asked first only when the file has uncommitted changes; a file in conflict is
  refused. *Save This Version As…* writes a version elsewhere through the same filters (an LFS
  file with its content). In the palette: *File: Take File Shown from Branch…*, *File: Restore
  Version Shown…*, *File: Save Version Shown As…*.
- **Lost commits and dropped stashes**: *Lost Commits (unreachable)* in the Reflog Explorer's
  Ref picker lists the commits no branch, tag, stash or reflog reaches (`git fsck
  --connectivity-only --dangling`, in the background with *Cancel*), stashes told apart. A
  dropped stash goes back in the list with *Restore to Stash List* (`git stash store`); any lost
  commit can get a branch again. Also from *Find dropped stashes* in the sidebar's Stashes
  section and *Git: Find Lost Commits and Dropped Stashes* in the palette.
- **Set or unset a branch's upstream without pushing**. *Set
  Upstream...* in a local branch's menu (sidebar and graph) picks the remote branch it tracks
  from a searchable list, the one with its name first (`git branch --set-upstream-to`); *Unset
  Upstream* stops it tracking (`git branch --unset-upstream`). Nothing is pushed; pull, push and
  the ↑ / ↓ counts follow the new upstream. In the palette for the branch checked out: *Git: Set
  Upstream of Current Branch (no push)…* and *Git: Unset Upstream of Current Branch*.
- **Clean up branches**. *Clean Up Branches...* in the LOCAL
  section's menu, and *Git: Clean Up Merged and Gone Branches…* in the palette, list the local
  branches merged into the one checked out (`git branch --merged`) and those whose branch on the
  remote is gone, each with why, to tick and delete together with `git branch -d`. The merged
  ones are ticked; `main`, `master`, `develop`, `trunk` and the branch a remote's HEAD names are
  listed unticked; a branch not merged goes only with *Also delete the … not merged (git branch
  -D)* ticked. Never the branch checked out, nor one checked out in another worktree (named
  apart). What git kept is said with its reason.
- **Stacked branches move with a rebase** (`git rebase --update-refs`). A
  rebase (from a branch's menu, by dropping a branch on another, from the graph or the palette)
  and an interactive rebase move the local branches that point at the commits they replay, so
  a branch stacked under the one rebased stays under it; the status bar names them. A fixup or
  squash melded into a stacked branch's commit stays in it. `rebase.updateRefs` decides when it
  is set (`false` keeps them where they are), in *Settings → Git & Identity → Stacked Branches on
  Rebase*, for the repository or every repository. Not the branch checked out elsewhere, which
  git refuses to move, nor commits picked onto HEAD from another branch. Needs Git 2.38 or newer;
  an older git rebases as before.
- **Preview the conflicts of a merge or a rebase**. *Preview Merge and
  Rebase Conflicts...* in the menu of a branch or remote branch the checked-out one does not
  contain, and *Git: Preview Merge and Rebase Conflicts with Branch…* in the palette, say
  without touching the working tree, the index or a branch (`git merge-tree --write-tree`)
  which files merging it would leave in conflict, and at which commit, on which files, rebasing
  onto it would stop (its commits replayed one by one, the first 20). **Merge** and **Rebase**
  in the window run them. Needs Git 2.38 or newer (2.44 to replay a rebase): with an older git
  the entry is greyed out and says why.
- **Commit template** (`commit.template`): the commit box starts from git's message template,
  as `git commit` starts its editor from it: when the repository
  opens, after each commit and when *Amend* is unticked. The path is read as git reads it (a
  relative path is a file of the repository, `~/`, `:(optional)`), and the lines starting with
  the comment character (`core.commentChar` / `core.commentString`) are left out. As git, a
  message that is still the unedited template is not committed (*Edit the template to commit*).
  A template that can't be read is said above the commit button. *Settings → Git & Identity →
  Commit Template* sets it for the repository or globally, with *Browse…*; the palette's
  *Preferences: Git Identity, Commit Signing and Template* opens the page.
- **Previous commit messages**: `↑` / `↓` in the commit summary bring back the messages written
  before in the repository, the newest first; `↓` past the newest
  gives back the message being written. A message is kept when the commit is asked for, so one
  git refused (a hook) or a commit cancelled can be brought back too. Also from the clock button
  beside *Amend* (with *Clear History*) and *Git: Use a Previous Commit Message…* in the palette.
  Kept for each repository in `commit-messages.json` beside `config.json` (up to 64 KB a
  repository, 1 MB in all, the oldest going first), written on a thread after each commit.
- **First-parent history** (`git log --first-parent`): *View → First-Parent
  History* or *View: Toggle First-Parent History* in the palette shows in the graph only each
  branch's own line and its merges, without the commits the merges brought in; with *Solo* on
  a branch, just that branch's line. A bar above the graph says it is on, with the button that
  shows the whole history again; the choice is kept for each repository
  (`ctrlgit.graph.firstParent`). Read in process like the whole history, page after page; a
  message search still lists what it finds anywhere.
- **Open a commit on its service and copy its link**. *Open Commit
  on GitHub* (GitLab, Bitbucket, Bitbucket Data Center, Azure DevOps) and *Copy Commit Link* in
  a commit's menu, *On GitHub* and *Copy Link* on the commit's card, and *Git: Open Commit on
  GitHub / GitLab / Bitbucket / Azure DevOps* and *Git: Copy Link of Commit on Its Service* in
  the palette (the commit selected, else HEAD). A remote on one of the servers of Settings is on
  that server's service.
- **Links in commit messages**. The commit's card links `#123` to the
  pull request or issue of the repository's service (GitHub's issues and pull requests, GitLab's
  issues, Bitbucket's pull requests, Azure DevOps' work items) and `!45` to a GitLab merge
  request; rules of *Settings → Cloud & Forge Integrations → Links in Commit Messages* link Jira
  keys such as `ABC-123`, or any other tracker, to an address with `<num>`
  (`ctrlgit.forge.autolinks`).
- **Co-authors**: the person button beside *Amend* adds a `Co-authored-by` trailer to the
  message: the repository's authors (as `.mailmap` names
  them, most commits first, yourself left out) are found as a name or an email is typed, and
  `Name <email>` typed by hand is added too; Enter takes the first. The trailer goes at the end of
  the description, in its trailer block (after a `Signed-off-by`), once. The authors are read once
  for each repository, on a thread, from the last 5,000 commits of its branches. Also *Git: Add
  Co-Author (Co-authored-by)…* in the palette.
- **Search Code at a commit** (`git grep`): *Search Code at This
  Commit…* in a commit's menu, or *Git: Search Code at a Commit… (git grep)* in the palette (the
  commit selected, else HEAD), finds text in every file as that commit has them, not as they are
  on disk: *Match Case*, *Match Whole Word*, *Use Regular Expression*, binary files left out.
  The lines found fill in as git finds them (up to 20 000, *Stop* to end sooner); picking one,
  with a click or ↑ / ↓, shows its file as the commit has it, scrolled to the match.
- **History of a line or a function** (`git log -L`):
  *Show History of Selected Lines* in the right-click menu of a diff and of a file as a commit
  has it, *Show History of Line N* on a line of the blame, or *File: Show History of Selected
  Lines* in the palette, lists the commits that changed those lines, newest first and across
  renames, each with the diff of just those lines, in the place of the file's history. In a
  diff of the working tree the lines are those of the last commit (the left side); lines not
  committed yet say they have no history.
- **Range-Diff** (`git range-diff`): two versions of a branch, after a rebase, an
  amend or a force push, compared commit by commit: the same, changed (with the difference
  between the two changes, its message included), only in the old version, only in the new one.
  *Range-Diff with Previous Version…* (the branch before its last rewrite, `<branch>@{1}`) and
  *Range-Diff with '<upstream>'…* in a local branch's menu, and *Git: Range-Diff Current Branch
  with Its Previous Version…* in the palette. Both versions are compared since the repository's
  main line (`main`, `master`, `trunk` or `develop`), so the commits a rebase went over don't
  count as new; the window lets you change the two versions and that base.
- **The tabs come back at startup.** The repository tabs open when CtrlGit closed open again, in
  their order, with the same one shown; a repository given on the command line joins them and is
  shown. A repository that is gone since is skipped, and the status bar names it. *Settings →
  General → Startup → Reopen tabs at startup* (`ctrlgit.startup.reopenTabs`, on by default)
  turns it off: then only the last repository opens, as before.
- **A new version is said in the status bar.** Once a day, on a thread, CtrlGit reads its latest
  release on GitHub (with the github.com token it already has, from Settings, `GH_TOKEN` or the
  GitHub CLI, since the repository may be private) and, when it is newer, shows *CtrlGit X.Y.Z* at
  the right of the status bar: a click opens the release's page. It never updates itself.
  *File → Check for Updates* (and *File: Check for Updates* in the palette) looks at once and says
  what it found. *Settings → General → Startup & Updates → Check for new versions*
  (`ctrlgit.updates.check`, on by default) turns the daily look off.
- **Folders dropped on the window open as repositories**: the
  repository each folder is in becomes a tab, and the first one is shown; a file, or a folder in
  no repository, is named in the status bar. On Linux this needs X11 (the windowing library
  receives no drops under Wayland).
- **Open in CtrlGit in Explorer.** The Windows installer adds *Open in CtrlGit* to the context menu
  of a folder and of a folder's background (on Windows 11 under *Show more options*), ticked by
  default; it is the current user's for an install for me only, every user's for an install for
  all users, and the uninstaller removes it. A folder inside a repository, given there or on the
  command line (`ctrlgit <folder>`), opens that repository.
- **Discarded files go to the Recycle Bin** (Trash on macOS and Linux), so
  they can be taken back: every discard of files (a file, a selection, the unstaged list's
  *Discard*, *Discard all changes...*) first moves the changed and untracked files it would throw
  away, as they are, to the system's bin, in one operation and without a process per file; then
  git restores the tracked ones. Ignored files, submodules and deleted files are not touched, as
  before; a discard of selected lines or of a hunk still is not kept. The confirmation and the
  status bar say where the files went; if the bin refuses them, git does not run. *Settings →
  Confirmations → Move discarded files to the Recycle Bin* (`ctrlgit.discard.moveToTrash`, on by
  default) turns it off.
- **CtrlGit in the file managers of Linux and macOS.** On Linux the menu entry declares folders
  (`MimeType=inode/directory`): *Open With → CtrlGit* opens the repository a folder is in.
  On macOS the app declares folders too (`CFBundleDocumentTypes`, as an alternate handler, so
  Finder stays the default): CtrlGit is offered for a folder dropped on its Dock icon and in
  *Open With*, but for now it opens without that folder (the windowing library does not pass the
  folder macOS names). No Finder service yet.

### Changed
- The status of a sparse checkout is read by the built-in reader, without starting `git status`
  at each refresh: 30 ms instead of 330 ms and two git processes on a checkout of 4 000 of
  100 000 files, and 58 ms instead of 188 ms with a sparse index. A file of a folder left out
  that is on disk anyway is still left to git.
- With git's file system monitor on (`core.fsmonitor`), the refresh times its own read of the
  status and `git status`, which asks the monitor what changed, and uses the faster in that
  repository, timing the other again every 20 refreshes. Without the monitor nothing changes.
- Settings and the shortcuts list no longer name other git clients: the *LFS Cache Management*
  and *Author Avatars* cards and the *Find* shortcut describe what they do on their own.

### Fixed
- The palette's *Preferences: Cloud & Forge Integrations (Accounts, CI Status, Links)* is found
  by the page's name; *Git: Range-Diff Current Branch with Its Upstream…* is in the palette; the
  sign-off and signing toggles are offered only with a repository open; the rebase editor's
  keys are on the Shortcuts page and in the README.
- Docs: the README's settings example, icons and back navigation, the user guide's menu names
  and lost commits, and the architecture's module lists are up to date.
- *Line History* on a file with a space or a quote in its name restores and saves its versions
  (git ended the path with a tab, or quoted it).
- *Preview Conflicts* replays a rebase commit by commit from Git 2.44, the first that takes
  trees (2.40 to 2.43 failed every time; they now show the merge as a guide).
- *Search Code* and *Line History* in a partial clone keep CtrlGit's credentials for the
  contents git fetches; exactly as many lines as the limit are no longer said to be cut.
- *Search Code* selects the match where it is on a tab-indented line, and after *Stop* says it
  stopped instead of "No line matches".
- The update check retries without a GitHub token the server refuses (an expired one).
- Switching tabs no longer forgets the CI statuses read or restarts the pause after GitHub's
  rate limit (which made the next requests hit it again), including the first visit to a tab,
  which forgot those of every other tab.
- A merge, rebase or pull git refuses because files are still in conflict is said as such,
  not as "Stopped on N conflicted files"; *Preview Conflicts* during one shows its buttons
  disabled with why.
- *Clean Up Branches* no longer ticks a branch ahead of its own remote branch, which `git
  branch -d` refuses, and gives git's reason whole; a lost commit a branch is made at leaves
  the list.
- *Range-Diff with Previous Version* compares since the remote main line when the local one is
  behind it, so a rebase onto `origin/main` does not count upstream's commits as new.
- At the size the window opens with, the commit box's *Commit* button is whole again, above the
  status bar, at 125% and 150% zoom too.
- Esc in *Search Code* or *Range-Diff* closes only that window, not the diff or the search behind
  it; the palette no longer opens over a dialog (one Esc closed both).
- Enter in a sidebar filter no longer opens the selected commit's diff; the sidebar keeps the
  arrow keys when the row it is on is scrolled out of view.
- *Search Code*: ↑ / ↓ from the search field go through the lines found; the query is selected
  when the window opens again; Enter in an empty field keeps the keyboard there.
- A dialog that a background read opens (*Preview Conflicts*, *Clean Up Branches*, *Manage
  Locally Ignored*) waits for the one open meanwhile instead of replacing it.
- *Range-Diff*: a mistyped revision shows git's first line, not its whole usage pushing the
  fields out of the window; another pair's interdiff starts at its top; an answer for a window
  closed meanwhile no longer fills the next.
- Dialogs, *Search Code* and *Range-Diff* fit a narrow or low window.
- Closing the active tab towards a tab not opened yet no longer leaves the closed repository on
  screen, and a closed tab is not reopened at the next start; the folder CtrlGit was started in is
  saved as a tab only when it is a repository.
- The palette ranks a word the query starts first ("set upstream" runs *Set Upstream*, not
  *Unset Upstream*).
- *Clean Up Branches…* is in the *Repository* menu; a double click on a lost commit says how to
  bring it back; *Sparse Checkout* has *Cancel (Esc)* at the left and asks before *Turn Off*;
  *Conflict Preview* writes "1 file" / "3 files" and has *Merge* as its main button.
- macOS: discarded files go to the Trash through `NSFileManager`, in process, instead of asking
  Finder through `osascript` (which needed the *Automation* permission and failed on thousands
  of files).
- Windows: a discard on a network drive, which has no Recycle Bin, stops and says so instead of
  deleting the files for good while saying they are in the bin.
- When the bin refuses a discard, the message says how to go on without it, and the palette has
  *Preferences: Confirmations (Discard to the Recycle Bin)*.
- *Open in CtrlGit* on a drive's root opens that drive's repository; a folder given at startup
  that is not there is said; a folder name that is not Unicode no longer stops the start.
- Windows installer: unticking *Open in CtrlGit* in an update removes the Explorer entries.
- With a sparse index the refresh's status no longer costs as much as the whole repository:
  `git status` and the read in process are timed and the faster used (600 000 files: 19 ms
  instead of 299 ms).
- Sparse checkout: folders with accents, a `"` or (on Linux and macOS) a `\` in their name show
  ticked and are written as they are, not as another folder; a changed file git keeps out of the
  folders is named; a sparse checkout without `core.sparseCheckoutCone` is read as non-cone, as
  git reads it.
- A shallow clone is no longer offered a commit-graph git does not write, and *Write
  Commit-Graph* says why instead of claiming it wrote one.
- *Stop for This Repository* (background maintenance) gives back git's automatic gc.
- A shallow or partial clone from a plain path or a share is shallow or partial (sent as
  `file://`, which git does not ignore); the next clone starts as a normal clone; a sparse clone
  into a folder reached through a symlink opens the folder window.
- *Turn On Globally* says when the repository's own value still wins.
- The file system monitor commands wait until the repository's speed-ups are read, so they never
  write `core.fsmonitor` on Linux; `core.fsmonitor` with no value counts as on, and a repository
  opened through a symlink sees its background maintenance.
- *Publish and Create* no longer pushes a branch made from `origin/main` (and tracking it) onto
  `main`: it publishes it under its own name, as a branch of its own.
- Cancelling the push of *Publish and Create* gives the form back instead of leaving the window
  in "Publishing…" with Esc and its X ignored; a push cancelled while it starts says so, not that
  the branch's name is not valid.
- *Create Pull Request* against an Azure DevOps Server on http: requests and *Open on Web* go to
  http at the server's port, not https.
- Closing the *Create Pull Request* window (Esc, Cancel, *Add Account…*, another repository)
  keeps the title and the description typed: they come back when it opens again for the branch.
- GitLab, a merge request already open from a fork: the one of this fork is shown, not one of the
  fork's own or another fork's with the same branch name.
- A reading of a *Create Pull Request* window closed meanwhile no longer fills the next one.
- *Open on Web* names the branch as the server knows it, and a fork's on GitHub (`owner:branch`).
- The *Into* list: `↑` / `↓` and `Enter` from its search field, and it closes after `Enter`; a
  template chosen keeps a description already written, under it.
- Error messages of the services no longer run a server's message into the next sentence, name
  the whole URL of a 404, and say "merge request" on GitLab.
- *Discard all* of the unstaged changes with the Recycle Bin on no longer takes a file in
  conflict, resolved by hand so far, out of the working tree during a merge or a rebase.
- *Restore This Version*, *Take File from Branch…* and Compare's *Restore as in* ask first about a
  file the Changes list does not show — ignored (a `.env`), untracked, or changed since the last
  refresh — and, with the Recycle Bin on, put what they replace there first.
- An untracked folder goes to the Recycle Bin as one item, not one per file.
- A folder dropped on the window, `Ctrl+Tab`, `Ctrl+W` and `Ctrl+T` no longer change the
  repository under an open dialog, whose answer (*Discard all*, *Delete branches*) would then act
  on the other repository.
- CI status no longer passes the environment's GitHub tokens to the GitHub CLI, which answered
  with `GH_ENTERPRISE_TOKEN` for any server named like GitHub, such as a downloaded repository's
  remote.
- A remote named like a git option (`--upload-pack=…`) no longer runs a command when a pull
  request is checked out; the trust check counts it as a command.
- GitHub.com, GitLab.com, Bitbucket Cloud and Azure DevOps are always reached on https at their
  own port, whatever scheme or port a remote's URL gives, so no token goes in clear text.
- A remembered SSH passphrase is no longer given to a server's prompt that copies ssh's question
  with an unexpanded `~/` path (ssh before 8.4, as on Windows 10, does not mark those prompts).
- Choosing another branch in *Into* of the *Create Pull Request* window no longer folds the
  window down to its title bar for the rest of the session.
- A disabled main button of a dialog (*Create Pull Request*, *Clone*, *Commit* and the other
  colored ones) is washed out, so it no longer looks ready to click; the reason stays in its
  tooltip. The *Create Pull Request* window says *Publish and Create* as soon as the branch
  needs pushing, before a base is chosen.
- A click outside an open dialog no longer reaches what is behind it: with *Create Branch* open,
  a click on the toolbar's *Stash* stashed the changes. The dimmed backdrop now takes the clicks
  and drags outside the dialog (found by the native Linux test run).
- What runs in the repository (a background fetch, a push, a pull) is shown at the end of the
  toolbar with its spinner and *Cancel* in one piece: when the buttons fill the row it moves to
  the next one whole, instead of the spinner staying behind and the label starting a new row.
- A remote on a company server of *Settings → Cloud & Forge Integrations* could lose its service
  (no pull requests, no CI status) until the settings were saved again, when a background read of
  the settings happened while they were being saved.
- The scopes *Settings → Cloud & Forge Integrations* asks of a Bitbucket Cloud API token now
  include `read:pullrequest` and `write:pullrequest`: without the first the pull requests of a
  private repository can't be listed.

## [0.21.0] - 2026-11-14

### Added
- **The command palette knows what can run.** With nothing typed it lists only the commands
  that apply (no *Push* without a remote, no *Continue* without a merge or rebase in progress),
  the ones used last first; a search also finds the others, dimmed with the reason, and
  choosing one says why instead of failing. About forty commands joined it: switch, merge,
  rebase, rename and delete branches, commit, *Commit Staged Changes and Push*, amend, discard
  all, every pull mode, *Pull From…*, *Push To…*, continue / skip / abort an operation, bisect,
  the stash variants, worktrees, *Create Pull Request…*, *Open Recent Repository…*, *Create New
  Repository…*, reveal / terminal / editor, zoom, and a *Preferences:* command for each Settings
  page a feature needs. Commands that need a branch or a repository ask for it in a second step.
- **Commit and Push**: *Push* beside the commit button pushes once the commit is made, as
  Push does (a refused push offers Pull first, never a force); kept in
  `ctrlgit.commit.pushAfterCommit`. An amend of a pushed commit is never pushed this way.
- **Commit Signing in Settings → Git & Identity**: GPG, SSH or X.509, the signing key (an SSH
  public key file, or CtrlGit's own SSH key in one click), and *Sign every commit*, for the
  repository or globally. The commit box's *Sign* follows `commit.gpgSign`, and SSH signing
  without a key is said before committing.
- **Create Pull Request…** in a published branch's menu and in the command palette; it used to
  be reachable only by dragging a branch onto another.
- **What a commit lacks is said before git refuses it**: no name or email, with *Set Name and
  Email…*.
- **Git is checked when the window opens**: missing, or older than 2.35, a banner says so with
  *Choose Git Executable…*, *Download Git* and *Check Again*.
- **The recent repositories on the first screen**, one click away.
- **The sidebar with the keyboard**: after a click on a branch, tag, worktree or stash, `↑` / `↓`
  go from row to row, `Enter` checks out (or opens the worktree), `Esc` gives the keys back.
- **The graph with the keyboard**: `Shift+↑` / `Shift+↓` stretch the selection along the
  history, `Enter` opens the selected commit's first file.
- **Settings search by row**: a setting is found by the words of its name and description, and
  a card found that way shows only the rows that match.
- **A branch name that clashes with a folder of branches** (`feature/x` beside `feature`) is said
  while typing, instead of git's "cannot lock ref" after the dialog closed.
- Text fields of the dialogs and of Settings, the palette's rows and the Settings pages have
  names for screen readers.

### Changed
- Shortcuts are named for the platform everywhere (menus, palette, tooltips, the Shortcuts page),
  `⇧⌘P` on macOS, from one list: they could disagree before.
- The commit box's *GPG Sign* is *Sign*: it signs with GPG, SSH or X.509 as git is set up.
- *Manage Locally Ignored Files* and *Toggle rerere* no longer run git on the window's thread.
- Icons, list rows and corner radii come from the theme's tokens: icons grow with the interface's
  text size.

### Fixed
- **Picking a side in a long conflict is fast again.** Since the merge tool's Output took the
  file's colours, every pick, *Take all* or edit laid out the whole Output anew: on a
  20 000-line file a pick took 140 ms, and a second in a file of code. Only the lines that
  changed are laid out now (19 ms and 70 ms). Typing in a long file in the editor gains the
  same.
- With *Amend* ticked on a pushed commit, the warning pushed the commit button out of a window
  900 px tall: the commit box now keeps room for its notes.
- The Shortcuts page said `Alt+Left` goes back from a diff to the graph: it returns from a
  submodule to its repository.
- A window taller or wider than 8192 pixels made the GPU surface fail (a panic): the surface may
  now be as large as the GPU draws.
- At the largest interface text, *Commit Message* was drawn under *AI Generate*, and the names
  of the Settings pages were cut instead of shortened.
- In a narrow window a command's long title in the palette was drawn over its shortcut or its
  reason: both are shortened with "…" now.
- The title bar of *Repository Management* stopped short of the window's right edge: the
  content was laid out wider than the window's size and pushed it past its title bar.
- After a zoom (`Ctrl+=`, `Ctrl+-`), an open editor or merge Output kept its text laid out at
  the previous zoom until it was edited.
- **Discard in the header of the Unstaged list keeps what is staged**, as discarding a file of
  that list already did: it used to take everything back to the last
  commit, staged changes included. Untracked files are deleted as before, and so is a file
  added with `git add -N`. Throwing away the staged changes too is *Discard all changes...* in
  the menu of the graph's row of uncommitted changes.

## [0.20.0] - 2026-11-14

### Added
- **Syntax colours in the conflict merge tool.** A, B and the Output are coloured by the file's
  language, as the diff and the editor are. The colours are found on the syntax thread, so a long
  file shows plain for a moment and nothing waits for them.
- **A branch or tag name git would refuse is said while you type it**, under the field (*A name
  can't contain spaces: use "-" or "_"*), in Create Branch, Rename Branch, Branch from Stash and
  Create Tag. The dialog stays open with the name to fix; it used to close, fail in the status
  bar and lose what was typed.
- **Commits to pull show on the toolbar**: *Pull ↓3*, highlighted, as *Push ↑2* already showed
  the ones to send (now highlighted too). A button set to *Fetch All* keeps its name, and its
  tooltip says how many commits wait and that the pull is under the arrow beside it.
- **A first window that says what to do**: with no repository open, *Open a Repository…* and
  *Clone or Create One…* in the middle of the window, and a toolbar that is dimmed instead of
  offering actions that could only fail.
- The length of a commit summary shows beside it once it passes 50 characters, in the warning
  colour past 72.
- The small buttons at the end of a changed file's row say what they do on hover (*Stage*,
  *Unstage*, *Discard changes…*) and have a name for screen readers.
- **Review the working changes from the keyboard.** `Space` stages the file shown (or the files
  selected) and shows the next one; on a staged file it unstages. A double click on a file's row
  does what its + or − button does.
- **The whole file from its diff.** With no lines selected, a wide enough bar over a working-tree
  diff has *Stage File* and *Discard File…* (or *Unstage File*), and moves on to the next file.
- **A refused commit is told beside the commit button**: what to do when the cause is known
  (no identity, a signing key, a hook), git's own words in full, *Show Output* for the console.
  It stays until the next attempt; the status bar used to show its first words for 15 seconds.
- **Messages** tab in the Git Console: everything the status bar said, with its time, kept (the
  last 200). A message showed for a few seconds and the next one replaced it.
- **View menu** with what had only a key: Command Palette, Go to File, Find in Graph, the
  panels, Word Wrap, zoom and the list of keyboard shortcuts, each with its key beside it. On a
  narrow window it is at the end of the File menu, so the branch keeps its place on the bar.
  *Undo* and *Redo* are in the Repository menu with their keys.
- A name already taken (*A branch named 'topic' already exists*) is said in the dialog too.
- An empty graph says why it is empty (*No commits to show*) instead of headers over nothing.
- Settings: a search that finds nothing says so, with *Clear Search*.

### Changed
- **Dialogs are modal.** The window behind a dialog is dimmed and no longer answers clicks or
  takes Tab while it asks: a click on *Stash* under an open *Create Branch* used to stash.
- **Enter in a dialog belongs to what has the keyboard.** On a *Cancel* reached with Tab it
  cancels (it used to submit behind the button as well); a confirmation opens with its safe
  answer focused, so Enter and Space keep your work; an Enter the dialog can't accept leaves the
  keyboard in the field.
- **Renaming a branch or a remote starts from its name**, selected: type to replace it, or press
  an arrow key to edit it.
- **The commit button names the step that is missing**: *Stage files to commit*, *Write a
  summary to commit* or *Nothing to commit*, with the reason on hover. With a message typed and
  nothing staged it used to ask for a message. `Ctrl+Enter` that can't commit says why in the
  status bar.
- **Red means the work is thrown away, and only that.** *Discard all* is the red button of the
  Unstaged list (it was plain), *Unstage all* no longer is (it loses nothing).
- A commit is told with its subject (*Changes committed · Add the parser*), and what went well
  shows green with a check mark in the status bar; a failure gets more of the bar to be read
  whole.
- The main action of a dialog is its one solid button; colored buttons and the toolbar's icons
  now show when they are hovered, pressed or have the keyboard.
- Dialogs have more room around their text, which is no longer dimmed; menus and windows cast a
  soft shadow straight down; unticked checkboxes, radio buttons and empty fields have a visible
  outline; selected text in a field is readable on every theme.
- The Repository Management window (Open, Clone, Init) is modal like the dialogs.
- The command palette follows the interface's font size (it was fixed at 13 px in a 16 px app),
  and so do `small` buttons, which were drawn 9 points tall.
- One look for the selected row in the palette, the Settings categories and the stashes; the
  stash that is open stays marked while the pointer is on it.
- Choosing what the toolbar's Fetch button does says so in the status bar (nothing runs on the
  choice itself, as before).
- The *Remote* section of the sidebar shows without remotes too, with *Add* in it; a branch that
  has both commits to push and to pull is marked in the warning colour, not the green of "only
  to push"; a branch's tooltip says that a double-click checks it out.
- **The edit mode starts where the caret was.** Opening a file for editing from its diff or its
  view puts the caret on the same line and column clicked there, scrolled into view, with the
  keyboard on it: typing goes there straight away. In a diff's File mode `Alt+↑`/`Alt+↓` still
  go to the previous/next changed file while you type, as in Compare.
- **Each Settings category opens at its top**, not where the one shown before was scrolled to.
- **A file opened from the Files tab keeps the file tree beside it.** The left sidebar stays to
  browse on and the inspector on the right steps aside instead; `Ctrl+B` shows it for that file
  without changing the setting. A file or diff opened any other way still hides the sidebar.

### Fixed
- Opening the editor by clicking *Edit File* left the keyboard elsewhere: the click that opened
  it took the focus away again on the same frame. *Edit* from the Files tree or a file list also
  no longer jumps to the line of the last diff shown, which was another file's, and neither does
  the File mode of the next diff opened.
- **Settings said "Saved" when the file could not be written** (a read-only or locked
  `config.json`): the changes were lost at the next start without a word. A failed save now
  shows *Settings not saved*, with the file and the reason on hover, until a save works.
- Wrong shortcut hints: *Return to the main repository* is `Alt+Left` (the menu and the tooltip
  said `Alt+Up`, which goes to the previous file); the command palette showed the Git Console's
  key for the Terminal drawer, which has none; Redo's tooltip now gives `Ctrl+Y`.

## [0.19.0] - 2026-11-13

### Added
- **Stage, unstage or discard a whole folder** in Changes: in the tree view, right-click a folder
  for *Stage Folder* and *Discard Changes in Folder...* (Unstaged) or *Unstage Folder* (Staged).
  Every change under it counts, in its subfolders too, with one git command for all of them;
  the discard asks first and says how many files.

### Changed
- **AI commit messages ask before sending what may be a secret.** When the changes give a literal
  value to something named like a password, key or token (`password = "..."`), CtrlGit names
  the files and asks before anything leaves the computer, and can show exactly what would be sent.
  A file of credentials or a clearly recognisable secret is still refused outright; a model on
  this computer is never asked.
- Menu items that had no icon among items that do (Merge, Rebase, Checkout, Cherry-Pick, Revert,
  Reset, Git Bisect, Create Worktree, Export, Copy, ...) now have one.

### Security
- **A remembered SSH key passphrase is given only to ssh's own question for that key.** A
  question that merely mentioned a passphrase and a key — a server's keyboard-interactive prompt
  (with ssh older than 8.4, which shows it as the server wrote it), or a password prompt whose
  user name came from a remote's URL — was answered with the passphrase, without a dialog, and
  even by the background fetch.
- **Opening a repository asks for trust when its submodules would run commands too**: the
  settings and hooks of every checked-out submodule are looked at, as the repository's own are
  (git runs inside a submodule moved off its recorded commit on every refresh). Also counted now:
  Git LFS extensions and transfer agents (`lfs.extension.*.clean`/`smudge`,
  `lfs.customtransfer.*.path`), `gpg.ssh.defaultKeyCommand` and `mergetool`/`difftool`
  `.path`; and a Git LFS hook is recognised only exactly as Git LFS writes it, so a command
  added to one is no longer let through.
- *Settings → SSH* → removing a host from `known_hosts` keeps its `@revoked` and
  `@cert-authority` lines, as `ssh-keygen -R` does: a revoked key is not trusted again.
- A question about a passphrase that is not ssh's own (a server's prompt, shown by ssh 8.4 and
  later as `(git@host) …`) is shown in the dialog word for word, so you see who asks before
  typing anything; it used to read only "SSH needs the passphrase of a key".
- *Settings → SSH* → *Generate New Key*: the passphrase is dropped from the fields' undo history
  once the key is made or the form cancelled, as the passphrase dialog already did.
- The token of an account on a self-hosted server goes to git only for that server's port too:
  another service on the same machine (a Bitbucket Data Center on `git.corp:7990` beside a
  GitLab on `git.corp`) gets its own token, never the other's.
- The Git Console shows a URL with a password in it (`https://me:token@host/repo`, pasted in
  Clone) as `https://me:***@host/repo`.

### Fixed
- **Show Full File (and Show Changes Only) brings the change you were looking at to the middle
  of the view**, in the diff and in Compare. The diff kept the line at the top of the view, which
  with the changes only could be in another hunk than the change on screen: the whole file then
  opened hundreds of lines away from it, or on the first change instead of the one stepped to.
  Compare went to the first change of the file, and back to the changes only on the same offset.
- Opening a repository no longer freezes the window while CtrlGit looks at what its settings and
  hooks would run (a `git` process per repository and checked-out submodule: 440 ms with 20
  submodules on Windows): it is looked at on a thread, and the repository that is open stays on
  screen until the answer opens the new one or asks to trust it.
- **Cancelling a clone stops everything git started for it** (`git-remote-https`, ssh,
  `index-pack`, git-lfs), not git alone: on Linux and macOS the cancel waited for them to end,
  and on Windows they kept the folder's files open while it was removed.
- Two listings of an account signed in with Git Credential Manager started together (the
  Clone and Init tabs) open one sign-in in the browser, not two.
- A key generated, added to an account, or a host removed in *Settings → SSH* just before
  leaving Settings is set up when it is done, not only when Settings opens again (or never, if
  CtrlGit closed first).
- Removing a self-hosted server while a *Test Connection* or an *Add SSH Key* of another one was
  running no longer gives its answer — an Azure DevOps Server's API version, or the key
  generated to be added — to the server that took its place in the list.
- A server answering with a web page whose text has letters such as the Turkish `İ` no longer
  makes the request fail without an answer (its title was cut at the wrong place).
- A clone, a repository creation, a listing of the Clone window, a sign-in, a *Test
  Connection* or a key generated in *Settings → SSH* that stops on an internal error now says so,
  instead of running forever: the Repository Management window could not be closed then.
- Clone window, GitLab: a group whose name starts like another's (`acme-labs` beside `acme`)
  no longer comes between that group and its subgroups, which were then drawn under it.
- **Windows: CtrlGit uses git's home folder.** Without `HOME`, Git for Windows takes
  `%HOMEDRIVE%%HOMEPATH%` — on many company machines a network share such as `H:\` — and reads
  its global config, and its ssh `known_hosts`, there. CtrlGit read the profile instead: its own
  reads could see another global config than git, and *Settings → SSH → Known Hosts* listed (and
  removed hosts from) a file ssh never read. With `HOME` set, *Known Hosts* and a `~` in a key's
  path now follow it too, as does a `~` in the folder of the Clone and Init tabs (where `~\` now
  works too). In *Local SSH agent* mode, Windows' own ssh reads the profile, and so
  does the list.
- Windows 10, *Local SSH agent*: a host met for the first time is asked about in CtrlGit's dialog.
  Windows 10's own ssh (8.1) asks only when `DISPLAY` is set, and failed with "Host key
  verification failed" instead.
- **Text files no longer open in the Hex Diff viewer** because of their own words: a line ending
  in " differ" (every Doxygen configuration has "…whose names only differ") was taken for git's
  "Binary files … differ", and a text quoting a Git LFS pointer (a README) for a pointer. Only
  git's own lines count now. And **Hex** chosen for a file stays with that file: the next file
  opens as what it is, instead of in Hex until the diff was closed.
- Applying or popping a stash, continuing a rebase, or a merge that stops on conflicts no longer
  holds the window while CtrlGit asks git what is left in conflict: it is read with the action,
  off the window's thread. Resolving a file opens the next conflict from the list already read,
  so a large repository on a slow disk no longer pauses between files.
- *Settings → SSH → Known Hosts*: removing a host from a `known_hosts` that is a link (to a
  dotfiles folder) changes the file it points to and keeps the link, instead of replacing the
  link with a file.

## [0.18.0] - 2026-11-12

### Added
- **SSH key passphrases can be remembered**, chosen in the dialog that asks one (*Remember
  it*) or in *Settings → SSH* → *Key passphrases*: *Ask every time* (the default), *Remember
  until CtrlGit closes*, or *Remember in the system keychain*, where CtrlGit keeps its tokens,
  so they are not asked again after a restart. For any key ssh asks about, your own `~/.ssh`
  keys in the System mode included. A passphrase is remembered only once it opened its key
  (CtrlGit checks it itself); in the keychain it is checked again when it is read back, and one
  that no longer opens the key is deleted. It goes to ssh for that key alone, so the
  background fetch can reach SSH remotes with a protected key; git's own questions never get
  it. The page says what protects them in the keychain: your sign-in to the computer.
  **Forget** (and *Forget Saved Credentials*) drop them from memory and from the keychain.

### Changed
- Menus, buttons and messages show their icons from CtrlGit's own icon set, in the colour and
  size of their text, instead of emoji, which each system drew in its own colours and sizes
  (or not at all).
- File lists — the changes, a commit's files, Compare and its stream of diffs, the conflicts,
  the *Files* tab, as a tree or as paths — put each folder's subfolders before its files, as a
  file manager does, then names in natural order, and *Previous / Next File* (`Alt+Up` /
  `Alt+Down`) steps through them in that order. A file and a folder of the same name (a file
  that became a folder) are both listed; before, the folder's files were left out.
- GitLab lists its projects about twice as fast, in a fifth of the data: the Clone window
  reads their short form and asks the archived ones apart (on gitlab.com, 43 projects in about
  1 s and 42 KB instead of 2.3 s and 224 KB). An older server whose short form lacks the
  visibility is read in full, as before.

### Fixed
- *Add SSH Key*: each account keeps what it answered. Adding the key to a second account no
  longer clears the first one's note, such as the page where the key is to be pasted.

## [0.17.0] - 2026-11-12

### Added
- **Reset Local to Here**: checking out a remote branch the local one has diverged from — after
  someone rebased or force-pushed it — asks whether to reset the local branch
  there or check it out as it is. Before, the local branch was checked out and left where it was,
  with no way to move it but a reset on the commit. The reset keeps uncommitted changes
  (`git reset --keep`, through a stash with *Checkout with autostash*) and Undo brings the
  dropped commits back. It is also in the remote branch's right-click menus.
- The right-click menu of a remote branch's label in the graph has the actions of its sidebar
  row and more: fast-forward, merge, rebase, compare with the current branch, create a branch,
  tag or worktree there, solo and hide.
- **Settings → SSH**: how git connects over SSH — *System* (the default,
  nothing changes), *Local SSH agent* (on Windows the system's OpenSSH, the only ssh that
  reaches Windows' ssh-agent service) or *CtrlGit's key* (one key, its passphrase asked in
  CtrlGit's dialog) — and *strict host key checking* (ask, trust new hosts, known hosts only).
  The last two modes apply to every git CtrlGit starts, clones included, and win over a
  repository's `core.sshCommand`; the background fetch never asks a passphrase or a host.
- **Generate New Key**: an ed25519 pair with a passphrase, made inside CtrlGit (no
  `ssh-keygen`, the passphrase on no command line) as `~/.ssh/ctrlgit_ed25519`, never replacing
  a file, readable by you alone, and used at once. The page checks that the chosen private and
  public keys are a pair, shows the fingerprint and copies the public key.
- **Add SSH Key to <service>** on each account (and **Generate SSH Key…** when there is no key
  yet): through the API of GitHub, GitHub Enterprise, GitLab, Bitbucket and Bitbucket Data
  Center; when the token can't (Git Credential Manager's GitHub token lacks `write:public_key`)
  or the service has no API (Azure DevOps), the key is copied and the account's SSH keys page
  opens.
- **Known hosts**: the servers ssh trusts, with their fingerprints, and *Forget Host*, which
  removes one as `ssh-keygen -R` does (hashed lines too) and leaves the rest of the file as it
  was.
- **Init** in the Repository Management window (`Ctrl+Shift+O`): a new
  repository in a folder, on the first branch git is configured with (`init.defaultBranch`, else
  `main`), with a `.gitignore` made of any of github/gitignore's templates (searched, several at
  once), a license from choosealicense.com with your name and the year, a README, and a first
  commit of those files only. Its remote is an address, or a new repository created on one of
  your accounts — GitHub, GitLab, Bitbucket, Azure DevOps, in the cloud or on your company's
  server — in your account, an organization, a group, a workspace or a project, private or
  public, and the first commit is pushed there with `git push -u`. The templates are built in:
  they work offline and behind a proxy.

### Fixed
- The background fetch of a remote that needs an answer it may not ask — the passphrase of an
  SSH key, a host never seen, an HTTPS sign-in — is said once as a remote skipped, with
  *Fetch* to give the answer, instead of *Background fetch failed: Git error…* in red at every
  repository opened.
- A clone, fetch or push over HTTPS to the server of an account with a token in *Settings →
  Integrations* uses that token, with a user name the service takes with it, instead of asking
  a user name and a password — which GitLab.com, Bitbucket and Azure DevOps refuse from git,
  and GitHub always does (on Linux, where Git Credential Manager is rarely installed, a clone
  from the Repository Management window asked them and then failed). Your own credential helpers
  still answer first; a token the server refuses is not given again until it changes, and the
  next command asks.
- Self-hosted servers: a page of the server pasted from the browser as its URL (a project or
  repository of GitHub Enterprise or Bitbucket Data Center, GitLab's `/-/…` pages, Azure DevOps
  Server's collection and `/_git/…` pages) reaches the server's API instead of a page that
  isn't one.
- GitHub Enterprise Cloud with data residency (`<name>.ghe.com`): its API is read at
  `api.<name>.ghe.com`, for the repositories and the pull requests, not at `/api/v3`.
- Bitbucket: an API token refused because the account's email is missing says so.
- Azure DevOps: an organization entered as its URL (`https://dev.azure.com/<organization>/`,
  `<organization>.visualstudio.com`), as pasted from the browser, is read as its name. Before,
  the whole URL went into the requests and Azure refused them with *HTTP 400*.

## [0.16.0] - 2026-11-11

### Added
- The **Repository Management** window (`Ctrl+Shift+O`) replaces the Clone dialog:
  *Open* (browse for a repository, or one of the recent ones), *Clone* and *Init*
  (coming in a later version). *Clone* lists *Clone with URL* and every hosting service — GitHub,
  GitHub Enterprise, GitLab, GitLab Self-Managed, Bitbucket, Bitbucket Data Center, Azure DevOps,
  Azure DevOps Server — with each company server: a connected account shows its namespaces
  (GitLab subgroups indented) and their repositories grouped by owner, group or project, with a
  fuzzy search, private and archived marks, HTTPS or SSH, the folder and the submodules option,
  and opens the repository once cloned; a list cut at 5 000 says so. A service not connected
  shows the account form of Settings (token, server URL, *Sign in with browser* through Git
  Credential Manager) and connects in place. The lists are read in the background, drawn only
  where in view, kept in a cache of at most 16 MB emptied by *Refresh* and freed when the window
  closes.
- *Settings → Cloud & Forge Integrations* has a **Bitbucket** account (an API token with your
  Atlassian account's email) and a **Self-hosted servers** tab where each server says its
  service: GitHub Enterprise, GitLab Self-Managed, Bitbucket Data Center or Azure DevOps Server.
  An Azure DevOps Server has its project collection, and **Test Connection** finds the REST API
  version it answers (TFS 2015 to Azure DevOps Server 2022) and keeps it.
- **Sign in with browser (Git Credential Manager)** next to the token of the GitHub, Bitbucket
  and Azure DevOps accounts: Git Credential Manager (installed with Git for Windows) opens the
  sign-in in the browser and keeps the token; CtrlGit holds it in memory only, never in its
  keychain entries or `config.json`, tells GCM when the service accepted it and asks again once
  when it is refused; a password saved in GCM, which the API does not take, is left there for
  git and the page says to use a token. The account shows how it signed in, with **Use a token instead** to go
  back; the sign-in can be cancelled, and the page says when GCM is not installed. GitLab.com
  keeps the token: GCM's GitLab tokens cannot read its API.

### Changed
- **Test Connection** asks each service who the token belongs to and shows the answer next to
  that account only, saying what to check (token, scopes, URL, organization or collection).
- A GitHub account that pointed at a GitHub Enterprise server, or an Azure DevOps account that
  pointed at a TFS, moves to *Self-hosted servers* with its token: the built-in accounts are the
  cloud services.

### Fixed
- Pull requests of Azure DevOps read with a Microsoft Entra token (`eyJ…`, what Git Credential
  Manager gives) send it as Bearer instead of as a Personal Access Token.
- On macOS, the **Browse...** save dialog of *Export as Patch* and *Export as Archive*, and
  **Export…** in the Settings, open in the folder they propose instead of the last one macOS
  remembers (rfd 0.18).

## [0.15.1] - 2026-11-08

### Changed
- The terminal drawer made shorter (a smaller window) keeps the prompt in view, as a terminal
  emulator does: the lines above it go to the scrollback. Grown again, it shows them back on
  Linux and macOS; on Windows, whose console redraws the screen itself, they stay in the
  scrollback, so none is lost. Before, the bottom lines were cut off (vt100 0.18).

### Fixed
- On Windows, **Cancel** in the Git action bar no longer stops what Git leaves running on purpose
  for the commands after it: the file-system monitor of `core.fsmonitor=true` (which Scalar
  sets), as on macOS, and the credential cache.
- The merge tool on a very long file with every conflict resolved no longer slows down: each
  frame asked every conflict whether it was still open (5.6 ms a frame with 500 conflicts in
  20 000 lines, now 1.5 ms).
- A conflict resolved in the merge tool, when the remaining conflicts then can't be read, is
  told as a failure (red, with the link to the Git Console) and names the file, instead of
  passing as news for 5 seconds.
- **Delete all local branches on this commit** and **Delete all tags on this commit** in the
  graph tell a branch or tag Git refused (a branch not merged, without *Force delete*) as a
  failure, naming it, like the same deletion from the sidebar; before, "Deleted 0/2 branches"
  passed as news for 5 seconds.

## [0.15.0] - 2026-11-08

### Added
- **Git: Prune Worktrees** in the command palette forgets the worktrees whose folder was deleted
  (`git worktree prune`).
- **Cancel** in the Git action bar stops the Git command running in the repository shown — a
  fetch, pull or push that a server doesn't answer, a Git LFS download — with the ssh or Git LFS
  it started, and the commands waiting after it. A running action no longer blocks the actions of
  the other repository tabs.
- Every package (deb, rpm, pacman, AppImage, dmg, Windows installer and zip) ships
  `THIRD_PARTY_LICENSES.txt` next to `LICENSE`: the license notices of the libraries built into
  CtrlGit.

### Security
- A repository whose own settings or hooks run commands (a `.gitattributes` filter,
  `core.fsmonitor`, `post-index-change` and other hooks, a credential helper with `!`) opens only
  after **Trust This Repository?** lists them and you trust it: Git runs them as soon as CtrlGit
  reads the repository, so a downloaded one could run anything by being opened. Ordinary
  repositories, Git LFS's filters and hooks, and hooks from your own template open directly.
  *Settings → Git & Identity → Trusted Repositories* lists and forgets the trusted ones.
- A reference, revision or remote name that starts with `-` is refused instead of reaching Git
  as an option: a remote can hand out a tag named `--output=<file>`, which made Compare (with
  in-process reads off) write over that file, and a branch named `-f` made checkout a forced one.
  A clone URL that starts with `-` is no longer an option either.
- `GH_ENTERPRISE_TOKEN` goes only to the GitHub Enterprise server set in Settings or `GH_HOST`, no
  longer to any server with "github" in its name, which a downloaded repository's remote could
  name to collect it as soon as it opened.
- The GitLab token is sent as `Authorization: Bearer`, which never follows a redirect to another
  server (`PRIVATE-TOKEN` did, and is now only a second try that follows none); a redirect never
  takes a request that started on `https` to `http`.
- A pull request's link from the server opens in the browser only when it is a web address
  (`https://`, `http://`), not `file:`, `smb:` or another protocol of the system.
- The versions of a file in conflict given to an external merge tool go to a new folder only you
  can open, instead of one readable by every user of the machine in `/tmp`.
- curl no longer reads `~/.curlrc` (an `insecure` there turned off the certificate check), and the
  proxy for avatars no longer appears on its command line, where other users could read a password
  in it.

### Fixed
- A merge, rebase, cherry-pick, revert, pull or stash that stops on conflicts no longer counts as
  an error in the Git Console: it is marked *Stopped on conflicts* with a warning sign, and the
  status bar's console button stays plain.
- The Git Console shows the output of `-z` commands one record per line instead of running the
  names together.
- The status bar no longer shortens the branch name to its first letter when a notification is
  shown next to it.
- **Show Full File** keeps the change in view: switching from the changes only no longer jumps
  to the file's first line, and a diff opened on the whole file, the Previous/Next Change
  arrows and F7 bring the change to the middle of the view. Compare does the same with whole
  files: it opens on the first change, and a file clicked or stepped to shows its first change
  instead of its first line.
- The Reflog, File History and command palette lists follow an arrow key held down: the
  selection no longer runs out of view while the list stays where it was. The interactive
  rebase's list now scrolls to the row the arrow keys select or move.
- The interactive rebase's buttons no longer cover the line of shortcuts in a laptop window: the
  shortcuts wrap beside them, or above them when the window is narrow.
- *Reset Defaults* and *Import…* stay in view under the Settings categories instead of below the
  window's edge; in a short window they follow the categories in the scrolling list.
- A click that reads with Git — opening the interactive rebase, a cherry-pick, a revert or the
  Reword dialog, ticking Amend, the Reflog, a commit's file view — no longer stops the window
  while Git starts (a second or more under an antivirus): the read runs in the background and
  the dialog or list comes when it is in.
- Searching files in the command palette (Ctrl+P) keeps up with typing in a large repository:
  each letter searches only the files the previous letters matched.
- Windows: the AI features and the GitHub, GitLab and Azure CLIs are found where their installers
  put them even when CtrlGit's PATH lacks the folder — Claude Code's `%USERPROFILE%\.local\bin`,
  npm's `%APPDATA%\npm`, Cargo, Scoop and WinGet — instead of being reported as not installed.
- Windows: *Open Folder*, *Reveal in File Manager* and the links to pull requests and tokens
  open about a second sooner, without starting PowerShell, and a folder or page that cannot be
  opened says so in the status bar.
- *Settings → Git & Identity → Apply to Current Repository* and *Apply Globally* say what Git
  answered when it refuses the name or email (another Git holding the configuration, a file that
  can't be written) instead of "Updated" in any case, and write them in the background, after the
  repository's other Git commands.
- The README tells how to open CtrlGit the first time on macOS 15 and later (*Privacy & Security →
  Open Anyway*): right-click → *Open* no longer gets past Gatekeeper there.
- *Stash staged* with a Git older than 2.35 (Ubuntu 22.04 ships 2.34) says that it needs Git 2.35
  and which version is installed, instead of Git's "unknown option" and usage text. The README
  now asks for Git 2.35.
- **Clone**: a repository on a disk or a share written as Windows writes it (`C:\work\proj`,
  `\\server\share\repo.git`) proposes the folder `proj` or `repo`, not the path after the drive.
- The folder proposed for a new worktree is one Windows can make: the characters git allows in
  branch names but Windows refuses in file names (`<>:"|?*`) become `-`, and a device name such as
  `nul` or `aux.txt` gets a `-`.
- An editor command with spaces in the program's path and arguments starts: write the path in
  quotes, as in a shell (`"C:\Program Files\Sublime Text\subl.exe" -n`). It was split at
  every space, so *Open in Editor* failed and Settings said the editor was not found.
- Windows: a merge tool started through a `.cmd` file (VS Code's `code --wait`) no longer keeps an
  empty console window open while you resolve the conflict.
- Windows: **Terminal**, without Windows Terminal installed, opens the Command Prompt without first
  flashing a second, empty console window.
- **File History** opened from an old commit shows that commit on a busy machine too: the jump
  to it could be pulled back, leaving the list on its first commits. Coming back to a repository
  keeps its place in the graph, and *Go to line* its line, the same way.
- macOS: opened from the Dock or the Finder, CtrlGit finds Homebrew's programs — Git LFS, and the
  `node` or `python3` your hooks run — and the integrated terminal starts in UTF-8. Such an app
  gets the system's minimum `PATH` and no `LANG`, unlike one started from a terminal.
- Windows: Git LFS installed with Git for Windows is found when only Git's `bin` folder, or an
  older Git for Windows, is on `PATH`: Git for Windows keeps `git-lfs.exe` in `ucrt64\bin`
  (`mingw64\bin` before 2.56), so CtrlGit said Git LFS was not installed and left its files,
  locks and auto-prune off; it now also looks next to the `git` it runs.
- **Ctrl+P** opens at once and finds files added since it was last opened: it listed the
  repository's files with Git before showing (37 ms with 80 000 files, far longer under an
  antivirus), and only the first time. It now lists them in the background at every opening,
  showing "Loading files…" the first time.
- Thousands of changed files no longer slow every frame down: the lists of the working changes
  and of a commit, flat or as a tree, and the sidebar's Files tab now draw the rows on screen
  instead of going through all of them (50 000 changes as a tree: 13 ms a frame, now under 1 ms;
  80 000 files in the Files tab with every folder open: 12 ms, now 0.2 ms).
- The sidebar stays quick with thousands of branches and tags: it drew every row of every open
  section each frame, on screen or not (17.6 ms a frame with 9 400 refs, now 1.8 ms).
- A very long diff scrolls smoothly again: every frame read the whole diff up to three times to
  tell whether it was binary or a Git LFS pointer (10 ms of each frame on a 100 000-line diff,
  now 1.8 ms in all).
- More failures show as errors in the status bar (red, 15 seconds, a click opens the Git Console)
  instead of as passing news: a branch pushed by dragging it onto a remote branch and refused
  (now "Push of '<branch>' to <remote>/<branch> failed: …"), branches, tags or stashes handled
  together with some refused, an AI request not started, a worktree created without its
  submodules, a folder that is not a repository.
- **Shift+click** in the graph selects from the commit clicked before, even after a refresh added
  commits on top or a filter changed the rows: it used to start from the row the commit had been
  on, so Revert or Cherry-Pick got another range of commits.
- **Reset Defaults** in Settings asks first and resets only the preferences: the repository list
  and its categories, the trusted repositories, what each repository hides in the graph, its AI
  instructions and the forge accounts stay. It used to wipe them all at the first click, and the
  forge tokens saved in the system keychain with them. **Clear All Recent Repositories** asks
  first too, and says when it also removes the categories.
- **Force Remove Worktree** and **Restart Conflicts** ask first: the first deletes what is not
  committed in the worktree, the second puts the conflict markers back over the resolutions you
  wrote. Both ran at the first click.
- `Ctrl+Enter` in a dialog or another text field (creating a tag, a search box) no longer also
  commits the message being written in the commit box: it commits from the message, or when no
  text field or dialog has the keys. `Alt+←` while typing moves a word back instead of closing
  the file being edited or opening a submodule's parent repository, and `G`, `B`, `S` of the
  bisect no longer answer under a dialog or menu.
- **Start Rebase** no longer drops the commits made, pulled or checked out after the interactive
  rebase editor opened: a plan that no longer matches the branch is refused with a sentence
  (git drops what the todo leaves out, and the status bar said "completed"). An interactive
  cherry-pick is refused when another branch is checked out than the one its editor names.
- Rewording a commit with about 2 000 or more commits after it no longer hangs forever (and with it
  every staging, commit or checkout clicked afterwards): Git's answer is read while it is still
  being fed the commits.
- A command that changes a repository no longer runs beside another one there: a stage, commit
  or checkout clicked during a pull or push waits for it, as does the background fetch, instead
  of failing on `index.lock`. *Remove Git Lock File* is no longer offered while CtrlGit itself is
  still running Git in the repository, and no longer says the lock was surely left behind.
- Compare's edit mode reads a file it can't edit (not UTF-8, binary, too large) once, not on every
  frame; a file too large to edit is no longer read at all to say so.
- An internal error in a background task is reported in the status bar instead of leaving the
  app "refreshing" or "running" forever.
- Leaving a repository frees what the in-process reader kept of it (up to about 100 MB per open
  handle).
- Holding an arrow key in the graph or a file list reads only the commit or file it stops at, not
  every one passed at the same time.
- The Reword dialog no longer freezes the window while it reads whether the commits are pushed
  (seconds on a large repository): it says so, and *Rewrite Commit* waits for the answer.
- The Clone dialog no longer looks at the destination folder on every frame (a network folder
  that doesn't answer froze the window while typing).
- The repository watcher no longer wakes up ten times a second while nothing changes.
- Shift+click in the **Staged** list shown as a flat list (not as a tree) selects the files in
  between, as it does in the Unstaged list; it used to keep only the first file selected.
- CtrlGit no longer closes when the file of the open diff changes on disk (saved by an editor)
  while the caret or a selection is in the diff: the diff read again has no selection.
- *Go to file* no longer closes CtrlGit when a folder of the repository has a Chinese, Japanese
  or Korean name; a file's name after a folder in non-Latin letters ranks as a file name.
- A `config.json` CtrlGit can't read in full is no longer reset in silence: the status bar says
  which settings went back to their defaults and where the file as it was is kept
  (`config.json.bak`). A file saved in another encoding than UTF-8 keeps all its settings (only
  the wrong characters are replaced) and is kept byte for byte, where every setting used to be
  lost at the next save.
- A text file of more than 50 MB (a log or a dump left in the working tree) no longer makes the
  diff panel read it whole, which took several times its size in memory and could run the
  machine out of it: the panel says how large the diff is and reads it on **Show Anyway**.
  Binary files and images are shown as before.
- Staging, unstaging or discarding a file whose name is not valid UTF-8 (possible on Linux,
  shown with `�`) says so and suggests renaming it or **Stage All**, instead of Git's "pathspec
  did not match any files".
- A `config.json` written by a newer CtrlGit keeps its version number when this one saves it, so
  the newer version doesn't migrate its values a second time.
- **Force Push** with lease of a branch that has no upstream yet no longer overwrites the remote's
  branch of the same name whatever it holds: it checks, as for a branch with an upstream, that the
  commits there were once part of your branch, and refuses when someone else's would be deleted.
- Rewording the last commit (**Save Message**) changes only its message: what is staged stays
  staged instead of going into the commit.
- **Undo** after a stash, **Unstage All** or **Discard All** no longer says "Undid the reset"
  while changing nothing, and no longer blocks undoing the commit before: those change only files
  and are passed over.
- Reverting several commits that have the same date (common after a rebase) applies them newest
  first in the graph's order, as `git revert` does, instead of in the order they were selected,
  which stopped with conflicts git would not have. The same for a cherry-pick of a selection with
  a merge.
- **Stash selected files** stashes exactly those files: a name such as `pages/[id].tsx` was read as
  a pattern and stashed `pages/i.tsx` too.
- **Add to .gitignore** writes a pattern for exactly the file or folder chosen: for
  `pages/[id].tsx` it wrote `/pages/[id].tsx`, which left that file visible and silently ignored
  `pages/i.tsx` and `pages/d.tsx`. Brackets, `*`, `?`, `!`, `#` and spaces at the end are escaped.
- With `status.showUntrackedFiles=no` in your Git configuration, untracked files are hidden as
  `git status` hides them, whether CtrlGit reads the status in process or with Git; the two ways
  used to disagree, so new files appeared and disappeared from the list on their own.
- A file added with `git add -N` in place of one deleted (Git shows it as renamed in the working
  tree) no longer adds rows with a broken name and status to the list of changes.
- The external merge tool gets the base, ours and theirs versions as `git mergetool` writes them,
  through the repository's filters: a Git LFS file shows its content instead of its pointer, and
  line endings match the file being merged instead of making every line look changed. Leftover
  conflict markers are found after the tool also in a file that is not UTF-8.
- The files a new worktree copies from the main one (*Settings → Submodules & Worktrees → Copy files and folders*) keep
  their symbolic links as links: a link to a folder above was followed, and the repository was
  copied into the new worktree many times over before the copy failed. On Windows without
  Developer Mode, where links can't be made, a link to a file is copied as the file.
- Autosquash in the rebase editor puts a `fixup!` or `squash!` commit after the commit with
  exactly that subject, as git does, before one whose subject only starts with it; `fixup! <id>`
  finds its commit by id.
- With *Skip hooks when replaying commits* on, continuing a stopped rebase, cherry-pick or revert
  with a message typed in the box no longer runs the repository's hooks.

## [0.14.0] - 2026-11-06

### Added
- **Compare** shows images: each changed image has its before and after, small, with their
  sizes, in place of "binary content changed", above the text diff for an SVG. A click opens the
  image diff (2-Up, Swipe, Onion Skin, Fit / 1:1) in place of the stream; the arrow keys step
  through the files and Esc goes back. Either side can be the working tree, and a file in Git LFS
  is read from the local cache. Images past 64 megapixels or 64 MB have no preview but still open.
- **Auto-resolve with AI** in the merge tool: after a confirmation for each file, which says how
  much is sent and to whom and can show the exact text, the conflicts still open go to that
  recipient alone, never to another one after a failure. CLIs run with their tools off, in an
  empty folder, with the text on their standard input and a timeout; Antigravity is refused files
  and commands but keeps web search and subagents, which the confirmation says. Lockfiles and generated files never go, and neither do files
  of credentials or conflicts with a secret unless the model is on this computer. The request can
  be cancelled. The answers go in the Output on lines marked until reviewed, with a summary, a
  level of confidence, **Accept**, **Discard** and **Ask again…** per conflict, **Next to review**
  and **Reset**; saving with low confidence answers not reviewed asks first. Long files go in
  several requests, an answer cut off is asked for again in halves, and what came back stays if
  the rest fails. Settings has a **Model for Conflicts**, by default stronger than the one for
  commit messages, and **Conflict Instructions** for all repositories and for each one. CtrlGit
  checks each answer on its own, without a model: invented words, brackets that do not add up,
  repeated lines, a side left out; what it finds is listed and lowers the confidence shown, and
  saving says when an answer broke a JSON file. Nothing is ever saved or staged by it.
- The Output of the merge tool offers the words of the file as you type, as the file editor does.
- **Keep base version** in the merge tool, when one side deleted the file: it writes the file as
  it was before either side changed it, with its filters and mode, and stages it.
- An overview ruler beside the panes of the merge tool, with the conflicts, red until resolved and
  then green, and the matches of the search. A click takes A, B and the Output there.
- A divider between the panes and the Output of the merge tool: drag it to share the height, the
  choice is kept after a restart (`ctrlgit.conflicts.panesShare`), and a double click resets it.
- `F7` and `Shift+F7` go through the conflicts of the merge tool, as the ▲▼ arrows do, also with
  the cursor in the Output or in the find bar.
- `Ctrl+F` and a magnifier in the merge tool: a search in A, B or the Output, whichever is under
  the pointer, with the usual options and "N of M". Going through the matches brings the other
  two zones along, and `Esc` closes the search before the merge tool.
- A tick beside **A** and **B** in the titles of the merge tool: it takes that
  whole side for every conflict of the file, and ticking one and then the other keeps both, one
  after the other in the order ticked, which the title shows as *1st* and *2nd*. It replaces the
  *Take all* buttons and the *A only* and *B only* buttons of the output.
- Each conflict has a row of its own in A and in B with the same tick for that conflict alone,
  and the whole row of a line can be clicked, not only its box.
- **Combine** in the output's toolbar, when the two sides of a conflict have lines alike: the
  changes of both, those lines once.
- The merge tool steps through the conflicted files (`Alt+Up` / `Alt+Down`, *file 1 of 3*).
- More than one integrated terminal, in tabs: **+** after the tabs starts another shell, a click
  on a tab shows that shell and its ✕ ends it. The bin ends the shell in view, and with the last
  one the drawer closes; the arrow only hides the drawer.
- Compare steps through changes as the diff does: the arrows and `F7` / `Shift+F7` go to the next
  or previous change, on through the following files and around at the ends of the stream.
- *Settings → Diff & Blame → Default File List* (`ctrlgit.files.treeView`): Tree or Path is kept
  after a restart, and the header of every list of changed files switches it.
- A **Find** button (`Ctrl+F`) in the diff and the file view, and a **Save** button while a file is
  edited from the diff, as the file view and Compare have.

### Changed
- **AI commit messages** go to one recipient, which *Settings → AI Assistant* and the status
  bar name, and never to another one after a failure: with OpenAI and no key the diff could reach
  Codex, Copilot, Antigravity or Claude, whichever answered. CLIs run with their tools off, in an
  empty folder, with the diff on their standard input and a timeout. **Test Connection** takes the
  same route and names who answered.
- Antigravity is no longer chosen by default, as it keeps web search and subagents, and Claude
  and Gemini without a key no longer go through it. When chosen it runs in an empty folder with a
  timeout, is refused files and commands whatever its settings allow, gets the text on its
  standard input (as an argument on Windows), and Settings and the status bar say what it keeps.
- *Settings → AI Assistant*, once *AI Commit Assistant*, has a card for the provider, one for
  commit messages and one for merge conflicts, and shows only what counts with the chosen
  recipient: a CLI has no endpoint, token limit or temperature, and Copilot and Codex use their
  own model. The limit of what goes out for conflicts (100 KB) and for a commit message (32 KB, up from 12)
  and how long each waits are settings now, and the token limit reaches the 4000 the file allows.
- A commit message is not asked for when the changes hold a file of credentials or what is clearly
  a secret, unless the model is on this computer, as for conflicts.
- **GitHub Copilot** is a provider of its own: with Codex installed, even without a login,
  **OpenAI / Codex** always went to Codex and Copilot could not be reached.
- In the merge tool **A**, **B** and the **Output** scroll as one, from whichever of the three you
  scroll: the lines they share stay together, a conflict passes in all of them at once, and they
  reach both ends of the file together. Sideways too, with the same column of the text at the
  left edge of all three. Going to a conflict no longer glides the output there.
- Every repository keeps its own searches and filters, for as long as CtrlGit runs: the graph
  search, the path and branch filters, the refs and files filters, the commit message being
  written, the two sides of Compare and its filter, the Reflog's reference and filter, the
  encodings picked, the sidebar tab, the open tab and the graph's scroll position. They used to
  follow you to the next repository, a commit message or a Compare ref included; the repository
  list's filter, the console and Settings stay shared.
- The lines of A and B that are alike in a conflict sit on the same row, dimmed, so what differs
  stands out.
- The diff, the file view and Compare have one toolbar: the same actions with the same icon, name
  and place, the file's steps next to its name. Chevrons go from file to file and arrows move
  inside what is shown, in Compare and in the merge tool too.
- Blame, file history, the hex view and *Show Full File* have icons of their own: they shared
  theirs with search, the graph, the editor and *Expand All*.
- Controls that don't apply to what is shown are dimmed and stay in their place, instead of
  disappearing or doing nothing.
- The *Files* tab, like the other lists, folds with one button; the ✕ of every filter is inside the
  field, so typing moves nothing around it.
- The buttons of a diff's selected lines are shorter, *Stage (2)*, to leave the file's name its room.
- Terminals keep running when another repository is opened: each repository has its own, they are
  there as they were left on coming back, and they end only with the bin or when CtrlGit closes.

### Fixed
- A clone cancelled on Windows no longer leaves its folder behind when git's files stay locked for
  a moment after it stops.
- A renamed file scrolled to in **Compare** is diffed against its old name, where it could show
  as all new.
- The image diff says why a side couldn't be decoded, where its 2-Up said "File deleted".
- An image opened from **Files** shows as an image, with **Fit** / **1:1**, its size and its
  weight, where its bytes were shown as text. An SVG shows as an image too, and as text once
  edited or blamed; Edit and Blame are off for the other formats, which have no text.
- **File History** shows the image diff (2-Up, Swipe, Onion Skin) of each commit that changed an
  image, from the file view and from the diff, where it said "Binary content changed".
- The image diff's toolbar keeps its details from running over its buttons when it is narrow.
- A rebase stopping on a conflict no longer opens the merge tool, closes it and opens it again: a
  refresh read before git stopped is ignored.
- In the merge tool the empty rows of a conflict's shorter side have their full height again. At
  half height the lines below them slid out of line with the other pane, the end of the pane
  stayed black, and the coloured band of those rows piled up in patches while scrolling.
- Keeping both sides of a conflict no longer loses lines. Git moves the lines both sides open or
  close alike out of a conflict, so of two functions added at one place the output kept a single
  closing brace, and a blank line went the same way; a stretch shared by both split the conflict
  in two, and keeping both sides interleaved them. The merge tool now works out each conflict
  with both sides whole, as `git merge-file --diff3` does, without starting git. If the file was
  edited since git wrote it, or the two merges would differ, git's text is used as before.
- The merge tool opens as soon as git stops on a conflict, without waiting for the repository to
  be read again, which takes seconds on a long history.
- A line of `=======` inside the incoming side of a conflict no longer disappears from it.
- Keeping both sides of a conflict at the end of a file without a final newline no longer joins
  the two sides' last lines.
- The graph draws every stash, not only the 25 most recent ones, and its column grows by itself
  to show them, up to half of the view, until it is dragged to a width of your own.
- *Filter refs...*, *Filter files...* and *Filter repos...* keep a text each: typing in one no
  longer filters the others.
- **File History** opened from a commit's diff is the history of the branch that holds the
  commit: it was read from `HEAD`, so a file only another branch has came up with no commits at
  all. All the file's commits on that branch are listed, with the one the diff came from selected.
  The list says which branch it is, and when more than one holds the commit another can be
  chosen there.
- **File History** has no limit of 2000 commits: the commits appear as git finds them, the list
  reads on while you use it, and closing it ends the reading and frees its memory.
- **Blame** from a diff is of the version that diff shows: it always read the working tree's file,
  so a commit's diff was blamed with the wrong lines, and it failed for a file the working tree
  doesn't have. A file deleted by the commit, or in the working tree, is blamed as it was.
- **Blame** follows the diff that is open, as File History does.
- A line of a file that looks like git's blame output no longer shifts the blame around it.
- **File History** follows the diff that is open: stepping to another file or commit left the
  history of the one before on screen, and opening it again showed the same list, without the
  commits made since.
- In **File History** a copied file reads *copied from*, not *renamed from*, and its diff no
  longer shows the changes made to the original in the same commit.

## [0.13.0] - 2026-11-04

### Added
- *Working Tree* in the Compare tab's revision fields, and *Compare with Working Tree* in a
  commit's menu: a commit, branch or tag compared with the files on disk, uncommitted changes
  included (tracked files, as `git diff <rev>`). Saving a file from the edit mode shows its new
  diff.
- *Settings → Submodules & Worktrees → Files for New Worktrees* (`ctrlgit.worktrees.copyFiles`,
  `ctrlgit.worktrees.linkFolders`): untracked files such as `.env` are copied, and folders such
  as `node_modules` linked, from the main worktree into each worktree created; the Add Worktree
  dialog says what it will bring.
- An edit mode in the Compare tab: the pencil in the bar, in a file's header or *Edit File* in
  its menu opens the working-tree copy of the file in place of the stream, with *Save (Ctrl+S)*,
  the next and previous file (`Alt+↓`/`Alt+↑`) and *Comparison (Esc)* back to the stream at that
  file. It used to leave the tab for the Graph's editor.
- Several stashes, local branches, remote branches or tags picked together in the sidebar with
  `Ctrl+click` and `Shift+click` are dropped, deleted (or, tags, pushed) together from their menu
  or with `Delete`, after one confirmation; `Esc` drops the picks. Stashes go from the last one,
  as each drop renumbers the ones after it.
- A stash shown in the inspector is named (*stash@{1}*, with its message on hover) with **Apply**,
  **Pop**, *Branch from stash* and *Drop*, says which commit it was *Saved on* instead of listing
  git's index snapshot as a merge parent, and its row in the sidebar stays highlighted. The bar of
  a file's diff says where the file comes from: the stash, the commit, the two commits compared,
  the working tree or the staged changes.
- The Compare tab's revision fields list stashes too and are driven from the keyboard: `↓`/`↑`
  move through the list, `Enter` picks.
- *Compare with HEAD* in a commit's menu, *Compare '<branch>' with '<current>'* and *Compare with
  '<upstream>'* in a branch's, and *View: Compare Branches, Tags or Commits* in the palette.
- The Compare stream pins the header of the file being scrolled through to the top of the
  view, so a diff pages long always shows which file it is; the next file's header pushes it out,
  and its chevron, quick actions and menu work there too.
- Branch folders in the sidebar: every `/` in a branch name is a folder
  (`fix/ui/a` is `a` in `ui` in `fix`), under `LOCAL` and under each remote. Folders close and
  open with a click, show how many branches they hold, and have an eye that hides or shows all of
  them in the graph.
- Checkout with autostash: a checkout, or a branch created and checked out at a
  commit, that git refuses because uncommitted changes would be overwritten stashes them, checks
  out and applies them back on the branch, staged changes staged. A conflict leaves the files to
  resolve and the changes kept in the stash too. *Settings → General → Checkout*
  (`ctrlgit.checkout.autostash`, on by default).
- *Auto-Prune* setting (*Settings → General → Remote Updates*,
  `ctrlgit.fetch.autoPrune`, on by default): every fetch and pull passes `--prune`, removing the
  remote branches deleted on the remote. Off, git's own `fetch.prune` decides; pulls used to never
  prune and a remote's *Fetch* in the sidebar never did.
- *Collapse All Folders* / *Expand All Folders* button in the *Changed Files* header of a commit,
  a stash and two commits compared, in the working changes' header and in the Compare tab's
  *Changed Files* list, in tree view when there are folders. After *Collapse All* the folders of
  the next commit shown open closed too, until *Expand All*.
- Git LFS locks say whose they are (yours, or someone else's, and since when). Your own locks
  are released with *Unlock*; someone else's with *Force Unlock…*, after a confirmation, in the
  locks dialog and in *Settings → Git LFS*. *Lock (Git LFS)* / *Unlock (Git LFS)* in the Files
  tab's file menu lock a file before you change it.
- *Settings → Git LFS* says how many LFS files the checked-out commit has and how many are only
  pointers (never downloaded), with *Download Them*; and when git doesn't run the LFS filter in
  the repository (`git lfs install` never run), with *Initialize*. The page reads the server's
  locks again each time it opens, and on *Refresh*.

### Changed
- Long paths in the path view of the file lists, in the conflicts panel and in the headers of a
  diff are easier to read: the folders in a lighter grey, cut with "…" as far as they reach,
  and the file's name, with its extension, always whole. The whole path shows on hover.
- The graph lists a commit's title and, after it in a darker grey, the rest of its message when
  it has any (`Signed-off-by:`-like lines are left out). The WIP row shows the commit being
  written once it has a title.
- Stashes have no label in the graph, as they are not names of the history: their row keeps the
  purple node and dashed line, and its menu has what the label's had (*Hide Stash in Graph*
  included). In the graph, the sidebar and the inspector the title of a stash is the message
  typed for it, followed in a darker grey by what Git added (`On main`).
- Files are listed in the order people read names, `f2` before `f10`, in every file list and
  tree, in the Compare stream and when stepping through them with the keyboard, which all follow
  the same order.
- Deleting a remote branch from the sidebar asks first: it deletes the branch for everyone who
  fetches the remote. So does deleting a tag, which Undo can't bring back.
- The working changes' node at the top of the graph and its line down to `HEAD` are dashed, in
  the colour of the checked-out branch's lane instead of green, through every row in between
  when newer commits come before `HEAD`. A dashed line drawn across rows keeps one pattern
  instead of two dashes meeting at each row's edge.
- A changed-files folder holding the selected file can be closed: only stepping to a file with
  the arrow keys opens its folders.
- A failure in the status bar is shown in red and stays 15 seconds (as long as the pointer is on
  it); hovering shows the whole message, and a click opens the Git Console. The console's
  *Errors & Warnings* counts the commands that failed or said `warning:`, no longer every
  command that wrote its news on stderr (`git push`, `git checkout` always do).
- After *Hide all* on `TAGS` or `STASHES`, a single tag or stash can be shown again from its eye,
  as with branches; the others, and tags made later, stay hidden. The banner says "all tags but
  N".

### Removed
- Configuration keys CtrlGit never acted on (`ctrlgit.commandPreview`, `ctrlgit.identities`,
  `ctrlgit.fileBlame.everyFile` / `.format` / `.groupLines`, `ctrlgit.branches.format` /
  `.inputs`, `ctrlgit.worktrees.openIn`, `ctrlgit.lfs.enabled`) and the ones it stopped reading
  (`ctrlgit.pull.rebase`, `ctrlgit.submodules.updateOnCheckout` / `.updateInBackground`,
  `ctrlgit.clone.inBackground`). A `config.json` that has them still loads and keeps them.

### Fixed
- A commit that renames a file lists it once, renamed (`old → new`), instead of a deletion and
  an addition; a renamed or copied file with no change of content, or a change of mode alone,
  says so instead of showing an empty diff.
- Menus no longer offer what git would refuse or what does nothing: *Fast-forward* to a commit
  or a remote branch the checked-out branch is not behind, *Merge* and *Rebase onto* a commit it
  already contains, *Checkout (align with …)* of the branch already checked out and up to date.
- *Delete remote branch … from origin* names the branch's own remote.
- A tag's menu in the sidebar has *Delete Tag from Remote…* (it was only in the graph) and
  *Compare with '<current branch>'*.
- A merge, rebase, cherry-pick, revert, pull or stash that stops on conflicts says so ("Stopped
  on 1 conflicted file: resolve them…") instead of "Merge failed" with git's raw output.
- Quick Open and the Files explorer list files with accents and other non-ASCII names by their
  real names (they were quoted by git and could not be opened), and no longer list submodules
  as files; the file history of such a file works too.
- The Git Console no longer flags as errors git's "no" answers (a config key not set, a commit
  not an ancestor).
- *Settings → AI Commit Assistant*: the convention choices wrap instead of pushing the page out
  of the panel, which hid the Max Response Tokens and Temperature sliders. Slider values read
  "300 tokens", "30 days".
- *Settings → Git LFS*: without git-lfs installed its buttons are off instead of failing.
- The LFS *Prune retention period* is used: pruning (by hand, from the palette, or Auto-prune)
  keeps the objects of the commits of that many days, where it ran `git lfs prune --recent`,
  which ignores any retention. Auto-prune also runs after a pull or a fetch, as its setting says,
  and only in repositories that use LFS.
- A push stopped by Git LFS locks names the locked files and who holds them ("Push stopped by Git
  LFS locks: art/hero.psd - Alice…"); the files were only in git's standard output, which the
  message left out.
- Checking out an Azure DevOps pull request without the `az` CLI checks out its source branch,
  tracking the remote one, as `az repos pr checkout` does; it fetched the `refs/pull/<n>/merge`
  preview of the merge, which is not the pull request's own commits and is gone once the pull
  request is completed. A completed pull request whose branch was deleted says so.
- *Test Connection* for Azure DevOps works: it asked for a version of the API that Azure only
  serves as a preview, so it failed with HTTP 400 even with a valid token. A token a public
  organization doesn't accept is reported as such, not as "Connected as Anonymous". A rejected
  token's message names the scope each service needs (GitHub `repo` or *Pull requests: Read*,
  GitLab `read_api`, Azure DevOps *Code: Read*) and no longer mentions a login page that wasn't
  there.
- On GitLab, the merge requests' menus, dialog and messages say *Merge Request* and number them
  `!12`, as GitLab does, where they said *Pull Request* and `#12`.
- A signature git can't check (a GPG key not imported, or no `gpg.ssh.allowedSignersFile` for SSH
  signatures) says how to make it checkable, in the commit details, the graph and the tag
  dialog, which called it a verification error in red.
- A file stored in Git LFS is compared as itself, read from the local LFS cache: images show in
  the image diff, other files in the hex view, where the LFS pointers git stores were shown.
- The Clone dialog no longer warns that the destination is not empty before a folder name is
  given.
- The external editor is named by its program in menus, the toolbar and messages ("Open in
  subl"), not by the whole command set in Settings (its folders and arguments).
- The sidebar's Pull Requests section shows why they could not be loaded in full, wrapped,
  instead of cut after 36 characters, and says to run `gh auth login` / `glab auth login` when
  that is what is missing.
- In Compare, the arrow keys step through the files in the order the changed files list shows
  them (only the ones its filter matches, not those in folded folders) and the list scrolls to
  keep the file stepped to in view; it used to stay put while the selection went off screen.
- A Compare revision being typed is compared once `Enter` is pressed, an entry is picked or the
  field is left, not at every key (each one ran a failing `git diff`). A comparison that fails
  says why in place of the files instead of *No differences*, and the list of references shows
  in full instead of cut after two rows.
- The graph's lanes keep their width before *Author*, *Date* and the hash do: in a narrow window
  with several branches and stashes the commits' dots were cut off at the column's edge.
- The Reflog selects an entry, not every entry of its commit, so the arrow keys move one entry
  at a time; the selection stays on its entry when new ones arrive.
- `Esc` with a menu open closes just the menu.
- Side by side, the Compare tab had a slide bar at the end of each file only, so reading the end
  of long lines in the middle of a long file meant scrolling to its end and back. One slide bar
  fixed under the view now moves every file's two sides, as in unified, and so does the wheel
  sideways.
- The inspector stuck out a few pixels past the right edge of the window, cutting off its right
  edge: the headers of the changed files and of the working changes were wider than the panel.
- With a branch, tag or stash hidden, deleting a branch emptied the graph (only the uncommitted
  changes stayed) until *Show All*: the graph walked the branches loaded before the deletion, and
  git refused the deleted one. It now walks the branches there are when it is read, so a branch
  created or fetched since is shown as well, and a soloed branch's pruned upstream no longer
  empties the solo view.
- A hidden branch renamed stays hidden under its new name, as do the hidden branches of a remote
  renamed, and hidden branches, tags and stashes that no longer exist are forgotten instead of
  being counted in the *Elements hidden* banner.
- A hidden branch checked out lost its label in the graph while its commits were shown: the
  checked-out branch is now always labelled.
- What a repository hides in the graph is kept per repository (`ctrlgit.graph.hiddenRefs`):
  switching tabs or repositories used to show everything again — and a graph cached
  while something was hidden came back still missing those commits, with no banner and no
  *Show All* to bring them back — and a restart forgot it.

## [0.12.0] - 2026-11-03

### Added
- A detached HEAD has its own label in the graph: after checking out a commit or a tag, in a
  submodule, or during a rebase, a `✓ HEAD` label drawn like the checked-out branch's marks the
  commit the working tree is on, in the Branch / Tag column (or before the message). Right-click
  it to create a branch or a tag there.
- Branch / Tag column in the graph: each commit's branches and tags are left of
  the graph, joined to the commit's node, instead of in the commit message column. A commit with
  several labels shows the checked-out branch first and a `+N` counter; hovering lists them all,
  each with its menu, double-click and drag and drop. A narrow column shortens the name, then
  shows its icon; collapsed, the number of labels. Toggle it from the column headers' menu or
  *Settings → Graph View* (`ctrlgit.graph.showRefs`, `ctrlgit.graph.refsWidth`).
- Multi-repository workspace tabs: top horizontal tab bar for switching between multiple open
  repositories, with branch indicators, dirty state indicators, close buttons, and keyboard
  navigation (`Ctrl+T` to open/new tab, `Ctrl+W` to close tab, `Ctrl+Tab` / `Ctrl+Shift+Tab` to cycle tabs).
- Multi-provider AI commit assistant: auto-generates Conventional Commit messages with summary
  and bullet points from staged changes (or working tree changes). Supports zero-config
  Antigravity (`agy`) CLI bridge, Claude Code (`claude`) CLI bridge, Gemini, OpenAI / Copilot, local
  Ollama, and custom BYOK HTTP endpoints. Includes asynchronous test connection with live feedback in Settings.
- Git LFS complete management: dedicated Settings category (*Settings → Git LFS*), system binary detection,
  repository initialization, auto-prune on background fetch or pull (`ctrlgit.lfs.autoPrune`),
  retention threshold (`ctrlgit.lfs.pruneOlderThanDays`), tracked pattern manager (`.gitattributes`),
  and active file lock inspection and remote unlocking.
- Command Palette & Quick File Open: `Ctrl+Shift+P` opens the Command Palette with fuzzy search across
  all Git actions and UI toggles; `Ctrl+P` opens Quick File Open to instantly search and view any
  tracked repository file.
- Git Reflog recovery explorer: `Ctrl+H` opens the full Reflog recovery timeline with branch/HEAD selector,
  dynamic column alignment, and 1-click checkout, branch creation, reset (soft/mixed/hard), and patch export.
- Visual image diffing: GPU-accelerated side-by-side (2-up), interactive draggable swipe comparison,
  and opacity-controlled onion skin modes for PNG, JPG, SVG, and WEBP.
- Hex and binary diff viewer: side-by-side 16-byte hex chunk diffing with byte-level modifications highlighted
  and ASCII preview column for non-image binary files.
- Commit signature verification badges: parse and display cryptographic GPG and SSH verification badges on graph canvas commits.
- GitHub and GitLab pull/merge requests bridge: automatically inspects, filters, and checks out PRs/MRs
  via `gh` and `glab` CLI with REST API and keychain credentials fallback.
- Drag-and-drop commit squashing, fixup creation, autosquash rebase, and interactive rebase editor.
- Format-patch, apply/am patch, and git archive export dialogs.
- Remote management in sidebar: add remote, edit URL, rename, remove, and prune branches.
- Submodule management in sidebar: add submodule, deinit, and sync.
- Index flags: inspect and toggle `assume-unchanged` and `skip-worktree` on working tree files.
- In-place file editor with target line and cursor preservation when transitioning from diffs or blame.
- Synchronized horizontal scrolling in Side-by-Side diff views: Both panes (base/original and head/modified) in Side-by-Side mode—including the main diff viewer in Inspector, embedded side-by-side diff in Compare view stream, and the 3-way conflict merge editor—now scroll horizontally in exact lockstep. Navigating via trackpad, mouse wheel (or Shift+wheel), keyboard caret revelation, or dragging either pane's horizontal slide bar immediately and synchronously moves both columns, preserving column alignment and indentation readability across both sides.
- 1-Click Reference Hide/Show (Eye Toggles): Section-level eye icons for `LOCAL`, `REMOTE` (and remote groups), `TAGS`, and `STASHES`, as well as individual 1-click eye icons on each branch, tag, and stash row in the sidebar to instantly hide or show references from the graph canvas.
- Cross-Branch Drag and Drop Actions: Dragging any local branch onto a remote branch or remote header opens an intuitive drop menu offering *Push*, *Push and set upstream*, *Force Push with lease*, *Compare*, *Create Pull Request*, and *Rebase*. Dragging a remote branch onto a local branch offers *Fast-Forward*, *Merge*, *Rebase*, and *Compare*. Dragging a remote branch onto the `LOCAL` header creates and checks out the tracking branch.
- Cloud & Forge Integrations: Dedicated *Settings → Cloud & Forge Integrations* category with full credentials and Personal Access Token (PAT) management for GitHub, GitLab, Azure DevOps, and custom enterprise hosts; live asynchronous connection testing with user feedback; support for on-premise TFS / Azure DevOps Server with custom ports and IIS virtual directories; and self-signed SSL certificate fallback (`-k`).
- Diff File and List Keyboard Navigation: Fluid keyboard stepping with `ArrowUp` / `ArrowDown` and `Alt+Up` / `Alt+Down` through changed files in the Inspector (commit diffs and WIP changes), previous/next file chevron buttons in the diff top bar and blame view, with automatic folder expansion and auto-scroll (`scroll_to_me`) to keep the active file in view. Keyboard arrow navigation also extended to Compare view, Reflog view, and Settings categories.
- Pull Request Sidebar Filters, Active Count Badge & Settings: Quick status filter toolbar (`[Open]`, `[All]`, `[Merged]`, `[Closed]`, and `[Drafts ✓]`) in the sidebar; dynamic section header count badge reflecting the active filter; progressive pagination with `➕ Show more` and `🔍 Browse All...`; and global display preferences in *Settings → Cloud & Forge Integrations* (default status filter, sidebar limit, and draft PR inclusion).
- Author avatars on the graph: each commit is a round avatar in a ring of its
  lane's colour (merge commits stay small dots), with the picture the author set on Gravatar,
  their GitHub account's for GitHub's private addresses, or their initials. The commit details
  show the same picture. Pictures are downloaded only for the authors on screen, with one `curl`
  through git's proxy, and kept for a week; offline the initials stay. *Settings → Graph View →
  Author Avatars* turns the avatars (`ctrlgit.graph.avatars`) or the downloads
  (`ctrlgit.avatars.download`) off.
- Stage, unstage or discard a single hunk with one click from the buttons on its diff banner.
- *Add to .gitignore* in the right-click menu of working changes: the file, its extension or
  its folder.
- Filter the graph by a file or folder (*Filter Graph by this File*, or the path filter box):
  only the commits that touch it are shown, joined by dashed connectors where commits are
  skipped; Esc or ✕ clears it.
- *Sign-off* and *GPG Sign* toggles in the commit box, also in the Command Palette.
- Annotated (with a message) and signed tags from *Create Tag*, and *Tag Details* to read a
  tag's message, tagger and signature.
- Stash only the selected files, edit a file in place from the File and Compare views, and
  reveal a file in the file manager from its right-click menu.

### Changed
- Settings categories expanded with dedicated *Git LFS*, *AI Assistant*, and *Cloud & Forge Integrations* sections, with cached state, asynchronous connection testing, and zero OS calls per frame.
- Isolated `Scope::Muted` from `Scope::Visible` in git reference ranking and graph generation so hiding references reliably excludes them from canvas lane calculation without corrupting branch head visibility.
- Improved Azure DevOps and Git forge REST API client with URL normalization (supporting HTTP, custom ports, IIS virtual directories, and TFS collections), pre-emptive Base64 HTTP Basic authentication, and actionable diagnostics for IIS HTML redirects (HTTP 401/403/404/203).
- Reflog and Command Palette results lists now use `show_rows` virtualization and cached filter indices for smooth 60 FPS scrolling and instantaneous response.

### Fixed
- The integrated terminal can no longer be dragged taller than the console drawer.
- A long commit subject or message scrolls within its own area in the inspector, so the
  authors, parents and changed files stay in view.
- The submodule status badges (`synced`, `↑1`, …) are no longer cut at the sidebar's edge under
  a long pull request list: the *Show N more / Browse All…* row, and the other button rows in
  the sidebar, wrap instead of widening it.
- A repository opened through a symlinked folder (on macOS, anything under `/tmp` or `/var`) or
  a Windows short name no longer lists its own worktree as a linked one, and a rebase or merge
  stopped in a linked worktree is reported again.
- The window no longer freezes while a Git LFS button in *Settings → Git LFS* runs (prune,
  pull, fetch all, track, untrack, unlock, initialize: most of them go to the server), while a
  tag's details are read (checking its signature runs gpg, which may ask a keyserver), or while
  the two versions of an image or binary file are read and decoded for the image or hex diff.
  They now run in the background: the LFS buttons wait for the answer, the diff shows that it is
  loading.
- Fixed independent horizontal scroll desynchronization in Side-by-Side diff view and 3-way conflict editor, preventing code indentation misalignment when reading long lines.
- Fixed text overlapping in sidebar row headers when status badges and eye toggle icons coexist.
- Fixed JSON parse error (`expected value at line 1 column 1`) when connecting to on-premises Azure DevOps Server or TFS behind corporate IIS redirects.
- Fixed sidebar Pull Request list truncation by introducing explicit status filtering and pagination controls instead of an unindicated 25-item slice.
- Removed CLI conflicts between model names and effort flags in Antigravity CLI (`agy`).
- Prevented header and column text overlap in Reflog explorer, Diff viewer, and Blame view across variable window widths.
- Centered main navigation tabs on the window regardless of repository path length.
- *Apply Patch* with *3-way* reported an error although git had applied the patch (git says
  "Applied patch … cleanly" on its error output), and so did a patch git applied with a
  whitespace warning: git's exit status decides now.
- *Force Push (with lease)* from dragging a branch onto a remote branch used a bare
  `--force-with-lease`, which the background fetch makes pass: it could delete a colleague's
  commits. It now checks, as the toolbar's push does, that the remote's tip was part of the
  branch, and names it in an explicit lease.
- *Create fixup! / squash! Commit* skipped the repository's hooks (`--no-verify`) and, with
  nothing staged, silently committed every tracked change: it now commits the staged changes,
  with the hooks, as `git commit --fixup` does, and the menu entries appear when something is
  staged.
- Checking out a pull request without `gh`/`glab` reset an existing `pr-<n>` branch
  (`checkout -B`), losing the commits made on it; the branch is now only created or moved
  forward, and a diverged one is refused with a sentence.
- The graph's *Verified* badge was shown for every signed commit without checking it (with
  in-process reads), while with them off every refresh ran gpg on every signed commit of the
  history. Signatures are now checked by git only for the signed commits on screen, on a
  background thread, and a valid signature from a key that is not trusted shows *Signed*, not
  *Verified*. The badge is a lock before the subject (its word in the tooltip), so it no
  longer pushes the message out of its column.
- The Reflog showed the commit's date and author instead of when and by whom the reference
  moved, re-ran `git reflog` on every frame when the reflog was empty or could not be read, and
  did not follow a commit or checkout made meanwhile.
- In the Compare tab, ↑/↓ moved two files per press; in the graph, ↑/↓ over the inspector moved
  both the file and the selected commit; the arrows also acted behind open dialogs and menus.
- Hiding a stash from the graph remembered it as `stash@{n}`, which names another stash after
  the next stash or pop, and the in-process graph did not hide it at all: stashes are hidden by
  commit id now.
- Opening a submodule that was not cloned yet cloned it on the UI thread, freezing the window,
  and ignored a failure; it is cloned in the background and opened when done.
- *View Git LFS Locks* and the *Git LFS* settings page asked the LFS server (`git lfs locks`) on
  the UI thread; they read it in the background now.
- `rerere.enabled` and `commit.gpgSign` are read from the configuration git reads (XDG,
  system, includes), not only `.git/config` and `~/.gitconfig`.
- Search filters `since:`/`until:` use the local day, as `git log --since` does, not UTC.
- The hex viewer compares the first 4 MB of each side of a binary (and says so) instead of
  building every byte of a large file into memory on the UI thread.
- *Create Pull Request* opens the forge of the target branch's remote (a fork's `upstream`),
  with branch names encoded in the URL, and says when the browser can't be opened.
- *Prune All Remotes* runs one `git remote prune` for all remotes.
- The default Claude model of the AI assistant is `claude-haiku-5-5` (Claude 3 models, retired,
  are replaced on load).

### Security
- A saved forge token was sent to any server whose name *contained* the configured one
  (`github.com.example.net`, any host with "gitlab" in its name); tokens are now matched to
  the exact server, and `GITHUB_TOKEN`/`GITLAB_TOKEN` from the environment go only to the
  server their CLI uses them for (`GH_ENTERPRISE_TOKEN` for other GitHub servers).
- Forge requests no longer retry with certificate checks off (`curl -k`) when a server's
  certificate is not trusted: that sent the token to whoever answered.
- Tokens and AI API keys are no longer passed on curl's command line (readable by other users
  with `ps`): curl reads the request from its standard input. Gemini's key goes in a header,
  not in the URL.
- *Add Submodule* allows git's `file` transport only for a URL that is itself a local path.
- Forge Personal Access Tokens and the AI assistant's API key were saved in plain text in
  `config.json` (and copied into its backups). They now live in the system's keychain (Secret
  Service, Keychain or Credential Manager, service *CtrlGit*: `forge:<host>`, `ai:<provider>`),
  written on a background thread only when they change; those of an older `config.json` are
  moved there at startup and removed from the file and its backups. Exported settings no longer
  carry them. When the keychain can't be reached they are kept for the session only, and
  Settings says so. Each AI provider now has its own key.

## [0.11.0] - 2026-10-30

### Added
- An integrated terminal: **Terminal** in the status bar slides a shell up over the bottom of the
  graph, in place of the Git console, started in the root of the open repository or submodule
  (a new one starts when another is opened). Its keys go to the shell, not to CtrlGit's
  shortcuts; drag to select and Ctrl+C to copy (Ctrl+C with nothing selected interrupts), drag
  its top edge to resize, and the ✕ slides it away. The toolbar's Terminal still opens the
  system terminal.
- *Settings → Graph View → Date format / Time* chooses how the graph's Date column writes a
  commit: `yyyy-mm-dd` (default), `dd/mm/yyyy` or `mm/dd/yyyy`, optionally followed by the time
  as 24-hour `HH:mm` or 12-hour `hh:mm AM/PM` (`ctrlgit.graph.dateFormat`,
  `ctrlgit.graph.timeFormat`).

### Changed
- Debug builds (`cargo run`) compile the dependencies optimised: unoptimised, gix read the
  history several times slower than `git`, so in-process reads made a debug build slower than
  with git alone (5 000 commits of GIMP: 7 s, 0.9 s with git; now 0.3 s either way).
- The left sidebar also steps aside in the Compare tab, as it does while a file's diff is open,
  and comes back with the graph; `Ctrl + Shift + B` shows it for that comparison (*Settings →
  Appearance → Hide Left Sidebar in File Views*).
- New default proportions: the interface text is 16 px and the code 14 px, and the zoom counts
  from a larger base, so 100% is the former 110%. Settings saved with the old defaults (120%,
  13, 12) take the new ones; any other zoom keeps its size on screen and shows its new
  percentage. The font sizes go up to 22 (interface) and 24 (code). `Ctrl +` / `Ctrl -` /
  `Ctrl 0` step the zoom by 10% and reset it to 100%.
- Rows, column headers, badges, chips, the status bar and icons grow with the interface font
  size instead of keeping sizes made for 13 px text.
- The surfaces are layered: the side panels and the toolbar above the graph
  share a lighter color that frames the darker graph, diffs and settings, between the deeper
  title and status bars; the active Graph / Compare / Changes tab takes that color and opens
  into the toolbar. Every theme has the new *Side panels and toolbar* color (`chrome` in
  `ctrlgit.ui.customTheme`); a custom theme saved without it derives it from its background.
- Solo mode also shows the stashes made on a commit of the soloed history, in the graph like
  any other stash, and they can be selected as usual.
- `Shift + Click` in the graph selects only the commits in the history of the
  newer of the two clicked ones: the commits of other branches drawn in between are left out.
- Two selected commits (`Ctrl + Click`, on any branch) are compared with each other, from the
  older to the newer, instead of showing the changes of both from the parent of the older.
- Scrolling to the end of the graph loads the next 500 commits by continuing the history where
  it stopped, in the background, instead of reading the whole repository again with a larger
  limit and laying out every row again: reaching the end of a 30 000-commit history takes a
  fraction of the time, and the graph no longer stutters at each page. Selecting a commit past
  the loaded ones loads the pages up to it the same way.
- *Initial Commits to Load* (*Settings → Graph View*) goes up to 50 000 commits (it stopped at
  5 000), on a logarithmic slider; *Preferences* accepts the same range.

### Fixed
- Text drawn over other text or cut at larger interface font sizes: branch and tag chips in the
  graph (they guessed their width from the number of characters), the date, hash and header
  of the graph's columns, the Git console's time, duration and status columns and its toolbar,
  the working-changes header over its *Path* / *Tree* buttons, the Settings header over *Exit
  Settings*, file and folder rows, and the commit button pushed under the status bar.
- The credentials dialog shows the account as it was typed (`me@mail.com@github.com`), not
  percent-encoded as git writes it (`me%40mail.com@github.com`).
- With a commit selected, every frame walked the whole loaded history to know whether the
  commit is on the checked-out branch (for Reword): 8 ms a frame on 50 000 commits, past the
  frame budget on every mouse move. It is found once per commit, HEAD and history.
- Coming back to the Compare tab after jumping to a file near the end of the comparison could
  leave the view on another file, whose diff then filled it: the slide bar under the stream
  appearing or leaving moved the view by its height, which was taken for scrolling.

## [0.10.0] - 2026-10-28

### Added
- *Create Worktree...* in the right-click menu of local and remote branches.
- HTTPS credentials a remote accepted are saved in the system's keychain (Secret Service on
  Linux, Keychain on macOS, Credential Manager on Windows) and not asked again after a restart,
  until the remote refuses them. *Settings → Git & Identity → Save credentials in the system
  keychain* (`ctrlgit.git.saveCredentials`, on by default) and **Forget Saved Credentials**.

### Changed
- **Add Worktree** asks what to check out (a branch, a remote branch, a tag or a commit), the
  branch to create there, and the folder, which is now optional: by default the worktree goes
  next to the repository, in `<repo>.worktrees/<branch>` (the existing
  *Worktree folder pattern* setting). A branch already checked out elsewhere is said before Git
  refuses it, and the submodules of the new worktree are cloned recursively (an option of the
  dialog, on when the repository has submodules).

### Fixed
- A user name and password (or token) typed for an HTTPS remote is no longer asked again for
  every submodule, fetch or repository of the same host and account: CtrlGit remembers what the
  remote accepted while it is open (in memory, after your own credential helpers) and forgets it
  when the remote refuses it.

## [0.9.3] - 2026-10-28

### Fixed
- Side by side, a selection on one side takes the rows with no line on that side too (lines
  added or removed only on the other side): *Stage/Unstage/Discard
  Selected Lines* no longer skip them. A drag or a `Ctrl`+click on such an empty row takes that
  row, rather than the line above it, and the empty rows inside a selection are marked.

## [0.9.2] - 2026-10-28

### Fixed
- The changed parts of a diff's lines are marked more precisely, with whitespace shown or
  hidden: a line only indented anew keeps its counterpart and shows just the whitespace it
  changed, long blocks are compared with the same algorithm as short ones, tabs are compared
  as written instead of as spaces, and with whitespace hidden the lines inside a change
  spanning several lines are marked from their start, indentation included.

## [0.9.1] - 2026-10-27

### Changed
- Syntax colours of long files and diffs come several times sooner: the first lines are
  coloured within about a tenth of a second, and a document of more than 1,000 lines is
  coloured on the other cores too (1.4–2.6× faster on a 4-core laptop, the same colours).
- Opening a conflict, a refresh and a diff look at git's configuration files once instead of
  once per read: opening a conflict opens 7 files instead of 63, a full refresh 7 instead of
  70, which matters on Windows machines whose antivirus inspects every file opened. A change
  to those files made outside CtrlGit is still seen by the next action.

## [0.9.0] - 2026-10-27

### Added
- **Apply This File from Stash** in the right-click menu of a stash's files: brings back only
  that file's changes (or untracked file) and keeps the stash, merging in three ways when the
  file has changed since.
- **Interface Font Size** (*Settings → Appearance*, `ctrlgit.ui.fontSize`, 10–18 px, default
  13): the text of toolbars, lists, panels and menus apart from the code's (*Editor → Font
  size*), to balance the two; the zoom still scales both.
- The Compare tab has the diff view's overview ruler on the right of its stream (removed and
  added rows of every file drawn so far, a click or a drag scrolls there) and its **Word Wrap**
  (`Alt+Z`), with a slide bar under the stream for long lines in the unified mode.
- Side by side, the rows a selection or the caret covers on one side are marked on the other
  side too, by mouse or keyboard, as the lines that staging takes with them.
- The interactive rebase editor has **Edit** (`E`: stop at a commit to amend it, then
  Continue), **Fixup** (`F`: combine with the commit below, keeping its message) and a command
  run after any commit (**+ exec**, `X`), as in `git rebase -i`.
- **File** in the diff header shows the whole file: a working-tree file can be edited and saved
  (`Ctrl+S`) in place, with line numbers, syntax colours, completion from the words of the
  file, indentation kept on Enter, Tab / Shift+Tab on a selection and brackets that close
  themselves; a commit's file is shown as committed.
- **File History** next to Blame, in the diff and the file view: the commits that changed the
  file, followed across renames, with the file's diff in the one selected.
- Syntax colours in diffs, the Compare tab and the file view, for about 200 languages (the
  grammars of Sublime Text and `bat`), in dark or light colours to suit the theme.
- The left sidebar steps aside while a diff, a file or its history fills the centre, and comes
  back with the graph (`Esc`), unless *Settings → Appearance → Hide Left Sidebar in
  File Views* is turned off.
- **Push To…** and **Pull From…**: push the current branch to a remote branch you name (another
  name included, optionally making it the upstream), or pull a branch of any remote without
  changing the upstream.
- Git and SSH can ask you what they need while they run, in a CtrlGit dialog: the user name
  and password (or token) of an HTTPS remote without a credential helper, the passphrase of an
  SSH key not loaded in `ssh-agent`, and whether to trust an SSH host met for the first time
  (with its fingerprint). These used to fail at once. What you type goes to git and nowhere
  else: it is not logged. The background fetch still never asks: a remote that needs an answer
  is skipped until you fetch, pull or push yourself.

### Fixed
- With a custom git executable, the built-in reader (gitoxide) kept on reading in process with
  the system configuration of that git, instead of handing every read to git.
- Opening a diff with large modified blocks side by side, or scrolling such files into the
  Compare stream, no longer stalls the window while the blocks are lined up: past a few
  milliseconds of comparison they are lined up in the background and the line in view stays put
  (a side-by-side click on a large Rust diff: 44 ms → 10 ms at worst).
- Side by side, a line inserted in the middle of a modified block pushed every following line
  out of line, so lines that had hardly changed sat on different rows and the whole block
  looked changed. Now each line faces its counterpart.
- Thin lighter lines showed between consecutive changed lines of a diff, and between the
  highlights of their changed words; rows and highlights now join edge to edge.
- Resizing the window with word wrap on, turning word wrap on or off, switching between
  side-by-side and unified or showing the whole file moved the diff to another part of the
  file. The line at the top of the view now stays there.
- Pushing a branch whose upstream has another name (a `feature` branch created from
  `origin/main`) failed with git's *upstream branch ... does not match* error. CtrlGit now asks
  where to push: to the upstream, or to a branch of the same name that becomes the upstream.
- Staging, unstaging or discarding some of the lines of a block of modified lines put them in
  the wrong place: staging the first of two modified lines left the index with the old second
  line before the new first one. A removed line and the added line beside it now stay
  together, so each change lands where its row is.
- In the side-by-side diff, selecting a modified row on one side took only that side (just the
  removed line, or just the added one), leaving the other half of the change behind; a row is
  now taken as a whole.
- Selected lines of files with CRLF line endings could not be staged, unstaged or discarded
  (`git apply` did not find them): the `\r` is now kept in the patch.
- Ctrl+Z (and Ctrl+Y / Ctrl+Shift+Z) pressed in the commit message, the conflict editor's
  output or any other text field also ran Undo, which reset the branch to before its last
  commit. In a text field they now only undo and redo the typing.
- Undo moved HEAD back to its previous position whatever had moved it. During a merge,
  rebase, cherry-pick or revert stopped at a conflict this threw the operation away (its
  resolved files included) and left the branch one commit behind; after a pull, a merge or a
  rebase it left the other side's changes in the folder as if they were local edits. Undo and
  Redo are now refused while an operation is in progress, and Undo only takes back a commit, an
  amend, a reset or a checkout. An undone commit's changes come back staged (`reset --soft`)
  instead of unstaging everything; an undone hard reset brings the files back.
- Discard in the list of unstaged files also threw away the staged changes of the same file.
  It now restores the file from the staging area, which is left as it is.
- *Force with Lease (Safe)* overwrote commits pushed by others: the background fetch updates
  `origin/*`, so a plain `--force-with-lease` always passed. It now refuses when the remote
  branch has commits your branch never contained (what `git push --force-if-includes` checks,
  with any git version). A push rejected because the remote has new commits now offers *Pull*
  first, with *Force Push…* as a second, explicit step; a push refused by the server (a
  protected branch, a hook) only shows the server's message.
- Editing the message of an older commit could change the files of the commits after it: they
  were replayed with `rebase --rebase-merges`, which merges again, so a merge made with
  `-s ours` or fixed by hand came out different. The commits are now written again with their
  own trees and messages, only the parents changed; the folder and the staging area are not
  touched.
- A commit git refused (a `commit-msg` or `pre-commit` hook, a missing identity, a signing
  failure) lost the message typed for it: the box was emptied on click. The message now comes
  back when the commit fails.
- Ticking *Amend* left the message box empty, and whatever was typed replaced the last
  commit's message. It now starts from that message, and warns when the commit is already
  pushed (amending it will need a force push).
- Checking out a remote branch whose local branch had diverged reported success while the
  fast-forward had failed, and clicking `upstream/main` fast-forwarded a `main` that tracks
  `origin/main`. The local branch is now moved only when it tracks that remote branch and has
  no commits of its own; otherwise the status bar says it has diverged, or which branch it
  tracks.
- Pull ran three different commands depending on where it was started (the branch menu's
  *Pull (fast-forward)* actually rebased), and `--rebase` overrode the git configuration,
  flattening local merges with `pull.rebase=merges`. Every Pull now follows the new *Pull mode*
  setting, which by default does what git is configured to do (a merge when nothing is set,
  without git ≥ 2.33's "divergent branches" error), and its label says which.
- *Compare these two commits* picked the base at random, showing additions as removals half of
  the time; the older commit is now always the base.
- Commit search read the query as a regular expression: `[WIP]` found every commit with a w, i
  or p, and `[fix` found nothing. It is now plain text.
- With git in another language (`LANG=it_IT.UTF-8`), CtrlGit did not recognise the errors it
  reacts to: no offer to force-delete a branch that is not fully merged, to remove a stale
  `index.lock` or to skip an empty cherry-pick. git now runs with its messages in English
  (`LC_MESSAGES=C`), the rest of the locale unchanged.
- Revert and cherry-pick of a merge commit failed (*is a merge but no -m option was given*).
  They now ask which parent's side to keep (parent 1, the branch it was merged into, by
  default) and pass `-m`. *Revert* of ordinary commits no longer ends with "..." since it opens
  no window.
- Lines starting with `#` (`## Summary`, `#123 fixed`) were cut from messages typed for a
  reword, a merge commit or a continued rebase, cherry-pick or revert, and from the message
  shown while one is stopped. Messages typed in CtrlGit are now recorded as typed
  (`--cleanup=whitespace`); only the `# Conflicts:` block git appends is left out, read with
  `core.commentChar`.
- A heading underlined with `=======`, or conflict markers quoted in an indented example,
  blocked *Mark resolved*. Markers are now read as `git diff --check` reads them, with the
  `conflict-marker-size` attribute; a file that still has some can be staged anyway after a
  confirmation.
- Pushing or deleting a tag always used `origin`: it failed in a repository without one and
  went to the wrong place in a fork. Tags now go to the remote the branch pushes to, and the
  confirmation names it.
- An error of `git diff` showed as an empty diff (*Binary file or no differences*); the diff
  panel now shows git's error.
- Selected lines of a file with a tab in its name could not be staged (`git apply` read the
  name only up to the tab): such names are now quoted in the patch, as git writes them.

### Changed
- Rebase, cherry-pick and revert run the repository's hooks, as git does; they used to skip
  them all. When a hook stops a replay (one that needs a branch name, or the branch's issue
  id), the conflicts panel offers *Continue without hooks*; *Skip hooks when replaying
  commits* (`ctrlgit.git.skipHooksWhenReplaying`, off by default) skips them every time.
- Submodules are no longer updated (`git submodule update --init --recursive`) after every
  checkout, which cloned submodules left out on purpose and detached the HEAD of submodules
  being worked on. As in git, they follow `submodule.recurse`; *Update submodules after
  checkout* (off by default, `ctrlgit.submodules.updateAfterCheckout`) runs
  `git submodule update` on the initialised ones and reports the outcome.
- The *Pull with rebase* setting (`ctrlgit.pull.rebase`, on by default) is replaced by
  *Pull mode* (`ctrlgit.pull.mode`): *As configured in Git* (default), *Merge*, *Rebase* or
  *Fast-forward only*.

### Security
- Rebases, cherry-picks and reverts pointed `core.hooksPath` at the shared folder
  `/tmp/ctrlgit-no-hooks`, which another user of the same machine could create first with hooks
  in it, run with your rights. On Linux and macOS it is now `/dev/null`; on Windows a new folder
  of the running app.

## [0.8.0] - 2026-10-27

### Added
- The diff viewer tints what actually changed inside replaced lines, found by one
  character diff over each block of replaced lines, widened to whole words; lines added or
  removed with no counterpart are tinted as a whole.
- An overview ruler beside the diff and the file view replaces the vertical scrollbar, in three
  lanes: removed and added lines with the part in view on the right, the caret,
  the occurrences of the selection and the search matches on the left; clicking or dragging
  it scrolls.
- The diff and file views select text as an editor does (drag, Shift + arrows, double and
  triple click, line numbers) and highlight its other occurrences; Ctrl+C copies, Ctrl+A
  selects all. In a diff of local changes the right-click menu stages, unstages or discards
  the lines the selection touches, and copies it.
- Ctrl+F in a diff or a file opens a find bar (match case, whole word, regular expression,
  "N of M", find in selection); the matches are marked in the overview ruler.
- The diff header's ¶ button shows or hides changes that are only whitespace at the start or
  end of lines (`ctrlgit.diff.ignoreTrimWhitespace`); a file with only such changes says so,
  with a button to show them.
- The Compare tab gets the diff header's buttons that fit a stream of diffs: Previous/Next File
  (with wrap-around), whole file or changes only, and the whitespace toggle. Its changed files
  list has the Files explorer's right-click menus (Go to Diff, Copy File Path; Expand/Collapse
  Folder, Copy Folder Path), and a file's header collapses it or copies its path.
- Word wrap in the diff and file views: header button, `Alt + Z`, and the *Word wrap* setting
  (`ctrlgit.diff.wordWrap`).
- A diff opens scrolled to its first change, and the diff header gets Previous/Next Change
  arrows (with wrap-around) and a button that switches between the changes and the whole file
  (the *Collapse unchanged regions* setting).
- An encoding button in the diff and file headers reads the text again in another common
  encoding (Windows 1252, ISO 8859-x, Shift JIS, GBK, Big5, …) or guesses it.
- **Settings → General → Performance** chooses the read backend (*Built-in fast reader
  (gitoxide) + git* or *Git only*) and the git executable: the one on `PATH`, or a custom one
  typed (used once confirmed with Enter) or picked with **Browse…**
  (`ctrlgit.git.useCustomExecutable`, `ctrlgit.git.executablePath`). When the custom git reads
  another system configuration than the built-in reader, reads go through git.

### Changed
- The commit search (toolbar **Search**, Ctrl+F outside a diff or file) works in place:
  it highlights the matching commits as you type and dims the others, with "N of M" and
  Enter / Shift+Enter (or the arrows) to go through them; the funnel button keeps the old
  behavior of showing only the matching commits of the whole history.
- A refresh no longer reads the HEAD reflog nor the remote's URL, which nothing used.

### Fixed
- A removed line starting with `-- ` or an added one starting with `++ ` (an SQL or Lua
  comment, say) was missing from the diff, and staging, unstaging or discarding selected lines
  in its hunk failed with "patch does not apply".
- `Esc` in a diff with selected lines clears the selection first instead of closing the diff.
- A file opened from **Files** that isn't valid UTF-8 shows its own bytes instead of the
  committed version.
- Renamed files show as `old → new`, their diff compares the file with its old name instead of
  showing every line as added, and **Unstage** or **Discard** of a staged rename puts the old
  file back instead of leaving its deletion staged.
- **Checkout Tag** in the sidebar (or a double-click on a tag) checks the tag out; it only
  selected its commit before.
- A bisect waiting for a bad commit labels the pick button **Mark Bad**, in red; it read
  *Mark Good* while marking the commit bad.
- **Expand Folder** and **Collapse Folder** in the Files tree's folder menu do what they say.
- Staging or unstaging a file whose name holds glob characters (`[id].tsx`) touches only that
  file; it also matched `i.tsx` and `d.tsx`.
- **Unstage all** works before the first commit.
- Unstaging or discarding some lines of a new file, and staging some lines of a deleted one,
  works; staging every line of a deletion deletes the file instead of leaving it empty.
- Selecting several commits down to the first one of the repository lists the files that first
  commit added, and their diffs open.
- A file changed in both *Staged* and *Unstaged* is highlighted only in the section it was
  clicked in, and each section's buttons count only its own selected files.
- After committing or stashing every change the new `HEAD` is selected; after a reword, amend,
  reset, rebase or dropping the selected stash, the details of the commit that is gone close.
- An **Apply** or **Pop** of a stash that stops at conflicts shows the changes and conflicts.
- **Changes** closes the file open in the editor, so the changes show.
- The commit details and conflicts list have a right-click menu (*Open in CtrlGit*, *Copy File
  Path*, *Mark resolved*); a right-click on a conflict no longer opens it.
- **Save Stash** in the Stash Changes dialog runs in the background instead of freezing the
  window.

## [0.7.1] - 2026-10-25

### Fixed
- A stash's untracked files (saved with *Include untracked files* or `git stash -u`) are listed
  in the stash details under *Untracked Files*, and clicking one shows its content. A stash of
  only untracked files looked empty before, although applying it restores them.
- After **Apply Stash** or **Pop Stash** the right panel shows the changes, where the restored
  files are listed, instead of the details of the stash that stayed selected.

## [0.7.0] - 2026-10-25

### Added
- **Skip commit** in the conflicts panel of a rebase, cherry-pick or revert drops the commit it
  stopped at and goes on with the next one. A cherry-pick or revert whose resolution left nothing
  to commit could only be aborted before, undoing the commits already picked.
- Quitting while a Git command runs, or with picks in the merge tool, an interactive rebase
  plan or an edited operation message not used yet, asks first; *Quit when finished* waits for
  the command. Opening another repository or a submodule asks too when merge-tool picks or a
  rebase plan would be lost; an edited operation message is kept for the return.
- A lock file left by a Git command stopped midway (`index.lock`, `HEAD.lock`) blocked every
  change with *File exists*: CtrlGit now offers to remove it once it is older than 30 seconds.
- Submodules and worktrees with a merge, rebase, cherry-pick or revert in progress show it in
  the sidebar, and committing a staged submodule that is in the middle of one is refused.
- Cloning a repository shows git's live progress and percentage, and **Cancel clone** stops it
  and removes the partially cloned folder. **File › Open Recent** lists recently opened
  repositories, **Repository › Reveal in File Manager** and **Open in Terminal** act on the
  open repository, and **Browse…** in *Settings › Default clone directory* and *Add Worktree*
  chooses the folder with the system file dialog.

- When a merge, rebase, cherry-pick or revert stops on conflicts, the merge tool opens on the
  first conflicted file and the left sidebar hides while it is open (*Settings › Diff & Blame ›
  Hide Left Sidebar in Conflict View*). The conflicts panel shows *Commit N of M* for multi-step
  operations, even after closing and reopening CtrlGit; **Restart conflicts** puts every file of
  the current commit back to its conflicted state, and **Reopen conflict in merge tool** does it
  for one resolved file.
- Three custom theme slots, each with its own name: save the current colors into a slot, copy
  one slot into another and switch between them in *Settings › Appearance*. **Export** and
  **Import** in *Settings* save and load every setting and custom theme as a versioned JSON
  file; an import from an older or newer version is migrated and invalid values are repaired.
- Zoom controls (`-` / percentage / `+`) next to the panel toggles in the top bar: the percentage
  resets the zoom to the default.

### Changed
- **Open Repository** (`Ctrl+O`) now opens the system file dialog directly instead of an in-app
  folder browser, and **File** and **Repository** in the top bar no longer duplicate *Open
  Repository* and *Clone Repository*.
- Compare shows every changed file in one scrolling stream, without *Load Next 25 Files*: only
  the files in view are drawn and their diffs are read as they come into view (the files on
  screen first, then a few ahead). Clicking a file in the list brings it to the top at once,
  even thousands of files down, and the changed files tree draws only its visible rows.
- Leaving the Compare tab frees the diffs it read; coming back reads the ones in view again.
  While it is open it keeps only the diffs near the view.
- The merge tool's ▲/▼ wrap around: ▲ on the first conflict goes to the last, ▼ on the last to
  the first.

### Fixed
- The *Clone Repository* window and prompt dialogs no longer widen on each frame when typing a
  long URL, path or branch name, or while a clone is running.
- A Git action finishing after switching repository acted on the one on screen: a push rejected
  in the first repository offered to force push the second one's branch, and a merge tool closed
  after switching marked the file resolved in the second repository. Results now go to the
  repository they came from, and a failure there is reported with its name.
- The interactive rebase's message files stayed in `.git/ctrlgit-rebase` after the rebase was
  continued or aborted.
- A commit dated before its parent (made on a machine with its clock behind) was listed below
  that parent, and the graph drew its branch line on to the bottom of the history without ever
  reaching a commit. Commits now always come above their parents.
- The Changes tree could keep showing the files of the previously opened repository, or files
  no longer changed, when as many files as before were listed (a submodule of another
  repository shown as changed, say).
- Typing in the merge tool's output, even a stray key, paused the A/B checkboxes of every
  conflict in the file. Now only the conflicts whose lines were edited are locked; the others
  can still be picked, around the typed text.
- After typing in the merge tool's output, *Save and mark resolved* was enabled with conflicts
  still unpicked, and saving left their lines (both sides) out of the file. An unresolved
  conflict now stays in the output as both sides between `<<<<<<<`/`>>>>>>>` markers, and
  saving needs every conflict picked or edited free of markers.
- Opening a conflicted file after a shorter one could leave the merge tool's A/B panes away from
  the conflict: they bounced off the end of the previous file and drifted on.
- Undo in the merge tool's output could bring back the previous file's output, which *Save and
  mark resolved* would then have written into this file.
- Diffs read by the built-in fast reader now show exactly git's hunks, whatever the
  configuration: `diff.algorithm=patience` showed a histogram diff, function names in hunk
  headers could end in a broken character, and `diff.suppressBlankEmpty` and
  `diff.indentHeuristic=false` were ignored. `diff.interHunkContext` and a `diff=<driver>`
  attribute (such as `diff=cpp`) are left to git.
- With an external diff driver configured, Compare ran the external program when it fell back
  to git, instead of showing the diff the commit view shows.
- Every frame spent tens of milliseconds on Windows looking for the editor command in `PATH`
  (twice: toolbar and status bar), in every view; the answer is now remembered and rechecked in
  the background.
- A Compare of thousands of files no longer grows to gigabytes of memory, keeps it after the tab
  is closed, or scrolls and jumps between files slowly.
- The periodic refresh with thousands of changed files took a fifth of a second on Windows:
  their sizes and times are read from directory listings instead of one file at a time.
- Opening a conflicted file started ten `git` processes and saving it sixteen, each of which can
  take a second under an antivirus: opening now reads in process and saving runs only the
  `git add`. *Mark resolved* on many files stages them with one command instead of one per file.
- The conflict editor on a long file (thousands of lines, hundreds of conflicts) redrew every
  line of the output on each frame and lagged on every click and mouse move; *Take all* rebuilt
  the output once per conflict.
- Discarding a selection of files starts a few git commands instead of two per file.
- Staging or unstaging thousands of files at once failed on Windows when their paths did not fit
  on one command line; they are split over several commands.
- Very long diffs (100 000 lines) scroll smoothly side by side: only the rows on screen are
  built, and line widths are measured once.
- Checking out a branch, stashing and checking for unresolved conflicts read refs and the index
  in process instead of starting extra git commands.
- Shrinking the Git Console toward its minimum height no longer slides its top edge, with the
  resize handle, under the graph, where it could not be grabbed again until a restart.

## [0.6.0] - 2026-10-24

### Added
- Bisect in a view of its own: right-click a commit → *Git Bisect* → *Start Bisect: It Worked
  Here* (or *It's Broken Here*, then pick a good commit), answer **Good**, **Bad** or **Skip**
  (`G` / `B` / `S`) on each commit Git checks out — with its changes in the inspector and the
  commits and answers left in the header — until the first bad commit is shown, then finish and
  land on it in the graph. A *Bisect* tab and a bar on the graph keep it reachable.
- Color themes: Settings > Appearance shows a preview of each preset (Dark+, GitHub Dark,
  One Dark, Dracula, Monokai, Nord, Gruvbox Dark, Catppuccin Mocha, Tokyo Night, Solarized Dark,
  Matrix, Minghie, GitHub Light) with its colors and graph lanes, and a *Custom* theme whose
  every color can be picked with a color picker or typed as `#rrggbb`, with *Classic*, *Rainbow*
  or *Green* graph lanes. *Matrix* is a dark theme with soft green accents and green lanes;
  *Minghie* a dark violet one with rainbow accents and lanes. The theme applies at once and is
  saved as `ctrlgit.ui.theme` / `ctrlgit.ui.customTheme`.
- In the graph, `↑` / `↓` select the previous or next commit, `Page Up` / `Page Down` move a
  page and `Home` / `End` go to the first or last row; the view scrolls only as far as needed.

### Changed
- A merge, rebase, cherry-pick or revert in progress is shown in a bar of its own under the action
  bar — what is happening, how many files are left in conflict, **Resolve Conflicts (N)** or
  **Continue…**, and **Abort** — instead of a badge and a button at the start of the action bar,
  which a long branch name pushed out of line. The action bar holds only actions.
- The current branch is in the top bar next to the menus, shortened with "…" when long instead
  of disappearing (it never showed when the window was not very wide); during a rebase it names
  the branch being rebased.
- Inside a submodule there is one visible way back to the main repository instead of four: the
  first crumb of the top bar, `↖ main-repo › submodule › branch`, which shrinks to `↖` on a narrow
  window instead of disappearing (with *Repository → Return to Main Repo*, `Alt + Up` and the
  mouse's back button). A detached HEAD shows its commit instead of `HEAD`.
- Icons are sharper and consistent: they come from the Phosphor icon set (bundled, MIT) instead
  of shapes drawn with lines; the toolbar's Stash and Pop, Pull and Push form matching pairs.
- A file's status in every file list (changes, commit and comparison files, conflicts, the diff
  header) is the same small tinted square with a symbol — a pencil for modified, + for added or
  untracked, − for deleted, an arrow for renamed, a warning for a conflict — instead of letters in
  outlined boxes or bare symbols, which differed from list to list.
- Buttons look the same everywhere: one corner radius and padding, and the same filled style for
  a dialog's or panel's main action (commit, delete, force push, compare, clone) and the same
  outlined style for actions on a list (stage all, discard selected lines).
- The periodic refresh, the refresh after every operation (deleting a branch, creating a tag,
  merging, ...) and the diff of a file in *Changes* no longer start `git` processes: the status,
  history, branches with their ahead/behind counts, stashes and remotes are read inside CtrlGit,
  with the same result. On Windows machines where every `git` command takes about a second, the
  graph now shows an operation's result right after the operation, and the periodic refresh no
  longer runs `git status` every few seconds.
- Operations started from dialogs and menus (create, rename and delete branches and tags, push
  tags, delete remote branches, merge, rebase, reset, revert, undo/redo, worktrees, bisect) run in
  the background instead of freezing the window while `git` works.
- Selecting a commit and opening its files' diffs is faster: once a commit is shown, the diffs of
  its files and the details of the commits next to it are read ahead in the background; commits
  and diffs seen before open instantly (up to 256 MB kept in memory, dropped when the git
  configuration changes, and never served from the built-in reader once it is turned off); reads reuse a cache of decompressed objects instead of starting cold
  every click; and results appear as soon as they are ready instead of up to 100 ms later.
- Git blame (in the diff view and the file viewer), the file list of a multi-commit selection
  and the Compare tab's file list and diffs load in the background with a spinner instead of
  freezing the window while `git` runs; blames, file lists and diffs between fixed commits are
  remembered, a blame until `HEAD` or the file changes. A blame that fails now turns blame off
  and says why instead of spinning forever. Opening Compare from the graph no longer runs an
  unused diff of the whole range.
- Repositories with submodules no longer start two `git` processes (`.gitmodules` and the
  recorded submodule commits) on every full refresh — opening a repository, after an operation
  or a fetch: both are read inside CtrlGit, with the same result.
- Settings that had no effect now do: *Default Diff Presentation* (side-by-side) opens diffs in
  that mode and is also what the diff header's toggle changes, so the choice survives a restart;
  *Enable inline file blame* shows or hides the blame toggle; *Ignore whitespace and moves* runs
  blame with `-w -M`; the blame age heat-map draws a stripe from the recent to the old colour;
  *Prompt before cherry-pick* off applies a cherry-pick without the editor; *Collapse unchanged
  regions* off shows the whole file in diffs; *Auto-resolve trivial conflicts* pre-selects a side
  when both sides agree or only one changed; *Show submodule status badges* off hides them; the
  clone dialog follows *Recurse submodules on clone* without a restart. *Clone in background* and
  *Run submodule updates in background* are gone from Settings: both always run in the background.
- One mouse-wheel notch scrolls 100 points, like browsers, instead of about
  one graph row.

### Fixed
- Aborting a merge, rebase, cherry-pick or revert while a conflicted file is open in the 3-way
  merge editor closes it and returns to the graph (it stayed on the last state of the file). The
  same happens whenever the open file stops being conflicted, also after `git rebase --abort` or
  `--skip` run from a terminal.
- Solo mode shows only the soloed branch: the graph is laid out again from the new rows (it
  could keep the lanes of every branch when the soloed one was the newest and the history longer
  than the commit limit), other branches' labels are hidden, and the branch's upstream stays in
  view with its label, so commits not yet pulled or pushed are shown. *Solo this Branch in Graph*
  on a remote branch works (it showed an empty graph), a refresh started before entering or
  leaving solo mode no longer flashes the wrong history, and deleting the soloed branch returns
  to every branch.
- Remote branch labels in the graph no longer vanish when the commit message column is narrow:
  a branch's upstream on the same commit is a cloud on the branch's own label, and remote labels
  that don't fit are counted in a "+N" chip that lists them on hover.
- Bisect works: *Mark as Good* / *Mark as Bad* ran `git bisect good` / `bad` without
  `git bisect start`, so Git refused, and the bisect bar ignored errors, never showed how many
  commits were left nor the first bad commit, and had no Skip.
- Switching the operating system between light and dark mode (Windows in particular) no longer
  turns buttons, inputs and menus light while the panels stay dark: CtrlGit keeps its theme.
- The conflict editor no longer crashes when the side picked has no lines — a file deleted on
  one side and edited on the other, where taking the deleted side (or adding its
  *(no lines on this side)* row after removing the other side's lines) left an empty output.
- Dragged widths of the sidebar, the inspector and the graph columns are saved; they were lost
  on restart. The configuration is also saved on exit, and written to a temporary file then
  renamed, so a crash mid-write cannot leave a truncated file.
- One unreadable value in `config.json` (a file edited by hand, or from another version) no longer
  resets every setting to its default: only that value falls back, and the original file is kept
  as `config.json.bak`.
- Long file lists (thousands of changed files) no longer slow down every frame: only the rows in
  view are drawn.
- With a long repository path, the status bar no longer drops the current branch (or shows only
  a cut-off "…"): the branch keeps its room and the path is shortened instead.
- The status bar keeps its height when a notification such as "Repository refreshed" appears
  and goes away, so the commit box and the panels above it no longer jump by a few pixels.

## [0.5.0] - 2026-10-23

### Added
- *Settings → Editor & Line Endings*: font size (default 12) and tab size (default 4) of code in
  the diff viewer, blame view and conflict editor; the line endings of files CtrlGit saves, such
  as resolved conflicts (keep the file's, LF or CRLF); and Git's `core.autocrlf` for the current
  repository or all repositories.
- *Settings → General → Performance*: *Built-in fast reader* switches between reading commits
  and diffs inside CtrlGit and running `git` for them.

### Changed
- Selecting a commit, opening a file's diff in a commit and comparing two commits no longer
  start a `git` process: CtrlGit reads the repository itself, with the same result. On Windows
  machines where every `git` command takes about a second (often because of antivirus
  scanning), these are now instant. Set `CTRLGIT_NO_INPROC=1` to go back to `git` for them.

### Fixed
- Long branch, tag and file names no longer draw text over other text or squeeze it into a
  narrow column:
  - The commit card's branch, remote branch and tag chips stay on one line and move to the next
    line when they don't fit; a chip wider than the panel is shortened with "…" (full name on
    hover). A squeezed chip used to widen the panel over the graph's SHA column.
  - In the merge tool, the file path no longer pushes the conflict count over *Open in …*, the
    branch in the A/B pane headers no longer runs under *Take all*, and in a narrow window the
    header and output toolbar move their buttons to a second line instead of overlapping.
  - In Compare, the file count no longer runs under *Expand All*.
  - Names that don't fit are shortened with "…" instead of being cut mid-character at the edge
    of their column: commit messages, authors and SHAs in the graph (a SHA used to lose its first
    characters), remote branches, tags and stashes in the sidebar, file and folder names in the
    file trees (folder counts now always follow the name), and file headers in Compare.

## [0.4.0] - 2026-10-23

### Added
- Installers for every platform. Windows: a setup that installs for the current user only by
  default, with no administrator rights (or for all users, with them), plus a portable zip.
  macOS: a `.dmg` to drag CtrlGit into Applications. Linux: `.deb`, `.rpm`, Arch `.pkg.tar.zst`
  and `.AppImage`, for x86_64 and aarch64.
- `ctrlgit.exe` carries the CtrlGit icon and version, and on Linux the window is matched to its
  menu entry and icon.
- An interactive rebase editor, shown in place of the graph: reorder commits by dragging or
  with `Ctrl+↑/↓`, and pick, reword, squash or drop each one (`P`/`R`/`S`/`D`). It opens for a
  cherry-pick of the selected commits onto HEAD, for *Interactive rebase from here...* on a
  commit of the current branch, and for *Edit messages of N commits...* to reword several
  commits at once. It runs as one `git rebase -i --autostash`, so a conflict stops it like any
  rebase and the remaining rewords still apply after *Continue*.
- Started without a path, CtrlGit reopens the repository that was open last, if it still exists.
- `ctrlgit --version` and `ctrlgit --help` print the version or the usage instead of opening
  the window.

### Changed
- Cherry-picking the selected commits opens the interactive rebase editor instead of a dialog,
  so they can be reordered, reworded, squashed or dropped on the way.

### Fixed
- CtrlGit no longer aborts when its output is a pipe that was closed early (`ctrlgit | head`, or
  a launcher that stops reading it), and the crash log is now written even if the error
  message cannot be printed.

## [0.3.0] - 2026-10-23

First published release with downloadable builds for Linux (x86_64, aarch64), Windows (x86_64)
and macOS (Apple Silicon, Intel).

### Added
- Background fetch of every remote, every 5 minutes by default
  (*Settings → General → Remote Updates*, `0` turns it off). Remotes that need a password or
  passphrase are skipped instead of opening a prompt; the first failure is shown in the status bar.
- The window refreshes as soon as it regains focus.
- Remote tags: a tag that exists on a remote but not locally (for example deleted only locally)
  is shown as a dashed badge with a cloud icon in the graph and under *TAGS* in the sidebar, and
  can be restored or deleted from the remote. The list is updated on every fetch.
- One branch menu for graph labels and sidebar rows, offering only the actions that apply:
  checkout, pull/push, merge, fast-forward, rebase, create branch or tag, solo, rename, copy
  and delete. Branches can be renamed.
- Drag a branch from the graph or the sidebar onto a local branch to fast-forward (without
  checking it out), merge or rebase. Double-clicking a branch or tag label checks it out.
- The action bar reads Undo, Redo, Fetch, Push, Branch, Stash, Pop, Terminal, Editor, Folder and
  Search. The arrow next to Fetch picks what it runs: *Fetch All*, *Pull (fast-forward if
  possible)*, *Pull (fast-forward only)* or *Pull (rebase)*.
- Redo (`Ctrl+Shift+Z` or `Ctrl+Y`) restores what the last Undo reverted.
- A 3-way merge tool for conflicts: A/B panes with *Take all* and a checkbox per line, a
  conflict navigator, and an editable output where every line keeps the colour of its origin.
- A conflicts panel in the inspector while a merge, rebase, cherry-pick or revert is in
  progress: what is being merged, conflicted and resolved files, the commit message, and
  *Commit and Merge* / *Continue* / *Abort*. Continuing never opens a text editor.
- *Open in merge tool* runs a real external 3-way merge tool: presets for VS Code, VSCodium,
  Meld, KDiff3, Beyond Compare, P4Merge, Sublime Merge, IntelliJ IDEA and TortoiseGitMerge, or
  any command using `$BASE`, `$LOCAL`, `$REMOTE` and `$MERGED`
  (*Settings → General → Merge Tool*). A file saved without conflict markers is marked resolved.
- At each rebase, cherry-pick or revert stop, the message of the commit being replayed can be
  edited before continuing.
- Reword any commit of the current branch, not only the last one. The commits after it are
  replayed with the same content, and you are warned when they are already pushed.
- The inspector shows the selected commit as a card with its message, author, committer, refs,
  clickable parents and a summary of the changed files.
- Long commit messages scroll in an area you resize by dragging the grip below them.
- During an operation the branch badge reads MERGING, REBASING, CHERRY-PICKING or REVERTING.

### Changed
- Much cheaper live refresh: history is rebuilt only when refs actually move, detected from the
  filesystem. An idle repository now costs one `git status` per refresh instead of ~22 git
  processes, and submodules are inspected only when one of them moves.
- The refresh timer slows to 30 seconds while the window is in the background.
- A full refresh requested while another refresh is running is queued instead of dropped.
- Switching to a submodule and back, or between recent repositories, shows the last graph at
  once and revalidates it in the background instead of reloading from scratch.
- Large diffs open and scroll smoothly: the unified diff view draws only the rows on screen
  (a 12,000-line diff went from ~230 ms for the first frame and ~25 ms per frame to ~9 ms and
  under 1 ms), and drag-selecting lines no longer slows down with the diff length.
- Clicking a file loads its diff in the background with a spinner instead of freezing the
  window while git runs; the open diff also refreshes in the background while you edit.
- Opening or switching repositories no longer lists every tracked file up front; the *Files*
  tab loads the list in the background when it is shown.
- The `git` executable is located once instead of searching `PATH` on every command.
- Selecting a commit, staging and unstaging (files, all changes, selected lines), committing,
  checking out and confirmed discards/resets no longer freeze the window while git runs. They
  go through one background queue in click order, so a commit always includes what was staged
  just before it, and several quick clicks are queued instead of rejected.
- Sidebar sections (LOCAL, REMOTE, SUBMODULES, TAGS, WORKTREES, STASHES) remember whether they
  are expanded or collapsed when switching repositories or submodules and across restarts.
- The toolbar's *Resolve* button brings the conflicts panel into view and opens the next
  conflicted file; it no longer commits a merge by itself.
- Solo mode shows a prominent *Show All Branches* button.

### Removed
- The separate Pull button: pick a pull variant from the arrow next to Fetch instead.
- The Refresh and Settings toolbar buttons: the repository refreshes itself (or press `F5`),
  and Settings opens from *File → Settings* or `Ctrl+,`.
- The sidebar's *Resolve conflicts* / *Finish merge* banner, replaced by the conflicts panel.

### Fixed
- Windows: no console window opens next to the app, and git commands no longer flash `cmd`
  windows.
- Windows: repositories, the external editor, terminal and file manager use plain `C:\...`
  paths instead of `\\?\C:\...`; paths already saved in the configuration are cleaned up.
- Windows: VS Code, Cursor and VSCodium installed as `.cmd` launchers open the repository in a
  new window, like on Linux and macOS.
- The file watcher follows linked worktrees and `packed-refs`, and ignores `FETCH_HEAD`, `index`
  and lock files.
- The crash log is written to the system temp directory on every platform.
- Opening a submodule no longer keeps the parent's *solo branch* filter, which could leave the
  graph empty.
- Rebase, reword, cherry-pick and revert no longer stop on every commit in repositories whose
  hooks read the branch name or check an issue id in the message; *Continue* no longer fails the
  same way. Normal commits still run the hooks.
- Commits already replayed by a rebase or cherry-pick in progress appear in the graph after
  each *Continue*.
- Opening a repository that was deleted or moved removes it from the list and falls back to
  one that exists.
- Rewording a commit keeps its full message; it used to keep only the subject line.
- Commit messages no longer end with a stray NUL character.
- Sidebar rows keep their status badges (`SYNC`, `GONE`, `synced`, `current`, ...) pinned to the
  right when the sidebar is narrow: names are shortened with "…" first, then badges switch to a
  compact form, instead of overlapping the icon and the name. A long active branch name is
  shortened too.
- The graph is drawn again after reopening the repository that is already open.
- The Graph/Compare tabs stay in place when switching to Compare.
- Dialogs with long branch names wrap their text instead of overlapping their buttons.

## [0.2.0] - 2026-10-22

First tagged version: a native desktop Git client written in Rust (egui + wgpu). No builds were
published for it.

### Added
- Commit graph with coloured lanes, branch, tag and stash labels, infinite scroll, solo mode
  for a single branch, and multi-commit selection with shift-click ranges.
- Tabbed workspace of repositories, grouped in collapsible categories that you reorder by
  dragging, with a clone dialog.
- Working changes with staging, unstaging and discarding of files or selected lines, side-by-side
  and unified diffs, and commit, amend and work-in-progress diffs.
- Compare view for commits and branches, with a file tree.
- Branches: checkout, create, delete with a guard for unmerged branches, upstream tracking
  badges, push with upstream setup, force push with confirmation, configurable pull.
- Stashes: create, apply, pop, drop and browse them from the graph and the sidebar.
- Worktrees, submodules (including submodule conflicts), tags and bisect.
- Merge conflict resolution in place with side-by-side panes and line-level choices, plus
  *Continue* and *Abort* for merges and rebases.
- Undo of the last operation.
- Sidebar with branches, remotes, tags, stashes, worktrees, submodules and a file explorer;
  blame view; universal search; Git console drawer showing every command run.
- Open the repository in the system file manager, a terminal or an external editor.
- Settings view with interface zoom, periodic refresh, confirmation of destructive actions and
  more; resizable and toggleable panels that are remembered.
- Live refresh from a filesystem watcher, and a crash log on panic.

[Unreleased]: https://github.com/MatteoDM/ctrlgit/compare/v0.37.0...HEAD
[0.37.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.36.0...v0.37.0
[0.36.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.35.0...v0.36.0
[0.35.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.34.1...v0.35.0
[0.34.1]: https://github.com/MatteoDM/ctrlgit/compare/v0.34.0...v0.34.1
[0.34.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.33.0...v0.34.0
[0.33.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.32.0...v0.33.0
[0.32.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.31.0...v0.32.0
[0.31.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.30.1...v0.31.0
[0.30.1]: https://github.com/MatteoDM/ctrlgit/compare/v0.30.0...v0.30.1
[0.30.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.29.1...v0.30.0
[0.29.1]: https://github.com/MatteoDM/ctrlgit/compare/v0.29.0...v0.29.1
[0.29.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.28.0...v0.29.0
[0.28.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.27.0...v0.28.0
[0.27.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.26.0...v0.27.0
[0.26.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.25.1...v0.26.0
[0.25.1]: https://github.com/MatteoDM/ctrlgit/compare/v0.25.0...v0.25.1
[0.25.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.24.1...v0.25.0
[0.24.1]: https://github.com/MatteoDM/ctrlgit/compare/v0.24.0...v0.24.1
[0.24.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.23.0...v0.24.0
[0.23.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.22.0...v0.23.0
[0.22.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.21.0...v0.22.0
[0.21.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.20.0...v0.21.0
[0.20.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.19.0...v0.20.0
[0.19.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.18.0...v0.19.0
[0.18.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.17.0...v0.18.0
[0.17.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.16.0...v0.17.0
[0.16.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.15.1...v0.16.0
[0.15.1]: https://github.com/MatteoDM/ctrlgit/compare/v0.15.0...v0.15.1
[0.15.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.9.3...v0.10.0
[0.9.3]: https://github.com/MatteoDM/ctrlgit/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/MatteoDM/ctrlgit/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/MatteoDM/ctrlgit/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/MatteoDM/ctrlgit/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/MatteoDM/ctrlgit/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/MatteoDM/ctrlgit/compare/ce1f4b1...v0.3.0
[0.2.0]: https://github.com/MatteoDM/ctrlgit/tree/ce1f4b1
