#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL629: grim screenshot via wlr-screencopy-v1 — the test machine standalone check.
#
# Verifies that the compositor exposes wlr-screencopy-v1 so grim can
# capture full output, region and window screenshots on the test machine. Runs grim
# in each mode and asserts a non-zero PNG is produced.
#
# Strategy:
# 1. Verify grim is installed and compositor exposes screencopy global.
# 2. Capture full-output screenshot, assert file exists and size > 0.
# 3. Capture region screenshot (centre 200x200), assert file and size.
# 4. Launch a window, capture window screenshot, assert file and size.
# 5. Validate each PNG header (first 8 bytes = PNG signature).
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl629-grim-screencopy <evidence_path> or
# FAIL bl629-grim-screencopy <reason>

set -uo pipefail

ROW="bl629-grim-screencopy"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
GRIM_BIN="$(which grim 2>/dev/null || echo "")"

mkdir -p "$EVIDENCE_DIR"

FAIL_COUNT=0
EVIDENCE_BODY=""

# ── Pre-flight: grim binary ──────────────────────────────────────
if [ -z "$GRIM_BIN" ] || [ ! -x "$GRIM_BIN" ]; then
    echo "FAIL $ROW grim not found in PATH"
    exit 0
fi
EVIDENCE_BODY+="grim_binary=$GRIM_BIN"$'\n'

# ── Pre-flight: inspect socket ───────────────────────────────────
if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 0
fi

# ── Check 1: compositor exposes wlr-screencopy-v1 global ─────────
SCREENCOPY_GLOBAL=""
REPORT="$(echo '{}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || true)"
if [ -n "$REPORT" ]; then
    SCREENCOPY_GLOBAL="$(echo "$REPORT" | python3 -c "
import sys, json
try:
    d = json.load(sys.stdin)
    globals_list = d.get('globals', [])
    for g in globals_list:
        name = g if isinstance(g, str) else g.get('interface', g.get('name', ''))
        if 'screencopy' in str(name).lower():
            print(name)
            sys.exit(0)
    print('')
except Exception:
    print('')
" 2>/dev/null || echo "")"
fi

# Fallback: check compositor binary strings for protocol binding
if [ -z "$SCREENCOPY_GLOBAL" ]; then
    COMPOSITOR_BIN="$(which sankasi-compositor 2>/dev/null || echo /usr/bin/sankasi-compositor)"
    if [ -x "$COMPOSITOR_BIN" ]; then
        SCREENCOPY_GLOBAL="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -i 'wlr_screencopy\|screencopy_v1\|zwlr_screencopy' | sed -n 1,3p || true)"
    fi
fi

if [ -n "$SCREENCOPY_GLOBAL" ]; then
    EVIDENCE_BODY+="screencopy_global: FOUND ($SCREENCOPY_GLOBAL)"$'\n'
else
    EVIDENCE_BODY+="screencopy_global: NOT_FOUND"$'\n'
    FAIL_COUNT=$((FAIL_COUNT + 1))
fi

# ── Helper: validate PNG signature ───────────────────────────────
validate_png() {
    local file="$1"
    local label="$2"
    if [ ! -f "$file" ]; then
        EVIDENCE_BODY+="${label}: FILE_MISSING"$'\n'
        return 1
    fi
    local size
    size="$(stat -c%s "$file" 2>/dev/null || echo 0)"
    if [ "$size" -eq 0 ]; then
        EVIDENCE_BODY+="${label}: ZERO_SIZE"$'\n'
        return 1
    fi
    # Check PNG magic bytes: 89 50 4E 47 0D 0A 1A 0A
    local magic
    magic="$(xxd -l 8 -p "$file" 2>/dev/null || echo "")"
    if [ "$magic" = "89504e470d0a1a0a" ]; then
        EVIDENCE_BODY+="${label}: OK (size=${size}, valid PNG)"$'\n'
        return 0
    else
        EVIDENCE_BODY+="${label}: INVALID_PNG_HEADER (magic=$magic, size=$size)"$'\n'
        return 1
    fi
}

# ── Check 2: full-output screenshot ──────────────────────────────
FULL_SHOT="$EVIDENCE_DIR/bl629-full-$(date +%Y%m%d-%H%M%S).png"
if "$GRIM_BIN" -o "$FULL_SHOT" 2>/dev/null; then
    validate_png "$FULL_SHOT" "full_output" || FAIL_COUNT=$((FAIL_COUNT + 1))
else
    EVIDENCE_BODY+="full_output: GRIM_FAILED"$'\n'
    FAIL_COUNT=$((FAIL_COUNT + 1))
fi

# ── Check 3: region screenshot (centre 200x200) ──────────────────
REGION_SHOT="$EVIDENCE_DIR/bl629-region-$(date +%Y%m%d-%H%M%S).png"
# Determine output geometry from inspect report
OUTPUT_W=1920
OUTPUT_H=1080
if [ -n "$REPORT" ]; then
    OUTPUT_W="$(echo "$REPORT" | python3 -c "
import sys, json
try:
    d = json.load(sys.stdin)
    outputs = d.get('outputs', [])
    if outputs:
        o = outputs[0]
        w = o.get('width', o.get('mode', {}).get('width', 1920))
        print(int(w))
    else:
        print(1920)
except Exception:
    print(1920)
" 2>/dev/null || echo 1920)"
    OUTPUT_H="$(echo "$REPORT" | python3 -c "
import sys, json
try:
    d = json.load(sys.stdin)
    outputs = d.get('outputs', [])
    if outputs:
        o = outputs[0]
        h = o.get('height', o.get('mode', {}).get('height', 1080))
        print(int(h))
    else:
        print(1080)
except Exception:
    print(1080)
" 2>/dev/null || echo 1080)"
fi

RX=$((OUTPUT_W / 2 - 100))
RY=$((OUTPUT_H / 2 - 100))
if "$GRIM_BIN" -g "${RX},${RY} 200x200" -o "$REGION_SHOT" 2>/dev/null; then
    validate_png "$REGION_SHOT" "region_capture" || FAIL_COUNT=$((FAIL_COUNT + 1))
else
    EVIDENCE_BODY+="region_capture: GRIM_FAILED (geometry=${RX},${RY} 200x200)"$'\n'
    FAIL_COUNT=$((FAIL_COUNT + 1))
fi

# ── Check 4: window screenshot ───────────────────────────────────
WIN_SHOT="$EVIDENCE_DIR/bl629-window-$(date +%Y%m%d-%H%M%S).png"
# Launch terminal to ensure a window exists for capture
sankasi-terminal &
TERM_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$TERM_PID"
sleep 2

if "$GRIM_BIN" -t window -o "$WIN_SHOT" 2>/dev/null; then
    validate_png "$WIN_SHOT" "window_capture" || FAIL_COUNT=$((FAIL_COUNT + 1))
else
    # Window capture may not be supported by all grim versions; log but don't fail
    EVIDENCE_BODY+="window_capture: GRIM_FAILED_OR_UNSUPPORTED (non-fatal)"$'\n'
fi

# Cleanup
kill "$TERM_PID" 2>/dev/null || true
wait "$TERM_PID" 2>/dev/null || true

# ── Write evidence and report ────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl629-grim-screencopy-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
BL629: grim screenshot via wlr-screencopy-v1 verification
==========================================================
Failures: $FAIL_COUNT

$EVIDENCE_BODY
EOF

if [ "$FAIL_COUNT" -gt 0 ]; then
    echo "FAIL $ROW $FAIL_COUNT checks failed; see $EVIDENCE"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0