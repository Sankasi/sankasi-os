#!/usr/bin/env bash
# BL4914: /etc/os-release on an installed system says Sankasi OS, not Debian. The repo's image/os-release
# is already Sankasi-branded but nothing installed it, so a fresh system kept Debian's base-files file.
# This checks the shipped branding file, that build-deb.sh stages it into sankasi-desktop and diverts
# Debian's copy aside (preinst) and restores it (postrm), and that Settings' About reads the same fields.
set -euo pipefail
R="$(cd "$(dirname "$0")/../.." && pwd)"
fail() { echo "FAIL: $*"; exit 1; }

# the shipped file is the Sankasi branding, exactly the fields the row asks for
grep -q '^NAME="Sankasi OS"$' "$R/image/os-release" || fail 'NAME is not "Sankasi OS"'
grep -q '^PRETTY_NAME="Sankasi OS 0.1 (Preview)"$' "$R/image/os-release" || fail 'PRETTY_NAME does not carry the version'
grep -q '^ID=sankasi$' "$R/image/os-release" || fail 'ID is not sankasi'
grep -q '^ID_LIKE=debian$' "$R/image/os-release" || fail 'ID_LIKE is not debian (Debian tooling must keep working)'
grep -q '^HOME_URL="https://sankasi.com"$' "$R/image/os-release" || fail 'HOME_URL is not https://sankasi.com'

# the desktop package stages it and diverts Debian's copy aside, restoring it on remove
grep -q 'install -m 644 "$IMAGE_DIR/os-release" "$STG/etc/os-release"' "$R/image/build-deb.sh" || fail 'build-deb.sh does not stage /etc/os-release into sankasi-desktop'
grep -q 'dpkg-divert --package sankasi-desktop --add --rename --divert "$OSREL.distrib" "$OSREL"' "$R/image/build-deb.sh" || fail 'preinst does not divert Debian base-files\' os-release'
grep -q 'dpkg-divert --package sankasi-desktop --remove --rename "$OSREL"' "$R/image/build-deb.sh" || fail 'postrm does not restore Debian\'s os-release on remove'

# os-release is parsed in one place (settings/os_version.rs): PRETTY_NAME drives About; the installer
# probes other systems' PRETTY_NAME, never its own branding
source "$R/image/os-release"
[ "$PRETTY_NAME" = "Sankasi OS 0.1 (Preview)" ] || fail 'the file does not shell-parse cleanly'

# Settings' About pane and system info read PRETTY_NAME from /etc/os-release (the shipped path)
grep -q 'field(text, "PRETTY_NAME")' "$R/apps/settings/src/os_version.rs" || fail 'About does not read PRETTY_NAME from /etc/os-release'

# the existing brand check still passes on the file
bash "$R/image/tests/test-brand-symbol.sh" >/dev/null || fail 'test-brand-symbol.sh no longer passes'

echo "PASS: BL4914 os-release ships Sankasi OS branding without breaking Debian tooling"
