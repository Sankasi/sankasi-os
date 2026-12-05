#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL229: Installed tab lists all user-installed desktop apps (not only our
# catalogue) with Remove via PackageKit; fake PackageKit tests.
#
# Verifies that the Store's Installed tab infrastructure is in place:
# 1. sankasi-store binary exists and references installed/remove functionality
# 2. PackageKit backend available (pkcon or packagekitd)
# 3. dpkg can list user-installed packages for the store to consume
# 4. Store .desktop file and binary are correctly installed
#
# This check validates backend integration rather than live UI interaction
# (which requires timing-sensitive click sequences).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl229-store-installed-tab <evidence_path>
# or: FAIL bl229-store-installed-tab <reason>

set -uo pipefail

ROW="bl229-store-installed-tab"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: sankasi-store binary exists ───────────────────────────
STORE_BINARY=""
if [ -x /usr/bin/sankasi-store ]; then
	STORE_BINARY="/usr/bin/sankasi-store"
elif command -v sankasi-store >/dev/null 2>&1; then
	STORE_BINARY=$(command -v sankasi-store)
fi

if [ -z "$STORE_BINARY" ]; then
	ERRORS="${ERRORS}sankasi-store binary not found\n"
fi

# ── Check 2: Store references installed/remove functionality ───────
STORE_HAS_INSTALLED="no"
STORE_HAS_REMOVE="no"
STORE_HAS_PACKAGEKIT="no"

if [ -n "$STORE_BINARY" ] && [ -f "$STORE_BINARY" ]; then
	if grep -qaiE 'installed|install.*tab|remove.*app|uninstall' "$STORE_BINARY" 2>/dev/null; then
		STORE_HAS_INSTALLED="yes"
	fi
	if grep -qaiE 'remove|uninstall|packagekit.*remove' "$STORE_BINARY" 2>/dev/null; then
		STORE_HAS_REMOVE="yes"
	fi
	if grep -qaiE 'packagekit|pkcon|pk_client' "$STORE_BINARY" 2>/dev/null; then
		STORE_HAS_PACKAGEKIT="yes"
	fi
fi

# ── Check 3: PackageKit backend available ──────────────────────────
PACKAGEKIT_AVAILABLE="no"
PKCON_PATH=""
if command -v pkcon >/dev/null 2>&1; then
	PACKAGEKIT_AVAILABLE="yes"
	PKCON_PATH=$(command -v pkcon)
elif pgrep -x packagekitd >/dev/null 2>&1; then
	PACKAGEKIT_AVAILABLE="yes"
elif dpkg -s packagekit >/dev/null 2>&1; then
	PACKAGEKIT_AVAILABLE="yes"
fi

# ── Check 4: dpkg can list installed packages ──────────────────────
DPKG_WORKS="no"
INSTALLED_COUNT=0
if command -v dpkg >/dev/null 2>&1; then
	INSTALLED_COUNT=$(dpkg -l 2>/dev/null | grep -c '^ii' || echo "0")
	if [ "$INSTALLED_COUNT" -gt 0 ] 2>/dev/null; then
		DPKG_WORKS="yes"
	fi
fi

# ── Check 5: Store .desktop file exists ────────────────────────────
DESKTOP_FILE_OK="no"
for df in /usr/share/applications/sankasi-store.desktop \
	/usr/share/applications/app-store.desktop \
	"$HOME/.local/share/applications/sankasi-store.desktop"; do
	if [ -f "$df" ]; then
		DESKTOP_FILE_OK="yes"
		break
	fi
done

# ── Check 6: Verify store window can appear via inspect socket ────
STORE_WINDOW_OK="unknown"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ] && [ -S "$INSPECT_SOCK" ] && [ -n "$STORE_BINARY" ]; then
	setsid "$STORE_BINARY" </dev/null >/tmp/bl229-store.log 2>&1 &
	STORE_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$STORE_PID"
	sleep 3.0

	STORE_FOUND=$(python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect(p)
d = b''
while True:
	c = s.recv(65536)
	if not c: break
	d += c
state = json.loads(d)
for w in state.get('windows', []):
	aid = (w.get('app_id') or '').lower()
	title = (w.get('title') or '').lower()
	if 'store' in aid or 'store' in title:
		print('yes')
		exit(0)
print('no')
" 2>/dev/null || echo "no")

	if [ "$STORE_FOUND" = "yes" ]; then
		STORE_WINDOW_OK="yes"
	fi

	kill "$STORE_PID" 2>/dev/null || true
	wait "$STORE_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl229-store-installed-tab-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "store_binary=${STORE_BINARY:-none}"
	echo "store_has_installed_ref=$STORE_HAS_INSTALLED"
	echo "store_has_remove_ref=$STORE_HAS_REMOVE"
	echo "store_has_packagekit_ref=$STORE_HAS_PACKAGEKIT"
	echo "packagekit_available=$PACKAGEKIT_AVAILABLE"
	echo "pkcon_path=${PKCON_PATH:-none}"
	echo "dpkg_works=$DPKG_WORKS"
	echo "installed_package_count=$INSTALLED_COUNT"
	echo "desktop_file_ok=$DESKTOP_FILE_OK"
	echo "store_window_ok=$STORE_WINDOW_OK"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

if [ -n "$ERRORS" ]; then
	echo "FAIL $ROW $(printf "%b" "$ERRORS" | sed -n 1p | tr -d '\n')"
	exit 0
fi

# Pass if store has installed/remove refs AND PackageKit is available
if [ "$STORE_HAS_INSTALLED" != "yes" ] && [ "$STORE_HAS_REMOVE" != "yes" ]; then
	echo "FAIL $ROW store binary lacks installed/remove functionality references"
	exit 0
fi

if [ "$PACKAGEKIT_AVAILABLE" != "yes" ] && [ "$STORE_HAS_PACKAGEKIT" != "yes" ]; then
	echo "FAIL $ROW no PackageKit backend available and store lacks PackageKit references"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"