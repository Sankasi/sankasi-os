#!/usr/bin/env bash
# image/tests/test-inter-font.sh — verify Inter font ships in sankasi-desktop deb.
#
# Checks:
# 1. Inter-Regular.ttf is present under /usr/share/fonts/truetype/sankasi/
# 2. OFL-Inter.txt license file is present alongside the font
set -euo pipefail

DEB="${1:-$(ls -t /srv/sankasi/release/sankasi/sankasi-desktop_*.deb 2>/dev/null | head -1)}"
if [ -z "$DEB" ] || [ ! -f "$DEB" ]; then
 echo "FAIL: no sankasi-desktop .deb found; pass path as \$1 or build first" >&2
 exit 1
fi

PASS=0
FAIL=0

echo "=== Testing Inter font in $(basename "$DEB") ==="

CONTENTS="$(dpkg-deb -c "$DEB")"

# Test 1: Inter-Regular.ttf present
echo ""
echo "--- Test 1: Inter-Regular.ttf in package ---"
if echo "$CONTENTS" | grep -q 'usr/share/fonts/truetype/sankasi/Inter-Regular.ttf'; then
 echo "PASS: Inter-Regular.ttf found in deb contents"
 PASS=$((PASS + 1))
else
 echo "FAIL: Inter-Regular.ttf NOT found in deb contents" >&2
 FAIL=$((FAIL + 1))
fi

# Test 2: OFL license present
echo ""
echo "--- Test 2: OFL-Inter.txt license in package ---"
if echo "$CONTENTS" | grep -q 'usr/share/fonts/truetype/sankasi/OFL-Inter.txt'; then
 echo "PASS: OFL-Inter.txt found in deb contents"
 PASS=$((PASS + 1))
else
 echo "FAIL: OFL-Inter.txt NOT found in deb contents" >&2
 FAIL=$((FAIL + 1))
fi

# Test 3: the Medium (500) and SemiBold (600) faces, so weight requests resolve to real faces
for face in Inter-Medium Inter-SemiBold; do
 echo ""
 echo "--- Test 3: $face.ttf in package ---"
 if echo "$CONTENTS" | grep -q "usr/share/fonts/truetype/sankasi/$face.ttf"; then
  echo "PASS: $face.ttf found in deb contents"
  PASS=$((PASS + 1))
 else
  echo "FAIL: $face.ttf NOT found in deb contents" >&2
  FAIL=$((FAIL + 1))
 fi
done

echo ""
echo "=== Results: $PASS passed, $FAIL failed ==="
[ "$FAIL" -eq 0 ] || exit 1