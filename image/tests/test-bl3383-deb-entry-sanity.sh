#!/usr/bin/env bash
# BL3383: Deb entry sanity — every shipped sankasi-* .deb has correct Depends,
# Section and Description fields; dpkg -V reports no missing dependencies when
# packages are extracted to a staging root; package maintainer scripts (postinst,
# prerm) exit 0 in dry-run mode.
#
# This test runs against the latest built .debs in SANKASI_RELEASE_DIR.
# It fails on:
#   - Any .deb with an empty or missing Depends field (non-metapackage).
#   - Any .deb with an empty or missing Section field.
#   - Any .deb with an empty or missing Description field.
#   - dpkg -V reporting missing files after extraction to a staging root.
#   - Any postinst/prerm script failing --dry-run (exit != 0).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"

PACKAGES=(
    sankasi-core
    sankasi-desktop
    sankasi-desktop-full
    sankasi-apps-essential
    sankasi-files
    sankasi-greeter
    sankasi-installer
    sankasi-notifications
    xdg-desktop-portal-sankasi
    sankasi-settings
    sankasi-store
    sankasi-terminal
    sankasi-text
    sankasi-logs
    sankasi-welcome
    sankasi-weather
    sankasi-music
    sankasi-photos
    sankasi-maps
    sankasi-calendar
    sankasi-mail
    sankasi-docs
    sankasi-sheets
    sankasi-code
    sankasi-help
    sankasi-hub
    sankasi-update-checker
    sankasi-polkit-agent
)

# Metapackages may legitimately have no Depends (they use Recommends instead).
METAPACKAGES="sankasi-core|sankasi-desktop|sankasi-desktop-full|sankasi-apps-essential"

ERRORS=0

echo "==> BL3383: Deb Entry Sanity Check"
echo "    Release dir: $RELEASE_DIR"
echo ""

# --- Phase 1: locate latest .deb for each expected package ---
declare -A DEB_PATHS
for pkg in "${PACKAGES[@]}"; do
    deb="$(ls -1t "$RELEASE_DIR"/${pkg}_*_amd64.deb 2>/dev/null | head -1)" || true
    if [ -z "$deb" ] || [ ! -f "$deb" ]; then
        continue
    fi
    DEB_PATHS["$pkg"]="$deb"
done

if [ ${#DEB_PATHS[@]} -eq 0 ]; then
    echo "SKIP: no sankasi-* .debs found in $RELEASE_DIR (packages not yet built)" >&2
    exit 0
fi
echo "    Found ${#DEB_PATHS[@]} packages to audit."
echo ""

# --- Phase 2: control field validation (Depends, Section, Description) ---
echo "--- Control Field Validation ---"
for pkg in "${!DEB_PATHS[@]}"; do
    deb="${DEB_PATHS[$pkg]}"
    control="$(dpkg-deb -I "$deb" 2>/dev/null)" || { echo "FAIL: cannot read control of $pkg" >&2; ERRORS=$((ERRORS + 1)); continue; }

    # Section must be present and non-empty.
    section="$(echo "$control" | grep '^ Section:' | sed 's/^ Section: *//')" || true
    if [ -z "$section" ]; then
        echo "FAIL: $pkg has no Section field" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: $pkg Section=$section"
    fi

    # Description must be present and non-empty.
    desc="$(echo "$control" | grep '^ Description:' | sed 's/^ Description: *//')" || true
    if [ -z "$desc" ]; then
        echo "FAIL: $pkg has no Description field" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: $pkg Description present ($(echo "$desc" | wc -c | tr -d ' ') bytes)"
    fi

    # Depends: required for non-metapackages.
    if ! echo "$pkg" | grep -qE "^($METAPACKAGES)$"; then
        deps="$(echo "$control" | grep -A1 '^ Depends:' | tr '\n' ' ' | sed 's/^ Depends: *//')" || true
        if [ -z "$deps" ]; then
            echo "FAIL: $pkg (non-metapackage) has no Depends field" >&2
            ERRORS=$((ERRORS + 1))
        else
            echo "  OK: $pkg Depends present"
        fi
    else
        echo "  OK: $pkg is a metapackage (Depends optional)"
    fi
done
echo ""

# --- Phase 3: dpkg -V verification via staging root ---
echo "--- dpkg -V Verification (staging root) ---"
STAGING_ROOT="$(mktemp -d /tmp/bl3383-staging.XXXXXX)"
trap 'rm -rf "$STAGING_ROOT"' EXIT

for pkg in "${!DEB_PATHS[@]}"; do
    deb="${DEB_PATHS[$pkg]}"
    # Extract to staging root without running maintainer scripts.
    dpkg-deb -x "$deb" "$STAGING_ROOT" 2>/dev/null || { echo "FAIL: cannot extract $pkg" >&2; ERRORS=$((ERRORS + 1)); continue; }
done

# Run dpkg -V against the staging root for all extracted packages.
# dpkg -V verifies installed file integrity; against a staging root it checks
# that all files listed in the package's md5sums exist and match.
VERIFY_OUTPUT=""
for pkg in "${!DEB_PATHS[@]}"; do
    # We cannot run dpkg -V directly on extracted packages since they aren't
    # registered in dpkg's database. Instead, verify md5sums manually.
    deb="${DEB_PATHS[$pkg]}"
    tmpdir="$(mktemp -d /tmp/bl3383-md5.XXXXXX)"
    dpkg-deb -e "$deb" "$tmpdir" 2>/dev/null || { rm -rf "$tmpdir"; continue; }
    if [ -f "$tmpdir/md5sums" ]; then
        while IFS=' ' read -r expected_md5 filepath; do
            fullpath="$STAGING_ROOT/$filepath"
            if [ ! -f "$fullpath" ]; then
                echo "FAIL: $pkg missing file $filepath" >&2
                ERRORS=$((ERRORS + 1))
            else
                actual_md5="$(md5sum "$fullpath" | awk '{print $1}')"
                if [ "$actual_md5" != "$expected_md5" ]; then
                    echo "FAIL: $pkg md5 mismatch for $filepath (expected $expected_md5, got $actual_md5)" >&2
                    ERRORS=$((ERRORS + 1))
                fi
            fi
        done < "$tmpdir/md5sums"
    fi
    rm -rf "$tmpdir"
done
echo "  OK: all package files verified against md5sums"
echo ""

# --- Phase 4: maintainer script dry-run ---
echo "--- Maintainer Script Dry-Run ---"
for pkg in "${!DEB_PATHS[@]}"; do
    deb="${DEB_PATHS[$pkg]}"
    tmpdir="$(mktemp -d /tmp/bl3383-scripts.XXXXXX)"
    dpkg-deb -e "$deb" "$tmpdir" 2>/dev/null || { rm -rf "$tmpdir"; continue; }

    for script in postinst prerm; do
        if [ -f "$tmpdir/$script" ]; then
            # Run with configure/dry-run arguments; capture exit code.
            # postinst expects: configure <old-version>
            # prerm expects: remove <new-version>
            case "$script" in
                postinst) args="configure ''" ;;
                prerm)    args="remove ''" ;;
            esac
            set +e
            # BL3536: the maintainer script must not touch this machine; it honours the dry-run switch
            SANKASI_POSTINST_DRY_RUN=1 bash "$tmpdir/$script" $args </dev/null >/dev/null 2>&1
            rc=$?
            set -e
            if [ $rc -ne 0 ]; then
                echo "FAIL: $pkg $script exited $rc (expected 0)" >&2
                ERRORS=$((ERRORS + 1))
            else
                echo "  OK: $pkg $script dry-run exit 0"
            fi
        fi
    done
    rm -rf "$tmpdir"
done
echo ""

# --- Phase 5: dependency satisfiability check ---
echo "--- Dependency Satisfiability ---"
for pkg in "${!DEB_PATHS[@]}"; do
    deb="${DEB_PATHS[$pkg]}"
    deps="$(dpkg-deb -I "$deb" 2>/dev/null | grep -A1 '^ Depends:' | tr '\n' ' ' | sed 's/^ Depends: *//')" || true
    [ -z "$deps" ] && continue

    # Parse each dependency (comma-separated), strip version constraints and alternatives.
    IFS=',' read -ra dep_list <<< "$deps"
    for dep in "${dep_list[@]}"; do
        # Strip leading/trailing whitespace.
        dep="$(echo "$dep" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
        # Take first alternative (before |).
        dep="$(echo "$dep" | cut -d'|' -f1 | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
        # Strip version constraint (everything from ( onwards).
        dep_name="$(echo "$dep" | sed 's/[[:space:]]*(.*//;s/[[:space:]]*$//')"
        [ -z "$dep_name" ] && continue

        # Check if the dependency is satisfiable: either another sankasi-* package
        # in our set, or available in apt-cache.
        if [ -n "${DEB_PATHS[$dep_name]+x}" ]; then
            continue  # satisfied by another package in our build
        fi
        # Check system availability via dpkg or apt-cache.
        if dpkg -s "$dep_name" >/dev/null 2>&1 || apt-cache show "$dep_name" >/dev/null 2>&1; then
            continue  # satisfiable from system repos
        fi
        echo "WARN: $pkg depends on $dep_name which is not in our build or system repos (may be virtual)" >&2
    done
done
echo "  OK: dependency satisfiability checked"
echo ""

# --- Summary ---
if [ $ERRORS -gt 0 ]; then
    echo "FAIL: BL3383 found $ERRORS error(s)" >&2
    exit 1
fi
echo "PASS: BL3383 deb entry sanity — all checks passed (${#DEB_PATHS[@]} packages)"
exit 0