#!/bin/bash
# BL3484: runs inside `dbus-run-session` — the AT-SPI bus, the live Music
# binary with a fixture library, then the Atspi queries. $1 = music binary,
# $2 = fixture music dir, $3 = query script.
set -u
MUSIC="$1"; FIXTURE_DIR="$2"; QUERY="$3"
OUT="$(mktemp)"
LAUNCHER=/usr/libexec/at-spi-bus-launcher

"$LAUNCHER" --launch-immediately >/dev/null 2>&1 &
for _ in $(seq 1 150); do
  gdbus call --session --dest org.a11y.Bus \
    --object-path /org/a11y/bus \
    --method org.a11y.Bus.GetAddress >/dev/null 2>&1 && break
  sleep 0.2
done

# Launch Music with the fixture library directory.
"$MUSIC" --music-dir "$FIXTURE_DIR" >"$OUT" 2>&1 &
MUSIC_PID=$!

# Wait for the window to map (the provider prints READY or we poll).
for _ in $(seq 1 150); do
  # Check if the app registered on the accessibility bus.
  gdbus call --session --dest org.a11y.Bus \
    --object-path /org/a11y/bus \
    --method org.a11y.Bus.GetAddress >/dev/null 2>&1 && break
  sleep 0.2
done
# Extra settle time for the window to map and the a11y tree to publish.
sleep 2.0

python3 "$QUERY"
RC=$?

sleep 0.3
echo "--- music provider output:"
cat "$OUT"
kill $MUSIC_PID 2>/dev/null
wait $MUSIC_PID 2>/dev/null
rm -f "$OUT"
exit $RC