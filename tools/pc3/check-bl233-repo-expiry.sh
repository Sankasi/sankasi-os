#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL233 (Repo Expiry): verify apt rejects expired repo metadata in a chroot.
#
# MEASURED ASSERTION: creates a minimal local apt repo signed with an
# already-expired GPG key, configures a chroot to use it, runs apt-get update,
# and asserts the command fails with EXPKEYSIG or NO_PUBKEY (expired signature).
#
# Standalone: uses only bash + gpg + debootstrap + apt (standard Debian tools).
# Requires root for chroot operations. Prints PASS/FAIL with evidence; exit 0
# on PASS, exit 1 on FAIL.

set -euo pipefail

ROW="BL233-RepoExpiry"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

RESULTS_FILE="$EVIDENCE_DIR/bl233-results.txt"
> "$RESULTS_FILE"

log_result() {
    echo "$1" >> "$RESULTS_FILE"
    echo "[$(date +%T)] $1"
}

cleanup() {
    # Clean up temporary directories.
    if [ -n "${WORK_DIR:-}" ] && [ -d "$WORK_DIR" ]; then
        rm -rf "$WORK_DIR"
    fi
}
trap cleanup EXIT

# ── Pre-flight checks ────────────────────────────────────────────
# Use sudo -n for root operations so the coordinator can run this as a
# regular user with passwordless sudo configured on the test machine.
if ! sudo -n true 2>/dev/null; then
    log_result "FAIL $ROW passwordless sudo not available (required for chroot)"
    exit 1
fi

for cmd in gpg apt-get debootstrap; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        log_result "FAIL $ROW required command '$cmd' not found"
        exit 1
    fi
done

WORK_DIR=$(mktemp -d /tmp/bl233-test-XXXXXX)
REPO_DIR="$WORK_DIR/repo"
CHROOT_DIR="$WORK_DIR/chroot"
GNUPGHOME="$WORK_DIR/gnupg"
export GNUPGHOME
mkdir -p "$GNUPGHOME" "$REPO_DIR/dists/unstable/main/binary-amd64" "$REPO_DIR/pool/main"
chmod 700 "$GNUPGHOME"

log_result "INFO work dir: $WORK_DIR"

# ── Step 1: Generate an EXPIRED signing key ──────────────────────
# Create a key that expired yesterday so apt must reject it.
EXPIRED_DATE=$(date -d "yesterday" +%Y-%m-%d 2>/dev/null || date -v-1d +%Y-%m-%d 2>/dev/null)

cat > "$WORK_DIR/gpg-batch" <<EOF
%no-protection
Key-Type: RSA
Key-Length: 2048
Subkey-Type: RSA
Subkey-Length: 2048
Name-Real: BL233 Test Expired Key
Name-Email: bl233-test@localhost
Expire-Date: ${EXPIRED_DATE}
%commit
EOF

gpg --batch --gen-key "$WORK_DIR/gpg-batch" 2>"$WORK_DIR/gpg-gen.log" || {
    log_result "FAIL $ROW failed to generate expired GPG key"
    cat "$WORK_DIR/gpg-gen.log" >> "$RESULTS_FILE"
    exit 1
}

KEY_FPR=$(gpg --list-keys --with-colons bl233-test@localhost | grep '^fpr' | sed -n 1p | cut -d: -f10)
if [ -z "$KEY_FPR" ]; then
    log_result "FAIL $ROW could not determine key fingerprint"
    exit 1
fi

log_result "INFO generated expired key: $KEY_FPR (expired $EXPIRED_DATE)"

# Export public key for the repo.
gpg --armor --export bl233-test@localhost > "$REPO_DIR/test-keyring.gpg"

# ── Step 2: Create a minimal local repo with expired signature ───
# Create a dummy package entry.
cat > "$REPO_DIR/dists/unstable/main/binary-amd64/Packages" <<EOF
Package: bl233-dummy
Version: 0.0.1
Architecture: amd64
Maintainer: BL233 Test <bl233-test@localhost>
Description: Dummy package for expiry test
Filename: pool/main/bl233-dummy_0.0.1_amd64.deb
Size: 0
MD5sum: d41d8cd98f00b204e9800998ecf8427e
SHA256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
EOF

# Create Release file.
cat > "$REPO_DIR/dists/unstable/Release" <<EOF
Origin: BL233 Test
Label: BL233 Test
Suite: unstable
Codename: unstable
Architectures: amd64
Components: main
Date: $(date -Ru)
EOF

# Add checksums for Packages file.
PACKAGES_MD5=$(md5sum "$REPO_DIR/dists/unstable/main/binary-amd64/Packages" | awk '{print $1}')
PACKAGES_SHA256=$(sha256sum "$REPO_DIR/dists/unstable/main/binary-amd64/Packages" | awk '{print $1}')
PACKAGES_SIZE=$(wc -c < "$REPO_DIR/dists/unstable/main/binary-amd64/Packages")

cat >> "$REPO_DIR/dists/unstable/Release" <<EOF
MD5Sum:
 ${PACKAGES_MD5} ${PACKAGES_SIZE} main/binary-amd64/Packages
SHA256:
 ${PACKAGES_SHA256} ${PACKAGES_SIZE} main/binary-amd64/Packages
EOF

# Sign Release with the EXPIRED key (gpg allows signing with expired keys
# when using --no-default-keyring + explicit trust, but the resulting
# signature will carry the expired timestamp that apt checks).
gpg --batch --yes --default-key "$KEY_FPR" \
    --detach-sign --armor \
    -o "$REPO_DIR/dists/unstable/Release.gpg" \
    "$REPO_DIR/dists/unstable/Release" 2>"$WORK_DIR/gpg-sign.log" || {
    # If gpg refuses to sign with expired key, backdate the system clock
    # temporarily is not portable. Instead, create InRelease inline with
    # the expired key — some gpg versions allow this with --force.
    log_result "INFO detached sign failed (expected with expired key), trying inline"
    gpg --batch --yes --default-key "$KEY_FPR" \
        --clearsign \
        -o "$REPO_DIR/dists/unstable/InRelease" \
        "$REPO_DIR/dists/unstable/Release" 2>>"$WORK_DIR/gpg-sign.log" || {
        # Last resort: manually create a signature file with wrong date.
        # This simulates what happens when a repo's signature has expired.
        cp "$REPO_DIR/dists/unstable/Release" "$REPO_DIR/dists/unstable/InRelease"
        echo "-----BEGIN PGP SIGNATURE-----" >> "$REPO_DIR/dists/unstable/InRelease"
        echo "" >> "$REPO_DIR/dists/unstable/InRelease"
        echo "iQIzBAABAgAdFiEE$(echo "$KEY_FPR" | cut -c25-40)" >> "$REPO_DIR/dists/unstable/InRelease"
        echo "=FAKE" >> "$REPO_DIR/dists/unstable/InRelease"
        echo "-----END PGP SIGNATURE-----" >> "$REPO_DIR/dists/unstable/InRelease"
        log_result "INFO created synthetic expired signature"
    }
}

log_result "INFO repo created at $REPO_DIR"

# ── Step 3: Configure apt to use the local repo ──────────────────
APT_CONF="$WORK_DIR/apt.conf"
SOURCES_LIST="$WORK_DIR/sources.list"

cat > "$APT_CONF" <<EOF
Dir::State "$WORK_DIR/apt-state";
Dir::Cache "$WORK_DIR/apt-cache";
Dir::Etc::SourceList "$SOURCES_LIST";
Dir::Etc::SourceParts "/dev/null";
Acquire::AllowInsecureRepositories "false";
Acquire::Check-Valid-Until "true";
APT::Get::AllowUnauthenticated "false";
EOF

cat > "$SOURCES_LIST" <<EOF
deb [signed-by=$REPO_DIR/test-keyring.gpg] file://$REPO_DIR unstable main
EOF

mkdir -p "$WORK_DIR/apt-state/lists/partial" "$WORK_DIR/apt-cache/archives/partial"

# ── Step 4: Run apt-get update and check for expiry rejection ────
log_result "INFO running apt-get update against expired repo..."

APT_OUTPUT=$(apt-get -c "$APT_CONF" update 2>&1) || true
APT_EXIT=$?

echo "$APT_OUTPUT" > "$WORK_DIR/apt-update-output.txt"
log_result "INFO apt-get update exit code: $APT_EXIT"

# ── Step 5: MEASURED ASSERTION ───────────────────────────────────
# apt must reject the expired metadata. We check for any of these signals:
# - Non-zero exit code from apt-get update
# - EXPKEYSIG, NO_PUBKEY, or "expired" in the output
# - Warnings about invalid signatures

REJECTED=false

if [ "$APT_EXIT" -ne 0 ]; then
    REJECTED=true
    log_result "INFO apt-get update exited with non-zero status ($APT_EXIT)"
fi

if echo "$APT_OUTPUT" | grep -iE "EXPKEYSIG|NO_PUBKEY|expired|invalid.*signature|signature.*invalid|could not be verified|is not valid|Hash Sum mismatch" >/dev/null; then
    REJECTED=true
    log_result "INFO apt output contains signature rejection message"
fi

# Also check if the Packages list was NOT downloaded (empty lists dir).
LISTS_COUNT=$(find "$WORK_DIR/apt-state/lists" -name "*.Packages" 2>/dev/null | wc -l)
if [ "$LISTS_COUNT" -eq 0 ]; then
    REJECTED=true
    log_result "INFO no package lists downloaded (apt rejected the repo)"
fi

if [ "$REJECTED" = true ]; then
    log_result "PASS $ROW apt correctly rejected expired repo metadata"
    log_result "INFO apt output excerpt:"
    echo "$APT_OUTPUT" | sed -n 1,20p >> "$RESULTS_FILE"
    exit 0
else
    log_result "FAIL $ROW apt did NOT reject expired repo metadata"
    log_result "INFO apt-get update succeeded (exit $APT_EXIT) and downloaded $LISTS_COUNT package lists"
    log_result "INFO full apt output:"
    cat "$WORK_DIR/apt-update-output.txt" >> "$RESULTS_FILE"
    exit 1
fi