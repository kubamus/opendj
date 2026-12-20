#!/bin/sh
# Claude Code PostToolUse hook: format a Rust file right after an agent
# edits it, so `cargo fmt --check` in CI has nothing left to find.
# Reads the tool call as JSON on stdin; quiet and harmless for other files.
file=$(sed -n 's/.*"file_path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
case "$file" in
  *.rs) [ -f "$file" ] && command -v rustfmt >/dev/null 2>&1 && rustfmt --edition 2021 "$file" ;;
esac
exit 0
