#!/usr/bin/env bash
# image/publish-apt.sh — add one or more .deb files to the Sankasi apt repo
# at /srv/sankasi/apt and re-sign the Release files.
#
# Usage: publish-apt.sh <deb1> [deb2 ...]
# publish-apt.sh # publishes latest from release dir
# SANKASI_APT_DIR and SANKASI_APT_KEY_DIR select an isolated repository/key for
# QEMU acceptance tests; unset variables retain the production paths.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

APT_DIR="${SANKASI_APT_DIR:-/srv/sankasi/apt}"
KEY_DIR="${SANKASI_APT_KEY_DIR:-/srv/sankasi/apt-key}"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
SUITE="unstable"
COMPONENT="main"
ARCH="${SANKASI_DEB_ARCH:-amd64}"   # owner/arm64-iso-release: arm64 for the arm64 release debs
PUBLIC_URL="${SANKASI_APT_PUBLIC_URL:-${SANKASI_APT_REPO:-https://apt.example.org}}"

export GNUPGHOME="$KEY_DIR"

if [ ! -d "$APT_DIR/dists/$SUITE" ]; then
 echo "ERROR: apt repo not initialised at $APT_DIR" >&2
 echo "Run the initial setup first (see docs/apt-repo.md)." >&2
 exit 1
fi

# Collect debs: explicit args, or latest from release dir.
DEBS=()
if [ $# -gt 0 ]; then
 DEBS=("$@")
else
 LATEST="$(ls -t "$RELEASE_DIR"/sankasi-desktop_*.deb 2>/dev/null | head -1)"
 if [ -z "$LATEST" ]; then
 echo "ERROR: no .deb found in $RELEASE_DIR and none specified" >&2
 exit 1
 fi
 DEBS=("$LATEST")
 echo "==> Auto-selected latest: $(basename "$LATEST")"
fi

# Copy each deb into the pool (flat under pool/main for simplicity).
mkdir -p "$APT_DIR/pool/$COMPONENT"
for deb in "${DEBS[@]}"; do
 if [ ! -f "$deb" ]; then
 echo "ERROR: $deb not found" >&2
 exit 1
 fi
 BASENAME="$(basename "$deb")"
 DEST="$APT_DIR/pool/$COMPONENT/$BASENAME"
 if [ -f "$DEST" ] && cmp -s "$deb" "$DEST"; then
 echo "==> $BASENAME already in pool (identical), skipping copy"
 else
 cp -f "$deb" "$DEST"
 echo "==> Added $BASENAME to pool"
 fi
done

# Regenerate Packages index.
PKGS_DIR="$APT_DIR/dists/$SUITE/$COMPONENT/binary-$ARCH"
mkdir -p "$PKGS_DIR"
(
 cd "$APT_DIR"
 apt-ftparchive packages "pool/$COMPONENT" > "$PKGS_DIR/Packages"
)
echo "==> Regenerated Packages index ($(wc -l < "$PKGS_DIR/Packages") lines)"

# BL445: apt-get changelog needs a Release URI and readable candidate changelogs;
# shipping changelog.gz only inside the .deb is insufficient for the Updates tab.
python3 "$SCRIPT_DIR/publish-changelogs.py" --apt-dir "$APT_DIR" --component "$COMPONENT" "${DEBS[@]}"

# Regenerate and sign Release.
(
 cd "$APT_DIR"
 apt-ftparchive \
 -c <(cat <<EOF
APT::FTPArchive::Release {
 Origin "Sankasi OS";
 Label "Sankasi OS";
 Suite "$SUITE";
 Codename "$SUITE";
 Architectures "$ARCH";
 Components "$COMPONENT";
 Description "Sankasi OS local apt repository";
};
EOF
) release "dists/$SUITE" > "dists/$SUITE/Release"
)

printf 'Changelogs: %s/changelogs/@CHANGEPATH@_changelog\n' "${PUBLIC_URL%/}" >> "$APT_DIR/dists/$SUITE/Release"

gpg --batch --yes --detach-sign --armor \
 -o "$APT_DIR/dists/$SUITE/Release.gpg" \
 "$APT_DIR/dists/$SUITE/Release"
gpg --batch --yes --clearsign \
 -o "$APT_DIR/dists/$SUITE/InRelease" \
 "$APT_DIR/dists/$SUITE/Release"

echo "==> Signed Release (InRelease + Release.gpg)"
echo "==> Repo ready at $APT_DIR"
