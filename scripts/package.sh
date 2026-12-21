#!/usr/bin/env bash
# Packages a release build into dist/ for Linux or macOS (Windows: scripts/package.ps1).
# Usage: scripts/package.sh
#        scripts/package.sh <rust-target|""> <platform-label> <version>
#
#   Without arguments it builds the release binary for this machine, takes the version from
#   Cargo.toml and the label from the OS and architecture (linux-x86_64, macos-arm64, ...).
#   With arguments (as CI calls it) it packages a binary that is already built.
#
#   macOS: ctrlgit-v<version>-<label>.dmg with CtrlGit.app (ad-hoc signed, not notarized) and a
#          link to /Applications to drag it onto.
#   Linux: ctrlgit-v<version>-<label>.{deb,rpm,pkg.tar.zst,AppImage}. Needs nfpm and appimagetool,
#          from PATH or from the NFPM and APPIMAGETOOL environment variables.
#   Both ship THIRD_PARTY_LICENSES.txt, written by scripts/third_party_licenses.sh (needs
#   cargo-about).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)

if [[ $# -eq 0 ]]; then
  target=""
  case "$(uname -s)" in
    Darwin) label="macos-$(uname -m)" ;; # arm64 or x86_64, like the CI labels
    *) label="linux-$(uname -m)" ;;
  esac
  # `cargo pkgid` prints path+file:///.../apps/ctrlgit#0.3.0 (or ...#ctrlgit@0.3.0).
  version=$(cd "$root" && cargo pkgid -p ctrlgit)
  version=${version##*[#@]}
  (cd "$root" && cargo build --release --locked -p ctrlgit)
elif [[ $# -eq 3 ]]; then
  target=$1
  label=$2
  version=$3
else
  echo "usage: $0 [<rust-target|\"\"> <platform-label> <version>]" >&2
  exit 1
fi
bin="$root/target/${target:+$target/}release/ctrlgit"
dist="$root/dist"
name="ctrlgit-v${version}-${label}"

if [[ ! -x "$bin" ]]; then
  echo "missing release binary: $bin" >&2
  exit 1
fi

mkdir -p "$dist"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

# The notices of the crates built into the binary, next to LICENSE in every package.
notices="$root/target/package/THIRD_PARTY_LICENSES.txt"
"$root/scripts/third_party_licenses.sh" "$notices"

package_macos() {
  local app="$stage/dmg/CtrlGit.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$bin" "$app/Contents/MacOS/ctrlgit"
  cp "$root/apps/ctrlgit/assets/icon.icns" "$app/Contents/Resources/icon.icns"
  cp "$root/LICENSE" "$app/Contents/Resources/LICENSE"
  cp "$notices" "$app/Contents/Resources/THIRD_PARTY_LICENSES.txt"
  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>CtrlGit</string>
  <key>CFBundleDisplayName</key><string>CtrlGit</string>
  <key>CFBundleIdentifier</key><string>com.ctrlgit.app</string>
  <key>CFBundleExecutable</key><string>ctrlgit</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <!-- Folders: CtrlGit is offered for a folder dropped on its Dock icon and in Open With. The
       folder itself is not opened yet: winit does not pass the Apple Event that names it. -->
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Folder</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>public.folder</string></array>
    </dict>
  </array>
</dict>
</plist>
PLIST
  # Ad-hoc signature: the app runs on Apple Silicon and is not quarantined as a broken bundle.
  codesign --force --sign - "$app"
  ln -s /Applications "$stage/dmg/Applications"
  # The size is given, with room to spare: `create failed - No space left on device` stopped the
  # arm64 image on a GitHub runner that made the x86_64 one with the same script (21/12/2026), and
  # the size hdiutil works out by itself can be too small for what it then copies. The empty part
  # is compressed away. The free space and hdiutil's own output are printed to tell a full disk
  # from a small image.
  local content_kb size_mb
  content_kb=$(du -sk "$stage/dmg" | awk '{ print $1 }')
  size_mb=$((content_kb / 1024 + 100))
  echo "disk image: ${content_kb} KB of files in an image of ${size_mb} MB; free space:"
  df -h "$stage" "$dist"
  # On GitHub's runners something can hold the new image for a moment, and hdiutil then fails
  # with `Resource busy` (actions/runner-images#7522; what holds it is not established). Only
  # that is tried again, five times in all; any other error stops here. A failed try can leave
  # its image attached: `hdiutil info` shows it in the log.
  local try output
  for try in 1 2 3 4 5; do
    if output=$(hdiutil create -volname "CtrlGit ${version}" -srcfolder "$stage/dmg" \
      -size "${size_mb}m" -ov -format UDZO "$dist/$name.dmg" 2>&1); then
      echo "$output"
      break
    fi
    echo "$output" >&2
    if [[ "$output" != *"Resource busy"* || $try -eq 5 ]]; then
      echo "hdiutil could not make the disk image (attempt $try)" >&2
      exit 1
    fi
    echo "the disk image was busy (attempt $try): trying again in $((try * 5)) s" >&2
    hdiutil info >&2 || true
    rm -f "$dist/$name.dmg"
    sleep $((try * 5))
  done
  echo "packaged $dist/$name.dmg"
}

package_linux() {
  local nfpm=${NFPM:-nfpm} appimagetool=${APPIMAGETOOL:-appimagetool}
  local pkg_arch appimage_arch
  case "$label" in
    *x86_64*) pkg_arch=amd64 appimage_arch=x86_64 ;;
    *aarch64*) pkg_arch=arm64 appimage_arch=aarch64 ;;
    *) echo "unknown Linux architecture in label: $label" >&2; exit 1 ;;
  esac

  # deb, rpm and pacman from one nFPM configuration (paths in it are relative to the root, and
  # it takes the binary from target/package, whatever target it was built for).
  mkdir -p "$root/target/package"
  cp "$bin" "$root/target/package/ctrlgit"
  local format extension
  for format in deb rpm archlinux; do
    case "$format" in
      deb) extension=deb ;;
      rpm) extension=rpm ;;
      archlinux) extension=pkg.tar.zst ;;
    esac
    (cd "$root" && CTRLGIT_VERSION="$version" CTRLGIT_ARCH="$pkg_arch" \
      "$nfpm" package --config packaging/linux/nfpm.yaml --packager "$format" \
      --target "$dist/$name.$extension" >/dev/null)
    echo "packaged $dist/$name.$extension"
  done

  # AppImage: a single executable that runs without installing anything.
  local appdir="$stage/CtrlGit.AppDir"
  mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" \
    "$appdir/usr/share/icons/hicolor/256x256/apps" "$appdir/usr/share/licenses/ctrlgit"
  cp "$bin" "$appdir/usr/bin/ctrlgit"
  cp "$root/LICENSE" "$notices" "$appdir/usr/share/licenses/ctrlgit/"
  cp "$root/packaging/linux/ctrlgit.desktop" "$appdir/ctrlgit.desktop"
  cp "$root/packaging/linux/ctrlgit.desktop" "$appdir/usr/share/applications/ctrlgit.desktop"
  cp "$root/apps/ctrlgit/assets/icon.png" "$appdir/ctrlgit.png"
  cp "$root/apps/ctrlgit/assets/icon.png" "$appdir/usr/share/icons/hicolor/256x256/apps/ctrlgit.png"
  ln -s usr/bin/ctrlgit "$appdir/AppRun"
  # Extract-and-run: no FUSE needed on build machines and CI runners.
  ARCH="$appimage_arch" "$appimagetool" --appimage-extract-and-run --no-appstream \
    "$appdir" "$dist/$name.AppImage" >/dev/null
  echo "packaged $dist/$name.AppImage"
}

case "$(uname -s)" in
  Darwin) package_macos ;;
  *) package_linux ;;
esac
