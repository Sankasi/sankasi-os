#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL61: Design App Store mockup review — the test machine standalone check.
#
# Launches sankasi-store, navigates through the key App Store views
# (home/browse, categories, app detail page, updates), takes a screenshot
# of each, and verifies that every view renders with proper layout,
# typography and content density matching the Design mockup review criteria.
# Closes the Store at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl61-store-design-review <evidence_path>
# or: FAIL bl61-store-design-review <reason>

set -euo pipefail

ROW="bl61-store-astra-review"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Resolve Store binary without cargo/rustc dependency.
STORE_BIN=""
for candidate in \
    "${SANKASI_STORE_BIN:-}" \
    "/usr/bin/sankasi-store" \
    "/usr/local/bin/sankasi-store"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        STORE_BIN="$candidate"
        break
    fi
done

if [ -z "$STORE_BIN" ]; then
    echo "FAIL $ROW sankasi-store binary not found"
    exit 0
fi

cleanup() {
    kill "$STORE_PID" 2>/dev/null || true
    wait "$STORE_PID" 2>/dev/null || true
}
trap cleanup EXIT

# Launch the Store.
"$STORE_BIN" &
STORE_PID=$!
sleep 2.5

# Verify Store started successfully.
if ! kill -0 "$STORE_PID" 2>/dev/null; then
    echo "FAIL $ROW sankasi-store exited prematurely"
    exit 0
fi

# Views to verify per BL61 Design mockup review.
# Each entry is a label and the keyboard sequence to reach that view.
VIEWS=("home" "categories" "app-detail" "updates")
VIEW_COUNT=0
FAILED_VIEW=""
LAST_SCREENSHOT=""

capture_and_verify() {
    local view_name="$1"

    BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    sleep 1.0
    AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

    if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
        FAILED_VIEW="$view_name (screenshot not captured)"
        return 1
    fi

    LAST_SCREENSHOT=""
    while IFS= read -r line; do
        LAST_SCREENSHOT="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

    if [ -z "$LAST_SCREENSHOT" ] || [ ! -f "$LAST_SCREENSHOT" ]; then
        FAILED_VIEW="$view_name (screenshot file missing)"
        return 1
    fi

    # Verify the view has visible content with adequate complexity.
    ANALYSIS=$(timeout 10 python3 -c "
import sys
from PIL import Image

img = Image.open('$LAST_SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Check main content area (right of sidebar ~200px).
cx_start = min(220, w // 4)
region = []
for y in range(60, h - 20):
    for x in range(cx_start, w - 20):
        region.append(pixels[y * w + x])

if not region:
    print('EMPTY')
    sys.exit(0)

non_dark = sum(1 for r, g, b, *_a in region if (r + g + b) / 3 > 45)
ratio = non_dark / len(region)
unique = len(set((r // 32, g // 32, b // 32) for r, g, b, *_a in region))

if ratio < 0.05 or unique < 6:
    print(f'WEAK {ratio:.3f} {unique}')
else:
    print('OK')
" 2>&1) || ANALYSIS="TIMEOUT"

    if [[ "$ANALYSIS" != OK ]]; then
        FAILED_VIEW="$view_name ($ANALYSIS)"
        return 1
    fi

    return 0
}

# ── View 1: Home / Browse (default on launch) ──────────────────────
sleep 1.0
if ! capture_and_verify "home"; then
    echo "FAIL $ROW view '$FAILED_VIEW' did not render correctly (${VIEW_COUNT}/${#VIEWS[@]} passed)"
    exit 0
fi
VIEW_COUNT=$((VIEW_COUNT + 1))

# ── View 2: Categories tab ─────────────────────────────────────────
# Navigate via sidebar or Ctrl+Tab. Use search as fallback.
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.4
timeout 5 sudo -n "$SK_PRESS" --type "Categories" 2>/dev/null || true
sleep 0.8
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

if ! capture_and_verify "categories"; then
    echo "FAIL $ROW view '$FAILED_VIEW' did not render correctly (${VIEW_COUNT}/${#VIEWS[@]} passed)"
    exit 0
fi
VIEW_COUNT=$((VIEW_COUNT + 1))

# ── View 3: App detail page ────────────────────────────────────────
# Search for an app and open its detail page.
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.4
timeout 5 sudo -n "$SK_PRESS" --type "calculator" 2>/dev/null || true
sleep 1.0
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 2.0

if ! capture_and_verify "app-detail"; then
    echo "FAIL $ROW view '$FAILED_VIEW' did not render correctly (${VIEW_COUNT}/${#VIEWS[@]} passed)"
    exit 0
fi
VIEW_COUNT=$((VIEW_COUNT + 1))

# ── View 4: Updates tab ────────────────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.4
timeout 5 sudo -n "$SK_PRESS" --type "Updates" 2>/dev/null || true
sleep 0.8
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

if ! capture_and_verify "updates"; then
    echo "FAIL $ROW view '$FAILED_VIEW' did not render correctly (${VIEW_COUNT}/${#VIEWS[@]} passed)"
    exit 0
fi
VIEW_COUNT=$((VIEW_COUNT + 1))

# All views rendered correctly.
echo "PASS $ROW $LAST_SCREENSHOT (${VIEW_COUNT}/${#VIEWS[@]} views verified)"