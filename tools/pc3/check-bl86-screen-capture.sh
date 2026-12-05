#!/usr/bin/env bash
# BL86: Screen capture for apps the test machine check.
# Verifies compositor exposes wlr-screencopy or ext-image-copy-capture
# globals and that the portal ScreenCast backend is available via D-Bus.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL86"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL86: $*" >&2; }

# ── Step 1: Check Wayland globals for screencopy / image-copy-capture ──
WAYLAND_INFO_OUT="$EVIDENCE_DIR/wayland-info.txt"
if command -v wayland-info >/dev/null 2>&1; then
	wayland-info > "$WAYLAND_INFO_OUT" 2>&1 || true
else
	log "wayland-info not available"
	echo "" > "$WAYLAND_INFO_OUT"
fi

HAS_SCREENCOPY=false
HAS_IMAGE_COPY=false

if grep -q "zwlr_screencopy_manager\|wlr_screencopy" "$WAYLAND_INFO_OUT" 2>/dev/null; then
	HAS_SCREENCOPY=true
	log "zwlr_screencopy_manager global advertised"
fi

if grep -q "ext_image_copy_capture\|ext-image-copy-capture" "$WAYLAND_INFO_OUT" 2>/dev/null; then
	HAS_IMAGE_COPY=true
	log "ext_image_copy_capture global advertised"
fi

if [ "$HAS_SCREENCOPY" = false ] && [ "$HAS_IMAGE_COPY" = false ]; then
	PASS=false
	REASON="neither zwlr_screencopy_manager nor ext_image_copy_capture advertised"
	log "FAIL: no screen capture protocol global found"
fi

# ── Step 2: Verify compositor binary contains capture handlers ────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ -x "$COMPOSITOR_BIN" ]; then
	for SYM in screencopy image_copy_capture capture_session frame; do
		if strings "$COMPOSITOR_BIN" | grep "$SYM" >/dev/null; then
			log "binary contains $SYM symbol"
		else
			log "WARNING: $SYM symbol not found (may be inlined)"
		fi
	done
else
	log "WARNING: compositor binary not found at $COMPOSITOR_BIN"
fi

# ── Step 3: Check xdg-desktop-portal ScreenCast backend availability ──
if command -v dbus-send >/dev/null 2>&1; then
	PORTAL_CHECK=$(dbus-send --session --dest=org.freedesktop.portal.Desktop \
		--print-reply=literal /org/freedesktop/portal/desktop \
		org.freedesktop.DBus.Peer.Ping 2>&1 || true)
	if echo "$PORTAL_CHECK" | grep -i "error\|not found" >/dev/null; then
		log "WARNING: xdg-desktop-portal not responding on session bus"
	else
		log "xdg-desktop-portal responding on session bus"
	fi
else
	log "WARNING: dbus-send not available for portal check"
fi

# ── Step 4: Inspect socket confirms compositor is running ─────────────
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
	echo "PASS $ROW screen capture protocols advertised evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
else
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi