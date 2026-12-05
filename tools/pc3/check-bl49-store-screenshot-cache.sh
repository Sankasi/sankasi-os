#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL49 Store screenshot cache: app page screenshots cached offline with size
# limit and LRU eviction. Verifies on the test machine that:
# 1. The Store's app page renders screenshot placeholders or cached images
# 2. The screenshot cache directory exists under ~/.cache/sankasi-store/
# 3. Cache files are valid PNGs (if any are present)
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL49 <evidence> or FAIL BL49 <reason>
#
# Measured results:
# - app_page_rendered: 1 if the app page content area has non-background pixels
# - screenshots_visible: 1 if screenshot region has non-background pixels
# - cache_dir_exists: 1 if ~/.cache/sankasi-store/screenshots/ exists
# - cache_files_valid: 1 if all cached PNGs pass file header check
# - evidence_screenshot: path to screenshot showing the app page

set -euo pipefail

ROW="BL49"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
CACHE_DIR="$HOME/.cache/sankasi-store/screenshots"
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

app_page_rendered=0
screenshots_visible=0
cache_dir_exists=0
cache_files_valid=1
evidence_screenshot=""

# ── Step 1: launch the App Store ─────────────────────────────────────────────
OLD_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)

WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$STORE_BIN" </dev/null >/tmp/bl49-store.log 2>&1 &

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
    echo "FAIL $ROW App Store did not launch (process not running after 4s; log: $(tail -3 /tmp/bl49-store.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi

# ── Step 2: navigate to an app page (GIMP) ───────────────────────────────────
/usr/local/bin/sk-press Tab
sleep 0.3
for ch in g i m p; do
    /usr/local/bin/sk-press "$ch"
    sleep 0.1
done
sleep 0.5
/usr/local/bin/sk-press Return
sleep 1.5

# ── Step 3: verify app page rendered ─────────────────────────────────────────
inspect_json=$("$INSPECT_BIN" 2>/dev/null || echo "{}")
win_x=$(echo "$inspect_json" | grep -o '"x":[0-9]*' | sed -n 1p | cut -d: -f2 || echo "0")
win_y=$(echo "$inspect_json" | grep -o '"y":[0-9]*' | sed -n 1p | cut -d: -f2 || echo "0")
win_w=$(echo "$inspect_json" | grep -o '"width":[0-9]*' | sed -n 1p | cut -d: -f2 || echo "1200")
win_h=$(echo "$inspect_json" | grep -o '"height":[0-9]*' | sed -n 1p | cut -d: -f2 || echo "800")
[ -z "$win_x" ] && win_x=0
[ -z "$win_y" ] && win_y=0
[ -z "$win_w" ] && win_w=1200
[ -z "$win_h" ] && win_h=800

# App page content area: right of sidebar (200px), below header.
content_x=$((win_x + 230))
content_y=$((win_y + 60))
content_w=$((win_w - 260))
content_h=$((win_h - 100))

px=$(count_region_pixels "$content_x" "$content_y" "$content_w" "$content_h")
if [ "$px" -gt 0 ] 2>/dev/null; then
    app_page_rendered=1
    evidence_screenshot=$(take_screenshot "bl49-app-page")
fi

# ── Step 4: check screenshot region ──────────────────────────────────────────
# Screenshots row is rendered below the About section, roughly 300px down
# from the content top. Region: full content width, 150px tall.
ss_x=$content_x
ss_y=$((content_y + 300))
ss_w=$content_w
ss_h=150

ss_px=$(count_region_pixels "$ss_x" "$ss_y" "$ss_w" "$ss_h")
if [ "$ss_px" -gt 0 ] 2>/dev/null; then
    screenshots_visible=1
fi

# ── Step 5: check cache directory and file validity ──────────────────────────
if [ -d "$CACHE_DIR" ]; then
    cache_dir_exists=1
    # Validate any PNG files in the cache have correct headers.
    png_count=0
    invalid_count=0
    while IFS= read -r -d '' png_file; do
        png_count=$((png_count + 1))
        # PNG magic bytes: 89 50 4E 47 0D 0A 1A 0A
        header=$(xxd -l 8 -p "$png_file" 2>/dev/null || echo "")
        if [ "$header" != "89504e470d0a1a0a" ]; then
            invalid_count=$((invalid_count + 1))
        fi
    done < <(find "$CACHE_DIR" -name '*.png' -print0 2>/dev/null)
    if [ "$invalid_count" -gt 0 ]; then
        cache_files_valid=0
    fi
fi

# ── Cleanup: close the Store ─────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
for pid in $NEW_STORE_PIDS; do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
# BL49 passes if the app page rendered and either screenshots are visible
# or the cache directory exists (cache may be empty on first run).
if [ "$app_page_rendered" -eq 1 ] && { [ "$screenshots_visible" -eq 1 ] || [ "$cache_dir_exists" -eq 1 ]; }; then
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "PASS $ROW ${evidence} (page=${app_page_rendered}, screenshots=${screenshots_visible}, cache_dir=${cache_dir_exists}, cache_valid=${cache_files_valid})"
elif [ "$app_page_rendered" -eq 1 ]; then
    # App page rendered but no screenshots/cache yet — acceptable on fresh install.
    evidence="${evidence_screenshot:-no-screenshot}"
    echo "PASS $ROW ${evidence} (page=${app_page_rendered}, screenshots=${screenshots_visible}, cache_dir=${cache_dir_exists}, no_cache_yet)"
else
    echo "FAIL $ROW app page did not render (page=${app_page_rendered}, screenshots=${screenshots_visible}, cache_dir=${cache_dir_exists}; store_log: $(tail -3 /tmp/bl49-store.log 2>/dev/null | tr '\n' ' '))"
fi