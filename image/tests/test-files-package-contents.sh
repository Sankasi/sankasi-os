#!/usr/bin/env bash
# BL2632: the sankasi-files package ships the logout auto-empty user service and enables it for the session.
# Usage: test-files-package-contents.sh <path-to-sankasi-files.deb>
set -euo pipefail
DEB="${1:?Usage: test-files-package-contents.sh <path-to-deb>}"
CONTENTS="$(dpkg-deb --contents "$DEB")"
PASS=0
FAIL=0
check() {
    if grep -qF -- "$1" <<<"$CONTENTS"; then
        echo " PASS: $2"
        PASS=$((PASS + 1))
    else
        echo " FAIL: $2 (missing $1)" >&2
        FAIL=$((FAIL + 1))
    fi
}
check "usr/bin/sankasi-files" "the Files binary"
check "usr/lib/systemd/user/sankasi-trash-logout.service" "the logout auto-empty service"
check "usr/lib/systemd/user/default.target.wants/sankasi-trash-logout.service" "the service is enabled for the session"
UNIT="$(dpkg-deb --fsys-tarfile "$DEB" | tar -xO ./usr/lib/systemd/user/sankasi-trash-logout.service)"
grep -qF "ExecStop=/usr/bin/sankasi-files --purge-trash --logout" <<<"$UNIT" && { echo " PASS: it runs the logout form on stop"; PASS=$((PASS + 1)); } || { echo " FAIL: unit does not run --purge-trash --logout on stop" >&2; FAIL=$((FAIL + 1)); }
echo "$PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
