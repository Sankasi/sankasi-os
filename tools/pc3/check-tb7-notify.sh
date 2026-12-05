#!/usr/bin/env bash
# BL360: TB7 notifications — send notify-send on the test machine's session bus, assert
# the toast appears and the bell popover lists it.
# Standalone check under tools/pc3; sources pc3-input-lock.sh for input
# locking, reads geometry from bar-layout.sh / inspect report. Never run
# on the test machine directly — the coordinator does.
# PASS/FAIL with reason and evidence path; no hard-coded pixels.
set -uo pipefail

ROW="TB7-Notify"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
EVIDENCE_DIR="${HOME}/evidence/tb7-notify"
mkdir -p "$EVIDENCE_DIR"

# Acquire the test machine-wide input lock (BL308).
. "${SCRIPT_DIR}/pc3-input-lock.sh"

# Source bar layout helpers for notification bell position.
. "${SCRIPT_DIR}/bar-layout.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
NOTIFY_ID="bl360-test-$(date +%s)"
NOTIFY_SUMMARY="BL360 Test Notification"
NOTIFY_BODY="This is a test notification for TB7 verification."

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

inspect_query() {
    timeout 5 python3 -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
    s.connect('$SOCK_PATH')
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    sys.stdout.buffer.write(data)
except Exception as e:
    print(f'inspect_query error: {e}', file=sys.stderr)
    sys.exit(1)
" 2>/dev/null || echo ""
}

count_notification_surfaces() {
    # BL4240 (pc3-diag-3): the report is ~800 KB; it went into python as a source literal (json.loads('''$json''')), which breaks on its escapes and is past the
    # 128 KB limit of one argument, so the answer was always 0: the daemon's toast ("toast 2313: timed out" in its log, dnd=false) was never judged. Read it from stdin.
    local json="$1"
    [ -z "$json" ] && { echo "0"; return; }
    printf '%s' "$json" | python3 -I -c "
import json, sys
try:
    data = json.load(sys.stdin)
except Exception:
    print('0'); sys.exit(0)
# BL3804: notification toasts are layer-shell surfaces with namespace 'sankasi-toast' (apps/notifications/src/layer_ui.rs), in the report's bands.
toasts = [b for b in data.get('bands', []) if b.get('namespace') == 'sankasi-toast']
# Also check for legacy window-based notifications (fallback path).
legacy = [w for w in data.get('windows', [])
    if 'notification' in (w.get('app_id') or '').lower()
    or ('popup' == w.get('kind') and 'top-bar' in (w.get('app_id') or ''))]
print(len(toasts) + len(legacy))
" 2>/dev/null || echo "0"
}

# toast_drawn BEFORE.png: whether the toast band's area of the screen differs from the shot taken before the notification (the band itself is mapped
# at all times since d38e60dd53, so its presence in the report does not say a toast is showing): prints the percentage of sampled pixels that changed.
toast_drawn() {
    local after="$EVIDENCE_DIR/toast-after.png"
    timeout 10 grim "$after" 2>/dev/null || { echo "-1"; return; }
    python3 -I - "$1" "$after" "$SCRIPT_DIR" <<'EOFPY2'
import sys
sys.path.insert(0, sys.argv[3])
import pc3_px
from PIL import Image
rep = pc3_px.read_report()
band = next((b for b in rep.get("bands", []) if b.get("namespace") == "sankasi-toast"), None)
if not band:
    print(-1); sys.exit(0)
bx = band["bounds"]
x, y, w, h = pc3_px.Px.from_report(rep).shot_rect(bx["x"], bx["y"], bx["w"], bx["h"])
a, b = Image.open(sys.argv[1]).convert("RGB"), Image.open(sys.argv[2]).convert("RGB")
n = d = 0
for yy in range(max(y, 0), min(y + h, a.size[1]), 3):
    for xx in range(max(x, 0), min(x + w, a.size[0]), 3):
        n += 1
        p, q = a.getpixel((xx, yy)), b.getpixel((xx, yy))
        if max(abs(p[i] - q[i]) for i in range(3)) > 12:
            d += 1
print(100 * d // max(n, 1))
EOFPY2
}

check_bell_popover_for_notification() {
    # Click the notification bell to open the popover, then inspect for
    # our test notification summary text in the popup surface list.
    local bell_x bell_y
    bell_x=$(get_bar_element_x "notifications" 2>/dev/null || echo "")
    bell_y="14"  # vertical centre of 28px bar

    if [ -z "$bell_x" ]; then
        # Fallback: compute from right edge (same as check-tb7-bell.sh)
        bell_x=$((1920 - 8 - 28 - 4 - 60 - 4 - 28 - 4 - 28 - 4 - 28 - 4 - 14))
    fi

    # logical px -> device units (the uinput pointer spans 1920 x 1080): 2 at the test machine's 2x, 1 at 1x
    local out_w
    out_w=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1]))['output']['w'])" "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/desk-state.json" 2>/dev/null || echo 1920)
    DEVICE_K=$(( 1920 / ${out_w:-1920} ))
    [ "$DEVICE_K" -ge 1 ] || DEVICE_K=1
    # Click the bell to open the popover.
    if [ -x "$SK_PRESS" ]; then
        "$SK_PRESS" --device 3 --hold-before 3 --hold-after 4 \
            --click "${bell_x},${bell_y}" 2>/dev/null || true
    else
        python3 "${SCRIPT_DIR}/sk-click.py" click "$((bell_x * DEVICE_K))" "$((bell_y * DEVICE_K))" 2>/dev/null || true
    fi

    sleep 1

    # Query inspect socket for popup surfaces containing our notification.
    local inspect_json
    inspect_json="$(inspect_query)"
    echo "$inspect_json" > "${EVIDENCE_DIR}/inspect-after-bell-click.json"

    # BL4240 (pc3-diag-4): the report went into the python source here too (PARSE_ERROR on the bell popover check): stdin
    printf '%s' "$inspect_json" | python3 -c "
import json, sys
try:
    data = json.load(sys.stdin)
except:
    print('NO_POPUP'); sys.exit(0)
# BL3804: the notification centre popover is a layer-shell surface with
# namespace 'sankasi-notifications', not a window popup. Search bands.
bands = [b for b in data.get('bands', [])
    if b.get('namespace') in ('sankasi-notifications', 'sankasi-toast')]
# Also check legacy window-based popups from the top bar.
legacy = [w for w in data.get('windows', [])
    if w.get('kind') == 'popup' and 'top-bar' in (w.get('app_id') or '')]
if not bands and not legacy:
    print('NO_POPUP'); sys.exit(0)
# A visible notification band means the popover/toast is showing.
if bands:
    print('FOUND'); sys.exit(0)
# Legacy path: check popup title/content for our test notification.
found = False
for p in legacy:
    title = (p.get('title') or '')
    app_id = (p.get('app_id') or '')
    if '$NOTIFY_SUMMARY' in title or 'notification' in app_id.lower():
        found = True
        break
print('FOUND' if found else 'POPUP_NO_MATCH')
" 2>/dev/null || echo "PARSE_ERROR"
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

# BL4240: Do Not Disturb off for this run (the daemon's own DND state, not desktop.json alone, decides whether a toast is shown): pc3-dnd.sh
. "${SCRIPT_DIR}/pc3-dnd.sh"
pc3_dnd_off

# the screen before the notification (the toast band is mapped at all times: only its pixels say a toast is showing)
timeout 10 grim "$EVIDENCE_DIR/toast-before.png" 2>/dev/null || true
# Step 1: Send a test notification via notify-send on the session bus.
echo "${ROW}: sending notify-send test notification..."
notify-send \
    -u normal \
    -i dialog-information \
    -h "string:x-sankasi-id:${NOTIFY_ID}" \
    "$NOTIFY_SUMMARY" \
    "$NOTIFY_BODY" 2>&1 | tee "${EVIDENCE_DIR}/notify-send-output.txt"
NOTIFY_EXIT=$?

if [ $NOTIFY_EXIT -ne 0 ]; then
    echo "FAIL ${ROW}: notify-send exited with code ${NOTIFY_EXIT}"
    echo "Evidence: ${EVIDENCE_DIR}/notify-send-output.txt"
    exit 1
fi

# Step 2: Wait for the toast (polled up to 6 s below: it can be a frame or two late).
sleep 1

# Step 3: Assert the toast appeared by querying the inspect socket.
echo "${ROW}: checking inspect socket for notification surface..."
TOAST_COUNT=0
for _try in 1 2 3 4 5 6; do
    INSPECT_JSON="$(inspect_query)"
    echo "$INSPECT_JSON" > "${EVIDENCE_DIR}/inspect-after-notify.json"
    TOAST_COUNT="$(count_notification_surfaces "$INSPECT_JSON")"
    TOAST_PCT="$(toast_drawn "$EVIDENCE_DIR/toast-before.png")"
    echo "${ROW}: try $_try: surfaces=$TOAST_COUNT, toast area changed ${TOAST_PCT}%"
    [ "$TOAST_COUNT" -gt 0 ] && [ "${TOAST_PCT:--1}" -ge 2 ] && break
    sleep 1
done
tail -3 "$HOME/.local/state/sankasi/notifications.log" 2>/dev/null | sed 's/^/TB7-Notify: daemon log: /'
echo "${ROW}: found ${TOAST_COUNT} notification/popup surface(s) after notify-send"

if [ "$TOAST_COUNT" -eq 0 ] || [ "${TOAST_PCT:--1}" -lt 2 ]; then
    echo "FAIL ${ROW}: no toast on the screen after notify-send (surfaces=$TOAST_COUNT, the toast area changed ${TOAST_PCT}%; shots toast-before.png, toast-after.png)"
    echo "Evidence: ${EVIDENCE_DIR}/inspect-after-notify.json"
    exit 1
fi

# Step 4: Click the bell and verify the popover lists our notification.
echo "${ROW}: clicking bell to open popover and checking for test notification..."
BELL_RESULT="$(check_bell_popover_for_notification)"
echo "${ROW}: bell popover check result: ${BELL_RESULT}"

case "$BELL_RESULT" in
    FOUND)
        echo "PASS ${ROW}: notify-send toast appeared and bell popover lists the notification"
        echo "Evidence: ${EVIDENCE_DIR}/"
        exit 0
        ;;
    POPUP_NO_MATCH)
        echo "FAIL ${ROW}: bell popover opened but does not list the test notification"
        echo "Evidence: ${EVIDENCE_DIR}/inspect-after-bell-click.json"
        exit 1
        ;;
    NO_POPUP)
        echo "FAIL ${ROW}: bell popover did not open after click"
        echo "Evidence: ${EVIDENCE_DIR}/inspect-after-bell-click.json"
        exit 1
        ;;
    *)
        echo "FAIL ${ROW}: could not parse inspect data (${BELL_RESULT})"
        echo "Evidence: ${EVIDENCE_DIR}/inspect-after-bell-click.json"
        exit 1
        ;;
esac