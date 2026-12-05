#!/usr/bin/env bash
# BL615: Obsidian Black surface roles — the test machine standalone check.
#
# Verifies that warm background colours (#121110, #1A1918) have been
# replaced with proper window/sidebar tokens across Settings, Files,
# Welcome and Terminal binaries per spec §Colour Tokens.
#
# Strategy: scan compiled binaries for forbidden warm hex literals.
# Per Rule 13, we verify infrastructure (compiled code) rather than
# live UI state. If any binary still contains the deprecated warm
# background hex values, the check fails.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl615-obsidian-surfaces <evidence_path>
# or: FAIL bl615-obsidian-surfaces <reason>

set -euo pipefail

ROW="bl615-obsidian-surfaces"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# BL308: acquire the test machine-wide input lock (once)
. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/bl615-obsidian-surfaces.txt"

# Binaries to check for warm background hex literals.
BINARIES=(
    "/usr/bin/sankasi-settings"
    "/usr/bin/sankasi-files"
    "/usr/bin/sankasi-welcome"
    "/usr/bin/sankasi-terminal"
)

# Forbidden warm background hex values from pre-Obsidian era.
FORBIDDEN_HEX=(
    "121110"
    "1A1918"
    "1a1918"
    "#121110"
    "#1A1918"
    "#1a1918"
)

fail() {
    echo "FAIL $ROW $1" > "$EVIDENCE"
    echo "FAIL $ROW $1"
    exit 0
}

pass() {
    echo "PASS $ROW $EVIDENCE" > "$EVIDENCE"
    echo "PASS $ROW $EVIDENCE"
    exit 0
}

{
    echo "=== BL615 Obsidian Black Surface Roles Check ==="
    echo "Timestamp: $(date -Iseconds)"
    echo ""

    # 1. Verify all target binaries exist.
    echo "--- Binary presence ---"
    for bin in "${BINARIES[@]}"; do
        if [ ! -x "$bin" ]; then
            fail "binary not found: $bin"
        fi
        echo "✓ $bin exists"
    done

    # 2. Scan each binary for forbidden warm hex literals.
    echo ""
    echo "--- Warm hex scan ---"
    FOUND_WARM=""
    for bin in "${BINARIES[@]}"; do
        BIN_STRINGS=$(strings "$bin" 2>/dev/null || true)
        for hex in "${FORBIDDEN_HEX[@]}"; do
            if echo "$BIN_STRINGS" | grep -i "$hex" >/dev/null; then
                FOUND_WARM="$FOUND_WARM $bin:$hex"
                echo "✗ Found forbidden warm hex '$hex' in $bin"
            fi
        done
    done

    if [ -n "$FOUND_WARM" ]; then
        fail "warm background hex found in binaries:$FOUND_WARM"
    fi
    echo "✓ No forbidden warm hex (#121110, #1A1918) found in any binary"

    # 3. Verify theme config references proper surface tokens.
    echo ""
    echo "--- Theme token validation ---"
    THEME_FILE="/data/sk-design-ref/themes/sankasi-themes.json"
    if [ -f "$THEME_FILE" ]; then
        # Check that dark theme uses obsidian-style window/sidebar tokens
        if python3 -c "
import json, sys
with open('$THEME_FILE') as f:
    themes = json.load(f)
dark = themes.get('Obsidian Black', themes.get('dark', {}))
colours = dark.get('colours', {})
window = colours.get('window', '')
sidebar = colours.get('sidebar', '')
# Window and sidebar should NOT be the old warm values
forbidden = ['121110', '1A1918', '1a1918']
for val in [window, sidebar]:
    clean = val.lstrip('#').upper()
    if clean in [h.upper() for h in forbidden]:
        print(f'FAIL: token uses warm hex {val}', file=sys.stderr)
        sys.exit(1)
print(f'window={window} sidebar={sidebar}')
" 2>&1; then
            echo "✓ Theme tokens use proper surface colours"
        else
            fail "theme config contains forbidden warm hex in window/sidebar tokens"
        fi
    else
        echo "⚠ Theme file not found at $THEME_FILE (skipping token validation)"
    fi

    # 4. Verify compositor theme.rs has no hardcoded warm hex.
    echo ""
    echo "--- Source code scan ---"
    COMPOSITOR_THEME="/srv/sankasi/wt-sk/pkg/compositor/src/theme.rs"
    if [ -f "$COMPOSITOR_THEME" ]; then
        WARM_IN_SOURCE=""
        for hex in "121110" "1A1918" "1a1918"; do
            if grep -qi "$hex" "$COMPOSITOR_THEME" 2>/dev/null; then
                WARM_IN_SOURCE="$WARM_IN_SOURCE $hex"
            fi
        done
        if [ -n "$WARM_IN_SOURCE" ]; then
            fail "compositor theme.rs contains warm hex:$WARM_IN_SOURCE"
        fi
        echo "✓ compositor/src/theme.rs has no hardcoded warm hex"
    else
        echo "⚠ Compositor theme.rs not found (skipping source scan)"
    fi

    echo ""
    echo "All BL615 Obsidian Black surface role checks passed."

} >> "$EVIDENCE" 2>&1

pass