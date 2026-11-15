#!/usr/bin/env bash
# PostToolUse hook (Edit|Write): formats the Rust file Claude just wrote with rustfmt, so the
# CI Lint job's `cargo fmt --all --check` never fails at the end of a change.
# Input: the hook JSON on stdin. Reads tool_input.file_path without jq (not installed on the
# Windows machine). Never blocks: any problem exits 0 and leaves the file as it is.

input=$(cat)
path=$(printf '%s' "$input" | sed -n 's/.*"file_path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
[ -n "$path" ] || exit 0
path=${path//\\\\/\\}          # JSON escapes a Windows backslash as \\
case "$path" in
  *.rs) ;;
  *) exit 0 ;;
esac
[ -f "$path" ] || exit 0
command -v rustfmt >/dev/null 2>&1 || exit 0

# Keep the file's line endings: a Windows checkout (autocrlf) has CRLF files, and rustfmt's own
# "Auto" turns a rewritten CRLF file into LF.
# (Git Bash's grep never sees a \r, so the first line is read by bash itself.)
style=Unix
IFS= read -r first < "$path" || true
if [[ $first == *$'\r' ]]; then
  style=Windows
fi

# Edition of the workspace (Cargo.toml [workspace.package]); rustfmt needs it for 2024 syntax.
rustfmt --edition 2024 --config "newline_style=$style" "$path" >/dev/null 2>&1 || true
exit 0
