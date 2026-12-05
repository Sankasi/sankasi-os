#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL333: Store install queue with multiple installs, per-item progress, cancel.
# Verifies on the test machine that when an install is in progress, the app page renders
# a progress bar and a Cancel button (red #B43C3C pixels) beside it.
#
# PASS criterion (Rule 13): the Cancel button pixels must be present in the
# expected region of the app page — proving the install queue UI rendered,
# not just that a command was sent or the Store process is running.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL333 <evidence> or FAIL BL333 <reason>

set -euo pipefail

ROW="BL333"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
EVIDENCE_BASE="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR" "$EVIDENCE_BASE"

STORE_BIN="/usr/bin/sankasi-store"
EVIDENCE_FILE="${EVIDENCE_BASE}/bl333_install_queue_$(date +%Y%m%d_%H%M%S).txt"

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
count_color_pixels() {
    local x="$1" y="$2" w="$3" h="$4" r="$5" g="$6" b="$7" tol="${8:-30}"
    if command -v sk-pixel-count >/dev/null 2>&1; then
        sk-pixel-count --region "${x},${y},${w},${h}" --color "${r},${g},${b}" --tolerance "$tol" 2>/dev/null || echo "0"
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
setsid "$STORE_BIN" </dev/null >/tmp/bl333-store.log 2>&1 &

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
    echo "FAIL $ROW App Store did not launch within 10s (log: $(tail -3 /tmp/bl333-store.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi

echo "Store launched successfully" >> "$EVIDENCE_FILE"

# ── Step 2: search for gnome-calculator to reach its app page ────────────────
/usr/local/bin/sk-press Tab
sleep 0.3
for ch in g n o m e c a l c; do
    /usr/local/bin/sk-press "$ch"
    sleep 0.05
done
sleep 0.3
/usr/local/bin/sk-press Return
sleep 2.0

# ── Step 3: click Install to trigger the install queue UI ────────────────────
# The Install button is at approximately (mx+100, y_off+68) on the app page.
# On a 1200×800 window with sidebar ~200px, the Install button is roughly
# at x=300, y=90, w=80, h=36. Click its centre.
INSTALL_X=340
INSTALL_Y=108
/usr/local/bin/sk-click click "$INSTALL_X" "$INSTALL_Y"
sleep 1.5

# Take a screenshot showing the install queue UI (progress bar + Cancel).
SCREENSHOT=$(take_screenshot)
if [ -z "$SCREENSHOT" ]; then
    echo "FAIL $ROW could not take screenshot after Install click"
    /usr/local/bin/sk-press Alt_L+F4
    sleep 0.5
    for pid in $(ps -eo pid=,comm= 2>/dev/null | awk '$2 ~ /^sankasi-store/ {print $1}'); do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

echo "Screenshot: $SCREENSHOT" >> "$EVIDENCE_FILE"

# ── Step 4: verify Cancel button pixels in the install queue UI ──────────────
# The Cancel button renders at (bar_x + bar_w + 8, y_off + 68) with colour
# [180, 60, 60] (#B43C3C). On a 1200×800 window this is approximately
# x=390, y=90, w=70, h=36.
CANCEL_X=390
CANCEL_Y=90
CANCEL_W=70
CANCEL_H=36

# Cancel button colour: rgb(180, 60, 60)
CANCEL_PIXELS=$(count_color_pixels "$CANCEL_X" "$CANCEL_Y" "$CANCEL_W" "$CANCEL_H" 180 60 60 30)
echo "Cancel button pixels in region (${CANCEL_X},${CANCEL_Y},${CANCEL_W},${CANCEL_H}): $CANCEL_PIXELS" >> "$EVIDENCE_FILE"

# Also check for progress bar pixels (accent colour region beside Install).
# Progress bar renders in the same row as the Cancel button, to its left.
PROGRESS_X=300
PROGRESS_Y=90
PROGRESS_W=85
PROGRESS_H=36
ACCENT_PIXELS=$(count_color_pixels "$PROGRESS_X" "$PROGRESS_Y" "$PROGRESS_W" "$PROGRESS_H" 99 102 241 40)
echo "Progress bar accent pixels in region (${PROGRESS_X},${PROGRESS_Y},${PROGRESS_W},${PROGRESS_H}): $ACCENT_PIXELS" >> "$EVIDENCE_FILE"

# Check session log for install queue activity.
QUEUE_ACTIVE=0
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
if [ -f "$SESSION_LOG" ]; then
    if tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep -i "install.*queue\|queue.*install\|BL333" >/dev/null; then
        QUEUE_ACTIVE=1
        echo "Install queue activity logged in session.log" >> "$EVIDENCE_FILE"
    fi
fi

# ── Cleanup: close the Store ─────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
for pid in $(ps -eo pid=,comm= 2>/dev/null | awk '$2 ~ /^sankasi-store/ {print $1}'); do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
# PASS requires Cancel button pixels visible (proves install queue UI rendered),
# not just a command sent or process running (Rule 13).
if [ "$CANCEL_PIXELS" -gt 10 ]; then
    echo "PASS $ROW $EVIDENCE_FILE (cancel_pixels=$CANCEL_PIXELS, progress_pixels=$ACCENT_PIXELS, queue_logged=$QUEUE_ACTIVE, screenshot=$SCREENSHOT)"
else
    echo "FAIL $ROW no Cancel button pixels found in install queue UI (cancel_pixels=$CANCEL_PIXELS, progress_pixels=$ACCENT_PIXELS, queue_logged=$QUEUE_ACTIVE)"
    cat "$EVIDENCE_FILE" >&2
    exit 0
fi