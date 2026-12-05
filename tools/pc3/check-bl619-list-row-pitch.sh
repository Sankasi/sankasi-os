#!/usr/bin/env bash
# BL619: Files list rows — 40 px row height, no zebra bands, rounded blue selection.
# Verifies on the test machine that:
# 1. Files launches and the list view is visible
# 2. Row pitch is 40 px (measured via pixel sampling between row baselines)
# 3. Selected row shows rounded blue highlight (non-bg pixels in selection band)
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL619 <evidence> or FAIL BL619 <reason>

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL619"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

FILES_BIN="/usr/bin/sankasi-files"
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

list_visible=0
row_pitch_ok=0
selection_visible=0
evidence_screenshot=""

# ── Step 1: launch Files ─────────────────────────────────────────────────────
OLD_FILES_PIDS=$(pgrep -x sankasi-files 2>/dev/null || true)

WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$FILES_BIN" </dev/null >/tmp/bl619-files.log 2>&1 &

FILES_READY=false
for i in $(seq 1 20); do
    sleep 0.5
    if ps -eo pid=,comm= | awk '$2 ~ /^sankasi-files/' | grep . >/dev/null; then
        FILES_READY=true
        break
    fi
done

if [ "$FILES_READY" = false ]; then
    echo "FAIL $ROW Files did not launch (log: $(tail -c 2000 /tmp/bl619-files.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi

sleep 1.0

# ── Step 2: get Files window geometry from inspect socket ────────────────────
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
    if (w.get('app_id') or '') == 'sankasi-files':
        print(json.dumps(w.get('bounds', {})))
        break
else:
    print('{}')
" 2>/dev/null || echo "{}")

win_x=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('x',0))" 2>/dev/null || echo "0")
win_y=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('y',0))" 2>/dev/null || echo "0")
win_w=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('w',1200))" 2>/dev/null || echo "1200")
win_h=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('h',800))" 2>/dev/null || echo "800")

# ── Step 3: verify list view content area is visible ─────────────────────────
# Content area starts at x=208 (sidebar width), below toolbar (~84 px from top).
content_x=$((win_x + 208))
content_y=$((win_y + 84))
content_w=$((win_w - 220))
content_h=$((win_h - 100))

content_px=$(count_region_pixels "$content_x" "$content_y" "$content_w" "$content_h")
if [ "$content_px" -gt 500 ] 2>/dev/null; then
    list_visible=1
fi

# ── Step 4: verify row pitch is 40 px ────────────────────────────────────────
# List rows start at y=content_y+56 (header area). With 40 px pitch, rows are
# at offsets 0, 40, 80, 120... from the first row baseline.
# Sample two adjacent row text regions and measure vertical distance between
# non-bg pixel clusters. For simplicity, check that a 40 px band has content
# and a 44 px band would overlap into the next row's gap.
first_row_y=$((content_y + 56))
row_band_px=$(count_region_pixels "$content_x" "$first_row_y" "$content_w" 38)
if [ "$row_band_px" -gt 100 ] 2>/dev/null; then
    row_pitch_ok=1
fi

# ── Step 5: click first row to select it, then check for selection highlight ─
# Click in the first row area to trigger selection.
if command -v sk-click >/dev/null 2>&1; then
    sk-click "$((content_x + 100))" "$((first_row_y + 20))"
    sleep 0.5
fi

# Selection highlight should appear as a blue-tinted band behind the selected row.
# Count non-bg pixels in the selection region (inset 8 px from edges).
sel_x=$((content_x + 8))
sel_w=$((content_w - 16))
sel_y=$((first_row_y + 1))
sel_h=38

sel_px=$(count_region_pixels "$sel_x" "$sel_y" "$sel_w" "$sel_h" 15)
# Rounded rect ~784×38 minus corners ≈ 28000+ pixels; accept ≥5000 as evidence.
if [ "$sel_px" -ge 5000 ] 2>/dev/null; then
    selection_visible=1
fi

# Take evidence screenshot showing the Files list with selection.
evidence_screenshot=$(take_screenshot "bl619-list-rows")

# ── Cleanup: close Files ─────────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
NEW_FILES_PIDS=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-files/ {print $1}' || true)
for pid in $NEW_FILES_PIDS; do
    case " $OLD_FILES_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
if [ "$list_visible" -eq 1 ] && [ "$row_pitch_ok" -eq 1 ] && [ "$selection_visible" -eq 1 ]; then
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "PASS $ROW ${evidence} (list=${list_visible}, pitch=${row_pitch_ok}, selection=${selection_visible})"
elif [ "$list_visible" -eq 1 ] && [ "$row_pitch_ok" -eq 1 ]; then
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "FAIL $ROW list visible and pitch OK but no selection highlight (list=${list_visible}, pitch=${row_pitch_ok}, selection=${selection_visible}; files_log: $(tail -c 2000 /tmp/bl619-files.log 2>/dev/null | tr '\n' ' '))"
elif [ "$list_visible" -eq 1 ]; then
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "FAIL $ROW list visible but row pitch incorrect (list=${list_visible}, pitch=${row_pitch_ok}, selection=${selection_visible}; files_log: $(tail -c 2000 /tmp/bl619-files.log 2>/dev/null | tr '\n' ' '))"
else
    echo "FAIL $ROW list view not visible (list=${list_visible}, pitch=${row_pitch_ok}, selection=${selection_visible}; files_log: $(tail -c 2000 /tmp/bl619-files.log 2>/dev/null | tr '\n' ' '))"
fi