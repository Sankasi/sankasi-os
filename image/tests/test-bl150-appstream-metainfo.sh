#!/usr/bin/env bash
# BL150: AppStream metainfo validation — verify each Sankasi app ships a
# well-formed .metainfo.xml with required fields, and that build-deb.sh
# packages them into /usr/share/metainfo/ in the correct .deb.
#
# Uses Python stdlib xml.etree.ElementTree for well-formedness checks
# since appstreamcli/xmllint may not be installed in the test environment.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
ERRORS=0

# Map: metainfo source path -> expected package name -> expected component ID
declare -A METAINFO_MAP=(
 ["apps/files/sankasi-files.metainfo.xml"]="sankasi-files:org.sankasi.Files"
 ["apps/settings/sankasi-settings.metainfo.xml"]="sankasi-settings:org.sankasi.Settings"
 ["apps/store/sankasi-store.metainfo.xml"]="sankasi-store:org.sankasi.Store"
 ["apps/terminal/sankasi-terminal.metainfo.xml"]="sankasi-terminal:org.sankasi.Terminal"
)

echo "==> BL150: AppStream Metainfo Validation"
echo ""

# --- Phase 1: XML well-formedness and required fields ---
echo "--- XML Validation ---"
for src in "${!METAINFO_MAP[@]}"; do
 IFS=':' read -r pkg expected_id <<< "${METAINFO_MAP[$src]}"
 full_path="$REPO_ROOT/$src"

 if [ ! -f "$full_path" ]; then
 echo "FAIL: $src not found" >&2
 ERRORS=$((ERRORS + 1))
 continue
 fi

 # Well-formedness check via Python stdlib (no external deps).
 if ! python3 -c "
import sys, xml.etree.ElementTree as ET
try:
 tree = ET.parse('$full_path')
 root = tree.getroot()
 # Required AppStream fields
 missing = []
 if root.find('id') is None: missing.append('id')
 if root.find('name') is None: missing.append('name')
 if root.find('summary') is None: missing.append('summary')
 if root.find('description') is None: missing.append('description')
 if root.find('.//launchable') is None: missing.append('launchable')
 if root.find('.//binary') is None: missing.append('provides/binary')
 if missing:
 print(f'MISSING: {\" \".join(missing)}', file=sys.stderr)
 sys.exit(1)
 comp_id = root.find('id').text
 if comp_id != '$expected_id':
 print(f'ID MISMATCH: got {comp_id}, expected $expected_id', file=sys.stderr)
 sys.exit(1)
except ET.ParseError as e:
 print(f'PARSE ERROR: {e}', file=sys.stderr)
 sys.exit(1)
" 2>&1; then
 echo "FAIL: $src validation failed (see above)" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: $src (well-formed, all required fields present)"
 fi
done
echo ""

# --- Phase 2: verify metainfo files are packaged in the correct .debs ---
echo "--- Package Contents ---"
for src in "${!METAINFO_MAP[@]}"; do
 IFS=':' read -r pkg expected_id <<< "${METAINFO_MAP[$src]}"
 basename="$(basename "$src")"
 deb="$(ls -1t "$RELEASE_DIR"/${pkg}_*_amd64.deb 2>/dev/null | head -1)" || true

 if [ -z "$deb" ] || [ ! -f "$deb" ]; then
 echo "SKIP: $pkg .deb not found in $RELEASE_DIR"
 continue
 fi

 if dpkg-deb --contents "$deb" 2>/dev/null | grep -q "usr/share/metainfo/$basename"; then
 echo " OK: $pkg contains usr/share/metainfo/$basename"
 else
 echo "FAIL: $pkg missing usr/share/metainfo/$basename" >&2
 ERRORS=$((ERRORS + 1))
 fi
done
echo ""

# --- Summary ---
if [ "$ERRORS" -gt 0 ]; then
 echo "FAIL: BL150 metainfo validation failed ($ERRORS error(s))." >&2
 exit 1
fi
echo "PASS: BL150 — all AppStream metainfo files valid and packaged correctly."