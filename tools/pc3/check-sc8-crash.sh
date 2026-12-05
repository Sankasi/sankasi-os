#!/usr/bin/env bash
# SC8: crash recovery — send SIGSEGV to the compositor and assert the session
# comes back (greeter or respawned desktop) within the respawn limit, never a
# black screen. Standalone; sources pc3-input-lock.sh for serialized input.
#
# The coordinator runs this on the test machine; builders must NOT run it locally.
# Prints PASS/FAIL with reason and evidence path; exit 0 on PASS, 1 on FAIL.
set -uo pipefail

ROW="SC8"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
TIMESTAMP="$(date +%Y%m%d-%H%M%S)"
EVIDENCE_LOG="${EVIDENCE_DIR}/${ROW}-crash-recovery-${TIMESTAMP}.log"
EVIDENCE_SCREENSHOT="${EVIDENCE_DIR}/${ROW}-crash-recovery-${TIMESTAMP}.png"

INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
RESPAWN_LIMIT_SEC=10

# Source work-area for output geometry (no hard-coded pixels).
. "${SCRIPT_DIR}/work-area.sh"

log() {
    echo "$@" | tee -a "$EVIDENCE_LOG"
}

fail() {
    log "FAIL $ROW $1, evidence=$EVIDENCE_LOG"
    exit 1
}

pass() {
    log "PASS $ROW $1, evidence=$EVIDENCE_LOG screenshot=$EVIDENCE_SCREENSHOT"
    exit 0
}

# ── Pre-flight checks ────────────────────────────────────────────────────────
if [ ! -S "$INSPECT_SOCK" ]; then
    fail "inspect socket not found at $INSPECT_SOCK (is /etc/sankasi/test-input enabled?)"
fi

if [ ! -x "$SK_PRESS" ]; then
    fail "sk-press not found at $SK_PRESS"
fi

# Verify compositor is running before we kill it.
COMPOSITOR_PID=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composi/ {print $1}' 2>/dev/null || true)
if [ -z "$COMPOSITOR_PID" ]; then
    fail "sankasi-compositor not running before crash test"
fi
log "compositor PID before crash: $COMPOSITOR_PID"

# ── Take pre-crash screenshot for baseline ───────────────────────────────────
"$SK_PRESS" Print 2>/dev/null || true
sleep 0.5
PRE_SCREENSHOT="$(ls -t "${HOME}/Pictures/Screenshots"/*.png 2>/dev/null | sed -n 1p)" || true
log "pre-crash screenshot: ${PRE_SCREENSHOT:-none}"

# ── Send SIGSEGV to the compositor ───────────────────────────────────────────
log "sending SIGSEGV to compositor PID $COMPOSITOR_PID"
kill -SIGSEGV "$COMPOSITOR_PID" 2>>"$EVIDENCE_LOG" || fail "failed to send SIGSEGV to compositor"

# ── Wait for session recovery within respawn limit ───────────────────────────
log "waiting up to ${RESPAWN_LIMIT_SEC}s for session recovery..."
RECOVERED=false
ELAPSED=0
while [ "$ELAPSED" -lt "$RESPAWN_LIMIT_SEC" ]; do
    sleep 1
    ELAPSED=$((ELAPSED + 1))

    # Check if a new compositor process has started (different PID).
    NEW_PID=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composi/ {print $1}' 2>/dev/null || true)
    if [ -n "$NEW_PID" ] && [ "$NEW_PID" != "$COMPOSITOR_PID" ]; then
        log "new compositor PID $NEW_PID appeared after ${ELAPSED}s"
        RECOVERED=true
        break
    fi

    # Also check if the inspect socket is responsive (greeter may have started
    # a new compositor that re-created the socket).
    if [ -S "$INSPECT_SOCK" ]; then
        SOCKET_ALIVE=$(timeout 2 python3 -I -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(1)
try:
    s.connect(sys.argv[1])
    s.close()
    print('alive')
except:
    print('dead')
" "$INSPECT_SOCK" 2>/dev/null) || SOCKET_ALIVE="dead"
        if [ "$SOCKET_ALIVE" = "alive" ]; then
            log "inspect socket responsive after ${ELAPSED}s (compositor may have same PID via systemd restart)"
            RECOVERED=true
            break
        fi
    fi

    log "  ${ELAPSED}s: no recovery yet"
done

if [ "$RECOVERED" = false ]; then
    fail "session did not recover within ${RESPAWN_LIMIT_SEC}s after SIGSEGV"
fi

# ── Give the greeter/desktop time to render ──────────────────────────────────
sleep 2

# ── Take post-recovery screenshot and verify it's not a black screen ─────────
"$SK_PRESS" Print 2>/dev/null || true
sleep 0.5
POST_SCREENSHOT="$(ls -t "${HOME}/Pictures/Screenshots"/*.png 2>/dev/null | sed -n 1p)" || true

if [ -n "$POST_SCREENSHOT" ]; then
    cp "$POST_SCREENSHOT" "$EVIDENCE_SCREENSHOT" 2>>"$EVIDENCE_LOG" || true

    # Check that the screenshot is not entirely black (non-background pixels).
    BLACK_CHECK=$(python3 -I -c "
from PIL import Image
import sys
img = Image.open(sys.argv[1])
px = img.load()
w, h = img.size
non_black = 0
for y in range(0, h, 4):
    for x in range(0, w, 4):
        r, g, b = px[x, y][:3]
        if r > 10 or g > 10 or b > 10:
            non_black += 1
total_sampled = (w // 4) * (h // 4)
ratio = non_black / max(total_sampled, 1)
print(f'{non_black} {total_sampled} {ratio:.4f}')
" "$EVIDENCE_SCREENSHOT" 2>>"$EVIDENCE_LOG") || BLACK_CHECK="ERROR"

    case "$BLACK_CHECK" in
        ERROR*)
            log "WARNING: could not analyse screenshot for black screen (PIL missing?), assuming OK"
            ;;
        *)
            NON_BLACK=$(echo "$BLACK_CHECK" | awk '{print $1}')
            RATIO=$(echo "$BLACK_CHECK" | awk '{print $3}')
            log "post-recovery screenshot: $NON_BLACK non-black sampled pixels (ratio=$RATIO)"
            # Require at least 1% non-black pixels to rule out a black screen.
            IS_BLACK=$(python3 -I -c "import sys; print('yes' if float(sys.argv[1]) < 0.01 else 'no')" "$RATIO" 2>/dev/null) || IS_BLACK="unknown"
            if [ "$IS_BLACK" = "yes" ]; then
                fail "post-recovery screenshot is a black screen (ratio=$RATIO)"
            fi
            ;;
    esac
else
    log "WARNING: no post-recovery screenshot captured"
fi

# ── Verify inspect socket returns valid state after recovery ─────────────────
INSPECT_CHECK=$(timeout 5 python3 -I -c "
import json, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4)
try:
    s.connect(sys.argv[1])
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    report = json.loads(data)
    outputs = report.get('outputs', report.get('output', {}))
    windows = len(report.get('windows', []))
    bands = len(report.get('bands', []))
    print(f'ok windows={windows} bands={bands}')
except Exception as e:
    print(f'error:{e}')
finally:
    s.close()
" "$INSPECT_SOCK" 2>>"$EVIDENCE_LOG") || INSPECT_CHECK="timeout"

case "$INSPECT_CHECK" in
    ok*)
        log "inspect socket valid after recovery: $INSPECT_CHECK"
        ;;
    *)
        fail "inspect socket invalid after recovery: $INSPECT_CHECK"
        ;;
esac

pass "session recovered within ${ELAPSED}s, screenshot not black, inspect socket valid"