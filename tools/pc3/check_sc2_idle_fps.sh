#!/usr/bin/env bash
# SC2: idle fps from compositor fps_log after 20 s settle, plus damage assertion.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# fps_log format (one line per second):
# row919: fps_log gpu frames=N desktop_on_cpu=N loops=N composed=N ... shown=N damage_px=N
#
# Three checks:
# 1. Idle: shown=0 and composed=0 for 10 consecutive lines after 20 s settle.
# 2. Damage bounds: after idle settles, trigger a small known change (cursor move)
#    and assert damage_px stays within the cursor region size + margin while
#    composed>0. This proves only changed regions are redrawn, not full frames.
# 3. Damage non-zero: at least one line with composed>0 must have damage_px>0,
#    proving the damage tracking actually detected the change.
#
# Output: PASS SC2 <evidence path> or FAIL SC2 <reason>

set -euo pipefail

ROW="SC2"
FPS_LOG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/fps_log"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
EVIDENCE="$EVIDENCE_DIR/sc2_idle_fps_$(date +%Y%m%d_%H%M%S).txt"
SETTLE_SECONDS=20
REQUIRED_CONSECUTIVE=10
FULL_OUTPUT_PX=$((1920 * 1080))  # 2073600

# Cursor move damage budget: a 24x24 cursor moving ~100px damages roughly
# (24+100)*(24+100) = 15376 px. Allow 4x margin for anti-aliasing, shadow,
# and scale factors: 61504 px (~3% of 1080p). Anything above this means
# the compositor is redrawing more than the changed region.
CURSOR_DAMAGE_BUDGET=65000

mkdir -p "$EVIDENCE_DIR"

if [[ ! -f "$FPS_LOG" ]]; then
 echo "FAIL $ROW fps_log not found at $FPS_LOG (compositor may not be running)"
 exit 1
fi

# --- Check 1: idle settle ---
echo "Waiting ${SETTLE_SECONDS}s for idle settle..." >&2
sleep "$SETTLE_SECONDS"

TAIL_LINES=$(tail -n "$REQUIRED_CONSECUTIVE" "$FPS_LOG")
LINE_COUNT=$(echo "$TAIL_LINES" | wc -l)

if (( LINE_COUNT < REQUIRED_CONSECUTIVE )); then
 echo "FAIL $ROW fps_log has only $LINE_COUNT lines (need $REQUIRED_CONSECUTIVE)"
 exit 1
fi

ALL_SHOWN_ZERO=true
ALL_COMPOSED_ZERO=true
MAX_SHOWN=0
MAX_COMPOSED=0
PARSE_ERRORS=0

while IFS= read -r line; do
 shown=$(echo "$line" | grep -oP 'shown=\K[0-9]+' || true)
 composed=$(echo "$line" | grep -oP 'composed=\K[0-9]+' || true)

 if [[ -z "$shown" || -z "$composed" ]]; then
 PARSE_ERRORS=$((PARSE_ERRORS + 1))
 continue
 fi

 if (( shown > 0 )); then
 ALL_SHOWN_ZERO=false
 if (( shown > MAX_SHOWN )); then MAX_SHOWN=$shown; fi
 fi
 if (( composed > 0 )); then
 ALL_COMPOSED_ZERO=false
 if (( composed > MAX_COMPOSED )); then MAX_COMPOSED=$composed; fi
 fi
done <<< "$TAIL_LINES"

IDLE_PASS=true
IDLE_FAIL_REASON=""
if (( PARSE_ERRORS > 0 )); then
 IDLE_PASS=false
 IDLE_FAIL_REASON="could not parse $PARSE_ERRORS of $REQUIRED_CONSECUTIVE fps_log lines"
elif ! $ALL_SHOWN_ZERO || ! $ALL_COMPOSED_ZERO; then
 IDLE_PASS=false
 IDLE_FAIL_REASON="idle not settled: max_shown=$MAX_SHOWN max_composed=$MAX_COMPOSED over $REQUIRED_CONSECUTIVE consecutive lines"
fi

# --- Check 2 & 3: damage on known small change (cursor move) ---
# Record the last line number before triggering the change so we only
# examine fps_log lines produced AFTER the cursor move.
BEFORE_LINES=$(wc -l < "$FPS_LOG")

# Trigger a small known change: move the cursor by pressing Right arrow.
# sk-press --settle 0.5 avoids the 3s default settle delay.
# The cursor move should produce a compose cycle with damage limited to
# the old+new cursor positions (~24x24 each, separated by key repeat distance).
echo "Triggering cursor move for damage measurement..." >&2
/usr/local/bin/sk-press --settle 0.5 Right 2>/dev/null || true
sleep 3

# Read fps_log lines produced AFTER the cursor move
AFTER_LINES=$(wc -l < "$FPS_LOG")
NEW_LINE_COUNT=$((AFTER_LINES - BEFORE_LINES))

DAMAGE_WITHIN_BUDGET=true
DAMAGE_HAS_NONZERO=false
MAX_DAMAGE=0
COMPOSED_WITH_DAMAGE=0
DAMAGE_PARSE_ERRORS=0
DAMAGE_DETAILS=""

if (( NEW_LINE_COUNT > 0 )); then
 DAMAGE_LINES=$(tail -n "$NEW_LINE_COUNT" "$FPS_LOG")
 while IFS= read -r line; do
 dmg=$(echo "$line" | grep -oP 'damage_px=\K[0-9]+' || true)
 composed=$(echo "$line" | grep -oP 'composed=\K[0-9]+' || true)

 if [[ -z "$dmg" ]]; then
 DAMAGE_PARSE_ERRORS=$((DAMAGE_PARSE_ERRORS + 1))
 continue
 fi

 if (( dmg > MAX_DAMAGE )); then MAX_DAMAGE=$dmg; fi

 # Check 2: damage must stay within cursor-sized budget
 if (( dmg > CURSOR_DAMAGE_BUDGET )); then
 DAMAGE_WITHIN_BUDGET=false
 DAMAGE_DETAILS="${DAMAGE_DETAILS}line damage_px=$dmg exceeds budget $CURSOR_DAMAGE_BUDGET; "
 fi

 # Check 3: at least one composed frame must have non-zero damage
 if [[ -n "$composed" ]] && (( composed > 0 && dmg > 0 )); then
 DAMAGE_HAS_NONZERO=true
 COMPOSED_WITH_DAMAGE=$((COMPOSED_WITH_DAMAGE + 1))
 fi
 done <<< "$DAMAGE_LINES"
else
 DAMAGE_PARSE_ERRORS=999
fi

# Record evidence
{
 echo "Row: $ROW"
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "fps_log path: $FPS_LOG"
 echo ""
 echo "=== Idle Check ==="
 echo "Settle time: ${SETTLE_SECONDS}s"
 echo "Required consecutive zero-shown lines: $REQUIRED_CONSECUTIVE"
 echo "Lines checked: $LINE_COUNT"
 echo "Parse errors: $PARSE_ERRORS"
 echo "Max shown in window: $MAX_SHOWN"
 echo "Max composed in window: $MAX_COMPOSED"
 echo "All shown=0: $ALL_SHOWN_ZERO"
 echo "All composed=0: $ALL_COMPOSED_ZERO"
 echo "Idle PASS: $IDLE_PASS"
 if [[ -n "$IDLE_FAIL_REASON" ]]; then
 echo "Idle fail reason: $IDLE_FAIL_REASON"
 fi
 echo ""
 echo "=== Damage Check (cursor move) ==="
 echo "Cursor damage budget: $CURSOR_DAMAGE_BUDGET px"
 echo "New fps_log lines after cursor move: $NEW_LINE_COUNT"
 echo "Max damage_px in new lines: $MAX_DAMAGE"
 echo "Damage within budget: $DAMAGE_WITHIN_BUDGET"
 echo "Composed frames with non-zero damage: $COMPOSED_WITH_DAMAGE"
 echo "Damage has non-zero: $DAMAGE_HAS_NONZERO"
 echo "Damage parse errors: $DAMAGE_PARSE_ERRORS"
 if [[ -n "$DAMAGE_DETAILS" ]]; then
 echo "Damage details: $DAMAGE_DETAILS"
 fi
 echo ""
 echo "Last $REQUIRED_CONSECUTIVE fps_log lines (idle window):"
 echo "$TAIL_LINES"
 echo ""
 echo "New fps_log lines after cursor move ($NEW_LINE_COUNT lines):"
 if (( NEW_LINE_COUNT > 0 )); then
 echo "$DAMAGE_LINES"
 else
 echo "(none)"
 fi
} > "$EVIDENCE"

# Determine overall pass/fail
if ! $IDLE_PASS; then
 echo "FAIL $ROW idle: $IDLE_FAIL_REASON"
 exit 1
fi

if (( DAMAGE_PARSE_ERRORS >= 5 )); then
 echo "FAIL $ROW damage: damage_px field missing from fps_log (deployed build predates baf1df6? rebuild and redeploy)"
 exit 1
fi

if (( NEW_LINE_COUNT == 0 )); then
 echo "FAIL $ROW damage: no fps_log lines produced after cursor move (compositor may not be composing)"
 exit 1
fi

if ! $DAMAGE_WITHIN_BUDGET; then
 echo "FAIL $ROW damage: max_damage_px=$MAX_DAMAGE exceeds cursor budget $CURSOR_DAMAGE_BUDGET px — compositor redrawing more than changed region"
 exit 1
fi

if ! $DAMAGE_HAS_NONZERO; then
 echo "FAIL $ROW damage: no composed frame had non-zero damage_px after cursor move — damage tracking did not detect the change"
 exit 1
fi

echo "PASS $ROW $EVIDENCE"