---
name: verify
description: Check a CtrlGit change before committing or opening a PR — build, the right test subsets, the full workspace suite CI runs, clippy with -D warnings and cargo fmt --check, as the CI Lint job does. Use after editing Rust code in this repo, before a commit or PR, or when asked whether a change is done, safe or passes CI.
---

# Verify a change

CI (`.github/workflows/release.yml`) runs `cargo test --workspace --locked --no-fail-fast` on Ubuntu,
Windows and macOS, and a *Lint* job on Ubuntu (`cargo fmt --all --check`, then clippy with
`-D warnings`), skipped for a change that touches only documents (Markdown and `docs/`, not `docs/spec/`). The
*Specification* workflow (`.github/workflows/spec.yml`) runs `docs/spec/check.sh` on every push to `main` and every pull request. Nothing is released
unless all of them pass. Mirror that locally.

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
tests come last) never run, so one flaky core test hides every UI regression. Every test should pass
(about 1,700, and some 20 `#[ignore]`d benchmarks and network tests that only run when asked). A
failure is real: report it with the output — don't retry until green or weaken an assertion.
`--locked` fails if `Cargo.lock` is stale: if you changed dependencies, run `cargo build` once to
update the lockfile and commit it.

## 3. Lints — as the CI Lint job

The workspace is rustfmt-clean and has no clippy warnings; CI fails on either.

```bash
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
```

- Lint levels live in `[workspace.lints]` in the root `Cargo.toml` (`too_many_arguments` and
  `type_complexity` are allowed there). Fix a warning rather than silencing it; when the pattern
  is deliberate, put `#[allow(clippy::…)]` on the item with a one-line reason.
- CI lints on Linux only. Lint the macOS code too, from any OS (the target is installed with
  `rustup target add aarch64-apple-darwin`; clippy links nothing, so no Apple SDK is needed):
  ```bash
  cargo clippy -p ctrlgit-core -p ctrlgit-ui --all-targets --locked --target aarch64-apple-darwin -- -D warnings
  ```
  The `ctrlgit` binary is left out: `mimalloc`'s build script needs a C compiler for macOS.
  Its `cfg(target_os = "macos")` lines (`apps/ctrlgit/src/main.rs`) are checked by reading.
- Lint the Windows code the same way from Linux or macOS (`rustup target add x86_64-pc-windows-msvc`;
  no MSVC is needed to lint the two libraries):
  ```bash
  cargo clippy -p ctrlgit-core -p ctrlgit-ui --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
  ```
  Without rustup (Arch's packaged Rust has neither target), install a rustup toolchain of the same version in
  a scratch folder (`RUSTUP_HOME`/`CARGO_HOME` there, `--no-modify-path`) and run its `cargo` with its own
  `CARGO_TARGET_DIR`.
- If you changed dependencies, `cargo deny check` (licenses, advisories; `deny.toml`) is what the
  *Dependencies* workflow runs.

## 4. Windows natively

The cross clippy above lints the Windows code but runs no test. Before declaring done a change that can behave
differently on Windows (paths, processes, line endings, file locking, the antivirus' slowness, anything under
`cfg(windows)`), and always before a release, run the suite and clippy on the Windows node (`windows-node` skill),
in the background:

```bash
scripts/win.sh test      # full suite on Windows, summed numbers at the end
scripts/win.sh clippy
```

They sync the working tree as it is (no commit or push needed). Report both results with the numbers, Linux and
Windows apart.

macOS runs the suite only on GitHub's runners (*CI and Release*, `macos-latest`), on a push to `main` or a pull
request. A session that cannot push says in its report that the branch needs a CI run, and reports that run's numbers
once it has them.

## 5. Cross-platform review

Tests run on Windows and macOS too, so check your diff for:
- hard-coded `/` path joins or `/tmp` (use `Path::join`, `std::env::temp_dir()`),
- line endings (fixtures set `core.autocrlf false`; don't compare text containing `\r\n`),
- non-canonical paths compared to git output (canonicalize both),
- Linux-only behaviour (XDG config, terminal emulators) gated with `#[cfg(target_os = ...)]`.

## 6. Docs

If behaviour, shortcuts, settings keys or layout changed, update `README.md`,
`docs/USER_GUIDE.md` and/or `docs/ARCHITECTURE.md` in the same change. A user-facing change
(feature, behaviour change, fix of something already released) also gets a line under
`## [Unreleased]` in `CHANGELOG.md`, in the right *Added* / *Changed* / *Removed* / *Fixed*
group. A new or changed shortcut
goes in three places: `CtrlGitApp::handle_shortcuts` in `app/shortcuts.rs`, the `SHORTCUTS` cheat sheet in
`crates/ctrlgit-ui/src/settings/shortcuts.rs`, and the shortcut table in `README.md`.

The specification (`docs/spec/`) follows too: a visible change updates its card in `docs/spec/features/` (a new
feature gets a new card, as `docs/spec/feature-contract.md` says), a new palette command goes on its card's
**Commands** line, a new setting gets its row in `docs/spec/features/settings.md`, and a fixed **Differs** line is
removed (the card becomes *Documented* in `features/README.md`). Then run:

```bash
docs/spec/check.sh
```

It must end with *no problems* (it also rewrites the catalog's index; commit it with the change).

Report what you ran and the result (e.g. "143 passed"), and anything you could not check (real
window, Windows/macOS).
