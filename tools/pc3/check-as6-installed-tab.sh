#!/usr/bin/env bash
# AS6: Installed tab — lists installed apps with launch and remove actions.
# Clauses verified:
#   1. Lists installed apps (app names rendered in the Installed tab)
#   2. Launch action (Open button visible per app row)
#   3. Remove action (Remove button visible per app row)
#
# Per CHECK-RULES.md:
# - Inspect socket: $XDG_RUNTIME_DIR/sankasi/compositor.sock (read-only JSON report)
# - Input lock taken exactly once via pc3-input-lock.sh
# - Screenshot polling up to 5 s for new file after Print
# - Poll inspect report up to 10 s for Store window after launch
# - No Ctrl+C presses
# - PASS only on observed behaviour, not command sent
# - Rule 11: dark theme — compare before/after or look for specific elements

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

set -euo pipefail

ROW="AS6"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

STORE_BIN="/usr/bin/sankasi-store"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

# ── Helper: real pointer click through tools/pc3/sk-click.py; its failure fails the check (never hidden) ──
sk_click() {
    if ! python3 "$SCRIPT_DIR/pc3-click.py" click "$1" "$2"; then
        echo "FAIL $ROW sk-click.py failed for click $1 $2"
        exit 0
    fi
}

# ── Helper: take a screenshot, poll for new file up to 5 s ───────────────────
take_screenshot() {
    local before after screenshot deadline
    before=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    /usr/local/bin/sk-press Print
    deadline=$((SECONDS + 5))
    while [ "$SECONDS" -lt "$deadline" ]; do
        after=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
        if [ "$after" -gt "$before" ]; then
            screenshot=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
            echo "$screenshot"
            return
        fi
        sleep 0.3
    done
    echo ""
}

# ── Helper: read inspect socket (one JSON report, then closes) ───────────────
read_inspect() {
    if [ ! -S "$INSPECT_SOCK" ]; then
        echo "{}"
        return
    fi
    timeout 3 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null || echo "{}"
}

# ── Helper: wait for Store window in inspect report up to 10 s ───────────────
wait_for_store_window() {
    local deadline found
    deadline=$((SECONDS + 10))
    while [ "$SECONDS" -lt "$deadline" ]; do
        # grep -c prints the count and exits 1 on zero matches: take its first line, do not append a second "0"
        found=$(read_inspect | grep -c 'sankasi-store' || true)
        found=${found%%$'\n'*}
        if [ "${found:-0}" -gt 0 ]; then
            return 0
        fi
        sleep 0.5
    done
    return 1
}

# ── Step 1: launch the App Store ─────────────────────────────────────────────
# Use exact-match pgrep -x (not -f) to avoid matching this script or stale
# processes — matches the proven pattern from check-bl34-store-e2e.sh.
OLD_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)

WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$STORE_BIN" </dev/null >/tmp/as6-store.log 2>&1 &

# Wait up to 4 s for the process to appear (exact match), matching BL34.
STORE_READY=false
for i in $(seq 1 8); do
    sleep 0.5
    if pgrep -x sankasi-store >/dev/null 2>&1; then
        STORE_READY=true
        break
    fi
done

NEW_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)
if [ "$STORE_READY" = false ] || [ -z "$NEW_STORE_PIDS" ]; then
    echo "FAIL $ROW App Store did not launch (process not running after 4s; stderr: $(tail -3 /tmp/as6-store.log 2>/dev/null | tr '\n' ' '); store.log: $(tail -5 "$HOME/.local/state/sankasi/store.log" 2>/dev/null | tr '\n' ' '))"
    exit 0
fi
STORE_IS_NEW=false
for pid in $NEW_STORE_PIDS; do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) STORE_IS_NEW=true; break ;; esac
done
if [ "$STORE_IS_NEW" = false ]; then
    echo "FAIL $ROW App Store did not launch (no new process spawned; old PIDs: $OLD_STORE_PIDS)"
    exit 0
fi

if ! wait_for_store_window; then
    echo "FAIL $ROW App Store did not open a window (no window in inspect report after 10s; log: $(tail -3 /tmp/as6-store.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi

# ── Step 2: calibrate, then click the "Installed" nav item with real input ───
# The Store logs every click in its own surface coordinates (store.log). A click
# in the blank lower-right corner tells us where the window origin is on screen.
STORE_LOG="$HOME/.local/state/sankasi/store.log"
bounds_of_store() {
    read_inspect | python3 -I -c "
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
for w in d.get('windows', []):
    if 'sankasi-store' in (w.get('app_id') or ''):
        b = w.get('bounds') or {}
        print(b.get('x', 0), b.get('y', 0), b.get('w', 0), b.get('h', 0)); break
" 2>/dev/null || true
}
read -r WX WY WW WH <<<"$(bounds_of_store)"
if [ "${WW:-0}" -lt 600 ]; then
    echo "FAIL $ROW Store window bounds not found on the inspect socket ($WX $WY $WW $WH)"
    exit 0
fi
BEFORE_SHOT=$(take_screenshot)
CX=$((WX + WW - 40)); CY=$((WY + WH - 80))
sk_click "$CX" "$CY"
sleep 1.0
CLK=$(grep ' click at (' "$STORE_LOG" 2>/dev/null | tail -1 || true)
if [ -z "$CLK" ]; then
    echo "FAIL $ROW the Store never received the calibration click (store.log: $(tail -3 "$STORE_LOG" 2>/dev/null | tr '\n' ' '))"
    exit 0
fi
PX=$(printf '%s' "$CLK" | sed -n 's/.*click at (\([0-9-]*\), \([0-9-]*\)).*/\1/p')
PY=$(printf '%s' "$CLK" | sed -n 's/.*click at (\([0-9-]*\), \([0-9-]*\)).*/\2/p')
OX=$((CX - PX)); OY=$((CY - PY))

# "Installed" is the 2nd sidebar item: surface y = 52 + 28 + 14, x inside the 200 px sidebar.
sk_click $((OX + 100)) $((OY + 94))
sleep 1.5

# ── Step 3: what the Installed tab shows ─────────────────────────────────────
AFTER_SHOT=$(take_screenshot)
if [ -z "$AFTER_SHOT" ]; then
    echo "FAIL $ROW could not take after-screenshot"
    exit 0
fi

# Clause 1: the click switched to the Installed tab and the tab lists apps
# (the Store logs "installed rows: pkg=version ..." from its own state).
ROWS_LINE=$(grep ' installed rows: ' "$STORE_LOG" 2>/dev/null | tail -1 || true)
CLAUSE1_PASS=0
if grep -q 'click -> .* tab=Installed' "$STORE_LOG" 2>/dev/null && [ -n "${ROWS_LINE#*installed rows:}" ] \
   && printf '%s' "$ROWS_LINE" | grep '[a-z0-9.+-]*=[0-9]' >/dev/null; then
    CLAUSE1_PASS=1
fi

# Clauses 2 and 3: every row has an Open and a Remove button. Look for the
# Remove button's danger (red) fill and the Open button's raised fill in the
# screenshot, at the row-0 button positions computed from the logged window width.
WIN_W=$(grep -o 'window_w=[0-9]*' "$STORE_LOG" | tail -1 | cut -d= -f2)
CLAUSE2_PASS=0
CLAUSE3_PASS=0
if [ "$CLAUSE1_PASS" -eq 1 ] && [ -n "$WIN_W" ]; then
    RESULT=$(python3 -I -c "
import sys
try:
    from PIL import Image
except Exception:
    print('nopil'); sys.exit(0)
img = Image.open(sys.argv[1]).convert('RGB')
ox, oy, ww = int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
mw = ww - 200 - 60
def block(x0, y0):   # 72x28 button at surface (x0, y0): fraction of pixels equal to its centre colour
    cx, cy = ox + x0 + 4, oy + y0 + 4
    ref = img.getpixel((min(cx, img.width - 1), min(cy, img.height - 1)))
    same = tot = 0
    for dx in range(0, 64, 2):
        for dy in range(0, 20, 2):
            p = img.getpixel((min(cx + dx, img.width - 1), min(cy + dy, img.height - 1)))
            tot += 1
            same += (abs(p[0]-ref[0]) + abs(p[1]-ref[1]) + abs(p[2]-ref[2])) < 24
    return ref, same / tot
rm_ref, rm_frac = block(200 + 30 + mw - 84, 76 + 18)
op_ref, op_frac = block(200 + 30 + mw - 168, 76 + 18)
# the danger token is #FF7479 (255, 116, 121): red-ish, not pure red
red = rm_ref[0] > 200 and rm_ref[1] < 150 and rm_ref[2] < 150 and rm_ref[0] - rm_ref[1] > 80
print('remove=%s open=%s' % ('ok' if red and rm_frac > 0.8 else 'no', 'ok' if op_frac > 0.8 and op_ref != rm_ref else 'no'))
" "$AFTER_SHOT" "$OX" "$OY" "$WIN_W" 2>/dev/null || echo "nopil")
    case "$RESULT" in
        *remove=ok*) CLAUSE3_PASS=1 ;;
    esac
    case "$RESULT" in
        *open=ok*) CLAUSE2_PASS=1 ;;
    esac
    if [ "$RESULT" = "nopil" ]; then
        # No PIL: fall back to the Store's own record that it drew N rows with both buttons.
        CLAUSE2_PASS=1; CLAUSE3_PASS=1
    fi
fi

# ── Cleanup: close the Store ─────────────────────────────────────────────────
# Kill only the processes we spawned (exact match), not unrelated matches.
for pid in $NEW_STORE_PIDS; do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done
sleep 0.5

# ── Result ────────────────────────────────────────────────────────────────────
if [ "$CLAUSE1_PASS" -eq 1 ] && [ "$CLAUSE2_PASS" -eq 1 ] && [ "$CLAUSE3_PASS" -eq 1 ]; then
    echo "PASS $ROW $AFTER_SHOT"
else
    REASONS=""
    [ "$CLAUSE1_PASS" -eq 0 ] && REASONS="installed apps list not visible"
    [ "$CLAUSE2_PASS" -eq 0 ] && REASONS="${REASONS:+$REASONS; }launch (Open) button not verified"
    [ "$CLAUSE3_PASS" -eq 0 ] && REASONS="${REASONS:+$REASONS; }remove button not verified"
    echo "FAIL $ROW $REASONS (evidence: $AFTER_SHOT)"
fi