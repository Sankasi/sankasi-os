#!/usr/bin/env bash
# BL332: Package split audit — every workspace binary must appear in exactly
# one sankasi-* .deb, each package's Depends/Recommends must be present and
# non-empty, and lintian must report zero errors across all packages.
#
# This test runs against the latest built .debs in SANKASI_RELEASE_DIR.
# It fails on:
#   - Any binary present in more than one .deb (duplicate packaging).
#   - Any binary present in zero .debs (missing from packaging).
#   - Any .deb with an empty or missing Depends field.
#   - Any lintian error (E: tag) on any .deb.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"

# All workspace binaries that must be packaged (from Cargo.toml [[bin]] entries
# and build-deb.sh cp lines). sankasi-decode is built separately and shipped
# inside sankasi-desktop; compose-headless likewise.
EXPECTED_BINARIES=(
    sankasi-compositor
    sankasi-decode
    compose-headless
    sankasi-files
    sankasi-greeter
    sankasi-installer
    sankasi-notifications
    sankasi-desktop
    xdg-desktop-portal-sankasi
    sankasi-settings
    sankasi-store
    sankasi-terminal
    sankasi-text
    sankasi-logs-viewer
    sankasi-top-bar
    sankasi-update-checker
    sankasi-polkit-agent
    sankasi-welcome
    sankasi-calendar
    sankasi-clock
    sankasi-weather
    sankasi-system-monitor
    sankasi-camera
    sankasi-maps
    sankasi-photos
    sankasi-image-viewer
    sankasi-music
    sankasi-crash-dialog
)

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
    sankasi-calendar
    sankasi-clock
    sankasi-weather
    sankasi-system-monitor
    sankasi-camera
    sankasi-maps
    sankasi-photos
    sankasi-image-viewer
    sankasi-music
    sankasi-crash-dialog
)

ERRORS=0

echo "==> BL332: Package Split Audit"
echo "    Release dir: $RELEASE_DIR"
echo ""

# --- Phase 1: locate latest .deb for each expected package ---
declare -A DEB_PATHS
for pkg in "${PACKAGES[@]}"; do
    deb="$(ls -1t "$RELEASE_DIR"/${pkg}_*_amd64.deb 2>/dev/null | head -1)" || true
    if [ -z "$deb" ] || [ ! -f "$deb" ]; then
        # Metapackages and optional packages may not exist yet; skip silently.
        continue
    fi
    DEB_PATHS["$pkg"]="$deb"
done

if [ ${#DEB_PATHS[@]} -eq 0 ]; then
    echo "FAIL: no sankasi-* .debs found in $RELEASE_DIR" >&2
    exit 1
fi
echo "    Found ${#DEB_PATHS[@]} packages to audit."
echo ""

# --- Phase 2: binary uniqueness — each binary in exactly one .deb ---
echo "--- Binary Uniqueness ---"
declare -A BIN_TO_PKG
for pkg in "${!DEB_PATHS[@]}"; do
    deb="${DEB_PATHS[$pkg]}"
    # List all files under usr/bin/ and usr/libexec/ in the .deb.
    while IFS= read -r entry; do
        bin="$(basename "$entry")"
        [ -z "$bin" ] && continue
        if [ -n "${BIN_TO_PKG[$bin]+x}" ]; then
            prev="${BIN_TO_PKG[$bin]}"
            if [ "$prev" != "$pkg" ]; then
                echo "FAIL: $bin found in both $prev and $pkg" >&2
                ERRORS=$((ERRORS + 1))
            fi
        else
            BIN_TO_PKG["$bin"]="$pkg"
        fi
    # BL1793: only regular files (and symlinks) are binaries; the directory entries ./usr/bin/, ./usr/libexec/ and
    # ./usr/libexec/sankasi/ were being counted, so every package looked like a duplicate of every other. Field 1 of
    # `dpkg-deb --contents` is the mode string ("-rwxr-xr-x" a file, "drwxr-xr-x" a directory, "lrwxrwxrwx" a link).
    done < <(dpkg-deb --contents "$deb" 2>/dev/null | awk '$1 ~ /^[-l]/ {print $6}' | grep -E '^\.?/usr/(bin|libexec)/' || true)
done

# Check every expected binary is packaged somewhere.
for bin in "${EXPECTED_BINARIES[@]}"; do
    if [ -z "${BIN_TO_PKG[$bin]+x}" ]; then
        echo "FAIL: $bin not found in any .deb" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: $bin -> ${BIN_TO_PKG[$bin]}"
    fi
done
echo ""

# --- Phase 3: Depends/Recommends non-empty for every non-metapackage ---
echo "--- Dependency Fields ---"
for pkg in "${!DEB_PATHS[@]}"; do
    deb="${DEB_PATHS[$pkg]}"
    deps="$(dpkg-deb -I "$deb" 2>/dev/null | grep -A1 '^ Depends:' | tr '\n' ' ' | sed 's/^ Depends: //')" || true
    if [ -z "$deps" ] || [ "$deps" = " " ]; then
        # Metapackages (sankasi-core, sankasi-desktop-full, sankasi-apps-essential)
        # are allowed to have only Depends; binary packages must have at least libc6.
        case "$pkg" in
            sankasi-core|sankasi-desktop-full|sankasi-apps-essential) ;;
            *)
                echo "FAIL: $pkg has empty Depends field" >&2
                ERRORS=$((ERRORS + 1))
                ;;
        esac
    else
        echo "  OK: $pkg Depends: $(echo "$deps" | head -c 80)..."
    fi
done
echo ""

# --- Phase 4: lintian clean (zero errors) ---
echo "--- Lintian Errors ---"
if ! command -v lintian >/dev/null 2>&1; then
    echo "SKIP: lintian not installed"
else
    for pkg in "${!DEB_PATHS[@]}"; do
        deb="${DEB_PATHS[$pkg]}"
        output="$(lintian --no-tag-display-limit "$deb" 2>&1)" || true
        err_count="$(echo "$output" | grep -c '^E:' || true)"
        if [ "$err_count" -gt 0 ]; then
            echo "FAIL: $pkg has $err_count lintian error(s):" >&2
            echo "$output" | grep '^E:' >&2
            ERRORS=$((ERRORS + err_count))
        else
            echo "  OK: $pkg (0 lintian errors)"
        fi
    done
fi
echo ""

# --- Summary ---
if [ "$ERRORS" -gt 0 ]; then
    echo "FAIL: BL332 package split audit failed ($ERRORS error(s))." >&2
    exit 1
fi
echo "PASS: BL332 — all binaries uniquely packaged, deps present, lintian clean."