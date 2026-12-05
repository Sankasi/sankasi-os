#!/usr/bin/env bash
# BL1010: SC7 media key handling — volume up/down/mute keys produce correct
# PipeWire volume changes and on-screen popup; asserts volume state via the
# compositor inspect socket after injecting key events with sk-press.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl1010-media-key-volume <evidence_path>
# or: FAIL bl1010-media-key-volume <reason>

set -euo pipefail

ROW="bl1010-media-key-volume"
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

# Helper: query the inspect socket for the current volume OSD state.
# Returns JSON fragment or empty string on failure.
query_volume_osd() {
    local raw
    raw=$(echo '{"action":"inspect"}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || true)
    echo "$raw" | python3 -I -c "
import sys, json
try:
    data = json.load(sys.stdin)
    osd = data.get('volume_osd') or data.get('last_volume_osd')
    if osd is None:
        print('')
    else:
        print(json.dumps(osd))
except Exception:
    print('')
" 2>/dev/null || echo ""
}

# ── Test 1: VolumeUp increases volume ───────────────────────────────
echo "=== Test 1: VolumeUp ===" >> "$EVIDENCE"
BEFORE_UP=$(query_volume_osd)
echo "before: $BEFORE_UP" >> "$EVIDENCE"

"$SK_PRESS" --key XF86AudioRaiseVolume --delay-ms 200 >> "$EVIDENCE" 2>&1
sleep 0.5

AFTER_UP=$(query_volume_osd)
echo "after: $AFTER_UP" >> "$EVIDENCE"

if [ -z "$AFTER_UP" ]; then
    print_verdict "FAIL $ROW VolumeUp did not produce a volume OSD"
    exit 0
fi

VOL_BEFORE=$(echo "$BEFORE_UP" | python3 -I -c "import sys,json; d=json.loads(sys.stdin.read()); print(d.get('volume',50))" 2>/dev/null || echo "50")
VOL_AFTER=$(echo "$AFTER_UP" | python3 -I -c "import sys,json; d=json.loads(sys.stdin.read()); print(d.get('volume',0))" 2>/dev/null || echo "0")

if [ "$VOL_AFTER" -le "$VOL_BEFORE" ] 2>/dev/null; then
    print_verdict "FAIL $ROW VolumeUp did not increase volume (before=$VOL_BEFORE after=$VOL_AFTER)"
    exit 0
fi
echo "VolumeUp OK: $VOL_BEFORE -> $VOL_AFTER" >> "$EVIDENCE"

# ── Test 2: VolumeDown decreases volume ─────────────────────────────
echo "=== Test 2: VolumeDown ===" >> "$EVIDENCE"
BEFORE_DOWN=$(query_volume_osd)

"$SK_PRESS" --key XF86AudioLowerVolume --delay-ms 200 >> "$EVIDENCE" 2>&1
sleep 0.5

AFTER_DOWN=$(query_volume_osd)
echo "after: $AFTER_DOWN" >> "$EVIDENCE"

if [ -z "$AFTER_DOWN" ]; then
    print_verdict "FAIL $ROW VolumeDown did not produce a volume OSD"
    exit 0
fi

VOL_BD=$(echo "$BEFORE_DOWN" | python3 -I -c "import sys,json; d=json.loads(sys.stdin.read()); print(d.get('volume',50))" 2>/dev/null || echo "50")
VOL_AD=$(echo "$AFTER_DOWN" | python3 -I -c "import sys,json; d=json.loads(sys.stdin.read()); print(d.get('volume',0))" 2>/dev/null || echo "0")

if [ "$VOL_AD" -ge "$VOL_BD" ] 2>/dev/null; then
    print_verdict "FAIL $ROW VolumeDown did not decrease volume (before=$VOL_BD after=$VOL_AD)"
    exit 0
fi
echo "VolumeDown OK: $VOL_BD -> $VOL_AD" >> "$EVIDENCE"

# ── Test 3: Mute toggles muted state ────────────────────────────────
echo "=== Test 3: Mute toggle ===" >> "$EVIDENCE"
BEFORE_MUTE=$(query_volume_osd)
MUTED_BEFORE=$(echo "$BEFORE_MUTE" | python3 -I -c "import sys,json; d=json.loads(sys.stdin.read()); print(str(d.get('muted',False)).lower())" 2>/dev/null || echo "false")

"$SK_PRESS" --key XF86AudioMute --delay-ms 200 >> "$EVIDENCE" 2>&1
sleep 0.5

AFTER_MUTE=$(query_volume_osd)
echo "after: $AFTER_MUTE" >> "$EVIDENCE"

if [ -z "$AFTER_MUTE" ]; then
    print_verdict "FAIL $ROW Mute did not produce a volume OSD"
    exit 0
fi

MUTED_AFTER=$(echo "$AFTER_MUTE" | python3 -I -c "import sys,json; d=json.loads(sys.stdin.read()); print(str(d.get('muted',False)).lower())" 2>/dev/null || echo "false")

if [ "$MUTED_BEFORE" = "$MUTED_AFTER" ]; then
    print_verdict "FAIL $ROW Mute did not toggle muted state (before=$MUTED_BEFORE after=$MUTED_AFTER)"
    exit 0
fi
echo "Mute toggle OK: muted $MUTED_BEFORE -> $MUTED_AFTER" >> "$EVIDENCE"

# Restore: unmute if we left it muted.
if [ "$MUTED_AFTER" = "true" ]; then
    "$SK_PRESS" --key XF86AudioMute --delay-ms 200 >> "$EVIDENCE" 2>&1 || true
    sleep 0.3
fi

trap - EXIT
print_verdict "PASS $ROW $EVIDENCE"
exit 0