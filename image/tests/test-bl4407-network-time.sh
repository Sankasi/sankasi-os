#!/usr/bin/env bash
# BL4407 (the test laptop: "NTP not supported", systemd-timesyncd not installed, the clock hours off after every reboot): the installed system keeps time.
# Static: reads image/build-deb.sh and image/build-live.sh (no build needed).
#   - sankasi-core, which every installed system has, depends on systemd-timesyncd (or another time-daemon);
#   - the live image's package list names systemd-timesyncd, and build-live.sh runs the rootfs check before it squashes;
#   - the rootfs check refuses a tree without the daemon, a masked unit and a disabled unit (its own --self-test).
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
fail=0
dep=$(awk '/Package: sankasi-core$/ {f=1} f && /^ *Depends:/ {print; exit}' "$REPO_ROOT/image/build-deb.sh")
if echo "$dep" | grep -q 'systemd-timesyncd'; then echo "PASS: sankasi-core depends on systemd-timesyncd"; else echo "FAIL: sankasi-core does not depend on systemd-timesyncd: $dep"; fail=1; fi
if grep -q 'systemd-timesyncd wpasupplicant' "$REPO_ROOT/image/build-live.sh"; then echo "PASS: the live image installs systemd-timesyncd"; else echo "FAIL: build-live.sh does not install systemd-timesyncd"; fail=1; fi
if grep -q 'check-bl4407-timesync.sh' "$REPO_ROOT/image/build-live.sh"; then echo "PASS: build-live.sh checks the rootfs"; else echo "FAIL: build-live.sh does not run the rootfs check"; fail=1; fi
bash "$REPO_ROOT/image/tests/check-bl4407-timesync.sh" --self-test || fail=1
exit "$fail"
