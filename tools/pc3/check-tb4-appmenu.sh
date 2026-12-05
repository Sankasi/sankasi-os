#!/usr/bin/env bash
# BL193: App Menu button opens the active app's menu on the test machine.
#
# Standalone check: launches sankasi-terminal, clicks the App Menu button in
# the top bar (position from bar-layout.sh via `bx appmenu`), waits for the
# sankasi-app-menu popup band to appear on the inspect socket, takes a
# screenshot as evidence, then presses Escape to close it and verifies the
# popup disappeared. Prints exactly one line: PASS tb4 <evidence> or
# FAIL tb4 <reason>. Exit 0 on PASS, exit 1 on FAIL.
#
# Coordinator runs this on the test machine; never run it yourself.

set -uo pipefail

ROW="tb4"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"

SK_PRESS="/usr/local/bin/sk-press"
CLICK="${SCRIPT_DIR}/pc3-click.py"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
TERM_PID=""

cleanup() {
    [ -n "$TERM_PID" ] && kill "$TERM_PID" 2>/dev/null
    true
}
trap cleanup EXIT

mkdir -p "$SCREENSHOT_DIR"

fail() { echo "FAIL $ROW $1"; exit 1; }

# ── Pre-flight ────────────────────────────────────────────────────
[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
[ -f "$BAR_LAYOUT_FILE" ] || fail "bar layout file missing ($BAR_LAYOUT_FILE)"
command -v sankasi-terminal >/dev/null || fail "sankasi-terminal not installed"
[ -f "$CLICK" ] || fail "sk-click.py not found at $CLICK"

# ── Helpers ───────────────────────────────────────────────────────
# wait_popup want(yes|no) -> 0 when the sankasi-app-menu band is (not) present within 6 s
wait_popup() {
    local i
    for i in $(seq 1 30); do
        if bar_popup_ns | grep -qx 'sankasi-app-menu'; then
            [ "$1" = yes ] && return 0
        else
            [ "$1" = no ] && return 0
        fi
        sleep 0.2
    done
    return 1
}

# ── Dismiss any existing popup first ─────────────────────────────
"$SK_PRESS" escape 2>/dev/null || true
sleep 0.3

# ── Launch the app ────────────────────────────────────────────────
sankasi-terminal >/dev/null 2>&1 &
TERM_PID=$!
sleep 2

# ── Click the App Menu button ────────────────────────────────────
MENU_X=$(bx appmenu) || fail "bar layout has no 'appmenu' element"

# The bar learns the focused app a moment after the window maps: retry up to
# 6 times until the popup actually appears (the first click may land before
# the terminal is focused).
for attempt in 1 2 3 4 5 6; do
    python3 -I "$CLICK" click "$MENU_X" "$BAR_CENTRE_Y" || fail "sk-click failed at $MENU_X,$BAR_CENTRE_Y"
    if wait_popup yes; then break; fi
    "$SK_PRESS" escape 2>/dev/null || true
    wait_popup no || true
    sleep 1
done
wait_popup yes || fail "no sankasi-app-menu band after clicking App Menu button at x=$MENU_X (bands: $(bar_popup_ns | tr '\n' ' '))"

# ── Evidence ──────────────────────────────────────────────────────
EVIDENCE="$SCREENSHOT_DIR/tb4-appmenu-$(date +%s).png"
timeout 10 grim "$EVIDENCE" 2>/dev/null || EVIDENCE="(no screenshot)"

# ── Close the menu and verify ────────────────────────────────────
"$SK_PRESS" escape 2>/dev/null || true
wait_popup no || fail "sankasi-app-menu band did not close after Escape"

echo "PASS $ROW $EVIDENCE"
exit 0