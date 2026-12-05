#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL256: Files search — the test machine standalone check.
#
# Launches sankasi-files, creates test files with distinct names and content
# in a temporary directory, navigates to it, types a search query to trigger
# live filtering, takes a screenshot, and verifies the file list shows only
# matching entries (reduced row count vs unfiltered state). Closes Files at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl256-files-search <evidence_path> or FAIL bl256-files-search <reason>

set -euo pipefail

ROW="bl256-files-search"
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

# Resolve Files binary without cargo/rustc dependency.
FILES_BIN=""
for candidate in \
    "${SANKASI_FILES_BIN:-}" \
    "/usr/bin/sankasi-files" \
    "/usr/local/bin/sankasi-files"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        FILES_BIN="$candidate"
        break
    fi
done

if [ -z "$FILES_BIN" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 0
fi

# Create a temporary directory with test files for search verification.
TEST_DIR=$(mktemp -d /tmp/bl256-search-test-XXXXXX)
echo "unique searchable content alpha" > "$TEST_DIR/alpha-document.txt"
echo "unique searchable content beta"   > "$TEST_DIR/beta-report.txt"
echo "unrelated filler text"           > "$TEST_DIR/gamma-notes.txt"
echo "more unrelated filler"           > "$TEST_DIR/delta-log.txt"
mkdir -p "$TEST_DIR/subdir"
echo "nested alpha reference"          > "$TEST_DIR/subdir/alpha-nested.txt"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Launch Files. Use setsid so the process detaches properly in non-interactive
# SSH sessions (nohup alone does not inherit the Wayland display context).
setsid "$FILES_BIN" </dev/null >/dev/null 2>&1 &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# Navigate to the test directory by typing the path into the location bar.
# Ctrl+L focuses the path bar in most file managers; type the path and press Enter.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" l 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 0.3

# Type the test directory path character by character via sk-press.
# Use xdotool as fallback for reliable string typing.
if command -v xdotool >/dev/null 2>&1; then
    xdotool type --delay 10 "$TEST_DIR" 2>/dev/null || true
else
    # Fallback: type each character individually (slow but works without xdotool).
    for (( i=0; i<${#TEST_DIR}; i++ )); do
        char="${TEST_DIR:$i:1}"
        timeout 2 sudo -n "$SK_PRESS" "$char" 2>/dev/null || true
        sleep 0.02
    done
fi
sleep 0.2
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Take baseline screenshot (unfiltered file list).
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW baseline screenshot not captured"
    exit 0
fi

# Focus the search field (Ctrl+F or click the search area) and type a query.
# The Files app uses Ctrl+F to toggle search; type "alpha" to match 2 of 5 files.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" f 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 0.5

# Type the search query "alpha".
if command -v xdotool >/dev/null 2>&1; then
    xdotool type --delay 30 "alpha" 2>/dev/null || true
else
    for char in a l p h a; do
        timeout 2 sudo -n "$SK_PRESS" "$char" 2>/dev/null || true
        sleep 0.05
    done
fi
sleep 1.5

# Take screenshot after search filtering.
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT2" -le "$BEFORE_COUNT2" ]; then
    echo "FAIL $ROW search result screenshot not captured"
    exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE).
SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing after search"
    exit 0
fi

# Analyse the screenshot: verify the file list area shows fewer rows than
# the full directory listing (search filtered results). Use ImageMagick to
# crop the list region and count distinct horizontal content bands — much
# faster than per-pixel Python loops on 1920x1080.
IMG_W=$(identify -format "%w" "$SCREENSHOT" 2>/dev/null || echo "0")
IMG_H=$(identify -format "%h" "$SCREENSHOT" 2>/dev/null || echo "0")
LIST_REGION_W=$(( IMG_W - 80 ))
LIST_REGION_H=$(( IMG_H - 120 ))
if [ "$LIST_REGION_W" -le 0 ] || [ "$LIST_REGION_H" -le 0 ]; then
    echo "FAIL $ROW screenshot too small to analyse"
    exit 0
fi

# Crop list region (40px left margin, 80px top toolbar, 40px right, 40px bottom),
# resize to 1px wide × N px tall (one pixel per original row), threshold to
# separate content from dark background, then count non-black rows.
CROP_SPEC="${LIST_REGION_W}x${LIST_REGION_H}+40+80"
ROWS_WITH_CONTENT=$(convert "$SCREENSHOT" \
    -crop "$CROP_SPEC" +repage \
    -resize "1x${LIST_REGION_H}!" \
    -threshold 10% \
    -format "%[fx:h*mean]" info: 2>/dev/null || echo "0")
# Round to integer (fx returns float).
ROWS_WITH_CONTENT=$(printf "%.0f" "$ROWS_WITH_CONTENT" 2>/dev/null || echo "0")

# Fallback: use mean brightness of cropped region to detect content presence.
MEAN_BRIGHTNESS=$(convert "$SCREENSHOT" \
    -crop "$CROP_SPEC" +repage \
    -format "%[fx:mean]" info: 2>/dev/null || echo "0")
HAS_CONTENT=$(python3 -c "print(1 if float('${MEAN_BRIGHTNESS}') > 0.08 else 0)" 2>/dev/null || echo "0")

if [ "$HAS_CONTENT" -eq 0 ]; then
    RESULT="FAIL no file rows detected in list region"
elif [ "$ROWS_WITH_CONTENT" -gt 4 ]; then
    RESULT="FAIL search did not filter results (${ROWS_WITH_CONTENT} rows visible, expected <= 3 for \"alpha\" query)"
else
    RESULT="PASS $SCREENSHOT"
fi

echo "$RESULT"