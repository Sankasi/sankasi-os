#!/usr/bin/env bash
# BL5026: no en/em dashes (U+2013/U+2014) in user-visible UI strings.
# Scans shipped app + compositor Rust sources for string literals containing
# U+2013 or U+2014. Comments are allowed (not rendered); tests/ and examples/
# are out of scope (not shipped UI), as are *_tests.rs modules. Allowlist covers
# code that legitimately handles dash characters as data:
#   - compositor/src/input/compose.rs  (compose sequences that type a dash)
#   - apps/terminal/src/tabs.rs        (parses em-dash separators in shell titles)
#   - compositor/src/shell/switcher.rs (parses dash separators in window titles)
#   - compositor/src/shell/material_verify.rs (dash-as-empty-cell in the drift table)
# Usage: tools/check-no-en-em-dashes.sh

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

ALLOWLIST="
compositor/src/input/compose.rs
apps/terminal/src/tabs.rs
compositor/src/shell/switcher.rs
compositor/src/shell/material_verify.rs
"

fail=0
while IFS= read -r file; do
    case "$file" in
        */tests/*|*/examples/*|*_tests.rs) continue ;;
    esac
    case "$ALLOWLIST" in *"$file"*) continue ;; esac
    # Flag any line that (a) is not a comment line and (b) has a double-quoted
    # literal containing U+2013 or U+2014.
    matches=$(grep -nP '"[^"\\\n]*[\x{2013}\x{2014}][^"\\\n]*"' "$file" \
        | grep -vP '^[0-9]+:\s*(//|/\*|\*)' || true)
    # BL5026 verify FAIL 09 Dec: dashes also arrive as the Rust escapes
    # \u{2013}/\u{2014}, which the raw-character scan misses; a fixed-string
    # grep catches them reliably (a brace in a -P pattern breaks ugrep).
    esc=$(grep -nF -e '\u{2013}' -e '\u{2014}' "$file" \
        | grep -vP '^[0-9]+:\s*(//|/\*|\*)' || true)
    if [ -n "$esc" ]; then matches="$matches$esc"; fi
    if [ -n "$matches" ]; then
        echo "BL5026 FAIL: $file has en/em dash inside a string literal:"
        echo "$matches"
        fail=1
    fi
done < <(find apps compositor -name '*.rs' -not -path '*/target/*' | sort)

if [ "$fail" -ne 0 ]; then
    echo "BL5026: replace en/em dashes in user-facing strings with ASCII '-'."
    exit 1
fi
echo "BL5026: no en/em dashes in string literals (OK)"
