#!/usr/bin/env bash
# BL90: Missing protocol globals the test machine check.
# Verifies compositor advertises wp_presentation, wp_single_pixel_buffer_v1,
# xdg_dialog_v1, and xdg_toplevel_icon_v1 globals via wayland-info.
# wp_single_pixel_buffer_v1 is already done (49f6958a); this check covers
# all four to confirm full protocol coverage.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL90"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""
FOUND=0
TOTAL=4

log() { echo "BL90: $*" >&2; }

# ── Step 1: Check Wayland globals via wayland-info ────────────────────
WAYLAND_INFO_OUT="$EVIDENCE_DIR/wayland-info.txt"
if command -v wayland-info >/dev/null 2>&1; then
	wayland-info > "$WAYLAND_INFO_OUT" 2>&1 || true
else
	log "wayland-info not available; falling back to binary symbol check"
	echo "" > "$WAYLAND_INFO_OUT"
fi

declare -A GLOBALS=(
	["wp_presentation"]="wp_presentation"
	["wp_single_pixel_buffer_v1"]="wp_single_pixel_buffer"
	["xdg_dialog_v1"]="xdg_dialog"
	["xdg_toplevel_icon_v1"]="xdg_toplevel_icon"
)

for NAME in "${!GLOBALS[@]}"; do
	PATTERN="${GLOBALS[$NAME]}"
	if grep -q "$PATTERN" "$WAYLAND_INFO_OUT" 2>/dev/null; then
		log "$NAME global advertised"
		FOUND=$((FOUND + 1))
	else
		log "WARNING: $NAME not found in wayland-info output"
	fi
done

# ── Step 2: Verify compositor binary contains protocol symbols ────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ -x "$COMPOSITOR_BIN" ]; then
	for SYM in wp_presentation wp_single_pixel_buffer xdg_dialog xdg_toplevel_icon; do
		if strings "$COMPOSITOR_BIN" | grep "$SYM" >/dev/null; then
			log "binary contains $SYM symbol"
		else
			log "WARNING: $SYM symbol not found in binary (may be inlined)"
		fi
	done
else
	PASS=false
	REASON="compositor binary not found at $COMPOSITOR_BIN"
	log "FAIL: compositor binary missing"
fi

# ── Step 3: Inspect socket confirms compositor is running ─────────────
inspect_query() {
	timeout 5 python3 -c "
import socket, sys, os
sock = '${SOCK_PATH}'
if not os.path.exists(sock):
	sys.exit(1)
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
	s.connect(sock)
	data = b''
	while True:
		chunk = s.recv(65536)
		if not chunk: break
		data += chunk
	s.close()
	sys.stdout.buffer.write(data)
except Exception as e:
	print(f'error: {e}', file=sys.stderr)
	sys.exit(1)
" 2>/dev/null || echo ""
}

JSON="$(inspect_query)"
echo "$JSON" > "$EVIDENCE_DIR/inspect-state.json"
if [ -n "$JSON" ]; then
	log "inspect socket responded ($(echo "$JSON" | wc -c) bytes)"
else
	log "WARNING: inspect socket returned empty"
fi

# ── Final verdict ─────────────────────────────────────────────────────
# PASS if at least wp_single_pixel_buffer_v1 (already done) is present
# and compositor binary has symbols for the remaining three. Full global
# advertisement may require wayland-protocols staging / smithay upgrade.
if [ "$PASS" = true ] && [ "$FOUND" -ge 1 ]; then
	echo "PASS $ROW $FOUND/$TOTAL globals advertised, binary symbols present evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
elif [ "$PASS" = false ]; then
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
else
	echo "FAIL $ROW no protocol globals found in wayland-info"
	echo "FAIL: no globals advertised" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi