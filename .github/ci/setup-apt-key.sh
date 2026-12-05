#!/usr/bin/env bash
# Prepare the apt signing keyring (/srv/sankasi/apt-key) and an empty apt repo (/srv/sankasi/apt) that
# image/build-deb.sh, image/publish-apt.sh and image/build-live.sh expect. Runs as root inside the
# debian:trixie build container.
#
# With the APT_SIGNING_KEY secret (an ASCII-armoured private key; optional APT_SIGNING_KEY_PASSPHRASE)
# the packages ship that key's public half and the repo/checksums are signed with it.
# Without it a throw-away key is generated for this run only: the build still works end to end, but
# sankasi-core then ships a key no published repo is signed with, so such debs are for testing only.
# Nothing here ever prints key material.
set -euo pipefail
KEY_DIR="${SANKASI_APT_KEY_DIR:-/srv/sankasi/apt-key}"
APT_DIR="${SANKASI_APT_DIR:-/srv/sankasi/apt}"
REQUIRE_REAL_KEY="${REQUIRE_REAL_KEY:-0}"

mkdir -p "$APT_DIR/dists/unstable"
if [ -f "$KEY_DIR/.sankasi-ci-key" ]; then
    echo "apt signing keyring already prepared ($(cat "$KEY_DIR/.sankasi-ci-key"))"
    exit 0
fi
rm -rf "$KEY_DIR"
install -d -m 700 "$KEY_DIR"
export GNUPGHOME="$KEY_DIR"

if [ -n "${APT_SIGNING_KEY:-}" ]; then
    printf '%s\n' "$APT_SIGNING_KEY" | gpg --batch --quiet --import 2>/dev/null
    if ! gpg --batch --list-secret-keys --with-colons 2>/dev/null | grep -q '^sec'; then
        echo "::error::APT_SIGNING_KEY does not contain a private key" >&2
        exit 1
    fi
    if [ -n "${APT_SIGNING_KEY_PASSPHRASE:-}" ]; then
        umask 077
        printf '%s' "$APT_SIGNING_KEY_PASSPHRASE" > "$KEY_DIR/.passphrase"
        printf 'pinentry-mode loopback\npassphrase-file %s\n' "$KEY_DIR/.passphrase" > "$KEY_DIR/gpg.conf"
    fi
    echo real > "$KEY_DIR/.sankasi-ci-key"
    echo "apt signing: using the APT_SIGNING_KEY secret (fingerprint $(gpg --batch --with-colons --list-secret-keys | awk -F: '/^fpr/{print $10; exit}'))"
else
    if [ "$REQUIRE_REAL_KEY" = 1 ]; then
        echo "::error::APT_SIGNING_KEY secret is not set" >&2
        exit 1
    fi
    cat > "$KEY_DIR/batch" <<'EOF'
%no-protection
Key-Type: EDDSA
Key-Curve: ed25519
Key-Usage: sign
Name-Real: Sankasi OS CI throw-away key (unsigned build, not for distribution)
Name-Email: ci-ephemeral@invalid
Expire-Date: 7d
%commit
EOF
    gpg --batch --quiet --gen-key "$KEY_DIR/batch" 2>/dev/null
    rm -f "$KEY_DIR/batch"
    echo ephemeral > "$KEY_DIR/.sankasi-ci-key"
    echo "::warning::APT_SIGNING_KEY secret not set: packages carry a throw-away CI key (unsigned test build)"
fi
