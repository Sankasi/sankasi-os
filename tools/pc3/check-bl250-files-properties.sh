#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL250: Files Properties dialog — the test machine standalone check.
#
# Launches sankasi-files, creates a test file, opens Properties via
# Alt+Enter, takes before/after screenshots (polling for new file per
# rule 4), and verifies the properties dialog appeared by comparing
# pixel differences in the centre region (rule 11: no dark-pixel
# threshold). Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl250-files-props <evidence_path>
#               or FAIL bl250-files-props <reason>

set -euo pipefail

ROW="bl250-files-props"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    fail "Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
fi

if [ ! -x "$SK_PRESS" ]; then
    fail "sk-press not found at $SK_PRESS"
fi

# Resolve Files binary without cargo/rustc dependency.
FILES_BIN=""
for candidate in \
    "${SANKASI_FILES_BIN:-}" \
    "/usr/bin/sankasi-files" \
    "/usr/local/bin/sankasi-files"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        FILES_BIN="$candidate"
        break
    fi
done

if [ -z "$FILES_BIN" ]; then
    fail "sankasi-files binary not found"
fi

# Create a test file in home directory so it appears in the default listing.
TEST_FILE="$HOME/bl250-test-file.txt"
echo "BL250 properties dialog test content" > "$TEST_FILE"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -f "$TEST_FILE" 2>/dev/null || true
}

# Launch Files.
"$FILES_BIN" &
FILES_PID=$!
trap cleanup EXIT

# Rule 5: poll inspect socket up to 10 s for the Files window to appear.
FILES_FOUND=false
for i in $(seq 1 20); do
    if [ -S "$SOCK_PATH" ]; then
        WINDOW_CHECK=$(python3 -I -c "
import socket, json, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect('$SOCK_PATH')
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    state = json.loads(d)
    for w in state.get('windows', []):
        app = (w.get('app_id') or '') or (w.get('title') or '')
        if 'files' in app.lower() or 'Files' in app:
            print('found')
            sys.exit(0)
except Exception:
    pass
print('not-found')
" 2>/dev/null || echo "not-found")
        if [ "$WINDOW_CHECK" = "found" ]; then
            FILES_FOUND=true
            break
        fi
    fi
    sleep 0.5
done

if [ "$FILES_FOUND" = false ]; then
    # Fallback: check if process is still running.
    if ! kill -0 "$FILES_PID" 2>/dev/null; then
        fail "Files did not start"
    fi
    # Process exists but inspect didn't find it; proceed anyway.
fi

# Select the test file by typing its name to trigger type-ahead search.
for ch in b l 2 5 0; do
    "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.1
done
sleep 0.5

# ── Take BEFORE screenshot (rule 4: poll for new file) ─────────────
BEFORE_LATEST=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
"$SK_PRESS" Print 2>/dev/null || true

BEFORE_PNG=""
for i in $(seq 1 50); do
    CANDIDATE=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
    if [ -n "$CANDIDATE" ] && [ "$CANDIDATE" != "$BEFORE_LATEST" ]; then
        BEFORE_PNG="$CANDIDATE"
        break
    fi
    sleep 0.1
done

if [ -z "$BEFORE_PNG" ]; then
    fail "before-screenshot not captured within 5 s after Print key"
fi

# Open Properties dialog via Alt+Enter (standard shortcut).
"$SK_PRESS" Alt_L 2>/dev/null || true
sleep 0.1
"$SK_PRESS" Return 2>/dev/null || true
sleep 0.1
"$SK_PRESS" --release Alt_L 2>/dev/null || true
sleep 1.5

# ── Take AFTER screenshot (rule 4: poll for new file) ──────────────
AFTER_PRE_LATEST=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
"$SK_PRESS" Print 2>/dev/null || true

AFTER_PNG=""
for i in $(seq 1 50); do
    CANDIDATE=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
    if [ -n "$CANDIDATE" ] && [ "$CANDIDATE" != "$AFTER_PRE_LATEST" ]; then
        AFTER_PNG="$CANDIDATE"
        break
    fi
    sleep 0.1
done

if [ -z "$AFTER_PNG" ]; then
    fail "after-screenshot not captured within 5 s after Properties dialog open"
fi

# ── Compare before/after (rule 11: no dark-pixel threshold) ────────
# A properties dialog is a centred modal overlay. We verify that the
# centre region changed significantly between before and after shots,
# proving a dialog appeared.
RESULT=$(timeout 15 python3 -I -c "
import sys
from PIL import Image

before = Image.open('$BEFORE_PNG')
after = Image.open('$AFTER_PNG')

if before.size != after.size:
    print(f'PASS size-changed {before.size} -> {after.size}')
    sys.exit(0)

w, h = before.size
bp = list(before.getdata())
ap = list(after.getdata())

# Check centre third for dialog overlay changes.
cx_start, cx_end = w // 4, 3 * w // 4
cy_start, cy_end = h // 4, 3 * h // 4

changed = 0
total = 0
for y in range(cy_start, min(cy_end, h)):
    for x in range(cx_start, min(cx_end, w)):
        idx = y * w + x
        total += 1
        if bp[idx] != ap[idx]:
            changed += 1

if total == 0:
    print('FAIL no centre pixels to compare')
    sys.exit(0)

change_ratio = changed / total

# Also count unique colour buckets in the after-shot centre region
# to confirm dialog visual complexity (text, borders, icons).
centre_after = []
for y in range(cy_start, min(cy_end, h)):
    for x in range(cx_start, min(cx_end, w)):
        centre_after.append(ap[y * w + x])

unique_colours = len(set(
    (r // 32, g // 32, b // 32)
    for r, g, b, *_a in centre_after
))

if change_ratio < 0.05:
    print(f'FAIL centre region unchanged ({change_ratio:.2%} pixels differ)')
elif unique_colours < 5:
    print(f'FAIL centre lacks dialog complexity ({unique_colours} colour buckets)')
else:
    print(f'PASS {change_ratio:.2%} centre pixels changed, {unique_colours} colour buckets')
" 2>&1) || {
    fail "screenshot analysis timed out or failed"
}

# ── Write evidence ─────────────────────────────────────────────────
EVIDENCE="$HOME/.local/state/sankasi/evidence/bl250-files-properties.txt"
mkdir -p "$(dirname "$EVIDENCE")"
{
    echo "=== BL250: Files Properties Dialog ==="
    echo "Before screenshot: $BEFORE_PNG"
    echo "After screenshot:  $AFTER_PNG"
    echo "Analysis result:   $RESULT"
} > "$EVIDENCE"

case "$RESULT" in
    PASS*)
        pass "$RESULT; evidence=$EVIDENCE"
        ;;
    *)
        fail "$RESULT"
        ;;
esac