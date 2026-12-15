#!/usr/bin/env bash
# BL9933: every app build-deb.sh packages has the icon set its install_app_icons asks for: colour PNGs at 16, 24 and 48 and a scalable SVG.
# Run first by build-deb.sh, before the long build, and on its own by any build that does not make packages (no arguments, under a second).
# Reports every missing file at once.
set -euo pipefail
ROOT="${1:-$(cd "$(dirname "$0")/.." && pwd)}"
SRC="$ROOT/design/icons/apps"
ids="$(sed -nE -e 's/^install_app_icons "\$STG" ([a-z0-9-]+).*/\1/p' -e 's/^package_app [^ ]+ ([^ ]+) [^ ]+ [^ ]+( ([^ ]+))?.*/\1 \3/p' "$ROOT/image/build-deb.sh" | awk '{ id = NF > 1 ? $2 : $1; if (id != "-") print id }' | sort -u)"
[ "$(echo "$ids" | wc -l)" -ge 15 ] || { echo "FAIL: found only these packaged apps in build-deb.sh: $ids" >&2; exit 1; }
bad=0
for id in $ids; do
    for n in 16 24 48; do
        [ -s "$SRC/$id-light-$n.png" ] || { echo "FAIL: $id has no colour ${n}x${n} icon (design/icons/apps/$id-light-$n.png)" >&2; bad=1; }
    done
    [ -s "$SRC/$id.svg" ] || [ -s "$ROOT/design/icon-theme/Sankasi/scalable/apps/$id.svg" ] || { echo "FAIL: $id has no scalable icon (design/icons/apps/$id.svg)" >&2; bad=1; }
done
[ "$bad" = 0 ] || exit 1
echo "PASS: all $(echo "$ids" | wc -l) packaged apps have their icons"
