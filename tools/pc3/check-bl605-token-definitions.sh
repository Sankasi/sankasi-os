#!/usr/bin/env bash
# BL605: Obsidian Black token definition audit — verify banned legacy hex
# colours (#121110, #1A1918, #F05A38, #3C231D) do NOT appear as token values
# in the deployed theme configuration. Complements check-bl605-banned-tokens.sh
# which checks rendered pixels; this checks the source-of-truth token file.
# Standalone the test machine check per tools/pc3/CHECK-RULES.md.
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS BL605 <evidence_path> or FAIL BL605 <reason>
set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL605"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# Theme token file path from docs/design/look-and-feel.md §Colour Tokens.
# On the test machine the design ref is at /data/sk-design-ref/themes/sankasi-themes.json.
TOKEN_FILE="/data/sk-design-ref/themes/sankasi-themes.json"

if [ ! -f "$TOKEN_FILE" ]; then
    echo "FAIL $ROW token file not found: $TOKEN_FILE"
    exit 0
fi

EVIDENCE_PATH="$EVIDENCE_DIR/bl605-token-definitions-$(date +%Y%m%d-%H%M%S).txt"

# Scan token file for banned legacy hex values (case-insensitive).
# These must NOT appear as token values; they should be replaced by role tokens.
BANNED_PATTERN='#(121110|1[aA]1918|[fF]05[aA]38|3[cC]231[dD])'

MATCHES=$(grep -inE "$BANNED_PATTERN" "$TOKEN_FILE" 2>/dev/null || true)

if [ -n "$MATCHES" ]; then
    RESULT="FAIL $ROW banned legacy hex found in token definitions:"
    RESULT="$RESULT"$'\n'"$MATCHES"
    RESULT="$RESULT"$'\n'"See docs/design/look-and-feel.md §Colour Tokens for replacements."
else
    RESULT="PASS $ROW $TOKEN_FILE"
fi

echo "$RESULT" > "$EVIDENCE_PATH"
echo "$RESULT"
exit 0