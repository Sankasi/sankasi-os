#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL306: Read-only ODRS ratings and reviews on the Store app page.
# Verifies on the test machine that when an app with ODRS data is displayed, the star
# rating text (gold colour #FFC107) appears in the expected region of the
# app page header.
#
# PASS criterion (Rule 13): the gold star rating pixels must be present in
# the rating region of the app page — proving the ODRS data was fetched
# and rendered, not just that a command was sent.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL306 <evidence> or FAIL BL306 <reason>

set -euo pipefail

ROW="BL306"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
EVIDENCE_BASE="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR" "$EVIDENCE_BASE"

STORE_BIN="/usr/bin/sankasi-store"
EVIDENCE_FILE="${EVIDENCE_BASE}/bl306_odrs_ratings_$(date +%Y%m%d_%H%M%S).txt"

# ── Helper: take a screenshot and return its path ────────────────────────────
take_screenshot() {
    local before after screenshot
    before=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    /usr/local/bin/sk-press Print
    # Poll for new screenshot up to 5 s (Rule 4).
    local waited=0
    while [ "$waited" -lt 5 ]; do
        sleep 1.0
        after=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
        if [ "$after" -gt "$before" ]; then
            screenshot=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
            echo "$screenshot"
            return
        fi
        waited=$((waited + 1))
    done
    echo ""
}

# ── Helper: count pixels matching a specific RGB colour in a region ──────────
# Uses sk-pixel-count with --color flag to match gold star colour (#FFC107).
count_gold_pixels() {
    local x="$1" y="$2" w="$3" h="$4"
    if command -v sk-pixel-count >/dev/null 2>&1; then
        sk-pixel-count --region "${x},${y},${w},${h}" --color "255,193,7" --tolerance 30 2>/dev/null || echo "0"
    else
        echo "0"
    fi
}

# ── Step 0: record pre-test state ────────────────────────────────────────────
{
    echo "Row: $ROW"
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo ""
} > "$EVIDENCE_FILE"

OLD_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)

# ── Step 1: launch the App Store ─────────────────────────────────────────────
WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$STORE_BIN" </dev/null >/tmp/bl306-store.log 2>&1 &

# Wait up to 10 s for the Store window to appear (Rule 5).
STORE_READY=false
for i in $(seq 1 20); do
    sleep 0.5
    NEW_PIDS=$(ps -eo pid=,comm= 2>/dev/null | awk '$2 ~ /^sankasi-store/ {print $1}' || true)
    for pid in $NEW_PIDS; do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *)
            STORE_READY=true
            break 2
            ;;
        esac
    done
done

if [ "$STORE_READY" = false ]; then
    echo "FAIL $ROW App Store did not launch within 10s (log: $(tail -3 /tmp/bl306-store.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi

echo "Store launched successfully" >> "$EVIDENCE_FILE"

# ── Step 2: search for gnome-calculator (known ODRS component ID) ────────────
# Tab focuses the search box, type the query, press Enter.
/usr/local/bin/sk-press Tab
sleep 0.3
for ch in g n o m e c a l c; do
    /usr/local/bin/sk-press "$ch"
    sleep 0.05
done
sleep 0.3
/usr/local/bin/sk-press Return
sleep 2.0

# Take a screenshot of the search results / app page.
SCREENSHOT=$(take_screenshot)
if [ -z "$SCREENSHOT" ]; then
    echo "FAIL $ROW could not take screenshot after search"
    # Cleanup
    /usr/local/bin/sk-press Alt_L+F4
    sleep 0.5
    for pid in $(ps -eo pid=,comm= 2>/dev/null | awk '$2 ~ /^sankasi-store/ {print $1}'); do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

echo "Screenshot: $SCREENSHOT" >> "$EVIDENCE_FILE"

# ── Step 3: verify gold star rating pixels in the app page header ────────────
# The ODRS rating renders at approximately (mx+100, y_off+122) relative to
# the app page content area. On a 1200×800 window with sidebar ~200px,
# the rating region is roughly at x=300, y=150, w=200, h=30.
# We look for gold (#FFC107) pixels which are the star rating colour.
RATING_X=300
RATING_Y=150
RATING_W=200
RATING_H=30

GOLD_PIXELS=$(count_gold_pixels "$RATING_X" "$RATING_Y" "$RATING_W" "$RATING_H")
echo "Gold pixels in rating region (${RATING_X},${RATING_Y},${RATING_W},${RATING_H}): $GOLD_PIXELS" >> "$EVIDENCE_FILE"

# Also check the session log for ODRS fetch evidence (proves data was fetched).
ODRS_FETCHED=0
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
if [ -f "$SESSION_LOG" ]; then
    if tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep "BL306.*ODRS\|odrs.*fetch\|fetching ODRS" >/dev/null; then
        ODRS_FETCHED=1
        echo "ODRS fetch logged in session.log" >> "$EVIDENCE_FILE"
    fi
fi

# ── Cleanup: close the Store ─────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
for pid in $(ps -eo pid=,comm= 2>/dev/null | awk '$2 ~ /^sankasi-store/ {print $1}'); do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
# PASS requires gold star pixels visible (proves rendering), not just a
# command sent or process running (Rule 13).
if [ "$GOLD_PIXELS" -gt 10 ]; then
    echo "PASS $ROW $EVIDENCE_FILE (gold_pixels=$GOLD_PIXELS, odrs_fetched=$ODRS_FETCHED, screenshot=$SCREENSHOT)"
else
    echo "FAIL $ROW no gold star rating pixels found in app page header (gold_pixels=$GOLD_PIXELS, odrs_fetched=$ODRS_FETCHED)"
    cat "$EVIDENCE_FILE" >&2
    exit 0
fi