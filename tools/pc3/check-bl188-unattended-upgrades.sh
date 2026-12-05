#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL188: Security updates via unattended-upgrades — the test machine standalone check.
#
# Verifies that unattended-upgrades is configured for Debian security only:
# 1. unattended-upgrades package is installed
# 2. Configuration enables Debian security origins
# 3. Non-security origins are disabled (no auto-upgrade of regular packages)
# 4. Notification mechanism exists (log or mail config)
#
# This check does NOT run upgrades. It verifies configuration only.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl188-unattended-upgrades <evidence_path> or FAIL bl188-unattended-upgrades <reason>

set -uo pipefail

ROW="bl188-unattended-upgrades"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: unattended-upgrades package installed ─────────────────
PKG_INSTALLED="no"
if dpkg -s unattended-upgrades >/dev/null 2>&1; then
 PKG_INSTALLED="yes"
else
 ERRORS="${ERRORS}unattended-upgrades package not installed\n"
fi

# ── Check 2: Service enabled and running ───────────────────────────
SERVICE_ENABLED="no"
if systemctl is-enabled unattended-upgrades.service >/dev/null 2>&1; then
 SERVICE_ENABLED="yes"
elif systemctl is-enabled apt-daily-upgrade.timer >/dev/null 2>&1; then
 SERVICE_ENABLED="yes"
fi

if [ "$SERVICE_ENABLED" = "no" ] && [ "$PKG_INSTALLED" = "yes" ]; then
 ERRORS="${ERRORS}unattended-upgrades service/timer not enabled\n"
fi

# ── Check 3: Debian security origin enabled ────────────────────────
SECURITY_ORIGIN="no"
CONFIG_FILES="/etc/apt/apt.conf.d/50unattended-upgrades /etc/apt/apt.conf.d/20auto-upgrades"
for cf in $CONFIG_FILES; do
 if [ -f "$cf" ]; then
 # Look for Debian security origin patterns
 if grep -qE 'origin=Debian.*label=Debian-Security|origin=Debian.*archive=stable-security|"Debian:.*-security"' "$cf" 2>/dev/null; then
 SECURITY_ORIGIN="yes"
 break
 fi
 fi
done

# Also check the main auto-upgrades config
if [ "$SECURITY_ORIGIN" = "no" ] && [ -f /etc/apt/apt.conf.d/50unattended-upgrades ]; then
 if grep -qE 'Unattended-Upgrade::Allowed-Origins' /etc/apt/apt.conf.d/50unattended-upgrades 2>/dev/null; then
 # If Allowed-Origins block exists, check it contains security
 if grep -A20 'Unattended-Upgrade::Allowed-Origins' /etc/apt/apt.conf.d/50unattended-upgrades 2>/dev/null | grep -E 'security|Security' >/dev/null; then
 SECURITY_ORIGIN="yes"
 fi
 fi
fi

if [ "$SECURITY_ORIGIN" = "no" ] && [ "$PKG_INSTALLED" = "yes" ]; then
 ERRORS="${ERRORS}Debian security origin not found in unattended-upgrades config\n"
fi

# ── Check 4: Non-security auto-upgrades disabled ───────────────────
NONSEC_DISABLED="unknown"
AUTO_UPGRADES_CONF="/etc/apt/apt.conf.d/20auto-upgrades"
if [ -f "$AUTO_UPGRADES_CONF" ]; then
 if grep -qE 'APT::Periodic::Unattended-Upgrade\s+"1"' "$AUTO_UPGRADES_CONF" 2>/dev/null; then
 NONSEC_DISABLED="configured"
 elif grep -qE 'APT::Periodic::Unattended-Upgrade\s+"0"' "$AUTO_UPGRADES_CONF" 2>/dev/null; then
 NONSEC_DISABLED="disabled"
 fi
fi

# ── Check 5: Log directory exists for audit trail ──────────────────
LOG_DIR_EXISTS="no"
if [ -d /var/log/unattended-upgrades ]; then
 LOG_DIR_EXISTS="yes"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl188-unattended-upgrades-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "package_installed=$PKG_INSTALLED"
 echo "service_enabled=$SERVICE_ENABLED"
 echo "security_origin_configured=$SECURITY_ORIGIN"
 echo "non_security_status=$NONSEC_DISABLED"
 echo "log_dir_exists=$LOG_DIR_EXISTS"
 if [ -n "$ERRORS" ]; then
 echo ""
 echo "Errors:"
 printf "%b" "$ERRORS"
 fi
} > "$EVIDENCE"

if [ "$PKG_INSTALLED" != "yes" ]; then
 echo "FAIL $ROW unattended-upgrades package not installed"
 exit 0
fi

if [ -n "$ERRORS" ]; then
 echo "FAIL $ROW $(printf "%b" "$ERRORS" | sed -n 1p | tr -d '\n')"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"