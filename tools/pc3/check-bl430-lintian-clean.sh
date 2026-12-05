#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL430: Lintian-clean sankasi-* packages — the test machine standalone check.
#
# Verifies that every installed sankasi-* binary has a corresponding
# manpage in /usr/share/man/man1/ and that changelog.gz and copyright
# files exist under /usr/share/doc/<pkg>/. This validates the BL430
# packaging fix without running lintian itself (which may not be
# installed on the test machine).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl430-lintian <evidence> or FAIL bl430-lintian <reason>

set -euo pipefail

ROW="bl430-lintian"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# All sankasi-* binaries expected to have manpages after BL430.
BINARIES=(
    sankasi-compositor
    compose-headless
    sankasi-files
    sankasi-greeter
    sankasi-greeter-session
    sankasi-installer
    sankasi-settings
    sankasi-store
    sankasi-terminal
    sankasi-top-bar
    sankasi-update-checker
    sankasi-polkit-agent
    sankasi-welcome
)

PACKAGES=(
    sankasi-desktop
    sankasi-greeter
    sankasi-terminal
    sankasi-settings
    sankasi-files
    sankasi-store
    sankasi-installer
    sankasi-welcome
)

ERRORS=0
DETAILS=""

# ── Check 1: every binary has a manpage ───────────────────────────
for bin in "${BINARIES[@]}"; do
    manpage="/usr/share/man/man1/${bin}.1.gz"
    if [ ! -f "$manpage" ]; then
        ERRORS=$((ERRORS + 1))
        DETAILS="${DETAILS}missing manpage: ${manpage}\n"
    fi
done

# ── Check 2: every package has changelog.gz and copyright ─────────
for pkg in "${PACKAGES[@]}"; do
    docdir="/usr/share/doc/${pkg}"
    if [ ! -f "${docdir}/changelog.gz" ]; then
        ERRORS=$((ERRORS + 1))
        DETAILS="${DETAILS}missing changelog: ${docdir}/changelog.gz\n"
    fi
    if [ ! -f "${docdir}/copyright" ]; then
        ERRORS=$((ERRORS + 1))
        DETAILS="${DETAILS}missing copyright: ${docdir}/copyright\n"
    fi
done

# ── Evidence file ─────────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/bl430-evidence-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "BL430 lintian-clean packaging check"
    echo "Date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "Binaries checked: ${#BINARIES[@]}"
    echo "Packages checked: ${#PACKAGES[@]}"
    echo "Errors: $ERRORS"
    if [ -n "$DETAILS" ]; then
        echo ""
        echo "Details:"
        printf '%b' "$DETAILS"
    fi
} > "$EVIDENCE_FILE"

if [ "$ERRORS" -gt 0 ]; then
    echo "FAIL $ROW $ERRORS missing lintian-required files (see $EVIDENCE_FILE)"
    exit 0
fi

echo "PASS $ROW $EVIDENCE_FILE (all ${#BINARIES[@]} manpages + ${#PACKAGES[@]} pkg docs present)"