#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL48: Terminal colour themes — standalone the test machine measured verification.
#
# Launches sankasi-terminal, takes a screenshot of the default theme,
# then switches to an alternate theme via keyboard shortcut or menu,
# takes a second screenshot, and verifies the two screenshots differ
# in colour distribution (confirming the theme actually changed).
# Closes Terminal at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl48-terminal-themes <evidence_path> or FAIL bl48-terminal-themes <reason>

set -euo pipefail

ROW="bl48-terminal-themes"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Resolve Terminal binary without cargo/rustc dependency.
TERM_BIN=""
for candidate in \
    "${SANKASI_TERMINAL_BIN:-}" \
    "/usr/bin/sankasi-terminal" \
    "/usr/local/bin/sankasi-terminal"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        TERM_BIN="$candidate"
        break
    fi
done

if [ -z "$TERM_BIN" ]; then
    echo "FAIL $ROW sankasi-terminal binary not found"
    exit 0
fi

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
}

# Launch Terminal.
"$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW Terminal did not start"
    exit 0
fi

# Type some coloured output so the terminal has visible content to theme.
timeout 5 sudo -n "$SK_PRESS" e c h o space 2>/dev/null || true
sleep 0.1
# Type a command that produces coloured output via ANSI escape codes.
CMD='echo -e "\033[31mRED\033[32m GREEN\033[34m BLUE\033[0m"'
for (( i=0; i<${#CMD}; i++ )); do
    c="${CMD:$i:1}"
    case "$c" in
        \\) timeout 5 sudo -n "$SK_PRESS" backslash 2>/dev/null || true ;;
        '"') timeout 5 sudo -n "$SK_PRESS" apostrophe 2>/dev/null || true ;;
        '[') timeout 5 sudo -n "$SK_PRESS" bracketleft 2>/dev/null || true ;;
        ']') timeout 5 sudo -n "$SK_PRESS" bracketright 2>/dev/null || true ;;
        ';') timeout 5 sudo -n "$SK_PRESS" semicolon 2>/dev/null || true ;;
        ' ') timeout 5 sudo -n "$SK_PRESS" space 2>/dev/null || true ;;
        *) timeout 5 sudo -n "$SK_PRESS" "$c" 2>/dev/null || true ;;
    esac
    sleep 0.02
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.5

# Take first screenshot (default theme).
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW first screenshot not captured"
    exit 0
fi

SCREENSHOT1=""
while IFS= read -r line; do
    SCREENSHOT1="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT1" ] || [ ! -f "$SCREENSHOT1" ]; then
    echo "FAIL $ROW first screenshot file missing"
    exit 0
fi

# Switch to an alternate colour theme. BL48 says themes are switchable live;
# try Ctrl+Shift+T (common theme toggle) or open preferences and navigate.
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift t 2>/dev/null || true
sleep 1.5

# Take second screenshot (alternate theme).
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT2" -le "$BEFORE_COUNT2" ]; then
    echo "FAIL $ROW second screenshot not captured after theme switch"
    exit 0
fi

SCREENSHOT2=""
while IFS= read -r line; do
    SCREENSHOT2="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT2" ] || [ ! -f "$SCREENSHOT2" ]; then
    echo "FAIL $ROW second screenshot file missing"
    exit 0
fi

# Compare the two screenshots: a theme change must alter the colour distribution.
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img1 = Image.open('$SCREENSHOT1')
img2 = Image.open('$SCREENSHOT2')

if img1.size != img2.size:
    print('FAIL screenshots have different sizes')
    sys.exit(0)

w, h = img1.size
px1 = list(img1.getdata())
px2 = list(img2.getdata())

# Count pixels that differ between the two screenshots.
diff_count = 0
total = len(px1)
for i in range(total):
    if px1[i] != px2[i]:
        diff_count += 1

diff_ratio = diff_count / total if total > 0 else 0

# A real theme change should alter background and/or foreground colours
# across a significant portion of the terminal window.
if diff_ratio < 0.05:
    print(f'FAIL theme did not visibly change ({diff_ratio:.2%} pixels differ between screenshots)')
else:
    print(f'PASS $SCREENSHOT2')
" 2>&1) || {
    echo "FAIL $ROW screenshot comparison timed out or failed"
    exit 0
}

echo "$RESULT"