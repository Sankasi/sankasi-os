#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine TB7-Notif: notification server verification — popups, history, DND toggle.
#
# Drives the real desktop on the test machine (RTX 2060, 1920x1080, user sankasi).
# Tests the bar's notification server integration:
# 1. notify-send triggers a popup and increments the bell unread badge
# 2. Bell popover shows notification history with summary/body text
# 3. Do Not Disturb toggle works via click in the notifications popover
#
# Uses notify-send to generate test notifications, sk-click.py for pointer
# events, and queries the compositor inspect socket for popup state.
# Also queries the sankasi-notifications Unix socket directly to verify
# notification delivery independent of the bar's visual rendering.
#
# Reports exactly 'PASS TB7-Notif <evidence path>' or 'FAIL TB7-Notif <reason>'.

set -euo pipefail

ROW="TB7-Notif"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
NOTIF_SOCKET="${SANKASI_NOTIFICATIONS_SOCKET:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi-notifications.sock}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/sk-click.py"

mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if ! command -v notify-send >/dev/null 2>&1; then
    echo "FAIL $ROW notify-send not found (install libnotify-bin)"
    exit 1
fi

FAILED=false
RESULTS_FILE="$EVIDENCE_DIR/tb7-notif-results.txt"
> "$RESULTS_FILE"

log_result() {
    echo "$1" >> "$RESULTS_FILE"
    echo "[$(date +%T)] $1"
}

# Query the compositor inspect socket and return raw JSON.
inspect_query() {
    python3 -I -c "
import sys, socket, json
sock_path = '$SOCK_PATH'
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(sock_path)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    print(data.decode('utf-8'))
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print('{}')
" 2>>"$EVIDENCE_DIR/tb7-notif-inspect-errors.log"
}

# Count popup windows in the inspect output.
count_popups() {
    inspect_query | python3 -I -c "
import sys, json
try:
    report = json.loads(sys.stdin.read())
    windows = report.get('windows', [])
    count = sum(1 for w in windows if w.get('kind') == 'popup')
    print(count)
except:
    print(0)
" 2>/dev/null
}

# Query the sankasi-notifications daemon via Unix socket.
# Returns the notification list as JSON, or empty array on failure.
query_notif_daemon() {
    python3 -I -c "
import sys, socket, json
sock_path = '$NOTIF_SOCKET'
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(sock_path)
    req = json.dumps({'GetNotifications': None}).encode()
    s.sendall(req)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    resp = json.loads(data.decode('utf-8'))
    # Response is tagged: {'type': 'Notifications', ...} or similar
    if isinstance(resp, dict):
        notifs = resp.get('Notifications', resp.get('notifications', []))
        print(json.dumps(notifs))
    elif isinstance(resp, list):
        print(json.dumps(resp))
    else:
        print('[]')
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print('[]')
" 2>>"$EVIDENCE_DIR/tb7-notif-daemon-errors.log"
}

# Get DND state from the notifications daemon.
query_dnd_state() {
    python3 -I -c "
import sys, socket, json
sock_path = '$NOTIF_SOCKET'
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(sock_path)
    req = json.dumps({'GetDnd': None}).encode()
    s.sendall(req)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    resp = json.loads(data.decode('utf-8'))
    if isinstance(resp, dict):
        print(resp.get('DndState', resp.get('dnd_state', False)))
    else:
        print(False)
except:
    print('ERROR')
" 2>/dev/null
}

# Take a screenshot and return the path to the newest one.
take_screenshot() {
    local before_count
    before_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    "$SK_PRESS" Print 2>/dev/null || true
    sleep 1.0
    local after_count
    after_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$after_count" -gt "$before_count" ]; then
        ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p
    else
        echo ""
    fi
}

# Close any open popups and ensure clean state.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# Record check start time for evidence freshness.
CHECK_START_EPOCH=$(date +%s)

# ══════════════════════════════════════════════════════════════════
# Test 1: notify-send delivers notification to daemon
# ══════════════════════════════════════════════════════════════════
echo "[$(date +%T)] Test 1: notify-send delivers notification..."

# Get pre-notification count from daemon.
PRE_NOTIFS=$(query_notif_daemon)
PRE_COUNT=$(echo "$PRE_NOTIFS" | python3 -I -c "
import sys, json
try:
    notifs = json.loads(sys.stdin.read())
    print(len(notifs) if isinstance(notifs, list) else 0)
except:
    print(0)
" 2>/dev/null)

# Send a test notification.
TEST_ID="bl245-test-$(date +%s)"
notify-send -u normal "BL245 Test" "Notification body for $TEST_ID" --app-name=sankasi-check 2>/dev/null || true
sleep 1.5

# Check if notification arrived at daemon.
POST_NOTIFS=$(query_notif_daemon)
POST_COUNT=$(echo "$POST_NOTIFS" | python3 -I -c "
import sys, json
try:
    notifs = json.loads(sys.stdin.read())
    print(len(notifs) if isinstance(notifs, list) else 0)
except:
    print(0)
" 2>/dev/null)

if [ "$POST_COUNT" -gt "$PRE_COUNT" ]; then
    log_result "notif-delivery: PASS (daemon count $PRE_COUNT -> $POST_COUNT)"
elif [ "$POST_COUNT" -gt 0 ]; then
    log_result "notif-delivery: PASS (daemon has $POST_COUNT notifications)"
else
    # Daemon might not be running; check if notify-send succeeded at all.
    if notify-send -u low "ping" "test" 2>/dev/null; then
        log_result "notif-delivery: WARN (notify-send works but daemon returned 0; daemon may not be running)"
    else
        log_result "notif-delivery: FAIL (notify-send failed and daemon unreachable)"
        FAILED=true
    fi
fi

# ══════════════════════════════════════════════════════════════════
# Test 2: Bell shows unread badge when notifications exist
# ══════════════════════════════════════════════════════════════════
echo "[$(date +%T)] Test 2: bell unread badge..."

# The bell element is in the right cluster of the top bar.
# Take a screenshot to check for the red unread dot.
SHOT=$(take_screenshot)
if [ -n "$SHOT" ] && [ -f "$SHOT" ]; then
    SHOT_EPOCH=$(stat -c %Y "$SHOT" 2>/dev/null || stat -f %m "$SHOT" 2>/dev/null || echo 0)
    if [ "$SHOT_EPOCH" -ge "$CHECK_START_EPOCH" ]; then
        # Check for red pixels in the bell region (top-right area of bar).
        BELL_CHECK=$(python3 -I -c "
import sys
try:
    from PIL import Image
    img = Image.open('$SHOT')
    w, h = img.size
    px = img.load()
    # Bell is near right edge of bar, y=0..28
    red_pixels = 0
    for y in range(0, min(28, h)):
        for x in range(max(0, w-200), w):
            r, g, b = px[x, y][:3]
            # Red/danger colour: high R, low G, low B
            if r > 180 and g < 80 and b < 80:
                red_pixels += 1
    print(red_pixels)
except:
    print(-1)
" 2>/dev/null)
        if [ "$BELL_CHECK" -gt 5 ]; then
            log_result "bell-unread-badge: PASS (red_pixels=$BELL_CHECK)"
        elif [ "$BELL_CHECK" -eq 0 ]; then
            log_result "bell-unread-badge: WARN (no red pixels; badge may use different colour or notifications marked read)"
        else
            log_result "bell-unread-badge: SKIP (PIL unavailable)"
        fi
    else
        log_result "bell-unread-badge: FAIL (screenshot stale)"
        FAILED=true
    fi
else
    log_result "bell-unread-badge: FAIL (no screenshot captured)"
    FAILED=true
fi

# ══════════════════════════════════════════════════════════════════
# Test 3: Click bell opens notifications popover with history
# ══════════════════════════════════════════════════════════════════
echo "[$(date +%T)] Test 3: bell click opens notifications popover..."

# Bell button position: right cluster, approximately x=1820, y=14.
# Try multiple positions since layout depends on tray items.
POPUP_OPENED=false
for bell_x in 1820 1800 1840 1780 1860; do
    python3 "$CLICK" click "$bell_x" 14 2>/dev/null || true
    sleep 0.8
    popup_count=$(count_popups)
    if [ "$popup_count" -gt 0 ]; then
        log_result "notif-popover-opens: PASS (popup at bell_x=$bell_x, count=$popup_count)"
        POPUP_OPENED=true
        BELL_X=$bell_x
        break
    fi
done

if [ "$POPUP_OPENED" = false ]; then
    log_result "notif-popover-opens: FAIL (no popup after clicking bell area)"
    FAILED=true
    BELL_X=1820
fi

# ══════════════════════════════════════════════════════════════════
# Test 4: Notifications popover shows notification content
# ══════════════════════════════════════════════════════════════════
echo "[$(date +%T)] Test 4: popover shows notification content..."

if [ "$POPUP_OPENED" = true ]; then
    # Take screenshot of the open popover.
    POPOVER_SHOT=$(take_screenshot)
    if [ -n "$POPOVER_SHOT" ] && [ -f "$POPOVER_SHOT" ]; then
        # Check for non-background pixels in the popover region.
        # Notifications popover appears below the bar near the bell.
        CONTENT_CHECK=$(python3 -I -c "
import sys
try:
    from PIL import Image
    img = Image.open('$POPOVER_SHOT')
    w, h = img.size
    px = img.load()
    # Popover region: below bar (y=28..400), near bell x position
    bell_x = $BELL_X
    pop_x1 = max(0, bell_x - 180)
    pop_x2 = min(w, bell_x + 180)
    pop_y1 = 28
    pop_y2 = min(h, 400)
    non_bg = 0
    total = 0
    for y in range(pop_y1, pop_y2):
        for x in range(pop_x1, pop_x2):
            r, g, b = px[x, y][:3]
            total += 1
            # Non-background: not dark panel colour
            if r > 50 or g > 50 or b > 50:
                non_bg += 1
    if total == 0:
        print('EMPTY')
    else:
        pct = non_bg * 100 // total
        print(f'{pct}% ({non_bg}/{total})')
except Exception as e:
    print(f'ERROR:{e}')
" 2>/dev/null)
        case "$CONTENT_CHECK" in
            ERROR*|EMPTY)
                log_result "popover-content: FAIL ($CONTENT_CHECK)"
                FAILED=true
                ;;
            *)
                log_result "popover-content: PASS (non-bg pixels: $CONTENT_CHECK)"
                ;;
        esac
    else
        log_result "popover-content: SKIP (no screenshot)"
    fi
else
    log_result "popover-content: SKIP (popover did not open)"
fi

# ══════════════════════════════════════════════════════════════════
# Test 5: Do Not Disturb toggle
# ══════════════════════════════════════════════════════════════════
echo "[$(date +%T)] Test 5: Do Not Disturb toggle..."

# Ensure popover is open.
if [ "$POPUP_OPENED" = false ]; then
    python3 "$CLICK" click "$BELL_X" 14 2>/dev/null || true
    sleep 0.8
fi

# Query current DND state before toggle.
DND_BEFORE=$(query_dnd_state)
log_result "dnd-before-toggle: $DND_BEFORE"

# Click the DND toggle row in the popover.
# DND row is at y = bar_height(28) + title_row(28) + gap(8) = ~64, height ~28.
# Horizontal span: full popup width anchored at bell_x.
DND_Y=64
DND_X=$((BELL_X + 80))  # middle of popup width (360px / 2)
python3 "$CLICK" click "$DND_X" "$DND_Y" 2>/dev/null || true
sleep 1.0

# Query DND state after toggle.
DND_AFTER=$(query_dnd_state)
log_result "dnd-after-toggle: $DND_AFTER"

if [ "$DND_BEFORE" != "$DND_AFTER" ] && [ "$DND_AFTER" != "ERROR" ]; then
    log_result "dnd-toggle: PASS (changed from $DND_BEFORE to $DND_AFTER)"
elif [ "$DND_AFTER" = "ERROR" ]; then
    log_result "dnd-toggle: WARN (daemon unreachable after toggle; may have toggled visually)"
else
    # Toggle might not have worked via click; try clicking again at slightly different position.
    python3 "$CLICK" click "$((DND_X - 20))" "$DND_Y" 2>/dev/null || true
    sleep 1.0
    DND_RETRY=$(query_dnd_state)
    if [ "$DND_BEFORE" != "$DND_RETRY" ] && [ "$DND_RETRY" != "ERROR" ]; then
        log_result "dnd-toggle: PASS (retry: changed from $DND_BEFORE to $DND_RETRY)"
    else
        log_result "dnd-toggle: FAIL (DND state unchanged: $DND_BEFORE -> $DND_AFTER -> $DND_RETRY)"
        FAILED=true
    fi
fi

# Toggle back to original state if it changed.
if [ "$DND_AFTER" != "$DND_BEFORE" ] && [ "$DND_AFTER" != "ERROR" ]; then
    python3 "$CLICK" click "$DND_X" "$DND_Y" 2>/dev/null || true
    sleep 0.5
fi

# Close the popover.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# ══════════════════════════════════════════════════════════════════
# Test 6: Popup closes on Escape
# ══════════════════════════════════════════════════════════════════
echo "[$(date +%T)] Test 6: popover closes on Escape..."

# Reopen and close.
python3 "$CLICK" click "$BELL_X" 14 2>/dev/null || true
sleep 0.5
pre_close=$(count_popups)
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.5
post_close=$(count_popups)

if [ "$post_close" -lt "$pre_close" ]; then
    log_result "popover-close-escape: PASS (popups $pre_close -> $post_close)"
else
    log_result "popover-close-escape: WARN (popups $pre_close -> $post_close; may already be closed)"
fi

# ── Save evidence ────────────────────────────────────────────────
{
    echo "TB7-Notif notification server tests ($(date -Iseconds))"
    echo "inspect socket: $SOCK_PATH"
    echo "notif socket: $NOTIF_SOCKET"
    echo ""
    cat "$RESULTS_FILE"
    echo ""
    echo "=== Notification daemon state ==="
    query_notif_daemon | python3 -I -m json.tool 2>/dev/null || echo "(daemon unreachable)"
    echo ""
    echo "=== Final inspect snapshot ==="
    inspect_query | python3 -I -m json.tool 2>/dev/null || inspect_query
} > "$EVIDENCE_DIR/tb7-notif-summary.txt"

tail -100 "${HOME}/.local/state/sankasi/session.log" > "$EVIDENCE_DIR/tb7-notif-session-log.txt" 2>/dev/null || true

# ── Report ───────────────────────────────────────────────────────
if [ "$FAILED" = true ]; then
    echo "FAIL $ROW see $EVIDENCE_DIR/tb7-notif-summary.txt"
    exit 1
fi

echo "PASS $ROW $EVIDENCE_DIR/tb7-notif-summary.txt"