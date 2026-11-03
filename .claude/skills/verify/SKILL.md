---
name: verify
description: Check a CtrlGit change before committing or opening a PR — build, the right test subsets, the full workspace suite CI runs, and clippy/rustfmt limited to the touched code. Use after editing Rust code in this repo, before a commit or PR, or when asked whether a change is done, safe or passes CI.
---

# Verify a change

CI (`.github/workflows/release.yml`) runs exactly `cargo test --workspace --locked --no-fail-fast` on Ubuntu,
Windows and macOS. Nothing is released unless it passes on all three. Mirror that locally.

## 1. Fast loop while iterating

```bash
cargo check --workspace --all-targets --locked
cargo test -p ctrlgit-core                          # core change
cargo test -p ctrlgit-ui --lib app::e2e_tests       # UI flow change
```

## 2. Full suite (always before declaring done)

```bash
cargo test --workspace --locked --no-fail-fast
```

It takes ~1–2 minutes after a build; run it in the background. Keep `--no-fail-fast`: without
it cargo stops at the first test binary with a failure, and the binaries after it (the UI e2e
tests come last) never run, so one flaky core test hides every UI regression. All ~380 tests should pass. A
failure is real: report it with the output — don't retry until green or weaken an assertion.
`--locked` fails if `Cargo.lock` is stale: if you changed dependencies, run `cargo build` once to
update the lockfile and commit it.

## 3. Lints — only on what you touched

The codebase is **not** rustfmt-clean and has existing clippy warnings (mostly
`collapsible_if`). Do not run `cargo fmt --all` or `cargo clippy --fix` on the workspace: it
rewrites thousands of unrelated lines and buries the real diff.

- Clippy: make sure you added no new warnings.
  ```bash
  cargo clippy --workspace --all-targets --locked 2>&1 | grep -A5 '<file you edited>'
  ```
- Formatting: format only new code by hand to match the file; `rustfmt --check <file>` only if
  that file was already clean (`rustfmt --edition 2024 --check <file>` exits 0 before your change).

## 4. Cross-platform review

Tests run on Windows and macOS too, so check your diff for:
- hard-coded `/` path joins or `/tmp` (use `Path::join`, `std::env::temp_dir()`),
- line endings (fixtures set `core.autocrlf false`; don't compare text containing `\r\n`),
- non-canonical paths compared to git output (canonicalize both),
- Linux-only behaviour (XDG config, terminal emulators) gated with `#[cfg(target_os = ...)]`.

## 5. Docs

If behaviour, shortcuts, settings keys or layout changed, update `README.md`,
`docs/USER_GUIDE.md` and/or `docs/ARCHITECTURE.md` in the same change. A user-facing change
(feature, behaviour change, fix of something already released) also gets a line under
`## [Unreleased]` in `CHANGELOG.md`, in the right *Added* / *Changed* / *Removed* / *Fixed*
group. A new or changed shortcut
goes in three places: the handler at the top of `CtrlGitApp::ui`, the `SHORTCUTS` cheat sheet in
`crates/ctrlgit-ui/src/settings.rs`, and the shortcut table in `README.md`.

Report what you ran and the result (e.g. "143 passed"), and anything you could not check (real
window, Windows/macOS).
