#!/usr/bin/env bash
# BL22: verify every sankasi-* .deb passes lintian with zero errors.
# Warnings are listed in docs/packaging.md but must not block the build.
# This test is run by the CI packaging stage and by sk-push.sh.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"

if ! command -v lintian >/dev/null 2>&1; then
    echo "SKIP: lintian not installed" >&2
    exit 0
fi

# Find the latest version of each sankasi-* package (by filename timestamp).
LATEST_DEBS=()
for pkg in sankasi-core sankasi-desktop sankasi-files sankasi-greeter \
           sankasi-installer sankasi-settings sankasi-store sankasi-terminal; do
    deb="$(ls -1t "$RELEASE_DIR"/${pkg}_*_amd64.deb 2>/dev/null | head -1)" || true
    if [ -z "$deb" ]; then
        echo "FAIL: no .deb found for $pkg in $RELEASE_DIR" >&2
        exit 1
    fi
    LATEST_DEBS+=("$deb")
done

echo "==> Running lintian on ${#LATEST_DEBS[@]} packages..."
ERRORS=0
WARNINGS_FILE="$(mktemp /tmp/bl22-warnings.XXXXXX)"
trap 'rm -f "$WARNINGS_FILE"' EXIT

for deb in "${LATEST_DEBS[@]}"; do
    pkg="$(basename "$deb" | sed 's/_.*//')"
    echo "--- $pkg ---"
    output="$(lintian --no-tag-display-limit "$deb" 2>&1)" || true
    err_count="$(echo "$output" | grep -c '^E:' || true)"
    warn_lines="$(echo "$output" | grep '^W:' || true)"
    if [ "$err_count" -gt 0 ]; then
        echo "FAIL: $pkg has $err_count lintian error(s):" >&2
        echo "$output" | grep '^E:' >&2
        ERRORS=$((ERRORS + err_count))
    else
        echo "  OK (0 errors)"
    fi
    if [ -n "$warn_lines" ]; then
        echo "$warn_lines" >> "$WARNINGS_FILE"
    fi
done

if [ "$ERRORS" -gt 0 ]; then
    echo "" >&2
    echo "FAIL: $ERRORS total lintian error(s) across all packages." >&2
    exit 1
fi

# List warnings for docs/packaging.md reference (informational, not blocking).
if [ -s "$WARNINGS_FILE" ]; then
    warn_count="$(wc -l < "$WARNINGS_FILE")"
    echo ""
    echo "==> $warn_count lintian warning(s) (non-blocking, see docs/packaging.md):"
    sort -u "$WARNINGS_FILE" | head -30
fi

echo ""
echo "PASS: all sankasi-* debs are lintian-error-free."