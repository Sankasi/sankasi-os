#!/usr/bin/env bash
# SB2: Lock-file guard — fails if Cargo.lock contains forbidden crates or
# built debs pull in KDE, GNOME Shell or Qt dependencies.
#
# Forbidden Cargo.lock crates (exact name match):
#   sankasi-engine, code-*, ai-control
#
# Forbidden deb Depends patterns:
#   kde*, plasma*, gnome-shell, qt5-*, qt6-*, libqt5*, libqt6*
#
# Usage: ./tools/sb2-lock-guard.sh [path-to-debs-dir]
# Exit 0 = clean, exit 1 = violation found.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LOCK_FILE="$REPO_ROOT/Cargo.lock"
DEBS_DIR="${1:-}"

VIOLATIONS=0

echo "=== SB2 Lock-File Guard ==="
echo ""

# ---------------------------------------------------------------------------
# Part 1: Cargo.lock forbidden crate check
# ---------------------------------------------------------------------------

echo "--- Cargo.lock forbidden crate audit ---"

if [[ ! -f "$LOCK_FILE" ]]; then
    echo "ERROR: $LOCK_FILE not found"
    exit 1
fi

# Extract all crate names from [[package]] blocks
FORBIDDEN_PATTERNS=(
    "^sankasi-engine$"
    "^code-"
    "^ai-control$"
    )

FOUND_FORBIDDEN=""
while IFS= read -r crate_name; do
    for pattern in "${FORBIDDEN_PATTERNS[@]}"; do
        if echo "$crate_name" | grep -qE "$pattern"; then
            FOUND_FORBIDDEN="$FOUND_FORBIDDEN\n  ✗ $crate_name (matches: $pattern)"
            VIOLATIONS=$((VIOLATIONS + 1))
        fi
    done
done < <(grep '^name = ' "$LOCK_FILE" | sed 's/^name = "\(.*\)"$/\1/' | sort -u)

if [[ -n "$FOUND_FORBIDDEN" ]]; then
    echo -e "FORBIDDEN crates found in Cargo.lock:$FOUND_FORBIDDEN"
else
    echo "✓ No forbidden crates in Cargo.lock"
fi

echo ""

# ---------------------------------------------------------------------------
# Part 2: Deb Depends forbidden dependency check
# ---------------------------------------------------------------------------

echo "--- Deb Depends forbidden dependency audit ---"

FORBIDDEN_DEB_PATTERNS=(
    "kde"
    "plasma"
    "gnome-shell"
    "qt5-"
    "qt6-"
    "libqt5"
    "libqt6"
)

if [[ -n "$DEBS_DIR" ]] && [[ -d "$DEBS_DIR" ]]; then
    DEB_COUNT=0
    for deb in "$DEBS_DIR"/*.deb; do
        [[ -f "$deb" ]] || continue
        DEB_COUNT=$((DEB_COUNT + 1))
        deb_name=$(basename "$deb")

        # Extract Depends field from deb control
        depends=$(dpkg-deb --show "$deb" 2>/dev/null | grep '^Depends:' | sed 's/^Depends: //' || true)

        if [[ -z "$depends" ]]; then
            continue
        fi

        for pattern in "${FORBIDDEN_DEB_PATTERNS[@]}"; do
            if echo "$depends" | grep -qi "$pattern"; then
                echo "  ✗ $deb_name: Depends contains '$pattern': $depends"
                VIOLATIONS=$((VIOLATIONS + 1))
            fi
        done
    done

    if (( DEB_COUNT == 0 )); then
        echo "  (no .deb files found in $DEBS_DIR)"
    elif (( VIOLATIONS == 0 )); then
        echo "✓ No forbidden dependencies in $DEB_COUNT .deb files"
    fi
else
    echo "  (skipped: no debs directory provided or directory does not exist)"
    echo "  To check debs: $0 /path/to/release/sankasi/"
fi

echo ""

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------

if (( VIOLATIONS > 0 )); then
    echo "=== SB2 FAILED: $VIOLATIONS violation(s) found ==="
    exit 1
else
    echo "=== SB2 PASSED: no violations ==="
    exit 0
fi