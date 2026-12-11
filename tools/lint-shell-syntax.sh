#!/bin/bash
# BL5577: CI-style shell syntax check. Runs bash -n on every *.sh under tools/
# (and optionally on changed files only when called with --changed).
# Exits non-zero and prints file:line on the first syntax error found.
# Usage:
#   bash tools/lint-shell-syntax.sh              # check all tools/**/*.sh
#   bash tools/lint-shell-syntax.sh --changed    # check only changed *.sh vs origin/main
set -euo pipefail

top=$(git rev-parse --show-toplevel 2>/dev/null || pwd)
cd "$top"

files=()
if [ "${1:-}" = "--changed" ]; then
  while IFS= read -r f; do
    files+=("$f")
  done < <(git diff --name-only origin/main...HEAD 2>/dev/null | grep '\.sh$' || true)
  if [ ${#files[@]} -eq 0 ]; then
    echo "lint-shell-syntax: no changed .sh files, nothing to check" >&2
    exit 0
  fi
else
  while IFS= read -r f; do
    files+=("$f")
  done < <(find tools -name '*.sh' -type f | sort)
fi

errors=0
for f in "${files[@]}"; do
  [ -f "$f" ] || continue
  # Skip files that are not valid UTF-8 or contain binary data
  if ! head -c 4 "$f" | grep -qP '^#!|^[[:space:]]*$|^#' 2>/dev/null; then
    # Allow files without shebangs (sourced libraries) but skip binary files
    if file "$f" 2>/dev/null | grep -q 'executable\|ELF\|data'; then
      continue
    fi
  fi
  if ! bash -n "$f" 2>/tmp/lint-shell-err.txt; then
    echo "SYNTAX ERROR: $f" >&2
    cat /tmp/lint-shell-err.txt >&2
    errors=$((errors + 1))
  fi
done
rm -f /tmp/lint-shell-err.txt

if [ $errors -gt 0 ]; then
  echo "lint-shell-syntax: $errors file(s) with syntax errors" >&2
  exit 1
fi
echo "lint-shell-syntax: ${#files[@]} file(s) OK" >&2
exit 0