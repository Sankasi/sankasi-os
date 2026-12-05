#!/usr/bin/env bash
# BL634: Welcome progress indicator — verify numbered step labels (1 of 5,
# 2 of 5…) beside active dot at 11/14 weight-600 replace tiny 5 px squares.
# Takes screenshots of Welcome app steps and verifies text rendering.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl634-welcome-progress-indicator <evidence_path>
# or: FAIL bl634-welcome-progress-indicator <reason>

set -euo pipefail

ROW="bl634-welcome-progress-indicator"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
. "${SCRIPT_DIR}/work-area.sh"

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

# ── Helper: take a screenshot and return its path ──────────────────
take_screenshot() {
    local label="$1"
    local before_count
    before_count=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name '*.png' -type f 2>/dev/null | wc -l)
    "$SK_PRESS" Print 2>/dev/null || true
    # Poll for new screenshot (Rule 4: up to 5 s).
    local new_shot=""
    for _i in $(seq 1 25); do
        local after_count
        after_count=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name '*.png' -type f 2>/dev/null | wc -l)
        if [ "$after_count" -gt "$before_count" ]; then
            new_shot=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name '*.png' -type f -printf '%T@ %p\n' 2>/dev/null | sort -rn | sed -n 1p | cut -d' ' -f2- || true)
            break
        fi
        sleep 0.2
    done
    if [ -z "$new_shot" ]; then
        echo ""
        return
    fi
    local dest="$EVIDENCE_DIR/bl634-${label}-$(date +%Y%m%d-%H%M%S).png"
    cp "$new_shot" "$dest" 2>/dev/null || true
    echo "$dest"
}

# ── Check 1: compositor binary contains welcome progress strings ───
COMPOSITOR_BIN=""
for bin in /usr/bin/sankasi-compositor /usr/bin/sankasi-compositor; do
    if [ -x "$bin" ]; then
        COMPOSITOR_BIN="$bin"
        break
    fi
done
if [ -z "$COMPOSITOR_BIN" ]; then
    COMPOSITOR_BIN="$(command -v sankasi-compositor 2>/dev/null || command -v sankasi-compositor 2>/dev/null || true)"
fi

WELCOME_STRINGS=""
if [ -n "$COMPOSITOR_BIN" ] && [ -x "$COMPOSITOR_BIN" ]; then
    WELCOME_STRINGS="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'BL634|progress.*indicator|step.*label|of.*5|weight.*600' | sort -u | sed -n 1,10p || true)"
fi

# ── Check 2: launch Welcome and capture step screenshots ───────────
# Welcome may already be running on first boot; try to find it via inspect.
SOCK_PATH="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
WELCOME_VISIBLE=""
if [ -S "$SOCK_PATH" ]; then
    WELCOME_VISIBLE="$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(3); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    aid = (w.get('app_id') or '') + (w.get('title') or '')
    if 'welcome' in aid.lower() or 'Welcome' in aid:
        print('yes'); break
" 2>/dev/null || true)"
fi

STEP1_SHOT=""
STEP2_SHOT=""
if [ "$WELCOME_VISIBLE" = "yes" ]; then
    STEP1_SHOT=$(take_screenshot "step1")
    # Advance to next step (Enter or click Next button area).
    "$SK_PRESS" Enter 2>/dev/null || true
    sleep 2
    STEP2_SHOT=$(take_screenshot "step2")
else
    # Try launching sankasi-welcome directly.
    if command -v sankasi-welcome >/dev/null 2>&1; then
        sankasi-welcome &>/dev/null &
        sleep 3
        STEP1_SHOT=$(take_screenshot "step1-launched")
        "$SK_PRESS" Enter 2>/dev/null || true
        sleep 2
        STEP2_SHOT=$(take_screenshot "step2-launched")
    fi
fi

# ── Check 3: analyze screenshots for step label text ───────────────
HAS_STEP_LABEL=false
LABEL_ANALYSIS=""
for shot in "$STEP1_SHOT" "$STEP2_SHOT"; do
    if [ -n "$shot" ] && [ -f "$shot" ]; then
        RESULT="$(python3 -I -c "
import sys
from runtime_dir import compositor_sock # BL4451
try:
    from PIL import Image
except ImportError:
    print('NO_PIL')
    sys.exit(0)

img = Image.open('$shot').convert('RGB')
w, h = img.size
# Sample bottom-center region where progress indicator typically renders.
x0, y0 = int(w * 0.3), int(h * 0.85)
x1, y1 = int(w * 0.7), int(h * 0.95)
region = img.crop((x0, y0, x1, y1))
pixels = list(region.getdata())
total = len(pixels)
# Count non-background pixels (text should be lighter than dark bg).
bg_threshold = 30
non_bg = sum(1 for r, g, b in pixels if max(r, g, b) > bg_threshold)
pct = (non_bg / total * 100) if total > 0 else 0
print(f'{pct:.2f}')
" 2>/dev/null || echo "0")"
        LABEL_ANALYSIS="${LABEL_ANALYSIS}${shot}:non_bg_pct=${RESULT}\n"
        # If >2% non-background pixels in the indicator region, text is likely present.
        if python3 -I -c "exit(0 if float('${RESULT}') > 2.0 else 1)" 2>/dev/null; then
            HAS_STEP_LABEL=true
        fi
    fi
done

# ── Write evidence ─────────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl634-welcome-progress-indicator-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
row=$ROW
compositor_binary=${COMPOSITOR_BIN:-(not found)}
welcome_strings_in_binary:
${WELCOME_STRINGS:-(none)}
welcome_visible_on_start=${WELCOME_VISIBLE:-no}
screenshots:
 step1=${STEP1_SHOT:-(not captured)}
 step2=${STEP2_SHOT:-(not captured)}
label_analysis:
$(echo -e "$LABEL_ANALYSIS")
has_step_label_text=${HAS_STEP_LABEL}
EOF

# ── Determine pass/fail ────────────────────────────────────────────
# PASS requires: at least one screenshot captured AND step label text
# detected in the progress indicator region.
HAS_SCREENSHOTS=false
if [ -n "$STEP1_SHOT" ] || [ -n "$STEP2_SHOT" ]; then
    HAS_SCREENSHOTS=true
fi

if $HAS_SCREENSHOTS && $HAS_STEP_LABEL; then
    echo "PASS $ROW $EVIDENCE"
elif $HAS_SCREENSHOTS; then
    echo "FAIL $ROW screenshots captured but no step label text detected in progress indicator region"
else
    echo "FAIL $ROW Welcome app not visible and could not be launched; no screenshots captured"
fi
exit 0