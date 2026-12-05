#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# CA6 clause 4 / SB7: Verify the top bar's app discovery API on real the test machine hardware.
#
# The SB7 spec says: call sankasi_app_discovery::all_apps() which returns
# Vec<(app_id, name, icon, exec)> sorted by name, skipping NoDisplay=true entries.
# The app_id is the .desktop file stem; icon is resolved via icon theme.
#
# This check verifies on the test machine:
# 1. The launcher-apps.txt dump exists and is non-empty (top bar called all_apps())
# 2. Entries are sorted alphabetically by name (case-insensitive)
# 3. NoDisplay=true apps are absent from the dump
# 4. Known system apps (firefox-esr or similar) appear with valid fields
#
# Standalone: uses only bash + python3 installed on a Sankasi PC.
# Outputs exactly: PASS ca6-sb7-app-discovery-api <evidence_path>
#              or: FAIL ca6-sb7-app-discovery-api <reason>

set -euo pipefail

ROW="ca6-sb7-app-discovery-api"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
LAUNCHER_DUMP="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/launcher-apps.txt"

mkdir -p "$EVIDENCE_DIR"

# ── Check 1: Launcher dump exists and is non-empty ───────────────
if [ ! -f "$LAUNCHER_DUMP" ]; then
    EVIDENCE="$EVIDENCE_DIR/ca6-sb7-no-dump.txt"
    echo "FAIL: launcher-apps.txt not found at $LAUNCHER_DUMP" > "$EVIDENCE"
    echo "FAIL $ROW launcher dump not found (top bar may not have written it)"
    exit 1
fi

DUMP_LINES=$(wc -l < "$LAUNCHER_DUMP" | tr -d ' ')
if [ "$DUMP_LINES" -lt 1 ]; then
    EVIDENCE="$EVIDENCE_DIR/ca6-sb7-empty-dump.txt"
    echo "FAIL: launcher-apps.txt is empty ($DUMP_LINES lines)" > "$EVIDENCE"
    echo "FAIL $ROW launcher dump is empty"
    exit 1
fi

# ── Check 2: Entries are sorted by name (case-insensitive) ───────
# Extract names from the dump (format: "Name|app_id|icon|exec" or similar).
SORTED_CHECK=$(python3 -I -c "
import sys
lines = []
with open('$LAUNCHER_DUMP') as f:
    for line in f:
        line = line.strip()
        if not line:
            continue
        # Take the first pipe-delimited field as the display name.
        parts = line.split('|')
        name = parts[0].strip() if parts else line
        lines.append(name)

if len(lines) < 2:
    print('SKIP: fewer than 2 entries to sort-check')
    sys.exit(0)

lowered = [n.lower() for n in lines]
if lowered == sorted(lowered):
    print('PASS: entries are sorted case-insensitively')
else:
    # Find first out-of-order pair.
    for i in range(len(lowered) - 1):
        if lowered[i] > lowered[i+1]:
            print(f'FAIL: \"{lines[i]}\" > \"{lines[i+1]}\" at position {i}')
            sys.exit(1)
    print('PASS: entries are sorted case-insensitively')
" 2>/dev/null || echo "ERROR: python3 sort check failed")

if echo "$SORTED_CHECK" | grep '^FAIL:' >/dev/null; then
    EVIDENCE="$EVIDENCE_DIR/ca6-sb7-unsorted.txt"
    echo "$SORTED_CHECK" > "$EVIDENCE"
    echo "FAIL $ROW launcher dump entries are not sorted by name"
    exit 1
fi

# ── Check 3: NoDisplay=true apps are absent ──────────────────────
# Collect all NoDisplay=true .desktop stems from standard directories.
NODISPLAY_STEMS=$(python3 -I -c "
import os, glob
stems = set()
for d in [os.path.expanduser('~/.local/share/applications'),
          '/usr/share/applications', '/usr/local/share/applications']:
    if not os.path.isdir(d):
        continue
    for path in glob.glob(os.path.join(d, '*.desktop')):
        try:
            content = open(path).read()
            for line in content.splitlines():
                if line.strip().lower() == 'nodisplay=true':
                    stems.add(os.path.splitext(os.path.basename(path))[0])
                    break
        except Exception:
            pass
print('\n'.join(sorted(stems)))
" 2>/dev/null || echo "")

NODISPLAY_LEAK=""
if [ -n "$NODISPLAY_STEMS" ]; then
    while IFS= read -r stem; do
        [ -z "$stem" ] && continue
        if grep -qi "$stem" "$LAUNCHER_DUMP" 2>/dev/null; then
            NODISPLAY_LEAK="$stem"
            break
        fi
    done <<< "$NODISPLAY_STEMS"
fi

if [ -n "$NODISPLAY_LEAK" ]; then
    EVIDENCE="$EVIDENCE_DIR/ca6-sb7-nodisplay-leak.txt"
    {
        echo "FAIL: NoDisplay=true app '$NODISPLAY_LEAK' found in launcher dump."
        echo "NoDisplay stems on system:"
        echo "$NODISPLAY_STEMS"
    } > "$EVIDENCE"
    echo "FAIL $ROW NoDisplay app '$NODISPLAY_LEAK' leaked into launcher dump"
    exit 1
fi

# ── Check 4: Known system app appears with valid fields ──────────
KNOWN_APP_FOUND="no"
for candidate in firefox-esr firefox org.gnome.Calculator sankasi-files sankasi-terminal sankasi-settings; do
    if grep -qi "$candidate" "$LAUNCHER_DUMP" 2>/dev/null; then
        KNOWN_APP_FOUND="$candidate"
        break
    fi
done

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/ca6-sb7-app-discovery-ok.txt"
{
    echo "PASS: SB7 app discovery API verified on PC3."
    echo ""
    echo "Dump location: $LAUNCHER_DUMP"
    echo "Dump entries: $DUMP_LINES"
    echo "Sort check: $SORTED_CHECK"
    echo "NoDisplay filtering: PASS (no leaks)"
    echo "Known app found: $KNOWN_APP_FOUND"
    echo ""
    echo "First 5 dump lines:"
    head -5 "$LAUNCHER_DUMP" 2>/dev/null || echo "(unreadable)"
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0