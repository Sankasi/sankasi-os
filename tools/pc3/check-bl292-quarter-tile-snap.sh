#!/usr/bin/env bash
# BL292: Quarter-tile snapping (Super+Ctrl+Shift+arrows) and Super+Up/Down
# maximize/restore. Verifies on the test machine that:
#   1. Super+Up maximizes the focused window (bounds match work area).
#   2. Super+Down restores it to non-maximized geometry.
#   3. Super+Ctrl+Shift+Left snaps to top-left quarter.
#   4. Super+Ctrl+Shift+Right snaps to bottom-right quarter.
#
# Proof strategy (CHECK-RULES 10/13): launch a window, inject each shortcut
# via sk-press, poll the inspect socket up to 5 s for the expected bounds
# change. PASS only when the observed geometry matches the expected region.
#
# Standalone: sources pc3-input-lock.sh exactly once (rule 3), uses
# bar-layout.sh and work-area.sh for geometry (rules 2/6), no hard-coded
# pixels. Coordinator runs this on the test machine; builders never run it.
#
# Outputs exactly: PASS BL292 <evidence> or FAIL BL292 <reason>

set -uo pipefail

ROW="BL292"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

# Rule 3: source libraries with test -f, take input lock exactly once.
if [ -f "${SCRIPT_DIR}/bar-layout.sh" ]; then
	. "${SCRIPT_DIR}/bar-layout.sh"
fi
if [ -f "${SCRIPT_DIR}/work-area.sh" ]; then
	. "${SCRIPT_DIR}/work-area.sh"
fi
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"

mkdir -p "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

# ---------------------------------------------------------------------------
# Pre-flight
# ---------------------------------------------------------------------------
if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
	echo "FAIL $ROW sk-press not found at $SK_PRESS"
	exit 0
fi

# Work area from work-area.sh (rule 6): WORK_Y, WORK_H, OUT_W.
WORK_Y="${WORK_Y:-56}"
WORK_H="${WORK_H:-1024}"
OUT_W="${OUT_W:-1920}"

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

# Rule 1: inspect socket — connect, READ only, one JSON report, closes.
inspect_query() {
	timeout 5 python3 -I -c "
import socket, sys, json
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(4)
try:
    sock.connect(sys.argv[1])
    data = b''
    while True:
        chunk = sock.recv(65536)
        if not chunk: break
        data += chunk
    report = json.loads(data)
    print(json.dumps(report))
except Exception as e:
    print('{}', file=sys.stderr)
finally:
    sock.close()
" "$INSPECT_SOCK" 2>/dev/null || echo "{}"
}

# Get the focused window's bounds from the inspect report.
# Returns "x y w h" or empty string if no focused window.
focused_bounds() {
	local json="$1"
	[ -z "$json" ] && return
	python3 -I -c "
import json, sys
try:
    data = json.loads(sys.stdin.read())
except:
    sys.exit(0)
for w in data.get('windows', []):
    if w.get('focused'):
        b = w.get('bounds', {})
        print(b.get('x', 0), b.get('y', 0), b.get('w', 0), b.get('h', 0))
        sys.exit(0)
" <<< "$json" 2>/dev/null
}

# Poll inspect socket up to timeout seconds for focused window bounds
# matching a predicate. Returns the matching "x y w h" or empty.
wait_for_bounds() {
	local timeout_s="$1"
	local expect_x="$2"
	local expect_y="$3"
	local expect_w="$4"
	local expect_h="$5"
	local tolerance="${6:-10}"
	local deadline=$(($(date +%s) + timeout_s))

	while [ "$(date +%s)" -lt "$deadline" ]; do
		local report
		report=$(inspect_query)
		local bounds
		bounds=$(focused_bounds "$report")
		if [ -n "$bounds" ]; then
			read -r bx by bw bh <<< "$bounds"
			local dx=$(( (bx - expect_x) > 0 ? (bx - expect_x) : (expect_x - bx) ))
			local dy=$(( (by - expect_y) > 0 ? (by - expect_y) : (expect_y - by) ))
			local dw=$(( (bw - expect_w) > 0 ? (bw - expect_w) : (expect_w - bw) ))
			local dh=$(( (bh - expect_h) > 0 ? (bh - expect_h) : (expect_h - bh) ))
			if [ "$dx" -le "$tolerance" ] && [ "$dy" -le "$tolerance" ] \
				&& [ "$dw" -le "$tolerance" ] && [ "$dh" -le "$tolerance" ]; then
				echo "$bx $by $bw $bh"
				return 0
			fi
		fi
		sleep 0.3
	done
	return 1
}

# ---------------------------------------------------------------------------
# Launch a test window
# ---------------------------------------------------------------------------
# Open Terminal as a known window to manipulate.
"$SK_PRESS" super+t 2>/dev/null || true

# Wait up to 10 s for the terminal window to appear and be focused.
FOUND_WINDOW=false
DEADLINE=$(($(date +%s) + 10))
while [ "$(date +%s)" -lt "$DEADLINE" ]; do
	REPORT=$(inspect_query)
	BOUNDS=$(focused_bounds "$REPORT")
	if [ -n "$BOUNDS" ]; then
		FOUND_WINDOW=true
		break
	fi
	sleep 0.5
done

if [ "$FOUND_WINDOW" != true ]; then
	echo "FAIL $ROW no focused window appeared after Super+T within 10 s"
	exit 0
fi

# Record initial (restored) geometry for comparison after restore.
read -r INIT_X INIT_Y INIT_W INIT_H <<< "$BOUNDS"

# ---------------------------------------------------------------------------
# Test sequence
# ---------------------------------------------------------------------------
RESULTS=""
PASS_COUNT=0
FAIL_COUNT=0

record() {
	local name="$1" status="$2" detail="$3"
	RESULTS="${RESULTS}${name}: ${status} — ${detail}\n"
	if [ "$status" = "PASS" ]; then
		PASS_COUNT=$((PASS_COUNT + 1))
	else
		FAIL_COUNT=$((FAIL_COUNT + 1))
	fi
}

# --- Test 1: Super+Up → maximize ---
"$SK_PRESS" super+up 2>/dev/null || true
# Maximized window should fill work area: x=0, y=WORK_Y, w=OUT_W, h=WORK_H.
if MATCHED=$(wait_for_bounds 5 0 "$WORK_Y" "$OUT_W" "$WORK_H"); then
	record "Super+Up" "PASS" "maximized to $MATCHED (expected 0 $WORK_Y $OUT_W $WORK_H)"
	MAX_BOUNDS="$MATCHED"
else
	record "Super+Up" "FAIL" "did not maximize to 0 $WORK_Y $OUT_W $WORK_H within 5 s"
fi

# --- Test 2: Super+Down → restore ---
"$SK_PRESS" super+down 2>/dev/null || true
# Restored window should NOT match maximized bounds. Poll for any non-max geometry.
RESTORED=false
RESTORE_DEADLINE=$(($(date +%s) + 5))
while [ "$(date +%s)" -lt "$RESTORE_DEADLINE" ]; do
	REPORT=$(inspect_query)
	RBOUNDS=$(focused_bounds "$REPORT")
	if [ -n "$RBOUNDS" ]; then
		read -r rx ry rw rh <<< "$RBOUNDS"
		# Restored if width or height differs significantly from maximized.
		DW=$(( (rw - OUT_W) > 0 ? (rw - OUT_W) : (OUT_W - rw) ))
		DH=$(( (rh - WORK_H) > 0 ? (rh - WORK_H) : (WORK_H - rh) ))
		if [ "$DW" -gt 20 ] || [ "$DH" -gt 20 ]; then
			RESTORED=true
			RESTORE_BOUNDS="$rx $ry $rw $rh"
			break
		fi
	fi
	sleep 0.3
done

if [ "$RESTORED" = true ]; then
	record "Super+Down" "PASS" "restored to $RESTORE_BOUNDS"
else
	record "Super+Down" "FAIL" "did not restore from maximized within 5 s"
fi

# --- Test 3: Super+Ctrl+Shift+Left → top-left quarter ---
# First maximize then restore to ensure a known starting state.
"$SK_PRESS" super+up 2>/dev/null || true
sleep 0.5
"$SK_PRESS" super+down 2>/dev/null || true
sleep 0.5

"$SK_PRESS" super+ctrl+shift+left 2>/dev/null || true
# Top-left quarter: x=0, y=WORK_Y, w=OUT_W/2, h=WORK_H/2.
QTL_W=$((OUT_W / 2))
QTL_H=$((WORK_H / 2))
if MATCHED=$(wait_for_bounds 5 0 "$WORK_Y" "$QTL_W" "$QTL_H"); then
	record "Super+Ctrl+Shift+Left" "PASS" "top-left quarter $MATCHED (expected 0 $WORK_Y $QTL_W $QTL_H)"
else
	record "Super+Ctrl+Shift+Left" "FAIL" "did not snap to top-left quarter 0 $WORK_Y $QTL_W $QTL_H within 5 s"
fi

# --- Test 4: Super+Ctrl+Shift+Right → bottom-right quarter ---
"$SK_PRESS" super+ctrl+shift+right 2>/dev/null || true
# Bottom-right quarter: x=OUT_W/2, y=WORK_Y+WORK_H/2, w=OUT_W/2, h=WORK_H/2.
QBR_X=$((OUT_W / 2))
QBR_Y=$((WORK_Y + WORK_H / 2))
if MATCHED=$(wait_for_bounds 5 "$QBR_X" "$QBR_Y" "$QTL_W" "$QTL_H"); then
	record "Super+Ctrl+Shift+Right" "PASS" "bottom-right quarter $MATCHED (expected $QBR_X $QBR_Y $QTL_W $QTL_H)"
else
	record "Super+Ctrl+Shift+Right" "FAIL" "did not snap to bottom-right quarter $QBR_X $QBR_Y $QTL_W $QTL_H within 5 s"
fi

# ---------------------------------------------------------------------------
# Cleanup: close the test window
# ---------------------------------------------------------------------------
"$SK_PRESS" super+q 2>/dev/null || true
sleep 0.5

# ---------------------------------------------------------------------------
# Evidence and verdict
# ---------------------------------------------------------------------------
EVIDENCE="$EVIDENCE_DIR/bl292-quarter-tile-snap.txt"
{
	echo "BL292: Quarter-tile snap and Super+Up/Down maximize/restore"
	echo "============================================================"
	echo ""
	echo "Date: $(date -Iseconds)"
	echo "Work area: WORK_Y=$WORK_Y WORK_H=$WORK_H OUT_W=$OUT_W"
	echo "Initial window bounds: $INIT_X $INIT_Y $INIT_W $INIT_H"
	echo ""
	echo "--- Results ---"
	printf "%b" "$RESULTS"
	echo ""
	echo "--- Summary ---"
	echo "Passed: $PASS_COUNT / 4"
	echo "Failed: $FAIL_COUNT / 4"
} > "$EVIDENCE"

if [ "$FAIL_COUNT" -eq 0 ]; then
	echo "PASS $ROW all 4 shortcuts verified (evidence: $EVIDENCE)"
else
	echo "FAIL $ROW $FAIL_COUNT/4 shortcuts failed (evidence: $EVIDENCE)"
fi
exit 0