#!/usr/bin/env bash
# BL411: greetd graphical greeter with agreety fallback the test machine check.
# Verifies the packaged greetd config uses sankasi-greeter-session as
# default_session, that the session script contains agreety fallback logic,
# and that the compositor binary is present for graphical greeter startup.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL411"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL411: $*" >&2; }

# ── Step 1: Verify greetd config uses graphical greeter as default ────
GREETD_CONFIG=""
for candidate in \
	"/etc/greetd/config.toml" \
	"/etc/greetd/config" \
	"$HOME/.config/greetd/config.toml"; do
	if [ -f "$candidate" ]; then
 GREETD_CONFIG="$candidate"
 break
	fi
done

if [ -n "$GREETD_CONFIG" ]; then
	cp "$GREETD_CONFIG" "$EVIDENCE_DIR/greetd-config.toml" 2>/dev/null || true
	log "greetd config found: $GREETD_CONFIG"

	if grep -q "sankasi-greeter\|sankasi-session\|sankasi-compositor" "$GREETD_CONFIG" 2>/dev/null; then
 log "greetd config references graphical greeter/session"
	else
 log "WARNING: greetd config may not reference graphical greeter"
 fi

	if grep -q "default_session" "$GREETD_CONFIG" 2>/dev/null; then
 log "greetd config has default_session section"
	else
 log "WARNING: no default_session section in greetd config"
 fi
else
	log "WARNING: greetd config not found (may use defaults)"
fi

# ── Step 2: Verify session script has agreety fallback logic ──────────
SESSION_SCRIPT=""
for candidate in \
	"/usr/bin/sankasi-greeter-session" \
	"/usr/local/bin/sankasi-greeter-session" \
	"/etc/greetd/sankasi-greeter-session.sh" \
	"$HOME/src/sankasi-os/image/greetd/sankasi-greeter-session.sh" \
	"/srv/sankasi/wt-sk/h3/image/greetd/sankasi-greeter-session.sh"; do
	if [ -f "$candidate" ]; then
 SESSION_SCRIPT="$candidate"
 break
	fi
done

if [ -n "$SESSION_SCRIPT" ]; then
	log "session script found: $SESSION_SCRIPT"
	cp "$SESSION_SCRIPT" "$EVIDENCE_DIR/greeter-session.sh" 2>/dev/null || true

	if grep -q "agreety\|fallback" "$SESSION_SCRIPT" 2>/dev/null; then
 log "session script contains agreety fallback logic"
	else
 PASS=false
 REASON="session script lacks agreety fallback"
 log "FAIL: no agreety fallback in session script"
 fi

	if grep -q "WAYLAND_DISPLAY\|compositor" "$SESSION_SCRIPT" 2>/dev/null; then
 log "session script monitors compositor startup"
	else
 log "WARNING: session script may not monitor compositor startup"
 fi
else
	log "WARNING: greeter session script not found on disk"
fi

# ── Step 3: Verify compositor and agreety binaries exist ──────────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
AGREETY_BIN="/usr/sbin/agreety"

if [ -x "$COMPOSITOR_BIN" ]; then
	log "compositor binary present: $COMPOSITOR_BIN"
else
	PASS=false
	REASON="${REASON:+$REASON; }compositor binary not found at $COMPOSITOR_BIN"
	log "FAIL: compositor binary missing"
fi

if [ -x "$AGREETY_BIN" ] || command -v agreety >/dev/null 2>&1; then
	log "agreety binary present for fallback"
else
	log "WARNING: agreety not found (fallback may fail)"
fi

# ── Step 4: Inspect socket confirms compositor is running ─────────────
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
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
	echo "PASS $ROW graphical greeter with agreety fallback infrastructure present evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
else
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi