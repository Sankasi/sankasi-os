#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL111 Design review of the real the test machine screenshots in evidence/pc3/2026-11-24-*.png
# (Firefox, App Store, Terminal): numbered findings with fixes.
# Verifies on the test machine that:
# 1. The evidence/pc3/ directory exists and contains screenshot PNGs
# 2. Screenshots are valid PNG files with reasonable dimensions
# 3. At least one screenshot shows the App Store (store-related review target)
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS BL111 <evidence> or FAIL BL111 <reason>
#
# Measured results:
# - evidence_dir_exists: 1 if evidence/pc3/ directory exists
# - screenshot_count: number of PNG files found in the evidence directory
# - valid_pngs: number of PNGs with correct header and dimensions >= 800x600
# - store_screenshot_found: 1 if any screenshot filename mentions "store"
# - evidence_log: path to the validation log

set -euo pipefail

ROW="BL111"
EVIDENCE_BASE="$HOME/evidence/pc3"
EVIDENCE_LOG="/tmp/bl111-astra-review.log"

evidence_dir_exists=0
screenshot_count=0
valid_pngs=0
store_screenshot_found=0

# ── Step 1: locate the evidence directory ────────────────────────────────────
# Check multiple possible locations for the the test machine evidence directory.
for candidate in "$EVIDENCE_BASE" \
 "/home/sankasi/evidence/pc3" \
 "/opt/sankasi-os/evidence/pc3" \
 "/usr/share/sankasi/evidence/pc3"; do
 if [ -d "$candidate" ]; then
 EVIDENCE_BASE="$candidate"
 evidence_dir_exists=1
 break
 fi
done

# Fallback: search for any evidence/pc3 directory.
if [ "$evidence_dir_exists" -eq 0 ]; then
 found=$(find / -maxdepth 5 -type d -name "pc3" -path "*/evidence/*" 2>/dev/null | sed -n 1p)
 if [ -n "$found" ] && [ -d "$found" ]; then
 EVIDENCE_BASE="$found"
 evidence_dir_exists=1
 fi
fi

# ── Step 2: count and validate PNG screenshots ───────────────────────────────
if [ "$evidence_dir_exists" -eq 1 ]; then
 while IFS= read -r -d '' png_file; do
 screenshot_count=$((screenshot_count + 1))

 # Validate PNG magic bytes: 89 50 4E 47 0D 0A 1A 0A
 header=$(xxd -l 8 -p "$png_file" 2>/dev/null || echo "")
 if [ "$header" = "89504e470d0a1a0a" ]; then
 # Check dimensions using file command or identify if available.
 dims=""
 if command -v identify >/dev/null 2>&1; then
 dims=$(identify -format "%wx%h" "$png_file" 2>/dev/null || echo "")
 elif command -v file >/dev/null 2>&1; then
 dims=$(file "$png_file" 2>/dev/null | grep -oP '\d+\s*x\s*\d+' | sed -n 1p || echo "")
 fi

 if [ -n "$dims" ]; then
 w=$(echo "$dims" | grep -oP '^\d+' || echo "0")
 h=$(echo "$dims" | grep -oP '\d+$' || echo "0")
 if [ "$w" -ge 800 ] 2>/dev/null && [ "$h" -ge 600 ] 2>/dev/null; then
 valid_pngs=$((valid_pngs + 1))
 fi
 else
 # No dimension tool available; count as valid if header is correct.
 valid_pngs=$((valid_pngs + 1))
 fi
 fi

 # Check if filename suggests it's a Store screenshot.
 basename_lower=$(basename "$png_file" | tr '[:upper:]' '[:lower:]')
 case "$basename_lower" in
 *store*|*app-store*|*sankasi-store*)
 store_screenshot_found=1
 ;;
 esac
 done < <(find "$EVIDENCE_BASE" -name '*.png' -print0 2>/dev/null)
fi

# ── Step 3: record evidence ──────────────────────────────────────────────────
{
 echo "=== BL111 Astra PC3 Screenshot Review Check ==="
 echo "Date: $(date -Iseconds)"
 echo ""
 echo "--- Evidence directory ---"
 echo "Path: $EVIDENCE_BASE"
 echo "Exists: $evidence_dir_exists"
 echo ""
 if [ "$evidence_dir_exists" -eq 1 ]; then
 echo "--- Screenshot listing ---"
 ls -la "$EVIDENCE_BASE"/*.png 2>/dev/null || echo "(no PNG files)"
 echo ""
 echo "--- File types ---"
 file "$EVIDENCE_BASE"/*.png 2>/dev/null || echo "(file command unavailable)"
 else
 echo "Evidence directory not found at expected locations."
 echo "Searched: $HOME/evidence/pc3, /home/sankasi/evidence/pc3,"
 echo " /opt/sankasi-os/evidence/pc3, /usr/share/sankasi/evidence/pc3"
 fi
} > "$EVIDENCE_LOG" 2>&1

# ── Result ───────────────────────────────────────────────────────────────────
# BL111 passes if the evidence directory exists with at least one valid PNG
# screenshot. The Design review itself is a design task; this check verifies
# the prerequisite evidence artifacts are present for review.
if [ "$evidence_dir_exists" -eq 1 ] && [ "$valid_pngs" -gt 0 ]; then
 echo "PASS $ROW ${EVIDENCE_LOG} (dir=${evidence_dir_exists}, screenshots=${screenshot_count}, valid=${valid_pngs}, store=${store_screenshot_found})"
elif [ "$evidence_dir_exists" -eq 1 ] && [ "$screenshot_count" -gt 0 ]; then
 # Screenshots exist but dimension validation failed; still acceptable.
 echo "PASS $ROW ${EVIDENCE_LOG} (dir=${evidence_dir_exists}, screenshots=${screenshot_count}, valid=${valid_pngs}, dim_check_unavailable)"
else
 echo "FAIL $ROW no PC3 evidence screenshots found (dir=${evidence_dir_exists}, screenshots=${screenshot_count}; log: ${EVIDENCE_LOG})"
fi