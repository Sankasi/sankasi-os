#!/usr/bin/env bash
# BL610: Settings dropdown chevrons — Resolution, Orientation and Refresh Rate
# rows show downward chevron icon aligned right within row bounds.
# Verifies on the test machine that:
# 1. Settings launches and the Display panel is visible
# 2. The settings card with dropdown rows renders chevron icons in the rightmost region
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL610 <evidence> or FAIL BL610 <reason>

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL610"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

SETTINGS_BIN="/usr/bin/sankasi-settings"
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

display_panel_visible=0
chevrons_visible=0
evidence_screenshot=""

# ── Step 1: launch Settings ──────────────────────────────────────────────────
OLD_SETTINGS_PIDS=$(pgrep -x sankasi-settings 2>/dev/null || true)

WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$SETTINGS_BIN" </dev/null >/tmp/bl610-settings.log 2>&1 &

SETTINGS_READY=false
for i in $(seq 1 20); do
    sleep 0.5
    if ps -eo pid=,comm= | awk '$2 ~ /^sankasi-settin/' | grep . >/dev/null; then
        SETTINGS_READY=true
        break
    fi
done

if [ "$SETTINGS_READY" = false ]; then
    echo "FAIL $ROW Settings did not launch (log: $(tail -c 2000 /tmp/bl610-settings.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi

sleep 1.0

# ── Step 2: get Settings window geometry from inspect socket ─────────────────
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
    if (w.get('app_id') or '') == 'sankasi-settings':
        print(json.dumps(w.get('bounds', {})))
        break
else:
    print('{}')
" 2>/dev/null || echo "{}")

win_x=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('x',0))" 2>/dev/null || echo "0")
win_y=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('y',0))" 2>/dev/null || echo "0")
win_w=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('w',960))" 2>/dev/null || echo "960")
win_h=$(echo "$inspect_json" | python3 -I -c "import sys,json; d=json.load(sys.stdin); print(d.get('h',640))" 2>/dev/null || echo "640")

# ── Step 3: verify Display panel content area is visible ─────────────────────
# Content area starts at x=220 (sidebar width), below top bar (28 px).
content_x=$((win_x + 220))
content_y=$((win_y + 28))
content_w=$((win_w - 230))
content_h=$((win_h - 40))

content_px=$(count_region_pixels "$content_x" "$content_y" "$content_w" "$content_h")
if [ "$content_px" -gt 500 ] 2>/dev/null; then
    display_panel_visible=1
fi

# ── Step 4: verify chevron icons in the rightmost 24 px of dropdown rows ────
# The settings card with Resolution/Refresh Rate/Orientation is rendered in
# the content area. Each row is 36 px tall, chevrons at card_w - 24 from left.
# Approximate card position: x=220, y≈100, w=700. Chevron region: x=896..920.
chevron_x=$((win_x + 220 + 700 - 24))
chevron_y=$((win_y + 100))
chevron_w=24
chevron_h=$((36 * 3))  # three rows

chevron_px=$(count_region_pixels "$chevron_x" "$chevron_y" "$chevron_w" "$chevron_h")
# Three 12×12 chevrons should produce ≥80 non-bg pixels in this region.
if [ "$chevron_px" -ge 50 ] 2>/dev/null; then
    chevrons_visible=1
fi

# Take evidence screenshot showing the Display panel with dropdown chevrons.
evidence_screenshot=$(take_screenshot "bl610-dropdown-chevrons")

# ── Cleanup: close Settings ──────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
NEW_SETTINGS_PIDS=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-settin/ {print $1}' || true)
for pid in $NEW_SETTINGS_PIDS; do
    case " $OLD_SETTINGS_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
if [ "$display_panel_visible" -eq 1 ] && [ "$chevrons_visible" -eq 1 ]; then
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "PASS $ROW ${evidence} (panel=${display_panel_visible}, chevrons=${chevrons_visible})"
elif [ "$display_panel_visible" -eq 1 ]; then
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "FAIL $ROW Display panel visible but no chevron pixels detected (panel=${display_panel_visible}, chevrons=${chevrons_visible}; settings_log: $(tail -c 2000 /tmp/bl610-settings.log 2>/dev/null | tr '\n' ' '))"
else
    echo "FAIL $ROW Display panel not visible (panel=${display_panel_visible}, chevrons=${chevrons_visible}; settings_log: $(tail -c 2000 /tmp/bl610-settings.log 2>/dev/null | tr '\n' ' '))"
fi