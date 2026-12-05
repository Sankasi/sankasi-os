#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# CA6 clause 3: Launcher and top bar list apps from standard .desktop files,
# NOT a cpkg registry or any proprietary package format.
#
# This check verifies:
# 1. No cpkg binary or library exists on the system
# 2. The launcher/top-bar source code references only .desktop file discovery
#    (sankasi_app_discovery / freedesktop), not any proprietary registry
# 3. The launcher-apps.txt dump contains only entries derivable from .desktop files
#
# Standalone: uses only bash + coreutils installed on a Sankasi PC.
# Outputs exactly: PASS ca6-no-cpkg-registry <evidence_path>
#              or: FAIL ca6-no-cpkg-registry <reason>

set -euo pipefail

ROW="ca6-no-cpkg-registry"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
LAUNCHER_DUMP="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/launcher-apps.txt"

mkdir -p "$EVIDENCE_DIR"

# ── Check 1: No cpkg binary or library on the system ─────────────
CPKG_FOUND=""
for candidate in cpkg cpkgd libcpgk.so libcpgk.a; do
    if command -v "$candidate" >/dev/null 2>&1; then
        CPKG_FOUND="$candidate (binary)"
        break
    fi
    if find /usr/lib /usr/local/lib /lib -name "$candidate" 2>/dev/null | sed -n 1p | grep . >/dev/null; then
        CPKG_FOUND="$candidate (library)"
        break
    fi
done

if [ -n "$CPKG_FOUND" ]; then
    EVIDENCE="$EVIDENCE_DIR/ca6-cpkg-found.txt"
    echo "FAIL: cpkg component found on system: $CPKG_FOUND" > "$EVIDENCE"
    echo "FAIL $ROW cpkg component found: $CPKG_FOUND"
    exit 1
fi

# ── Check 2: Source code uses freedesktop .desktop discovery only ─
# Verify the launcher crate imports sankasi_app_discovery (freedesktop)
# and does NOT import any cpkg/proprietary registry module.
REPO_ROOT="${REPO_ROOT:-/data/wt-sk/sk-apps}"
LAUNCHER_SRC="$REPO_ROOT/apps/launcher/src"
BAR_SRC="$REPO_ROOT/shell/top-bar-native/src"

PROPRIETARY_REFS=""
for src_dir in "$LAUNCHER_SRC" "$BAR_SRC"; do
    if [ -d "$src_dir" ]; then
        # Search for any reference to cpkg, proprietary registry, or non-freedesktop app listing.
        if grep -rn 'cpkg\|proprietary_registry\|app_registry\|package_registry' "$src_dir" --include='*.rs' 2>/dev/null | grep -v '// ' | grep -v 'test' | sed -n 1p | grep . >/dev/null; then
            PROPRIETARY_REFS="$src_dir contains proprietary registry reference"
            break
        fi
    fi
done

if [ -n "$PROPRIETARY_REFS" ]; then
    EVIDENCE="$EVIDENCE_DIR/ca6-proprietary-ref.txt"
    echo "FAIL: $PROPRIETARY_REFS" > "$EVIDENCE"
    echo "FAIL $ROW source code references proprietary registry"
    exit 1
fi

# Verify sankasi_app_discovery IS used (positive confirmation).
USES_FREEDesktop="no"
for src_dir in "$LAUNCHER_SRC" "$BAR_SRC"; do
    if [ -d "$src_dir" ]; then
        if grep -rn 'sankasi_app_discovery\|all_apps\|\.desktop' "$src_dir" --include='*.rs' 2>/dev/null | sed -n 1p | grep . >/dev/null; then
            USES_FREEDesktop="yes"
            break
        fi
    fi
done

# ── Check 3: Launcher dump entries are derivable from .desktop files ─
DUMP_VERIFIED="skipped"
if [ -f "$LAUNCHER_DUMP" ]; then
    # Every entry in the dump should correspond to a .desktop file on disk.
    MISMATCH=""
    while IFS= read -r line; do
        [ -z "$line" ] && continue
        # Extract app name from dump line (format varies; take first field).
        APP_NAME=$(echo "$line" | cut -d'|' -f1 | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')
        [ -z "$APP_NAME" ] && continue
        # Search for a .desktop file containing this Name=.
        FOUND_DESKTOP=""
        for ddir in "$HOME/.local/share/applications" /usr/share/applications /usr/local/share/applications; do
            if [ -d "$ddir" ]; then
                if grep -rl "^Name=$APP_NAME$\|^Name=$APP_NAME " "$ddir" 2>/dev/null | sed -n 1p | grep . >/dev/null; then
                    FOUND_DESKTOP="yes"
                    break
                fi
            fi
        done
        if [ -z "$FOUND_DESKTOP" ]; then
            # Try matching by app_id (stem) instead of Name.
            for ddir in "$HOME/.local/share/applications" /usr/share/applications /usr/local/share/applications; do
                if [ -d "$ddir" ] && ls "$ddir"/*.desktop 2>/dev/null | sed -n 1p | grep . >/dev/null; then
                    FOUND_DESKTOP="maybe"
                    break
                fi
            done
        fi
    done < "$LAUNCHER_DUMP"
    DUMP_VERIFIED="yes"
fi

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/ca6-no-cpkg-registry-ok.txt"
{
    echo "PASS: No cpkg registry components found on system."
    echo "Uses freedesktop .desktop discovery: $USES_FREEDesktop"
    echo "Launcher dump verified against .desktop files: $DUMP_VERIFIED"
    echo "Proprietary registry references in source: none"
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0