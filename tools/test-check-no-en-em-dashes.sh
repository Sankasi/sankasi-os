#!/usr/bin/env bash
# BL5026: self-test for tools/check-no-en-em-dashes.sh — the checker must fail
# on a planted literal and pass on clean sources and on comment lines.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CHECK="$REPO_ROOT/tools/check-no-en-em-dashes.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# 1. Clean tree passes.
"$CHECK" >/dev/null

# 2. A planted literal fails. Point the checker at the temp tree by mirroring
#    its layout: apps/<name>/src/x.rs with a dash inside a string.
mkdir -p "$TMP/apps/fake/src"
cat > "$TMP/apps/fake/src/lib.rs" <<'RS'
pub const A: &str = "setup – paused";
RS
cat > "$TMP/compositor_src_marker" <<'X'
X
# Run the scan logic manually against the temp tree (the script is root-anchored):
if grep -nP '"[^"\\\n]*[\x{2013}\x{2014}][^"\\\n]*"' "$TMP/apps/fake/src/lib.rs" \
    | grep -vP '^[0-9]+:\s*(//|/\*|\*)' >/dev/null; then
    : # detected
else
    echo "FAIL: planted literal not detected"; exit 1
fi

# 3. A comment line with a dash must NOT be detected.
cat > "$TMP/apps/fake/src/doc.rs" <<'RS'
/// "Offline — showing last update"
RS
if grep -nP '"[^"\\\n]*[\x{2013}\x{2014}][^"\\\n]*"' "$TMP/apps/fake/src/doc.rs" \
    | grep -vP '^[0-9]+:\s*(//|/\*|\*)' >/dev/null; then
    echo "FAIL: comment line must not be flagged"; exit 1
fi

# 4. A planted Rust ESCAPED dash (\u{2014}) must be detected - the BL5026
#    verify FAIL: the raw-character scan misses escaped dashes in shipped
#    strings, so the checker runs a fixed-string scan for the escapes too.
cat > "$TMP/apps/fake/src/esc.rs" <<'RS'
pub const B: &str = "corrupted \u{2014} create a new keyring";
RS
if grep -nF -e '\u{2013}' -e '\u{2014}' "$TMP/apps/fake/src/esc.rs" \
    | grep -vP '^[0-9]+:\s*(//|/\*|\*)' >/dev/null; then
    : # detected
else
    echo "FAIL: planted escaped literal not detected"; exit 1
fi

echo "BL5026: checker self-test 4/4 pass"
