#!/usr/bin/env bash
# Writes the license notices of every third-party crate built into CtrlGit, which the MIT,
# Apache, BSD, Zlib, MPL and font licenses ask to ship with the binaries.
# Usage: scripts/third_party_licenses.sh [output]   (default: target/package/THIRD_PARTY_LICENSES.txt)
#
# Needs cargo-about 0.9 (`cargo install --locked --features cli cargo-about`) and the crate
# sources, which any `cargo build --locked` downloads. Configuration: packaging/about.toml and
# the packaging/about.hbs template. scripts/package.sh and scripts/package.ps1 call it.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$root/target/package/THIRD_PARTY_LICENSES.txt}

if ! cargo about --version >/dev/null 2>&1; then
  echo "cargo-about not found: cargo install --locked --features cli cargo-about" >&2
  exit 1
fi

mkdir -p "$(dirname "$out")"
# packaging/about.toml covers every platform, and a build downloads only the crates of its own:
# the others come first, at the versions in Cargo.lock ("failed to download ... --frozen").
(cd "$root" && cargo fetch --locked)
# --frozen: only Cargo.lock and the sources already downloaded, no network. --fail: a crate
# whose license cannot be read stops the release instead of being left out.
(cd "$root" && cargo about generate --frozen --fail --workspace \
  -c packaging/about.toml -o "$out" packaging/about.hbs)

# The merman and dugong crates (the Markdown preview's Mermaid diagrams) carry code translated from
# Mermaid, Dagre, D3, DOMPurify and others: the THIRD_PARTY_NOTICES.md of each one built into
# CtrlGit and the license files it lists ship too, which cargo-about, reading only the crate's own
# license, leaves out. The same license file in several crates is written once.
crates=$(cd "$root" && cargo tree --frozen -p ctrlgit -e normal --target all --prefix none -f '{p}' \
  | awk '$1 ~ /^(merman|dugong)/ { sub(/^v/, "", $2); print $1 "-" $2 }' | LC_ALL=C sort -u)
noticed=""
license_files=()
for crate in $crates; do
  crate_dir=""
  for dir in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$crate"; do
    [ -d "$dir" ] && crate_dir=$dir
  done
  if [ -z "$crate_dir" ]; then
    echo "$crate sources not found: run cargo fetch --locked" >&2
    exit 1
  fi
  [ -f "$crate_dir/THIRD_PARTY_NOTICES.md" ] || continue
  noticed="$noticed $crate"
  {
    printf '\n================================================================================\n'
    printf '%s: components it carries\n' "$crate"
    printf '================================================================================\n'
    cat "$crate_dir/THIRD_PARTY_NOTICES.md"
  } >> "$out"
  files=$(find "$crate_dir/THIRD_PARTY_LICENSES" -type f | LC_ALL=C sort)
  while read -r file; do
    license_files+=("$file")
  done <<< "$files"
done
case "$noticed" in
  *" merman-render-"*) ;;
  *)
    echo "merman-render carries no THIRD_PARTY_NOTICES.md: look where its notices are now" >&2
    exit 1
    ;;
esac
written=""
for file in "${license_files[@]}"; do
  name=${file##*/THIRD_PARTY_LICENSES/}
  key="$name:$(cksum < "$file" | tr ' ' '-')"
  case " $written " in *" $key "*) continue ;; esac
  written="$written $key"
  {
    printf '\n--------------------------------------------------------------------------------\n'
    printf 'THIRD_PARTY_LICENSES/%s\n' "$name"
    printf -- '--------------------------------------------------------------------------------\n'
    cat "$file"
  } >> "$out"
done

# The file and folder icons (crates/ctrlgit-ui/assets/material-icons) are SVGs of Material Icon
# Theme, copied by scripts/material_icons.py: data, not a crate, so cargo-about does not see them.
material_license=$root/crates/ctrlgit-ui/assets/material-icons/LICENSE
material_version=$(sed -n 's/.*from material-icon-theme \([0-9.]*\) (MIT).*/\1/p' \
  "$root/crates/ctrlgit-ui/src/file_icons/table.rs")
if [ ! -f "$material_license" ] || [ -z "$material_version" ]; then
  echo "the Material Icon Theme license or version is missing: run scripts/material_icons.py" >&2
  exit 1
fi
{
  printf '\n================================================================================\n'
  printf 'Material Icon Theme %s: file and folder icons\n' "$material_version"
  printf 'https://github.com/material-extensions/vscode-material-icon-theme\n'
  printf '================================================================================\n'
  cat "$material_license"
  printf '\nThe logos among these icons are trademarks of their owners, shown only to tell what\n'
  printf 'kind of file a file is.\n'
} >> "$out"

# The inline diff (crates/ctrlgit-core/src/inline_diff.rs) is ported from Visual Studio Code's diff
# code and the syntax colours are its themes': inside CtrlGit's own crates, which cargo-about skips,
# so their MIT notice is added here.
vscode_license=$root/crates/ctrlgit-core/licenses/LICENSE-vscode.txt
if [ ! -f "$vscode_license" ]; then
  echo "$vscode_license is missing" >&2
  exit 1
fi
{
  printf '\n================================================================================\n'
  printf 'Visual Studio Code: the inline diff algorithm and the syntax colours\n'
  printf 'https://github.com/microsoft/vscode\n'
  printf '================================================================================\n'
  cat "$vscode_license"
} >> "$out"
echo "wrote $out"
