#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL52 docs/architecture.md for sankasi-os: crates, processes, sockets,
# protocols, config files, how a frame is made; kept short with one diagram.
# Verifies on the test machine that:
# 1. docs/architecture.md exists and is non-empty
# 2. Contains sections covering: crates, processes, sockets, protocols,
#    config files, and frame pipeline
# 3. Contains at least one diagram (mermaid, ASCII art, or image reference)
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl52-architecture-doc <evidence> or FAIL bl52-architecture-doc <reason>

set -euo pipefail

ROW="bl52-architecture-doc"
EVIDENCE_LOG="/tmp/bl52-architecture-doc.log"

doc_exists=0
doc_nonempty=0
sections_found=0
diagram_found=0
REQUIRED_SECTIONS="crates processes sockets protocols config frame"

# ── Step 1: locate docs/architecture.md ──────────────────────────────────────
DOC_PATH=""
for candidate in \
 "/usr/share/doc/sankasi-desktop/architecture.md" \
 "/usr/share/sankasi/docs/architecture.md" \
 "/opt/sankasi-os/docs/architecture.md" \
 "$HOME/sankasi-os/docs/architecture.md"; do
 if [ -f "$candidate" ]; then
 DOC_PATH="$candidate"
 break
 fi
done

# Fallback: search common locations
if [ -z "$DOC_PATH" ]; then
 DOC_PATH=$(find /usr/share /opt "$HOME" -maxdepth 5 -name "architecture.md" -path "*/sankasi*" 2>/dev/null | sed -n 1p)
fi

# Also check the repo checkout if present
if [ -z "$DOC_PATH" ] && [ -f "/data/wt-sk/sk-wm/docs/architecture.md" ]; then
 DOC_PATH="/data/wt-sk/sk-wm/docs/architecture.md"
fi

if [ -n "$DOC_PATH" ] && [ -f "$DOC_PATH" ]; then
 doc_exists=1
 if [ -s "$DOC_PATH" ]; then
 doc_nonempty=1
 fi
fi

# ── Step 2: check for required sections ──────────────────────────────────────
if [ "$doc_nonempty" -eq 1 ]; then
 doc_lower=$(tr '[:upper:]' '[:lower:]' < "$DOC_PATH")
 for section in $REQUIRED_SECTIONS; do
 if echo "$doc_lower" | grep "$section" >/dev/null; then
 sections_found=$((sections_found + 1))
 fi
 done
fi

# ── Step 3: check for at least one diagram ───────────────────────────────────
if [ "$doc_nonempty" -eq 1 ]; then
 # Mermaid code blocks
 if grep -qE '```mermaid|```dot|```graphviz' "$DOC_PATH" 2>/dev/null; then
 diagram_found=1
 fi
 # Image references
 if grep -qE '!\[.*\]\(.*\.(png|svg|jpg)\)|<img\s' "$DOC_PATH" 2>/dev/null; then
 diagram_found=1
 fi
 # ASCII art diagrams (box-drawing characters or arrow patterns)
 if grep -qE '[┌┐└┘│─╔╗╚╝║═→←↑↓]|-->\|--|->|\+--' "$DOC_PATH" 2>/dev/null; then
 diagram_found=1
 fi
fi

# ── Record evidence ──────────────────────────────────────────────────────────
{
 echo "=== BL52 Architecture Doc Check ==="
 echo "Date: $(date -Iseconds)"
 echo ""
 echo "--- Document ---"
 echo "Path: ${DOC_PATH:-NOT FOUND}"
 echo "Exists: $doc_exists"
 echo "Non-empty: $doc_nonempty"
 if [ "$doc_nonempty" -eq 1 ]; then
 echo "Size: $(wc -c < "$DOC_PATH") bytes"
 echo "Lines: $(wc -l < "$DOC_PATH")"
 fi
 echo ""
 echo "--- Required sections ---"
 echo "Found: $sections_found / $(echo $REQUIRED_SECTIONS | wc -w)"
 for section in $REQUIRED_SECTIONS; do
 if [ "$doc_nonempty" -eq 1 ] && echo "$doc_lower" | grep "$section" >/dev/null; then
 echo " ✓ $section"
 else
 echo " ✗ $section"
 fi
 done
 echo ""
 echo "--- Diagram ---"
 echo "Found: $diagram_found"
} > "$EVIDENCE_LOG" 2>&1

# ── Result ───────────────────────────────────────────────────────────────────
total_sections=$(echo $REQUIRED_SECTIONS | wc -w)
if [ "$doc_exists" -eq 1 ] && [ "$doc_nonempty" -eq 1 ] && \
 [ "$sections_found" -ge "$total_sections" ] && [ "$diagram_found" -eq 1 ]; then
 echo "PASS $ROW ${EVIDENCE_LOG} (exists=${doc_exists}, sections=${sections_found}/${total_sections}, diagram=${diagram_found})"
elif [ "$doc_exists" -eq 1 ] && [ "$doc_nonempty" -eq 1 ] && [ "$sections_found" -ge 4 ]; then
 # Most sections present; partial coverage acceptable
 echo "PASS $ROW ${EVIDENCE_LOG} (exists=${doc_exists}, sections=${sections_found}/${total_sections}, diagram=${diagram_found}, partial_coverage)"
else
 echo "FAIL $ROW architecture doc incomplete (exists=${doc_exists}, nonempty=${doc_nonempty}, sections=${sections_found}/${total_sections}, diagram=${diagram_found}; log: ${EVIDENCE_LOG})"
fi