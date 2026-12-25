---
name: release
description: Cut a CtrlGit release — bump the workspace version, verify, commit, tag vX.Y.Z and push so the CI and Release workflow builds the Linux/Windows/macOS installers and publishes the GitHub release; when Actions cannot be used, build the Windows and Linux packages on the Windows node from the Linux node (scripts/win.sh) and publish them with gh; also covers fixing a failed release run. Use when asked to release, publish, tag, bump the version, or package binaries.
disable-model-invocation: true
model: sonnet
---

# Release CtrlGit

The `CI and Release` workflow (`.github/workflows/release.yml`) does the building. A release is
just a version bump plus a matching tag.

Pipeline: `test` (Linux, Windows, macOS) and `lint` (Linux: `cargo fmt --all --check`, clippy
with `-D warnings`) → `prepare` (reads the `ctrlgit` package version with
`cargo metadata`; fails if the tag is not exactly `v<version>`) → `build` (5 targets:
linux x86_64/aarch64, windows x86_64, macOS arm64/x86_64; each one packages and then smoke-tests
what it produced) → `release` (only on `v*` tags: creates the GitHub release with the CHANGELOG
notes, uploads the files and `SHA256SUMS.txt`).

Files per release: Windows `…-windows-x86_64-setup.exe` (Inno Setup, `packaging/windows/ctrlgit.iss`;
per-user install without admin by default) and `…-windows-x86_64-portable.zip`; macOS
`…-macos-{arm64,x86_64}.dmg`; Linux `…-linux-{x86_64,aarch64}.{deb,rpm,pkg.tar.zst,AppImage}`
(nFPM `packaging/linux/nfpm.yaml` + appimagetool). nfpm and appimagetool versions and SHA256s are
pinned in the workflow's *Install Linux packaging tools* step; bump both together. Every package
also ships `THIRD_PARTY_LICENSES.txt`, written by cargo-about (`taiki-e/install-action`, version
pinned in the build job) from `packaging/about.toml` and `packaging/about.hbs`; the smoke tests check
it is there. A new dependency under a license missing from `packaging/about.toml` fails the build:
add the license there and in `deny.toml` (the *Dependencies* workflow, `cargo deny check`). Never change the
`AppId` GUID in `ctrlgit.iss`: Windows uses it to upgrade and uninstall. A tag with a `-`
(e.g. `v0.3.0-rc.1`) is published as a prerelease. `workflow_dispatch` builds artifacts without
publishing.

## Steps

1. Start from an up-to-date, clean `main` (`git status`, `git pull --ff-only`). Check the last
   tag with `git tag --sort=-v:refname | head -1`, and ask the user which version to release if
   they didn't say (patch/minor/major per semver).
2. Bump `version` under `[workspace.package]` in the root `Cargo.toml`. All crates inherit it;
   the About text in Settings uses `CARGO_PKG_VERSION`, so nothing else holds the number.
   In `CHANGELOG.md` ([Keep a Changelog](https://keepachangelog.com/en/1.1.0/)), rename
   `## [Unreleased]` to `## [X.Y.Z] - YYYY-MM-DD`, add a new empty `## [Unreleased]` above it,
   and update the links at the bottom (`[Unreleased]` compares `vX.Y.Z...HEAD`, `[X.Y.Z]`
   compares the previous tag with `vX.Y.Z`). Check it against
   `git log --oneline v<previous>..HEAD`: every user-facing change belongs under *Added*,
   *Changed*, *Removed* or *Fixed*, written for users; fixes to something unreleased are not
   listed. The `release` job publishes that section, followed by `packaging/release-notes.md`, as the
   release notes and fails if the section is missing.
3. Refresh the lockfile and verify (see the `verify` skill):
   ```bash
   cargo build --workspace
   cargo test --workspace --locked
   ```
4. Commit: `chore: release vX.Y.Z` with `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md`.
5. Push `main`. The commit's message must start with `chore: release v`: the workflow then leaves the tests to the tag
   instead of running them twice. A **dry run** (*Actions → CI and Release → Run workflow* on `main`, or
   `gh workflow run release.yml --ref main`: tests, `prepare` and the five `build` jobs, not `release`) is needed only
   when `packaging/`, `scripts/package.*`, the workflow or a native dependency changed since the last release: check
   with `git diff --stat v<previous>..HEAD -- .github packaging scripts Cargo.lock`. 0.35.0 went out without one.
6. **Ask the user before tagging** — pushing a tag publishes a public release. Then:
   ```bash
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```
7. Follow the run with `gh run list --workflow release.yml --limit 3` /
   `gh run watch <id>`; when it finishes, `gh release view vX.Y.Z` should list 12 files (2 Windows,
   2 macOS, 4 per Linux architecture) plus `SHA256SUMS.txt`. Download them and run `sha256sum -c SHA256SUMS.txt`.

## Release without Actions

Only when Actions cannot be used at all (decision D18: the releases up to 0.34.1).

Claude works on the Linux node and builds the packages on the Windows node through `scripts/win.sh` (`windows-node`
skill): the Windows setup and zip with `package.ps1`, the Linux packages in Docker Desktop there. macOS is not built
(the notes say so). Keep the files of the release in a folder of the session's
scratchpad, `$S` below.

1. Steps 1–4 above, here on the Linux node (version, CHANGELOG, `verify`, commit).
2. **Windows natively**, in the background: `scripts/win.sh test` and `scripts/win.sh clippy`. Report the numbers; a
   failure stops the release.
3. **Ask before tagging.** With the OK, tag **locally only**: `git tag vX.Y.Z`. Nothing is pushed until the packages
   are built, so a packaging failure never leaves a public tag to move.
4. **Packages on Windows.** Both refuse to run unless this checkout is clean (untracked files too) and `HEAD` is at
   `vX.Y.Z`: `win.sh` packages the synced working tree, which must be exactly the tag.
   - `scripts/win.sh package` writes `dist\ctrlgit-vX.Y.Z-windows-x86_64-setup.exe` and `…-portable.zip` in the
     Windows checkout (older files of that version are deleted first). The workflow's install/uninstall smoke test is
     skipped: it would remove the per-user CtrlGit installed there.
   - `scripts/win.sh linux-packages` bundles the tag, runs `scripts/release_linux.sh` in `ubuntu:22.04`
     (`--platform linux/amd64`, the CI's glibc; x86_64 natively, aarch64 cross-compiled, smoke tests), then the arm64
     deb on an emulated arm64 system, and copies the 8 Linux packages into the same `dist\`. It ends with
     `=== LINUX PACKAGES OK`; on failure the log (`target/win-logs/`) has the failing line. A dpkg error under qemu
     in the arm64 check happened once and passed on the retry: retry before suspecting the package. An aarch64
     AppImage cannot run under qemu binfmt; the script checks the x86_64 one.
   - Docker Desktop must be running on Windows (it starts at the logon of `headless`); `win.sh` says so if not.
     `win.sh` runs one job at a time, and `win.sh test` refuses to start while Docker builds.
5. **Collect**: `scripts/win.sh fetch "$S/publish"` copies `dist\ctrlgit-vX.Y.Z-*` here. In `$S/publish`, write the
   sums as the CI does: `sha256sum ctrlgit-vX.Y.Z-* > SHA256SUMS.txt`. Expect 10 packages + the sums.
6. **Notes**, as the CI writes them (the version's CHANGELOG section without its heading, then
   `packaging/release-notes.md` with `{version}` replaced), preceded by the line
   *This release has Windows and Linux builds only; macOS builds are not included.* and a blank line:
   ```bash
   { printf '%s\n\n' 'This release has Windows and Linux builds only; macOS builds are not included.'
     awk -v version=X.Y.Z '/^## \[/ { if (found) exit; found = index($0, "[" version "]") > 0; next } found { print }' CHANGELOG.md
     sed 's/{version}/X.Y.Z/g' packaging/release-notes.md
   } > "$S/notes.md"
   ```
   `packaging/release-notes.md` is the part every release page has: what SmartScreen shows on Windows and *More
   info → Run anyway*, and how to check a download against `SHA256SUMS.txt` (`Get-FileHash` or `certutil -hashfile`
   (`(Get-FileHash …).Hash`) on Windows, `sha256sum -c --ignore-missing` on Linux, `shasum -a 256 -c --ignore-missing` on macOS). Its file
   names and commands follow the README's *First launch warnings* and the guide's *Installing and First Launch*:
   change the three together. Read `notes.md` before publishing: no `{version}` may be left in it, and the
   paragraph *The macOS packages are a preview* goes, as there are none.
7. **Ask before publishing.** With the OK: push `main` and the tag (`git push origin main vX.Y.Z`; the tag push starts
   a CI run that now reaches its end, and its `release` job would replace the packages built here: cancel it at once
   with `gh run list --workflow release.yml --limit 1` and `gh run cancel <id>`), then (`gh` is authenticated on the
   Linux node; the project settings make both prompt)
   `gh release create vX.Y.Z --verify-tag --title "CtrlGit vX.Y.Z" --notes-file "$S/notes.md" "$S"/publish/*`,
   adding `--prerelease` for a version with a `-` (as the CI does), then `gh release view vX.Y.Z`.
8. Matteo installs the Arch package (`…-linux-x86_64.pkg.tar.zst`) on his laptop himself; Claude installs nothing.

**Dry run** (packaging changed, or before a first release from this setup): the same packages, no tag, nothing
published, written straight to `dist\dry-run\` on Windows (older files of that version deleted first), apart
from real packages:

```bash
scripts/win.sh package --dry-run
scripts/win.sh linux-packages --dry-run     # the synced working tree, named as the version in Cargo.toml
scripts/win.sh fetch "$S/dry" --dry-run     # then sha256sum as in step 5
```

### Docker and the disk (Windows node)

- Check the space first: `ssh win "Get-PSDrive C"`.
- The volumes `ctrlgit-release-{cargo,rustup,target}` (about 5 GB) are kept between releases: a
  warm build takes about 3 minutes, a cold one about 7.
- `docker_data.vhdx` only grows (it reached 93 GB once). When C: is short of space, offer: remove
  the volumes (`ssh win "docker volume rm ctrlgit-release-target …"`, only with Matteo's OK), then Matteo runs Docker Desktop → Troubleshoot → **Clean up data** →
  *WSL 2* only. Never *Reset to factory defaults*: it undoes the fix below.
- If Docker Desktop crashes at start with "Inference manager … cannot be accessed" (the antivirus
  on its socket), set `EnableDockerAI` and `EnableInference` to `false` in
  `%APPDATA%\Docker\settings-store.json` on the Windows node (Matteo's change to make).

## When a release run fails

- **No macOS machine** (*The job was not acquired by Runner of type hosted*, the job cancelled after 15 minutes with no
  steps): `gh run rerun <id> --failed` tries only the failed jobs and keeps the other packages (artifacts for 14 days).
  For 0.35.0 the second try found one. If none comes for hours, ask Matteo whether to publish the Windows and Linux
  packages from the run's artifacts (`gh run download <id>`), with the line about macOS in the notes
  in place of the paragraph *The macOS packages are a preview*.
- **Version mismatch in `prepare`**: the tag doesn't match `Cargo.toml`. Delete the tag only with
  the user's OK (`git push origin :refs/tags/vX.Y.Z && git tag -d vX.Y.Z`), fix, retag.
- **Test failure on one OS**: fix on `main`, then move the tag to the fixed commit (again with
  the user's OK). The `release` job uses `gh release upload --clobber`, so re-running on the same
  tag replaces the assets.
- Never edit the workflow to skip the `test` job.

## Package locally

```bash
scripts/package.sh
```

With no arguments it runs `cargo build --release --locked -p ctrlgit`, takes the version from
`Cargo.toml` (`cargo pkgid`) and the label from the machine (`linux-x86_64`, `macos-arm64`, ...,
the same labels as CI). CI passes the three arguments explicitly and the binary is built first:
`scripts/package.sh <target|""> <label> <version>`, where the target is the Rust triple (empty for
the host build in `target/release`). On
macOS the script builds `CtrlGit.app` (Info.plist, icon, ad-hoc signature, not notarized) inside a
`.dmg`. Every platform needs cargo-about (`cargo install --locked --features cli cargo-about`)
for `THIRD_PARTY_LICENSES.txt` (`scripts/third_party_licenses.sh`). On Linux it builds the `.deb`, `.rpm`, `.pkg.tar.zst` and `.AppImage`; it needs `nfpm` and
`appimagetool` on `PATH` or in the `NFPM` / `APPIMAGETOOL` variables (download the versions pinned
in the workflow). Output goes to `dist/` (not tracked; don't commit it). On Windows,
`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/package.ps1` builds the release binary
and writes the same setup and portable zip as the workflow's PowerShell step (Inno Setup 6, per
user or for all users); keep the two in step when changing either.
