#!/usr/bin/env bash
# BL4747: the desktop supervisor in start-session.sh backs off exponentially
# (2 s doubling up to 300 s) and gives up after 10 consecutive failures with
# one log line, so a crash-looping sankasi-desktop cannot restart every 2 s
# forever (102k restarts on the test laptop) or keep the compositor out of idle. Extracts
# the supervisor block from the script, runs it with stub 'sankasi-desktop'
# and stub 'sleep' (which records the requested delays), and asserts the
# backoff doubles 2,4,8,..., the give-up lands after at most 10 starts.
set -euo pipefail
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
SRC="$(dirname "$0")/../start-session.sh"

# The supervisor block: from the DESKTOP_BIN override through DESKTOP_SUP_PID=$!, then the closing fi.
awk '/DESKTOP_BIN=/{f=1} f{print} f && /DESKTOP_SUP_PID=\$!/{print "fi"; exit}' "$SRC" > "$D/block.sh"
grep -q 'DESKTOP_BACKOFF' "$D/block.sh" || { echo "FAIL: the supervisor block has no BL4747 backoff"; exit 1; }
grep -q 'BL4747' "$D/block.sh" || { echo "FAIL: the supervisor block does not name BL4747"; exit 1; }
bash -n "$D/block.sh" || { echo "FAIL: the extracted block does not parse"; exit 1; }
grep -q 'SANKASI_DESKTOP_BIN\|DESKTOP_BIN' "$D/block.sh" || { echo "FAIL: the block does not use DESKTOP_BIN"; exit 1; }

mkdir -p "$D/log" "$D/bin"
# Stub sankasi-desktop: exits 1 instantly, counts starts.
cat > "$D/bin/sankasi-desktop" <<'EOF'
#!/bin/sh
n=$(( $(cat "$DESKTOP_FAIL_DIR/count" 2>/dev/null || echo 0) + 1 ))
echo "$n" > "$DESKTOP_FAIL_DIR/count"
exit 1
EOF
# Stub sleep: no waiting, record the requested delay.
cat > "$D/bin/sleep" <<'EOF'
#!/bin/sh
printf '%s\n' "$1" >> "$DESKTOP_FAIL_DIR/sleeps"
exit 0
EOF
chmod +x "$D/bin/sankasi-desktop" "$D/bin/sleep"
echo 0 > "$D/count"; : > "$D/sleeps"

# Run the block in a subshell whose COMPOSITOR_PID is this test's pid (alive).
(
  export PATH="$D/bin:$PATH" LOG_DIR="$D/log" COMPOSITOR_PID=$$ DESKTOP_SUP_PID="" SANKASI_DESKTOP_BIN="$D/bin/sankasi-desktop"
  export DESKTOP_FAIL_DIR="$D"
  bash "$D/block.sh"
) >/dev/null 2>"$D/err" &
SUP=$!
for i in $(seq 1 40); do
  grep -q 'giving up' "$D/log/desktop.log" 2>/dev/null && break
  sleep 0.5
done
kill "$SUP" 2>/dev/null || true
wait "$SUP" 2>/dev/null || true

starts=$(cat "$D/count")
[ "$starts" -le 10 ] || { echo "FAIL: sankasi-desktop was started $starts times (the 10-failure give-up did not stop the loop)"; exit 1; }
grep -q 'BL4747.*giving up' "$D/log/desktop.log" || { echo "FAIL: no give-up line in desktop.log"; cat "$D/log/desktop.log"; exit 1; }
# The backoff doubles from 2 and is capped at 300.
slept=$(cat "$D/sleeps")
echo "$slept" | grep -qx '2' || { echo "FAIL: first backoff is not 2: $slept"; exit 1; }
echo "$slept" | grep -qx '4' || { echo "FAIL: backoff does not double to 4: $slept"; exit 1; }
echo "$slept" | grep -qx '8' || { echo "FAIL: backoff does not double to 8: $slept"; exit 1; }
[ "$(echo "$slept" | sort -n | tail -1)" -le 300 ] || { echo "FAIL: backoff exceeded 300: $slept"; exit 1; }
echo "PASS BL4747 desktop backoff: $starts starts, sleeps were $(echo $slept | tr '\n' ' '), give-up logged"
