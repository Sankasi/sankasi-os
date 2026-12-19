#!/usr/bin/env bash
# BL10115 (owner, 18 Dec, fresh install): the Terminal rendered in a font nobody shipped, and the
# basics a person reaches for first (curl, wget) were not installed. Static checks that the family
# the Terminal paints in is one its own package installs, that an uninstalled family cannot reach
# the UI's proportional face, and that the basics are in the full desktop's Depends.
# With --live on a Sankasi install, also renders the default and asks fontconfig what it resolves.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
root="$(cd "$here/.." && pwd)"
bad=0
ok()   { echo "PASS: $1"; }
fail() { echo "FAIL: $1" >&2; bad=1; }

main="$root/apps/terminal/src/main.rs"
toolkit="$root/crates/sankasi-toolkit/src/text.rs"
test_file="$root/apps/terminal/src/bl10115_tests.rs"

# --- the family the Terminal names, and the package that installs it -------------------------
dep=$(sed -n '/^Package: sankasi-terminal$/,/^EOF/p' "$here/build-deb.sh" | grep -m1 '^Depends:' || true)
echo "$dep" | grep -q 'fonts-noto-mono' && ok "sankasi-terminal Depends on fonts-noto-mono, so its default family exists on every install" \
    || fail "sankasi-terminal no longer Depends on fonts-noto-mono; its default monospace would be missing again"
grep -q 'DEFAULT_MONO_FAMILY: &str = "Noto Sans Mono"' "$main" && ok "the Terminal's default family is Noto Sans Mono, the one fonts-noto-mono provides" \
    || fail "the Terminal's default family is not the one its package ships"
# (the doc comment that says the old default was DejaVu Sans Mono is not a use of it)
if grep -vE '^[[:space:]]*//' "$main" | grep -q '"DejaVu Sans Mono"'; then
    fail "the Terminal still names DejaVu Sans Mono in code, which no Sankasi package installs"
else
    ok "the Terminal no longer names a family no package ships"
fi

# --- an uninstalled family must not become the UI's proportional Inter -----------------------
grep -q 'pub fn terminal_family' "$toolkit" && ok "the toolkit answers a terminal family request" || fail "sankasi-toolkit has no terminal_family"
grep -q 'pub fn family_installed' "$toolkit" && ok "the toolkit can ask whether a family is installed before painting" || fail "sankasi-toolkit cannot report a missing family"
grep -q 'fn window_font' "$main" && ok "the Terminal paints through window_font" || fail "the Terminal does not paint through window_font"
# the live paths must go through it: the first paint and a preferences change
n=$(grep -c 'window_font(' "$main")
[ "$n" -ge 3 ] && ok "both live font paths (first paint and apply_config) go through window_font ($n references)" \
    || fail "only $n references to window_font: a live path still calls with_family directly"
grep -q 'FontCache::with_family(new.font_size' "$main" && fail "apply_config still loads the family directly, so a change in Preferences can still land on Inter" \
    || ok "apply_config no longer loads the family directly"
grep -q 'fallback_font.ttf' "$toolkit" && ok "the fallback is the bundled monospace face, which is in the binary" || fail "terminal_family has no bundled fallback"
[ -f "$test_file" ] && ok "exists: apps/terminal/src/bl10115_tests.rs" || fail "missing the BL10115 tests"
grep -q 'mod bl10115_tests;' "$main" && ok "the tests are wired into the crate" || fail "bl10115_tests is not declared in main.rs"

# --- the basics the owner typed and got "command not found" ---------------------------------
full=$(sed -n '/^Package: sankasi-desktop-full$/,/^EOF/p' "$here/build-deb.sh" | grep -m1 '^Depends:' || true)
for pkg in curl wget ca-certificates unzip nano; do
    echo "$full" | grep -q "$pkg" && ok "sankasi-desktop-full Depends on $pkg" || fail "sankasi-desktop-full does not install $pkg (BL10116 owner hit 'command not found')"
done

if [ "${1:-}" = "--live" ]; then
    if command -v fc-match >/dev/null 2>&1; then
        m=$(fc-match monospace 2>/dev/null)
        case "$m" in *Mono*) ok "live: fontconfig's monospace is a mono face ($m)";; *) fail "live: fontconfig's monospace is not a mono face ($m)";; esac
    else
        echo "SKIP: --live without fontconfig"
    fi
fi
[ "$bad" = 0 ] && echo "PASS: BL10115 terminal monospace and basics" || echo "FAIL: BL10115 terminal monospace and basics"
exit "$bad"