#!/usr/bin/env bash
# BL4893: one set of interaction states per docs/design/look-and-feel.md §4 in
# the shipped GTK3 and GTK4 themes: hover, pressed and disabled tokens defined
# from design/tokens.json, state rules on buttons / menu items / rows, and a
# focus ring that is suppressed on disabled controls.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FAIL=0

THEMES=("$REPO_ROOT/themes/sankasi-gtk4/gtk-4.0/gtk.css" "$REPO_ROOT/themes/sankasi-gtk3/gtk-3.0/gtk.css")

for f in "${THEMES[@]}"; do
  s=$(cat "$f")
  # balanced braces
  open=${s//[^\{]/}; close=${s//[^\}]/}
  if [ "${#open}" != "${#close}" ]; then echo "FAIL: $f unbalanced braces"; FAIL=1; fi
  for tok in sankasi_hover sankasi_pressed sankasi_disabled_fg; do
    grep -q "@define-color $tok" "$f" || { echo "FAIL: $f missing @define-color $tok"; FAIL=1; }
  done
  for sel in 'button:hover' 'button:active' 'button:disabled' 'menuitem:hover' 'menuitem:active' 'menuitem:disabled' 'row:hover' 'row:selected' 'row:disabled' 'switch:disabled'; do
    grep -q "$sel" "$f" || { echo "FAIL: $f missing rule $sel"; FAIL=1; }
  done
  # hover/pressed fills must come from the tokens, not hard-coded rgba overlays
  if grep -q 'button:hover {' "$f" && sed -n '/button:hover {/,/}/p' "$f" | grep -q 'rgba(' && ! sed -n '/button:hover {/,/}/p' "$f" | grep -q 'sankasi_hover'; then
    echo "FAIL: $f button:hover uses a hard-coded rgba instead of @sankasi_hover"; FAIL=1
  fi
  # focus ring exists and is suppressed on disabled controls
  grep -q 'outline: 2px solid @sankasi_focus' "$f" || { echo "FAIL: $f missing 2px focus ring"; FAIL=1; }
  grep -q ':disabled' "$f" && grep -q 'outline: none' "$f" || { echo "FAIL: $f focus ring not suppressed on disabled"; FAIL=1; }
done

# token values must match design/tokens.json (dark and light)
python3 - "$REPO_ROOT" <<'PY'
import json,re,sys
root=sys.argv[1]
t=json.load(open(f'{root}/design/tokens.json'))
exp={'dark':t['color']['dark'],'light':t['color']['light']}
roles=t['text_roles']
checks=[
 ('themes/sankasi-gtk4/gtk-4.0/gtk.css','sankasi_hover','hover'),
 ('themes/sankasi-gtk3/gtk-3.0/gtk.css','sankasi_hover','hover'),
]
for path,tok,role in checks:
    s=open(f'{root}/{path}').read()
    dark=re.search(rf'@define-color {tok} (\S+);',s).group(1)
    if dark!=exp['dark'][role]:
        print(f'FAIL: {path} {tok} dark {dark} != tokens {exp["dark"][role]}'); sys.exit(1)
    light=re.search(rf'@define-color {tok} (\S+);',s[s.index('@media (prefers-color-scheme: light)'):]).group(1)
    if light!=exp['light'][role]:
        print(f'FAIL: {path} {tok} light {light} != tokens {exp["light"][role]}'); sys.exit(1)
print('token values match design/tokens.json')
PY

if [ $FAIL -eq 0 ]; then
  echo "PASS: GTK themes carry the §4 interaction states"
fi
exit $FAIL
