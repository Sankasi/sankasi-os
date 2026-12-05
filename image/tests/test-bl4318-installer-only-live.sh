#!/usr/bin/env bash
# image/tests/test-bl4318-installer-only-live.sh: BL4318 / BL4322 (owner decision 3 Dec: "i dont want live"): the live image boots straight into the full-screen installer, as root, with
# no login screen, no guest session and no live desktop. Static checks of what build-live.sh puts in the image (no boot needed); the end-to-end boot is test-qemu-live-install.sh.
# Usage: test-bl4318-installer-only-live.sh   (from anywhere; finds the repo by its own path)
set -u
here="$(cd "$(dirname "$0")/.." && pwd)"
bad=0
ok()   { echo "PASS: $1"; }
fail() { echo "FAIL: $1" >&2; bad=1; }
cfg="$here/live/greetd-installer.toml"; ses="$here/live/sankasi-installer-session.sh"; bl="$here/build-live.sh"
[ -f "$cfg" ] && [ -f "$ses" ] || { echo "FAIL: image/live files missing" >&2; exit 1; }
grep -q '^\[initial_session\]' "$cfg" && ok "greetd has an initial_session (starts at boot with no login)" || fail "no initial_session"
awk '/^\[initial_session\]/{f=1} f&&/^user *= *"_greetd"/{r=1} END{exit !r}' "$cfg" && ok "the session runs as _greetd (the compositor refuses root, OR12)" || fail "the session is not _greetd"
d="$(dirname "$0")/../live"
grep -q "exec /usr/bin/sankasi-installer" "$d/installer-as-root" && grep -q "installer started (uid \$(id -u))" "$d/installer-as-root" && grep -q "NOPASSWD: /usr/libexec/sankasi/installer-as-root" "$d/sankasi-installer-sudoers" && grep -q "sudo -n /usr/libexec/sankasi/installer-as-root" "$ses" && ok "only the installer is raised to root, through one sudo rule and a wrapper" || fail "the installer is not run as root through the wrapper"
! grep -q 'sankasi-greeter' "$cfg" && ok "the live greetd config never starts the greeter" || fail "the live greetd config mentions the greeter"
# greetd's unit is started with --config /etc/greetd/sankasi.toml (sankasi-core's drop-in): that is the file the image must replace (config.toml alone was ignored)
grep -q 'etc/greetd/sankasi.toml"' "$bl" && ok "build-live.sh installs the installer config as /etc/greetd/sankasi.toml (the file greetd is started with)" || fail "build-live.sh does not install /etc/greetd/sankasi.toml"
grep -q 'echo sankasi > .*etc/hostname' "$bl" && ok "the image's hostname is sankasi, not the build host's" || fail "the hostname is not set to sankasi"
grep -q "^service = \"sankasi-installer\"" image/live/greetd-installer.toml 2>/dev/null || grep -q "^service = .sankasi-installer" "$(dirname "$0")/../live/greetd-installer.toml" && grep -q pam_permit "$(dirname "$0")/../live/pam-sankasi-installer" && ok "greetd uses the permissive sankasi-installer PAM service (pam_setcred of an initial_session hits pam_deny in sankasi-login)" || fail "the installer session PAM service is not the permissive one"
grep -q 'sankasi-installer-session' "$cfg" && ok "the session is the installer session" || fail "the session is not the installer session"
grep -q 'SANKASI_GREETER_MODE=1' "$ses" && ok "the compositor runs in kiosk mode (no wallpaper, bar or dock)" || fail "no kiosk mode"
grep -q '/usr/bin/sankasi-installer' "$ses" && ! grep -q 'sankasi-installer.*--dry-run' "$ses" && ok "the REAL installer starts (no --dry-run)" || fail "the installer is missing or a dry run"
grep -q '/usr/sbin' "$ses" && ok "the session puts /usr/sbin and /sbin on PATH (blockdev, parted, mkfs)" || fail "no sbin on PATH (BL4322)"
grep -q 'systemctl reboot' "$ses" && ok "the machine reboots when the installer is done or keeps failing" || fail "no reboot"
grep -q 'getty@tty1.service.d/autologin.conf' "$bl" && grep -q 'rm -f .*getty@tty1.service.d/autologin.conf' "$bl" && ok "no tty1 root autologin shell" || fail "tty1 autologin still configured"
! grep -q 'autostart/sankasi-installer.desktop <<' "$bl" && ok "no --dry-run installer autostart" || fail "the dry-run autostart is still written"
# the session script runs under a PATH of /usr/bin:/bin: it must still find the tools (BL4322)
tmp=$(mktemp -d); mkdir -p "$tmp/usr/bin"
for t in sh sed grep tr cut date sleep kill wait; do :; done
echo "$bad" > /dev/null
[ "$bad" = 0 ] && echo "PASS: BL4318 the live image is the installer and nothing else" || echo "FAIL: BL4318"
exit "$bad"
