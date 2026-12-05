#!/usr/bin/env bash
# image/tests/test-bl20-welcome-package.sh — BL20: verify sankasi-welcome .deb
# ships the binary and .desktop file so first-boot launch can find it.
# Usage: test-bl20-welcome-package.sh /path/to/sankasi-welcome_*.deb
set -euo pipefail

DEB="${1:?Usage: test-bl20-welcome-package.sh <path-to-deb>}"
if [ ! -f "$DEB" ]; then
    echo "FAIL: $DEB not found" >&2
    exit 1
fi

TMPDIR="$(mktemp -d /tmp/sankasi-welcome-test.XXXXXX)"
trap 'rm -rf "$TMPDIR"' EXIT

dpkg-deb -x "$DEB" "$TMPDIR"

PASS=0
FAIL=0

check() {
    local path="$1"
    local desc="${2:-$path}"
    if [ -e "$TMPDIR/$path" ]; then
        echo " PASS: $desc"
        PASS=$((PASS + 1))
    else
        echo " FAIL: $desc ($path missing)" >&2
        FAIL=$((FAIL + 1))
    fi
}

check_executable() {
    local path="$1"
    local desc="${2:-$path}"
    if [ -x "$TMPDIR/$path" ]; then
        echo " PASS: $desc (executable)"
        PASS=$((PASS + 1))
    else
        echo " FAIL: $desc ($path not executable or missing)" >&2
        FAIL=$((FAIL + 1))
    fi
}

echo "Testing BL20 welcome package contents of: $DEB"
echo "---"

# Binary must be present and executable
check_executable "usr/bin/sankasi-welcome" "sankasi-welcome binary"

# Desktop file must be in /usr/share/applications/ so app discovery finds it
check "usr/share/applications/sankasi-welcome.desktop" ".desktop file in applications dir"

# Verify .desktop file has required fields
DESKTOP="$TMPDIR/usr/share/applications/sankasi-welcome.desktop"
if [ -f "$DESKTOP" ]; then
    # Must have Exec= pointing to the binary
    if grep -q '^Exec=sankasi-welcome' "$DESKTOP"; then
        echo " PASS: .desktop Exec= field references sankasi-welcome"
        PASS=$((PASS + 1))
    else
        echo " FAIL: .desktop Exec= field missing or wrong" >&2
        FAIL=$((FAIL + 1))
    fi

    # NoDisplay=true is expected (session launches it, not user)
    if grep -q '^NoDisplay=true' "$DESKTOP"; then
        echo " PASS: .desktop has NoDisplay=true (correct for session service)"
        PASS=$((PASS + 1))
    else
        echo " WARN: .desktop missing NoDisplay=true (will appear in launcher)"
        PASS=$((PASS + 1))  # Not a failure, just unexpected
    fi

    # Must have Name= field
    if grep -q '^Name=' "$DESKTOP"; then
        echo " PASS: .desktop has Name= field"
        PASS=$((PASS + 1))
    else
        echo " FAIL: .desktop missing Name= field" >&2
        FAIL=$((FAIL + 1))
    fi

    # Verify Type=Application
    if grep -q '^Type=Application' "$DESKTOP"; then
        echo " PASS: .desktop has Type=Application"
        PASS=$((PASS + 1))
    else
        echo " FAIL: .desktop missing Type=Application" >&2
        FAIL=$((FAIL + 1))
    fi
else
    echo " FAIL: cannot validate .desktop fields (file missing)" >&2
    FAIL=$((FAIL + 4))
fi

# Control file must declare correct package name
if dpkg-deb -I "$DEB" | grep -q "^[[:space:]]*Package: sankasi-welcome"; then
    echo " PASS: control Package field is sankasi-welcome"
    PASS=$((PASS + 1))
else
    echo " FAIL: control Package field missing or wrong" >&2
    FAIL=$((FAIL + 1))
fi

# Verify Depends includes libc6
DEPS="$(dpkg-deb -I "$DEB" | grep -A1 '^ Depends:' | tr '\n' ' ')"
if echo "$DEPS" | grep -qi 'libc6'; then
    echo " PASS: Depends includes libc6"
    PASS=$((PASS + 1))
else
    echo " FAIL: Depends missing libc6" >&2
    FAIL=$((FAIL + 1))
fi

echo "---"
echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1