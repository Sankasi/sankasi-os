#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL58: Output hotplug — a monitor connected after the compositor started is
# detected via udev and gets the desktop; disconnect/reconnect keeps windows.
# This check queries the compositor inspect socket for the outputs array,
# asserts at least one output is reported with a real connector name and
# physical mode (BL378), then verifies that the output count and names are
# stable across repeated queries (no spurious disconnect/reconnect cycles).
# A full hotplug cycle test requires physical hardware or DRM injection that
# is not safe on a shared the test machine; this check validates the inspect reporting
# path that hotplug events feed into.
#
# Standalone: sources pc3-input-lock.sh, no Ctrl+C presses (BL410 pending).
# PASS/FAIL with reason and evidence path. Never run on the test machine directly;
# the coordinator does.

set -euo pipefail

ROW="bl58-output-hotplug"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

mkdir -p "$EVIDENCE_DIR"

RESULTS_FILE="$EVIDENCE_DIR/${ROW}-results.txt"
> "$RESULTS_FILE"

log_result() {
    echo "$1" >> "$RESULTS_FILE"
    echo "[$(date +%T)] $1"
}

fail() {
    local reason="$1"
    log_result "FAIL $ROW $reason"
    echo "FAIL $ROW $reason (evidence: $RESULTS_FILE)"
    exit 1
}

pass() {
    local msg="$1"
    log_result "PASS $ROW $msg"
    echo "PASS $ROW $msg (evidence: $RESULTS_FILE)"
    exit 0
}

# ── Pre-flight ────────────────────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    fail "WAYLAND_DISPLAY not set"
fi

if [ ! -S "$SOCK_PATH" ]; then
    fail "inspect socket not found at $SOCK_PATH"
fi

# Query the compositor inspect socket and return raw JSON.
inspect_query() {
    python3 -I -c "
import socket, json, os
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
print(d.decode('utf-8'))
" 2>/dev/null || echo '{}'
}

# ── Sub-test 1: outputs array exists and has entries ──────────────────────
log_result "--- Sub-test 1: outputs array in inspect report ---"
OUTPUT_COUNT=$(inspect_query | python3 -I -c "
import sys, json
try:
    state = json.loads(sys.stdin.read())
    outputs = state.get('outputs', [])
    print(len(outputs))
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print(0)
" 2>>"$EVIDENCE_DIR/${ROW}-inspect-errors.log" || echo "0")

log_result "Output count from inspect: $OUTPUT_COUNT"

if [ "$OUTPUT_COUNT" -lt 1 ] 2>/dev/null; then
    inspect_query > "$EVIDENCE_DIR/${ROW}-inspect-empty.json" 2>/dev/null || true
    fail "inspect socket reports 0 outputs (compositor may not have any active output)"
fi
log_result "PASS sub-test 1: $OUTPUT_COUNT output(s) reported"

# ── Sub-test 2: each output has connector name and physical mode ──────────
log_result "--- Sub-test 2: output metadata (connector, mode) ---"
OUTPUT_DETAILS=$(inspect_query | python3 -I -c "
import sys, json
try:
    state = json.loads(sys.stdin.read())
    outputs = state.get('outputs', [])
    ok = 0
    bad = []
    for i, o in enumerate(outputs):
        name = o.get('name', '') or o.get('connector', '') or ''
        mode = o.get('mode', '') or o.get('physical_mode', '') or ''
        w = o.get('width', 0) or o.get('mode_width', 0) or 0
        h = o.get('height', 0) or o.get('mode_height', 0) or 0
        if name and (mode or (w > 0 and h > 0)):
            ok += 1
        else:
            bad.append(f'output[{i}]: name={name!r} mode={mode!r} {w}x{h}')
    print(f'{ok}/{len(outputs)}')
    for b in bad:
        print(b, file=sys.stderr)
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print('0/0')
" 2>>"$EVIDENCE_DIR/${ROW}-output-detail-errors.log" || echo "0/0")

VALID_COUNT=$(echo "$OUTPUT_DETAILS" | sed -n 1p | cut -d/ -f1)
TOTAL_COUNT=$(echo "$OUTPUT_DETAILS" | sed -n 1p | cut -d/ -f2)

log_result "Outputs with valid metadata: $VALID_COUNT/$TOTAL_COUNT"

if [ "$VALID_COUNT" -lt 1 ] 2>/dev/null; then
    inspect_query > "$EVIDENCE_DIR/${ROW}-inspect-no-metadata.json" 2>/dev/null || true
    fail "no output has both a connector name and physical mode/dimensions"
fi
log_result "PASS sub-test 2: $VALID_COUNT/$TOTAL_COUNT outputs have connector + mode"

# ── Sub-test 3: output list is stable across repeated queries ─────────────
log_result "--- Sub-test 3: output stability (no spurious hotplug) ---"
NAMES_1=$(inspect_query | python3 -I -c "
import sys, json
try:
    state = json.loads(sys.stdin.read())
    names = sorted(o.get('name','') or o.get('connector','') for o in state.get('outputs',[]))
    print(','.join(names))
except Exception:
    print('')
" 2>/dev/null || echo "")

sleep 2

NAMES_2=$(inspect_query | python3 -I -c "
import sys, json
try:
    state = json.loads(sys.stdin.read())
    names = sorted(o.get('name','') or o.get('connector','') for o in state.get('outputs',[]))
    print(','.join(names))
except Exception:
    print('')
" 2>/dev/null || echo "")

log_result "Output names query 1: '$NAMES_1'"
log_result "Output names query 2: '$NAMES_2'"

if [ -z "$NAMES_1" ] || [ -z "$NAMES_2" ]; then
    fail "could not extract output names from inspect socket"
fi

if [ "$NAMES_1" = "$NAMES_2" ]; then
    log_result "PASS sub-test 3: output list stable across two queries"
else
    fail "output list changed between queries ('$NAMES_1' -> '$NAMES_2'); spurious hotplug event?"
fi

# ── Save evidence and pass ────────────────────────────────────────────────
inspect_query > "$EVIDENCE_DIR/${ROW}-final-inspect.json" 2>/dev/null || true
echo "" >> "$RESULTS_FILE"
echo "Evidence: $RESULTS_FILE" >> "$RESULTS_FILE"
cat "$RESULTS_FILE"

pass "$OUTPUT_COUNT output(s) reported with valid metadata, stable across queries"