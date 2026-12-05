#!/usr/bin/env bash
# BL3537: tools/extract-strings.sh --check passes on the committed .pot files, fails when a string is added to an app's source, when a
# .pot is missing and when a string is changed (same count), and regenerating makes it pass again. Works on a copy of the apps' sources.
set -u
cd "$(dirname "$0")/.."
FAIL=0
fail() { echo "FAIL: $*" >&2; FAIL=$((FAIL + 1)); }
bash tools/extract-strings.sh --check >/dev/null 2>&1 || fail "the committed .pot files are stale (run tools/extract-strings.sh)"
tmp="$(mktemp -d /tmp/bl3537.XXXXXX)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/tools"
cp tools/extract-strings.sh "$tmp/tools/"
for a in settings files terminal calendar clock music camera image-viewer photos maps weather store system-monitor; do
    mkdir -p "$tmp/apps/$a"; cp -r "apps/$a/src" "apps/$a/i18n" "$tmp/apps/$a/" 2>/dev/null
done
c() { bash "$tmp/tools/extract-strings.sh" --check >/dev/null 2>&1; }
c || fail "the copy does not pass"
printf 'fn x() { let _ = "A brand new visible string"; }\n' >> "$tmp/apps/clock/src/zz_bl3537.rs"
c && fail "a new string in the source was not noticed"
bash "$tmp/tools/extract-strings.sh" >/dev/null 2>&1
c || fail "regenerating did not make the check pass"
sed -i 's/A brand new visible string/A changed visible string/' "$tmp/apps/clock/src/zz_bl3537.rs"
c && fail "a changed string (same count) was not noticed"
bash "$tmp/tools/extract-strings.sh" >/dev/null 2>&1
rm -f "$tmp/apps/music/i18n/music.pot"
c && fail "a missing .pot was not noticed"
bash "$tmp/tools/extract-strings.sh" >/dev/null 2>&1
c || fail "regenerating did not restore the missing .pot"
before="$(md5sum "$tmp/apps/files/i18n/files.pot")"
bash "$tmp/tools/extract-strings.sh" >/dev/null 2>&1
[ "$before" = "$(md5sum "$tmp/apps/files/i18n/files.pot")" ] || fail "an up-to-date .pot was rewritten"
[ $FAIL -eq 0 ] && echo "PASS: BL3537 the extraction gate" || { echo "FAIL: BL3537 $FAIL error(s)" >&2; exit 1; }
