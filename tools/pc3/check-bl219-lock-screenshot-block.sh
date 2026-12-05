#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL219: Print key does not capture screenshot while screen is locked.
#
# The compositor must block frame capture on the lock surface so that
# pressing Print while locked does NOT produce a new screenshot file.
# This prevents leaking desktop content through screenshots taken
# accidentally or maliciously while the session is locked.
#
# Test procedure:
# 1. Record the newest screenshot BEFORE locking
# 2. Lock the session via Super+L
# 3. Wait for lock surface to render (compositor log confirmation)
# 4. Press Print while locked
# 5. Wait up to 5 s and verify NO new screenshot appeared
# 6. Unlock the session
# 7. PASS only if no new screenshot was created while locked
#
# Per CHECK-RULES.md rule 15: pc3-input-lock.sh unlocks seat0 first.
# We set PC3_KEEP_LOCK=1 is NOT needed here because we lock explicitly.
# Per rule 13: PASS requires proof — we prove the absence of a new file.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl219-lock-screenshot-block <evidence_path>
# or: FAIL bl219-lock-screenshot-block <reason>

set -eu

ROW="bl219-lock-screenshot-block"
SK_PRESS="/usr/local/bin/sk-press"
LOG_FILE="${HOME}/.local/state/sankasi/session.log"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Guaranteed unlock on exit ─────────────────────────────────────
_unlock_session() {
    local pid sid
    pid=$(pgrep -f sankasi-compositor 2>/dev/null | sed -n 1p || true)
    if [ -n "$pid" ]; then
        sid=$(tr '\0' '\n' < /proc/"$pid"/environ 2>/dev/null \
              | grep '^XDG_SESSION_ID=' | cut -d= -f2 || true)
    fi
    if [ -z "${sid:-}" ]; then
        sid=$(loginctl list-sessions --no-legend 2>/dev/null \
              | awk '$4 == "seat0" { if (!_f) print $1; _f=1 }' || true)
    fi
    if [ -n "${sid:-}" ]; then
        loginctl unlock-session "$sid" 2>/dev/null || true
    fi
}
trap _unlock_session EXIT

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -d "$SCREENSHOT_DIR" ]; then
    mkdir -p "$SCREENSHOT_DIR"
fi

# Record log position before locking so we only search new entries.
LOG_LINES_BEFORE=$(wc -l < "$LOG_FILE" 2>/dev/null || echo 0)

# ── Step 1: Record newest screenshot BEFORE lock ─────────────────
PRE_LOCK_SCREENSHOT=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p || true)
PRE_LOCK_COUNT=$(ls "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l || echo 0)
echo "[$(date +%T)] Pre-lock screenshot count: $PRE_LOCK_COUNT"
echo "[$(date +%T)] Pre-lock newest: ${PRE_LOCK_SCREENSHOT:-none}"

# ── Step 2: Lock the session via Super+L ─────────────────────────
echo "[$(date +%T)] Sending Super+L to lock..."
"$SK_PRESS" Super_L+l

# Wait for lock surface to render.
sleep 2.0

# ── Step 3: Verify lock state in compositor log ──────────────────
LOCK_FOUND=false
if [ -f "$LOG_FILE" ]; then
    LOCK_LOG=$(tail -n +"$((LOG_LINES_BEFORE + 1))" "$LOG_FILE" 2>/dev/null | sed $'s/\x1b\\[[0-9;]*m//g' || true)
    if echo "$LOCK_LOG" | grep -E 'lock_state=Locked|lock_screen|LockScreen|lock.*surface|session.*locked' >/dev/null; then
        LOCK_FOUND=true
    fi
fi

if [ "$LOCK_FOUND" = false ]; then
    echo "FAIL $ROW lock state not confirmed in compositor log after Super+L"
    exit 1
fi
echo "[$(date +%T)] Lock state confirmed in compositor log"

# ── Step 4: Press Print while locked ─────────────────────────────
echo "[$(date +%T)] Pressing Print while locked..."
"$SK_PRESS" Print

# ── Step 5: Poll for new screenshot up to 5 s ────────────────────
# Per CHECK-RULES.md rule 4: poll instead of fixed sleep.
NEW_SCREENSHOT_FOUND=false
POLL_END=$((SECONDS + 5))
while [ "$SECONDS" -lt "$POLL_END" ]; do
    POST_COUNT=$(ls "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l || echo 0)
    if [ "$POST_COUNT" -gt "$PRE_LOCK_COUNT" ]; then
        NEW_SCREENSHOT_FOUND=true
        break
    fi
    sleep 0.5
done

POST_LOCK_SCREENSHOT=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p || true)
POST_LOCK_COUNT=$(ls "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l || echo 0)

# ── Step 6: Write evidence ───────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl219-lock-screenshot-block-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "=== BL219: Lock Screenshot Block ==="
    echo "Date: $(date -Iseconds)"
    echo ""
    echo "--- Pre-lock State ---"
    echo "Screenshot count: $PRE_LOCK_COUNT"
    echo "Newest: ${PRE_LOCK_SCREENSHOT:-none}"
    echo ""
    echo "--- Lock Verification ---"
    echo "Lock confirmed in compositor log: $LOCK_FOUND"
    echo ""
    echo "--- Post-Print State ---"
    echo "Screenshot count: $POST_LOCK_COUNT"
    echo "Newest: ${POST_LOCK_SCREENSHOT:-none}"
    echo "New screenshot created while locked: $NEW_SCREENSHOT_FOUND"
    echo ""
    if [ "$NEW_SCREENSHOT_FOUND" = true ] && [ -n "$POST_LOCK_SCREENSHOT" ] && [ "$POST_LOCK_SCREENSHOT" != "$PRE_LOCK_SCREENSHOT" ]; then
        echo "LEAKED SCREENSHOT: $POST_LOCK_SCREENSHOT"
        cp "$POST_LOCK_SCREENSHOT" "$EVIDENCE_DIR/bl219-leaked-screenshot.png" 2>/dev/null || true
    fi
} > "$EVIDENCE" 2>&1

# ── Step 7: Result ───────────────────────────────────────────────
# PASS only when NO new screenshot was created while locked.
# This proves the compositor blocked frame capture on the lock surface.
if [ "$NEW_SCREENSHOT_FOUND" = true ]; then
    echo "FAIL $ROW screenshot captured while locked ($POST_LOCK_SCREENSHOT) — compositor did not block capture (evidence: $EVIDENCE)"
    exit 1
fi

echo "PASS $ROW $EVIDENCE (no screenshot created while locked; pre=$PRE_LOCK_COUNT post=$POST_LOCK_COUNT)"
exit 0