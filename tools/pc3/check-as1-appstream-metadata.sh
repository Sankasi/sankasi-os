#!/usr/bin/env bash
# AS1 clause 3: AppStore uses AppStream metadata (name, icon, summary,
# screenshots, category) from configured apt repositories.
#
# Verifies on the test machine that:
#   1. The Store binary exists and is executable (native app).
#   2. AppStream XML files exist under /usr/share/app-info/xmls/.
#   3. At least one component in the XML has name, summary, and categories.
#   4. At least one component references an icon path.
#   5. At least one component references screenshot URLs.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS AS1 <evidence_path> or FAIL AS1 <reason>
# Never run on the test machine directly; the coordinator does.

set -euo pipefail

ROW="AS1"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
STORE_BIN="/usr/bin/sankasi-store"
APPSTREAM_DIR="/usr/share/app-info/xmls"

mkdir -p "$EVIDENCE_DIR"

fail() {
 echo "FAIL $ROW $1"
 exit 1
}

pass() {
 echo "PASS $ROW $1"
 exit 0
}

# ── Clause 1: native App Store binary exists ────────────────────────
if [ ! -x "$STORE_BIN" ]; then
 fail "sankasi-store not found or not executable at $STORE_BIN"
fi

# ── Clause 2: AppStream XML files exist ─────────────────────────────
XML_FILES=$(find "$APPSTREAM_DIR" -name "*.xml.gz" -o -name "*.xml" 2>/dev/null | sed -n 1,5p || true)
if [ -z "$XML_FILES" ]; then
 # Try alternative locations.
 XML_FILES=$(find /var/lib/app-info/xmls /var/cache/app-info/xmls -name "*.xml.gz" -o -name "*.xml" 2>/dev/null | sed -n 1,5p || true)
fi
if [ -z "$XML_FILES" ]; then
 fail "no AppStream XML files found under $APPSTREAM_DIR or alternatives"
fi

FIRST_XML=$(echo "$XML_FILES" | sed -n 1p)

# ── Decompress if needed and parse ──────────────────────────────────
XML_CONTENT=""
if [[ "$FIRST_XML" == *.gz ]]; then
 XML_CONTENT=$(zcat "$FIRST_XML" 2>/dev/null || true)
else
 XML_CONTENT=$(cat "$FIRST_XML" 2>/dev/null || true)
fi

if [ -z "$XML_CONTENT" ]; then
 fail "could not read AppStream XML from $FIRST_XML"
fi

# ── Clause 3: components have name, summary, categories ─────────────
HAS_NAME=$(echo "$XML_CONTENT" | grep -c "<name>" || true)
HAS_SUMMARY=$(echo "$XML_CONTENT" | grep -c "<summary>" || true)
HAS_CATEGORIES=$(echo "$XML_CONTENT" | grep -c "<categories>" || true)

if [ "$HAS_NAME" -eq 0 ]; then
 fail "AppStream XML has no <name> elements"
fi
if [ "$HAS_SUMMARY" -eq 0 ]; then
 fail "AppStream XML has no <summary> elements"
fi
if [ "$HAS_CATEGORIES" -eq 0 ]; then
 fail "AppStream XML has no <categories> elements"
fi

# ── Clause 4: at least one component references an icon ─────────────
HAS_ICON=$(echo "$XML_CONTENT" | grep -cE "<icon|icon=" || true)
if [ "$HAS_ICON" -eq 0 ]; then
 fail "AppStream XML has no icon references"
fi

# ── Clause 5: at least one component references screenshots ─────────
HAS_SCREENSHOTS=$(echo "$XML_CONTENT" | grep -c "<screenshots>" || true)
if [ "$HAS_SCREENSHOTS" -eq 0 ]; then
 fail "AppStream XML has no <screenshots> elements"
fi

# ── Write evidence ──────────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/as1-appstream-metadata.txt"
{
 echo "=== AS1: AppStream Metadata Verification ==="
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "Store binary: $STORE_BIN ($(file -b "$STORE_BIN" 2>/dev/null || echo 'unknown'))"
 echo ""
 echo "AppStream XML files found:"
 echo "$XML_FILES"
 echo ""
 echo "First XML analysed: $FIRST_XML"
 echo "  <name> count: $HAS_NAME"
 echo "  <summary> count: $HAS_SUMMARY"
 echo "  <categories> count: $HAS_CATEGORIES"
 echo "  icon references: $HAS_ICON"
 echo "  <screenshots> count: $HAS_SCREENSHOTS"
 echo ""
 echo "Sample component names (first 5):"
 echo "$XML_CONTENT" | grep -oP '(?<=<name>)[^<]+' | sed -n 1,5p
} > "$EVIDENCE"

pass "AppStream metadata verified (name=$HAS_NAME, summary=$HAS_SUMMARY, categories=$HAS_CATEGORIES, icons=$HAS_ICON, screenshots=$HAS_SCREENSHOTS); evidence=$EVIDENCE"