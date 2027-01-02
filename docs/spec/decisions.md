# Decisions

The choices that shape CtrlGit, with why they were made, what was set aside and what they cost. A decision is never
edited away: when it changes, a new one replaces it and the old one says *Replaced by Dn*. All but D1 are reconstructed
from the history, the review documents and the project's skills, and each names its source; where a source gives no
reason or no alternative, the decision says so, and the question goes to [Open questions](#open-questions).

## D1 — Features keep their current shape; the pure Outcome contract is the target for new and changed code

A feature of CtrlGit today is spread over a core function that runs git itself (`ctrlgit_core::ops::<area>::<verb>`),
a handler of `CtrlGitApp` that asks, confirms, starts the thread and refreshes, and a `PaletteCommand`
([feature-contract.md](feature-contract.md#the-shape-today-and-the-target)). The target shape, an operation that
decides without running anything and returns an `Outcome` (`Ask`, `Read`, `Refuse`, `Run(Plan)`), applies to new code
and to code that is changed anyway. Existing features are not refactored as a whole: an area moves only when it is
being changed for another reason, and when the move pays for itself.

Rejected: converting every feature now. It would touch every handler of a 370 000-line codebase while the project is
heading into a period of use with no new features before the 1.0 (criterion 7 of
`docs/reviews/PROPOSTA_CRITERI_1_0.md`), where stability comes from code that has been used, not from code rewritten.
Also rejected: writing no target, which would let new features grow the three-place shape further.

Cost: two shapes live side by side for a long time. The cards name the core function as it is (**Function**) and the
handler (**Implemented in**); there is no engine that runs, logs and undoes plans, so Undo, the Git Console and the
confirmations stay where they are today.

*Decided with these documents, on 2026-12-11; not reconstructed.*

## D2 — A native window in pure Rust (egui, eframe, wgpu), no webview

The first version of the same day was a Tauri v2 application with React and TypeScript (`9ebd6fda`). Within hours it
was replaced by a Rust workspace of three crates, `ctrlgit-core` (git and parsing, no UI), `ctrlgit-ui` (egui) and the
executable, with "zero webview overhead, sub-second startup, native GPU rendering" as the stated reasons.

Rejected: Tauri with a webview, Node.js and TypeScript (the commit removes them), and by the same reasoning Electron.

Cost: every control is CtrlGit's own work: text that fits (`fit.rs`), scrolling (`scroll.rs`), menus, the diff viewer,
the Markdown preview and Mermaid diagrams, syntax colours. egui redraws on every pointer move, so the frame budget is
a rule of its own (D5). Accessibility is what egui's AccessKit gives.

*Reconstructed from `31c938b0` (2026-10-18), and `9ebd6fda` before it.*

## D3 — git makes every change; in-process reads (gitoxide) give exactly git's output or step aside

Every action that changes a repository runs the installed `git` with the flags a user would type, through
`git/exec.rs`, which logs it to the Git Console. Reads that a click waits for (commit details, diffs, status, the
graph's log, refs, ahead/behind) run in process with `gix`, shaped like the git command they replace; anything that
read cannot reproduce byte for byte returns an error and the caller runs git. `ctrlgit.git.inProcessReads` off, or
`CTRLGIT_NO_INPROC=1`, runs git everywhere.

Why: starting a git process costs a few milliseconds on Linux and up to a second on a Windows machine whose antivirus
inspects each process start (`git remote` took 1.2 s there). Writes stay with git because git's hooks, locks and
semantics are what the user expects (D15).

Rejected: reading everything with git (too slow on the reference machine, D4). Writing with gitoxide or another
library is not discussed in the sources; nothing in the code does it.

Cost: two paths for every read, kept equal by `tests/inproc_vs_cli.rs` (also against a real history with
`CTRLGIT_COMPARE_REPO`) and `tests/inproc_setting.rs`. The in-process status was slower than `git status` with Git for
Windows' `core.fscache` (1.46 to 1.71 times on the Windows node, `docs/reviews/MISURA_BASE_0.31.md`), because
gitoxide's walk for untracked files ran on one thread; walked on several (`git::untracked_walk`) it is 1.04 to 1.16
times (`docs/reviews/MISURA_FASE1_0.32.md`); the work computer's measure is still open.

*Reconstructed from `aa0471d9` and `4fb7f92f` (2026-10-23), `ab3657d1` (2026-10-25).*

## D4 — Very large repositories and a Windows machine with an antivirus are the reference for every change

A change is judged on repositories of hundreds of thousands of commits and files, on a Windows machine where each git
process and file open is slow. A change on a hot path reports benchmark numbers before and after, and no other number
may get worse (Rule 0 of the `performance` skill).

Why: it is the product's promise and the reason it exists (the definition of the 1.0 in
`docs/reviews/PROPOSTA_CRITERI_1_0.md`: the main git client every day, on large repositories, under a corporate
antivirus).

Rejected: judging on the test fixtures or on the Linux development machine alone.

Cost: benchmarks and throwaway large repositories (`scripts/bench_repos.py`), numbers in every commit of a hot path.
The Windows node runs with Defender's real-time protection off (Matteo, 2026-12-07), and no session can run on the
work computer, so the antivirus's own cost is measured only by the *Performance Report* the user runs there.

*Reconstructed from `CLAUDE.md` (`64965faa`, 2026-11-15), the `performance` skill (`3f57284c`, 2026-10-24) and
criterion 3 of `docs/reviews/PROPOSTA_CRITERI_1_0.md`.*

## D5 — No git and no filesystem probe per frame; git runs on background threads, one write at a time per repository

`ui()` and `logic()` never start a process, look up PATH or touch the disk. Reads and actions run on named threads and
answer over channels, tagged so that a stale answer is dropped. Writes to one repository (local jobs, Git actions, the
background fetch) take that repository's write lock (`repo_work::WriteLocks`) and run in click order; every git can be
cancelled.

Why: git and staging, commit and checkout froze the window (`0da30d50`, `4fb7f92f`); a PATH lookup per frame cost
36 ms in every view (`performance` skill, Rule 1); two writing git commands in one repository collided on `index.lock`
(`adb9bf0d`).

Rejected: blocking the window while git runs; running writes of one repository in parallel.

Cost: every answer arrives frames later and is applied in `logic()`; answers that open a dialog go through
`offer_modal`; threads must answer even after a panic (`repo_work::run_caught`); a write that waited in the
queue checks that what it was asked about is still there (a conflict saved behind a *Skip*). The last writes made on
the window thread (the `git config` cards of Settings, marking a conflict resolved) left it with the 0.34.

*Reconstructed from `0da30d50` (2026-10-22), `4fb7f92f` (2026-10-23), `adb9bf0d` (2026-11-07) and the `performance`
skill.*

## D6 — One module throws away or rewrites working-tree files, and it reads before it acts

Every git command that deletes or rewrites files of the working tree (the `clean`, `restore` and `checkout -- <paths>`
of the discards, *Put Back*, a restore, *Undo Stash Apply*, the autostash, *Hard Reset*, the sides of a conflict, every
`submodule update`, every move to the bin) is written in `ops/working_tree_guard.rs`. A `Guard` reads once what must
stay (nested, broken and bare repositories, files marked *Assume Unchanged*, ignored files, submodules) and gives each
command the arguments that keep it; the read is also the preview the question shows.

Why: the review of 2026-11-26 found discards and autostashes that destroyed repositories and files git never saved.

Rejected: each operation writing its own `clean` and `restore`, as before.

Cost: more git reads per action (a *Hard Reset* with its question runs 9 git processes; on the Windows node the guard
adds about 0.2 s per read on 100 000 files, and 32 s the first time on a tree whose files were all touched); a test
(`tests/working_tree_rewrites.rs`) reads the sources and fails on such a command written elsewhere.

*Reconstructed from `0abaef5b` (2026-11-27) and `docs/reviews/MISURA_BASE_0.31.md` section 5.1.*

## D7 — Discarded files go to the system's Recycle Bin first, by default

Before git throws files away, exactly the files it is about to throw away move to the system's bin, in one call
in process (the `trash` crate: the Windows shell's `RecycleItem`, `NSFileManager`, the freedesktop.org trash). If the bin refuses, git
does not run. `ctrlgit.discard.moveToTrash` (on by default) turns it off.

Why: "As Client F does"; a discard cannot be undone with git.

Rejected: a process per file, and binning a discard of lines or hunks (Client F does not either).

Cost: at most two more git commands per discard and a thread of its own for COM; the bin is slow (10 to 25 ms a file on
Windows with an antivirus, measured with `trash` 5.4.0; 6 to 8 ms without; roadmap) and can stop halfway (a *Hard
Reset* with a file held open on Windows), which the message must say. Discards of lines and hunks are still lost for good.

*Reconstructed from `6bef9017` (2026-11-15) and the `git-semantics` skill.*

## D8 — Undo takes back only what can be inverted exactly, read from git's own reflog

Undo (`ops::undo`) acts on the last entry of `HEAD`'s reflog that moved it: a commit (back staged, `reset --soft`), an
amend, a branch checkout, a drop of commits (known by its `ctrlgit-drop` entry). Everything else (merge, pull, rebase,
a reset by hand, an operation in progress) is refused with a sentence that says why. The entries Undo and Redo write
are tagged `[ctrlgit-undo]` and `[ctrlgit-redo]`; nothing else is stored. Ctrl+Z in a text field undoes the typing only.

Why: the git semantics audit of 2026-10-27 found Ctrl+Z in the commit message resetting the branch, and Undo running
during a merge or after a pull.

Rejected: the sources record no alternative design (such as a journal of CtrlGit's own).

Cost: discards, stash operations, merges, pulls and rebases cannot be undone; *Undo Stash Apply* needed a record of its
own in the Git directory (`ctrlgit-stash-applied`, [data.md](data.md)).

*Reconstructed from `140c02e8` (2026-10-27), `docs/reviews/GIT_SEMANTICS_AUDIT.md` points 1 and 2, and the
`git-semantics` skill.*

## D9 — A force push is leased by default, never automatic, and never the first answer to a rejected push

`"Force with Lease"` (now *Force Push with Lease*) passes an explicit lease and checks that the remote's tip it replaces was part of the branch here
(what `--force-if-includes` checks, with any git). A rejected push is explained first: when every commit only the
remote has is the user's and was rewritten here, `"Replace the Remote Branch"` (now the **Force Push** dialog) offers
the leased force push; otherwise
*Push Rejected* offers *Pull* first and forcing as a second, explicit choice.

Why: the background fetch updates the remote-tracking branches, so a plain `--force-with-lease` would overwrite
commits pushed by others since; the old rejected-push dialog proposed the force push.

Rejected: plain `--force-with-lease` with the implicit lease; offering force on a rejected push.

Cost: reads before and after a push (`ops::explain_push_refusal`, `ops::rewritten_here`); a user who wants to
overwrite must take a second step.

*Reconstructed from `140c02e8` (2026-10-27) and the `git-semantics` skill (*Force push*).*

## D10 — Secrets live in the system's keychain, never in config.json

The forge tokens, the AI key and, when the user chooses, SSH passphrases are kept in the keychain (service `CtrlGit`,
entries `forge:<host>`, `ai:<provider>`, `ssh-passphrase:<fingerprint>`); the config fields are read from old files
only and never written. Older files are emptied of their secrets, and so are their `.bak` copies.

Why: tokens and keys were saved in plain text in `config.json` and copied into its backups.

Rejected: the sources record none.

Cost: a keychain can be slow or missing (5 s on Linux without a Secret Service): the window's first frame does not wait
for it (`44111eda`) and an unreachable keychain keeps the secrets in memory for the session, which Settings says. Tests
never reach the real keychain (fakes).

*Reconstructed from `c86d6e09` (2026-11-02) and `44111eda` (2026-11-21).*

## D11 — Hosting services through their REST APIs and the accounts of Settings, each request a `curl` process

Creating a pull request, listing a service's repositories, the CI status and the accounts of Settings go through the
REST APIs of GitHub, GitLab, Bitbucket and Azure DevOps (cloud and self-hosted), signed with the account of Settings.
Creating a pull request never uses `gh` or `glab`. Every request is a `curl` process (`-q`, no `~/.curlrc`) whose URL
and token go on its standard input, never on its command line; long listings ask several pages per process.

Why (from the commits): one path for the five services; the token never visible to other users in a process list
(`2908fb22`); 11 curl processes instead of 51 for a GitLab group of 5 000 projects (`77a64822`).

Rejected: `gh` and `glab` for creating pull requests.

Cost: a process per request (about 45 ms on Linux, more under an antivirus). `gh` and `glab` are still used where they
are installed: `forge::list_pull_requests` asks them first and falls back to REST, a pull request's checkout uses them,
and the CI status takes `gh`'s token when it has none. Why `curl` rather than an HTTP library is not recorded.

*Reconstructed from `b3e9ae6c` (2026-11-15), `2908fb22` (2026-11-07), `77a64822` (2026-11-21) and
`docs/reviews/CODE_REVIEW_2026-11.md` (no HTTP client of its own).*

## D12 — A repository that would make git run its own programs opens only once the user trusts it

Before anything of a repository is read, `trust::commands_run` looks at its configuration and hooks folder without
running anything. A `.gitattributes` filter, `core.fsmonitor`, a hook git runs while CtrlGit only reads, a credential
helper starting with `!` and the other keys of `trust_keys.rs` ask "Trust This Repository?". Trust is kept per Git
directory in `ctrlgit.security.trustedRepositories`, shared by its worktrees.

Why: opening a cloned repository should not run its author's programs.

Rejected: the sources record none.

Cost: a question at the first opening of such repositories; the check runs on a thread (441 ms with 20 submodules on
Windows); `trust_keys.rs` must list every git, Git LFS and GCM key that runs a command
(`tests/trust_keys_cover_git.rs`).

*Reconstructed from `2908fb22` (2026-11-07) and the review of 2026-11-26, phase 1 (`fde5bfe5`).*

## D13 — Every git CtrlGit starts ignores the file system monitor

Every git started through `git_command` gets `-c core.fsmonitor=false`, `status` and `commit` included; the user's
setting and the git of a terminal are untouched.

Why: a change the monitor missed was lost by a discard, a worktree removal, `submodule update`, `bisect start` and
`submodule deinit`, and the refresh alternated between readers that saw different files.

Rejected: turning the monitor off only for the commands that compare files with the index (the earlier fix 37).

Cost, measured on 100 000 files: the refresh's status 40 to 58 ms, a commit 54 to 73 ms.

*Reconstructed from `7308dfcd` (2026-11-20).*

## D14 — Every action is reachable from the command palette, set up inside the app, and says its prerequisites first

Each action has a `PaletteCommand` with a categorized title, the shortcut from `keys.rs` and the reason it cannot run
now (`PaletteCommand::unavailable`, from state already held). What a feature needs (an account, a tool, a key, git) is
set up from the window, and a missing prerequisite is said before the action fails.

Why: the audit of 2026-11-14 of every feature.

Rejected: the sources record none.

Cost: every new feature carries a palette command, a setup path and tests (`app/e2e_tests/palette.rs`), the bar of the
`feature-completeness` skill.

*Reconstructed from `bf277981` (2026-11-14) and the `feature-completeness` skill.*

## D15 — An action does what git, and the git clients professionals use, would do

Before an action that runs git or rewrites history is added or changed, it is checked against git's canonical
behaviour and the established clients (the `git-semantics` skill): the same command and flags a user would type, the
same refusals, nothing lost without a question. The product names no other git client (the review documents call
them *Client A*, *Client B*, ...).

Why: the audit of 2026-10-27 found 26 places where CtrlGit did something else than git; "in a git GUI these are the
bugs that lose work, because the user trusts the button".

Rejected: the sources record none.

Cost: every such change needs the semantic check and its tests; some behaviours stay as git's even where a GUI could
do better (class 3 of the invariant generator, Matteo's choice).

*Reconstructed from `docs/reviews/GIT_SEMANTICS_AUDIT.md`, `140c02e8` (2026-10-27) and `811ee90d` (2026-11-17).*

## D16 — A dialog opens in one place and belongs to the repository where its action started

`open_dialog(root, modal)` is the only way a dialog of the main window opens; the dialog keeps that root, and what its
buttons run (`run_dialog`) runs there, or not at all when another repository is shown.

Why: a dialog asked about one repository and ran in another after a switch of repository tab.

Rejected: the sources record none.

Cost: every action shared with clicks takes a `root`; two tests read the sources and refuse a dialog opened elsewhere
(`crates/ctrlgit-ui/tests/dialog_openings.rs`, `dialog_actions_root.rs`).

*Reconstructed from `c8131794` (2026-12-05) and `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`.*

## D17 — An older git gets a warning, never a block; CtrlGit is tested from git 2.39

At startup an older git than `RECOMMENDED_GIT` is said above the graph; nothing is refused because of the version. An
unknown repository extension adds a line to the question, without refusing.

Why: Matteo excluded blocks tied to git's version (criterion 2 of the 1.0).

Rejected: refusing to run below a minimum version.

Cost: a git older than 2.39 runs with known failures (`docs/ROADMAP.md`) and the warning at every start. The LTS
distributions' git (Debian 12: 2.39, Ubuntu 24.04: 2.43) is tested since 0.32 (phase 7: the minimum went from 2.45 to
2.39, as decided on 2026-12-08). Supporting several gits never splits the client by version: rule R9.8 (one way for
every git; a branch by version only where git offers no other, with its constant, until the minimum passes it).

*Reconstructed from criterion 2 of `docs/reviews/PROPOSTA_CRITERI_1_0.md` and the roadmap item "Le git più vecchie
della 2.45" (decision of 2026-12-08).*

## D18 — Releases are built locally on the two nodes while GitHub Actions is blocked

*Replaced by D31.*

The tests, clippy and the packages run on the Linux node and, through `scripts/win.sh`, on the Windows node (the Linux
packages in Docker Desktop there). The tag is made locally after asking and pushed only once the packages are built.
The workflow files stay in the repository.

Why: GitHub Actions is blocked by billing.

Rejected: the sources record none.

Cost: no macOS build; a CI run that fails in seconds is expected; the Windows checkout belongs to `win.sh` and is
overwritten at each sync.

*Reconstructed from `CLAUDE.md`, `f49d6011` and `f957496b` (2026-12-05) and the `release` skill.*

## D19 — The 1.0 is for Windows and Linux, unsigned

macOS stays out of the 1.0: there is no Mac, its licence allows a virtual machine only on Apple hardware, and the
macOS runners of Actions were blocked (they run again since 16/12/2026: D31). The Windows installer ships unsigned; the guide explains SmartScreen's warning
and `SHA256SUMS.txt`.

Why: no hardware for macOS and no budget for a signing certificate (about 100 a month).

Rejected: marking macOS supported without testing it; paying for signing. SignPath Foundation and Azure Artifact
Signing are left to look at after the 1.0.

Cost: the libraries pass clippy for macOS, but the `ctrlgit` binary has never been opened on a Mac; SmartScreen blocks
the installer at first.

*Reconstructed from criteria 6 and 9 of `docs/reviews/PROPOSTA_CRITERI_1_0.md` (decisions of 2026-12-07).*

## D20 — Code and user documents in English; the working documents for Matteo in Italian

Code, comments, commit messages, `CHANGELOG.md`, `README.md` and the guides of `docs/` are in English; the roadmap,
the plans and the reviews of `docs/reviews/` are in Italian.

Why: the product's users read English; the project's owner works in Italian.

Rejected: the sources record none.

Cost: two languages in `docs/`; the Italian working documents are public (criterion 10 of the 1.0 moves the closed
ones to an `archive/reviews` branch).

*Reconstructed from `CLAUDE.md` (`64965faa`, 2026-11-15).*

## D21 — Settings are one versioned JSON file; a value that cannot be read costs only itself

`config.json` holds every setting under a `ctrlgit.` key, with `ctrlgit.configVersion` and `ctrlgit.appVersion`.
Older versions are migrated when read, keys of a newer version are kept and written back, and a value of the wrong
type resets only its setting; the file as it was goes to `config.json.bak`.

Why: settings export and import between versions (`aac0fbeb`), and settings that did not survive a restart
(`dfb8135b`).

Rejected: the sources record none.

Cost: every key name is a promise ([data.md](data.md#what-never-changes)); migrations need tests on recorded old
files.

*Reconstructed from `aac0fbeb` (2026-10-25) and `crates/ctrlgit-core/src/config.rs`.*

## D22 — No new AI feature until the AI assistant is reviewed as a whole; nothing that may be a secret is sent unasked

A commit message is prepared first and sent separately: when the changes give a literal value to something named like
a password, key or token, nothing goes until the user sees it and chooses *Send to AI*; credential files are refused
outright. New AI functions (explaining a commit, describing a pull request) wait for a review of the whole assistant.

Why: Matteo, 2026-11-15: the limits of context, the secret check before sending ("fundamental") and the AI conflict
window need rethinking first.

Rejected: adding AI functions one by one meanwhile.

Cost: the AI features stay as they are until that review.

*Reconstructed from `e02decb6` (2026-11-12) and the roadmap item "AI, da ripensare per ultima".*

## D23 — SSH keys are made and read in process; a passphrase never goes on a command line

Key pairs (ed25519) are made with the `ssh-key` crate, never replacing a file, the private half readable by the owner
only; `known_hosts` is edited in place as `ssh-keygen -R` does. The `ctrlgit.ssh.mode` setting leaves ssh to the
system by default.

Why: no `ssh-keygen` needed and no passphrase visible on a command line.

Rejected: running `ssh-keygen`.

Cost: a crate to keep up to date (`ssh-key` 0.7, stable since 0.35; its release candidate was pinned before, to avoid a
second RustCrypto stack).

*Reconstructed from `7b97bbb1` (2026-11-11) and `Cargo.toml`.*

## D24 — The libraries build without a C compiler

Syntax colours use `syntect` with the pure Rust regex engine (`regex-fancy`), "so no C library is built on any
platform".

Why: building on every platform without a C toolchain.

Rejected: syntect's default Oniguruma engine.

Cost: syntax colours cost about 0.9 s of a core per 10 000 lines (`performance` skill), split over the cores for long
documents. The executable itself links `mimalloc`, which does need a C compiler, which is why the macOS cross check
covers the libraries but not the binary.

*Reconstructed from the workspace `Cargo.toml`, the `performance` skill and criterion 6 of
`docs/reviews/PROPOSTA_CRITERI_1_0.md`.*

## D25 — A force push from the drop menu asks first

*Force Push (with lease)* of the drop menu (`branch.drag-and-drop`) opens **Confirm Force Push**, which says which
remote branch it replaces; `"Force with Lease"` there runs the push leased on a tip the branch contained, and the plain
`--force` of that dialog is not offered for it.

Why: §7 of the guide promises an explicit confirmation before any destructive push, and every other entry asks; a
menu entry picked after a drag is easy to pick by mistake.

Rejected: the menu entry as the confirmation (no reference client documents a confirmation for a force push from a
drag; Client D keeps force as an option of its push dialog).

Cost: one more click for a force push started by a drag.

*Matteo, 12/12/2026 (0.32, phase 3; was Q13).*

## D26 — The interface says *working tree*, never `"Working Copy"`

The files checked out are the *working tree* in every text of the window, the README, the guide and these documents: the radio
`"Apply to Working Copy (git apply)"` of **Apply Patch from File** and the notes of the patch exports become *working
tree* (`patch.apply`, `patch.export`, `patch.export-working`, `stash.export-patch`). Once no text of the interface says
it, `"working copy"` joins the **Avoid** column of the [glossary](glossary.md).

Why: it is git's word (`git help glossary`, `git worktree`), the glossary's and the rest of the window's; two words for
one thing make a reader look for two things.

Rejected: `"working copy"` everywhere (the word of Subversion and of some clients; it would change the glossary, the
guide and most of the window).

Cost: a handful of texts and their tests change (milestone M6, M4 for `patch.export`).

*Matteo, 13/12/2026 (0.32, phase 6; was Q11).*

## D27 — A cherry-pick stays a rebase, and the window calls it a cherry-pick

A cherry-pick of ordinary commits keeps running `git rebase -i --autostash HEAD` with the commits as `pick` lines:
the editor can reorder, reword, squash or drop them before anything is applied, and the working changes are stashed
and put back. What the user sees calls it a cherry-pick: a stop on a conflict shows *Cherry-pick Conflicts*,
*Picking <source> onto <target>*, and buttons that name the cherry-pick; the guide says that git sees a rebase, so a
terminal goes on with `git rebase --continue`. A selection with a merge commit keeps `git cherry-pick -m <parent>`.

Why: the interactive editor is the feature, and the rebase is the engine that gives it, with one way to stop,
continue and abort; the only part that misleads is the name on screen. It is a deliberate exception to D15 (the
command a user would type): a change that "fixes" it back to `git cherry-pick` needs a new decision.

Rejected: `git cherry-pick` when the editor's plan is unchanged and the rebase otherwise (two engines for one action,
size M); `git cherry-pick` always (it loses the editor's reword and squash).

Cost: a stop is a rebase for git and in the reflog (*rebase (pick)*), so `git cherry-pick --continue` and
`--abort` in a terminal do not apply; the guide says so (`pick.cherry-pick`, milestone M1).

*Matteo, 13/12/2026 (0.32, phase 6; was Q12).*


## D28 — Instances merge their settings when they save

Several CtrlGit processes share `config.json`. Each save reads the file again under a lock between processes
(`config.json.lock`, held only while the file is read, merged and written) and makes a three-way merge: the settings as
this instance last read or wrote them, the file as it is now, and this instance's settings. A setting changed on one
side keeps that side's value (a list in its order); changed on both, the instance saving wins, unless it removed what
the other changed, which stays. Lists and per-repository maps changed on both sides merge item by item (recent, trusted, hidden refs, groups, first-parent,
AI instructions, worktree lists, links, self-hosted servers); a custom theme is one whole. The keys of the window
(open tabs, last repository, panel widths and visibility, the sidebar's open sections, the merge tool's split) are
always the saver's. The saving instance does not take the other's changes into memory: it sees them at its next
start. `commit-messages.json` is merged the same way, repository by repository (D30).

Why: two windows change the same lists all the time (a repository opened or trusted in each), and with the last save
winning one of them was forgotten without a word (`settings.save`).

Rejected: one window that hands a second launch to the first (a product change, to be decided apart); a lock without
a merge (the second save would still write its stale copy).

Cost: each save reads the file once more; keys are written in alphabetical order.

*Matteo, 18/12/2026 (0.34 plan, phase 3; was Q4).*

## D29 — A settings file that cannot be read is never written over

A `config.json` that is there but cannot be read is read again five times, 100 ms apart. If it still cannot be read,
CtrlGit starts on the default settings and never writes the file, on exit neither; a banner above the graph says so,
with the path, the error, **Retry** and **Show in Folder** (also *Preferences: Retry Reading the Settings File*). A
successful Retry takes the file's settings with what was changed since laid over them (its tabs and layout too), and
saving starts again. A
file that opens but is not JSON is copied to a dated backup first, then written as before; without its backup, it is
treated as unreadable. Backups are dated (`config.<date>-<time>.json.bak`), the ten latest kept. Values that a newer
version wrote and this one cannot read are written back as they were, and a newer version's servers keep their
keychain tokens (was Q5b of the 0.34 plan).

Why: on Windows a file read while another instance renames its save into place fails for a moment, and the next save
wrote the defaults over every preference, recent repository and trusted folder of the user (`settings.read`).

Rejected: a backup of the defaults and a save anyway (the user's file would still be replaced); one `config.json.bak`
(a second repair overwrote the first one's copy).

Cost: up to 0.4 s more at a start that meets a file being renamed; changes made while the file cannot be read last
until CtrlGit closes unless Retry reads it.

*Matteo, 18/12/2026 (0.34 plan, phase 3; was Q5 and Q5b).*

## D30 — A history of the user's text is never written over without a copy

`commit-messages.json` has a version (2; a file without one is version 1, read as it is). A file that cannot be read
as a history is copied to `commit-messages.<date>-<time>.json.bak` (the ten latest kept) and the history starts empty;
without that copy the file is not written. A file over 4 MB or over its limits is copied, then trimmed, the oldest
messages first; one over 64 MB is moved aside unread; the status bar says these, with the copy's path. One of a newer
version is copied, then read, without a word. Each save takes the lock of `commit-messages.json.lock`, reads the file
again and merges it repository by repository with what this process last read or wrote: what another CtrlGit added is
kept, and *Clear History* forgets the repository's messages in the file, the other's included. The keychain's list of
entries is read again just before it is written, so a token another instance saved is kept (no lock between the
processes: two saves at the same moment can still drop one from the list).

Why: a damaged or large file, or a second window, replaced the whole history at the next commit, silently (RS3).

Rejected: accepting the loss (the messages are the user's text); a backup without a status message (the user would
not know where the messages went).

Cost: each commit reads the history file once more.

A message being written goes there too, with no question, when its tab or CtrlGit closes or something takes its place
(`commit.previous-messages`); the tab starts empty when the repository is opened again, as decided on 14/12/2026. The
file's format does not change. *Matteo, 02/01/2027 (plan by root causes, question 5).*

*Matteo, 18/12/2026 (0.34 plan, phase 3b; was Q6).*

## D31 — Releases are built and published by GitHub Actions, macOS as a preview

A `vX.Y.Z` tag runs the tests on Linux, Windows and macOS, builds the 12 packages, checks them (all but the
Windows portable zip) and publishes the release with the version's section of the changelog. The commit of a release
runs no tests on `main`: its tag, pushed right after, runs the same jobs on the same commit. The two macOS packages are
published, and the README, the guide and `packaging/release-notes.md` say that nobody has tried them on a Mac; macOS stays out of the 1.0 (D19).

Why: the repository is public since 16/12/2026, so the runners are free, and nothing is copied by hand between the two
nodes.

Rejected: publishing without macOS when its packages are ready and only the machine was missing; building on the two
nodes as D18 did, kept in the `release` skill for when Actions cannot be used.

Cost: nothing is published until GitHub has a macOS machine free. For 0.35.0 the two macOS builds were cancelled once for
want of one, then one could not mount its image; built again, it did.

*Matteo, 21/12/2026 (Actions from 0.35) and 25/12/2026 (0.35.0 waited for macOS; the tests run once).*

## D32 — A stopped operation is ended only by Continue, Skip or Abort

While a merge, rebase, cherry-pick, revert or `git am` is stopped, what would end it by the way, start another one over it
or put its files aside is refused before git runs, and says how to get out: *A merge is in progress: Continue or Abort it
first, then stash*. So for a stash (of everything, of what is staged, of chosen files), a reset, a pull, a merge, a
fast-forward, a rebase, a drop, a cherry-pick, a revert, a patch applied as a commit, an amend and a `fixup!` or `squash!`
commit, as already for a checkout; and for the update of a submodule with one stopped in it. *Unstage All* takes the files
out of the index and leaves the operation. One check in the core (`ops/in_progress.rs`), the menus and the palette saying
the same before the click; `tests/history_moves.rs` fails when a command that moves the history skips it.

Three things are not refused. A **bisect** is made of checkouts and stops nothing. **Between two commits of a series** of
cherry-picks or reverts a stash runs: git forgets nothing, and says itself to stash the changes in the way of the next one (whose
*Continue* CtrlGit refuses, as git would leave that commit out).
At a **stop of a rebase whose commit is already in the branch** (an `edit`, a `break`, an `exec` that failed, a commit made
by hand at a conflict; never a `squash` or a `fixup` in conflict) a reset, an amend, a commit and a stash run: that is
what the stop is for, `git reset HEAD^` is how a commit is split, `git help rebase` says to stash what is not committed yet to
test each part, and git forgets nothing there: the rebase waits where it was. *Discard all changes* ends a
merge, a cherry-pick or a revert because its question says so.

Why: `git reset`, `git stash` and a rebase with an autostash forget a merge, a cherry-pick or a revert and say nothing;
the commit made after has one parent, or the wrong author, and at a conflict of a rebase the commit it stopped at leaves
the branch at the next *Continue* (roots R5 and R6 of `docs/reviews/PIANO_PER_RADICI.md`).

Rejected: asking (one more question answered without reading); git's own behaviour, which is silent; refusing at an
`edit` stop too (the guide's way to split a commit would be gone).

Cost: stricter than git: a stash in the middle of a merge, or at a conflict of a rebase, needs a terminal.

*Matteo, 24/12/2026 (plan by roots, question 3; phase 1 of the 0.36). The stash at a stop of a rebase whose commit is in the
branch: Matteo, 28/12/2026; refused until then, it left no way out in the window but a commit or a discard, as* Continue
*does not go on over changed files.*

## D33 — The commands of a stopped rebase are asked about when it goes on, not when its repository opens

A stopped rebase may have commands left to run, the `exec` lines of its list first of all. *Continue*, *Continue without
hooks* and *Skip* show them whole and ask, once for each rebase; without an answer nothing runs and nothing changes. What a
command runs in turn (a script, a program) is not looked into. One check in the core (`ops/commands_ahead.rs`), before anything is done and again where git
is started, so that the panel, the banner, the palette and any later way in are the same. When the list changed between the
question and the answer, the question is asked again.

Nothing is asked about a plan made in CtrlGit, also after CtrlGit was closed, about the lines CtrlGit writes for a *Reword*, or
in a repository the user trusts (D12). Which commands were typed or allowed here is kept in the config folder, by the
repository's Git folder and the commit the rebase started from, never in the Git directory.

Why: D12 promises that a repository's own commands run only after a question; and whoever has a rebase of their own with `exec`
should not meet one each time the repository opens.

Rejected: listing them in *Trust This Repository?* (a question at every opening, for a rebase one may never continue); trusting
the whole repository with the answer (more than was asked).

Cost: one question for a rebase begun in a terminal with `--exec`, or stopped by a CtrlGit before 0.37.

*29/12/2026, first phase of the 0.37.*

## D34 — What a merge strategy starts is asked about when the repository opens; the list of a new rebase is fixed

Git calls a merge strategy that is not one of its own by its name (`git merge-<name>`), in a rebase and in a cherry-pick. When the
settings name one (`pull.twohead`), the repository's aliases that lead to it, or a name that is no program's, are commands of
the repository like its other settings: they are listed in **Trust This Repository?** (D12, `trust::commands_run_by`), once, before
anything starts. An alias of that kind that no setting names, one of the user's own settings and a program of the user's on the
`PATH` are not asked about. So are listed there two settings read with the merge itself: the options of a branch's merges
(`branch.<name>.mergeOptions`) that are not only about how it merges, and a comment text (`core.commentChar`, `core.commentString`) that
has a blank or starts with a letter or a digit. The options kept for a strategy that is a program are shown with it when the operation goes on (D33).

For the list of steps git writes as it begins a rebase nothing is asked: every rebase, pull and submodule update CtrlGit starts
gets `rebase.instructionFormat` empty and `i18n.logOutputEncoding=UTF-8`, so that it has one line for each commit, with its subject.
Nobody edits that list: CtrlGit writes the one of a plan by itself.

Why: these settings are there when the repository opens, as those of D12, while the commands of D33 belong to one rebase,
which one may never go on with. A question for the format would be about something nobody sees.

Rejected: a question as each operation starts (the same one again and again, in each way in); giving the strategy to git on the
command line (a user's own would no longer count).

Cost: the question at the opening of a repository with such settings. A rebase begun in CtrlGit and looked at in a terminal (`git
status`, `git rebase --edit-todo`) shows the subjects alone, whatever format the user chose.

*29/12/2026, first phase of the 0.37.*

## D35 — What can't be read stays as it was shown, and what goes by it refuses

A part of the repository a refresh can't read (the changes, the branches, the history, the stashes, the operation in
progress…) is named above the graph with git's words, stays on screen as it was last read, and the actions that go by it
are off or refuse with the reason (`RepoState::unread`).

Why: a failed read became an empty list, shown as a fact. *Working tree clean* over changes, a detached `HEAD` for a damaged
branch, and, in a merge, a conflict taken for solved, whose picks not saved were dropped (STATUSREAD-2).

Rejected: an error in place of the whole window (one damaged branch would hide everything that can be read); an empty list
with a warning (what was hidden, picked or selected would be forgotten); the old list with its actions on (a stash popped by
a number that may name another one).

Cost: what is shown may be old, and says so. What acts on a commit by its id goes on, as it reads again by itself.

*The plan by roots, phase 11, which Matteo put in the 0.37 on 29/12/2026.*

## D36 — The search of the whole history is a job of its own, reads the commits themselves, and never the commit-graph

The funnel's search runs apart from the refresh, on its own threads: it gives what it finds as it goes, counts all of it and
keeps 32 bytes for each. When the history moves, only what changed is looked at (`history_search::catch_up`). It walks and reads
the commits in process, and git reads them where the walk would not be git's, for the same comparison.

Why: inside the refresh, the list of changes waited for the search (17 s on the Linux kernel) and every commit or fetch started it
again. The commit-graph would halve the time (0.81 to 0.39 s on 300 000 commits, 12 to 5 s on the kernel, in a prototype), but the
first commit found comes later (10 to 95 ms), a search stopped answers later (9 to 692 ms on the kernel), and a file with one
wrong parent hides commits with no error, which git itself does not notice.

`git rev-list <new> --not <old>` is not enough to know what changed: where six or more commits are dated before their parents (a
clock behind) it names commits as gone that are not. The search notes where the dates go backwards (`git::inproc_walk::Skews`), the
walk goes past those places, and where they change the order of other commits the whole history is searched again.

Rejected: git reading the history everywhere (a process, nothing before it ends in order, and other names for the same authors);
counting only as many as are listed (*2000+* said nothing).

Cost: on the kernel the whole answer takes as long as git's. Two engines are kept equal by
`graph_filter_search__in_process_and_git_find_the_same_commits`.

*Step 2 of the long history (0.37), 30/12/2026; the prototype's numbers are in `docs/reviews/ANALISI_F1_F6.md`, 3.3.*

## D37 — No version called 1.0: every open item is closed, in one order, and losses come before speed

The work no longer aims at a 1.0 with ten criteria. Every open item of `docs/ROADMAP.md` is closed one after the other, in the order
of its section *L'ordine del lavoro*: what can still lose work, then the graph with an index of the whole history, then the rest;
four weeks of use with no new feature come at the very end.

Why: people use CtrlGit every day at work already (since 0.34), so a number promises them nothing, and a loss costs them more than a
slow scroll through a million commits.

Rejected: stopping at the ten criteria and leaving the lower priorities for later; pages that grow (step 6 of the long history) before the
index, which removes the pages.

Cost: no date. Until the index, reaching the last commit of the Linux kernel takes 314 s (measured on 31/12/2026). Where a document says
*criterion N of the 1.0*, the criterion holds as a measure of quality; what D19 says of macOS and of signing holds.

*Matteo, 31/12/2026; the order was left to the session that directs the work.*

## Open questions

- **Q1** — Why is every HTTP request a `curl` process rather than a Rust HTTP client in the process? Each request pays
  the process start D4 tries to avoid. No source records the reason (D11; areas `forge.`, `pr.`, `ci.`,
  `account.`).
- **Q2** — Is REST through the Settings account meant to replace `gh` and `glab` everywhere? Creating a pull request
  never uses them, but listing pull requests, checking one out and the CI status's token still prefer them when
  installed (D11; areas `pr.` and `ci.`).
- **Q3** — Does the in-process status read stay within 1.2 × `git status` on the work computer, with its
  antivirus? On the Windows node it is 1.04 to 1.16 times since the walk for untracked files runs on several
  threads (phase 1 of the 0.32 plan, `docs/reviews/MISURA_FASE1_0.32.md`); the *Performance Report* of the work
  computer is awaited (roadmap, *Alta priorità*; D3; area `repo.`).
- **Q7** — The avatars' cache on disk has no bound and no eviction, against Rule 6 of the `performance` skill. Should it
  get one (area `forge.`)?
- **Q8** — Which areas move first to the `Outcome` contract of D1, and is a plan engine (one place for the Git Console,
  Undo and confirmations) wanted at all? The roadmap does not say yet.
- **Q9** — Should a discard of lines or hunks, which the bin does not take, be recoverable? The roadmap only says to
  consider keeping discarded content in git (`hash-object`) with a *Recently Discarded* list after the release (D7;
  area `changes.`).
- **Q10** — The 1.0 measures the antivirus's cost only through the *Performance Report* of one work computer. Is one
  machine enough to call criterion 3 met (D4)?
