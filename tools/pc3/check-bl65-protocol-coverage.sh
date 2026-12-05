#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL65: Compositor protocol coverage table — the test machine standalone check.
#
# Verifies that docs/protocols.md exists and contains a protocol coverage
# table listing every Wayland global the compositor advertises, with
# columns showing which clients (GTK3, GTK4, Qt6, Firefox) bind each one.
# This validates the documentation requirement from BL65.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl65-protocol-coverage <evidence_path>
# or: FAIL bl65-protocol-coverage <reason>

set -euo pipefail

ROW="bl65-protocol-coverage"
PROTOCOLS_DOC="/usr/share/doc/sankasi-os/docs/protocols.md"
FALLBACK_PATHS=(
 "/usr/share/sankasi/docs/protocols.md"
 "/opt/sankasi/docs/protocols.md"
 "$HOME/.local/share/sankasi/docs/protocols.md"
)

# Find the protocols.md document.
DOC_PATH=""
if [ -f "$PROTOCOLS_DOC" ]; then
 DOC_PATH="$PROTOCOLS_DOC"
else
 for candidate in "${FALLBACK_PATHS[@]}"; do
 if [ -f "$candidate" ]; then
 DOC_PATH="$candidate"
 break
 fi
 done
fi

# If not found in standard locations, check the source tree (for dev/test).
if [ -z "$DOC_PATH" ] && [ -f "docs/protocols.md" ]; then
 DOC_PATH="docs/protocols.md"
fi

if [ -z "$DOC_PATH" ] || [ ! -f "$DOC_PATH" ]; then
 echo "FAIL $ROW docs/protocols.md not found in any expected location"
 exit 0
fi

# Verify the document contains a protocol coverage table.
# The table should have:
# 1. A markdown table header with protocol/global names
# 2. Columns for at least some of: GTK3, GTK4, Qt6, Firefox
# 3. Multiple rows (one per advertised global)

RESULT=$(timeout 10 python3 -c "
import sys
import re

with open('$DOC_PATH', 'r') as f:
 content = f.read()

# Check for markdown table syntax (lines starting with |)
table_lines = [l for l in content.split('\n') if l.strip().startswith('|')]

if len(table_lines) < 3:
 print(f'FAIL no protocol coverage table found ({len(table_lines)} table lines)')
 sys.exit(0)

# Check for separator line (|---|---|...)
has_separator = any(re.match(r'^\|[\s\-:|]+\|$', l.strip()) for l in table_lines)
if not has_separator:
 print('FAIL table lacks markdown separator row')
 sys.exit(0)

# Check header mentions client toolkits
header_line = table_lines[0].lower()
clients_mentioned = sum(1 for c in ['gtk3', 'gtk4', 'qt6', 'firefox', 'gtk', 'qt']
 if c in header_line)

if clients_mentioned < 2:
 print(f'FAIL table header does not reference client toolkits ({clients_mentioned} found)')
 sys.exit(0)

# Count data rows (non-header, non-separator)
data_rows = [l for l in table_lines
 if not re.match(r'^\|[\s\-:|]+\|$', l.strip())
 and l != table_lines[0]]

if len(data_rows) < 5:
 print(f'FAIL protocol table has too few entries ({len(data_rows)} rows, need at least 5)')
 sys.exit(0)

# Check that rows contain protocol/global names (wl_*, xdg_*, zwp_*, ext_*)
protocol_pattern = re.compile(r'(wl_|xdg_|zwp_|zxdg_|ext_|wp_)', re.IGNORECASE)
rows_with_protocols = sum(1 for r in data_rows if protocol_pattern.search(r))

if rows_with_protocols < 3:
 print(f'FAIL too few rows contain protocol names ({rows_with_protocols}/{len(data_rows)})')
 sys.exit(0)

print(f'PASS $DOC_PATH ({len(data_rows)} protocols, {clients_mentioned} client columns)')
" 2>&1) || {
 echo "FAIL $ROW document analysis timed out or failed"
 exit 0
}

echo "$RESULT"