#!/usr/bin/env bash
# image/tests/test-bl694-ciyora-wallpapers.sh — BL694: the .deb must put the shipped wallpapers where the compositor's
# catalogue lookup and the greeter/lock screen read them, /usr/share/sankasi/wallpapers (it did not exist on the test machine).
# Works without a built .deb: checks the build scripts' wallpaper staging, replays it in a temp tree and resolves
# fjord.jpg (the catalogue's fallback) through /usr/share/sankasi/wallpapers the way the lookup does.
# With a .deb argument it also checks the package contents.  Usage: test-bl694-ciyora-wallpapers.sh [pkg.deb]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PASS=0; FAIL=0
ok()  { echo " PASS: $1"; PASS=$((PASS + 1)); }
bad() { echo " FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

[ -f "$ROOT/compositor/assets/wallpapers/fjord.jpg" ] && ok "source fjord.jpg exists" || bad "compositor/assets/wallpapers/fjord.jpg missing"

for s in build-deb.sh build-unified-deb.sh; do
 if grep -q 'ln -sfn ../sankasi/wallpapers "$STG/usr/share/sankasi/wallpapers"' "$ROOT/image/$s"; then
  ok "$s links usr/share/sankasi/wallpapers to the shipped wallpapers"
 else
  bad "$s does not stage usr/share/sankasi/wallpapers"
 fi
done

# replay the staging
T="$(mktemp -d /tmp/bl694.XXXXXX)"; trap 'rm -rf "$T"' EXIT
mkdir -p "$T/usr/share/sankasi/wallpapers" "$T/usr/share/sankasi"
cp "$ROOT/compositor/assets/wallpapers/"* "$T/usr/share/sankasi/wallpapers/"
ln -sfn ../sankasi/wallpapers "$T/usr/share/sankasi/wallpapers"
if [ -f "$T/usr/share/sankasi/wallpapers/fjord.jpg" ]; then ok "fjord.jpg resolves through usr/share/sankasi/wallpapers"; else bad "fjord.jpg does not resolve"; fi
if [ "$(readlink "$T/usr/share/sankasi/wallpapers")" = "../sankasi/wallpapers" ]; then ok "link is relative (valid after install)"; else bad "link is not relative"; fi

if [ -n "${1:-}" ]; then
 X="$(mktemp -d /tmp/bl694x.XXXXXX)"; trap 'rm -rf "$T" "$X"' EXIT
 dpkg-deb -x "$1" "$X"
 if [ -f "$X/usr/share/sankasi/wallpapers/fjord.jpg" ] || { [ -L "$X/usr/share/sankasi/wallpapers" ] && [ -f "$X/usr/share/sankasi/wallpapers/fjord.jpg" ]; }; then
  ok "package: ciyora wallpapers reach fjord.jpg"
 else
  bad "package: usr/share/sankasi/wallpapers does not reach fjord.jpg"
 fi
fi
echo "BL694: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
