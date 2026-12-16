#!/usr/bin/env bash
# Creates a throwaway Git repository to try CtrlGit on, without touching a real one.
# Usage: scripts/demo-repo.sh [directory]   (default: target/demo-repo)
#
# The repository is deleted and rebuilt on every run. It contains:
#   - main with five commits and an uncommitted change (working changes, discard, stash, commit);
#   - topic, branched from main~3 (the commit that adds shared.txt) with three commits (cherry-pick, merge, rebase, interactive
#     rebase editor);
#   - conflict, which changes the same line of shared.txt as main (merge or rebase it to try the
#     conflict panel and the 3-way merge editor).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
repo=${1:-"$root/target/demo-repo"}

rm -rf "$repo"
mkdir -p "$repo"
cd "$repo"

git init -q -b main
git config user.name "CtrlGit Demo"
git config user.email "demo@example.invalid"
git config core.autocrlf false

commit() { # commit <file> <content> <message>
  printf '%s\n' "$2" > "$1"
  git add "$1"
  git commit -qm "$3"
}

commit README.md "# Demo repository" "Initial commit"
commit shared.txt "a line both main and conflict change" "Add shared file"
commit main1.txt "main one" "Add main one"
commit main2.txt "main two" "Add main two"

git checkout -qb topic main~2
commit topic1.txt "topic one" "Topic: first change"
commit topic2.txt "topic two" "Topic: second change"
commit topic3.txt "topic three" "Topic: third change"

git checkout -qb conflict main
commit shared.txt "the conflict branch's version" "Conflict: change the shared line"

git checkout -q main
commit shared.txt "main's version" "Main: change the shared line"
printf 'an uncommitted edit\n' >> README.md

echo "demo repository ready: $repo"
