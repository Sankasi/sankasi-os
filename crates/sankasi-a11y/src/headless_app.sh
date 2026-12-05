#!/bin/bash
# BL3572: Each test starts its own private dbus-daemon so the at-spi-bus-launcher,
# the app, and the python client all share one bus with a consistent server GUID.
# This avoids the "Server GUID mismatch" that occurs when multiple tests race on
# the shared dbus-run-session bus.
#
# env: APP (the accessible name of the application), EXPECT (json [[role name, name], ...]),
# PRESS (name of the control to press or ""), WANT_REQUEST (the line the app must print
# for the press), WANT_LINES (more lines it must have printed, one per line), QUERY (the python script).
set -u

# Spawn a private session bus for this test run.
BUS_SOCKET="$(mktemp -u /tmp/sankasi-atspi-bus-XXXXXX)"
# BL3717: and a runtime dir of its own: the at-spi-bus-launcher puts the accessibility bus at $XDG_RUNTIME_DIR/at-spi/bus_N, so two tests
# running at once (bl3436 and bl3480 do) shared one socket path and the app was handed an address whose server GUID was the other's
# ("Server GUID mismatch")
RUNDIR="$(mktemp -d /tmp/sankasi-atspi-run-XXXXXX)"
chmod 700 "$RUNDIR"
export XDG_RUNTIME_DIR="$RUNDIR"
OUT=""; APP_PID=""; BUS_PID=""; ATSPI_PID=""
# BL3717: dbus-daemon prints the address and the pid on two lines (it is not a shell assignment, so the old `eval` ran the address as a
# command: "No such file or directory", the session bus stayed the inherited one, "Server GUID mismatch", and BUS_PID was unset)
BUS_INFO="$(dbus-daemon --session --fork --print-address=1 --print-pid=1 --address="unix:path=$BUS_SOCKET")"
DBUS_SESSION_BUS_ADDRESS="$(printf '%s\n' "$BUS_INFO" | sed -n 1p)"
BUS_PID="$(printf '%s\n' "$BUS_INFO" | sed -n 2p)"
export DBUS_SESSION_BUS_ADDRESS

cleanup() {
  [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null
  [ -n "$ATSPI_PID" ] && kill "$ATSPI_PID" 2>/dev/null
  [ -n "$BUS_PID" ] && kill "$BUS_PID" 2>/dev/null
  rm -f "$BUS_SOCKET" "$OUT"
  rm -rf "$RUNDIR"
}
trap cleanup EXIT

OUT="$(mktemp)"

# Start the accessibility bus launcher on our private bus.
/usr/libexec/at-spi-bus-launcher --launch-immediately >/dev/null 2>&1 &
ATSPI_PID=$!
for _ in $(seq 1 150); do
  gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.a11y.Bus.GetAddress >/dev/null 2>&1 && break
  sleep 0.2
done

# Start the app (serving test binary).
"$@" >"$OUT" 2>&1 &
APP_PID=$!
for _ in $(seq 1 150); do grep -q "READY\|NOPROVIDER" "$OUT" && break; sleep 0.2; done
if grep -q "NOPROVIDER" "$OUT"; then cat "$OUT"; exit 3; fi

# Run the AT-SPI client query.
python3 "$QUERY"; RC=$?
sleep 0.3

echo "--- app saw:"; cat "$OUT"
while IFS= read -r want; do
  [ -n "$want" ] && { grep -qF "$want" "$OUT" || { echo "FAIL the app never printed: $want"; RC=1; }; }
done <<< "${WANT_LINES:-}"
if [ -n "${WANT_REQUEST:-}" ]; then grep -q "^$WANT_REQUEST" "$OUT" || { echo "FAIL the app never received: $WANT_REQUEST"; RC=1; }; fi

exit $RC
