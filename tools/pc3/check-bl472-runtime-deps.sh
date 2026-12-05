#!/usr/bin/env bash
# BL472: Runtime dependency audit — every external command our Rust code
# invokes via Command::new("...") must be installed on the running system.
#
# This check verifies that all external binaries referenced in the Sankasi
# desktop source code are actually present on the the test machine filesystem. Unlike
# the build-time audit (image/tests/test-bl472-runtime-deps.sh) which checks
# Debian package declarations, this the test machine check confirms the binaries exist
# at runtime on a deployed system.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl472-runtime-deps <evidence_path>
# or:              FAIL bl472-runtime-deps <reason>

set -euo pipefail

ROW="bl472-runtime-deps"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Commands that must be present on a deployed Sankasi system ──────
# These are the non-core, non-internal commands extracted from
# Command::new("...") calls across the Sankasi Rust sources.
# Core system commands (sh, date, hostnamectl, whoami, getent, which,
# tar, umount, dd) and internal Sankasi binaries (compositor-panels,
# sankasi-store) are excluded — they are always available or shipped
# in our own package.
REQUIRED_COMMANDS=(
    apt
    busctl
    dpkg-query
    fc-cache
    ffmpeg
    fusermount
    fusermount3
    gsettings
    gtk-launch
    ip
    localectl
    loginctl
    losetup
    lp
    lpadmin
    lpoptions
    lpstat
    lspci
    mkfs.ext4
    nmcli
    notify-send
    paplay
    passwd
    pdftoppm
    pkcon
    pkexec
    pkill
    playerctl
    powerprofilesctl
    python3
    setxkbmap
    speaker-test
    sshfs
    systemctl
    timedatectl
    udisksctl
    unzip
    upower
    useradd
    userdel
    wpctl
    xdg-mime
    xdg-open
    zip
)

MISSING=""
MISSING_COUNT=0
FOUND_COUNT=0

for cmd in "${REQUIRED_COMMANDS[@]}"; do
    if command -v "$cmd" >/dev/null 2>&1; then
        FOUND_COUNT=$((FOUND_COUNT + 1))
    else
        MISSING+=" $cmd"
        MISSING_COUNT=$((MISSING_COUNT + 1))
    fi
done

TOTAL=${#REQUIRED_COMMANDS[@]}
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"

{
    echo "BL472 Runtime Dependency Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "Total commands checked: $TOTAL"
    echo "Found: $FOUND_COUNT"
    echo "Missing: $MISSING_COUNT"
    if [ "$MISSING_COUNT" -gt 0 ]; then
        echo "Missing commands:$MISSING"
    fi
} > "$EVIDENCE_FILE"

if [ "$MISSING_COUNT" -gt 0 ]; then
    echo "FAIL $ROW $MISSING_COUNT commands missing:$MISSING"
    exit 1
else
    echo "PASS $ROW $EVIDENCE_FILE"
    exit 0
fi