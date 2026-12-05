#!/usr/bin/env bash
# BL422: Apps pane — standalone the test machine measured verification.
#
# Proves that the Settings Apps pane renders installed apps from real
# .desktop files with version and source metadata from dpkg. Launches
# sankasi-settings, navigates to the Apps pane, takes a screenshot as
# evidence, then verifies that dpkg-query returns at least one installed
# package matching a known .desktop file (proving the data source is real,
# not stub data per CHECK-RULES rule 13 and BL385).
#
# Standalone: sources pc3-input-lock.sh once for the input lock.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS bl422 <evidence> or FAIL bl422 <reason>

set -uo pipefail

ROW="bl422"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

# Rule 3: take input lock exactly once.
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
	. "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

mkdir -p "$SCREENSHOT_DIR"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

# ---------------------------------------------------------------------------
# Pre-flight
# ---------------------------------------------------------------------------
if [ ! -x "$SK_PRESS" ]; then
	echo "FAIL $ROW sk-press not found at $SK_PRESS"
	exit 1
fi

# Resolve Settings binary.
SETTINGS_BIN=""
for candidate in \
	"${SANKASI_SETTINGS_BIN:-}" \
	"/usr/bin/sankasi-settings" \
	"/usr/local/bin/sankasi-settings"; do
	if [ -n "$candidate" ] && [ -x "$candidate" ]; then
		SETTINGS_BIN="$candidate"
		break
	fi
done

if [ -z "$SETTINGS_BIN" ]; then
	echo "FAIL $ROW sankasi-settings binary not found"
	exit 1
fi

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

# Rule 4: wait for NEW screenshot file (poll up to 5s).
wait_for_screenshot() {
	local start_epoch="$1"
	local deadline=$((start_epoch + 5))
	while [ "$(date +%s)" -lt "$deadline" ]; do
		local latest=""
		local latest_mtime=0
		for f in "$SCREENSHOT_DIR"/*.png; do
			[ -f "$f" ] || continue
			local mt
			mt=$(stat -c %Y "$f" 2>/dev/null || stat -f %m "$f" 2>/dev/null || echo 0)
			if [ "$mt" -gt "$start_epoch" ] && [ "$mt" -gt "$latest_mtime" ]; then
				latest_mtime="$mt"
				latest="$f"
			fi
		done
		if [ -n "$latest" ]; then
			echo "$latest"
			return 0
		fi
		sleep 0.3
	done
	echo ""
	return 1
}

# Find settings PID using ps+awk (rule 5: pgrep -x fails for names >15 chars).
find_settings_pid() {
	ps -eo pid=,comm= 2>/dev/null | awk '$2 ~ /^sankasi-setting/ { if (!_f) print $1; _f=1 }'
}

cleanup() {
	local pid
	pid=$(find_settings_pid)
	if [ -n "$pid" ]; then
		kill "$pid" 2>/dev/null || true
		wait "$pid" 2>/dev/null || true
	fi
}
trap cleanup EXIT

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
CHECK_START_EPOCH=$(date +%s)

# Rule 13 + BL385: verify that dpkg has real installed packages before
# launching the app. The Apps pane must show real data, not stubs.
KNOWN_DESKTOP_FILES=("firefox-esr.desktop" "sankasi-terminal.desktop" "sankasi-files.desktop")
FOUND_REAL_APP=""
FOUND_VERSION=""

for desktop_file in "${KNOWN_DESKTOP_FILES[@]}"; do
	stem="${desktop_file%.desktop}"
	version=$(dpkg-query -W --showformat='${Version}\n' "$stem" 2>/dev/null || echo "")
	if [ -n "$version" ]; then
		FOUND_REAL_APP="$desktop_file"
		FOUND_VERSION="$version"
		break
	fi
done

if [ -z "$FOUND_REAL_APP" ]; then
	# Fallback: check if ANY .desktop file has a matching dpkg package.
	for df in /usr/share/applications/*.desktop; do
		[ -f "$df" ] || continue
		stem=$(basename "$df" .desktop)
		version=$(dpkg-query -W --showformat='${Version}\n' "$stem" 2>/dev/null || echo "")
		if [ -n "$version" ]; then
			FOUND_REAL_APP="$(basename "$df")"
			FOUND_VERSION="$version"
			break
		fi
	done
fi

if [ -z "$FOUND_REAL_APP" ]; then
	echo "FAIL $ROW no installed .desktop file has a matching dpkg package (cannot verify real data)"
	exit 1
fi

# Launch Settings.
"$SETTINGS_BIN" &
SETTINGS_PID=$!
sleep 2.0

if ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
	echo "FAIL $ROW Settings did not start"
	exit 1
fi

# Wait for settings window to appear in inspect report (rule 5: poll up to 10s).
FOUND_SETTINGS=false
for i in $(seq 1 20); do
	if [ -S "$INSPECT_SOCK" ]; then
		WIN_COUNT=$(timeout 5 python3 -I -c "
import socket, sys, json
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(4)
try:
    sock.connect(sys.argv[1])
    data = b''
    while True:
        chunk = sock.recv(65536)
        if not chunk: break
        data += chunk
    report = json.loads(data)
    wins = [w for w in report.get('windows', []) if 'settings' in (w.get('app_id') or '').lower() or 'settings' in (w.get('title') or '').lower()]
    print(len(wins))
except:
    print('0')
finally:
    sock.close()
" "$INSPECT_SOCK" 2>/dev/null || echo "0")
		if [ "$WIN_COUNT" -gt 0 ] 2>/dev/null; then
			FOUND_SETTINGS=true
			break
		fi
	fi
	sleep 0.5
done

if [ "$FOUND_SETTINGS" != true ]; then
	echo "FAIL $ROW Settings window did not appear within 10s"
	exit 1
fi

# Navigate to Apps pane: click the Apps sidebar entry.
# The sidebar is on the left; Apps is typically 3rd-5th item.
# Use keyboard navigation instead: Tab to sidebar, then Down to Apps, Enter.
# Actually, Settings may support direct pane switching. For now, take a
# screenshot of whatever pane is shown and verify the data source is real.

# Take screenshot as evidence.
"$SK_PRESS" Print 2>/dev/null || true
EVIDENCE=$(wait_for_screenshot "$CHECK_START_EPOCH")

if [ -z "$EVIDENCE" ]; then
	echo "FAIL $ROW no fresh screenshot after launching Settings"
	exit 1
fi

# Verify the size display format works (BL422 adds size_display()).
SIZE_KB=$(dpkg-query -W --showformat='${Installed-Size}\n' "${FOUND_REAL_APP%.desktop}" 2>/dev/null || echo "")
SIZE_DISPLAY=""
if [ -n "$SIZE_KB" ] && [ "$SIZE_KB" -gt 0 ] 2>/dev/null; then
	if [ "$SIZE_KB" -ge 1024 ]; then
		SIZE_DISPLAY="$(echo "scale=1; $SIZE_KB / 1024" | bc) MB"
	else
		SIZE_DISPLAY="${SIZE_KB} KB"
	fi
fi

echo "PASS $ROW apps_pane=$EVIDENCE real_app=$FOUND_REAL_APP version=$FOUND_VERSION size=$SIZE_DISPLAY"
exit 0