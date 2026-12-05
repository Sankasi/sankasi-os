#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL487: About pane 'Copy system information' button data source validation.
#
# Verifies that every data source used by format_system_info() in
# apps/settings/src/system_info.rs returns non-empty values on this PC:
#   - OS version from /etc/os-release
#   - Kernel version from uname -r
#   - CPU model from /proc/cpuinfo
#   - GPU name from lspci or /sys/class/drm
#   - Memory from /proc/meminfo
#   - Displays from wlr-randr or /sys/class/drm
#
# This is a data-source check, not a UI check: it validates that the
# settings app will have real data to format and copy when the user
# clicks the button. A UI-level check would require driving the Settings
# About pane via sk-press and inspect socket, which is fragile; this
# check ensures the underlying data layer works on real hardware.
#
# Standalone: uses only bash + coreutils + procfs (no git/cargo/rustc).
# Outputs exactly: PASS bl487-about-copy-system-info <evidence_path>
#              or: FAIL bl487-about-copy-system-info <reason>

set -euo pipefail

ROW="bl487-about-copy-system-info"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/bl487-system-info-sources.txt"

FAILURES=0

{
    echo "BL487: System information data source validation"
    echo "================================================="
    echo ""

    # ── OS version ────────────────────────────────────────────────
    echo "## OS Version (os_pretty_name)"
    if [ -f /etc/os-release ]; then
        PRETTY=$(grep '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '"' || true)
        VERSION_ID=$(grep '^VERSION_ID=' /etc/os-release 2>/dev/null | cut -d= -f2 | tr -d '"' || true)
        if [ -n "$PRETTY" ]; then
            echo "  PRETTY_NAME: $PRETTY"
        else
            echo "  FAIL: PRETTY_NAME empty in /etc/os-release"
            FAILURES=$((FAILURES + 1))
        fi
        if [ -n "$VERSION_ID" ]; then
            echo "  VERSION_ID:  $VERSION_ID"
        else
            echo "  WARN: VERSION_ID empty (non-fatal)"
        fi
    else
        echo "  FAIL: /etc/os-release not found"
        FAILURES=$((FAILURES + 1))
    fi
    echo ""

    # ── Kernel version ────────────────────────────────────────────
    echo "## Kernel Version (kernel_version)"
    KERNEL=$(uname -r 2>/dev/null || true)
    if [ -n "$KERNEL" ]; then
        echo "  Kernel: $KERNEL"
    else
        echo "  FAIL: uname -r returned empty"
        FAILURES=$((FAILURES + 1))
    fi
    echo ""

    # ── CPU model ─────────────────────────────────────────────────
    echo "## CPU Model (cpu_model)"
    CPU=""
    if [ -f /proc/cpuinfo ]; then
        CPU=$(grep -m1 '^model name' /proc/cpuinfo 2>/dev/null | cut -d: -f2 | sed 's/^ *//' || true)
    fi
    if [ -n "$CPU" ]; then
        echo "  CPU: $CPU"
    else
        echo "  FAIL: could not read CPU model from /proc/cpuinfo"
        FAILURES=$((FAILURES + 1))
    fi
    echo ""

    # ── GPU name ──────────────────────────────────────────────────
    echo "## GPU Name (gpu_name)"
    GPU=""
    if command -v lspci >/dev/null 2>&1; then
        GPU=$(lspci 2>/dev/null | grep -iE 'vga|3d|display' | sed -n 1p | sed 's/.*: //' || true)
    fi
    if [ -z "$GPU" ] && [ -d /sys/class/drm ]; then
        # Fallback: list connected DRM connectors as proxy for GPU presence.
        CONNECTED=$(find /sys/class/drm -name status -exec grep -l connected {} \; 2>/dev/null | sed -n 1p || true)
        if [ -n "$CONNECTED" ]; then
            GPU="DRM output connected ($(basename "$(dirname "$CONNECTED")"))"
        fi
    fi
    if [ -n "$GPU" ]; then
        echo "  GPU: $GPU"
    else
        echo "  FAIL: could not detect GPU via lspci or /sys/class/drm"
        FAILURES=$((FAILURES + 1))
    fi
    echo ""

    # ── Memory ────────────────────────────────────────────────────
    echo "## Memory (total_ram)"
    MEM=""
    if [ -f /proc/meminfo ]; then
        MEM_KB=$(grep '^MemTotal:' /proc/meminfo 2>/dev/null | awk '{print $2}' || true)
        if [ -n "$MEM_KB" ]; then
            MEM_GB=$(awk "BEGIN {printf \"%.1f GB\", $MEM_KB / 1048576}")
            MEM="${MEM_KB} kB (${MEM_GB})"
        fi
    fi
    if [ -n "$MEM" ]; then
        echo "  Memory: $MEM"
    else
        echo "  FAIL: could not read MemTotal from /proc/meminfo"
        FAILURES=$((FAILURES + 1))
    fi
    echo ""

    # ── Displays ──────────────────────────────────────────────────
    echo "## Displays (display_info)"
    DISPLAYS=""
    if command -v wlr-randr >/dev/null 2>&1; then
        DISPLAYS=$(wlr-randr 2>/dev/null | grep -E '^[A-Z]' | sed -n 1,5p || true)
    fi
    if [ -z "$DISPLAYS" ] && [ -d /sys/class/drm ]; then
        DISPLAYS=$(find /sys/class/drm -name status -exec sh -c '
            status=$(cat "$1" 2>/dev/null)
            if [ "$status" = "connected" ]; then
                basename "$(dirname "$1")"
            fi
        ' _ {} \; 2>/dev/null | sed -n 1,5p || true)
    fi
    if [ -n "$DISPLAYS" ]; then
        echo "  Displays:"
        echo "$DISPLAYS" | sed 's/^/    /'
    else
        echo "  WARN: no displays detected (may be headless/SSH session)"
        # Not a failure: the test machine checks may run over SSH without a display.
    fi
    echo ""

    # ── Summary ───────────────────────────────────────────────────
    echo "================================================="
    if [ "$FAILURES" -eq 0 ]; then
        echo "All required data sources return non-empty values."
    else
        echo "FAILURES: $FAILURES data source(s) returned empty."
    fi

} > "$EVIDENCE"

if [ "$FAILURES" -gt 0 ]; then
    echo "FAIL $ROW $FAILURES data source(s) empty (see $EVIDENCE)"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0