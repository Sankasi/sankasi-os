#!/usr/bin/env bash
# BL4566: measure glass surfaces against BL4477's "about 38% wallpaper" rule.
#
# Generates a known reference wallpaper (colour bars + fine text), sets it as
# the desktop background, opens each target surface in turn, captures a frame
# via grim, and computes:
#   - wallpaper_contribution: fraction of the backdrop colour variance visible
#     through the glass (acceptance: 0.30–0.46, centred on BL4477's 0.38)
#   - edge_energy: high-frequency energy in the glass region relative to the
#     bare reference (acceptance: < 0.15 — text/icons behind must not be legible)
#
# Surfaces measured: windows, bar, popovers, launcher, Welcome panel.
# Reports one line per surface; exits non-zero if any surface is out of range.
#
# Run on the test machine over ssh as user sankasi. Requires grim, python3, and the
# compositor inspect socket. Read-only except for setting the wallpaper
# temporarily (restored on exit).

set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
REF_PPM="$EVIDENCE_DIR/bl4566-reference.ppm"
CAPTURE_PPM="$EVIDENCE_DIR/bl4566-capture.ppm"
RESULTS_FILE="$EVIDENCE_DIR/bl4566-results-$(date +%Y%m%d-%H%M%S).txt"

# --- preflight ---
[ -S "$SOCK" ] || { echo "FAIL glass-measure inspect socket not found at $SOCK"; exit 1; }
command -v grim >/dev/null 2>&1 || { echo "FAIL glass-measure grim not installed"; exit 1; }
command -v python3 >/dev/null 2>&1 || { echo "FAIL glass-measure python3 not installed"; exit 1; }

# --- save current wallpaper for restore ---
PREFS="$HOME/.config/sankasi/desktop.json"
ORIGINAL_WP=""
if [ -f "$PREFS" ]; then
    ORIGINAL_WP=$(python3 -I -c "
import json, sys
try:
    d = json.load(open('$PREFS'))
    print(d.get('wallpaper', ''))
except: pass
" 2>/dev/null)
fi

cleanup() {
    if [ -n "$ORIGINAL_WP" ] && [ -f "$PREFS" ]; then
        python3 -I -c "
import json
p = '$PREFS'
try:
    d = json.load(open(p))
    d['wallpaper'] = '''$ORIGINAL_WP'''
    json.dump(d, open(p, 'w'), indent=2)
except: pass
" 2>/dev/null
    fi
    rm -f "$REF_PPM" "$CAPTURE_PPM" 2>/dev/null
}
trap cleanup EXIT

# --- generate reference wallpaper (colour bars + fine text) ---
python3 -I - "$REF_PPM" <<'PYGEN'
import struct, sys, math

path = sys.argv[1]
W, H = 1920, 1080

# Generate PPM with colour bars (8 vertical stripes) and fine text pattern
pixels = bytearray(W * H * 3)

# Colour bars: 8 stripes of distinct colours for maximum variance detection
bar_colors = [
    (255, 0, 0),     # red
    (0, 255, 0),     # green
    (0, 0, 255),     # blue
    (255, 255, 0),   # yellow
    (255, 0, 255),   # magenta
    (0, 255, 255),   # cyan
    (255, 128, 0),   # orange
    (128, 0, 255),   # purple
]
bar_width = W // len(bar_colors)

for y in range(H):
    for x in range(W):
        bar_idx = min(x // bar_width, len(bar_colors) - 1)
        r, g, b = bar_colors[bar_idx]

        # Add fine checkerboard text-like pattern (4px cells) for edge energy measurement
        if (x // 4 + y // 4) % 2 == 0:
            r = max(0, r - 40)
            g = max(0, g - 40)
            b = max(0, b - 40)

        offset = (y * W + x) * 3
        pixels[offset] = r
        pixels[offset + 1] = g
        pixels[offset + 2] = b

with open(path, 'wb') as f:
    f.write(f'P6\n{W} {H}\n255\n'.encode())
    f.write(bytes(pixels))

print(f"Reference wallpaper generated: {W}x{H}")
PYGEN

# --- set reference wallpaper ---
python3 -I -c "
import json, os
p = '$PREFS'
d = {}
if os.path.exists(p):
    try: d = json.load(open(p))
    except: pass
d['wallpaper'] = '$REF_PPM'
json.dump(d, open(p, 'w'), indent=2)
" 2>/dev/null

# Wait for wallpaper to apply
sleep 2

# --- capture reference (bare wallpaper, no windows) ---
grim -t ppm "$REF_PPM.bare" 2>/dev/null || { echo "FAIL glass-measure could not capture bare reference"; exit 1; }

# --- measure each surface ---
SURFACES=("bar" "window" "launcher" "welcome" "popover")
ALL_PASS=true

echo "# BL4566 glass measurement results" > "$RESULTS_FILE"
echo "# BL4477 acceptance: wallpaper_contribution 0.30-0.46, edge_energy < 0.15" >> "$RESULTS_FILE"
echo "#" >> "$RESULTS_FILE"

for surface in "${SURFACES[@]}"; do
    # Open the surface (implementation depends on surface type)
    case "$surface" in
        bar)
            # Bar is always visible; just capture
            ;;
        window)
            # Open a terminal window
            sankasi-terminal &
            sleep 1
            ;;
        launcher)
            # Press Super to open launcher
            python3 -I - "$SCRIPT_DIR/sk-press" Super_L 2>/dev/null || true
            sleep 1
            ;;
        welcome)
            sankasi-welcome &
            sleep 1
            ;;
        popover)
            # Click the datetime area to open a popover
            python3 -I - "$SCRIPT_DIR/pc3-click.py" --region top-bar-datetime 2>/dev/null || true
            sleep 1
            ;;
    esac

    # Capture frame with surface open
    grim -t ppm "$CAPTURE_PPM" 2>/dev/null
    CAPTURE_OK=$?

    # Close the surface
    case "$surface" in
        window) pkill -x sankasi-terminal 2>/dev/null || true ;;
        launcher) python3 -I - "$SCRIPT_DIR/sk-press" Escape 2>/dev/null || true ;;
        welcome) pkill -x sankasi-welcome 2>/dev/null || true ;;
        popover) python3 -I - "$SCRIPT_DIR/sk-press" Escape 2>/dev/null || true ;;
    esac
    sleep 0.5

    if [ "$CAPTURE_OK" != "0" ]; then
        echo "$surface	FAIL	capture failed" >> "$RESULTS_FILE"
        ALL_PASS=false
        continue
    fi

    # Analyse the capture against the bare reference
    RESULT=$(python3 -I - "$REF_PPM.bare" "$CAPTURE_PPM" "$surface" <<'PYANALYSE'
import sys, math

ref_path, cap_path, surface = sys.argv[1], sys.argv[2], sys.argv[3]

def read_ppm(path):
    with open(path, 'rb') as f:
        magic = f.readline().decode().strip()
        if magic != 'P6':
            return None, 0, 0
        line = f.readline().decode().strip()
        while line.startswith('#'):
            line = f.readline().decode().strip()
        w, h = map(int, line.split())
        maxval = int(f.readline().decode().strip())
        data = f.read(w * h * 3)
    return data, w, h

ref_data, ref_w, ref_h = read_ppm(ref_path)
cap_data, cap_w, cap_h = read_ppm(cap_path)

if ref_data is None or cap_data is None:
    print(f"{surface}\tFAIL\tcould not read PPM files")
    sys.exit(0)

# Use the smaller dimensions for comparison
W = min(ref_w, cap_w)
H = min(ref_h, cap_h)

# Compute wallpaper contribution: correlation of luminance variance
# between reference and capture in the glass region.
# For the bar: top 28 logical px (at scale 2 = 56 physical px)
# For other surfaces: use centre region

if surface == "bar":
    y_start, y_end = 0, min(56, H)
    x_start, x_end = 0, W
elif surface == "window":
    # Centre quarter of the screen (where a window would be)
    y_start, y_end = H // 4, 3 * H // 4
    x_start, x_end = W // 4, 3 * W // 4
elif surface == "launcher":
    # Left third, full height
    y_start, y_end = 0, H
    x_start, x_end = 0, W // 3
elif surface == "welcome":
    # Centre region
    y_start, y_end = H // 4, 3 * H // 4
    x_start, x_end = W // 4, 3 * W // 4
elif surface == "popover":
    # Top-right quadrant (where popovers appear)
    y_start, y_end = 0, H // 2
    x_start, x_end = W // 2, W
else:
    y_start, y_end = H // 4, 3 * H // 4
    x_start, x_end = W // 4, 3 * W // 4

def luma(data, w, x, y):
    off = (y * w + x) * 3
    return 0.299 * data[off] + 0.587 * data[off+1] + 0.114 * data[off+2]

# Sample luminance values in the region
ref_lumas = []
cap_lumas = []
step = max(1, (y_end - y_start) // 100)  # sample ~100 rows
for y in range(y_start, y_end, step):
    row_ref = []
    row_cap = []
    col_step = max(1, (x_end - x_start) // 200)
    for x in range(x_start, x_end, col_step):
        row_ref.append(luma(ref_data, ref_w, x, y))
        row_cap.append(luma(cap_data, cap_w, x, y))
    if row_ref:
        ref_lumas.extend(row_ref)
        cap_lumas.extend(row_cap)

if not ref_lumas:
    print(f"{surface}\tFAIL\tno pixels sampled")
    sys.exit(0)

# Wallpaper contribution: ratio of capture luminance std to reference luminance std
ref_mean = sum(ref_lumas) / len(ref_lumas)
cap_mean = sum(cap_lumas) / len(cap_lumas)
ref_var = sum((l - ref_mean) ** 2 for l in ref_lumas) / len(ref_lumas)
cap_var = sum((l - cap_mean) ** 2 for l in cap_lumas) / len(cap_lumas)

if ref_var < 1.0:
    wp_contrib = 0.0
else:
    wp_contrib = math.sqrt(cap_var / ref_var)

# Edge energy: high-frequency content in the capture region
# Compute mean absolute difference between adjacent pixels (horizontal gradient)
edge_sum = 0.0
edge_count = 0
for y in range(y_start, min(y_end, cap_h), step):
    for x in range(x_start, min(x_end - 1, cap_w)):
        l1 = luma(cap_data, cap_w, x, y)
        l2 = luma(cap_data, cap_w, x + 1, y)
        edge_sum += abs(l2 - l1)
        edge_count += 1

edge_energy = edge_sum / max(edge_count, 1) / 255.0  # normalise to 0-1

# Also compute reference edge energy for comparison
ref_edge_sum = 0.0
ref_edge_count = 0
for y in range(y_start, min(y_end, ref_h), step):
    for x in range(x_start, min(x_end - 1, ref_w)):
        l1 = luma(ref_data, ref_w, x, y)
        l2 = luma(ref_data, ref_w, x + 1, y)
        ref_edge_sum += abs(l2 - l1)
        ref_edge_count += 1

ref_edge_energy = ref_edge_sum / max(ref_edge_count, 1) / 255.0

# Relative edge energy: how much of the reference's sharpness leaks through
if ref_edge_energy > 0.001:
    rel_edge = edge_energy / ref_edge_energy
else:
    rel_edge = 0.0

# Check acceptance criteria
wp_ok = 0.30 <= wp_contrib <= 0.46
edge_ok = rel_edge < 0.15
status = "PASS" if (wp_ok and edge_ok) else "FAIL"

print(f"{surface}\t{status}\twp_contrib={wp_contrib:.3f} edge_ratio={rel_edge:.3f}")
PYANALYSE
    )

    echo "$RESULT" >> "$RESULTS_FILE"

    if echo "$RESULT" | grep -q "FAIL"; then
        ALL_PASS=false
    fi
done

# --- report ---
cat "$RESULTS_FILE"

if $ALL_PASS; then
    echo ""
    echo "PASS bl4566-glass-measure all surfaces within BL4477 rule"
    exit 0
else
    echo ""
    echo "FAIL bl4566-glass-measure one or more surfaces out of BL4477 range"
    exit 1
fi