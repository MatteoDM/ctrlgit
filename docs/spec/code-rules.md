# Code rules

The rules CtrlGit's code follows, numbered `R<theme>.<n>` so that a review can cite one. Most come from `AGENTS.md`
and the project's skills (`.claude/skills/*/SKILL.md`), which keep the detail, the cases that led to each rule and
their regression tests; this page names the rule and says how it is checked.

Each rule says where it comes from (**Source**) and its status:

- *Enforced*: a command fails when the rule is broken. The command is named, and the table at the end lists them.
- *Followed*: true of the code today, checked only by review. Its breaks were searched for on 2026-12-11 (what was
  searched is said), and the exceptions found are named.
- *Target*: not yet true, or not yet checked; the rule says how it becomes true. New code and code changed anyway
  follow it now.

A change that needs to break a rule changes this page first, in its own commit, with the reason.

GitHub Actions runs again since 16/12/2026 (`AGENTS.md`): the *CI and Release* workflow runs the tests on Linux,
Windows and macOS and the *Lint* job, the *Dependencies* workflow `cargo deny`, the *Specification* workflow
`docs/spec/check.sh`. The same commands run by hand before every commit: the `verify` skill on the Linux node,
`scripts/win.sh test` and `scripts/win.sh clippy` on the Windows node. A rule marked *Enforced* fails one of those
commands.

## 1. Dependencies

- **R1.1** Every crate in `Cargo.lock` has a license of the allow list of `deny.toml`, comes from crates.io (unknown
  registries and git sources are denied), is not a wildcard or yanked version, and has no known vulnerability. The
  one advisory ignored (`RUSTSEC-2026-0543`, chrono unmaintained) carries its reason there. A new license is added to
  `deny.toml` and to `packaging/about.toml` in the same commit. *Source: the SPDX license list; project choice for the
  list.* *Enforced: `cargo deny check` (the verify skill, step 3, when dependencies change; the Dependencies workflow
  on every dependency change and weekly); the packaging stops on a license missing from `packaging/about.toml`
  (`scripts/third_party_licenses.sh`, cargo-about).*
- **R1.2** `Cargo.lock` is committed, and every build, test and lint runs with `--locked`; a dependency change commits
  the lockfile with it. *Source: project choice (`AGENTS.md`, the verify skill).* *Enforced: `--locked` in
  `cargo check`, `cargo test` and `cargo clippy` fails on a stale lockfile.*
- **R1.3** What changes a repository runs the installed `git` executable. libgit2 is never linked. gitoxide (`gix`,
  without its default features, no network) only reads, and only as a stand-in for a `git` command that stays in
  place. *Source: the `add-git-operation` skill; the promise "Git decides" of [product.md](product.md).* *Followed:
  `Cargo.lock` has no `git2` or `libgit2-sys`; `git/inproc*.rs` hold reads only.*
- **R1.4** `ctrlgit-core` depends on no UI crate (no egui, eframe, rfd); `ctrlgit-ui` depends on `ctrlgit-core`; the
  app (`apps/ctrlgit`) on both. *Source: the architecture (`docs/ARCHITECTURE.md` §2).* *Enforced: the crate graph;
  `crates/ctrlgit-core/Cargo.toml` lists no UI crate, so a `use egui` there does not compile.*
- **R1.5** `ctrlgit-ui` starts no `git` process itself: every git command goes through `ctrlgit_core::git::exec`
  (R9.1). The external programs it starts are the system's file pickers on Linux (`zenity`, `kdialog`,
  `crates/ctrlgit-ui/src/dialog.rs`) and what `open` hands a folder or a link to. *Source: the `add-git-operation`
  skill ("Panels do not run git themselves").* *Followed: `Command::new("git")` appears in `ctrlgit-ui/src` only in
  test modules.*

## 2. Features

- **R2.1** A git operation is a function of `ctrlgit_core::ops::<subject>` in the module of its subject, re-exported
  by `ops/mod.rs`, with `root: &str` first and `AppResult<T>` as its result. Its parser, when it needs one, is a
  `parse_*` function of `git/parse.rs` or beside it. *Source: the `add-git-operation` skill.* *Followed.*
- **R2.2** Views do not run git: the sidebar, the graph and the inspector return actions (`SidebarAction`,
  `GraphAction`, `InspectorAction`, `BranchAction`) that the app's handlers match on. The exceptions are named in
  `docs/ARCHITECTURE.md` §6 (the *Git Line Ending Conversion* card of Settings; reads of cached files by panels).
  *Source: the `add-git-operation` skill; `docs/ARCHITECTURE.md` §6.* *Followed.*
- **R2.3** Every action a user may want to run by name is a `PaletteCommand` in `ALL`, with a title that starts with
  one of `TITLE_PREFIXES` (`Git:`, `File:`, `View:`, `Preferences:`, …), is unique, and ends with `…` when a dialog or
  a second step comes first; an arm of `PaletteCommand::unavailable` says, from `PaletteContext` (state the app
  already holds, never git or the disk), why it cannot run now. *Source: the `feature-completeness` skill, §1;
  decision D14.* *Enforced: `cargo test` (`every_command_is_listed_once_with_a_category_and_its_own_title`,
  `every_command_says_when_it_can_run` in `crates/ctrlgit-ui/src/modals/command_palette.rs`).*
- **R2.4** A palette command calls the method the button, the menu or the inspector calls, so that confirmations,
  refusals and status messages are the same; a destructive one goes through `request_destructive`. Something to
  choose is a second step of the palette (`open_pick`), never a guess. A toggle shows its state. *Source: the
  `feature-completeness` skill, §1.* *Followed (review).*
- **R2.5** Whatever a feature needs (git itself, a name and email, a key, an account, a CLI) is set up inside the
  app, on the Settings page a user would look on, with a `Preferences:` command; what it lacks is said where the
  action is, with the button that fixes it, before the user tries. *Source: the `feature-completeness` skill, §3–4;
  [product.md](product.md#what-stays-the-same).* *Followed: held for the cases its tests name
  (`e2e_the_commit_box_asks_for_a_name_before_git_refuses_the_commit`,
  `e2e_the_first_screen_lists_the_recent_repositories_and_says_when_git_is_missing`); review for the rest.*
- **R2.6** Every palette command has a card: every `PaletteCommand` variant registered in
  `crates/ctrlgit-ui/src/modals/command_palette.rs` is on the **Commands** line of exactly one card of
  [features/](features/README.md), and every command a card lists is registered. *Source: ISO/IEC/IEEE 29148
  (traceable requirements); project choice.* *Enforced: `docs/spec/check.sh` (`catalog.py --commands
  crates/ctrlgit-ui/src/modals/command_palette.rs --command-pattern '(PaletteCommand::[A-Z][a-z][A-Za-z]+)'`, both
  directions; "exactly one" is checked by review), in the verify skill.*
- **R2.7** A change the user can see updates, in the same commit, its card in [features/](features/README.md), the
  user guide (`docs/USER_GUIDE.md`, and `README.md` where it lists the behavior: shortcuts, settings keys), and a line
  under `## [Unreleased]` in `CHANGELOG.md`; and `catalog.py` passes on the catalog. *Source: `AGENTS.md` ("A visible
  change updates `CHANGELOG.md` … and the user docs in the same commit"); the verify skill, §6; Keep a Changelog.*
  *Review for the content. Enforced for the check: `docs/spec/check.sh`, step 6 of the verify skill.*
- **R2.9** The documents for the user (`README.md`, `docs/USER_GUIDE.md`, `packaging/release-notes.md`) are derived
  from the specification: they promise only what a card of [features/](features/README.md) or a scenario of
  [quality.md](quality.md) says. A number of a quality (how fast, how much memory, how smooth: ms, FPS, MB of RAM,
  seconds to open) is given by a measured QA row that its paragraph, list item or table row cites, or the sentence
  is not there; a size, a time or a percentage that is a behavior (a limit, a timeout, an interval, a zoom step the
  code sets) is the one its card writes. A claim without a number (*fast*, *safe*, *never*) is held to the same: a
  card or a QA row says it, or the claim goes. The `config.json` example uses keys of `AppConfig` with their
  defaults, every key combination written (in code or in prose) is one of `crates/ctrlgit-ui/src/keys.rs` or of the
  *Keyboard Shortcuts* page (the README's table lists every shortcut), and a palette command cited by its title
  (*Git: Push To…*) is a title of the palette. *Source: decision of 2026-12-16 (the README promised < 60 MB of RAM
  and 60 FPS, never measured, from 2026-10-18 to 0.33.0); R2.7.* *Enforced for the numbers, the keys, the
  shortcuts and the titles: `docs/spec/check.sh` (`user_docs.py`, which first runs its own test cases). What the
  script cannot tell is left to review: whether a number in a sentence about speed or memory is one (it looks for
  the words of `QUALITY_WORDS`), single keys without a modifier, and the claims without numbers. Exceptions:
  `KEY_EXCEPTIONS` in `user_docs.py`, each with its reason (today three keys of text fields and of an Italian
  keyboard).*
- **R2.8** A new operation, and one changed anyway, takes the shape of the [feature contract](feature-contract.md):
  it decides without running anything and returns what it needs next (`Outcome`), so that it is tested without git
  and its plan shown, logged and undone by one engine. *Source: decision D1 ([decisions.md](decisions.md)).*
  *Target: no feature has that shape today; the [roadmap](roadmap.md) takes it area by area.*

## 3. Work, threads and effects

- **R3.1** Nothing that runs every frame (`ui()`, `logic()`, a panel's drawing, `palette_context`) asks the operating
  system: no filesystem probe (`metadata`, `exists`, `is_file`, `read_dir`), no PATH lookup (`which`), no reading of
  the configuration, no process. The answer is cached and refreshed on a thread or on an event (a setting changed,
  the window focused, a refresh done). *Source: the `performance` skill, Rule 1; `AGENTS.md`.* *Followed (review, with
  the skill's checklist); `is_editor_available` is the case that broke it.*
- **R3.2** What a frame costs depends on what is on screen, not on the size of the repository: lists are drawn with
  `show_rows` or `rows_in_view`, long texts are laid out once and painted by the rows in the clip, summaries of a
  whole document cost O(pixels), and no per-frame allocation is proportional to the number of files, commits or
  lines. *Source: the `performance` skill, Rule 2.* *Followed; shape-count tests hold the views that broke it
  (`unified_view_draws_only_the_rows_in_view`, `the_ruler_draws_a_few_rectangles_per_lane_however_long_the_diff`,
  `e2e_graph_rows_paint_only_the_lanes_inside_the_graph_column`).*
- **R3.3** Work that runs git, or reads many files, runs on a background thread; the UI thread never waits for it.
  Results come back over a channel tagged with an epoch or a request id, and stale ones are dropped. A read the user
  can outrun (scrolling, arrow keys) goes through a queue the view rewrites each frame or a `LatestReader`, never a
  thread per request. A worker's panic still answers (`repo_work::run_caught`, `worker::answer_or`). *Source: the
  `performance` skill, Rule 5; `docs/ARCHITECTURE.md` §5.* *Followed.*
- **R3.4** Writes to one repository never run at once: each takes the repository's write lock
  (`repo_work::WriteLocks`) and local jobs run in click order on that repository's worker. *Source:
  `docs/ARCHITECTURE.md` §5.8.* *Followed.*
- **R3.5** Every cache has a bound in bytes, an eviction order, and an owner that frees it when its view closes;
  data derived from a text is tied to the text by an `Arc` and a `Weak`, never by a pointer and a length. *Source:
  the `performance` skill, Rules 2 and 6.* *Followed.*
- **R3.6** No git process per file: an action on a selection runs one command for all its paths, split to fit the
  command line (`command_line_runs`, `COMMAND_LINE_BUDGET`); the checks around it read in process. A batch that fails
  is retried path by path so the others still apply. *Source: the `performance` skill, Rule 3.* *Followed;
  process-count tests hold the cases that broke it (`discarding_many_files_runs_a_few_git_commands`,
  `git_commands_since` in the e2e tests).*
- **R3.7** An in-process read gives exactly what its `git` command gives in everything the app shows or uses, or
  returns `Err` so that the caller runs `git`; with `ctrlgit.git.inProcessReads` off or `CTRLGIT_NO_INPROC=1`, nothing
  gix produced reaches the user. Each read has its comparison in `tests/inproc_vs_cli.rs` and its setting test in
  `tests/inproc_setting.rs`; the reads of one request share one configuration check (`config_checked_once`).
  *Source: the `add-git-operation` skill, §1a; the `performance` skill, Rules 3–4.* *Enforced for the existing reads:
  `cargo test -p ctrlgit-core` (`inproc_vs_cli`, `inproc_setting`, `config_checks`); review that a new read adds them.*
- **R3.8** A change to a hot path is measured before and after, in release, on the large repositories of
  `scripts/bench_repos.py`; both numbers go in the commit message, and no benchmark may get worse. *Source: the
  `performance` skill, Rule 0; `AGENTS.md`.* *Followed (review).*

## 4. Errors

- **R4.1** No panic on a path a user can reach: a core function returns `AppResult<T>`, never `unwrap()`s what git
  printed, and says a failed precondition in a sentence of its own rather than leaving git's stderr as the only
  message. *Source: the `add-git-operation` skill, §1.* *Followed: outside test modules, `unwrap()` is left only on
  `JoinHandle::join` in `ctrlgit-core/src/repo.rs` (a thread's panic raised again inside `run_caught`) and once in
  `git/parse.rs`.*
- **R4.2** The result of a step the user believes happened is never dropped (`let _ =`): it is reported. A `git diff`
  that fails is an error in the diff panel, never an empty diff. *Source: the `git-semantics` skill, *Errors*.*
  *Followed; tests: `checkout_of_a_remote_branch_*`, `a_diff_git_cannot_give_is_an_error_not_an_empty_diff`.*
- **R4.3** Git errors are recognised by text only with git's messages forced to English: every git CtrlGit starts
  goes through `git::exec::english_messages` (`LC_MESSAGES=C`, `LANGUAGE` removed). *Source: the `git-semantics` skill,
  *Errors*.* *Enforced for `git_exec`: `git_speaks_english_to_ctrlgit_in_an_italian_session`
  (`tests/git_messages_locale.rs`); review for a new `Command::new(git)`.*
- **R4.4** A panic is written with its backtrace to `ctrlgit_crash.log` in the temporary folder and to stderr; the
  hook never panics again (no `eprintln!`). *Source: `apps/ctrlgit/src/main.rs`.* *Followed.*

## 5. Unsafe code

- **R5.1** `unsafe` is used only to call the operating system (libc, `windows-sys`) and to change the process
  environment before any thread starts, in the modules that need it: `launch_env.rs`, `trash.rs`, `askpass.rs`,
  `contained.rs`, `git/exec.rs`, `ssh/keys.rs`, `crates/ctrlgit-ui/src/scroll.rs` and
  `apps/ctrlgit/src/windows_window.rs`. Every `unsafe` block has a `// SAFETY:` comment saying why it holds. *Source:
  the Rust language's convention; project choice for the places.* *Followed: in the non-test code each file has as
  many `SAFETY:` comments as `unsafe {` blocks; the test allocator of the benchmarks (`e2e_tests/mod.rs`) has none.*
- **R5.2** The `SAFETY:` comment is checked by the linter. *Source: clippy `undocumented_unsafe_blocks`.* *Target: add
  `undocumented_unsafe_blocks = "deny"` to `[workspace.lints.clippy]` once the test allocator has its comments.*

## 6. Size and shape

- **R6.1** Long argument lists and nested callback types are allowed (`too_many_arguments`, `type_complexity`): the UI
  passes per-frame state down by reference and draws with egui closures. Every other default clippy lint applies.
  *Source: project choice (root `Cargo.toml`, `[workspace.lints.clippy]`, with the reason).* *Enforced: `cargo clippy
  --workspace --all-targets --locked -- -D warnings`.*
- **R6.2** A pattern clippy warns about that is deliberate gets `#[allow(clippy::…)]` on the item, with a one-line
  reason; a warning is fixed rather than silenced. *Source: the verify skill, §3.* *Followed (review).*
- **R6.3** `ops/` has one module per subject (`remote.rs`, `branch.rs`, `stash.rs`, …); a helper another module needs
  is `pub(super)`. *Source: the `add-git-operation` skill.* *Followed.*
- No limit on the lines of a function or a file is set today (several UI files pass 4 000 lines); this is not a rule.

## 7. Names

- **R7.1** The documents and the text of the interface use the terms of the [glossary](glossary.md), never a word of
  its **Avoid** column (its *Action names* table included). *Source: Eric Evans, the ubiquitous language; project
  choice.* *Enforced for `docs/spec/` and `docs/*.md`: `python docs/spec/catalog.py docs/spec`; for the string
  literals of `crates/ctrlgit-ui/src` and `crates/ctrlgit-core/src`, outside the tests: `docs/spec/check.sh`
  (`catalog.py --strings`) and the test
  `app_menu_bar__no_text_of_the_interface_uses_a_word_the_glossary_avoids` (`crates/ctrlgit-ui/tests/action_names.rs`).
  A literal that keeps an old word on purpose, as a word the palette's search still finds, says `glossary: old name`
  in a comment. Both read a literal continued over several lines with `\` as one string.*
- **R7.2** Settings keys are `ctrlgit.` followed by dotted camelCase words (`ctrlgit.lfs.autoPrune`); a new key goes
  in an area, `ctrlgit.<area>.<name>`, beside its neighbours. A renamed key keeps the old one readable
  (`#[serde(alias)]` or `migrate_config_object`). *Source: the `add-setting` skill, §1.* *Followed: all 114 keys of
  `AppConfig` match the first form; older keys without an area (`ctrlgit.sidebarWidth`) stay as they are.*
- **R7.3** A test's name is a sentence of the behavior it holds (`discard_unstaged_keeps_the_staged_part`). A headless
  end-to-end test has been named `e2e_<topic>_<behaviour>`; from now on its name starts with its card's identifier
  instead (R11.1). The name given to `run_isolated!` is the test's own. *Source: the `write-tests` skill.* *Followed
  for the form; enforced for `run_isolated!`: a child that ran no test fails its parent ("ran no test").*
- **R7.4** The git GUIs CtrlGit is compared with are never named in the code or the docs. *Source: the
  `git-semantics` skill, §1.* *Followed (review).*

## 8. Comments and documentation

- **R8.1** Code, comments, commit messages, `CHANGELOG.md` and the user and developer docs (`README.md`,
  `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, this specification) are in English; the
  working documents for Matteo (`docs/ROADMAP.md`, plans and reviews in `docs/reviews/`) are in Italian. *Source:
  `AGENTS.md`, *Language*; decision D20.* *Followed (review).*
- **R8.2** A comment says what and why from the user's side; a surprising line says why, and names the review or the
  case that led to it. *Source: project style (the code's own comments).* *Followed (review).*
- **R8.3** A new rule of git's behavior is recorded in the `git-semantics` skill, its case in
  `docs/reviews/GIT_SEMANTICS_AUDIT.md`, the behavior in `docs/USER_GUIDE.md`. *Source: the `git-semantics` skill,
  §4.* *Followed (review).*
- **R8.4** A new module or architectural pattern is described in `docs/ARCHITECTURE.md`; a read left to `git` by the
  in-process reader is listed in its §3.2. *Source: the `add-git-operation` skill, §1a and §5.* *Followed (review).*
- **R8.5** A settings key is listed in the configuration section of `README.md` and the Preferences section of
  `docs/USER_GUIDE.md`. *Source: the `add-setting` skill, §5.* *Followed (review).*
- **R8.6** The settings declared are the settings documented: every `ctrlgit.*` key of `AppConfig`
  (`crates/ctrlgit-core/src/config.rs`, `rename = "ctrlgit.…"`) is a row of
  [features/settings.md](features/settings.md), with its default and the cards it changes, and every row there is a
  declared key. *Source: project choice.* *Enforced: `docs/spec/check.sh` (`catalog.py --settings
  crates/ctrlgit-core/src/config.rs --setting-pattern 'rename = "(ctrlgit\.[^"]+)"'`), in the verify skill.*

## 9. Git, the program CtrlGit drives

- **R9.1** Every git CtrlGit starts goes through `ctrlgit_core::git::exec` (`git_exec`, `git_exec_stdin`,
  `git_exec_without_prompts`, …), which logs it to the Git Console, sets `GIT_TERMINAL_PROMPT=0`, lets git and ssh ask
  in CtrlGit's dialog or forbids them to ask (`askpass`), applies the SSH mode (`ssh::apply`), forces English messages,
  hides the console window on Windows, turns the file system monitor off (`-c core.fsmonitor=false`, decision D13),
  keeps the check of signatures out of what `git log` and `git show` print (`-c log.showSignature=false`; both but
  for `git config`) and gives read-only commands `GIT_OPTIONAL_LOCKS=0` (`is_read_only`). A
  `Command::new(git)` built elsewhere (the clone) calls the same functions. *Source: the `add-git-operation` and
  `git-semantics` skills.* *Followed; tests: `every_mode_reaches_the_commands_the_user_runs_and_the_background_ones`
  (`tests/ssh_mode.rs`), `apps/ctrlgit/tests/askpass.rs`.*
- **R9.2** Arguments are passed as a list, never through a shell, and user input is never joined into one string;
  `--` goes before paths a user gave, and `:(literal)` pathspecs where a path must not be read as a pattern. A query
  typed by the user is text (`--fixed-strings`) unless the UI says *regex*. *Source: CWE-88 (argument injection); the
  `add-git-operation` skill; the `git-semantics` skill, *Searching and comparing*.* *Followed: `sh -c` appears only in
  tests; `cmd.exe` runs only for `.cmd`/`.bat` programs and the Windows terminal.*
- **R9.3** git's output is read in machine-readable forms: `-z`, `%x00`-separated formats, `--porcelain`. *Source: the
  `add-git-operation` skill.* *Followed.*
- **R9.4** An action does what git does, and what the established git GUIs do, for the same action and its edge states
  (an operation in progress, a file staged and unstaged, detached or unborn HEAD, no upstream, an already pushed
  branch): Undo inverts only what it can exactly, a discard of the Unstaged list keeps what is staged, a push is never
  forced by itself, what the user configured in git (`pull.rebase`, `push.default`, `pull.ff`) is not overridden.
  *Source: the `git-semantics` skill (each rule with its regression test); decision D15.* *Followed; each rule of the
  skill is held by its named tests in `crates/ctrlgit-core/tests/` and the e2e tests.*
- **R9.5** Every command that throws away or rewrites files of the working tree (`clean`, `restore`, `checkout --
  <paths>`, `checkout-index`, `rm`, `stash push`, `submodule update`, `reset --hard`, a move to the bin) is written in
  `ops/working_tree_guard.rs`, which reads first what it must keep and says what goes. *Source:
  `docs/ARCHITECTURE.md` §5.3.* *Enforced: `cargo test -p ctrlgit-core --test working_tree_rewrites`
  (`only_the_guard_throws_away_or_rewrites_the_working_tree`).* The commands that write over files by another road
  (`reset --keep`, `read-tree`, `apply --3way`, `sparse-checkout`, a stash put back, `am`), those that delete references
  or objects (`--prune`, `remote prune`, `lfs prune`) and the files CtrlGit deletes itself (`remove_file`,
  `remove_dir_all`) are each listed with what keeps the user's work. *Enforced: `--test other_ways_to_lose`.*
- **R9.6** The git versions CtrlGit depends on are named constants: `RECOMMENDED_GIT` (2.39, the oldest tested),
  `UPDATE_REFS_GIT` and `MERGE_TREE_GIT` (2.38), `MERGE_TREE_TREES_GIT` (2.45), `PULL_AUTOSTASH_GIT` (2.51),
  `MAINTENANCE_GIT` (2.30). An older git runs with a warning, never a block; what it lacks fails with a sentence naming
  the version needed. *Source: decision D17; `crates/ctrlgit-core/src/ops/tools.rs`.*
  *Followed.*
- **R9.7** The working tree's guard and the git semantics rules pass with the oldest tested git (2.39.5), Ubuntu
  24.04's (2.43.7) and the newest released one; a new git release is run before the next release. *Source: `docs/DEVELOPMENT.md`, *Testing
  with other git versions*.* *Enforced when run: `scripts/test-guard-with-git.sh` (by hand, Linux and macOS).*
- **R9.8** One way for every git, not a branch per version. A git action first looks for one way that works the
  same from the oldest tested git (`RECOMMENDED_GIT`, 2.39) up: writing the state files an older git does not write,
  or making the check a newer git makes by itself. A branch by version only when git offers no other way, and then
  it reads the version already cached (`ops::git_version`, never a process more to learn it), has its constant
  (`<WHAT>_GIT: (u32, u32)`) with a comment saying why it is needed and when it can go, and is tested by the old
  gits (`scripts/test-guard-with-git.sh`, R9.7). When the LTS distributions move to a newer git, the oldest tested
  git goes up and the branches below it go, except a check below the oldest tested git that only says what that
  git lacks (D17), instead of a git error: that one stays. *Source: Matteo, 2026-12-13 (0.32 phase 7), against a
  client split by git version; decision D17; the exception approved by Matteo on 2026-12-13 (0.32 phase 8).* *Followed (review): 0.32 adds one branch,
  `MERGE_TREE_TREES_GIT` (2.45) (the one for a tag of a tag, 2.44, is gone: the type `for-each-ref` gives says it); `PULL_AUTOSTASH_GIT` (2.51) follows what that git does, and
  `HOOK_ENABLED_BY_NAME_ONLY_GIT` (2.54 only, its constant since 0.33) turns off by name the hooks that git does not
  turn off by event. `UPDATE_REFS_GIT`,
  `MERGE_TREE_GIT` (2.38) and `MAINTENANCE_GIT` (2.30) are below the oldest tested git and stay by the exception:
  they make a git below it say what it lacks (D17) instead of failing, as do `git init -b` (2.28, recognised from
  git's message) and the stash of staged files only (2.35, from git's error).*
- **R9.9** A file of the user's (one the editor or the merge tool saves, a `.gitignore`, a file exported) is written
  through `ctrlgit_core::whole_files`: whole, or as it was. `fs::write` empties it first, and a full disk then leaves
  neither text. A file of the working tree keeps its place (a rename over it is refused by Windows where another program
  reads it, and loses its permissions); one exported is written beside and renamed. *Source: the study of phase 2 of the
  0.36.* *Enforced: `cargo test -p ctrlgit-core --test whole_files` (`every_file_of_the_users_is_written_whole`).*
- **R9.10** Whether there is a commit yet is asked with `git::head::commit_checked_out`, which has three answers: this
  commit, certainly none, *it could not be read*. The third is refused before anything is touched, with the file and
  the way out. A failed `git rev-parse HEAD` is never "no commit": before the first commit a discard deletes every file
  of the index. *Source: the plan by roots, R2 (ALTRUI-14).* *Enforced: `cargo test -p ctrlgit-core --test
  head_reads`, its exceptions counted with their reasons.*
- **R9.11** A read that fails is not an empty answer. What the window shows of the repository says which part could not
  be read and why (`RepoState::unread`), and stays as it was shown; what goes by it refuses. A failure dropped (`.ok()`,
  `unwrap_or_default()`, `if let Ok`) needs a reason. *Source: the plan by roots, R2 (STATUSREAD-2).* *Enforced: `cargo test
  -p ctrlgit-core --test unread_reads`, its exceptions counted.*

## 10. User interface

- **R10.1** The UI thread never waits: a read a click needs goes through `read_then`, a write through
  `queue_local_job` or `run_git_action_async`. *Source: the `feature-completeness` and `performance` skills.*
  *Followed.*
- **R10.2** A shortcut's name is written once, in `crate::keys::Shortcut`, which names it for each platform; menus,
  tooltips, the palette and the Keyboard Shortcuts page take it from there, never from a `"Ctrl+…"` literal. A new shortcut is
  added to `keys.rs`, `app/shortcuts.rs`, the Keyboard Shortcuts page and the shortcut table of `README.md`. *Source: the
  `feature-completeness` skill, §2.* *Enforced: `every_shortcut_of_the_window_is_on_the_shortcuts_page`,
  `no_two_shortcuts_share_keys`, `shortcuts_are_named_for_each_platform` (`cargo test -p ctrlgit-ui`); no `"Ctrl+`
  literal outside `keys.rs` and the tests (searched); the README table by review.*
- **R10.3** A global shortcut never fires while a text field has the keyboard, nor behind a dialog, a window, the
  palette or a menu. *Source: the `git-semantics` skill, *Keyboard shortcuts*.* *Enforced:
  `e2e_ctrl_z_while_typing_does_not_undo_a_commit`, `e2e_undo_reflog_and_settings_keys_wait_for_a_dialog` and their
  neighbours.*
- **R10.4** Every text field carries the name of its label (`icons::name_field`) and every row painted by hand that
  acts on a click has a role and a name (`icons::accessible`). *Source: WCAG 2.2, 4.1.2 (Name, Role, Value); the
  `feature-completeness` skill, §6.* *Enforced for the dialogs, the palette and the Settings pages:
  `e2e_dialog_fields_palette_rows_and_settings_pages_are_named`.*
- **R10.5** Text in a row that can be narrow is shortened with "…" (`fit.rs`), never cut or drawn over other text,
  at any interface text size. *Source: the `feature-completeness` skill, §6; `docs/ARCHITECTURE.md` §4.6.* *Enforced:
  `e2e_layout_survives_very_long_names`, `e2e_icons_grow_with_the_interface_text_and_nothing_overlaps`
  (`Driver::layout_problems`).*
- **R10.6** Colors and sizes come from the theme (`theme.rs`: `text_muted()`, `danger()`, `RADIUS*`, `list_row_h()`,
  `icon_px()`); buttons from `buttons.rs`, icons from `icons.rs`. *Source: the `add-git-operation` and
  `feature-completeness` skills.* A faint background is a color of the theme at an alpha (`theme::tint`).
  *Enforced: `rule_r10_6__colors_are_the_theme_s` (`crates/ctrlgit-ui/tests/theme_colors.rs`), which lists the files with colors of
  their own and why (avatars, syntax, terminal, splash, file types, the blame's age, BEFORE and AFTER over a picture).*
- **R10.7** Labels use the icon font, never emoji. *Source: project choice.* *Enforced:
  `labels_use_the_icon_font_not_emoji` (`crates/ctrlgit-ui/src/icons.rs`).*
- **R10.8** A dialog opens only through `open_dialog(root, …)`, with the repository where its action started; what its
  buttons hand back runs in that repository (`run_dialog`); an answer from a thread opens a dialog only through
  `offer_modal`. *Source: decision D16; `docs/ARCHITECTURE.md` §5.11–5.12.* *Enforced:
  `only_open_dialog_puts_a_dialog_on_screen` (`crates/ctrlgit-ui/tests/dialog_openings.rs`),
  `what_a_dialog_answers_runs_on_the_dialogs_repository` (`dialog_actions_root.rs`),
  `background_answers_open_dialogs_only_through_offer_modal`.*
- **R10.9** Menus and popups are closed by what they are (`crate::popup::close`, `Ui::close_kind`), and a context
  menu is keyed by what it acts on (`crate::popup::context_menu`), never by its place in a list. *Source: project
  choice (`clippy.toml`, with the reasons).* *Enforced: `disallowed-methods` in `clippy.toml` (`egui::Ui::close`,
  `egui::Response::context_menu`, `context_menu_opened`) with `cargo clippy … -D warnings`.*
- **R10.10** An action that loses work goes through `request_destructive` with a `DestructiveAction`, mapped to its
  `ctrlgit.confirm.*` setting, never to the operation directly. *Source: the `add-git-operation` skill, §3.*
  *Followed (review).*
- **R10.11** Texts written over two source lines keep the continuation `\`, so that no sentence carries the next
  line's indentation. *Source: review of 2026-11-21.* *Enforced:
  `no_text_has_the_indentation_of_a_lost_line_continuation_in_it` (`crates/ctrlgit-core/tests/source_texts.rs`).*
- **R10.12** One action has one name everywhere: in its menus, its buttons, its dialogs, its palette entry, the guide
  and the cards. The name is written once, as a constant or a function of `crates/ctrlgit-ui/src/labels.rs`, which
  the code uses instead of a literal; the table of names, with the words they replaced, is the glossary's [*Action
  names*](glossary.md#action-names). The palette's search still finds a renamed command by its old words. *Source:
  interface review 0.33, B1 and B2 (checkout, force push, stash, reset, the file manager, the merge tool, LFS locks
  and hiding in the graph had three to six names each).* *Enforced:
  `app_menu_bar__one_action_has_one_name_in_menus_buttons_and_the_palette` (`crates/ctrlgit-ui/tests/action_names.rs`)
  fails on a string literal that names one of these actions another way; a name it replaced is added to its list.*
- **R10.13** The name of an action is written in Title Case: every word capitalized but the short ones (*a*, *an*,
  *the*, *and*, *or*, *in*, *on*, *to*, *as*, *of*, *for*, *from*, *with*, *by*, *at*, *into*, *onto*) inside the name. It ends with
  "…" (one character, U+2026) when the entry asks something first (a dialog or a confirmation before anything runs),
  and has none when it acts at once; a submenu has none, and three dots are never written. An entry that deletes or
  discards and asks first is red (`buttons::danger_item`); a force push, which rewrites the remote and asks first, is
  in the warning color (`buttons::warning_item`). *Source: interface review 0.33, B1 and B2; decision of phase 6c
  of the 0.33 plan.* *Enforced for the names of `labels.rs`:
  `app_menu_bar__the_names_of_actions_follow_title_case_and_the_ellipsis_rule` (`crates/ctrlgit-ui/src/labels.rs`)
  and `app_menu_bar__what_asks_before_deleting_is_red_and_a_force_push_in_the_warnings_color`
  (`crates/ctrlgit-ui/tests/action_names.rs`). Followed (review) for the other entries: many still end with "..." or
  write "commit(s)".*

## 11. Tests

- **R11.1** Every card has at least one test whose name holds its identifier, with `_` for `.` and `-`, followed by
  `__`: `branch_create__refuses_a_taken_name` tests the card branch.create. The identifier starts the name, for an
  e2e test too (`branch_create__e2e_refuses_a_taken_name`): the check does not find it after a prefix such as
  `e2e_`. A test of several cards names each of them, or there is one test per card. The `__` trips the lint
  `non_snake_case` under clippy `-D warnings`: it is turned off once per test file (`#![allow(non_snake_case)]` at the
  top of a file of `tests/` or of a test module's file) or on the `mod tests` (`#[allow(non_snake_case)]`), never on a
  single test and never in code that is not a test (Matteo, 2026-12-12). *Source: ISO/IEC/IEEE 29148
  (verifiable, traceable requirements); project choice for the form.* *Target: new and changed tests follow it;
  `python docs/spec/catalog.py docs/spec --tests crates` lists the cards with no test, which is the debt of
  [testing.md](testing.md), and the list only shrinks. The check counts a card as tested when its identifier, dotted or
  with `_`, appears anywhere in the files it reads (sources included), so it is a floor; review checks the test's
  name.*
- **R11.2** Tests run real `git` on throwaway repositories under `std::env::temp_dir()`, with a unique name (process
  id, nanoseconds, a counter), removed when the test ends. A fixture sets `user.name`, `user.email`
  (`@example.invalid`) and `core.autocrlf false`, and initialises with `-b main`. *Source: the `write-tests` skill.*
  *Followed.*
- **R11.3** No test touches the developer's repositories, configuration, keychain, bin or installed CLIs: what saves
  or loads the configuration, and every e2e test, runs in a child process (`run_isolated!`) whose `HOME`,
  `XDG_CONFIG_HOME`, `CTRLGIT_CONFIG_DIR`, SSH folder, CLI folder and bin (`CTRLGIT_TRASH_DIR`) are in a throwaway
  area; the system keychain and bin are turned on only by `main`. *Source: the `write-tests` skill;
  `docs/ARCHITECTURE.md` §7.* *Followed; a test that touches the real keychain is `#[ignore]`d.*
- **R11.4** A test asserts on the repository afterwards (`git status --porcelain`, `rev-parse`, file contents), not
  only on `Ok(())`; a refusal asserts the error and that nothing changed; a destructive flow is tested both cancelled
  and confirmed. *Source: the `git-semantics` skill, §3; the `add-git-operation` skill, §4.* *Followed (review).*
- **R11.5** No sleep decides a result: a test polls a condition with a bounded loop (`run_until`, 30 s; `settle`).
  Sleeps stay only inside such loops or to make a timing happen (a cancel halfway). *Source: the `write-tests`
  skill.* *Followed (review).*
- **R11.6** A fixed bug gets a test that failed before the fix; a rule of the `git-semantics` skill names its
  regression test. *Source: the `git-semantics` skill.* *Followed (review).*
- **R11.7** A per-frame cost gets a test that counts what a long document draws, and a count of git processes before
  and after an action is asserted where the count is the point (`git_commands_since`, `get_git_command_log`).
  *Source: the `performance` and `write-tests` skills.* *Followed (review).*
- **R11.8** A failing test is reported with its output, never retried until green, skipped or weakened. *Source:
  `AGENTS.md`; the verify and `windows-node` skills.* *Followed (review).*

## 12. Formatting and lints

- **R12.1** The code is formatted by rustfmt with its defaults (no `rustfmt.toml`), edition 2024. *Source: Rust's
  convention.* *Enforced: `cargo fmt --all --check` (verify skill, the Lint job); a `PostToolUse` hook
  (`.claude/hooks/rustfmt.sh`) formats every `.rs` file Claude writes, keeping its line endings.*
- **R12.2** Every crate takes the workspace's lint levels (`[lints] workspace = true`), and clippy runs on the whole
  workspace, all targets, with warnings as errors. The Windows and macOS code is linted too: cross clippy of the two
  libraries from Linux, and `scripts/win.sh clippy` on Windows. *Source: Power of Ten, rule 10 (warnings as errors);
  project choice.* *Enforced: `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo clippy -p
  ctrlgit-core -p ctrlgit-ui --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` (and
  `aarch64-apple-darwin`); `scripts/win.sh clippy`.*
- **R12.3** Files are LF in the repository and on the Linux node; the Windows checkout is CRLF (`core.autocrlf=true`)
  and is never edited by hand. The Init templates are kept byte for byte (`-text`) and the shell scripts run in Linux
  containers stay LF (`eol=lf`). Tests never compare text containing `\r\n`. *Source: `AGENTS.md`, *Traps*;
  `.gitattributes`.* *Enforced for the paths of `.gitattributes` (git); followed for the rest. `catalog.py --fix-eol`
  turns a Markdown file of the specification back to LF.*

## 13. Changes and commits

- **R13.1** Before a commit: the verify skill (build, `cargo test --workspace --locked --no-fail-fast`, `cargo fmt
  --all --check`, clippy with `-D warnings`), and for a change that can behave differently on Windows (paths,
  processes, line endings, locking, `cfg(windows)`) `scripts/win.sh test` and `scripts/win.sh clippy`. What ran and its
  numbers are reported, Linux and Windows apart. *Source: `AGENTS.md`; the verify skill.* *Enforced: those commands
  fail; running them is the verify skill's step before every commit (the CI's Test and Lint jobs run them again after a push).*
- **R13.2** A commit message starts with its kind (`fix:`, `feat:`, `docs:`, `test:`, `perf:`, `refactor:`, `chore:`)
  and says the change in a sentence; a branch merged into `main` gets a `Merge:` commit that says what it brings.
  *Source: the history (`git log`).* *Followed.*
- **R13.3** Claude commits only when Matteo asks. Pushing a tag, creating or changing a GitHub release, and force
  pushing are asked first; a release starts only from `/release` typed by Matteo, and is built by Actions.
  *Source: `AGENTS.md`, *Rules*; decision D31.* *Enforced for the commands: the `ask` rules of
  `.claude/settings.json` (`git push *--force*`, `git push *--tags*`, `gh release create *`, …) make them prompt.*

## 14. Secrets and untrusted input

There is no security page yet; these rules cite their sources directly.

- **R14.1** Secrets (hosting tokens, AI keys, a remembered SSH passphrase, credentials git stored) are kept only in
  the system's keychain (service `CtrlGit`, entries `forge:<host>`, `ai:<provider>`, `ssh-passphrase:<fingerprint>`),
  or in memory for the session; never in `config.json`, a log, the Git Console or a crash report. *Source: OWASP ASVS
  (stored credentials); decision D10; the `git-semantics` skill, *Credentials*.* *Enforced:
  `tokens_and_keys_are_saved_in_the_keychain_and_never_in_the_config_file`,
  `old_config_files_move_their_secrets_to_the_keychain` (`crates/ctrlgit-core/src/secrets.rs`).*
- **R14.2** What the user types in a prompt of git or ssh is never logged, and is overwritten once sent; the askpass
  socket answers only a client with the random token of the git CtrlGit started. *Source: `askpass.rs`; the
  `git-semantics` skill, *Prompts*.* *Followed; `apps/ctrlgit/tests/askpass.rs` holds the token.*
- **R14.3** CtrlGit is the last `credential.helper` of every git it starts, after the user's own; only the credential
  code writes `GIT_CONFIG_COUNT` entries into a git's environment. *Source: the `git-semantics` skill,
  *Credentials*.* *Enforced: `only_the_credential_code_writes_git_config_entries_in_the_environment`
  (`tests/git_config_environment.rs`).*
- **R14.4** A repository whose own configuration would make CtrlGit run a program (hooks, filters, credential helpers,
  `core.fsmonitor`) opens only once the user trusts it; the table `trust_keys.rs` classifies every key of git, Git LFS
  and Git Credential Manager, and a key whose documentation is unclear counts as running. *Source: decision D12; the
  `git-semantics` skill, *Settings that run commands*.* *Enforced:
  `the_table_classifies_every_key_the_installed_git_knows` (`tests/trust_keys_cover_git.rs`) fails on a key the
  installed git prints and the table lacks.*
- **R14.5** The environment never moves the repository: `main` removes `GIT_DIR`, `GIT_WORK_TREE` and the rest of
  `launch_env::REPOSITORY_VARIABLES` before any thread starts; a git run in a folder with no `.git` gets
  `safe.bareRepository=explicit`. *Source: the `git-semantics` skill, *Environment*.* *Enforced:
  `main_forgets_the_repository_of_the_environment_before_anything_starts` (`apps/ctrlgit/tests/startup_environment.rs`),
  `tests/repository_environment.rs`, `tests/hidden_bare_repository.rs`.*
- **R14.6** A file of the working tree read for what a repository's content asks (a Markdown image, the file view,
  the editor) is read through `contained.rs`: a regular file inside the repository's folder, links followed one at a
  time and checked, with a size bound. *Source: CWE-22 (path traversal); review of 2026-11-25, M10.* *Followed; tests:
  `tests/contained_reads.rs`, `tests/contained_windows.rs`.*
- **R14.7** An SSH key CtrlGit makes is never written over an existing file, never through `ssh-keygen` with its
  passphrase on a command line, and its private half is readable by the user alone. *Source: the `git-semantics`
  skill, *SSH*.* *Followed; tests: `a_key_is_never_replaced`,
  `ssh_keygen_reads_a_generated_key_with_its_passphrase_only`.*
- **R14.8** The content of a file leaves the machine for an AI provider only after a confirmation that says what is
  sent and where. *Source: the `git-semantics` skill, *AI on conflicts* and *AI on commit messages*.* *Followed
  (review).*
- **R14.9** No network call runs that the user did not cause or a setting does not allow: the background fetch, CI
  statuses, the pull request list, avatars and the update check each have a setting. *Source: project choice
  (`bench_config` turns them all off).* *Followed (review).*

## 15. Stored data

- **R15.1** `config.json` carries `ctrlgit.configVersion`; an older file is migrated when read
  (`migrate_config_object`), with a test that reads a recorded older file (`older_config_files_*` in `config.rs`); a
  file of a newer version keeps its version and its unknown keys when saved. *Source: project choice.* *Enforced:
  `a_file_of_a_newer_version_keeps_its_version_when_saved`,
  `version_hardening_clamps_bounds_migrates_legacy_keys_and_preserves_future_keys` and the `older_config_files_*`
  tests.*
- **R15.2** Every key of `AppConfig` has a serde default, the same one `impl Default` uses; numbers are clamped where
  they are read. A value that cannot be read resets that key only. *Source: the `add-setting` skill, §1.* *Enforced in
  effect: tests read `{}` as an `AppConfig`, which fails for a key without a default.*
- **R15.3** The configuration is written beside and then renamed (`write_atomic_json`), never in place. *Source:
  project choice.* *Followed.*

## What the tools check

Everything not in this table is checked by review.

| Check | Command | Who runs it today | Rules |
| --- | --- | --- | --- |
| Tests (unit, core integration, e2e, source scans) | `cargo test --workspace --locked --no-fail-fast` | verify skill (Linux); `scripts/win.sh test` (Windows); the CI's Test jobs | R2.3, R3.7, R4.3, R7.1, R7.3, R9.5, R10.2–R10.5, R10.7, R10.8, R10.11–R10.13, R14.1, R14.3–R14.5, R15.1, R15.2 |
| Formatting | `cargo fmt --all --check` | verify skill; the Lint job; the rustfmt hook formats on write | R12.1 |
| Lints | `cargo clippy --workspace --all-targets --locked -- -D warnings` (with `clippy.toml`, `[workspace.lints]`); cross clippy for Windows and macOS; `scripts/win.sh clippy` | verify skill; the Lint job (Linux only) | R6.1, R10.9, R12.2 |
| Lockfile | `--locked` on every cargo command | verify skill | R1.2 |
| Dependencies | `cargo deny check` (`deny.toml`) | verify skill when dependencies change; the Dependencies workflow | R1.1 |
| Licenses in packages | cargo-about through `scripts/third_party_licenses.sh` | packaging (`scripts/package.sh`, `package.ps1`, `release_linux.sh`) | R1.1 |
| Crate graph | `cargo check` | every build | R1.4 |
| Older and newer git | `scripts/test-guard-with-git.sh` | by hand, before a release and when a git is released | R9.7 |
| Catalog: cards, links, glossary, roadmap | `docs/spec/check.sh` | the verify skill, step 6 | R2.7, R7.1 |
| Catalog: words of the interface | `docs/spec/check.sh` (`--strings crates/ctrlgit-ui/src,crates/ctrlgit-core/src`: the string literals of the sources against the glossary's Avoid column) | the verify skill, step 6 | R7.1 |
| Catalog: commands | `docs/spec/check.sh` (`--commands … --command-pattern '(PaletteCommand::[A-Z][a-z][A-Za-z]+)'`) | the verify skill, step 6 | R2.6 |
| Catalog: settings | `docs/spec/check.sh` (`--settings crates/ctrlgit-core/src/config.rs`) | the verify skill, step 6 | R8.6 |
| Documents for the user: numbers, `config.json` keys and defaults, shortcuts, palette titles | `docs/spec/check.sh` (`docs/spec/user_docs.py`; `--self-test` runs its test cases alone) | the verify skill, step 6 | R2.9 |
| Catalog: tests named after cards | `docs/spec/check.sh --tests` | by hand; reports the debt | R11.1 (Target) |
| Commands that publish | `ask` rules of `.claude/settings.json` | Claude Code's permission prompt | R13.3 |
