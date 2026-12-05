#!/usr/bin/env bash
# BL239: verify that the DEP-11 apt config (50dep11-icons) is installed in the
# image and contains the required Acquire::IndexTargets entries for Components
# and Icons-64x64. Without these, apt never downloads icon tarballs and the
# Store shows empty squares for non-installed apps (GIMP, VLC, VS Code).
#
# This test runs in a chroot or on the built image filesystem; it does NOT
# require network access or a running the test machine session.
set -euo pipefail

CONF="/etc/apt/apt.conf.d/50dep11-icons"

if [ ! -f "$CONF" ]; then
    echo "FAIL BL239 $CONF not found in image"
    exit 1
fi

MISSING=""

# Verify Components index target is configured
if ! grep -q 'deb::Components' "$CONF"; then
    MISSING="${MISSING} deb::Components"
fi

# Verify Icons-64x64 index target is configured
if ! grep -q 'deb::Icons-64x64' "$CONF"; then
    MISSING="${MISSING} deb::Icons-64x64"
fi

# Verify MetaKey patterns reference dep11 paths
if ! grep -q 'dep11/Components' "$CONF"; then
    MISSING="${MISSING} Components-MetaKey"
fi
if ! grep -q 'dep11/icons-64x64' "$CONF"; then
    MISSING="${MISSING} Icons-64x64-MetaKey"
fi

# Verify DefaultEnabled is set so indices are fetched automatically
if ! grep -q 'DefaultEnabled.*true' "$CONF"; then
    MISSING="${MISSING} DefaultEnabled"
fi

# Verify Post-Invoke hook rebuilds swcatalog after apt update
if ! grep -q 'appstreamcli refresh' "$CONF"; then
    MISSING="${MISSING} appstreamcli-refresh-hook"
fi

if [ -n "$MISSING" ]; then
    echo "FAIL BL239 missing config entries:${MISSING}"
    exit 1
fi

echo "PASS BL239 $CONF has all required DEP-11 index targets"