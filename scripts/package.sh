#!/usr/bin/env bash
# Packages a release build into dist/ for Linux or macOS.
# Usage: scripts/package.sh <rust-target|""> <platform-label> <version>
set -euo pipefail

target=$1
label=$2
version=$3

root=$(cd "$(dirname "$0")/.." && pwd)
bin="$root/target/${target:+$target/}release/gitardo"
dist="$root/dist"
name="gitardo-v${version}-${label}"

if [[ ! -x "$bin" ]]; then
  echo "missing release binary: $bin" >&2
  exit 1
fi

mkdir -p "$dist"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

case "$(uname -s)" in
  Darwin)
    app="$stage/Gitardo.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$bin" "$app/Contents/MacOS/gitardo"
    cp "$root/apps/gitardo/assets/icon.icns" "$app/Contents/Resources/icon.icns"
    cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Gitardo</string>
  <key>CFBundleDisplayName</key><string>Gitardo</string>
  <key>CFBundleIdentifier</key><string>com.gitardo.app</string>
  <key>CFBundleExecutable</key><string>gitardo</string>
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
    tar -C "$stage" -czf "$dist/$name.tar.gz" Gitardo.app
    ;;
  *)
    cp "$bin" "$stage/gitardo"
    cp "$root/README.md" "$stage/README.md"
    tar -C "$stage" -czf "$dist/$name.tar.gz" gitardo README.md
    ;;
esac

echo "packaged $dist/$name.tar.gz"
