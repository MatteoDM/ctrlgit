# CtrlGit

A desktop git client in Rust (egui/eframe + wgpu, gix for in-process reads): `crates/ctrlgit-core`,
`crates/ctrlgit-ui`, `apps/ctrlgit`. Runs on Windows, Linux and macOS. How to build and run: `docs/DEVELOPMENT.md`.

## The specification

`docs/spec/` describes what CtrlGit does and how its code is shaped; start from `docs/spec/README.md`. The catalog
(`docs/spec/features/`) has one card per feature: its function, entry points, git commands, danger, undo, tests and
acceptance lines, and a **Differs** line where the code breaks a promise.

- A change the user can see updates its card in the same commit as the code, the user guide and `CHANGELOG.md` (rule
  R2.7); a new feature gets its card, a new palette command goes on a card's **Commands** line, a new setting gets its
  row in `docs/spec/features/settings.md`. `docs/spec/check.sh` must say *no problems* (the `verify` skill runs it).
- `README.md`, the user guide and the release notes promise only what a card or `docs/spec/quality.md` says (rule
  R2.9): a number of speed or memory cites its measured QA row, or the sentence goes; no *fast*, *instant* or
  *bulletproof* that no card or measure backs.
- Use the words of `docs/spec/glossary.md`. Follow the numbered rules of `docs/spec/code-rules.md`; new and changed
  operations take the shape of `docs/spec/feature-contract.md` (decision D1).
- Work on the gaps (cards that differ, rules marked *Target*, risks) follows `docs/spec/roadmap.md`: one milestone at a
  time, its cards in order, each with tests named after the card (`area_action__what_it_checks`, rule R11.1).
- The `project-spec` skill (`.claude/skills/project-spec/`) says how the specification is written: follow it to add
  an area, rewrite cards or extend a document.

## Language

- Talk to Matteo in Italian. Code, comments, commit messages, `CHANGELOG.md` and the user and developer docs
  (`README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, the specification in
  `docs/spec/`) are in English; the working documents for Matteo (`docs/ROADMAP.md`, plans and reviews in
  `docs/reviews/`) are in Italian.

## Commands

```bash
cargo check --workspace --all-targets --locked
cargo test --workspace --locked --no-fail-fast      # ~1-2 min after a build; run it in the background
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
```

- Before saying a change is done, follow the `verify` skill (it mirrors the CI's test and Lint jobs) and report
  what ran and the numbers. A failing test is reported, never retried until green.
- A `PostToolUse` hook formats every `.rs` file Claude writes (`.claude/hooks/rustfmt.sh`); `cargo fmt --all --check`
  is still part of `verify`.

## Machines

- **The Linux node** (`omarchy`, user `headless`, `/home/headless/Work/ctrlgit`) is where Claude
  works: edits, builds, the Linux suite, the app on a virtual screen (`run-app` skill), commits.
- **The Windows node** (`headlesswin11`, SSH host `win` from the Linux node; its address is in `~/.ssh/config`) runs the Windows suite,
  clippy, packages and the Linux packages (Docker Desktop) on command, through `scripts/win.sh` (`windows-node`
  skill), with no Claude session needed there; Matteo copies nothing between machines. Its only checkout,
  `C:\Users\headless\Projects\ctrlgit`, belongs to `win.sh`: each sync overwrites it with this node's working tree.
- **`Win11`** (`D:\Local_projects\ctrlgit`) is another Windows machine, not used for now: nothing runs there.
- **Matteo's laptop** only runs the Claude app: at most he pulls and runs CtrlGit there. Never build or run anything
  on it.

## Rules

- Every change is judged on very large repositories and on a Windows machine whose antivirus makes each git process
  and file open slow: no git call or filesystem probe per frame, lists and diffs virtualized. See the `performance`
  skill, and report before/after numbers for anything on a hot path.
- An action that runs git does what git and the GUIs professionals use would do: the `git-semantics` skill.
- A user-facing feature is complete only as the `feature-completeness` skill says (command palette, setup inside the
  app, prerequisites said before the action fails); its tests enforce it.
- A visible change updates `CHANGELOG.md` under `## [Unreleased]` and the user docs in the same commit.
- Commit when Matteo asks. Pushing a tag or creating a GitHub release publishes it: always ask first (the project
  settings make these commands prompt). Never force push without being asked.
- GitHub Actions runs again since the repository became public (16/12/2026): *CI and Release* runs the tests on
  Linux, Windows and macOS and the *Lint* job on every push to `main` and every pull request that touches more than
  documents, *Specification* runs `docs/spec/check.sh` on all of them. A red run is a finding, as a local one is.
  Releases are still built locally (`release` skill, section *Release without Actions*) until the next release moves
  them back to Actions (`docs/ROADMAP.md`, *CI e release di nuovo su GitHub Actions*).
- The `release` and `revisione-completa` skills start only when Matteo types them (`/release`, …):
  when he asks for one in words, tell him the command. A session started for a release gets `/release` as the
  first line of its prompt.

## Traps

- **Never run the app against Matteo's real settings.** Set `CTRLGIT_CONFIG_DIR` to a scratch folder for any manual
  run (on Windows `APPDATA`/`XDG_CONFIG_HOME` do not isolate it), use a throwaway repository (`run-app` skill), and
  stop a stray instance by PID after checking its path is `target\debug`, never by name: Matteo has CtrlGit installed.
- **Line endings.** The Windows checkout is CRLF (`core.autocrlf=true`); this node's is LF. Never edit files in the
  Windows checkout (the next sync discards it): change them here and `win.sh sync`. On Windows, Git Bash's `sed -i` silently turns a file into
  LF and a `\r` in its pattern never matches.
- **Worktrees** (`.claude/worktrees/*`): don't point `CARGO_TARGET_DIR` at the main checkout's `target`: cargo then
  type-checks or runs the other checkout's crates, and another session's build holds the lock. Reflink-copy
  `target/debug/{deps,build,.fingerprint}` into `~/.cache/ctrlgit-wt/<name>/target/debug` (seconds on btrfs), run
  `cargo clean -p ctrlgit-core -p ctrlgit-ui -p ctrlgit` there and build with that `CARGO_TARGET_DIR`. The Bash tool
  refuses compound commands that mention `git` there (even inside `ctrlgit`): split them, or put them in a script
  file. `win.sh` works from a worktree too: it syncs that worktree's files.
- Do not run the test suite while a Docker build is running: timing-sensitive tests fail. `win.sh test` refuses to
  start while a container or a `docker build` runs on the Windows node.
- `win.sh` runs one job at a time across every checkout of this node; a second one waits. Its full output is in
  `target/win-logs/`. A closed SSH connection does not stop a job on Windows: stop one with `win.sh stop`.
