#!/usr/bin/env bash
# image/tests/check-image-tests.sh: the image scripts parse and the ones that can run without an image or a root really run (BL4318 follow-up, 3 Dec: test-qemu-live-kiosk.sh
# shipped with a line ending in two backslashes, so bash split the qemu command and the test never booted anything; nobody had run it, not even `bash -n` on it would have
# said so for this case but a smoke run does: "-drive: command not found" on the very first line).
# 1. `bash -n` (sh -n for #!/bin/sh) on every script in image/, image/tests, image/live, image/libexec
# 2. smoke runs: test-bl4318-installer-only-live.sh must PASS; test-qemu-live-kiosk.sh with no image must SKIP (exit 3) and print nothing about a missing command; check-bl4321 on an
#    empty rootfs must FAIL with its own message (exit 1), on a directory that is not one exit 2.
# 3. a line that ends in a doubled backslash (a continuation that is not one) in any of them fails the check.
set -u
here="$(cd "$(dirname "$0")/.." && pwd)"
bad=0
err=$(mktemp)
trap 'rm -f "$err"' EXIT
ok()   { echo "PASS: $1"; }
fail() { echo "FAIL: $1" >&2; bad=1; }
for f in "$here"/*.sh "$here"/tests/*.sh "$here"/live/*.sh "$here"/libexec/*; do
    [ -f "$f" ] || continue
    head -1 "$f" | grep -q '^#!' || continue
    case "$(head -1 "$f")" in *bash*) sh=bash ;; *python*) continue ;; *) sh=sh ;; esac
    if "$sh" -n "$f" 2>"$err"; then :; else fail "$sh -n $f: $(head -1 "$err")"; fi
    if grep -nE '[\\][\\][[:space:]]*$' "$f" | grep -vE '^[0-9]+:[[:space:]]*#' | grep -q .; then fail "$f has a line ending in a doubled backslash: $(grep -nE '[\\][\\][[:space:]]*$' "$f" | head -1)"; fi
done
[ "$bad" = 0 ] && ok "every image script parses and none has a doubled-backslash line end"
out=$(bash "$here/tests/test-bl4318-installer-only-live.sh" 2>&1); rc=$?
[ "$rc" = 0 ] && ok "test-bl4318-installer-only-live.sh passes" || fail "test-bl4318-installer-only-live.sh rc=$rc: $(echo "$out" | grep FAIL | head -2)"
out=$(bash "$here/tests/test-qemu-live-kiosk.sh" --img /nonexistent.img 2>&1); rc=$?
if [ "$rc" = 3 ] && ! echo "$out" | grep -qi "command not found"; then ok "test-qemu-live-kiosk.sh skips cleanly without an image"; else fail "test-qemu-live-kiosk.sh smoke: rc=$rc: $out"; fi
e=$(mktemp -d)
bash "$here/tests/check-bl4321-wifi-firmware.sh" "$e" >/dev/null 2>&1; [ $? = 1 ] && ok "check-bl4321 fails an empty rootfs" || fail "check-bl4321 did not fail an empty rootfs"
bash "$here/tests/check-bl4321-wifi-firmware.sh" "$e/none" >/dev/null 2>&1; [ $? = 2 ] && ok "check-bl4321 refuses a path that is not a directory" || fail "check-bl4321 on a missing directory"
# BL9935: the gate knows where Debian's packages put their files (it looked for MT7925 one directory too high and failed a good image)
mkdir -p "$e/usr/sbin" "$e/usr/lib/modules/7.3.4+deb13-amd64" "$e/usr/lib/firmware/rtw89" "$e/usr/lib/firmware/ath11k" "$e/usr/lib/firmware/amdgpu" "$e/usr/lib/firmware/mediatek/mt7925"
ln -s usr/lib "$e/lib"
touch "$e/usr/sbin/wpa_supplicant" "$e/usr/lib/firmware/iwlwifi-so-a0-gf-a0-89.ucode" "$e/usr/lib/firmware/amdgpu/gc_11_5_1_pfp.bin" "$e/usr/lib/firmware/mediatek/mt7925/WIFI_RAM_CODE_MT7925_1_1.bin" "$e/usr/lib/firmware/mediatek/mt7925/WIFI_MT7925_PATCH_MCU_1_1_hdr.bin"
out=$(bash "$here/tests/check-bl4321-wifi-firmware.sh" "$e" 2>&1) && ok "check-bl4321 passes a rootfs with the packages' files" || fail "check-bl4321 on a good rootfs: $(echo "$out" | grep FAIL | head -2)"
rm "$e/usr/lib/firmware/mediatek/mt7925/"*
bash "$here/tests/check-bl4321-wifi-firmware.sh" "$e" 2>&1 | grep -q "^FAIL: BL9103: no MT7925" && ok "check-bl4321 fails without the MT7925 firmware" || fail "check-bl4321 passed a rootfs without the MT7925 firmware"
# BL9935: a failed package step of build-live.sh stops it and shows the whole error, not its last lines
out=$(bash -c "set -euo pipefail; $(sed -n '/^loud() {/,/^}/p' "$here/build-live.sh")
loud 1 sh -c 'echo E: the reason; seq 50; exit 100'; echo went on" 2>&1); rc=$?
if [ "$rc" = 100 ] && echo "$out" | grep -q "^E: the reason" && ! echo "$out" | grep -q "went on"; then ok "a failed package step stops build-live.sh with its error"; else fail "a failed package step: rc=$rc: $out"; fi
if grep -nE '(apt-get (update|install)|mmdebstrap --)' "$here/build-live.sh" | grep -v 'loud [0-9]'; then fail "build-live.sh runs a package step without loud (above)"; else ok "every package step of build-live.sh goes through loud"; fi
rm -rf "$e"
[ "$bad" = 0 ] && echo "PASS: image tests check" || echo "FAIL: image tests check"
exit "$bad"
