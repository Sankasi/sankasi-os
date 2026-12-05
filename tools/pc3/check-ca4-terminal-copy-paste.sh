#!/usr/bin/env bash
# CA4 clause: copy and paste — standalone the test machine measured verification.
#
# Launches sankasi-terminal, types a known string, selects it with
# Ctrl+Shift+A (select all), copies with Ctrl+Shift+C, opens a new tab,
# pastes with Ctrl+Shift+V, takes a screenshot, and verifies the pasted
# text appears in the new tab by comparing before/after visual complexity.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS ca4-terminal-copy-paste <evidence_path> or FAIL ... <reason>

set -euo pipefail

ROW="ca4-terminal-copy-paste"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on terminal
app_debug_dump_on_fail
trap 'app_debug_off' EXIT

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# BL308: acquire the test machine-wide input lock (once).
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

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

# Resolve Terminal binary.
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
    app_debug_off
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
}

# ── Helper: count screenshots before/after Print ──────────────────────
count_screenshots() {
    find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c
}

newest_screenshot() {
    local result=""
    while IFS= read -r line; do
        result="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
    echo "$result"
}

wait_for_new_screenshot() {
    local before_count="$1"
    local max_wait=5
    local i=0
    while [ $i -lt $max_wait ]; do
        local now
        now=$(count_screenshots)
        if [ "$now" -gt "$before_count" ]; then
            return 0
        fi
        sleep 0.5
        i=$((i + 1))
    done
    return 1
}

take_screenshot() {
    local before
    before=$(count_screenshots)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    if wait_for_new_screenshot "$before"; then
        newest_screenshot
    else
        echo ""
    fi
}

# ── Launch Terminal ───────────────────────────────────────────────────
TRANSCRIPT="$(mktemp /tmp/ca4-transcript.XXXXXX)"
SANKASI_TERM_TRANSCRIPT="$TRANSCRIPT" "$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW Terminal did not start"
    exit 0
fi

# Type a distinctive string to copy.
for ch in c o p y t e s t Shift+1 Shift+2 Shift+3; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.5

# Select all text (Ctrl+Shift+A).
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift a 2>/dev/null || true
sleep 0.3

# Copy selection (Ctrl+Shift+C).
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift c 2>/dev/null || true
sleep 0.3

# Open a new tab (Ctrl+Shift+T).
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift t 2>/dev/null || true
sleep 1.0

# Take a screenshot BEFORE paste (baseline for new tab).
BEFORE_SHOT=$(take_screenshot)
if [ -z "$BEFORE_SHOT" ] || [ ! -f "$BEFORE_SHOT" ]; then
    echo "FAIL $ROW baseline screenshot not captured before paste"
    exit 0
fi

# Paste into the new tab (Ctrl+Shift+V).
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift v 2>/dev/null || true
sleep 1.0

# Take a screenshot AFTER paste.
AFTER_SHOT=$(take_screenshot)
if [ -z "$AFTER_SHOT" ] || [ ! -f "$AFTER_SHOT" ]; then
    echo "FAIL $ROW screenshot not captured after paste"
    exit 0
fi

# ── Compare before/after: pasted text must change the screen ──────────
# Rule 11: compare before/after, don't judge by non-dark pixel share.
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

before = Image.open('$BEFORE_SHOT')
after = Image.open('$AFTER_SHOT')
w, h = before.size
if (w, h) != after.size:
    print('SIZE_MISMATCH')
    sys.exit(0)

bp = list(before.getdata())
ap = list(after.getdata())

# Count pixels that changed between before and after in the text area.
# The terminal draws its text from the top-left (below the 28 px tab bar); the old mid-screen region (x from w/6,
# y from h/4) never contained any of it, so no correct terminal could change it. Compare the text area.
cx_start, cx_end = 0, 2 * w // 3
cy_start, cy_end = h // 14, h // 2
changed = 0
total = 0
for y in range(cy_start, cy_end):
    for x in range(cx_start, cx_end):
        idx = y * w + x
        if idx < len(bp) and idx < len(ap):
            total += 1
            if bp[idx] != ap[idx]:
                changed += 1

if total == 0:
    print('EMPTY_REGION')
elif changed < 50:
    print(f'NO_CHANGE:{changed}/{total}')
else:
    print(f'CHANGED:{changed}/{total}')
" 2>&1) || RESULT="PYTHON_ERROR"

case "$RESULT" in
    CHANGED*)
        # Strengthened 26 Nov: a changed screen is not a paste (a multi-line paste first shows a confirmation notice,
        # which also changes the screen). Confirm with a second Ctrl+Shift+V, then require the copied text to be in the
        # NEW tab's last drawn frame (transcript), i.e. the shell received and echoed the paste.
        timeout 5 sudo -n "$SK_PRESS" --ctrl --shift v 2>/dev/null || true
        sleep 1.5
        LAST_FRAME=$(python3 -I - "$TRANSCRIPT" <<'PY'
import re, sys
t = open(sys.argv[1], errors="replace").read()
frames = t.split("=== frame ")
last = frames[-1] if len(frames) > 1 else ""
print(last)
PY
)
        FRAME_TAB=$(printf '%s' "$LAST_FRAME" | sed -n '1s/^tab=\([0-9]*\) of.*/\1/p')
        if [ -z "$FRAME_TAB" ] || [ "$FRAME_TAB" = "0" ]; then
            echo "FAIL $ROW last frame is not the new tab (tab=${FRAME_TAB:-none}); transcript=$TRANSCRIPT"
        elif ! printf '%s' "$LAST_FRAME" | grep "copytest" >/dev/null; then
            echo "FAIL $ROW the new tab's last frame does not contain the copied text 'copytest' (the paste did not reach the shell); transcript=$TRANSCRIPT"
        else
            cp -- "$AFTER_SHOT" "$EVIDENCE_DIR/ca4-copy-paste-after.png" 2>/dev/null || true
            echo "PASS $ROW $AFTER_SHOT (pasted text echoed in the new tab: transcript=$TRANSCRIPT)"
        fi
        ;;
    *)
        echo "FAIL $ROW paste did not visibly change screen ($RESULT)"
        ;;
esac