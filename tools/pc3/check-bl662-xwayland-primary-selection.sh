#!/usr/bin/env bash
# BL662: XWayland primary-selection sync — verify middle-click paste works
# bidirectionally between xterm (X11) and native Wayland apps. Copies text
# via xclip on the X11 side, then checks wl-paste --primary on the Wayland
# side (and vice versa) to assert clipboard parity.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl662-xwayland-primary-selection <evidence_path>
# or: FAIL bl662-xwayland-primary-selection <reason>

set -euo pipefail

ROW="bl662-xwayland-primary-selection"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Set session environment for plain-ssh execution ────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"
export DISPLAY="${DISPLAY:-:0}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
	exit 0
fi

# ── Verify required tools are available ────────────────────────────
for cmd in xclip wl-copy wl-paste; do
	if ! command -v "$cmd" >/dev/null 2>&1; then
		echo "FAIL $ROW required tool '$cmd' not installed"
		exit 0
	fi
done

EVIDENCE="${EVIDENCE_DIR}/${ROW}-$(date +%Y%m%d-%H%M%S).log"

# ── Test 1: X11 → Wayland primary selection sync ──────────────────
TEST_TOKEN_X11="bl662-x11-to-wayland-$(date +%s)"
echo -n "$TEST_TOKEN_X11" | xclip -selection primary 2>>"$EVIDENCE"
sleep 0.5
WL_RESULT=$(wl-paste --primary --no-newline 2>>"$EVIDENCE" || echo "")

if [ "$WL_RESULT" = "$TEST_TOKEN_X11" ]; then
	echo "x11→wayland: OK ($TEST_TOKEN_X11)" >> "$EVIDENCE"
else
	echo "FAIL $ROW X11→Wayland primary selection mismatch: expected '$TEST_TOKEN_X11', got '$WL_RESULT'"
	exit 0
fi

# ── Test 2: Wayland → X11 primary selection sync ──────────────────
TEST_TOKEN_WL="bl662-wayland-to-x11-$(date +%s)"
echo -n "$TEST_TOKEN_WL" | wl-copy --primary 2>>"$EVIDENCE"
sleep 0.5
X11_RESULT=$(xclip -selection primary -o 2>>"$EVIDENCE" || echo "")

if [ "$X11_RESULT" = "$TEST_TOKEN_WL" ]; then
	echo "wayland→x11: OK ($TEST_TOKEN_WL)" >> "$EVIDENCE"
else
	echo "FAIL $ROW Wayland→X11 primary selection mismatch: expected '$TEST_TOKEN_WL', got '$X11_RESULT'"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"