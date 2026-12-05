#!/usr/bin/env bash
# Regression test for BL371 breakage: dpkg-deb rejects DEBIAN/control files
# that contain comment lines (lines starting with '#'). The heredoc in
# build-deb.sh must never emit '#' lines inside control file content.
#
# This test extracts every DEBIAN/control from built .debs and asserts
# none contain comment lines. It also validates each control file parses
# successfully via dpkg-deb -I.
set -euo pipefail

RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
ERRORS=0

echo "==> Control File Comment Check (BL371 regression)"

DEBS=("$RELEASE_DIR"/sankasi-*_amd64.deb)
if [ ${#DEBS[@]} -eq 0 ] || [ ! -e "${DEBS[0]}" ]; then
 echo "SKIP: no sankasi-* .debs found in $RELEASE_DIR"
 exit 0
fi

for deb in "${DEBS[@]}"; do
 [ -f "$deb" ] || continue
 pkg="$(basename "$deb" | sed 's/_.*//')"

 # Extract control file to a temp dir.
 tmp="$(mktemp -d /tmp/ctrl-check.XXXXXX)"
 if ! dpkg-deb -e "$deb" "$tmp" 2>/dev/null; then
 echo "FAIL: $pkg — dpkg-deb cannot extract control archive" >&2
 ERRORS=$((ERRORS + 1))
 rm -rf "$tmp"
 continue
 fi

 ctrl="$tmp/DEBIAN/control"
 if [ ! -f "$ctrl" ]; then
 echo "FAIL: $pkg — DEBIAN/control missing in extracted archive" >&2
 ERRORS=$((ERRORS + 1))
 rm -rf "$tmp"
 continue
 fi

 # Check for comment lines (lines where first non-whitespace char is '#').
 comment_lines="$(grep -nE '^\s*#' "$ctrl" || true)"
 if [ -n "$comment_lines" ]; then
 echo "FAIL: $pkg — DEBIAN/control contains comment line(s):" >&2
 echo "$comment_lines" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: $pkg — no comment lines in control"
 fi

 # Validate dpkg-deb can parse the control file.
 if ! dpkg-deb -I "$deb" >/dev/null 2>&1; then
 echo "FAIL: $pkg — dpkg-deb -I cannot parse control" >&2
 ERRORS=$((ERRORS + 1))
 fi

 rm -rf "$tmp"
done

echo ""
if [ "$ERRORS" -gt 0 ]; then
 echo "FAIL: $ERRORS control file(s) have comments or parse errors." >&2
 exit 1
fi
echo "PASS: all control files are comment-free and parse correctly."