#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL305: Automatic security updates config shipped in .deb — the test machine standalone check.
#
# Verifies that a Sankasi package ships an unattended-upgrades configuration
# file and that it is installed to the correct system path:
# 1. A sankasi-* package owns a file under /etc/apt/apt.conf.d/ matching
#    unattended-upgrades or auto-upgrades naming
# 2. The installed config file contains Allowed-Origins with security entries
# 3. The config enables periodic unattended upgrades (APT::Periodic)
#
# This check does NOT run upgrades. It verifies the shipped config is
# correctly installed and configured for security-only updates.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl305-unattended-upgrades-config <evidence_path>
# or: FAIL bl305-unattended-upgrades-config <reason>

set -uo pipefail

ROW="bl305-unattended-upgrades-config"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Find sankasi-owned unattended-upgrades config ─────────
CONFIG_FILE=""
OWNING_PKG=""

for cf in /etc/apt/apt.conf.d/*unattended* /etc/apt/apt.conf.d/*auto-upgrades* /etc/apt/apt.conf.d/*sankasi*security*; do
    [ -f "$cf" ] || continue
    pkg=$(dpkg -S "$cf" 2>/dev/null | sed -n 1p | cut -d: -f1 || echo "")
    if echo "$pkg" | grep -i 'sankasi' >/dev/null; then
        CONFIG_FILE="$cf"
        OWNING_PKG="$pkg"
        break
    fi
done

# Fallback: search dpkg database for sankasi packages owning apt conf files
if [ -z "$CONFIG_FILE" ]; then
    while IFS= read -r line; do
        pkg=$(echo "$line" | cut -d: -f1)
        file=$(echo "$line" | cut -d: -f2-)
        if echo "$file" | grep -E '/etc/apt/apt\.conf\.d/.*(unattended|auto-upgrade|security)' >/dev/null; then
            CONFIG_FILE="$file"
            OWNING_PKG="$pkg"
            break
        fi
    done < <(dpkg -L $(dpkg -l 'sankasi-*' 2>/dev/null | awk '/^ii/{print $2}') 2>/dev/null | grep -B1 '/etc/apt/apt.conf.d/' | paste - - 2>/dev/null || true)
fi

if [ -z "$CONFIG_FILE" ]; then
    ERRORS="${ERRORS}no sankasi-owned unattended-upgrades config found in /etc/apt/apt.conf.d/\n"
fi

# ── Check 2: Config contains Allowed-Origins with security ─────────
HAS_SECURITY_ORIGIN="no"
if [ -n "$CONFIG_FILE" ] && [ -f "$CONFIG_FILE" ]; then
    if grep -qE 'Allowed-Origins|Unattended-Upgrade::Origins-Pattern' "$CONFIG_FILE" 2>/dev/null; then
        if grep -A20 'Allowed-Origins\|Origins-Pattern' "$CONFIG_FILE" 2>/dev/null | grep -iE 'security|Security|-security' >/dev/null; then
            HAS_SECURITY_ORIGIN="yes"
        else
            ERRORS="${ERRORS}config has Allowed-Origins but no security entry\n"
        fi
    else
        ERRORS="${ERRORS}config lacks Allowed-Origins directive\n"
    fi
fi

# ── Check 3: Config enables periodic unattended upgrades ───────────
HAS_PERIODIC="no"
if [ -n "$CONFIG_FILE" ] && [ -f "$CONFIG_FILE" ]; then
    # Check this file or companion 20auto-upgrades for APT::Periodic
    if grep -qE 'APT::Periodic::Unattended-Upgrade|APT::Periodic::Update-Package-Lists' "$CONFIG_FILE" 2>/dev/null; then
        HAS_PERIODIC="yes"
    elif [ -f /etc/apt/apt.conf.d/20auto-upgrades ]; then
        if grep -qE 'APT::Periodic::Unattended-Upgrade' /etc/apt/apt.conf.d/20auto-upgrades 2>/dev/null; then
            HAS_PERIODIC="yes"
        fi
    fi
    if [ "$HAS_PERIODIC" = "no" ]; then
        ERRORS="${ERRORS}no APT::Periodic::Unattended-Upgrade directive found\n"
    fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl305-unattended-upgrades-config-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "config_file=${CONFIG_FILE:-none}"
    echo "owning_package=${OWNING_PKG:-none}"
    echo "has_security_origin=$HAS_SECURITY_ORIGIN"
    echo "has_periodic_directive=$HAS_PERIODIC"
    if [ -n "$CONFIG_FILE" ] && [ -f "$CONFIG_FILE" ]; then
        echo ""
        echo "Config contents:"
        cat "$CONFIG_FILE" 2>/dev/null | sed -n 1,40p
    fi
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

echo "PASS $ROW $EVIDENCE"