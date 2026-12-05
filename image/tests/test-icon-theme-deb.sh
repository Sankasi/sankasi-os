#!/usr/bin/env bash
# Stages exactly the icon-theme part of image/build-deb.sh's sankasi-core package (the block between its markers plus the
# postinst), builds a .deb from it and checks: index.theme and icons are shipped, no group-writable path (build_deb refuses
# those), GTK/glib default-theme files exist, postinst refreshes the icon cache, and gtk-update-icon-cache accepts the tree.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
umask 022
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
python3 - "$REPO_ROOT" "$T" <<'PY'
import sys
root, t = sys.argv[1:3]
s = open(f"{root}/image/build-deb.sh").read()
a = s.index("# Sankasi icon theme (layered"); b = s.index("INSTALLED_SIZE_KB", a)
pa = s.index("# postinst: register Plymouth and GRUB themes"); pb = s.index('chmod 755 "$STG/DEBIAN/postinst"', pa)
open(f"{t}/stage.sh", "w").write(f'set -euo pipefail\numask 022\nREPO_ROOT={root}\nSTG={t}/stg\nmkdir -p $STG/DEBIAN\n' + s[a:b] + s[pa:pb] +
 'chmod 755 "$STG/DEBIAN/postinst"\nprintf "Package: t\\nVersion: 1\\nArchitecture: all\\nMaintainer: x <x@x>\\nDescription: t\\n" > $STG/DEBIAN/control\n')
PY
bash "$T/stage.sh"
dpkg-deb --build --root-owner-group "$T/stg" "$T/t.deb" >/dev/null
L="$(dpkg -c "$T/t.deb")"
for want in usr/share/icons/Sankasi/index.theme usr/share/icons/Sankasi/scalable/apps/sankasi-files.svg usr/share/icons/Sankasi-Dark/index.theme usr/share/icons/Sankasi-Dark/scalable/apps/sankasi-files.svg usr/share/icons/Sankasi/16x16/actions/system-suspend-symbolic.svg usr/share/sounds/Sankasi/index.theme usr/share/sounds/Sankasi/stereo/desktop-login.wav usr/share/sounds/Sankasi/stereo/trash-empty.wav usr/share/icons/Sankasi/cursors/left_ptr usr/share/icons/Sankasi-Dark/cursors/left_ptr \
            usr/share/icons/Sankasi/scalable/actions/system-suspend-symbolic.svg etc/gtk-3.0/settings.ini etc/gtk-4.0/settings.ini \
            usr/share/glib-2.0/schemas/90_sankasi-icon-theme.gschema.override; do
  grep -q "$want" <<<"$L" || { echo "FAIL: $want missing from the package"; exit 1; }
done
[ -z "$(find "$T/stg" \( -type d -perm /020 -o -type f -perm /020 \))" ] || { echo "FAIL: group-writable staged path"; exit 1; }
grep -q "gtk-update-icon-cache" "$T/stg/DEBIAN/postinst" || { echo "FAIL: postinst does not update the icon cache"; exit 1; }
if command -v gtk-update-icon-cache >/dev/null; then
  gtk-update-icon-cache -q -f "$T/stg/usr/share/icons/Sankasi"; gtk-update-icon-cache -q -f "$T/stg/usr/share/icons/Sankasi-Dark"; [ -s "$T/stg/usr/share/icons/Sankasi/icon-theme.cache" ] || { echo "FAIL: no icon cache"; exit 1; }
fi
echo "PASS: Sankasi icon theme package ($(grep -c . <<<"$L") entries)"
