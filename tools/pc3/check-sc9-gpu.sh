#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SC9: GPU composition on NVIDIA RTX 2060 (550 driver, GBM off).
# Verifies that after bcc22b4 (dmabuf MODIFIER_LINEAR fix), the GPU path
# is active, frames are under budget, and CG2 self-check passed.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# fps_log format (one line per second):
#   row919: fps_log gpu frames=N desktop_on_cpu=N loops=N composed=N compose_ms=N ...
#
# Four measured checks:
# 1. gpu frames > 0 in at least one fps_log line (GPU path is active)
# 2. desktop_on_cpu = 0 while idle-to-active (no CPU fallback during GPU operation)
# 3. compose_ms < 16 for 30 consecutive frames with a window open (< 16 ms budget)
# 4. Session log contains "CG2: the first GPU frame matches" (self-check passed)
#
# Output: PASS SC9 <evidence path> or FAIL SC9 <reason with numbers>

set -euo pipefail

ROW="SC9"
FPS_LOG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/fps_log"
SESSION_LOG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi-session.log"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
EVIDENCE="$EVIDENCE_DIR/sc9_gpu_composition_$(date +%Y%m%d_%H%M%S).txt"
COMPOSE_BUDGET_MS=16
REQUIRED_GPU_FRAMES=30
SETTLE_SECONDS=5

mkdir -p "$EVIDENCE_DIR"

# --- Pre-flight: files exist ---
if [[ ! -f "$FPS_LOG" ]]; then
    echo "FAIL $ROW fps_log not found at $FPS_LOG (compositor may not be running)"
    exit 1
fi

if [[ ! -f "$SESSION_LOG" ]]; then
    # Try alternate locations
    for alt in /tmp/sankasi-session.log "$HOME/.local/share/sankasi/session.log"; do
        if [[ -f "$alt" ]]; then
            SESSION_LOG="$alt"
            break
        fi
    done
fi

echo "Waiting ${SETTLE_SECONDS}s for compositor settle..." >&2
sleep "$SETTLE_SECONDS"

# --- Check 1: gpu frames > 0 ---
GPU_FRAMES_MAX=0
GPU_FRAMES_LINES=0
while IFS= read -r line; do
    gf=$(echo "$line" | grep -oP 'gpu frames=\K[0-9]+' || true)
    if [[ -n "$gf" ]] && (( gf > 0 )); then
        GPU_FRAMES_LINES=$((GPU_FRAMES_LINES + 1))
        if (( gf > GPU_FRAMES_MAX )); then GPU_FRAMES_MAX=$gf; fi
    fi
done < "$FPS_LOG"

CHECK1_PASS=false
if (( GPU_FRAMES_LINES > 0 )); then
    CHECK1_PASS=true
fi

# --- Check 2: desktop_on_cpu = 0 while GPU is active ---
# Look at lines where gpu frames > 0 and verify desktop_on_cpu = 0
DESKTOP_ON_CPU_VIOLATIONS=0
DESKTOP_ON_CPU_MAX=0
GPU_ACTIVE_LINES=0
while IFS= read -r line; do
    gf=$(echo "$line" | grep -oP 'gpu frames=\K[0-9]+' || true)
    doc=$(echo "$line" | grep -oP 'desktop_on_cpu=\K[0-9]+' || true)
    if [[ -n "$gf" ]] && (( gf > 0 )) && [[ -n "$doc" ]]; then
        GPU_ACTIVE_LINES=$((GPU_ACTIVE_LINES + 1))
        if (( doc > 0 )); then
            DESKTOP_ON_CPU_VIOLATIONS=$((DESKTOP_ON_CPU_VIOLATIONS + 1))
        fi
        if (( doc > DESKTOP_ON_CPU_MAX )); then DESKTOP_ON_CPU_MAX=$doc; fi
    fi
done < "$FPS_LOG"

CHECK2_PASS=true
if (( DESKTOP_ON_CPU_VIOLATIONS > 0 )); then
    CHECK2_PASS=false
fi

# --- Check 3: compose_ms < 16 for 30 consecutive frames ---
# Collect all compose_ms values from lines where composed > 0
COMPOSE_VALUES=()
while IFS= read -r line; do
    comp=$(echo "$line" | grep -oP 'composed=\K[0-9]+' || true)
    cms=$(echo "$line" | grep -oP 'compose_ms=\K[0-9]+' || true)
    if [[ -n "$comp" ]] && (( comp > 0 )) && [[ -n "$cms" ]]; then
        COMPOSE_VALUES+=("$cms")
    fi
done < "$FPS_LOG"

TOTAL_COMPOSE_SAMPLES=${#COMPOSE_VALUES[@]}
CONSECUTIVE_UNDER_BUDGET=0
MAX_CONSECUTIVE_UNDER_BUDGET=0
OVER_BUDGET_COUNT=0
MAX_COMPOSE_MS=0

for cms in "${COMPOSE_VALUES[@]}"; do
    if (( cms > MAX_COMPOSE_MS )); then MAX_COMPOSE_MS=$cms; fi
    if (( cms < COMPOSE_BUDGET_MS )); then
        CONSECUTIVE_UNDER_BUDGET=$((CONSECUTIVE_UNDER_BUDGET + 1))
        if (( CONSECUTIVE_UNDER_BUDGET > MAX_CONSECUTIVE_UNDER_BUDGET )); then
            MAX_CONSECUTIVE_UNDER_BUDGET=$CONSECUTIVE_UNDER_BUDGET
        fi
    else
        OVER_BUDGET_COUNT=$((OVER_BUDGET_COUNT + 1))
        CONSECUTIVE_UNDER_BUDGET=0
    fi
done

CHECK3_PASS=false
if (( MAX_CONSECUTIVE_UNDER_BUDGET >= REQUIRED_GPU_FRAMES )); then
    CHECK3_PASS=true
fi

# --- Check 4: CG2 pass line in session log ---
CG2_PASS_LINE=""
CG2_PASS_FOUND=false
if [[ -f "$SESSION_LOG" ]]; then
    CG2_PASS_LINE=$(grep -m1 'CG2: the first GPU frame matches' "$SESSION_LOG" || true)
    if [[ -n "$CG2_PASS_LINE" ]]; then
        CG2_PASS_FOUND=true
    fi
fi

CHECK4_PASS=$CG2_PASS_FOUND

# --- Record evidence ---
{
    echo "Row: $ROW"
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Build: $(cat /etc/sankasi-build 2>/dev/null || echo unknown)"
    echo "fps_log: $FPS_LOG"
    echo "session_log: $SESSION_LOG"
    echo ""
    echo "=== Check 1: GPU path active ==="
    echo "Lines with gpu frames > 0: $GPU_FRAMES_LINES"
    echo "Max gpu frames in a single line: $GPU_FRAMES_MAX"
    echo "PASS: $CHECK1_PASS"
    echo ""
    echo "=== Check 2: No CPU fallback during GPU operation ==="
    echo "GPU-active lines checked: $GPU_ACTIVE_LINES"
    echo "desktop_on_cpu violations (>0 while gpu active): $DESKTOP_ON_CPU_VIOLATIONS"
    echo "Max desktop_on_cpu during GPU activity: $DESKTOP_ON_CPU_MAX"
    echo "PASS: $CHECK2_PASS"
    echo ""
    echo "=== Check 3: Frame budget (<${COMPOSE_BUDGET_MS} ms for ${REQUIRED_GPU_FRAMES} consecutive) ==="
    echo "Total compose samples: $TOTAL_COMPOSE_SAMPLES"
    echo "Max consecutive under budget: $MAX_CONSECUTIVE_UNDER_BUDGET (need $REQUIRED_GPU_FRAMES)"
    echo "Over-budget samples: $OVER_BUDGET_COUNT"
    echo "Max compose_ms observed: $MAX_COMPOSE_MS"
    echo "PASS: $CHECK3_PASS"
    echo ""
    echo "=== Check 4: CG2 self-check passed ==="
    echo "Session log exists: $([[ -f "$SESSION_LOG" ]] && echo yes || echo no)"
    echo "CG2 pass line found: $CG2_PASS_FOUND"
    if [[ -n "$CG2_PASS_LINE" ]]; then
        echo "CG2 pass line: $CG2_PASS_LINE"
    fi
    echo "PASS: $CHECK4_PASS"
    echo ""
    echo "=== Last 20 fps_log lines ==="
    tail -n 20 "$FPS_LOG"
} > "$EVIDENCE"

# --- Determine overall result ---
FAIL_REASONS=()
if ! $CHECK1_PASS; then
    FAIL_REASONS+=("gpu frames=0 in all fps_log lines (GPU path not active)")
fi
if ! $CHECK2_PASS; then
    FAIL_REASONS+=("desktop_on_cpu=$DESKTOP_ON_CPU_MAX during GPU activity ($DESKTOP_ON_CPU_VIOLATIONS violations)")
fi
if ! $CHECK3_PASS; then
    FAIL_REASONS+=("compose_ms: max consecutive under ${COMPOSE_BUDGET_MS}ms = $MAX_CONSECUTIVE_UNDER_BUDGET (need $REQUIRED_GPU_FRAMES), max observed = ${MAX_COMPOSE_MS}ms")
fi
if ! $CHECK4_PASS; then
    FAIL_REASONS+=("no 'CG2: the first GPU frame matches' line in session log")
fi

if (( ${#FAIL_REASONS[@]} > 0 )); then
    echo "FAIL $ROW ${FAIL_REASONS[*]}"
    exit 1
fi

echo "PASS $ROW $EVIDENCE"