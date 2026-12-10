#!/usr/bin/env bash
# image/build-all.sh — single entry point for building all Sankasi OS artifacts.
#
# Builds all sankasi-* .deb packages, publishes them to the apt repo,
# and optionally builds the live USB image. Designed to work from a clean
# checkout (CI) or a developer workspace.
#
# Usage:
#   ./image/build-all.sh              # build debs + publish apt repo
#   ./image/build-all.sh --live       # also build live USB image (needs root)
#   ./image/build-all.sh --debs-only  # skip apt publish (CI without repo keys)
#
# Environment variables (all optional):
#   SANKASI_RELEASE_DIR   — output directory for .deb files
#   CARGO_TARGET_DIR      — cargo build target directory
#   SANKASI_APT_REPO      — apt repo URL baked into sources.list
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE_DIR="$REPO_ROOT/image"

BUILD_LIVE=false
DEBS_ONLY=false

while [[ $# -gt 0 ]]; do
 case "$1" in
 --live) BUILD_LIVE=true; shift ;;
 --debs-only) DEBS_ONLY=true; shift ;;
 *) echo "Unknown option: $1"; exit 1 ;;
 esac
done

echo "==> Sankasi OS build-all"
echo " Repo root: ${REPO_ROOT}"
echo " Build live image: ${BUILD_LIVE}"
echo " Debs only (skip apt publish): ${DEBS_ONLY}"

# --- Step 1: Build all .deb packages ---
echo ""
echo "=== Step 1/3: Building .deb packages ==="
"$IMAGE_DIR/build-deb.sh"

# --- Step 2: Publish to apt repo (unless --debs-only) ---
if [ "$DEBS_ONLY" = false ]; then
 echo ""
 echo "=== Step 2/3: Publishing to apt repo ==="
 if [ -x "$IMAGE_DIR/publish-apt.sh" ]; then
 RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
 # Collect all built debs: sankasi-* packages plus xdg-desktop-portal-sankasi
 # (which doesn't match the sankasi-* glob). Mirrors build-deb.sh line ~1961.
 PUBLISH_DEBS=()
 for f in "$RELEASE_DIR"/sankasi-*_*.deb "$RELEASE_DIR"/xdg-desktop-portal-sankasi_*.deb; do
 [ -f "$f" ] && PUBLISH_DEBS+=("$f")
 done
 if [ ${#PUBLISH_DEBS[@]} -gt 0 ]; then
 "$IMAGE_DIR/publish-apt.sh" "${PUBLISH_DEBS[@]}"
 else
 echo " WARNING: No .deb files found in $RELEASE_DIR; skipping apt publish"
 fi
 else
 echo " WARNING: publish-apt.sh not found or not executable; skipping apt publish"
 fi
else
 echo ""
 echo "=== Step 2/3: Skipped (--debs-only) ==="
fi

# --- Step 3: Build live image (optional, needs root) ---
if [ "$BUILD_LIVE" = true ]; then
 echo ""
 echo "=== Step 3/3: Building live USB image ==="
 if [ "$(id -u)" -ne 0 ]; then
 echo " ERROR: --live requires root (mmdebstrap, losetup, mount)" >&2
 exit 1
 fi
 "$IMAGE_DIR/build-live.sh"
else
 echo ""
 echo "=== Step 3/3: Skipped (use --live to build live USB image) ==="
fi

echo ""
echo "==> build-all complete"