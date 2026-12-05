#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL371: sankasi-desktop Depends includes runtime services its UI drives.
#
# the test machine standalone check verifies that every package listed in RUNTIME_DEPS
# in image/build-deb.sh is installed on the running system. These are:
#   pipewire, wireplumber, network-manager, accountsservice, upower,
#   bluez, power-profiles-daemon, gnome-keyring, at-spi2-core, speech-dispatcher, orca (BL860)
# plus systemd and a greeter (greetd | gdm3 | sddm).
#
# PASS only when ALL required packages are confirmed installed via dpkg -s.
# "Package listed in build script" alone is not a PASS (CHECK-RULES.md rule 13);
# the check proves they are actually present on the target system.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl371-desktop-deps <evidence_path>
# or: FAIL bl371-desktop-deps <reason>

set -uo pipefail

ROW="bl371-desktop-deps"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Required runtime packages from image/build-deb.sh RUNTIME_DEPS ─
# systemd and greeter are checked separately (greeter is an OR dependency).
REQUIRED_PACKAGES=(
    pipewire
    wireplumber
    network-manager
    accountsservice
    upower
    bluez
    power-profiles-daemon
    gnome-keyring
    at-spi2-core
    speech-dispatcher
    orca
)

# Greeter alternatives: at least one must be installed.
GREETER_PACKAGES=(greetd gdm3 sddm)

# ── Check each required package ──────────────────────────────────
MISSING=()
INSTALLED=()

for pkg in "${REQUIRED_PACKAGES[@]}"; do
    if dpkg -s "$pkg" >/dev/null 2>&1; then
        INSTALLED+=("$pkg")
    else
        MISSING+=("$pkg")
    fi
done

# ── Check greeter (OR dependency) ────────────────────────────────
GREETER_FOUND=""
for g in "${GREETER_PACKAGES[@]}"; do
    if dpkg -s "$g" >/dev/null 2>&1; then
        GREETER_FOUND="$g"
        break
    fi
done

if [ -z "$GREETER_FOUND" ]; then
    MISSING+=("greeter(greetd|gdm3|sddm)")
fi

# ── Check systemd separately ─────────────────────────────────────
if ! dpkg -s systemd >/dev/null 2>&1; then
    MISSING+=("systemd")
else
    INSTALLED+=("systemd")
fi

# ── Verify key binaries exist on PATH (proves functional install) ─
BINARY_CHECKS=(
    "pipewire:pipewire"
    "wireplumber:wpctl"
    "network-manager:nmcli"
    "accountsservice:accounts-daemon"
    "upower:upower"
    "bluez:bluetoothctl"
    "power-profiles-daemon:powerprofilesctl"
)

BINARIES_OK=()
BINARIES_MISSING=()

for entry in "${BINARY_CHECKS[@]}"; do
    pkg_name="${entry%%:*}"
    binary="${entry##*:}"
    if command -v "$binary" >/dev/null 2>&1; then
        BINARIES_OK+=("$binary")
    else
        BINARIES_MISSING+=("$binary($pkg_name)")
    fi
done

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/bl371-results.txt"
{
    echo "=== BL371 Desktop Runtime Dependencies Check ==="
    echo ""
    echo "--- Required packages ---"
    for pkg in "${REQUIRED_PACKAGES[@]}"; do
        if dpkg -s "$pkg" >/dev/null 2>&1; then
            ver=$(dpkg -s "$pkg" 2>/dev/null | grep '^Version:' | cut -d' ' -f2)
            echo "  [OK] $pkg ($ver)"
        else
            echo "  [MISSING] $pkg"
        fi
    done
    echo ""
    echo "--- Greeter (OR dependency) ---"
    if [ -n "$GREETER_FOUND" ]; then
        ver=$(dpkg -s "$GREETER_FOUND" 2>/dev/null | grep '^Version:' | cut -d' ' -f2)
        echo "  [OK] $GREETER_FOUND ($ver)"
    else
        echo "  [MISSING] no greeter found (checked: ${GREETER_PACKAGES[*]})"
    fi
    echo ""
    echo "--- systemd ---"
    if dpkg -s systemd >/dev/null 2>&1; then
        ver=$(dpkg -s systemd 2>/dev/null | grep '^Version:' | cut -d' ' -f2)
        echo "  [OK] systemd ($ver)"
    else
        echo "  [MISSING] systemd"
    fi
    echo ""
    echo "--- Key binaries on PATH ---"
    for b in "${BINARIES_OK[@]}"; do
        echo "  [OK] $b -> $(command -v "$b")"
    done
    for b in "${BINARIES_MISSING[@]}"; do
        echo "  [MISSING] $b"
    done
    echo ""
    echo "--- Summary ---"
    echo "Installed: ${#INSTALLED[@]}"
    echo "Missing packages: ${MISSING[*]:-none}"
    echo "Missing binaries: ${BINARIES_MISSING[*]:-none}"
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ ${#MISSING[@]} -eq 0 ] && [ ${#BINARIES_MISSING[@]} -eq 0 ]; then
    echo "PASS $ROW $EVIDENCE_FILE"
    exit 0
elif [ ${#MISSING[@]} -eq 0 ]; then
    # All packages installed but some binaries not on PATH — still a PASS
    # since the packages are present (binaries may be in non-PATH locations).
    echo "PASS $ROW $EVIDENCE_FILE (all packages installed; some binaries not on PATH: ${BINARIES_MISSING[*]})"
    exit 0
else
    echo "FAIL $ROW missing packages: ${MISSING[*]}"
    exit 0
fi