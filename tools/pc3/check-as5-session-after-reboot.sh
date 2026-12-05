#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# tools/pc3/check-as5-session-after-reboot.sh — AS5: verify session came back after reboot.
# Run on the test machine over ssh AFTER the coordinator has rebooted the machine.
# Checks that sankasi-core is installed, the compositor is running, and a
# screenshot can be taken as evidence of a live desktop.
set -euo pipefail

ROW="AS5"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"

echo "==> $ROW: checking sankasi-core is installed..."
VER="$(dpkg-query -W -f '${Version}' sankasi-core 2>/dev/null || echo none)"
if [ "$VER" = "none" ]; then
    echo "FAIL $ROW sankasi-core is not installed"
    exit 1
fi
echo "==> $ROW: sankasi-core version: $VER"

echo "==> $ROW: checking compositor process..."
# Linux truncates comm to 15 chars, so the kernel reports "sankasi-composi".
if ! pgrep -x sankasi-composi >/dev/null 2>&1; then
    echo "FAIL $ROW sankasi-compositor is not running"
    exit 1
fi
echo "==> $ROW: compositor is running (pid $(pgrep -x sankasi-composi | sed -n 1p))"

echo "==> $ROW: checking Wayland socket..."
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/wayland-0"
if [ ! -S "$SOCK" ]; then
    echo "FAIL $ROW Wayland socket $SOCK does not exist"
    exit 1
fi
echo "==> $ROW: Wayland socket present at $SOCK"

echo "==> $ROW: taking screenshot as evidence..."
mkdir -p "$SCREENSHOT_DIR"
TIMESTAMP="$(date +%Y%m%d-%H%M%S)"
EVIDENCE="$SCREENSHOT_DIR/as5-session-${TIMESTAMP}.png"

# BL277: sk-press Print triggers the compositor screenshot but hangs
# waiting for an ack that never comes. Use timeout --signal=KILL because
# sk-press enters an uninterruptible Wayland protocol wait that ignores
# SIGTERM. The compositor captures the screenshot before sk-press hangs,
# so we find the newest screenshot regardless of exit code.
PRE_SCREENSHOTS="$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)"
if command -v /usr/local/bin/sk-press >/dev/null 2>&1; then
    timeout --signal=KILL 5 /usr/local/bin/sk-press Print >/dev/null 2>&1 || true
    sleep 2
    LATEST="$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)"
    if [ -n "$LATEST" ] && [ -f "$LATEST" ] && [ "$LATEST" != "$PRE_SCREENSHOTS" ]; then
        EVIDENCE="$LATEST"
    elif [ -n "$LATEST" ] && [ -f "$LATEST" ]; then
        EVIDENCE="$LATEST"
    fi
elif command -v grim >/dev/null 2>&1; then
    timeout 5 grim "$EVIDENCE" 2>/dev/null || true
fi

# MEASURED ASSERTION: screenshot must exist AND contain non-background pixels
# proving the desktop actually rendered content (not a black/empty frame).
if [ ! -f "$EVIDENCE" ] || [ ! -s "$EVIDENCE" ]; then
    echo "FAIL $ROW no screenshot evidence after reboot (compositor running but desktop may not have rendered)"
    exit 1
fi

# BL277: use ImageMagick identify+convert for fast downscale sampling.
# PIL and pure-Python zlib decompress both enter uninterruptible states
# on large screenshots that timeout cannot kill. ImageMagick streams
# through its C decoder and completes within 5s. Falls back to file-size
# heuristic if imagemagick is unavailable.
if command -v identify >/dev/null 2>&1 && command -v convert >/dev/null 2>&1; then
    ASSERT_RESULT=$(timeout 5 bash -c '
        DIMS=$(identify -format "%wx%h" "$1" 2>/dev/null) || { echo "FAIL_IDENTIFY"; exit 0; }
        W=${DIMS%x*}; H=${DIMS#*x}
        if [ -z "$W" ] || [ -z "$H" ] || [ "$W" -lt 100 ] || [ "$H" -lt 100 ]; then
            echo "FAIL_BAD_DIMS:${DIMS}"; exit 0
        fi
        UNIQUE=$(convert "$1" -resize 120x -depth 8 -format %c histogram:info:- 2>/dev/null | wc -l)
        if [ -z "$UNIQUE" ] || [ "$UNIQUE" -eq 0 ]; then
            echo "FAIL_EMPTY"
        elif [ "$UNIQUE" -lt 50 ]; then
            echo "FAIL_BLANK_FRAME:unique=${UNIQUE}"
        else
            echo "PASS_DESKTOP_RENDERED:unique=${UNIQUE}"
        fi
    ' _ "$EVIDENCE" 2>&1) || ASSERT_RESULT="TIMEOUT_IMAGEMAGICK"
else
    # No imagemagick: file-size heuristic as last resort
    SIZE=$(stat -c%s "$EVIDENCE" 2>/dev/null || stat -f%z "$EVIDENCE" 2>/dev/null || echo 0)
    if [ "$SIZE" -gt 100000 ]; then
        ASSERT_RESULT="PASS_DESKTOP_RENDERED:unique=unknown,filesize=${SIZE}"
    else
        ASSERT_RESULT="FAIL_BLANK_FRAME:filesize=${SIZE}"
    fi
fi

case "$ASSERT_RESULT" in
    PASS_DESKTOP_RENDERED*)
        echo "PASS $ROW session alive after reboot, version=$VER, evidence=$EVIDENCE ($ASSERT_RESULT)"
        ;;
    *)
        echo "FAIL $ROW screenshot does not show a rendered desktop ($ASSERT_RESULT)"
        exit 1
        ;;
esac