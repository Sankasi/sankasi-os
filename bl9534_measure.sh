#!/bin/bash
# BL9534: measure Settings open time exactly like pc5-usercheck.sh
# Success criterion: < 1500 ms from launch to app_id appearing in session.log
set -e
export XDG_RUNTIME_DIR=/run/user/$(id -u) WAYLAND_DISPLAY=wayland-0
L="$HOME/.local/state/sankasi/session.log"
BINARY="${1:-/usr/local/bin/sankasi-settings.bl9534}"

# Count current app_id lines (strip ANSI codes first, matching pc5-usercheck.sh method)
n0=$(sed 's/\x1b\[[0-9;]*m//g' "$L" 2>/dev/null | grep -c 'app_id.*sankasi-settings' || echo 0)

# Launch and time
t0=$(date +%s%N)
("$BINARY" >/dev/null 2>&1 &)
SETTINGS_PID=$!
echo "Started PID=$SETTINGS_PID n0=$n0"

# Poll for new app_id line (same method as pc5-usercheck.sh: sleep 0.25 per iteration)
found=0
for i in $(seq 1 120); do
    sleep 0.25
    n1=$(sed 's/\x1b\[[0-9;]*m//g' "$L" 2>/dev/null | grep -c 'app_id.*sankasi-settings' || echo 0)
    if [ "$n1" -gt "$n0" ]; then
        found=1
        break
    fi
done

ms=$(( ($(date +%s%N) - t0) / 1000000 ))

if [ "$found" -eq 1 ]; then
    echo "BL9534-MEASURE: Settings appeared in ${ms} ms (PID $SETTINGS_PID)"
    if [ "$ms" -gt 1500 ]; then
        echo "BL9534-FAIL: ${ms} ms exceeds 1500 ms threshold"
    else
        echo "BL9534-PASS: ${ms} ms is under 1500 ms threshold"
    fi
else
    echo "BL9534-FAIL: Settings did not appear within 30 s"
fi

# Cleanup: kill only the PID we started
kill "$SETTINGS_PID" 2>/dev/null || true