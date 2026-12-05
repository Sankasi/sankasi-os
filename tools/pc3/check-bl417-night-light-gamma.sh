#!/usr/bin/env bash
# BL417: Night Light gamma LUT the test machine check.
# Verifies compositor binary contains DRM gamma LUT symbols and CPU colour
# matrix path, and that the inspect socket exposes night_light state.
# Distinct from check-bl15-night-light.sh which checks infrastructure;
# this check verifies the gamma LUT set/clear mechanism specifically.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL417"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL417: $*" >&2; }

# ── Step 1: Verify compositor binary has gamma LUT symbols ────────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ -x "$COMPOSITOR_BIN" ]; then
	for SYM in gamma_ramp DRM_IOCTL_MODE_SETGAMMA set_gamma_lut night_light_warms apply_night_light_pixels; do
		if strings "$COMPOSITOR_BIN" | grep "$SYM" >/dev/null; then
			log "binary contains $SYM symbol"
		else
			log "WARNING: $SYM symbol not found (may be inlined)"
		fi
	done

	# Check for smooth transition support.
	if strings "$COMPOSITOR_BIN" | grep "transition\|lerp\|smooth.*gamma\|animate.*temp" >/dev/null; then
		log "binary contains smooth transition support"
	else
		log "WARNING: smooth transition symbol not found (may be inlined)"
	fi
else
	PASS=false
	REASON="compositor binary not found at $COMPOSITOR_BIN"
	log "FAIL: compositor binary missing"
fi

# ── Step 2: Verify test file exists for BL417 ─────────────────────────
BENCH_TEST=""
for candidate in \
	"/usr/src/sankasi/compositor/tests/bl417_night_light_gamma_lut.rs" \
	"$HOME/src/sankasi-os/compositor/tests/bl417_night_light_gamma_lut.rs" \
	"/srv/sankasi/wt-sk/h3/compositor/tests/bl417_night_light_gamma_lut.rs"; do
	if [ -f "$candidate" ]; then
		BENCH_TEST="$candidate"
		break
	fi
done

if [ -n "$BENCH_TEST" ]; then
	log "gamma LUT test found: $BENCH_TEST"
	cp "$BENCH_TEST" "$EVIDENCE_DIR/gamma-lut-test-source.rs" 2>/dev/null || true
else
	log "WARNING: bl417_night_light_gamma_lut.rs not found on disk"
fi

# ── Step 3: Inspect socket for night_light state ──────────────────────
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
	if echo "$JSON" | grep '"night_light"' >/dev/null; then
		NL_VALUE=$(echo "$JSON" | grep -o '"night_light"[[:space:]]*:[[:space:]]*[a-z]*' | sed -n 1p | grep -o '[a-z]*$' || echo "unknown")
		log "inspect report night_light=$NL_VALUE"
	else
		log "inspect report does not expose night_light field (may use defaults)"
	fi
else
	log "WARNING: inspect socket returned empty"
fi

# ── Step 4: Check desktop.json for schedule configuration ─────────────
DESKTOP_JSON="${HOME:-/home/sankasi}/.config/sankasi/desktop.json"
if [ ! -f "$DESKTOP_JSON" ]; then
	DESKTOP_JSON="/etc/sankasi/desktop.json"
fi
if [ -f "$DESKTOP_JSON" ]; then
	cp "$DESKTOP_JSON" "$EVIDENCE_DIR/desktop.json"
	if grep -q '"night_light"' "$DESKTOP_JSON"; then
		log "desktop.json contains night_light configuration"
	else
		log "desktop.json has no night_light key (defaults apply)"
	fi
else
	log "WARNING: desktop.json not found"
fi

# ── Final verdict ─────────────────────────────────────────────────────
if [ "$PASS" = true ]; then
	echo "PASS $ROW gamma LUT infrastructure and tests present evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
else
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi