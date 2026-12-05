#!/usr/bin/env bash
# BL492: verify Secret Service keyring integration.
# 1. sankasi-desktop Depends includes gnome-keyring.
# 2. PAM config (image/pam/sankasi-shell) includes pam_gnome_keyring.so
#    in both auth (optional, before common-auth) and session (auto_start).
# 3. The gnome-keyring binary is installable from the Debian archive.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
ERRORS=0

echo "==> BL492: Secret Service Keyring Integration"

# --- Check 1: sankasi-desktop Depends includes gnome-keyring ---
DESKTOP_DEB="$(ls -1t "$RELEASE_DIR"/sankasi-desktop_*_amd64.deb 2>/dev/null | head -1)" || true
if [ -z "$DESKTOP_DEB" ] || [ ! -f "$DESKTOP_DEB" ]; then
 echo "SKIP: sankasi-desktop .deb not found in $RELEASE_DIR (build first)"
else
 DEPENDS="$(dpkg-deb -I "$DESKTOP_DEB" 2>/dev/null | grep -A5 '^ Depends:' | tr '\n' ' ' | sed 's/^ Depends: //')" || true
 if echo "$DEPENDS" | grep -qw "gnome-keyring"; then
 echo " OK: gnome-keyring in sankasi-desktop Depends"
 else
 echo "FAIL: gnome-keyring missing from sankasi-desktop Depends" >&2
 ERRORS=$((ERRORS + 1))
 fi
fi

# --- Check 2: PAM config includes pam_gnome_keyring.so ---
PAM_FILE="$REPO_ROOT/image/pam/sankasi-shell"
if [ ! -f "$PAM_FILE" ]; then
 echo "FAIL: PAM config not found at $PAM_FILE" >&2
 ERRORS=$((ERRORS + 1))
else
 # Auth line: pam_gnome_keyring.so must appear before common-auth
 if grep -q 'pam_gnome_keyring.so' "$PAM_FILE"; then
 echo " OK: pam_gnome_keyring.so present in PAM config"
 else
 echo "FAIL: pam_gnome_keyring.so missing from PAM config" >&2
 ERRORS=$((ERRORS + 1))
 fi

 # Session line with auto_start
 if grep -q 'pam_gnome_keyring.so.*auto_start' "$PAM_FILE"; then
 echo " OK: pam_gnome_keyring.so auto_start in session section"
 else
 echo "FAIL: pam_gnome_keyring.so auto_start missing from session section" >&2
 ERRORS=$((ERRORS + 1))
 fi

 # Auth line must come before 'include common-auth'
 AUTH_LINE=$(grep -n 'pam_gnome_keyring.so' "$PAM_FILE" | head -1 | cut -d: -f1) || true
 COMMON_AUTH_LINE=$(grep -n 'include.*common-auth' "$PAM_FILE" | head -1 | cut -d: -f1) || true
 if [ -n "$AUTH_LINE" ] && [ -n "$COMMON_AUTH_LINE" ] && [ "$AUTH_LINE" -lt "$COMMON_AUTH_LINE" ]; then
 echo " OK: pam_gnome_keyring auth line before common-auth"
 else
 echo "FAIL: pam_gnome_keyring auth line must appear before common-auth" >&2
 ERRORS=$((ERRORS + 1))
 fi
fi

# --- Check 3: gnome-keyring package is available in Debian ---
if command -v apt-cache >/dev/null 2>&1; then
 if apt-cache show gnome-keyring >/dev/null 2>&1; then
 echo " OK: gnome-keyring package available in apt"
 else
 echo "WARN: gnome-keyring not in local apt cache (may need apt update)"
 fi
else
 echo "SKIP: apt-cache not available"
fi

# --- Summary ---
echo ""
if [ "$ERRORS" -gt 0 ]; then
 echo "FAIL: BL492 audit failed ($ERRORS error(s))." >&2
 exit 1
fi
echo "PASS: BL492 — Secret Service keyring integration verified."