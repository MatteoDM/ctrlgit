#!/bin/bash
# Builds the CtrlGit Linux packages of a tag inside ubuntu:22.04 (amd64, the glibc of the CI),
# x86_64 natively and aarch64 cross-compiled, then smoke-tests them as the release workflow does.
# Used to release while GitHub Actions cannot run; see the `release` skill, *Release without Actions*.
#
# Mounts: /src (read-only, holding ctrlgit.bundle with the tag refs/tags/vX.Y.Z), /scripts (this
# folder, read-only), /out (the packages land here), and the volumes ctrlgit-release-cargo,
# ctrlgit-release-rustup, ctrlgit-release-target at /opt/cargo, /opt/rustup, /work/target, which
# keep the toolchain and the build between releases (cold run about 7 minutes, warm about 3).
#
#   docker run --rm --platform linux/amd64 -v "<dir>:/src:ro" -v "<repo>/scripts:/scripts:ro" \
#     -v "<dir>/out:/out" -v ctrlgit-release-cargo:/opt/cargo -v ctrlgit-release-rustup:/opt/rustup \
#     -v ctrlgit-release-target:/work/target ubuntu:22.04 bash /scripts/release_linux.sh X.Y.Z
#
# nfpm and appimagetool are pinned with the versions and SHA256 of .github/workflows/release.yml:
# bump them here when the workflow changes.
set -Eeuo pipefail
trap 'echo "FAILED at line $LINENO: $BASH_COMMAND" >&2' ERR
VERSION="$1"
export DEBIAN_FRONTEND=noninteractive
export RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH

echo "=== apt"
apt-get update -q >/dev/null
apt-get install -y --no-install-recommends ca-certificates curl git build-essential pkg-config \
  libfontconfig1-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev \
  libxi-dev libgl1-mesa-dev libudev-dev rpm zstd file gcc-aarch64-linux-gnu \
  libc6-dev-arm64-cross >/dev/null

echo "=== rust"
if ! command -v rustup >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path
fi
rustup toolchain install stable --profile minimal
rustup default stable
rustup target add aarch64-unknown-linux-gnu
if ! cargo about --version 2>/dev/null | grep -q '0.9.3'; then
  cargo install --locked --features cli cargo-about@0.9.3
fi
rustc --version

echo "=== source v$VERSION"
mkdir -p /work && cd /work
[ -d .git ] || git init -q .
git fetch -q /src/ctrlgit.bundle "+refs/tags/v$VERSION:refs/tags/v$VERSION"
git checkout -qf "v$VERSION"
git log --oneline -1
grep -q "^version = \"$VERSION\"" Cargo.toml

echo "=== packaging tools (versions and SHA256 of release.yml)"
tools=/opt/tools
mkdir -p "$tools"
curl -fsSL -o "$tools/nfpm.tar.gz" \
  "https://github.com/goreleaser/nfpm/releases/download/v2.47.0/nfpm_2.47.0_Linux_x86_64.tar.gz"
curl -fsSL -o "$tools/appimagetool" \
  "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
echo "0660ca602b2d2d2ae4781a06c692b3eeb9d437ffea05b831d76e41f4a3188783  $tools/nfpm.tar.gz" | sha256sum -c -
echo "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0  $tools/appimagetool" | sha256sum -c -
tar -xzf "$tools/nfpm.tar.gz" -C "$tools" nfpm
chmod +x "$tools/nfpm" "$tools/appimagetool"
export NFPM="$tools/nfpm" APPIMAGETOOL="$tools/appimagetool"

rm -rf dist
echo "=== x86_64"
cargo build --release --locked -p ctrlgit --target x86_64-unknown-linux-gnu
scripts/package.sh x86_64-unknown-linux-gnu linux-x86_64 "$VERSION"

echo "=== aarch64 (cross)"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
cargo build --release --locked -p ctrlgit --target aarch64-unknown-linux-gnu
scripts/package.sh aarch64-unknown-linux-gnu linux-aarch64 "$VERSION"
file target/aarch64-unknown-linux-gnu/release/ctrlgit | grep -q 'ARM aarch64'

echo "=== smoke test x86_64 (as the workflow)"
apt-get install -y "./dist/ctrlgit-v$VERSION-linux-x86_64.deb" >/dev/null
test -x /usr/bin/ctrlgit
test -f /usr/share/applications/ctrlgit.desktop
test -f /usr/share/icons/hicolor/256x256/apps/ctrlgit.png
test -s /usr/share/licenses/ctrlgit/THIRD_PARTY_LICENSES.txt
/usr/bin/ctrlgit --version
apt-get remove -y ctrlgit >/dev/null
listing=/tmp/listing.txt
for arch in x86_64 aarch64; do
  rpm -qlp dist/ctrlgit-*-linux-$arch.rpm > "$listing"; grep -qx /usr/bin/ctrlgit "$listing"
  rpm -qp --requires dist/ctrlgit-*-linux-$arch.rpm > "$listing"; grep -qx git "$listing"
  tar --zstd -tf dist/ctrlgit-*-linux-$arch.pkg.tar.zst > "$listing"; grep -qx usr/bin/ctrlgit "$listing"
  tar --zstd -xOf dist/ctrlgit-*-linux-$arch.pkg.tar.zst .PKGINFO > "$listing"; grep -qx 'depend = git' "$listing"
done
appimage=$(realpath dist/ctrlgit-*-linux-x86_64.AppImage)
(cd /tmp && "$appimage" --appimage-extract >/dev/null && test -x squashfs-root/usr/bin/ctrlgit \
  && test -f squashfs-root/ctrlgit.desktop \
  && test -s squashfs-root/usr/share/licenses/ctrlgit/THIRD_PARTY_LICENSES.txt)
echo "deb installed and removed; rpm, pacman and AppImage contents checked"

mkdir -p /out
cp dist/* /out/
ls -l /out
echo "=== LINUX BUILD OK"
