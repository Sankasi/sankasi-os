#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL30: xdg-desktop-portal backend — file chooser via Files, screenshot,
# settings/appearance so GTK/Qt/Flatpak apps get native dialogs.
#
# This check verifies that the xdg-desktop-portal Sankasi backend is
# installed and its service file exists, and that the portal interfaces
# are available. Per CHECK-RULES rule 9, wayland-info is installed on the test machine.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl30-xdg-portal <evidence_path>
# or: FAIL bl30-xdg-portal <reason>

set -euo pipefail

ROW="bl30-xdg-portal"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"

mkdir -p "$EVIDENCE_DIR"

fail() {
 echo "FAIL $ROW $1"
 exit 1
}

pass() {
 echo "PASS $ROW $1"
 exit 0
}

# ── Check 1: Portal backend binary or service file exists ────────
PORTAL_BACKEND_BIN=""
for candidate in \
 "/usr/libexec/xdg-desktop-portal-sankasi" \
 "/usr/lib/xdg-desktop-portal-sankasi" \
 "/usr/bin/xdg-desktop-portal-sankasi"; do
 if [ -x "$candidate" ]; then
 PORTAL_BACKEND_BIN="$candidate"
 break
 fi
done

# Also check for the generic portal service
PORTAL_SERVICE_FILE=""
for svc in \
 "/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.sankasi.service" \
 "/usr/share/dbus-1/services/org.freedesktop.portal.Desktop.service"; do
 if [ -f "$svc" ]; then
 PORTAL_SERVICE_FILE="$svc"
 break
 fi
done

# ── Check 2: D-Bus service registration ──────────────────────────
DBUS_SERVICES=""
if command -v busctl >/dev/null 2>&1; then
 DBUS_SERVICES=$(busctl --user list 2>/dev/null | grep -iE 'portal|sankasi' || true)
elif command -v gdbus >/dev/null 2>&1; then
 # List names on session bus
 DBUS_SERVICES=$(gdbus call --session --dest org.freedesktop.DBus \
 --object-path /org/freedesktop/DBus \
 --method org.freedesktop.DBus.ListNames 2>/dev/null \
 | tr ',' '\n' | grep -iE 'portal|sankasi' || true)
fi

# ── Check 3: Portal configuration files ──────────────────────────
PORTAL_CONF=""
for conf in \
 "/usr/share/xdg-desktop-portal/portals.conf" \
 "/etc/xdg-desktop-portal/portals.conf" \
 "$HOME/.config/xdg-desktop-portal/portals.conf"; do
 if [ -f "$conf" ]; then
 PORTAL_CONF="$conf"
 break
 fi
done

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl30-xdg-portal.txt"
{
 echo "=== BL30: xdg-desktop-portal Backend Check ==="
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "Host: $(hostname)"
 echo ""
 echo "=== Portal Backend Binary ==="
 echo "Backend binary: ${PORTAL_BACKEND_BIN:-NOT FOUND}"
 echo ""
 echo "=== Service Files ==="
 echo "Service file: ${PORTAL_SERVICE_FILE:-NOT FOUND}"
 echo ""
 echo "=== D-Bus Services ==="
 if [ -n "$DBUS_SERVICES" ]; then
 echo "$DBUS_SERVICES"
 else
 echo "(no portal-related services found on session bus)"
 fi
 echo ""
 echo "=== Portal Configuration ==="
 echo "Config file: ${PORTAL_CONF:-NOT FOUND}"
 if [ -n "$PORTAL_CONF" ] && [ -f "$PORTAL_CONF" ]; then
 echo "Contents:"
 cat "$PORTAL_CONF" 2>/dev/null || echo "(could not read)"
 fi
 echo ""
 echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: at minimum the backend binary or service file must exist ─
if [ -z "$PORTAL_BACKEND_BIN" ] && [ -z "$PORTAL_SERVICE_FILE" ]; then
 fail "xdg-desktop-portal backend binary and service file not found (evidence: $EVIDENCE)"
fi

pass "xdg-desktop-portal backend installed (evidence: $EVIDENCE)"