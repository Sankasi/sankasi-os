#!/usr/bin/env bash
# image/tests/test-apt-sources-parse.sh — AS5: verify sankasi-core ships
# sources.list.d and keyring files that parse correctly with apt-config.
# Run against a built sankasi-core .deb.
# Usage: test-apt-sources-parse.sh /path/to/sankasi-core_*.deb
set -euo pipefail

DEB="${1:?Usage: test-apt-sources-parse.sh <path-to-deb>}"
if [ ! -f "$DEB" ]; then
 echo "FAIL $DEB not found" >&2
 exit 1
fi

TMPDIR="$(mktemp -d /tmp/sankasi-apt-test.XXXXXX)"
trap 'rm -rf "$TMPDIR"' EXIT

dpkg-deb -x "$DEB" "$TMPDIR"

PASS=0
FAIL=0

pass() { echo " PASS: $1"; PASS=$((PASS + 1)); }
fail() { echo " FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

echo "Testing apt sources/keyring in: $DEB"
echo "---"

# Check sources file exists
SOURCES="$TMPDIR/etc/apt/sources.list.d/sankasi.sources"
if [ -f "$SOURCES" ]; then
 pass "sankasi.sources present"
else
 fail "sankasi.sources missing"
 echo "---"
 echo "Results: $PASS passed, $FAIL failed"
 exit 1
fi

# Check keyring file exists
KEYRING="$TMPDIR/usr/share/keyrings/sankasi-archive-keyring.gpg"
if [ -f "$KEYRING" ]; then
 pass "sankasi-archive-keyring.gpg present"
else
 fail "sankasi-archive-keyring.gpg missing"
fi

# Verify sources file parses with apt-config by creating a minimal apt config
# that points at our extracted sources directory.
APT_CONF="$TMPDIR/apt.conf"
cat > "$APT_CONF" <<EOF
Dir::Etc::sourcelist "/dev/null";
Dir::Etc::sourceparts "$TMPDIR/etc/apt/sources.list.d";
EOF

# apt-config dump should succeed without errors when parsing our sources file
if apt-config -c "$APT_CONF" dump 2>"$TMPDIR/apt-err.log" >/dev/null; then
 pass "sankasi.sources parses with apt-config"
else
 fail "sankasi.sources fails apt-config parse: $(cat "$TMPDIR/apt-err.log")"
fi

# Verify the sources file references our repo URL
if grep -q 'https://apt.example.org' "$SOURCES"; then
 pass "sources references repo URL https://apt.example.org"
else
 fail "sources does not reference expected repo URL"
fi

# Verify Signed-By points to the keyring we ship
if grep -q '/usr/share/keyrings/sankasi-archive-keyring.gpg' "$SOURCES"; then
 pass "sources Signed-By references shipped keyring path"
else
 fail "sources Signed-By does not reference /usr/share/keyrings/sankasi-archive-keyring.gpg"
fi

# Verify conffiles marks sources as a conffile (so upgrades preserve local edits)
CONFFILES="$(dpkg-deb -I "$DEB" conffiles 2>/dev/null || true)"
if echo "$CONFFILES" | grep -q '/etc/apt/sources.list.d/sankasi.sources'; then
 pass "conffiles lists sankasi.sources"
else
 fail "conffiles missing /etc/apt/sources.list.d/sankasi.sources"
fi

echo "---"
echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1