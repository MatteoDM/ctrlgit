---
name: release
description: Cut a CtrlGit release — bump the workspace version, verify, commit, tag vX.Y.Z and push so the CI and Release workflow builds the Linux/Windows/macOS installers and publishes the GitHub release; while Actions cannot run, build the Windows and Linux packages locally (package.ps1, Docker) and publish them with gh; install the new build on this PC; also covers fixing a failed release run. Use when asked to release, publish, tag, bump the version, package binaries, or install the release locally.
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
   listed. The `release` job publishes that section as the release notes and fails if it is
   missing.
3. Refresh the lockfile and verify (see the `verify` skill):
   ```bash
   cargo build --workspace
   cargo test --workspace --locked
   ```
4. Commit: `chore: release vX.Y.Z` with `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md`.
5. **Check that Actions can run**: `gh run list --workflow release.yml --limit 3`. Runs that fail
   within seconds, or jobs "not started" with a billing annotation, mean GitHub refuses to start
   jobs (the case since November 2026): skip steps 5–7 and follow
   [Release without Actions](#release-without-actions) after step 4.
   Otherwise push `main` and **dry-run the build**: *Actions → CI and Release → Run workflow* on `main`
   (or `gh workflow run release.yml --ref main`). It runs tests, `prepare` and all five `build`
   jobs but not `release`. Only a fully green dry run means the tag will publish; the build
   stage only runs on tags or manual runs, so a green push CI says nothing about packaging.
   Optionally download the Windows artifact and check that `ctrlgit.exe` opens without a
   console window.
6. **Ask the user before tagging** — pushing a tag publishes a public release. Then:
   ```bash
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```
7. Follow the run with `gh run list --workflow release.yml --limit 3` /
   `gh run watch <id>`; when it finishes, `gh release view vX.Y.Z` should list 12 files (2 Windows,
   2 macOS, 4 per Linux architecture) plus `SHA256SUMS.txt`.

## Release without Actions

Windows and Linux are built on this PC; macOS is not (the notes say so). Used for v0.15.0–v0.21.0.
Keep the files of the release in a folder of the session's scratchpad, `$S` below.

1. Steps 1–4 above, then **ask before tagging**. With the OK: `git tag vX.Y.Z`, push `main` and the
   tag. The tag push starts a CI run that fails at once: expected.
2. **Windows**: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/package.ps1` (Inno
   Setup 6 and cargo-about are installed) writes `dist/ctrlgit-vX.Y.Z-windows-x86_64-setup.exe` and
   `…-portable.zip`. The workflow's install/uninstall smoke test is skipped: it would remove
   Matteo's own per-user CtrlGit. It can run while the Docker build runs; the test suite cannot.
3. **Linux** (x86_64 and aarch64, in `ubuntu:22.04` for the CI's glibc):
   - Docker Desktop must be running: `Start-Process "C:\Program Files\Docker\Docker\Docker Desktop.exe"`,
     then wait for `docker info`.
   - `git bundle create "$S/ctrlgit.bundle" refs/tags/vX.Y.Z`
   - The `docker run` in the header of `scripts/release_linux.sh`, with `--platform linux/amd64`
     always (the cached `ubuntu:22.04` may be the arm64 image) and the output to a log file. It
     ends with `=== LINUX BUILD OK`; on failure it prints the failing line.
   - The arm64 deb on an emulated arm64 system:
     ```bash
     docker run --rm --platform linux/arm64 -v "$S/out:/out:ro" ubuntu:22.04 bash -c 'set -e; export DEBIAN_FRONTEND=noninteractive; apt-get update -q >/dev/null; apt-get install -y /out/ctrlgit-vX.Y.Z-linux-aarch64.deb >/dev/null; uname -m; test -s /usr/share/licenses/ctrlgit/THIRD_PARTY_LICENSES.txt; ctrlgit --version'
     ```
     A dpkg error under qemu happened once and passed on the retry: retry before suspecting the
     package. An aarch64 AppImage cannot run under qemu binfmt; the script checks the x86_64 one.
4. **Collect**: copy `$S/out/*` and the two Windows files into `$S/publish/`, then write
   `SHA256SUMS.txt` in the Linux format (two spaces, no `*`):
   `sha256sum ctrlgit-vX.Y.Z-* | sed 's/ \*/  /' > SHA256SUMS.txt`. Expect 10 packages + the sums.
5. **Notes**: the CHANGELOG section of the version, preceded by the line
   *This release has Windows and Linux builds only; macOS builds are not included.*, in `$S/notes.md`.
6. **Publish** (the project settings make it prompt):
   `gh release create vX.Y.Z --verify-tag --title vX.Y.Z --notes-file "$S/notes.md" "$S"/publish/*`,
   then `gh release view vX.Y.Z`.

### Install the build on this PC

When Matteo asks: check that no CtrlGit is running, then (the project settings make it prompt)
```powershell
Start-Process -FilePath "dist\ctrlgit-vX.Y.Z-windows-x86_64-setup.exe" -ArgumentList "/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART","/CURRENTUSER" -Wait
& "$env:LOCALAPPDATA\Programs\CtrlGit\ctrlgit.exe" --version
```
It upgrades the per-user install in place.

### Docker and the disk

- The volumes `ctrlgit-release-{cargo,rustup,target}` (about 5 GB) are kept between releases: a
  warm build takes about 3 minutes, a cold one about 7.
- `docker_data.vhdx` only grows (it reached 93 GB once). When C: is short of space, offer: remove
  the volumes (they prompt), then Matteo runs Docker Desktop → Troubleshoot → **Clean up data** →
  *WSL 2* only. Never *Reset to factory defaults*: it undoes the fix below.
- If Docker Desktop crashes at start with "Inference manager … cannot be accessed" (the antivirus
  on its socket), set `EnableDockerAI` and `EnableInference` to `false` in
  `%APPDATA%\Docker\settings-store.json`.

## When a release run fails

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
