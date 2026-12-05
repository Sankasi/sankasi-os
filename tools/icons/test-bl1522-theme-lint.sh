#!/usr/bin/env bash
# BL1522: Sankasi colour icon theme lint. Asserts every first-party app has a coloured icon and a symbolic counterpart
# at every size the freedesktop spec requires (16, 22, 24, 32, 48, 64, 128, 256, 512 + scalable), that index.theme
# declares Inherits=hicolor,Adwaita and lists every size directory, and that third-party apps are NOT shipped here
# (they come from hicolor/Adwaita on Debian). Also asserts the generator is the source of truth (no hand-edited SVGs).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
THEME="$ROOT/design/icon-theme/Sankasi"
DARK="$ROOT/design/icon-theme/Sankasi-Dark"

fail() { echo "FAIL: $*" >&2; exit 1; }

# --- 1. Generator is source of truth (re-run and diff) ---
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
SANKASI_ICON_OUT="$T/Sankasi" python3 "$ROOT/tools/icons/gen_icon_theme.py" >/dev/null
diff -r -x cursors --no-dereference "$T/Sankasi" "$THEME" >/dev/null 2>&1 \
  || fail "design/icon-theme/Sankasi differs from tools/icons/gen_icon_theme.py output (regenerate)"
diff -r -x cursors --no-dereference "$T/Sankasi-Dark" "$DARK" >/dev/null 2>&1 \
  || fail "design/icon-theme/Sankasi-Dark differs from tools/icons/gen_icon_theme.py output (regenerate)"
echo "ok: generator is source of truth"

# --- 2. index.theme structure ---
[ -f "$THEME/index.theme" ] || fail "missing index.theme"
grep -q '^Inherits=hicolor,Adwaita$' "$THEME/index.theme" \
  || fail "index.theme does not declare Inherits=hicolor,Adwaita"
for sz in 16 22 24 32 48 64 128 256 512; do
  grep -q "^\[${sz}x${sz}/apps\]$" "$THEME/index.theme" \
    || fail "index.theme missing [${sz}x${sz}/apps] directory section"
done
grep -q '^\[scalable/apps\]$' "$THEME/index.theme" \
  || fail "index.theme missing [scalable/apps] directory section"
echo "ok: index.theme declares all required size directories and Inherits"

# --- 3. Every first-party app has colour + symbolic at every size ---
APPS=(files terminal settings store browser mail calendar docs sheets code welcome installer)
RASTER_SIZES=(16 22 24 32 48 64 128 256 512)

for app in "${APPS[@]}"; do
  # Colour scalable SVG
  [ -s "$THEME/scalable/apps/sankasi-${app}.svg" ] \
    || fail "$app: missing scalable/apps/sankasi-${app}.svg"
  grep -q '<svg' "$THEME/scalable/apps/sankasi-${app}.svg" \
    || fail "$app: scalable icon is not valid SVG"

  # Symbolic scalable SVG
  [ -s "$THEME/scalable/apps/sankasi-${app}-symbolic.svg" ] \
    || fail "$app: missing scalable/apps/sankasi-${app}-symbolic.svg"
  grep -q '<svg' "$THEME/scalable/apps/sankasi-${app}-symbolic.svg" \
    || fail "$app: symbolic icon is not valid SVG"

  # Raster PNGs at every required size
  for sz in "${RASTER_SIZES[@]}"; do
    png="$THEME/${sz}x${sz}/apps/sankasi-${app}.png"
    [ -s "$png" ] || fail "$app: missing ${sz}x${sz}/apps/sankasi-${app}.png"
    # Verify it's actually a PNG with correct dimensions
    python3 - "$png" "$sz" "$app" <<'PY' || fail "$3 ${1}x${1} PNG validation failed"
import struct, sys
path, sz, name = sys.argv[1], int(sys.argv[2]), sys.argv[3]
d = open(path, "rb").read()
assert d[:8] == b"\x89PNG\r\n\x1a\n", f"{name}: {sz}x{sz} is not a PNG"
w, h = struct.unpack(">II", d[16:24])
assert (w, h) == (sz, sz), f"{name}: {sz}x{sz} PNG is actually {w}x{h}"
PY
  done

  echo "ok: $app — colour + symbolic at all sizes"
done

# --- 4. No unexpected app icons shipped (only names from the generator's APPS dict + brand aliases) ---
KNOWN="$T/known_app_icons.txt"
python3 - "$ROOT/tools/icons/gen_icon_theme.py" "$KNOWN" <<'PY'
import re, sys
content = open(sys.argv[1]).read()
start = content.index("APPS = {")
depth, end = 0, start
for i, c in enumerate(content[start:], start):
    if c == "{": depth += 1
    elif c == "}":
        depth -= 1
        if depth == 0: end = i + 1; break
block = content[start:end]
names = set()
for m in re.finditer(r"\[([^\]]*)\]", block):
    for s in re.findall(r'"([^"]+)"', m.group(1)):
        names.add(s)
for m in re.finditer(r'^\s+"([^"]+)":', block, re.MULTILINE):
    names.add(m.group(1))
# Also extract from SYM dict (symbolic icons create non-sankasi aliases like console, folder, terminal)
sym_start = content.index("SYM = {")
sym_depth, sym_end = 0, sym_start
for i, c in enumerate(content[sym_start:], sym_start):
    if c == "{": sym_depth += 1
    elif c == "}":
        sym_depth -= 1
        if sym_depth == 0: sym_end = i + 1; break
sym_block = content[sym_start:sym_end]
for m in re.finditer(r"\[([^\]]*)\]", sym_block):
    for s in re.findall(r'"([^"]+)"', m.group(1)):
        names.add(s)
for m in re.finditer(r'^\s+"([^"]+)":', sym_block, re.MULTILINE):
    names.add(m.group(1))
for b in ("sankasi-logo", "distributor-logo", "start-here", "sankasi"):
    names.add(b)
with open(sys.argv[2], "w") as f:
    for n in sorted(names):
        f.write(n + "\n")
PY
# Only check non-symlink SVGs; symlinks are all generator-produced aliases (SYM expansion, brand copies)
shipped=""
for f in "$THEME/scalable/apps/"*.svg; do
  [ -L "$f" ] && continue
  name="$(basename "$f" .svg)"
  case "$name" in *-symbolic) continue ;; esac
  shipped="${shipped:+$shipped
}$name"
done
unexpected=""
while IFS= read -r name; do
  if ! grep -qxF "$name" "$KNOWN"; then
    unexpected="${unexpected:+$unexpected
}$name"
  fi
done <<< "$shipped"
[ -z "$unexpected" ] || fail "unexpected app icons found in Sankasi theme: $(echo "$unexpected" | head -n 5)"
echo "ok: no third-party app icons shipped"

echo "PASS: BL1522 Sankasi icon theme lint (${#APPS[@]} apps × ${#RASTER_SIZES[@]} sizes + scalable)"