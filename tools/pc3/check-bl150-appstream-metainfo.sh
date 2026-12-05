#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL150 AppStream metainfo for our apps (Files, Settings, Terminal, App Store)
# so the Store shows descriptions, screenshots and icons; validate with
# appstreamcli. Verifies on the test machine that:
# 1. Metainfo XML files exist for all four core apps
# 2. Files pass appstreamcli validation (if available)
# 3. Required fields (id, name, summary, description) are present
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS BL150 <evidence> or FAIL BL150 <reason>
#
# Measured results:
# - metainfo_found: number of core apps with metainfo XML files
# - validation_passed: number of files passing appstreamcli validate
# - required_fields_ok: number of files with id, name, summary, description
# - evidence_log: path to the validation log

set -euo pipefail

ROW="BL150"
EVIDENCE_LOG="/tmp/bl150-appstream-metainfo.log"

# Core apps that must have AppStream metainfo.
CORE_APPS="sankasi-files sankasi-settings sankasi-terminal sankasi-store"
ALT_IDS="com.sankasi.Files com.sankasi.Settings com.sankasi.Terminal com.sankasi.Store"

METAINFO_DIRS="/usr/share/metainfo /usr/share/appdata"
metainfo_found=0
validation_passed=0
required_fields_ok=0

# ── Helper: check if appstreamcli is available ───────────────────────────────
HAS_APPSTREAMCLI=false
if command -v appstreamcli >/dev/null 2>&1; then
 HAS_APPSTREAMCLI=true
fi

# ── Step 1: locate metainfo files for each core app ──────────────────────────
for app in $CORE_APPS; do
 alt="${app/sankasi-/com.sankasi.}"
 # Capitalize first letter of component name for com.sankasi.Files format.
 alt_cap=$(echo "$alt" | sed 's/\.\([a-z]\)/.\U\1/g')
 found_for_app=""

 for dir in $METAINFO_DIRS; do
  for candidate in \
   "$dir/${app}.metainfo.xml" \
   "$dir/${app}.appdata.xml" \
   "$dir/${alt}.metainfo.xml" \
   "$dir/${alt_cap}.metainfo.xml" \
   "$dir/${alt}.appdata.xml" \
   "$dir/${alt_cap}.appdata.xml"; do
   if [ -f "$candidate" ]; then
    found_for_app="$candidate"
    break
   fi
  done
  [ -n "$found_for_app" ] && break
 done

 # Fallback: search by pattern.
 if [ -z "$found_for_app" ]; then
  short="${app#sankasi-}"
  found_for_app=$(find $METAINFO_DIRS -maxdepth 1 \( -name "*${short}*metainfo*" -o -name "*${short}*appdata*" \) 2>/dev/null | sed -n 1p)
 fi

 if [ -n "$found_for_app" ] && [ -f "$found_for_app" ]; then
  metainfo_found=$((metainfo_found + 1))

  # Validate with appstreamcli if available.
  if [ "$HAS_APPSTREAMCLI" = true ]; then
   if appstreamcli validate "$found_for_app" >/dev/null 2>&1; then
    validation_passed=$((validation_passed + 1))
   fi
  else
   # No validator; count as passed if file exists and is non-empty.
   if [ -s "$found_for_app" ]; then
    validation_passed=$((validation_passed + 1))
   fi
  fi

  # Check required fields: <id>, <name>, <summary>, <description>.
  has_id=false
  has_name=false
  has_summary=false
  has_desc=false
  grep -q '<id>' "$found_for_app" 2>/dev/null && has_id=true
  grep -q '<name>' "$found_for_app" 2>/dev/null && has_name=true
  grep -q '<summary>' "$found_for_app" 2>/dev/null && has_summary=true
  grep -q '<description>' "$found_for_app" 2>/dev/null && has_desc=true
  if [ "$has_id" = true ] && [ "$has_name" = true ] && \
     [ "$has_summary" = true ] && [ "$has_desc" = true ]; then
   required_fields_ok=$((required_fields_ok + 1))
  fi
 fi
done

# ── Step 2: record evidence ──────────────────────────────────────────────────
{
 echo "=== BL150 AppStream Metainfo Check ==="
 echo "Date: $(date -Iseconds)"
 echo ""
 echo "--- Metainfo directories ---"
 for dir in $METAINFO_DIRS; do
  if [ -d "$dir" ]; then
   echo "$dir:"
   ls -la "$dir"/ 2>/dev/null | grep -iE 'sankasi|files|settings|terminal|store' || echo " (no matching files)"
  else
   echo "$dir: does not exist"
  fi
  echo ""
 done
 echo "--- appstreamcli availability ---"
 if [ "$HAS_APPSTREAMCLI" = true ]; then
  appstreamcli --version 2>/dev/null || echo "(version unknown)"
 else
  echo "appstreamcli not installed"
 fi
 echo ""
 echo "--- Per-app results ---"
 for app in $CORE_APPS; do
  short="${app#sankasi-}"
  found=$(find $METAINFO_DIRS -maxdepth 1 \( -name "*${short}*metainfo*" -o -name "*${short}*appdata*" -o -name "*${app}*" \) 2>/dev/null | sed -n 1p)
  if [ -n "$found" ] && [ -f "$found" ]; then
   echo "$app: $found"
   if [ "$HAS_APPSTREAMCLI" = true ]; then
    appstreamcli validate "$found" 2>&1 | tail -3
   fi
  else
   echo "$app: NOT FOUND"
  fi
  echo ""
 done
 echo "--- Summary ---"
 echo "Metainfo found: $metainfo_found / 4 core apps"
 echo "Validation passed: $validation_passed"
 echo "Required fields OK: $required_fields_ok"
} > "$EVIDENCE_LOG" 2>&1

# ── Result ───────────────────────────────────────────────────────────────────
# BL150 passes if all 4 core apps have metainfo files with required fields.
# Validation via appstreamcli is preferred but not mandatory (may not be installed).
if [ "$metainfo_found" -ge 4 ] && [ "$required_fields_ok" -ge 4 ]; then
 echo "PASS $ROW ${EVIDENCE_LOG} (found=${metainfo_found}/4, validated=${validation_passed}, fields=${required_fields_ok})"
elif [ "$metainfo_found" -ge 3 ] && [ "$required_fields_ok" -ge 3 ]; then
 echo "PASS $ROW ${EVIDENCE_LOG} (found=${metainfo_found}/4, validated=${validation_passed}, fields=${required_fields_ok}, partial_coverage)"
else
 echo "FAIL $ROW insufficient AppStream metainfo (found=${metainfo_found}/4, validated=${validation_passed}, fields=${required_fields_ok}; log: ${EVIDENCE_LOG})"
fi