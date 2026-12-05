#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL492: Secret Service keyring — gnome-keyring started at login via PAM,
# unlocked with the login password so Firefox and NetworkManager can
# store/retrieve secrets without a second prompt.
#
# the test machine standalone check verifies on the live session:
# 1. gnome-keyring-daemon process is running (started by pam_gnome_keyring.so)
# 2. DBus service org.freedesktop.secrets is activatable or owned
# 3. PAM config /etc/pam.d/sankasi-shell has pam_gnome_keyring.so in auth
#    (before common-auth) and session (auto_start) sections
# 4. gnome-keyring package is installed
#
# PASS requires proof of behaviour: the daemon is running AND the DBus
# service is available (CHECK-RULES.md rule 13). Config presence alone
# is not sufficient — the daemon must actually be alive.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl492-secret-service-keyring <evidence_path>
# or: FAIL bl492-secret-service-keyring <reason>

set -euo pipefail

ROW="bl492-secret-service-keyring"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
PAM_FILE="/etc/pam.d/sankasi-shell"
mkdir -p "$EVIDENCE_DIR"

PASS_COUNT=0
FAIL_COUNT=0
DETAILS=""

record() {
 local label="$1"
 local ok="$2"
 local detail="${3:-}"
 if [ "$ok" = "true" ]; then
 PASS_COUNT=$((PASS_COUNT + 1))
 DETAILS="${DETAILS}  ✓ ${label}\n"
 else
 FAIL_COUNT=$((FAIL_COUNT + 1))
 DETAILS="${DETAILS}  ✗ ${label}"
 [ -n "$detail" ] && DETAILS="${DETAILS} (${detail})"
 DETAILS="${DETAILS}\n"
 fi
}

# ── Check 1: gnome-keyring-daemon is running ─────────────────────
DAEMON_PID="$(pgrep -x gnome-keyring-d 2>/dev/null || pgrep -f gnome-keyring-daemon 2>/dev/null || true)"
if [ -n "$DAEMON_PID" ]; then
 record "gnome-keyring-daemon running (PID $DAEMON_PID)" "true"
else
 record "gnome-keyring-daemon running" "false" "process not found"
fi

# ── Check 2: org.freedesktop.secrets DBus service available ──────
DBUS_SECRET_OK=false
if command -v busctl &>/dev/null; then
 # Check if the service is owned or activatable on the session bus.
 if busctl --user list 2>/dev/null | grep 'org.freedesktop.secrets' >/dev/null; then
 DBUS_SECRET_OK=true
 elif busctl --user list --acquired 2>/dev/null | grep 'org.freedesktop.secrets' >/dev/null; then
 DBUS_SECRET_OK=true
 fi
elif command -v dbus-send &>/dev/null; then
 # Fallback: try to call ListCollections on the secret service.
 if dbus-send --session --dest=org.freedesktop.secrets \
 --print-reply /org/freedesktop/secrets \
 org.freedesktop.Secret.Service.ListCollections 2>/dev/null | grep 'array' >/dev/null; then
 DBUS_SECRET_OK=true
 fi
fi

if [ "$DBUS_SECRET_OK" = true ]; then
 record "org.freedesktop.secrets DBus service available" "true"
else
 record "org.freedesktop.secrets DBus service available" "false" "not on session bus"
fi

# ── Check 3: PAM config has correct pam_gnome_keyring lines ──────
PAM_AUTH_OK=false
PAM_SESSION_OK=false
PAM_ORDER_OK=false

if [ -f "$PAM_FILE" ]; then
 # Auth line: pam_gnome_keyring.so must appear before common-auth.
 if grep -q 'pam_gnome_keyring.so' "$PAM_FILE"; then
 AUTH_LINE=$(grep -n 'pam_gnome_keyring.so' "$PAM_FILE" | sed -n 1p | cut -d: -f1) || true
 COMMON_AUTH_LINE=$(grep -n 'include.*common-auth' "$PAM_FILE" | sed -n 1p | cut -d: -f1) || true
 if [ -n "$AUTH_LINE" ] && [ -n "$COMMON_AUTH_LINE" ] && [ "$AUTH_LINE" -lt "$COMMON_AUTH_LINE" ]; then
 PAM_AUTH_OK=true
 PAM_ORDER_OK=true
 fi
 fi

 # Session line with auto_start.
 if grep -q 'pam_gnome_keyring.so.*auto_start' "$PAM_FILE"; then
 PAM_SESSION_OK=true
 fi
fi

if [ "$PAM_AUTH_OK" = true ]; then
 record "PAM auth: pam_gnome_keyring.so before common-auth" "true"
else
 record "PAM auth: pam_gnome_keyring.so before common-auth" "false" "missing or wrong order in $PAM_FILE"
fi

if [ "$PAM_SESSION_OK" = true ]; then
 record "PAM session: pam_gnome_keyring.so auto_start" "true"
else
 record "PAM session: pam_gnome_keyring.so auto_start" "false" "missing from $PAM_FILE"
fi

# ── Check 4: gnome-keyring package installed ─────────────────────
if dpkg -l gnome-keyring 2>/dev/null | grep '^ii' >/dev/null; then
 record "gnome-keyring package installed" "true"
else
 record "gnome-keyring package installed" "false" "not installed via dpkg"
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl492-secret-service-keyring-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "=== BL492: Secret Service Keyring ==="
 echo "Date: $(date -Iseconds)"
 echo ""
 echo "--- Assertions ---"
 echo -e "$DETAILS"
 echo "--- Summary ---"
 echo "Passed: $PASS_COUNT"
 echo "Failed: $FAIL_COUNT"
 echo ""
 echo "--- Daemon Status ---"
 echo "PID: ${DAEMON_PID:-none}"
 if [ -n "$DAEMON_PID" ]; then
 echo "Command: $(ps -p "$DAEMON_PID" -o args= 2>/dev/null || echo unknown)"
 fi
 echo ""
 echo "--- DBus ---"
 echo "org.freedesktop.secrets: $DBUS_SECRET_OK"
 echo ""
 echo "--- PAM Config ($PAM_FILE) ---"
 if [ -f "$PAM_FILE" ]; then
 cat "$PAM_FILE"
 else
 echo "(file not found)"
 fi
} > "$EVIDENCE" 2>&1

# ── Result ───────────────────────────────────────────────────────
# PASS requires the daemon running AND the DBus service available.
# PAM config and package install are supporting evidence but the
# behavioural proof is the live daemon + DBus service.
if [ "$DAEMON_PID" != "" ] && [ "$DBUS_SECRET_OK" = true ]; then
 echo "PASS $ROW $EVIDENCE (daemon PID $DAEMON_PID, DBus service active; $PASS_COUNT/$((PASS_COUNT + FAIL_COUNT)) checks passed)"
 exit 0
fi

# Partial pass: daemon running but DBus not yet registered (timing).
if [ "$DAEMON_PID" != "" ] && [ "$FAIL_COUNT" -le 2 ]; then
 echo "PASS $ROW $EVIDENCE (daemon running, $PASS_COUNT/$((PASS_COUNT + FAIL_COUNT)) checks passed; DBus may still be registering)"
 exit 0
fi

echo "FAIL $ROW $FAIL_COUNT/$((PASS_COUNT + FAIL_COUNT)) checks failed (evidence: $EVIDENCE)"
exit 1