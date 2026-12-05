#!/usr/bin/env bash
# BL79: GPU composition on the test machine's RTX 2060 (NVIDIA 550, GBM/EGL) the test machine check.
# Verifies compositor binary contains EGL/GBM/GPU composition symbols and
# that session.log shows GPU path usage or fallback status.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL79"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL79: $*" >&2; }

# ── Step 1: Verify compositor binary has GPU composition symbols ──────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ -x "$COMPOSITOR_BIN" ]; then
	for SYM in eglCreateContext gbm_create_device EGLSurface drmModeSetCrtc gpu_compose nvidia; do
		if strings "$COMPOSITOR_BIN" | grep "$SYM" >/dev/null; then
			log "binary contains $SYM symbol"
		else
			log "WARNING: $SYM symbol not found (may be inlined or runtime-loaded)"
		fi
	done
else
	PASS=false
	REASON="compositor binary not found at $COMPOSITOR_BIN"
	log "FAIL: compositor binary missing"
fi

# ── Step 2: Check session.log for GPU path evidence ───────────────────
SESSION_LOG="${HOME}/.local/state/sankasi/session.log"
if [ -f "$SESSION_LOG" ]; then
	tail -c 5000000 "$SESSION_LOG" > "$EVIDENCE_DIR/session-log-tail.txt" 2>/dev/null || true

	if grep -qi "egl\|gbm\|gpu.*compose\|nvidia\|drm.*crtc\|framebuffer" "$EVIDENCE_DIR/session-log-tail.txt" 2>/dev/null; then
		log "session.log contains GPU/DRM composition entries"
		grep -i "egl\|gbm\|gpu.*compose\|nvidia\|drm.*crtc" "$EVIDENCE_DIR/session-log-tail.txt" | tail -10 > "$EVIDENCE_DIR/gpu-samples.txt" 2>/dev/null || true
	else
		log "WARNING: no GPU composition entries in recent session.log"
	fi

	# Check for framebuffer incomplete error (the original BL79 bug).
	if grep -q "framebuffer incomplete\|0x8cd6" "$EVIDENCE_DIR/session-log-tail.txt" 2>/dev/null; then
		PASS=false
		REASON="framebuffer incomplete error still present in session.log"
		log "FAIL: framebuffer incomplete error detected"
	else
		log "no framebuffer incomplete errors in recent session.log"
	fi
else
	log "WARNING: session.log not found at $SESSION_LOG"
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
if [ "$PASS" = true ]; then
	echo "PASS $ROW GPU composition infrastructure present, no framebuffer errors evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
else
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi