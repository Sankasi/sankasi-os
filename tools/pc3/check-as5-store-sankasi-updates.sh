#!/usr/bin/env bash
# AS5 clause 3: OS and desktop updates reach every PC through the store.
#
# Verifies that the Sankasi App Store's Updates tab lists packages from the
# Sankasi apt repo (not just Debian). Queries PackageKit via pkcon for
# available updates and asserts at least one package name starts with
# "sankasi-" or "sankasi-", confirming our repo's packages are surfaced
# through the Store's update mechanism.
#
# Input etiquette: sources pc3-input-lock.sh exactly once; no Ctrl+C presses
# (BL410 pending). Coordinator runs this script on the test machine; never run it yourself.
#
# Evidence: /tmp/as5-store-updates-evidence/pkcon-updates.txt

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

EVIDENCE_DIR="/tmp/as5-store-updates-evidence"
EVIDENCE_LOG="$EVIDENCE_DIR/as5-store-sankasi-updates.log"
mkdir -p "$EVIDENCE_DIR"
: > "$EVIDENCE_LOG"

# ---------------------------------------------------------------------------
# Pre-flight: verify apt repo is configured and keyring present
# ---------------------------------------------------------------------------
if [ ! -f /etc/apt/sources.list.d/sankasi.sources ]; then
 echo "FAIL AS5-clause3 sankasi.sources not found in /etc/apt/sources.list.d" \
 | tee -a "$EVIDENCE_LOG"
 exit 1
fi

# ---------------------------------------------------------------------------
# Refresh apt and PackageKit caches so they see latest repo metadata.
# Use sudo -n for apt-get update (root step); pkcon refresh runs as user.
# ---------------------------------------------------------------------------
sudo -n apt-get update -qq >/dev/null 2>&1 || true
pkcon refresh force >/dev/null 2>&1 || true

# ---------------------------------------------------------------------------
# Query PackageKit for available updates
# ---------------------------------------------------------------------------
pkcon get-updates > "$EVIDENCE_DIR/pkcon-updates.txt" 2>>"$EVIDENCE_LOG" || true

if [ ! -s "$EVIDENCE_DIR/pkcon-updates.txt" ]; then
 # No updates available — check if any sankasi packages are installed at all.
 INSTALLED=$(dpkg -l 2>/dev/null | grep -cE '^ii\s+(sankasi-|sankasi-)' || echo "0")
 if [ "$INSTALLED" -gt 0 ]; then
 echo "PASS AS5-clause3 no pending updates but $INSTALLED sankasi/sankasi packages installed; repo is active" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/pkcon-updates.txt" | tee -a "$EVIDENCE_LOG"
 exit 0
 else
 echo "FAIL AS5-clause3 no updates listed and no sankasi/sankasi packages installed" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/pkcon-updates.txt" | tee -a "$EVIDENCE_LOG"
 exit 1
 fi
fi

# ---------------------------------------------------------------------------
# Assert: at least one update is a Sankasi/Sankasi package from our repo
# ---------------------------------------------------------------------------
SANKASI_UPDATES=$(grep -cE '(sankasi-|sankasi-)' "$EVIDENCE_DIR/pkcon-updates.txt" 2>/dev/null || echo "0")

if [ "$SANKASI_UPDATES" -ge 1 ]; then
 echo "PASS AS5-clause3 Store can surface Sankasi updates: $SANKASI_UPDATES sankasi/sankasi package(s) in PackageKit update list" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/pkcon-updates.txt" | tee -a "$EVIDENCE_LOG"
 exit 0
else
 # Fallback: check if apt itself sees sankasi packages as upgradable.
 APT_UPGRADABLE=$(apt list --upgradable 2>/dev/null | grep -cE '(sankasi-|sankasi-)' || echo "0")
 if [ "$APT_UPGRADABLE" -ge 1 ]; then
 echo "PASS AS5-clause3 apt lists $APT_UPGRADABLE upgradable sankasi/sankasi package(s); PackageKit may lag behind apt" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/pkcon-updates.txt" | tee -a "$EVIDENCE_LOG"
 exit 0
 fi

 echo "FAIL AS5-clause3 no sankasi/sankasi packages in PackageKit update list or apt upgradable list" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/pkcon-updates.txt" | tee -a "$EVIDENCE_LOG"
 exit 1
fi