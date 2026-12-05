#!/usr/bin/env bash
# BL1521: packaging test. Stages every first-party app through build-deb.sh's real install_app_icons helper (extracted from
# the script) next to its real .desktop, then asserts in that package layout: desktop-file-validate passes, Icon= is a bare
# icon name, it resolves to a colour (non -symbolic) PNG at 16, 24, 48 and a scalable SVG under hicolor, the PNGs really are
# the stated size, the postinst refreshes the icon cache and parses with sh -n. Also checks build-deb.sh wires every app.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }
python3 - "$REPO_ROOT" "$T" <<'PY'
import sys
root, t = sys.argv[1:3]
s = open(f"{root}/image/build-deb.sh").read()
a = s.index("install_app_icons() {"); b = s.index("# BL22: install changelog.gz")
b = s.rindex("# ----", a, b)
open(f"{t}/helpers.sh", "w").write(s[a:b])
PY
REPO_ROOT_SAVE="$REPO_ROOT"
mapfile -t DESKTOPS < <(find "$REPO_ROOT/apps" -name 'sankasi-*.desktop' | sort)
[ "${#DESKTOPS[@]}" -ge 7 ] || fail "expected at least 7 sankasi-*.desktop files, found ${#DESKTOPS[@]}"
for d in "${DESKTOPS[@]}"; do
    id="$(basename "$d" .desktop)"
    icon="$(sed -n 's/^Icon=//p' "$d" | head -1)"
    [ -n "$icon" ] || fail "$id.desktop has no Icon="
    case "$icon" in */*|*.png|*.svg) fail "$id.desktop Icon=$icon is a path/filename, must be the bare app id" ;; esac
    case "$icon" in *-symbolic) fail "$id.desktop Icon=$icon is symbolic" ;; esac
    [ "$icon" = "$id" ] || fail "$id.desktop Icon=$icon is not the app id $id"
    desktop-file-validate "$d" || fail "desktop-file-validate failed for $d"
    # (a literal install_app_icons call, or a package_app line for the app: BL4431 packages the apps that had no package of their own)
    grep -q "install_app_icons \"\$STG\" $icon\$" "$REPO_ROOT/image/build-deb.sh" || grep -qE "^package_app [^ ]+ $icon " "$REPO_ROOT/image/build-deb.sh" || fail "build-deb.sh does not install icons for $icon"
    STG="$T/$id"; mkdir -p "$STG/usr/share/applications"
    cp "$d" "$STG/usr/share/applications/"
    ( set -euo pipefail; REPO_ROOT="$REPO_ROOT_SAVE"; source "$T/helpers.sh"; install_app_icons "$STG" "$icon" ) || fail "install_app_icons $icon"
    H="$STG/usr/share/icons/hicolor"
    for n in 16 24 48; do
        p="$H/${n}x${n}/apps/$icon.png"
        [ -s "$p" ] || fail "$icon: no colour icon at ${n}x${n} in the package layout"
        python3 - "$p" "$n" <<'PY' || fail "$icon ${n}x${n}.png is not a ${n}px colour image"
import struct, sys
d = open(sys.argv[1], "rb").read(); n = int(sys.argv[2])
assert d[:8] == b"\x89PNG\r\n\x1a\n"
w, h, bd, ct = struct.unpack(">IIBB", d[16:26])
assert (w, h) == (n, n) and ct in (2, 3, 6), (w, h, ct)
PY
    done
    [ -s "$H/scalable/apps/$icon.svg" ] || fail "$icon: no scalable icon"
    grep -q '<svg' "$H/scalable/apps/$icon.svg" || fail "$icon: scalable icon is not an SVG"
    [ ! -e "$H/16x16/apps/$icon-symbolic.png" ] || fail "$icon: symbolic icon installed as the colour icon"
    pi="$STG/DEBIAN/postinst"
    [ -x "$pi" ] || fail "$icon: no executable postinst"
    sh -n "$pi" || fail "$icon: postinst has a syntax error"
    grep -q 'gtk-update-icon-cache' "$pi" || fail "$icon: postinst does not run gtk-update-icon-cache"
    if command -v gtk-update-icon-cache >/dev/null; then
        gtk-update-icon-cache -q -t -f "$H"; [ -s "$H/icon-theme.cache" ] || fail "$icon: icon cache not produced"
    fi
    echo "ok: $id (Icon=$icon) 16/24/48 colour + scalable"
done
# a postinst that already ends in "exit 0" keeps it last and the helper is idempotent
S2="$T/idem"; mkdir -p "$S2/DEBIAN"; printf '#!/bin/sh\nset -e\necho hi\nexit 0\n' > "$S2/DEBIAN/postinst"
( REPO_ROOT="$REPO_ROOT_SAVE"; source "$T/helpers.sh"; add_icon_cache_postinst "$S2"; add_icon_cache_postinst "$S2" )
[ "$(tail -1 "$S2/DEBIAN/postinst")" = "exit 0" ] || fail "exit 0 is not last in an extended postinst"
[ "$(grep -c "icon-cache -q -t -f" "$S2/DEBIAN/postinst")" = 1 ] || fail "icon cache snippet duplicated"
sh -n "$S2/DEBIAN/postinst" || fail "extended postinst syntax"
echo "PASS: BL1521 icon packaging (${#DESKTOPS[@]} desktop files)"
