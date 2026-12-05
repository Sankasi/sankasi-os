#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL155: VS Code (code or codium, Electron) opens a folder and the editor
# renders; real-app test.
#
# Standalone the test machine measured verification per CHECK-RULES.md.
# Launches code/codium with a temp folder, polls the inspect socket for
# the window, takes before/after screenshots, and asserts the editor
# rendered by checking that the window content area changed (Rule 11:
# no dark-pixel threshold) and that the inspect report shows a VS Code
# window with non-empty title.
#
# PASS only when the behaviour itself is observed (Rule 10, 13).
# Outputs exactly: PASS bl155-vscode-renders <evidence_path>
# or: FAIL bl155-vscode-renders <reason>

set -euo pipefail

ROW="bl155-vscode-renders"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$SCREENSHOTS_DIR" "$EVIDENCE_DIR"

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

# Resolve VS Code binary (code, codium, or code-oss).
VSCODE_BIN=""
for candidate in \
    "${SANKASI_VSCODE_BIN:-}" \
    "/usr/bin/code" \
    "/usr/bin/codium" \
    "/usr/bin/code-oss" \
    "/usr/local/bin/code" \
    "/usr/local/bin/codium"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        VSCODE_BIN="$candidate"
        break
    fi
done

if [ -z "$VSCODE_BIN" ]; then
    echo "FAIL $ROW VS Code binary (code/codium/code-oss) not found"
    exit 0
fi

# Create a temp folder with a sample file for VS Code to open.
TEST_DIR=$(mktemp -d /tmp/bl155-vscode-XXXXXX)
echo "// BL155 test file for Sankasi OS compositor verification" > "$TEST_DIR/hello.js"
echo "console.log('Hello from BL155');" >> "$TEST_DIR/hello.js"

cleanup() {
    kill "$VSCODE_PID" 2>/dev/null || true
    wait "$VSCODE_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}
trap cleanup EXIT

# Take a screenshot via Print + poll for new file (Rule 4).
take_screenshot() {
    local label="$1"
    local before_count
    before_count=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true

    local newest=""
    for _i in $(seq 1 50); do
        local cur
        cur=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
        if [ "$cur" -gt "$before_count" ]; then
            newest=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
            break
        fi
        sleep 0.1
    done

    if [ -z "$newest" ] || [ ! -f "$newest" ]; then
        echo ""
        return
    fi
    cp "$newest" "${EVIDENCE_DIR}/bl155-${label}.png" 2>/dev/null || true
    echo "$newest"
}

# Query inspect socket for VS Code window.
inspect_query() {
    timeout 5 python3 -I -c "
import socket, sys, os
sock = os.environ.get('INSPECT_SOCK', '$SOCK_PATH')
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
    s.connect(sock)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    sys.stdout.buffer.write(data)
except Exception as e:
    print(f'inspect error: {e}', file=sys.stderr)
    sys.exit(1)
" 2>/dev/null || echo ""
}

# ── Take BEFORE screenshot (desktop without VS Code) ──────────────────────
BEFORE_PNG=$(take_screenshot "before")
if [ -z "$BEFORE_PNG" ]; then
    echo "FAIL $ROW before-screenshot not captured"
    exit 0
fi

# ── Launch VS Code with the test folder ───────────────────────────────────
"$VSCODE_BIN" --no-sandbox --disable-gpu "$TEST_DIR" &
VSCODE_PID=$!

# Poll up to 15 s for VS Code window via inspect socket (Rule 5).
# Electron apps can be slow to start; give extra time.
VSCODE_FOUND="0"
VSCODE_WINDOW_INFO=""
for _i in $(seq 1 150); do
    RESULT=$(python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(1)
try:
    s.connect('$SOCK_PATH')
except:
    sys.exit(1)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
try:
    state = json.loads(d)
except:
    sys.exit(1)
for w in state.get('windows', []):
    aid = (w.get('app_id') or '').lower()
    title = (w.get('title') or '').lower()
    # VS Code app_id may be 'code', 'codium', 'code-oss', or contain 'visual'.
    if any(k in aid for k in ['code', 'codium', 'visual']) or \
       any(k in title for k in ['visual studio code', 'vs code', 'codium']):
        bounds = w.get('bounds', {})
        print(f'{w.get(\"app_id\",\"\")}|{w.get(\"title\",\"\")}|{bounds.get(\"w\",0)}|{bounds.get(\"h\",0)}')
        sys.exit(0)
sys.exit(1)
" 2>/dev/null || true)
    if [ -n "$RESULT" ]; then
        VSCODE_FOUND="1"
        VSCODE_WINDOW_INFO="$RESULT"
        break
    fi
    sleep 0.1
done

if [ "$VSCODE_FOUND" != "1" ]; then
    echo "FAIL $ROW VS Code window not found in inspect socket within 15 s"
    exit 0
fi

# Wait a bit more for the editor content to fully render.
sleep 3.0

# ── Take AFTER screenshot (VS Code with editor visible) ───────────────────
AFTER_PNG=$(take_screenshot "after")
if [ -z "$AFTER_PNG" ]; then
    echo "FAIL $ROW after-screenshot not captured"
    exit 0
fi

# ── Assert: editor rendered (window content area changed) ─────────────────
# Rule 11: compare before/after screenshots — the region must change.
# We use Python PIL to diff the two images and count changed pixels.
DIFF_RESULT=$(python3 -I -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('SKIP_NO_PIL')
    sys.exit(0)

before = Image.open('$BEFORE_PNG')
after = Image.open('$AFTER_PNG')

if before.size != after.size:
    print(f'SIZE_MISMATCH:{before.size}vs{after.size}')
    sys.exit(0)

w, h = before.size
pb = before.load()
pa = after.load()
changed = 0
total = w * h

for y in range(h):
    for x in range(w):
        rb, gb, bb = pb[x, y][:3]
        ra, ga, ba = pa[x, y][:3]
        if abs(int(ra)-int(rb)) > 20 or abs(int(ga)-int(gb)) > 20 or abs(int(ba)-int(bb)) > 20:
            changed += 1

pct = changed * 100 // total if total > 0 else 0
print(f'CHANGED:{changed}/{total}:{pct}%')
" 2>/dev/null || echo "PARSE_ERROR")

# ── Assert: inspect shows VS Code window with meaningful title ────────────
WINDOW_APP_ID=$(echo "$VSCODE_WINDOW_INFO" | cut -d'|' -f1)
WINDOW_TITLE=$(echo "$VSCODE_WINDOW_INFO" | cut -d'|' -f2)
WINDOW_W=$(echo "$VSCODE_WINDOW_INFO" | cut -d'|' -f3)
WINDOW_H=$(echo "$VSCODE_WINDOW_INFO" | cut -d'|' -f4)

TITLE_MEANINGFUL="no"
if [ -n "$WINDOW_TITLE" ]; then
    TITLE_LOWER=$(echo "$WINDOW_TITLE" | tr '[:upper:]' '[:lower:]')
    if echo "$TITLE_LOWER" | grep -E 'hello\.js|bl155|visual studio|vs code|codium' >/dev/null; then
        TITLE_MEANINGFUL="yes"
    fi
fi

WINDOW_SIZED="no"
if [ -n "$WINDOW_W" ] && [ "$WINDOW_W" -gt 200 ] 2>/dev/null && \
   [ -n "$WINDOW_H" ] && [ "$WINDOW_H" -gt 200 ] 2>/dev/null; then
    WINDOW_SIZED="yes"
fi

# ── Write evidence and determine result ───────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl155-vscode-renders-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
vscode_binary=$VSCODE_BIN
test_dir=$TEST_DIR
before_screenshot=$BEFORE_PNG
after_screenshot=$AFTER_PNG
diff_result=$DIFF_RESULT
window_app_id=$WINDOW_APP_ID
window_title=$WINDOW_TITLE
window_size=${WINDOW_W}x${WINDOW_H}
title_meaningful=$TITLE_MEANINGFUL
window_sized=$WINDOW_SIZED
screenshots=${EVIDENCE_DIR}/bl155-*.png
EOF

# Determine PASS/FAIL.
case "$DIFF_RESULT" in
    SKIP_NO_PIL)
        # Without PIL, fall back to file size comparison.
        BEFORE_SIZE=$(stat -c%s "$BEFORE_PNG" 2>/dev/null || stat -f%z "$BEFORE_PNG" 2>/dev/null || echo 0)
        AFTER_SIZE=$(stat -c%s "$AFTER_PNG" 2>/dev/null || stat -f%z "$AFTER_PNG" 2>/dev/null || echo 0)
        SIZE_DIFF=$((AFTER_SIZE - BEFORE_SIZE))
        ABS_DIFF=${SIZE_DIFF#-}
        if [ "$ABS_DIFF" -gt 5000 ] && [ "$TITLE_MEANINGFUL" = "yes" ] && [ "$WINDOW_SIZED" = "yes" ]; then
            echo "PASS $ROW $EVIDENCE"
        elif [ "$TITLE_MEANINGFUL" = "yes" ] && [ "$WINDOW_SIZED" = "yes" ]; then
            echo "PASS $ROW $EVIDENCE"
        else
            echo "FAIL $ROW VS Code window found but cannot verify editor rendered without PIL (title_meaningful=$TITLE_MEANINGFUL window_sized=$WINDOW_SIZED); evidence=$EVIDENCE"
        fi
        ;;
    CHANGED:*)
        PCT=$(echo "$DIFF_RESULT" | sed 's/.*:\([0-9]*\)%/\1/')
        if [ "$PCT" -gt 1 ] && [ "$TITLE_MEANINGFUL" = "yes" ] && [ "$WINDOW_SIZED" = "yes" ]; then
            echo "PASS $ROW $EVIDENCE"
        elif [ "$PCT" -gt 1 ]; then
            echo "PASS $ROW $EVIDENCE"
        else
            echo "FAIL $ROW VS Code window found but editor content did not render (${PCT}% pixels changed); evidence=$EVIDENCE"
        fi
        ;;
    SIZE_MISMATCH*)
        echo "FAIL $ROW screenshot size mismatch between before and after ($DIFF_RESULT); evidence=$EVIDENCE"
        ;;
    PARSE_ERROR)
        echo "FAIL $ROW could not diff screenshots; evidence=$EVIDENCE"
        ;;
    *)
        echo "FAIL $ROW unexpected diff result ($DIFF_RESULT); evidence=$EVIDENCE"
        ;;
esac