#!/usr/bin/env bash
# Checks the specification against itself and the code: every card well formed, no dangling identifier, no word the
# glossary avoids (in the documents and in the strings of the sources), every palette command on one card (R2.6), every setting on the settings page (R8.6), every card
# that differs planned in the roadmap, every `Settings → <page>` a page that exists, and the documents for the user
# against the specification and the code (R2.9: numbers, config.json keys, shortcuts, palette titles). Rewrites the
# catalog's index (features/README.md), keeping its statuses.
#
#   docs/spec/check.sh            the checks of the verify skill
#   docs/spec/check.sh --tests    also lists the cards with no test named after them (R11.1, slow)
set -euo pipefail
cd "$(dirname "$0")/../.."

# Names that look like card identifiers but are git configuration keys, quoted in the documents.
ignore="submodule.recurse,submodule.active,merge.tool,merge.guitool,merge.ff,lfs.fetchrecentrefsdays"
ignore+=",lfs.fetchrecentcommitsdays,diff.tool,diff.relative,diff.noprefix,diff.guitool,diff.external"
ignore+=",diff.algorithm,commit.cleanup"

extra=()
if [[ "${1:-}" == "--tests" ]]; then
    extra=(--tests crates)
fi

python3 docs/spec/catalog.py docs/spec --index --fix-eol --ignore "$ignore" \
    --commands crates/ctrlgit-ui/src/modals/command_palette.rs \
    --command-pattern '(PaletteCommand::[A-Z][a-z][A-Za-z]+)' \
    --settings crates/ctrlgit-core/src/config.rs \
    --setting-pattern 'rename = "(ctrlgit\.[^"]+)"' \
    --strings crates/ctrlgit-ui/src,crates/ctrlgit-core/src \
    "${extra[@]}"

# Every `Settings → <page>` of the documents names a page that exists, also when split over two lines.
python3 docs/spec/settings_refs.py

# The README, the guide and the release notes promise only what a card or quality.md says (R2.9); the script first
# checks that each of its checks still finds its own test cases.
python3 docs/spec/user_docs.py
