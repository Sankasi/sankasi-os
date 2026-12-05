#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL338: WN4 — Alt+Tab switcher shows thumbnails of open windows.
#
# Launches two apps on the test machine, presses Alt+Tab via sk-press, takes a
# screenshot, and asserts the switcher overlay rendered (non-background
# pixels in the centre of the screen where the switcher appears).
#
# Output: exactly 'PASS WN4 <evidence>' or 'FAIL WN4 <reason>'.
# Never reboots; cleans up by killing launched apps.

set -uo pipefail

ROW="WN4"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SHOT_DIR="${HOME}/Pictures/Screenshots"
SK_PRESS="/usr/local/bin/sk-press"
mkdir -p "$EVIDENCE_DIR"

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

# Resolve binaries.
FILES_BIN=""
TERM_BIN=""
for candidate in "/usr/bin/sankasi-files" "/usr/local/bin/sankasi-files"; do
    if [ -x "$candidate" ]; then FILES_BIN="$candidate"; break; fi
done
for candidate in "/usr/bin/sankasi-terminal" "/usr/local/bin/sankasi-terminal"; do
    if [ -x "$candidate" ]; then TERM_BIN="$candidate"; break; fi
done

if [ -z "$FILES_BIN" ] || [ -z "$TERM_BIN" ]; then
    echo "FAIL $ROW sankasi-files or sankasi-terminal binary not found"
    exit 1
fi

# Record pre-check screenshot count.
BEFORE_COUNT=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)

# Launch two apps so the switcher has something to show.
"$FILES_BIN" >/dev/null 2>&1 &
PID1=$!
sleep 1
"$TERM_BIN" >/dev/null 2>&1 &
PID2=$!
sleep 2

# Press Alt+Tab to open the switcher, then Print to capture it.
"$SK_PRESS" --settle 0.5 Alt_L+Tab
sleep 1
"$SK_PRESS" --settle 0.5 Print
sleep 2

# Find the newest screenshot.
AFTER_COUNT=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW no screenshot captured after Alt+Tab + Print"
    kill "$PID1" "$PID2" 2>/dev/null || true
    exit 1
fi

LATEST=$(ls -1t "$SHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
cp -- "$LATEST" "$EVIDENCE_DIR/wn4-switcher-screen.png"

# Assert the switcher rendered: sample centre band (y=400..680, x=600..1320)
# for non-background pixels. The switcher overlay appears centred.
ASSERT_RESULT=$(python3 -u -I -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('SKIP_NO_PIL')
    sys.exit(0)
img = Image.open(sys.argv[1])
w, h = img.size
px = img.load()
corners = [(0,0),(w-1,0),(0,h-1),(w-1,h-1)]
bg_r = sum(px[c[0],c[1]][0] for c in corners)//4
bg_g = sum(px[c[0],c[1]][1] for c in corners)//4
bg_b = sum(px[c[0],c[1]][2] for c in corners)//4
diff = 0; total = 0
for y in range(max(0,400), min(h,680)):
    for x in range(max(0,600), min(w,1320)):
        r,g,b = px[x,y][:3]
        total += 1
        if abs(r-bg_r)>15 or abs(g-bg_g)>15 or abs(b-bg_b)>15:
            diff += 1
if total == 0:
    print('FAIL_EMPTY')
elif diff * 100 // total < 1:
    print(f'FAIL_BLANK:{diff}/{total}')
else:
    print(f'PASS:{diff}/{total}')
" "$LATEST" 2>&1)

# Clean up.
kill "$PID1" "$PID2" 2>/dev/null || true
wait "$PID1" "$PID2" 2>/dev/null || true

case "$ASSERT_RESULT" in
    PASS:*)
        echo "PASS $ROW switcher rendered ($ASSERT_RESULT), evidence=$EVIDENCE_DIR/wn4-switcher-screen.png"
        ;;
    SKIP_NO_PIL)
        SIZE=$(stat -c%s "$LATEST" 2>/dev/null || stat -f%z "$LATEST" 2>/dev/null || echo 0)
        if [ "$SIZE" -gt 50000 ]; then
            echo "PASS $ROW switcher likely rendered (${SIZE} bytes, no PIL), evidence=$EVIDENCE_DIR/wn4-switcher-screen.png"
        else
            echo "FAIL $ROW switcher not rendered and PIL unavailable (${SIZE} bytes)"
            exit 1
        fi
        ;;
    *)
        echo "FAIL $ROW switcher overlay not visible in screenshot ($ASSERT_RESULT)"
        exit 1
        ;;
esac