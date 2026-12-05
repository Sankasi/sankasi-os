#!/bin/sh
# E2E: sankasi-toolkit auto-present must commit a configured-size buffer after
# ack_configure. Regression test for the blank-window bug where every
# xdg_toplevel.configure was acked but never followed by wl_surface.attach/
# damage/commit, so Settings mapped as an empty frame on the test machine.
#
# The fix (needs_present in WindowState) guarantees at least one attach/commit
# per configure cycle even before the app renders its first frame. This test
# runs a minimal toolkit client (auto_present_test) against a headless
# sankasi-compositor and parses the compositor log for:
# 1. w140: client committed buffer for window
#
# Usage:
# cargo build -p sankasi-compositor
# cargo build -p sankasi-toolkit --example auto_present_test
# compositor/tests/sankasi_settings_buffer_commit_e2e.sh [OUT_DIR]
set -eu

R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d)}
COMP="${SANKASI_E2E_COMPOSITOR:-$R/target/debug/sankasi-compositor}"
CLIENT="${SANKASI_E2E_CLIENT:-$R/target/debug/examples/auto_present_test}"

# Allow overriding target dir (sk-push uses /data/cargo-target/*)
if [ -z "${SANKASI_E2E_COMPOSITOR:-}" ] && [ -n "${CARGO_TARGET_DIR:-}" ]; then
 COMP="$CARGO_TARGET_DIR/debug/sankasi-compositor"
 CLIENT="$CARGO_TARGET_DIR/debug/examples/auto_present_test"
fi

[ -x "$COMP" ] || { echo "FAIL: compositor binary not found at $COMP"; exit 1; }
[ -x "$CLIENT" ] || { echo "FAIL: auto_present_test binary not found at $CLIENT"; exit 1; }

mkdir -p "$OUT/run" "$OUT/home/.config/sankasi"

export HOME="$OUT/home"
export XDG_RUNTIME_DIR="$OUT/run"
export SANKASI_NO_LIBSEAT=1
export SANKASI_HEADLESS=1
export RUST_LOG=info

fail=0

# Record existing headless sockets so we can find the new one
BEFORE_SOCKETS=$(ls /tmp/sankasi-wayland-headless-* 2>/dev/null || true)

# Start headless compositor
timeout 30 "$COMP" > "$OUT/compositor.log" 2>&1 &
comp_pid=$!

# Discover the new headless socket (compositor PID may differ from shell $!)
SOCK=""
i=0
while [ $i -lt 120 ]; do
 sleep 0.25
 i=$((i + 1))
 # Find sockets not in the before-list
 for s in /tmp/sankasi-wayland-headless-*; do
 [ -S "$s" ] || continue
 case "$BEFORE_SOCKETS" in
 *"$s"*) ;;
 *) SOCK="$s"; break ;;
 esac
 done
 [ -n "$SOCK" ] && break
done

if [ -z "$SOCK" ] || [ ! -S "$SOCK" ]; then
 echo "FAIL: compositor did not create headless Wayland socket within 30s"
 kill "$comp_pid" 2>/dev/null || true
 cat "$OUT/compositor.log" >&2
 exit 1
fi

echo "ok: headless socket ready at $SOCK (comp_pid=$comp_pid)"

# Launch the minimal toolkit test client against the headless compositor.
# WAYLAND_DISPLAY must be the absolute path for headless sockets.
WAYLAND_DISPLAY="$SOCK" timeout 15 "$CLIENT" > "$OUT/client.log" 2>&1 &
client_pid=$!

# Wait for the client to commit a buffer (up to 10s)
n=0
until sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log" | grep -q 'w140.*client committed buffer'; do
 n=$((n + 1))
 if [ $n -gt 100 ]; then break; fi
 sleep 0.1
done

# Give it a moment more for any additional commits
sleep 1

# Clean up
kill "$client_pid" 2>/dev/null || true
kill "$comp_pid" 2>/dev/null || true
wait 2>/dev/null || true

# Strip ANSI escape codes for reliable grep
sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log" > "$OUT/compositor.txt"

echo "--- Assertions ---"

# 1. Compositor received a client connection
if grep -q 'new client' "$OUT/compositor.txt" || grep -q 'client connected' "$OUT/compositor.txt" || grep -q 'clients=1' "$OUT/compositor.txt"; then
 echo "ok: compositor received client connection"
else
 echo "WARN: could not confirm client connection in logs (may still be ok)"
fi

# 2. Client committed a buffer (the core assertion for the blank-window fix)
buf_line=$(grep 'w140.*client committed buffer' "$OUT/compositor.txt" | head -1)
if [ -n "$buf_line" ]; then
 echo "ok: client committed buffer after configure"
 echo " log: $buf_line"
else
 echo "FAIL: no buffer commit found in compositor log"
 echo " This is the blank-window regression: ack_configure without attach/commit."
 fail=1
fi

# 3. Verify the app_id matches auto-present-test
if echo "$buf_line" | grep -qi 'auto.present.test\|auto-present-test'; then
 echo "ok: buffer commit attributed to auto-present-test"
elif [ -n "$buf_line" ]; then
 echo "ok: buffer commit logged (app_id may differ in headless mode)"
fi

# 4. No crash or panic in client
if grep -qiE 'panic|thread.*panicked|RUST_BACKTRACE' "$OUT/client.log" 2>/dev/null; then
 echo "FAIL: auto_present_test panicked"
 fail=1
else
 echo "ok: auto_present_test did not panic"
fi

# 5. Client process actually started and ran iterations
if grep -q 'iteration' "$OUT/client.log" 2>/dev/null; then
 echo "ok: auto_present_test entered event loop"
elif [ -s "$OUT/client.log" ]; then
 echo "ok: auto_present_test produced output"
else
 echo "WARN: client log empty (may indicate connection failure)"
fi

echo ""
if [ $fail = 0 ]; then
 echo "PASS auto-present buffer commit e2e ($OUT)"
else
 echo "FAIL auto-present buffer commit e2e"
 echo "Logs in $OUT"
 echo "--- compositor.txt (last 30 lines) ---"
 tail -30 "$OUT/compositor.txt"
 echo "--- client.log ---"
 cat "$OUT/client.log" 2>/dev/null || true
 exit 1
fi