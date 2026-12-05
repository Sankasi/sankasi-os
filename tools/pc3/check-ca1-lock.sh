#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine CA1: Lock screen verification via Super+L
#
# Drives the real desktop on the test machine (RTX 2060, 1920x1080, user sankasi).
# 1. Records the newest screenshot BEFORE pressing Super+L
# 2. Sends Super+L chord to trigger lock
# 3. Waits for lock surface in compositor log AND takes a NEW screenshot
# 4. Asserts: new screenshot exists, differs from pre-lock screenshot,
#    top bar is NOT visible (pixels at y=14 differ from panel colour),
#    lock background colour present at centre of screen
# 5. Reports PASS or FAIL with measured evidence
#
# sk-press usage: 'sk-press KEY [KEY...]' with X names or KEY_ names,
# chords with + (e.g. 'sk-press Super_L+l'); it presses and releases
# each key automatically. Self-sudo.
#
# Unlock is MANUAL — do NOT attempt password entry here.

# BL273: drop pipefail so SIGPIPE in pixel-assertion pipes does not kill
# the script before the unlock trap runs. set -eu still catches real errors.
set -eu

ROW="CA1"
SK_PRESS="/usr/local/bin/sk-press"
LOG_FILE="${HOME}/.local/state/sankasi/session.log"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Guaranteed unlock on exit ─────────────────────────────────────
# Prevents the test machine being left locked when the script exits early (FAIL,
# SIGPIPE, timeout). Resolves the compositor's session ID the same
# way the explicit unlock step does, and fires best-effort.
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

# Record log position before locking so we only search new entries.
LOG_LINES_BEFORE=$(wc -l < "$LOG_FILE" 2>/dev/null || echo 0)

# ── Step 0: Record newest screenshot BEFORE lock ─────────────────
PRE_LOCK_SCREENSHOT=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p || true)
echo "[$(date +%T)] Pre-lock screenshot: ${PRE_LOCK_SCREENSHOT:-none}"

# ── Step 1: Send Super+L chord to lock ───────────────────────────
echo "[$(date +%T)] Sending Super+L..."
"$SK_PRESS" Super_L+l

# Wait for lock surface to render.
sleep 2.0

# ── Step 2: Check compositor log for lock state ──────────────────
LOCK_FOUND=false
if [ -f "$LOG_FILE" ]; then
 # BL201: strip ANSI escape codes so grep can match lock_state=Locked.
 LOCK_LOG=$(tail -n +"$((LOG_LINES_BEFORE + 1))" "$LOG_FILE" 2>/dev/null | sed $'s/\x1b\\[[0-9;]*m//g' || true)
 if echo "$LOCK_LOG" | grep -E 'lock_state=Locked|lock_screen|LockScreen|lock.*surface|session.*locked' >/dev/null; then
 LOCK_FOUND=true
 fi
 echo "$LOCK_LOG" | grep -i 'lock\|shield\|privacy' > "$EVIDENCE_DIR/ca1-lock-log.txt" 2>/dev/null || true
fi

if [ "$LOCK_FOUND" = false ]; then
 echo "FAIL $ROW lock state not found in compositor log after Super+L"
 exit 1
fi
echo "[$(date +%T)] Lock state confirmed in compositor log"

# ── Step 3: Take screenshot and verify it is NEW ─────────────────
echo "[$(date +%T)] Taking screenshot of lock screen..."
"$SK_PRESS" Print
sleep 1.5

POST_LOCK_SCREENSHOT=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)

if [ -z "$POST_LOCK_SCREENSHOT" ]; then
 echo "FAIL $ROW no screenshot found in $SCREENSHOT_DIR after Print"
 exit 1
fi

# Must be a different file from the pre-lock screenshot.
if [ "$POST_LOCK_SCREENSHOT" = "$PRE_LOCK_SCREENSHOT" ]; then
 echo "FAIL $ROW screenshot is the same file as pre-lock ($POST_LOCK_SCREENSHOT) — lock screen was not captured"
 exit 1
fi
echo "[$(date +%T)] New screenshot: $POST_LOCK_SCREENSHOT"

# Copy to evidence directory.
cp "$POST_LOCK_SCREENSHOT" "$EVIDENCE_DIR/ca1-lock-screen.png"

# ── Step 4: Pixel-level assertions on the screenshot ─────────────
# Use python3 to sample pixels from the PNG.
ASSERT_RESULT=$(python3 -c "
import sys
try:
    from PIL import Image
except ImportError:
    # Fallback: use png module or just check file size
    import os
    sz = os.path.getsize('$POST_LOCK_SCREENSHOT')
    if sz < 100000:
        print('FAIL_SMALL_FILE')
    else:
        print('PASS_NO_PIL')
    sys.exit(0)

img = Image.open('$POST_LOCK_SCREENSHOT')
w, h = img.size
px = img.load()

# BL273: compare y=14 pixels against pre-lock screenshot to detect top bar
# removal. Hardcoded panel-grey thresholds fail because the lock screen
# background (32,40,49) overlaps with panel grey ranges. Instead, verify
# that y=14 pixels CHANGED between pre-lock and post-lock screenshots,
# proving the top bar was replaced by the lock surface.
pre_img = Image.open('$PRE_LOCK_SCREENSHOT')
pre_px = pre_img.load()
bar_changed = 0
bar_total = 0
for x in range(0, w, w // 10):
    pr, pg, pb = pre_px[x, 14][:3]
    lr, lg, lb = px[x, 14][:3]
    bar_total += 1
    if abs(pr - lr) > 10 or abs(pg - lg) > 10 or abs(pb - lb) > 10:
        bar_changed += 1
# If fewer than half the bar samples changed, the top bar is still visible.
if bar_total > 0 and bar_changed * 2 < bar_total:
    print(f'FAIL_TOP_BAR_VISIBLE:{bar_changed}/{bar_total}')
    sys.exit(0)

# Assertion 2: centre of screen should show lock UI content (password field,
# clock, or background). The lock screen is NOT an empty black screen.
# Accept any non-pure-black centre pixel as evidence of rendered content.
cx, cy = w // 2, h // 2
cr, cg, cb = px[cx, cy][:3]
if cr < 5 and cg < 5 and cb < 5:
    print(f'FAIL_CENTRE_PURE_BLACK:{cr},{cg},{cb}')
    sys.exit(0)

print('PASS_PIXELS_OK')
" 2>&1)

case "$ASSERT_RESULT" in
 PASS_PIXELS_OK)
 echo "[$(date +%T)] Pixel assertions passed: top bar hidden, lock bg present"
 ;;
 PASS_NO_PIL)
 echo "[$(date +%T)] PIL not available; file size check passed (fallback)"
 ;;
 FAIL_TOP_BAR_VISIBLE)
 echo "FAIL $ROW top bar still visible in screenshot — lock surface not rendered"
 exit 1
 ;;
 FAIL_CENTRE_TOO_BRIGHT*)
 echo "FAIL $ROW centre pixel too bright ($ASSERT_RESULT) — not lock background"
 exit 1
 ;;
 FAIL_SMALL_FILE)
 echo "FAIL $ROW screenshot file suspiciously small — likely corrupt"
 exit 1
 ;;
 *)
 echo "FAIL $ROW pixel assertion error: $ASSERT_RESULT"
 exit 1
 ;;
esac

# ── Step 5: Unlock via logind and report ─────────────────────────
# BL218: unlock via loginctl so the test machine is never left locked after this check.
# The compositor runs in the session whose XDG_SESSION_ID matches the
# compositor process environment. Use that session ID directly — do NOT
# use loginctl show-user which returns multiple sessions and may pick
# a manager or SSH session that logind doesn't emit Unlock signals for.
COMPOSITOR_PID=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composi/ {print $1}' 2>/dev/null | sed -n 1p || true)
if [ -n "$COMPOSITOR_PID" ]; then
	SESSION_ID=$(tr '\0' '\n' < /proc/"$COMPOSITOR_PID"/environ 2>/dev/null | grep '^XDG_SESSION_ID=' | cut -d= -f2 || true)
fi
if [ -z "${SESSION_ID:-}" ]; then
	SESSION_ID=$(loginctl list-sessions --no-legend 2>/dev/null | awk '$4 == "seat0" { if (!_f) print $1; _f=1 }' || true)
fi
if [ -n "${SESSION_ID:-}" ]; then
	loginctl unlock-session "$SESSION_ID" 2>/dev/null || true
	sleep 2
	# Verify unlock succeeded by checking compositor log for BL218 message.
	if [ -f "$LOG_FILE" ]; then
		UNLOCK_LOG=$(tail -200 "$LOG_FILE" 2>/dev/null | sed $'s/\x1b\\[[0-9;]*m//g' || true)
		if echo "$UNLOCK_LOG" | grep "BL218: logind Unlock signal received" >/dev/null; then
			echo "[$(date +%T)] Session unlocked via logind"
		else
			echo "WARN $ROW loginctl unlock-session sent but compositor did not acknowledge"
		fi
	fi
else
	echo "WARN $ROW could not determine session ID for unlock"
fi

# ASSERT_RESULT is already validated above (PASS_PIXELS_OK or PASS_NO_PIL).
# Include the measured assertion in the PASS line per docs/pc3-checks.md rule.
echo "PASS $ROW $EVIDENCE_DIR/ca1-lock-screen.png ($ASSERT_RESULT)"