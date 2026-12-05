#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL93: Staged dirs 755, files 644/755 (umask 022) — the test machine standalone check.
#
# Verifies that installed Sankasi packages have correct file permissions:
# directories are 755 (not group-writable), regular files are 644 or 755
# (executables only). Group-writable paths indicate a umask issue in the
# build environment.
#
# Checks /usr/libexec/sankasi, /usr/bin/sankasi-*, /usr/share/sankasi/,
# and /etc/sankasi/ for permission violations.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl93-file-permissions <evidence_path> or FAIL bl93-file-permissions <reason>

set -uo pipefail

ROW="bl93-file-permissions"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# Directories to scan for Sankasi-installed content
SCAN_DIRS="/usr/libexec/sankasi /usr/share/sankasi /etc/sankasi"

VIOLATIONS=""
VIOLATION_COUNT=0
CHECKED_COUNT=0

# Check directories: must be 755 (drwxr-xr-x), not group-writable
for dir in $SCAN_DIRS; do
    [ -d "$dir" ] || continue
    while IFS= read -r entry; do
        CHECKED_COUNT=$((CHECKED_COUNT + 1))
        if [ -d "$entry" ]; then
            perms=$(stat -c '%a' "$entry" 2>/dev/null || echo "000")
            if [ "$perms" != "755" ]; then
                VIOLATIONS="${VIOLATIONS}DIR $entry has mode $perms (expected 755)\n"
                VIOLATION_COUNT=$((VIOLATION_COUNT + 1))
            fi
        elif [ -f "$entry" ]; then
            perms=$(stat -c '%a' "$entry" 2>/dev/null || echo "000")
            # Files should be 644 (data) or 755 (executable)
            if [ "$perms" != "644" ] && [ "$perms" != "755" ]; then
                VIOLATIONS="${VIOLATIONS}FILE $entry has mode $perms (expected 644 or 755)\n"
                VIOLATION_COUNT=$((VIOLATION_COUNT + 1))
            fi
        fi
    done < <(find "$dir" -mindepth 1 2>/dev/null)
done

# Also check sankasi-* binaries in /usr/bin
while IFS= read -r binary; do
    [ -f "$binary" ] || continue
    CHECKED_COUNT=$((CHECKED_COUNT + 1))
    perms=$(stat -c '%a' "$binary" 2>/dev/null || echo "000")
    if [ "$perms" != "755" ]; then
        VIOLATIONS="${VIOLATIONS}BIN $binary has mode $perms (expected 755)\n"
        VIOLATION_COUNT=$((VIOLATION_COUNT + 1))
    fi
done < <(ls /usr/bin/sankasi-* 2>/dev/null)

# Write structured evidence per rule 10
EVIDENCE="$EVIDENCE_DIR/bl93-file-permissions-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "checked_entries=$CHECKED_COUNT"
    echo "violations=$VIOLATION_COUNT"
    if [ -n "$VIOLATIONS" ]; then
        echo ""
        echo "Violation details:"
        printf "%b" "$VIOLATIONS"
    fi
} > "$EVIDENCE"

if [ "$CHECKED_COUNT" -eq 0 ]; then
    echo "FAIL $ROW no Sankasi files found to check (scan dirs: $SCAN_DIRS)"
    exit 0
fi

if [ "$VIOLATION_COUNT" -gt 0 ]; then
    echo "FAIL $ROW $VIOLATION_COUNT permission violations found (see $EVIDENCE)"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"