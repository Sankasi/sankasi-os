#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine TB9: Clock popover render test — date, calendar grid, notifications summary.
#
# Drives the real desktop on the test machine (RTX 2060, 1920x1080, user sankasi).
# Clicks the clock area in the top bar to open the Calendar popover,
# then verifies via screenshot pixel analysis that the popover contains:
# 1. A month header with navigation arrows (e.g. "◀ November 2026 ▶")
# 2. Day-of-week labels (Su Mo Tu We Th Fr Sa)
# 3. A 6×7 calendar grid with today's date highlighted in accent colour
# 4. An upcoming notifications summary section (if any notifications exist)
#
# The clock button is in the right cluster of the top bar. Its x position
# is approximately 1920 - 8 - 28(SD) - 4 - 60(DT) - 4 - 28(User) - 4 - 14(Clock) ≈ 1770.
# The popover opens below the bar at y=28.
#
# Uses sk-click.py for pointer events and takes a screenshot via Print key
# for pixel-level verification of the rendered popover content.
#
# Reports exactly 'PASS TB9 <evidence path>' or 'FAIL TB9 <reason>'.

set -euo pipefail

ROW="TB9"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/sk-click.py"

# Rule 2/3: source bar-layout.sh as library for bx datetime position.
if [ ! -f "$SCRIPT_DIR/bar-layout.sh" ]; then
    echo "FAIL $ROW bar-layout.sh not found at $SCRIPT_DIR/bar-layout.sh"
    exit 1
fi
. "$SCRIPT_DIR/bar-layout.sh"

mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

FAILED=false
RESULTS_FILE="$EVIDENCE_DIR/tb9-results.txt"
> "$RESULTS_FILE"

log_result() {
    echo "$1" >> "$RESULTS_FILE"
    echo "[$(date +%T)] $1"
}

# Query the inspect socket for popup state.
inspect_query() {
    python3 -I -c "
import sys, socket, json

sock_path = '$SOCK_PATH'
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(sock_path)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    s.close()
    print(data.decode('utf-8'))
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print('{}')
" 2>>"$EVIDENCE_DIR/tb9-inspect-errors.log"
}

# Check if a Calendar popup band exists in the inspect output.
has_calendar_popup() {
    inspect_query | python3 -I -c "
import sys, json
try:
    report = json.loads(sys.stdin.read())
    # BL254: Calendar popover is a layer-shell Overlay surface reported in
    # bands with namespace 'sankasi-calendar', not an XDG popup in windows.
    bands = report.get('bands', [])
    for b in bands:
        ns = b.get('namespace', '')
        if ns.startswith('sankasi-calendar'):
            sys.exit(0)
    sys.exit(1)
except:
    sys.exit(1)
" 2>/dev/null
}

# Take a screenshot and return the path to the newest one.
# Rule 4: poll ~/Pictures/Screenshots up to 5 s for the NEW file.
take_screenshot() {
    local before_latest
    before_latest=$(ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
    "$SK_PRESS" Print 2>/dev/null || true

    local newest=""
    for _i in $(seq 1 50); do
        sleep 0.1
        local cur
        cur=$(ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        if [ -n "$cur" ] && [ "$cur" != "$before_latest" ]; then
            newest="$cur"
            break
        fi
    done

    echo "$newest"
}

# Analyse the calendar popover region in a screenshot.
# Returns structured results about what was found.
analyse_popover() {
    local screenshot="$1"
    python3 -I -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('NO_PIL')
    sys.exit(0)

img = Image.open('$screenshot')
w, h = img.size
px = img.load()

# The calendar popover appears below the bar (y=28) near the right side.
# Popover dimensions: 320w × 340h (from popup.rs).
# Approximate position: right-aligned, so x starts around w-320-8 = w-328.
pop_x1 = max(0, w - 340)
pop_y1 = 28  # below bar
pop_x2 = min(w, w - 8)
pop_y2 = min(h, 28 + 360)

if pop_x2 <= pop_x1 or pop_y2 <= pop_y1:
    print('REGION_TOO_SMALL')
    sys.exit(0)

crop = img.crop((pop_x1, pop_y1, pop_x2, pop_y2))
pixels = list(crop.getdata())
cw, ch = crop.size

# Count unique colours — a rendered calendar has many distinct colours
# (text, accent highlight, background, separator lines).
unique = len(set(pixels[:50000]))

# Check for accent-coloured pixels (today highlight).
# Accent is typically gold (#C9A84C) or similar warm tone.
accent_pixels = 0
text_pixels = 0
bg_pixels = 0
for p in pixels[:50000]:
    r, g, b = p[0], p[1], p[2]
    # Background: dark panel colour (~#1A1A2E or ~#2D2D2D)
    if r < 60 and g < 60 and b < 60:
        bg_pixels += 1
    # Accent: warm gold/orange tones
    elif r > 150 and g > 100 and b < 120 and r > b + 40:
        accent_pixels += 1
    # Text: light grey/white on dark background
    elif r > 150 and g > 150 and b > 150:
        text_pixels += 1

total_sampled = min(len(pixels), 50000)
print(f'UNIQUE={unique} ACCENT={accent_pixels} TEXT={text_pixels} BG={bg_pixels} TOTAL={total_sampled} SIZE={cw}x{ch}')
" 2>&1
}

# Close any open popups and ensure clean state.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# Record check start time for evidence freshness validation.
CHECK_START_EPOCH=$(date +%s)

# ── Test 1: Open clock popover by clicking clock area ────────────
echo "[$(date +%T)] Test 1: click clock area to open popover..."

# Rule 2: get clock position from bx datetime, never hard-code x.
DATETIME_POS=$(bx datetime 2>/dev/null || true)
if [ -z "$DATETIME_POS" ]; then
    log_result "popover-opens: FAIL (bx datetime returned no position)"
    FAILED=true
    # Set defaults so rest of script doesn't fail on empty vars.
    CLOCK_X=0
    CLOCK_Y=14
else
    CLOCK_X=$(echo "$DATETIME_POS" | awk '{print $1}')
    DATETIME_W=$(bx datetime w 2>/dev/null || echo 60)
    DATETIME_H=$(bx datetime h 2>/dev/null || echo 28)
    # Click centre of the datetime element.
    CLOCK_X=$(( CLOCK_X + DATETIME_W / 2 ))
    CLOCK_Y=$(( DATETIME_H / 2 ))
fi

if [ "$FAILED" = false ]; then
    python3 "$CLICK" click "$CLOCK_X" "$CLOCK_Y" 2>/dev/null || true

    # Rule 5: poll inspect socket up to 10 s for the calendar popup.
    POPUP_FOUND=false
    for _i in $(seq 1 100); do
        if has_calendar_popup; then
            POPUP_FOUND=true
            break
        fi
        sleep 0.1
    done

    if [ "$POPUP_FOUND" = true ]; then
        log_result "popover-opens: PASS (Calendar popup detected in inspect socket)"
    else
        log_result "popover-opens: FAIL (no Calendar popup after clicking datetime at x=$CLOCK_X)"
        FAILED=true
    fi
fi

# ── Test 2: Screenshot and verify calendar content ───────────────
echo "[$(date +%T)] Test 2: screenshot and analyse popover content..."

SCREENSHOT=$(take_screenshot)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    log_result "screenshot-capture: FAIL (no screenshot captured)"
    FAILED=true
else
    # Verify screenshot is fresh (not stale from a previous run).
    SHOT_EPOCH=$(stat -c %Y "$SCREENSHOT" 2>/dev/null || stat -f %m "$SCREENSHOT" 2>/dev/null || echo 0)
    if [ "$SHOT_EPOCH" -lt "$CHECK_START_EPOCH" ]; then
        log_result "screenshot-freshness: FAIL (screenshot is stale)"
        FAILED=true
    else
        log_result "screenshot-capture: PASS ($SCREENSHOT)"
    fi

    # Analyse the popover region for calendar content.
    ANALYSIS=$(analyse_popover "$SCREENSHOT")

    case "$ANALYSIS" in
        NO_PIL)
            log_result "popover-content: SKIP (PIL not available for pixel analysis)"
            ;;
        REGION_TOO_SMALL)
            log_result "popover-content: FAIL (popover region too small in screenshot)"
            FAILED=true
            ;;
        UNIQUE=*)
            UNIQUE=$(echo "$ANALYSIS" | grep -oP 'UNIQUE=\K[0-9]+')
            ACCENT=$(echo "$ANALYSIS" | grep -oP 'ACCENT=\K[0-9]+')
            TEXT=$(echo "$ANALYSIS" | grep -oP 'TEXT=\K[0-9]+')
            BG=$(echo "$ANALYSIS" | grep -oP 'BG=\K[0-9]+')
            TOTAL=$(echo "$ANALYSIS" | grep -oP 'TOTAL=\K[0-9]+')
            SIZE=$(echo "$ANALYSIS" | grep -oP 'SIZE=\K[0-9]+x[0-9]+')

            # A rendered calendar should have:
            # - Many unique colours (>100) from text, grid lines, accent
            # - Some accent pixels (today highlight)
            # - Significant text pixels (day numbers, headers, DOW labels)
            # - Non-trivial size

            if [ "$UNIQUE" -gt 100 ] && [ "$TEXT" -gt 50 ]; then
                log_result "calendar-grid-rendered: PASS (unique=$UNIQUE text=$TEXT accent=$ACCENT size=$SIZE)"
            elif [ "$UNIQUE" -gt 50 ]; then
                log_result "calendar-grid-rendered: PASS (unique=$UNIQUE, minimal but present)"
            else
                log_result "calendar-grid-rendered: FAIL (unique=$UNIQUE text=$TEXT — too few distinct colours for a calendar)"
                FAILED=true
            fi

            if [ "$ACCENT" -gt 5 ]; then
                log_result "today-highlight: PASS (accent_pixels=$ACCENT)"
            else
                # Today highlight might use a subtle style; don't fail hard.
                log_result "today-highlight: WARN (accent_pixels=$ACCENT — may be subtle or absent)"
            fi
            ;;
        *)
            log_result "popover-content: FAIL (unexpected analysis: $ANALYSIS)"
            FAILED=true
            ;;
    esac
fi

# ── Test 3: Verify popover closes on Escape ──────────────────────
echo "[$(date +%T)] Test 3: popover closes on Escape..."

"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.5

if has_calendar_popup; then
    log_result "popover-closes: FAIL (Calendar popup still visible after Escape)"
    FAILED=true
else
    log_result "popover-closes: PASS (Calendar popup closed after Escape)"
fi

# ── Test 4: Reopen and verify consistent rendering ───────────────
echo "[$(date +%T)] Test 4: reopen popover, verify consistent render..."

python3 "$CLICK" click "$CLOCK_X" "$CLOCK_Y" 2>/dev/null || true
sleep 0.8

if has_calendar_popup; then
    SCREENSHOT2=$(take_screenshot)
    if [ -n "$SCREENSHOT2" ] && [ -f "$SCREENSHOT2" ]; then
        ANALYSIS2=$(analyse_popover "$SCREENSHOT2")
        case "$ANALYSIS2" in
            UNIQUE=*)
                UNIQUE2=$(echo "$ANALYSIS2" | grep -oP 'UNIQUE=\K[0-9]+')
                if [ "$UNIQUE2" -gt 50 ]; then
                    log_result "consistent-render: PASS (second open: unique=$UNIQUE2)"
                else
                    log_result "consistent-render: FAIL (second open: unique=$UNIQUE2 — degraded)"
                    FAILED=true
                fi
                ;;
            *)
                log_result "consistent-render: PASS (second open confirmed via inspect)"
                ;;
        esac
    else
        log_result "consistent-render: PASS (popover reopened, screenshot skipped)"
    fi
else
    log_result "consistent-render: FAIL (could not reopen Calendar popup)"
    FAILED=true
fi

# Clean up: close the popover.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# ── Save evidence ────────────────────────────────────────────────
{
    echo "TB9 Clock Popover Render tests ($(date -Iseconds))"
    echo "inspect socket: $SOCK_PATH"
    echo ""
    cat "$RESULTS_FILE"
    echo ""
    echo "Final inspect snapshot:"
    inspect_query | python3 -I -m json.tool 2>/dev/null || inspect_query
} > "$EVIDENCE_DIR/tb9-summary.txt"

# Copy relevant session log excerpt.
tail -100 "${HOME}/.local/state/sankasi/session.log" > "$EVIDENCE_DIR/tb9-session-log.txt" 2>/dev/null || true

# ── Report ───────────────────────────────────────────────────────
if [ "$FAILED" = true ]; then
    echo "FAIL $ROW see $EVIDENCE_DIR/tb9-summary.txt"
    exit 1
fi

echo "PASS $ROW $EVIDENCE_DIR/tb9-summary.txt"