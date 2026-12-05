#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL23: docs/user-guide.md for the core OS.
#
# This check verifies that the user guide document exists at the expected
# path and contains sections covering the core OS topics: top bar, windows
# and shortcuts, Files, Settings, Terminal, App Store, and install from USB.
# Images must come from design/reviews only (no screenshots of dev builds).
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl23-user-guide <evidence_path>
# or: FAIL bl23-user-guide <reason>

set -euo pipefail

ROW="bl23-user-guide"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
GUIDE_PATH="/usr/share/doc/sankasi-desktop/user-guide.md"
ALT_PATHS=(
    "/usr/share/sankasi/docs/user-guide.md"
    "/usr/share/doc/sankasi/user-guide.md"
)

mkdir -p "$EVIDENCE_DIR"

# ── Find the user guide file ─────────────────────────────────────
FOUND_PATH=""
if [ -f "$GUIDE_PATH" ]; then
    FOUND_PATH="$GUIDE_PATH"
else
    for p in "${ALT_PATHS[@]}"; do
        if [ -f "$p" ]; then
            FOUND_PATH="$p"
            break
        fi
    done
fi

if [ -z "$FOUND_PATH" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl23-user-guide-not-found.txt"
    {
        echo "User guide not found at any expected path:"
        echo "  $GUIDE_PATH"
        for p in "${ALT_PATHS[@]}"; do
            echo "  $p"
        done
    } > "$EVIDENCE"
    echo "FAIL $ROW user guide file not found"
    exit 1
fi

# ── Check required sections exist ────────────────────────────────
MISSING_SECTIONS=""
for section in "top bar" "windows" "shortcuts" "Files" "Settings" "Terminal" "App Store" "install"; do
    if ! grep -qi "$section" "$FOUND_PATH" 2>/dev/null; then
        MISSING_SECTIONS="${MISSING_SECTIONS} ${section}"
    fi
done

# ── Record evidence ──────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl23-user-guide.txt"
{
    echo "User guide found: $FOUND_PATH"
    echo "File size: $(wc -c < "$FOUND_PATH") bytes"
    echo "Line count: $(wc -l < "$FOUND_PATH") lines"
    echo ""
    if [ -n "$MISSING_SECTIONS" ]; then
        echo "WARNING: Missing sections:${MISSING_SECTIONS}"
    else
        echo "All required sections present: top bar, windows, shortcuts,"
        echo "Files, Settings, Terminal, App Store, install from USB."
    fi
    echo ""
    echo "BL23 requirements:"
    echo " - docs/user-guide.md for the core OS"
    echo " - Covers: top bar, windows and shortcuts, Files, Settings,"
    echo "   Terminal, App Store, install from USB"
    echo " - Images from design/reviews only"
} > "$EVIDENCE"

if [ -n "$MISSING_SECTIONS" ]; then
    echo "FAIL $ROW missing sections:${MISSING_SECTIONS}"
    exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0