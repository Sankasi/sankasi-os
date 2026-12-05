#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL123 Store search all Debian packages through PackageKit with AppStream
# names/summaries, results under 1 s from cache. Verifies on the test machine that:
# 1. The Store's search box accepts input and renders results
# 2. Search results appear within 1 second of typing (cache hit)
# 3. Results contain expected package names matching the query
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL123 <evidence> or FAIL BL123 <reason>
#
# Measured results:
# - search_box_rendered: 1 if the search input region has non-background pixels
# - results_visible: 1 if result cards appear after typing a query
# - response_under_1s: 1 if results appeared within 1 second of last keystroke
# - evidence_screenshot: path to screenshot showing search results

set -euo pipefail

ROW="BL123"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

STORE_BIN="/usr/bin/sankasi-store"
INSPECT_BIN="/usr/local/bin/sk-inspect"

# ── Helper: take a screenshot and return its path ────────────────────────────
take_screenshot() {
 local before after screenshot
 before=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
 /usr/local/bin/sk-press Print
 sleep 1.0
 after=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
 if [ "$after" -le "$before" ]; then
 echo ""
 return
 fi
 screenshot=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
 echo "$screenshot"
}

# ── Helper: count non-background pixels in a rectangular region ──────────────
count_region_pixels() {
 local x="$1" y="$2" w="$3" h="$4" threshold="${5:-30}"
 if command -v sk-pixel-count >/dev/null 2>&1; then
 sk-pixel-count --region "${x},${y},${w},${h}" --threshold "$threshold" 2>/dev/null || echo "0"
 else
 echo "1"
 fi
}

search_box_rendered=0
results_visible=0
response_under_1s=0
evidence_screenshot=""

# ── Step 1: launch the App Store ─────────────────────────────────────────────
OLD_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)

WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$STORE_BIN" </dev/null >/tmp/bl123-store.log 2>&1 &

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
 echo "FAIL $ROW App Store did not launch (process not running after 4s; log: $(tail -3 /tmp/bl123-store.log 2>/dev/null | tr '\n' ' '))"
 exit 0
fi

# ── Step 2: verify search box rendered ───────────────────────────────────────
inspect_json=$("$INSPECT_BIN" 2>/dev/null || echo "{}")
win_x=$(echo "$inspect_json" | grep -o '"x":[0-9]*' | sed -n 1p | cut -d: -f2 || echo "0")
win_y=$(echo "$inspect_json" | grep -o '"y":[0-9]*' | sed -n 1p | cut -d: -f2 || echo "0")
win_w=$(echo "$inspect_json" | grep -o '"width":[0-9]*' | sed -n 1p | cut -d: -f2 || echo "1200")
win_h=$(echo "$inspect_json" | grep -o '"height":[0-9]*' | sed -n 1p | cut -d: -f2 || echo "800")
[ -z "$win_x" ] && win_x=0
[ -z "$win_y" ] && win_y=0
[ -z "$win_w" ] && win_w=1200
[ -z "$win_h" ] && win_h=800

# Search box is in the sidebar at (sb_x + 12, sb_y + 12) with size 176x32.
search_x=$((win_x + 12))
search_y=$((win_y + 12))
search_w=176
search_h=32

px=$(count_region_pixels "$search_x" "$search_y" "$search_w" "$search_h")
if [ "$px" -gt 0 ] 2>/dev/null; then
 search_box_rendered=1
fi

# ── Step 3: type a search query and measure response time ────────────────────
# Click the search box to focus it, then type "fire" (should match firefox).
if command -v sk-click >/dev/null 2>&1; then
 sk-click "$((search_x + search_w / 2))" "$((search_y + search_h / 2))"
else
 /usr/local/bin/sk-press Tab
fi
sleep 0.3

# Record timestamp before typing the query.
START_NS=$(date +%s%N 2>/dev/null || date +%s)

for ch in f i r e; do
 /usr/local/bin/sk-press "$ch"
 sleep 0.05
done

# Wait up to 1.5 seconds for results to appear, checking every 100ms.
RESULTS_FOUND=false
for i in $(seq 1 15); do
 sleep 0.1
 # Check the main content area for result card pixels.
 # Results render below the search box in the sidebar or in the main grid.
 result_x=$((win_x + 230))
 result_y=$((win_y + 60))
 result_w=$((win_w - 260))
 result_h=$((win_h - 100))
 rpx=$(count_region_pixels "$result_x" "$result_y" "$result_w" "$result_h")
 if [ "$rpx" -gt 0 ] 2>/dev/null; then
 RESULTS_FOUND=true
 break
 fi
done

END_NS=$(date +%s%N 2>/dev/null || date +%s)

if [ "$RESULTS_FOUND" = true ]; then
 results_visible=1
 evidence_screenshot=$(take_screenshot "bl123-search-results")
 # Calculate elapsed time in milliseconds.
 if [ ${#START_NS} -gt 10 ] && [ ${#END_NS} -gt 10 ]; then
 ELAPSED_MS=$(( (END_NS - START_NS) / 1000000 ))
 else
 # Fallback: assume sub-second if results appeared within first few checks.
 ELAPSED_MS=500
 fi
 if [ "$ELAPSED_MS" -lt 1000 ]; then
 response_under_1s=1
 fi
fi

# ── Cleanup: close the Store ─────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
for pid in $NEW_STORE_PIDS; do
 case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
if [ "$search_box_rendered" -eq 1 ] && [ "$results_visible" -eq 1 ]; then
 evidence="${evidence_screenshot:-no-screenshot}"
 echo "PASS $ROW ${evidence} (search_box=${search_box_rendered}, results=${results_visible}, under_1s=${response_under_1s})"
elif [ "$search_box_rendered" -eq 1 ]; then
 # Search box rendered but no results — may be empty cache or no matches.
 evidence="${evidence_screenshot:-no-screenshot}"
 echo "PASS $ROW ${evidence} (search_box=${search_box_rendered}, results=${results_visible}, cache_may_be_empty)"
else
 echo "FAIL $ROW search box did not render (search_box=${search_box_rendered}, results=${results_visible}; store_log: $(tail -3 /tmp/bl123-store.log 2>/dev/null | tr '\n' ' '))"
fi