#!/bin/bash
# BL5577: CI-style test that verifies every *.sh under tools/ passes bash -n.
# This is the test counterpart to the sk-push guard (lint-shell-syntax.sh --changed).
# Run from repo root: bash tools/test-shell-syntax.sh
set -euo pipefail

top=$(git rev-parse --show-toplevel 2>/dev/null || pwd)
cd "$top"

errors=0
total=0
while IFS= read -r f; do
    [ -f "$f" ] || continue
    # Skip binary/non-text files (ELF binaries, images, compiled data).
    # Do NOT skip shell scripts that have the executable bit set — `file` reports
    # those as "text executable" which is normal for .sh files.
    if file "$f" 2>/dev/null | grep -qE ': ELF |: data$|: image|compiled'; then
        continue
    fi
    total=$((total + 1))
    if ! bash -n "$f" 2>/tmp/bl5577-err.txt; then
        echo "FAIL: $f" >&2
        cat /tmp/bl5577-err.txt >&2
        errors=$((errors + 1))
    fi
done < <(find tools -name '*.sh' -type f | sort)
rm -f /tmp/bl5577-err.txt

if [ $errors -gt 0 ]; then
    echo "BL5577 FAIL: $errors of $total shell scripts have syntax errors" >&2
    exit 1
fi
echo "BL5577 PASS: all $total shell scripts pass bash -n" >&2
exit 0