#!/bin/bash
# Runs inside `dbus-run-session`: the AT-SPI bus, the demo provider, then the Atspi queries. $1 = demo_provider binary, $2 = query script.
set -u
DEMO="$1"; QUERY="$2"; OUT="$(mktemp)"
LAUNCHER=/usr/libexec/at-spi-bus-launcher
"$LAUNCHER" --launch-immediately >/dev/null 2>&1 &
for _ in $(seq 1 150); do
  gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.a11y.Bus.GetAddress >/dev/null 2>&1 && break
  sleep 0.2
done
"$DEMO" --seconds 90 >"$OUT" 2>&1 &
DEMO_PID=$!
for _ in $(seq 1 150); do grep -q "^READY\|^NOPROVIDER" "$OUT" && break; sleep 0.2; done
if grep -q "^NOPROVIDER" "$OUT"; then cat "$OUT"; kill $DEMO_PID 2>/dev/null; exit 3; fi
python3 "$QUERY"; RC=$?
sleep 0.3
echo "--- provider saw:"; cat "$OUT"
grep -q "REQUEST Activate NewFolder" "$OUT" || { echo "FAIL the app never received the Activate request"; RC=1; }
grep -q "REQUEST SetValue Volume 45" "$OUT" || { echo "FAIL the app never received the SetValue request"; RC=1; }
grep -q "REQUEST Focus Search" "$OUT" || { echo "FAIL the app never received the Focus request"; RC=1; }
kill $DEMO_PID 2>/dev/null
rm -f "$OUT"
exit $RC
