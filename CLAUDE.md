# CtrlGit

A desktop git client in Rust (egui/eframe + wgpu, gix for in-process reads): `crates/ctrlgit-core`,
`crates/ctrlgit-ui`, `apps/ctrlgit`. Runs on Windows, Linux and macOS. How to build and run: `docs/DEVELOPMENT.md`.

## Language

- Talk to Matteo in Italian. Code, comments, commit messages, `CHANGELOG.md` and the user and developer docs
  (`README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`) are in English; the working
  documents for Matteo (`docs/ROADMAP.md`, plans and reviews in `docs/reviews/`) are in Italian.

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
- GitHub Actions is blocked by billing until further notice: releases are built locally (`release` skill, section
  *Release without Actions*), and a CI run that fails in seconds is expected.
- The `release` and `revisione-completa` skills start only when Matteo types them (`/release`, …):
  when he asks for one in words, tell him the command. A session started for a release gets `/release` as the
  first line of its prompt.

## Traps

- **Never run the app against Matteo's real settings.** Set `CTRLGIT_CONFIG_DIR` to a scratch folder for any manual
  run (on Windows `APPDATA`/`XDG_CONFIG_HOME` do not isolate it), use a throwaway repository (`run-app` skill), and
  stop a stray instance by PID after checking its path is `target\debug`, never by name: Matteo has CtrlGit installed.
- **Line endings.** The Windows checkout is CRLF (`core.autocrlf=true`). Git Bash's `sed -i` silently turns a file into
  LF and a `\r` in its pattern never matches: edit with the Edit tool, or a Python script that reads and writes bytes
  (or uses `newline=""`) and asserts each replacement matched.
- **Worktrees** (`.claude/worktrees/*`): build with `CARGO_TARGET_DIR=D:/Local_projects/gitardo-app/target` to reuse
  the main checkout's dependencies. The Bash tool refuses compound commands that mention `git` there (even inside
  `ctrlgit`): split them, or put them in a script file.
- Do not run the test suite while a Docker build is running: timing-sensitive tests fail.
- The native Linux suite runs on the SSH host `omarchy` (a session started with the `omarchy_headless` preset); it gets
  code only from GitHub, so commit and push first. Docker `rust:1-trixie` is a fallback with known flaky index tests.
