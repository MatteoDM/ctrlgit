#!/usr/bin/env bash
# Packages a release build into dist/ for Linux or macOS.
# Usage: scripts/package.sh <rust-target|""> <platform-label> <version>
set -euo pipefail

target=$1
label=$2
version=$3

root=$(cd "$(dirname "$0")/.." && pwd)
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

case "$(uname -s)" in
  Darwin)
    app="$stage/CtrlGit.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$bin" "$app/Contents/MacOS/ctrlgit"
    cp "$root/apps/ctrlgit/assets/icon.icns" "$app/Contents/Resources/icon.icns"
    cp "$root/LICENSE" "$app/Contents/Resources/LICENSE"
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
</dict>
</plist>
PLIST
    # Ad-hoc signature: the app runs on Apple Silicon and is not quarantined as a broken bundle.
    codesign --force --sign - "$app"
    tar -C "$stage" -czf "$dist/$name.tar.gz" CtrlGit.app
    ;;
  *)
    cp "$bin" "$stage/ctrlgit"
    cp "$root/README.md" "$root/LICENSE" "$stage/"
    tar -C "$stage" -czf "$dist/$name.tar.gz" ctrlgit README.md LICENSE
    ;;
esac

echo "packaged $dist/$name.tar.gz"
