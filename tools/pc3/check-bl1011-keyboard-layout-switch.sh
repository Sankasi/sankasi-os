#!/usr/bin/env bash
# BL1011: SC7 keyboard layout switching — configured layouts cycle on
# Super+Space; asserts active layout index changes via the compositor
# inspect socket after injecting the shortcut with sk-press.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl1011-keyboard-layout-switch <evidence_path>
# or: FAIL bl1011-keyboard-layout-switch <reason>

set -euo pipefail

ROW="bl1011-keyboard-layout-switch"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"

mkdir -p "$EVIDENCE_DIR"

VERDICT_PRINTED=false
print_verdict() {
    if [ "$VERDICT_PRINTED" = false ]; then
        echo "$@"
        VERDICT_PRINTED=true
    fi
}
trap 'print_verdict "FAIL $ROW script exited unexpectedly at line $LINENO"' EXIT

if [ ! -S "$SOCK_PATH" ]; then
    print_verdict "FAIL $ROW compositor socket $SOCK_PATH not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    print_verdict "FAIL $ROW sk-press not installed at $SK_PRESS"
    exit 0
fi

EVIDENCE="${EVIDENCE_DIR}/${ROW}-$(date +%Y%m%d-%H%M%S).log"

# Helper: query the inspect socket for the current keyboard layout state.
query_keyboard_layout() {
    local raw
    raw=$(echo '{"action":"inspect"}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || true)
    echo "$raw" | python3 -I -c "
import sys, json
try:
    data = json.load(sys.stdin)
    kb = data.get('keyboard', {})
    layout = kb.get('layout', '')
    index = kb.get('layout_index', -1)
    layouts = kb.get('layouts', [])
    print(json.dumps({'layout': layout, 'index': index, 'layouts': layouts}))
except Exception:
    print('')
" 2>/dev/null || echo ""
}

# ── Pre-check: multiple layouts must be configured ──────────────────
BEFORE=$(query_keyboard_layout)
echo "before: $BEFORE" >> "$EVIDENCE"

if [ -z "$BEFORE" ]; then
    print_verdict "FAIL $ROW could not query keyboard layout from inspect socket"
    exit 0
fi

NUM_LAYOUTS=$(echo "$BEFORE" | python3 -I -c "
import sys, json
try:
    d = json.loads(sys.stdin.read())
    print(len(d.get('layouts', [])))
except Exception:
    print(0)
" 2>/dev/null || echo "0")

if [ "$NUM_LAYOUTS" -lt 2 ] 2>/dev/null; then
    print_verdict "FAIL $ROW fewer than 2 keyboard layouts configured ($NUM_LAYOUTS); cannot test cycling"
    exit 0
fi

INDEX_BEFORE=$(echo "$BEFORE" | python3 -I -c "
import sys, json
d = json.loads(sys.stdin.read())
print(d.get('index', -1))
" 2>/dev/null || echo "-1")

# ── Test: Super+Space cycles the layout index ───────────────────────
echo "=== Test: Super+Space cycles layout ===" >> "$EVIDENCE"
"$SK_PRESS" --key Super_L --key Space --delay-ms 200 >> "$EVIDENCE" 2>&1
sleep 0.5

AFTER=$(query_keyboard_layout)
echo "after: $AFTER" >> "$EVIDENCE"

if [ -z "$AFTER" ]; then
    print_verdict "FAIL $ROW could not query keyboard layout after Super+Space"
    exit 0
fi

INDEX_AFTER=$(echo "$AFTER" | python3 -I -c "
import sys, json
d = json.loads(sys.stdin.read())
print(d.get('index', -1))
" 2>/dev/null || echo "-1")

LAYOUT_AFTER=$(echo "$AFTER" | python3 -I -c "
import sys, json
d = json.loads(sys.stdin.read())
print(d.get('layout', ''))
" 2>/dev/null || echo "")

if [ "$INDEX_AFTER" = "$INDEX_BEFORE" ]; then
    print_verdict "FAIL $ROW Super+Space did not change layout index (before=$INDEX_BEFORE after=$INDEX_AFTER)"
    exit 0
fi

# Verify the new index is a valid cycle (next mod count).
EXPECTED=$(( (INDEX_BEFORE + 1) % NUM_LAYOUTS ))
if [ "$INDEX_AFTER" != "$EXPECTED" ]; then
    print_verdict "FAIL $ROW layout index cycled to $INDEX_AFTER but expected $EXPECTED (from $INDEX_BEFORE mod $NUM_LAYOUTS)"
    exit 0
fi

echo "Layout cycle OK: index $INDEX_BEFORE -> $INDEX_AFTER (layout='$LAYOUT_AFTER')" >> "$EVIDENCE"

# ── Test: second Super+Space cycles again ───────────────────────────
echo "=== Test: second Super+Space cycles again ===" >> "$EVIDENCE"
"$SK_PRESS" --key Super_L --key Space --delay-ms 200 >> "$EVIDENCE" 2>&1
sleep 0.5

AFTER2=$(query_keyboard_layout)
echo "after2: $AFTER2" >> "$EVIDENCE"

INDEX_AFTER2=$(echo "$AFTER2" | python3 -I -c "
import sys, json
d = json.loads(sys.stdin.read())
print(d.get('index', -1))
" 2>/dev/null || echo "-1")

EXPECTED2=$(( (INDEX_AFTER + 1) % NUM_LAYOUTS ))
if [ "$INDEX_AFTER2" != "$EXPECTED2" ]; then
    print_verdict "FAIL $ROW second Super+Space did not cycle correctly (expected $EXPECTED2, got $INDEX_AFTER2)"
    exit 0
fi

echo "Second cycle OK: index $INDEX_AFTER -> $INDEX_AFTER2" >> "$EVIDENCE"

trap - EXIT
print_verdict "PASS $ROW $EVIDENCE"
exit 0