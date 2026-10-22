---
name: release
description: Cut a CtrlGit release — bump the workspace version, verify, commit, tag vX.Y.Z and push so the CI and Release workflow builds Linux/Windows/macOS archives and publishes the GitHub release; also covers packaging locally with scripts/package.sh and fixing a failed release run. Use when asked to release, publish, tag, bump the version, or package binaries.
---

# Release CtrlGit

The `CI and Release` workflow (`.github/workflows/release.yml`) does the building. A release is
just a version bump plus a matching tag.

Pipeline: `test` (Linux, Windows, macOS) → `prepare` (reads the `ctrlgit` package version with
`cargo metadata`; fails if the tag is not exactly `v<version>`) → `build` (5 targets:
linux x86_64/aarch64, windows x86_64, macOS arm64/x86_64) → `release` (only on `v*` tags: creates
the GitHub release with generated notes, uploads archives and `SHA256SUMS.txt`). A tag with a `-`
(e.g. `v0.3.0-rc.1`) is published as a prerelease. `workflow_dispatch` builds artifacts without
publishing.

## Steps

1. Start from an up-to-date, clean `main` (`git status`, `git pull --ff-only`). Check the last
   tag with `git tag --sort=-v:refname | head -1`, and ask the user which version to release if
   they didn't say (patch/minor/major per semver).
2. Bump `version` under `[workspace.package]` in the root `Cargo.toml`. All crates inherit it;
   the About text in Settings uses `CARGO_PKG_VERSION`, so nothing else holds the number.
3. Refresh the lockfile and verify (see the `verify` skill):
   ```bash
   cargo build --workspace
   cargo test --workspace --locked
   ```
4. Commit: `chore: release vX.Y.Z` with `Cargo.toml` and `Cargo.lock`.
5. **Ask the user before pushing** — pushing a tag publishes a public release. Then:
   ```bash
   git push origin main
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```
6. Follow the run with `gh run list --workflow release.yml --limit 3` /
   `gh run watch <id>`; when it finishes, `gh release view vX.Y.Z` should list 5 archives plus
   `SHA256SUMS.txt`.

## When a release run fails

- **Version mismatch in `prepare`**: the tag doesn't match `Cargo.toml`. Delete the tag only with
  the user's OK (`git push origin :refs/tags/vX.Y.Z && git tag -d vX.Y.Z`), fix, retag.
- **Test failure on one OS**: fix on `main`, then move the tag to the fixed commit (again with
  the user's OK). The `release` job uses `gh release upload --clobber`, so re-running on the same
  tag replaces the assets.
- Never edit the workflow to skip the `test` job.

## Package locally

```bash
cargo build --release --locked -p ctrlgit
scripts/package.sh "" linux-x86_64 "$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name=="ctrlgit") | .version')"
```

The first argument is the Rust target triple (empty for the host build in `target/release`). On
macOS the script builds `CtrlGit.app` with `Info.plist` and the icon and ad-hoc signs it
(not notarized); elsewhere it tars the binary with `README.md`. Output goes to `dist/`
(not tracked; don't commit it). Windows archives are created by the workflow's PowerShell step.
