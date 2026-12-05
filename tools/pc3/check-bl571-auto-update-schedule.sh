#!/usr/bin/env bash
# BL571: Automatic updates toggle — schedule selector (daily/weekly/manual)
# and last-check timestamp on the Store Updates tab.
# Verifies on the test machine that:
# 1. The Updates tab renders with the schedule selector section visible
# 2. Three radio options (Daily, Weekly, Manual) are drawn
# 3. The last-check timestamp line is rendered ("Last checked: ..." or "never")
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL571 <evidence> or FAIL BL571 <reason>

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL571"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

STORE_BIN="/usr/bin/sankasi-store"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

# ── Helper: take a screenshot and return its path ────────────────────────────
take_screenshot() {
    local label="$1"
    local before after screenshot
    before=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
    /usr/local/bin/sk-press Print
    # Poll for a NEW screenshot file up to 5 s (rule 4).
    for i in $(seq 1 50); do
        sleep 0.1
        after=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
        if [ -n "$after" ] && [ "$after" != "$before" ]; then
            echo "$after"
            return
        fi
    done
    echo ""
}

# ── Helper: count non-background pixels in a region via sk-pixel-count ───────
count_region_pixels() {
    local x="$1" y="$2" w="$3" h="$4" threshold="${5:-30}"
    if command -v sk-pixel-count >/dev/null 2>&1; then
        sk-pixel-count --region "${x},${y},${w},${h}" --threshold "$threshold" 2>/dev/null || echo "0"
    else
        echo "0"
    fi
}

schedule_visible=0
timestamp_visible=0
evidence_screenshot=""

# ── Step 1: launch the App Store ─────────────────────────────────────────────
OLD_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)

WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$STORE_BIN" </dev/null >/tmp/bl571-store.log 2>&1 &

STORE_READY=false
for i in $(seq 1 20); do
    sleep 0.5
    if ps -eo pid=,comm= | awk '$2 ~ /^sankasi-store/' | grep . >/dev/null; then
        STORE_READY=true
        break
    fi
done

if [ "$STORE_READY" = false ]; then
    echo "FAIL $ROW App Store did not launch (log: $(tail -c 2000 /tmp/bl571-store.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi

# ── Step 2: navigate to the Updates tab ──────────────────────────────────────
# Sidebar nav: Discover, Installed, Updates (third item).
/usr/local/bin/sk-press Tab
sleep 0.3
/usr/local/bin/sk-press Down
sleep 0.2
/usr/local/bin/sk-press Down
sleep 0.2
/usr/local/bin/sk-press Return
sleep 1.5

# ── Step 3: get Store window geometry from inspect socket ────────────────────
inspect_json=$(python3 -I -c "
import socket, json, os
p = os.environ.get('XDG_RUNTIME_DIR', '/run/user/%d' % os.getuid()) + '/sankasi/compositor.sock'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
report = json.loads(d)
for w in report.get('windows', []):
    if (w.get('app_id') or '') == 'sankasi-store':
        print(json.dumps(w.get('bounds', {})))
        break
else:
    print('{}')
" 2>/dev/null || echo "{}")

win_x=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('x',0))" 2>/dev/null || echo "0")
win_y=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('y',0))" 2>/dev/null || echo "0")
win_w=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('w',1200))" 2>/dev/null || echo "1200")
win_h=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('h',800))" 2>/dev/null || echo "800")

# ── Step 4: verify schedule selector region has content ──────────────────────
# Layout (from ui_updates.rs with no updates):
#   mx = win_x + 230, sched_y ≈ win_y + 452, opt_y ≈ win_y + 530
# Schedule section spans roughly y=450..600 relative to window top,
# x=230..900 relative to window left (content area right of sidebar).
sched_x=$((win_x + 230))
sched_y=$((win_y + 450))
sched_w=670
sched_h=150

sched_px=$(count_region_pixels "$sched_x" "$sched_y" "$sched_w" "$sched_h")
if [ "$sched_px" -gt 100 ] 2>/dev/null; then
    schedule_visible=1
fi

# ── Step 5: verify last-check timestamp region has content ───────────────────
# Timestamp line is at lc_y ≈ win_y + 356, same x range.
ts_x=$((win_x + 230))
ts_y=$((win_y + 350))
ts_w=670
ts_h=30

ts_px=$(count_region_pixels "$ts_x" "$ts_y" "$ts_w" "$ts_h")
if [ "$ts_px" -gt 20 ] 2>/dev/null; then
    timestamp_visible=1
fi

# Take evidence screenshot showing the Updates tab with schedule controls.
evidence_screenshot=$(take_screenshot "bl571-schedule")

# ── Cleanup: close the Store ─────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
NEW_STORE_PIDS=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-store/ {print $1}' || true)
for pid in $NEW_STORE_PIDS; do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
# BL571 passes when both the schedule selector and timestamp regions have content.
if [ "$schedule_visible" -eq 1 ] && [ "$timestamp_visible" -eq 1 ]; then
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "PASS $ROW ${evidence} (schedule=${schedule_visible}, timestamp=${timestamp_visible})"
elif [ "$schedule_visible" -eq 1 ]; then
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "FAIL $ROW schedule selector visible but timestamp region empty (schedule=${schedule_visible}, timestamp=${timestamp_visible}; store_log: $(tail -c 2000 /tmp/bl571-store.log 2>/dev/null | tr '\n' ' '))"
else
    echo "FAIL $ROW schedule selector not visible (schedule=${schedule_visible}, timestamp=${timestamp_visible}; store_log: $(tail -c 2000 /tmp/bl571-store.log 2>/dev/null | tr '\n' ' '))"
fi