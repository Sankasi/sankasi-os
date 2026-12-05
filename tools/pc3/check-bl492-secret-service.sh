#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL492: Secret Service keyring daemon running after login — the test machine standalone check.
#
# Verifies that gnome-keyring-daemon is running in the user session and
# that the org.freedesktop.secrets D-Bus service is available, proving
# the PAM auto_start integration works on real hardware. Also checks
# that the GNOME_KEYRING_CONTROL environment variable is set (injected
# by pam_gnome_keyring.so on successful auth).
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl492-secret-service <evidence_path>
# or: FAIL bl492-secret-service <reason>

set -euo pipefail

ROW="bl492-secret-service"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ── Step 1: Check gnome-keyring-daemon is running ────────────────
KEYRING_PID=$(ps -eo pid=,comm= | awk '$2 ~ /^gnome-keyring-d/ { if (!_f) print $1; _f=1 }' || true)
KEYRING_RUNNING="false"
if [ -n "$KEYRING_PID" ]; then
 KEYRING_RUNNING="true"
fi

# ── Step 2: Check GNOME_KEYRING_CONTROL env var is set ───────────
# This variable is injected by pam_gnome_keyring.so on successful login.
# We read it from the running session's environment via /proc.
KEYRING_CONTROL=""
if [ -n "$KEYRING_PID" ] && [ -f "/proc/$KEYRING_PID/environ" ]; then
 KEYRING_CONTROL=$(tr '\0' '\n' < "/proc/$KEYRING_PID/environ" 2>/dev/null \
 | grep '^GNOME_KEYRING_CONTROL=' | cut -d= -f2- || true)
fi
# Also check our own environment (may have been inherited).
if [ -z "$KEYRING_CONTROL" ] && [ -n "${GNOME_KEYRING_CONTROL:-}" ]; then
 KEYRING_CONTROL="$GNOME_KEYRING_CONTROL"
fi

KEYRING_CONTROL_SET="false"
if [ -n "$KEYRING_CONTROL" ]; then
 KEYRING_CONTROL_SET="true"
fi

# ── Step 3: Check org.freedesktop.secrets D-Bus service ──────────
SECRETS_SERVICE="false"
if command -v busctl >/dev/null 2>&1; then
 if busctl --user list 2>/dev/null | grep 'org.freedesktop.secrets' >/dev/null; then
 SECRETS_SERVICE="true"
 fi
elif command -v dbus-send >/dev/null 2>&1; then
 # Try to call the ListCollections method; success means the service is up.
 if dbus-send --session --dest=org.freedesktop.secrets \
 --print-reply /org/freedesktop/secrets \
 org.freedesktop.DBus.Introspectable.Introspect >/dev/null 2>&1; then
 SECRETS_SERVICE="true"
 fi
fi

# ── Step 4: Check gnome-keyring package is installed ─────────────
KEYRING_INSTALLED="false"
if dpkg -l gnome-keyring 2>/dev/null | grep '^ii' >/dev/null; then
 KEYRING_INSTALLED="true"
fi

# ── Write evidence file ──────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl492-secret-service.txt"
{
 echo "BL492: Secret Service keyring daemon after login."
 echo ""
 echo "gnome-keyring-daemon running: $KEYRING_RUNNING (PID: ${KEYRING_PID:-none})"
 echo "GNOME_KEYRING_CONTROL set: $KEYRING_CONTROL_SET (${KEYRING_CONTROL:-unset})"
 echo "org.freedesktop.secrets on D-Bus: $SECRETS_SERVICE"
 echo "gnome-keyring package installed: $KEYRING_INSTALLED"
 echo ""
 echo "Verification method:"
 echo " - ps scan for gnome-keyring-daemon process"
 echo " - /proc/<pid>/environ for GNOME_KEYRING_CONTROL"
 echo " - busctl/dbus-send for org.freedesktop.secrets"
 echo " - dpkg -l for package installation"
} > "$EVIDENCE"

# ── Verdict ───────────────────────────────────────────────────────
# PASS when all three conditions hold:
# 1. gnome-keyring-daemon is running (PAM auto_start worked)
# 2. GNOME_KEYRING_CONTROL is set (PAM injected the socket path)
# 3. org.freedesktop.secrets is available on the session bus
#
# This proves the full chain: PAM unlocks keyring at login → daemon
# starts → D-Bus service registered → apps can store secrets.

if [ "$KEYRING_RUNNING" != "true" ]; then
 echo "FAIL $ROW gnome-keyring-daemon not running; evidence=$EVIDENCE"
 exit 0
fi

if [ "$KEYRING_CONTROL_SET" != "true" ]; then
 echo "FAIL $ROW GNOME_KEYRING_CONTROL not set (PAM may not have unlocked keyring); evidence=$EVIDENCE"
 exit 0
fi

if [ "$SECRETS_SERVICE" != "true" ]; then
 echo "FAIL $ROW org.freedesktop.secrets not on session bus; evidence=$EVIDENCE"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0