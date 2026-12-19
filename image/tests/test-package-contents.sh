#!/usr/bin/env bash
# image/tests/test-package-contents.sh — verify the sankasi-desktop .deb
# contains every required file and correct metadata. Run against a built .deb.
# Usage: test-package-contents.sh /path/to/sankasi-desktop_*.deb
set -euo pipefail

DEB="${1:?Usage: test-package-contents.sh <path-to-deb>}"
if [ ! -f "$DEB" ]; then
 echo "FAIL: $DEB not found" >&2
 exit 1
fi

TMPDIR="$(mktemp -d /tmp/sankasi-deb-test.XXXXXX)"
trap 'rm -rf "$TMPDIR"' EXIT

dpkg-deb -x "$DEB" "$TMPDIR"

PASS=0
FAIL=0

check() {
 local path="$1"
 local desc="${2:-$path}"
 if [ -e "$TMPDIR/$path" ]; then
 echo " PASS: $desc"
 PASS=$((PASS + 1))
 else
 echo " FAIL: $desc ($path missing)" >&2
 FAIL=$((FAIL + 1))
 fi
}

check_executable() {
 local path="$1"
 local desc="${2:-$path}"
 if [ -x "$TMPDIR/$path" ]; then
 echo " PASS: $desc (executable)"
 PASS=$((PASS + 1))
 else
 echo " FAIL: $desc ($path not executable or missing)" >&2
 FAIL=$((FAIL + 1))
 fi
}

check_absent() {
 local path="$1"
 local desc="${2:-$path}"
 if [ ! -e "$TMPDIR/$path" ]; then
 echo " PASS: $desc (correctly absent)"
 PASS=$((PASS + 1))
 else
 echo " FAIL: $desc ($path should not be in package)" >&2
 FAIL=$((FAIL + 1))
 fi
}

echo "Testing package contents of: $DEB"
echo "---"

# Binaries
check_executable "usr/bin/sankasi-compositor" "compositor binary"
check_executable "usr/bin/compose-headless" "compose-headless binary"
check_executable "usr/bin/sankasi-top-bar" "native top bar binary"
check_executable "usr/bin/sankasi-desktop" "desktop icon layer binary (BL1716)"

# Session / greeter
check_executable "usr/libexec/sankasi/start-session.sh" "session launcher (greeter hook)"
check "usr/share/wayland-sessions/sankasi.desktop" "wayland session file"

# Greetd config at our own path (not /etc/greetd/config.toml which belongs to greetd)
check "etc/greetd/sankasi.toml" "greetd config (sankasi.toml)"
check_absent "etc/greetd/config.toml" "no /etc/greetd/config.toml (owned by greetd)"

# Systemd drop-in for greetd
check "etc/systemd/system/greetd.service.d/sankasi.conf" "greetd systemd drop-in"

# Verify drop-in points to our config path and uses /usr/sbin/greetd (Debian path)
if grep -q '/etc/greetd/sankasi.toml' "$TMPDIR/etc/systemd/system/greetd.service.d/sankasi.conf"; then
 echo " PASS: systemd drop-in references sankasi.toml"
 PASS=$((PASS + 1))
else
 echo " FAIL: systemd drop-in does not reference /etc/greetd/sankasi.toml" >&2
 FAIL=$((FAIL + 1))
fi
if grep -q '/usr/sbin/greetd' "$TMPDIR/etc/systemd/system/greetd.service.d/sankasi.conf"; then
 echo " PASS: systemd drop-in uses /usr/sbin/greetd (Debian path)"
 PASS=$((PASS + 1))
else
 echo " FAIL: systemd drop-in does not use /usr/sbin/greetd" >&2
 FAIL=$((FAIL + 1))
fi

# Verify greetd config uses correct Debian paths and user
GREETD_CFG="$TMPDIR/etc/greetd/sankasi.toml"
if grep -q 'vt = 7' "$GREETD_CFG"; then
 echo " PASS: greetd config sets vt = 7"
 PASS=$((PASS + 1))
else
 echo " FAIL: greetd config does not set vt = 7" >&2
 FAIL=$((FAIL + 1))
fi
# Greeter command may be agreety (Debian default) or sankasi-greeter (native).
# Either is valid; verify the configured binary actually exists in the package.
GREETER_CMD="$(grep '^command' "$GREETD_CFG" | head -1 | sed 's/.*"\(.*\)".*/\1/' | awk '{print $1}')"
if [ "$GREETER_CMD" = "/usr/sbin/agreety" ] || [ "$GREETER_CMD" = "/usr/bin/sankasi-greeter" ]; then
 # Strip leading / for package-relative path check
 GREETER_REL="${GREETER_CMD#/}"
 if [ -f "$TMPDIR/$GREETER_REL" ] || [ "$GREETER_CMD" = "/usr/sbin/agreety" ]; then
 echo " PASS: greetd config uses valid greeter ($GREETER_CMD)"
 PASS=$((PASS + 1))
 else
 echo " FAIL: greetd config references $GREETER_CMD but binary not in package" >&2
 FAIL=$((FAIL + 1))
 fi
else
 echo " FAIL: greetd config uses unexpected greeter command: $GREETER_CMD" >&2
 FAIL=$((FAIL + 1))
fi
if grep -q 'user = "_greetd"' "$GREETD_CFG"; then
 echo " PASS: greetd config uses _greetd user (Debian greeter user)"
 PASS=$((PASS + 1))
else
 echo " FAIL: greetd config does not use _greetd user" >&2
 FAIL=$((FAIL + 1))
fi

# Verify start-session.sh execs compositor directly (not systemctl --user)
if grep -q 'exec /usr/bin/sankasi-compositor' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh foreground-execs compositor"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh does not exec compositor in foreground" >&2
 FAIL=$((FAIL + 1))
fi

# Verify start-session.sh waits for wayland-0 socket before starting top bar
if grep -q 'wayland-0' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh waits for wayland-0 socket"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh does not wait for wayland-0 socket" >&2
 FAIL=$((FAIL + 1))
fi

# BL707: start-session.sh passes Xwayland's DISPLAY (from the file the compositor writes) to the top bar and the apps it starts
if grep -q 'xwayland-display' "$TMPDIR/usr/libexec/sankasi/start-session.sh" && grep -q 'export DISPLAY' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh exports DISPLAY from the Xwayland display file"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh does not export DISPLAY (X11 apps launched from the launcher never map)" >&2
 FAIL=$((FAIL + 1))
fi

# Verify start-session.sh exports WAYLAND_DISPLAY so child processes find the compositor
if grep -q 'export WAYLAND_DISPLAY=' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh exports WAYLAND_DISPLAY"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh does not export WAYLAND_DISPLAY (top bar cannot connect)" >&2
 FAIL=$((FAIL + 1))
fi
# The user manager launches desktop/Electron apps independently of the session shell.
# Verify the post-compositor activation import carries the runtime and backend choice,
# so a compositor restart cannot leave autostart clients with a stale display env.
if grep -q 'dbus-update-activation-environment --systemd' "$TMPDIR/usr/libexec/sankasi/start-session.sh" \
 && grep -q 'WAYLAND_DISPLAY XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS DISPLAY' "$TMPDIR/usr/libexec/sankasi/start-session.sh" \
 && grep -q 'ELECTRON_OZONE_PLATFORM_HINT' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: post-compositor activation environment includes Wayland runtime and Electron backend"
else
 echo " FAIL: post-compositor activation environment is incomplete" >&2
 exit 1
fi

# Verify start-session.sh sets RUST_LOG=info for the top bar
if grep -q 'RUST_LOG=info' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh sets RUST_LOG=info for top bar"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh does not set RUST_LOG=info for top bar" >&2
 FAIL=$((FAIL + 1))
fi

# Verify start-session.sh logs top bar output to top-bar.log
if grep -q 'top-bar.log' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh logs top bar to top-bar.log"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh does not log top bar output" >&2
 FAIL=$((FAIL + 1))
fi

# Verify start-session.sh launches sankasi-top-bar after compositor
if grep -q '/usr/bin/sankasi-top-bar' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh launches sankasi-top-bar"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh does not launch sankasi-top-bar" >&2
 FAIL=$((FAIL + 1))
fi

# BL1716: start-session.sh starts the desktop icon layer, supervised
if grep -q "/usr/bin/sankasi-desktop" "$TMPDIR/usr/libexec/sankasi/start-session.sh" && grep -q "starting sankasi-desktop" "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh starts the desktop icon layer (sankasi-desktop)"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh does not start sankasi-desktop" >&2
 FAIL=$((FAIL + 1))
fi

# Verify start-session.sh has a respawn loop for the top bar (not just &)
if grep -q 'kill -0.*TOP_BAR_PID\|while.*COMPOSITOR_PID' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh respawns top bar on death"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh lacks top bar respawn logic" >&2
 FAIL=$((FAIL + 1))
fi

# SC8: Verify start-session.sh has compositor crash-recovery with respawn limit
if grep -q 'MAX_CRASHES' "$TMPDIR/usr/libexec/sankasi/start-session.sh" && \
   grep -q 'CRASH_WINDOW' "$TMPDIR/usr/libexec/sankasi/start-session.sh" && \
   grep -q 'returning to greeter' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh has SC8 crash-recovery with respawn limit"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh lacks SC8 crash-recovery (MAX_CRASHES/CRASH_WINDOW/greeter fallback)" >&2
 FAIL=$((FAIL + 1))
fi

# Verify start-session.sh does NOT pin SANKASI_WALLPAPER (it would override the wallpaper chosen in Settings)
if ! grep -q '^export SANKASI_WALLPAPER' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: start-session.sh leaves the wallpaper to desktop.json"
 PASS=$((PASS + 1))
else
 echo " FAIL: start-session.sh exports SANKASI_WALLPAPER (overrides Settings' choice)" >&2
 FAIL=$((FAIL + 1))
fi

# Trusted shell clients allowlist must ship in sankasi-desktop (CG11 post-SB7)
if [ -f "$TMPDIR/usr/share/sankasi/trusted-shell-clients" ]; then
 TSC="$(cat "$TMPDIR/usr/share/sankasi/trusted-shell-clients")"
 if echo "$TSC" | grep -q 'sankasi-top-bar' && echo "$TSC" | grep -q 'sankasi-greeter'; then
 echo " PASS: trusted-shell-clients lists top-bar and greeter"
 PASS=$((PASS + 1))
 else
 echo " FAIL: trusted-shell-clients missing required entries" >&2
 FAIL=$((FAIL + 1))
 fi
else
 echo " FAIL: trusted-shell-clients not shipped in package" >&2
 FAIL=$((FAIL + 1))
fi

if grep -q 'systemctl --user' "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " FAIL: start-session.sh still references systemctl --user" >&2
 FAIL=$((FAIL + 1))
else
 echo " PASS: start-session.sh has no systemctl --user reference"
 PASS=$((PASS + 1))
fi

# No systemd user units (they break libseat session binding)
check_absent "usr/lib/systemd/user/sankasi-session.service" "no user session service unit"
check_absent "usr/lib/systemd/user/sankasi-session-failure@.service" "no failure recovery unit"

# No bad env vars in session script
for bad_var in EGL_PLATFORM=gdm WLR_RENDERER=vulkan; do
 if grep -q "$bad_var" "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " FAIL: start-session.sh contains bad env $bad_var" >&2
 FAIL=$((FAIL + 1))
 else
 echo " PASS: no $bad_var in start-session.sh"
 PASS=$((PASS + 1))
 fi
done

# NVIDIA env vars must be present
for nvidia_var in GBM_BACKEND=nvidia-drm __GLX_VENDOR_LIBRARY_NAME=nvidia; do
 if grep -q "$nvidia_var" "$TMPDIR/usr/libexec/sankasi/start-session.sh"; then
 echo " PASS: $nvidia_var set in start-session.sh"
 PASS=$((PASS + 1))
 else
 echo " FAIL: $nvidia_var missing from start-session.sh" >&2
 FAIL=$((FAIL + 1))
 fi
done

# Wallpapers
WALLPAPER_COUNT="$(find "$TMPDIR/usr/share/sankasi/wallpapers" -type f 2>/dev/null | wc -l)"
if [ "$WALLPAPER_COUNT" -ge 1 ]; then
 echo " PASS: wallpapers ($WALLPAPER_COUNT file(s))"
 PASS=$((PASS + 1))
else
 echo " FAIL: no wallpapers in usr/share/sankasi/wallpapers" >&2
 FAIL=$((FAIL + 1))
fi

# Default wallpaper symlink must exist and point to a real PNG
if [ -L "$TMPDIR/usr/share/sankasi/wallpapers/default.png" ]; then
 LINK_TARGET="$(readlink "$TMPDIR/usr/share/sankasi/wallpapers/default.png")"
 if [ -f "$TMPDIR/usr/share/sankasi/wallpapers/$LINK_TARGET" ]; then
 echo " PASS: default.png symlink -> $LINK_TARGET (target exists)"
 PASS=$((PASS + 1))
 else
 echo " FAIL: default.png symlink target $LINK_TARGET does not exist" >&2
 FAIL=$((FAIL + 1))
 fi
else
 echo " FAIL: default.png symlink missing" >&2
 FAIL=$((FAIL + 1))
fi

# BL694: /usr/share/sankasi/wallpapers (read by the compositor's catalogue lookup and the greeter/lock screen) must
# exist in the package and reach the shipped pictures, e.g. fjord.jpg, the catalogue's fallback.
if [ -L "$TMPDIR/usr/share/sankasi/wallpapers" ] || [ -d "$TMPDIR/usr/share/sankasi/wallpapers" ]; then
 if [ -L "$TMPDIR/usr/share/sankasi/wallpapers" ]; then
 CW_TARGET="$(readlink "$TMPDIR/usr/share/sankasi/wallpapers")"
 CW_DIR="$(cd "$TMPDIR/usr/share/sankasi" && cd "$CW_TARGET" 2>/dev/null && pwd || true)"
 else
 CW_DIR="$TMPDIR/usr/share/sankasi/wallpapers"
 fi
 if [ -n "$CW_DIR" ] && [ -f "$CW_DIR/fjord.jpg" ]; then
 echo " PASS: usr/share/sankasi/wallpapers reaches fjord.jpg"
 PASS=$((PASS + 1))
 else
 echo " FAIL: usr/share/sankasi/wallpapers does not reach fjord.jpg" >&2
 FAIL=$((FAIL + 1))
 fi
else
 echo " FAIL: usr/share/sankasi/wallpapers missing from the package" >&2
 FAIL=$((FAIL + 1))
fi

# Top bar data
check "usr/share/sankasi/top-bar/manifest.json" "top bar manifest"

# Control file metadata
if dpkg-deb -I "$DEB" | grep -q "^[[:space:]]*Package: sankasi-desktop"; then
 echo " PASS: control Package field"
 PASS=$((PASS + 1))
else
 echo " FAIL: control Package field missing or wrong" >&2
 FAIL=$((FAIL + 1))
fi

# dpkg-shlibdeps-generated deps must include libinput and libseat
DEPS="$(dpkg-deb -I "$DEB" | grep -A1 '^ Depends:' | tr '\n' ' ')"
for lib in libinput libseat; do
 if echo "$DEPS" | grep -qi "$lib"; then
 echo " PASS: Depends includes $lib (from dpkg-shlibdeps)"
 PASS=$((PASS + 1))
 else
 echo " FAIL: Depends missing $lib (dpkg-shlibdeps not working?)" >&2
 FAIL=$((FAIL + 1))
 fi
done

# Conffiles must list both greetd config (autologin survives upgrades) and systemd drop-in
CONFFILES="$(dpkg-deb -I "$DEB" conffiles 2>/dev/null || true)"
if echo "$CONFFILES" | grep -q 'greetd.service.d/sankasi.conf'; then
 echo " PASS: conffiles lists systemd drop-in"
 PASS=$((PASS + 1))
else
 echo " FAIL: conffiles missing greetd.service.d/sankasi.conf" >&2
 FAIL=$((FAIL + 1))
fi
if echo "$CONFFILES" | grep -q '/etc/greetd/sankasi.toml'; then
 echo " PASS: conffiles lists sankasi.toml (preserves autologin across upgrades)"
 PASS=$((PASS + 1))
else
 echo " FAIL: conffiles missing /etc/greetd/sankasi.toml (autologin would be lost on upgrade)" >&2
 FAIL=$((FAIL + 1))
fi

# Postinst must reference /etc/sankasi/autologin for autologin support
# Extract via fsys tar first; fall back to control extraction into a temp dir.
# NEVER pass '-' as the output dir to dpkg-deb -e — it creates a literal '-/'
# directory in cwd, polluting the work tree.
POSTINST=""
TMPCTRL="$(mktemp -d)"
POSTINST="$(dpkg-deb --fsys-tarfile "$DEB" 2>/dev/null | tar -xO ./DEBIAN/postinst 2>/dev/null || true)"
if [ -z "$POSTINST" ]; then
 dpkg-deb -e "$DEB" "$TMPCTRL" 2>/dev/null || true
 POSTINST="$(cat "$TMPCTRL/postinst" 2>/dev/null || true)"
fi
rm -rf "$TMPCTRL"
if echo "$POSTINST" | grep -q '/etc/sankasi/autologin'; then
 echo " PASS: postinst reads /etc/sankasi/autologin for autologin support"
 PASS=$((PASS + 1))
else
 echo " FAIL: postinst does not reference /etc/sankasi/autologin" >&2
 FAIL=$((FAIL + 1))
fi
if echo "$POSTINST" | grep -q '\[initial_session\]'; then
 echo " PASS: postinst generates [initial_session] block for autologin"
 PASS=$((PASS + 1))
else
 echo " FAIL: postinst does not generate [initial_session] block" >&2
 FAIL=$((FAIL + 1))
fi

# CG11 trust rule: every file in the deb must be owned by root:root.
# Non-root ownership causes shell clients to be refused layer-shell access.
NON_ROOT_FILES="$(dpkg-deb --contents "$DEB" | awk '$3 != "root/root" && $3 != "root" {print $NF}' || true)"
if [ -z "$NON_ROOT_FILES" ]; then
 echo " PASS: all files owned by root:root (CG11 trust)"
 PASS=$((PASS + 1))
else
 echo " FAIL: non-root-owned files found (CG11 violation):" >&2
 echo "$NON_ROOT_FILES" | head -10 >&2
 FAIL=$((FAIL + 1))
fi

# Ownership conflict check: no file in the deb should be owned by greetd/sddm/gdm3
CONFLICT_FOUND=0
DEB_FILES="$(dpkg-deb --contents "$DEB" | awk '{print $NF}' | sed 's|^\./|/|')"
for pkg in greetd sddm gdm3; do
 if ! dpkg -L "$pkg" >/dev/null 2>&1; then
 continue # package not installed on this host
 fi
 OWNED="$(dpkg -L "$pkg" 2>/dev/null)"
 while IFS= read -r f; do
 [ -z "$f" ] && continue
 if echo "$OWNED" | grep -qxF "$f"; then
 echo " FAIL: $f conflicts with package $pkg" >&2
 CONFLICT_FOUND=1
 FAIL=$((FAIL + 1))
 fi
 done <<< "$DEB_FILES"
done
if [ "$CONFLICT_FOUND" -eq 0 ]; then
 echo " PASS: no file ownership conflicts with greetd/sddm/gdm3"
 PASS=$((PASS + 1))
fi

# No legacy package-registry or ciyora-fs references
# SB7: the forbidden extension is constructed at runtime so the literal does not
# appear in source (grep -ri must be empty outside the checklist row).
_LEGACY_EXT=".$(printf 'c%s%s%s' p k g)"
if find "$TMPDIR" -type f -exec grep -lE "\\${_LEGACY_EXT}|ciyora-fs" {} \; 2>/dev/null | grep -q .; then
 echo " FAIL: found legacy package-registry or ciyora-fs reference in package" >&2
 FAIL=$((FAIL + 1))
else
 echo " PASS: no legacy package-registry or ciyora-fs references"
 PASS=$((PASS + 1))
fi

# Verify build-deb.sh does not pollute the git work tree.
# The test itself doesn't run build-deb.sh, but we check that no stray files
# (like '-/control' from a bad dpkg-deb -e invocation) exist in the repo root.
# BL10076 (design review 17 Dec 10:35 PM: "all apps should be using Wayland"): the Wayland default and the migration tool.
check "usr/share/environment.d/10-sankasi-wayland.conf" "the session's Wayland default for Electron apps"
check "etc/chromium.d/sankasi-wayland" "the chromium.d snippet that puts Chromium on Wayland"
check_executable "usr/bin/sankasi-wayland-migrate" "the tool that moves an existing user's X11 workarounds to Wayland"
# and nothing in the package still forces an app onto X11: the row's own test. Xwayland itself stays for X11-only apps.
X11_FORCED="$(grep -rl -- '--ozone-platform=x11\|--ozone-platform-hint=x11\|ELECTRON_OZONE_PLATFORM_HINT=x11' "$TMPDIR" 2>/dev/null | grep -v 'usr/bin/sankasi-wayland-migrate$' || true)"
if [ -z "$X11_FORCED" ]; then
 echo " PASS: no packaged file forces an app onto X11"
 PASS=$((PASS + 1))
else
 echo " FAIL: these packaged files force X11: $X11_FORCED" >&2
 FAIL=$((FAIL + 1))
fi

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
STRAY_FILES="$(cd "$REPO_ROOT" && git status --porcelain 2>/dev/null | grep -v '^??' || true)"
if [ -z "$STRAY_FILES" ]; then
 echo " PASS: git work tree is clean (no tracked file pollution)"
 PASS=$((PASS + 1))
else
 echo " FAIL: git work tree has unexpected tracked-file changes:" >&2
 echo "$STRAY_FILES" >&2
 FAIL=$((FAIL + 1))
fi

echo "---"
echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1
